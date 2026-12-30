//! The third-party modules' tests (task-250, docs/third_party_modules.md section 2), with
//! modules written here in Rust: the slots, the timeline, the faults, the CV cables, the guard
//! with a clock that moves only inside the modules' calls, and where the boxes go.

use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

use super::*;
use crate::master_rack::params::Kind;
use crate::master_rack::{
    CvOutput, CvSource, ExtPlace, LFO_BLOCK, MAX_COPIES, MAX_PATH_LATENCY, MasterRack, ModuleKind,
    ModuleRef, PatchError, RackCvCable, RackPatch, RackSettings, RackUpdate, SLICE, SPLITTER_OUT_B,
    SongTransport, process_interleaved_f32_ext, process_interleaved_f32_routed,
};

// ---- the test modules -------------------------------------------------------------------------

thread_local! {
    static NOW: Cell<u64> = const { Cell::new(0) };
}

fn now() -> u64 {
    NOW.get()
}

fn spend(ns: u64) {
    NOW.set(NOW.get() + ns);
}

/// What a test module was asked, and its main output.
#[derive(Default)]
struct Log {
    resets: usize,
    /// The values and the changed bits of each `controls`.
    controls: Vec<(Vec<f64>, u64)>,
    calls: usize,
    transport: Vec<ExtTransport>,
    out: Vec<f64>,
}

type Shared = Arc<Mutex<Log>>;
type Process = Box<dyn FnMut(&[f64], &mut ExtIo) -> Result<(), ExtFault> + Send>;

struct Fake {
    log: Shared,
    values: Vec<f64>,
    on_reset: Result<(), ExtFault>,
    on_controls: Result<(), ExtFault>,
    process: Process,
}

impl ExtModule for Fake {
    fn reset(&mut self) -> Result<(), ExtFault> {
        self.log.lock().unwrap().resets += 1;
        self.on_reset
    }

    fn controls(&mut self, values: &[f64], changed: u64) -> Result<(), ExtFault> {
        self.values = values.to_vec();
        let mut log = self.log.lock().unwrap();
        log.controls.push((values.to_vec(), changed));
        self.on_controls
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        let result = (self.process)(&self.values, io);
        let mut log = self.log.lock().unwrap();
        log.calls += 1;
        log.transport.push(io.transport);
        log.out.extend_from_slice(&io.outputs[0][0][..io.frames]);
        result
    }
}

fn shape(id: u32, inputs: usize, outputs: usize, latency: usize) -> ExtShape {
    ExtShape::new(ExtId(id), inputs, outputs, latency).unwrap()
}

fn info(shape: ExtShape) -> ExtInfo {
    ExtInfo {
        shape,
        controls: Vec::new(),
        meters: Vec::new(),
    }
}

fn fake(info: &ExtInfo, process: Process) -> (Box<ExtSlot>, Shared) {
    let log = Shared::default();
    let module = Fake {
        log: log.clone(),
        values: Vec::new(),
        on_reset: Ok(()),
        on_controls: Ok(()),
        process,
    };
    (ExtSlot::new(info, Box::new(module)).unwrap(), log)
}

/// Its inputs added, upside down, late by `latency`: 0 to `latency` samples of silence first.
fn inverter(latency: usize) -> Process {
    let mut line = Line::new(latency);
    Box::new(move |_, io| {
        for i in 0..io.frames {
            let x = [0, 1].map(|side| io.inputs.iter().map(|b| b[side][i]).sum::<f64>());
            let y = line.delay(x);
            io.outputs[0][0][i] = -y[0];
            io.outputs[0][1][i] = -y[1];
        }
        Ok(())
    })
}

/// [`inverter`] that spends `ns` in each call.
fn worker(ns: u64) -> Process {
    let mut inner = inverter(0);
    Box::new(move |v, io| {
        spend(ns);
        inner(v, io)
    })
}

/// [`inverter`] whose call number `at` (0 is the first) ends as `f` says.
fn failing(latency: usize, at: usize, f: fn(&mut ExtIo) -> Result<(), ExtFault>) -> Process {
    let mut inner = inverter(latency);
    let mut call = 0;
    Box::new(move |v, io| {
        inner(v, io)?;
        call += 1;
        if call == at + 1 { f(io) } else { Ok(()) }
    })
}

fn on() -> ExtSettings {
    ExtSettings::new(true, &[])
}

/// A rack with a cable from MASTER IN to MASTER OUT and no module.
fn bare() -> RackSettings {
    let mut patch = RackPatch::empty();
    let mix = ModuleRef::MASTER_IN.output(0);
    patch.connect(mix, ModuleRef::MASTER_OUT.input(0)).unwrap();
    RackSettings {
        active: true,
        patch,
        ..RackSettings::default()
    }
}

/// The modules of `shapes` in a row, all on.
fn row(shapes: &[ExtShape]) -> RackSettings {
    let mut s = bare();
    for (i, &shape) in shapes.iter().enumerate() {
        s.insert_ext(shape, on(), i).unwrap();
    }
    s
}

fn slots<const N: usize>(list: [Box<ExtSlot>; N]) -> ExtSlots {
    let mut slots = ExtSlots::default();
    for (to, s) in slots.iter_mut().zip(list) {
        *to = Some(s);
    }
    slots
}

fn tone(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (0.5 * (2.0 * PI * 110.0 * i as f64 / SAMPLE_RATE).sin()) as f32)
        .collect()
}

/// Runs `input` on the left and its negative on the right, in calls of `call`.
fn run_both(rack: &mut MasterRack, input: &[f32], call: usize) -> [Vec<f32>; 2] {
    let mut l = input.to_vec();
    let mut r: Vec<f32> = input.iter().map(|x| -x).collect();
    for (l, r) in l.chunks_mut(call).zip(r.chunks_mut(call)) {
        rack.process_stereo(l, r);
    }
    [l, r]
}

/// [`run_both`] through modules that treat the sides alike: the left output.
fn run(rack: &mut MasterRack, input: &[f32], call: usize) -> Vec<f32> {
    let [l, r] = run_both(rack, input, call);
    assert!(l.iter().zip(&r).all(|(l, r)| *l == -*r), "the sides differ");
    l
}

/// `input` late by `d`, times `sign`.
fn late(input: &[f32], d: usize, sign: f32) -> Vec<f32> {
    let kept = &input[..input.len() - d];
    let mut out = vec![0.0; d];
    out.extend(kept.iter().map(|x| x * sign));
    out
}

fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

fn stop_of(rack: &MasterRack, slot: usize) -> Option<ExtReason> {
    match rack.meters.modules.ext[slot].status {
        ExtStatus::Stopped(s) => Some(s.reason),
        _ => None,
    }
}

// ---- the patch --------------------------------------------------------------------------------

#[test]
fn a_module_goes_in_moves_and_leaves_as_the_built_in_ones() {
    let a = shape(7, 1, 1, 0);
    let mut s = bare();
    let first = s.insert_ext(a, on(), 0).unwrap().module;
    assert_eq!(first, ModuleRef::ext(0));
    // copies go in the row, below the ones before
    let eq = s.insert(ModuleKind::Eq, 1).unwrap().module;
    let mut copies = vec![first];
    for i in 1..MAX_COPIES {
        let m = s.insert_ext(a, on(), i + 1).unwrap().module;
        assert_eq!(s.patch.ext(m.inst).unwrap().copy, i as u8);
        copies.push(m);
    }
    let before = s;
    assert_eq!(s.insert_ext(a, on(), 0), Err(PatchError::KindFull));
    assert_eq!(s, before, "refused: nothing changed");
    // the engine knows no kind for them
    assert_eq!(s.insert(ModuleKind::Ext, 0), Err(PatchError::NoSuchModule));
    let chain = |s: &RackSettings| {
        let mut at = ModuleRef::MASTER_IN.output(0);
        let mut seen = Vec::new();
        while let Some(to) = s.patch.target(at) {
            seen.push(to.module);
            at = to.module.output(0);
        }
        seen
    };
    let out = ModuleRef::MASTER_OUT;
    let [c0, c1, c2, c3] = copies[..] else {
        panic!()
    };
    assert_eq!(chain(&s), [c0, eq, c1, c2, c3, out]);
    s.move_to(c0, 4).unwrap();
    assert_eq!(chain(&s), [eq, c1, c2, c3, c0, out]);
    s.remove(c2).unwrap();
    assert_eq!(chain(&s), [eq, c1, c3, c0, out], "the row heals");
    assert!(s.patch.ext(c2.inst).is_none() && s.ext[c2.inst as usize].is_none());
    // another module takes the free slot, and the copy number is free again
    let b = s.insert_ext(shape(9, 2, 2, 5), on(), 0).unwrap().module;
    assert_eq!((b, s.patch.ext(b.inst).unwrap().copy), (c2, 0));
    let c = s.insert_ext(a, on(), 0).unwrap().module;
    assert_eq!(s.patch.ext(c.inst).unwrap().copy, 2);
    assert_eq!(s.patch.ext_copy(ExtId(7), 2), Some(c));
    // its second ports exist and no third one
    assert!(s.patch.connect(c.output(1), b.input(1)).is_err());
    let loose = s.patch.disconnect(b.input(0)).unwrap();
    assert_eq!(s.patch.connect(loose, b.input(1)), Ok(()));
    let no_port = s.patch.connect(b.output(2), out.input(0));
    assert_eq!(no_port, Err(PatchError::NoSuchPort));
    // a cable that would close a circle
    let back = s.patch.connect(b.output(1), c.input(0));
    assert_eq!(back, Err(PatchError::InputTaken).or(back));
    s.patch.disconnect(c.input(0));
    assert_eq!(
        s.patch.connect(b.output(1), c.input(0)),
        Err(PatchError::Cycle)
    );
}

#[test]
fn the_third_party_modules_count_among_the_24() {
    let mut s = bare();
    for i in 0..MAX_MODULES as u32 {
        if i % 2 == 0 {
            s.insert_ext(shape(i, 1, 2, 0), on(), 0).unwrap();
        } else {
            let kind = ModuleKind::MOVABLE[i as usize / 2 % ModuleKind::MOVABLE.len()];
            s.insert(kind, 0).unwrap();
        }
    }
    assert_eq!(s.patch.len(), MAX_MODULES);
    let full = Err(PatchError::RackFull);
    assert_eq!(s.insert_ext(shape(99, 1, 1, 0), on(), 0), full);
    assert_eq!(s.insert(ModuleKind::Eq, 0), full);
    assert_eq!(
        s.patch.place_ext(shape(99, 1, 1, 0), 0).unwrap_err(),
        PatchError::RackFull
    );
    // all 24 slots with two outputs each: as many buffers as a plan can need
    let mut s = bare();
    for i in 0..MAX_MODULES as u32 {
        s.insert_ext(shape(i, 4, 2, 0), on(), 0).unwrap();
    }
    let mut rack = MasterRack::with_settings(s).unwrap();
    let x = tone(200);
    assert_eq!(run(&mut rack, &x, 64), x, "none has an instance: all pass");
}

/// A file's way in: the copy numbers it says, no cables.
#[test]
fn a_module_is_placed_as_a_file_says() {
    let mut p = RackPatch::empty();
    let a = shape(3, 1, 1, 0);
    let m = p.place_ext(a, 2).unwrap();
    assert_eq!(p.ext(m.inst), Some(ExtPlace { shape: a, copy: 2 }));
    assert_eq!(p.place_ext(a, 2), Ok(m), "it is there already");
    assert_eq!(p.len(), 1);
    assert_eq!(p.place_ext(a, 4), Err(PatchError::KindFull));
    assert_eq!(p.place_unrouted(m), Err(PatchError::NoSuchModule));
    assert!(p.source(m.input(0)).is_none());
    assert_eq!(p.ext_copy(ExtId(3), 2), Some(m));
    assert_eq!(p.ext_copy(ExtId(3), 0), None);
}

/// A module without inputs opens no cable: what came through goes on.
#[test]
fn a_source_does_not_cut_the_chain() {
    let source = shape(1, 0, 1, 0);
    let mut s = bare();
    let m = s.insert_ext(source, on(), 0).unwrap().module;
    let mix = ModuleRef::MASTER_IN.output(0);
    let out = ModuleRef::MASTER_OUT.input(0);
    assert_eq!(s.patch.source(out), Some(mix));
    assert!(s.patch.target(m.output(0)).is_none());
    // into a mixer by hand: both are heard
    let mx = s.insert(ModuleKind::Mixer, 1).unwrap().module;
    s.patch.connect(m.output(0), mx.input(1)).unwrap();
    let (slot, _) = fake(
        &info(source),
        Box::new(|_, io| {
            assert!(io.inputs.is_empty());
            io.outputs[0][0][..io.frames].fill(0.25);
            io.outputs[0][1][..io.frames].fill(-0.25);
            Ok(())
        }),
    );
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let x = vec![0.125; 100];
    assert_eq!(run(&mut rack, &x, 40), vec![0.375; 100]);
    // a free input below it is taken
    let mut s = bare();
    s.patch.disconnect(out).unwrap();
    let m = s.insert_ext(source, on(), 0).unwrap().module;
    assert_eq!(s.patch.source(out), Some(m.output(0)));
}

#[test]
fn a_description_out_of_the_limits_is_refused() {
    let id = ExtId(0);
    assert!(ExtShape::new(id, 4, 2, 4096).is_some());
    for (i, o, l) in [(5, 1, 0), (1, 0, 0), (1, 3, 0), (1, 1, 4097)] {
        assert!(ExtShape::new(id, i, o, l).is_none(), "{i} {o} {l}");
    }
    let module = || {
        let log = Shared::default();
        Box::new(Fake {
            log,
            values: Vec::new(),
            on_reset: Ok(()),
            on_controls: Ok(()),
            process: inverter(0),
        })
    };
    let good = ControlSpec::SWITCH;
    let mut i = info(shape(0, 1, 1, 0));
    i.controls = vec![good; 65];
    let e = ExtSlot::new(&i, module()).unwrap_err();
    assert_eq!(e, ExtInfoError::TooManyControls);
    i.controls = vec![good, ControlSpec { min: 2.0, ..good }];
    let e = ExtSlot::new(&i, module()).unwrap_err();
    assert_eq!(e, ExtInfoError::BadControl(1));
    i.controls = vec![good; 64];
    i.meters = vec![ExtHold::Max; 9];
    let e = ExtSlot::new(&i, module()).unwrap_err();
    assert_eq!(e, ExtInfoError::TooManyMeters);
    i.meters.pop();
    let slot = ExtSlot::new(&i, module()).unwrap();
    // an instance of another module than the slot's
    let s = row(&[shape(1, 1, 1, 0)]);
    let e = RackUpdate::with_ext(s, slots([slot])).unwrap_err();
    assert_eq!(e, PatchError::NoSuchModule);
}

// ---- the audio and its timeline -----------------------------------------------------------------

#[test]
fn a_missing_module_passes_the_audio_and_changes_nothing() {
    let a = shape(1, 1, 2, 700);
    let mut without = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    without.banks[0].limiter.enabled = true;
    without.banks[0].eq.enabled = true;
    let mut with = without;
    let m = with.insert_ext(a, on(), 3).unwrap().module;
    let x = tone(5000);
    let mut plain = MasterRack::with_settings(without).unwrap();
    let mut rack = MasterRack::with_settings(with).unwrap();
    assert_eq!(rack.latency_samples(), plain.latency_samples());
    assert_eq!(run_both(&mut rack, &x, 333), run_both(&mut plain, &x, 333));
    assert_eq!(rack.meters.modules.ext[0], ExtMeter::default());
    // the same with an instance that is switched off, which is not called
    with.ext[m.inst as usize] = Some(ExtSettings::new(false, &[]));
    let (slot, log) = fake(&info(a), inverter(700));
    let mut rack = MasterRack::with_ext(with, slots([slot])).unwrap();
    let mut plain = MasterRack::with_settings(without).unwrap();
    assert_eq!(rack.latency_samples(), plain.latency_samples());
    assert_eq!(run_both(&mut rack, &x, 333), run_both(&mut plain, &x, 333));
    assert_eq!(rack.meters.modules.ext[0].status, ExtStatus::Ready);
    let log = log.lock().unwrap();
    assert_eq!((log.resets, log.calls), (0, 0));
}

#[test]
fn the_audio_is_late_by_the_modules_latency_and_no_more() {
    let x = tone(9000);
    for latency in [0, 1, 31, 32, 33, 1000, MAX_EXT_LATENCY] {
        let a = shape(1, 1, 1, latency);
        for call in [32, 333, 1024] {
            let (slot, log) = fake(&info(a), inverter(latency));
            let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
            assert_eq!(rack.latency_samples(), latency);
            let out = run(&mut rack, &x, call);
            assert_eq!(out, late(&x, latency, -1.0), "{latency} {call}");
            assert_eq!(log.lock().unwrap().resets, 1);
        }
    }
}

/// AC #3: an impulse through paths of 37 and 0 samples into the two inputs of a module of 100,
/// beside a path without a module: one impulse comes out.
#[test]
fn parallel_paths_meet_in_time() {
    let (a, two) = (shape(1, 1, 1, 37), shape(2, 2, 2, 100));
    let mut s = bare();
    let sp1 = s.insert(ModuleKind::Splitter, 0).unwrap().module;
    let sp2 = s.insert(ModuleKind::Splitter, 1).unwrap().module;
    let ma = s.insert_ext(a, on(), 2).unwrap().module;
    let m2 = s.insert_ext(two, on(), 3).unwrap().module;
    let mx = s.insert(ModuleKind::Mixer, 4).unwrap().module;
    let p = &mut s.patch;
    // sp1.a > sp2.a > A > two.in1 > mixer.in1; sp2.b > two.in2; sp1.b > mixer.in2;
    // two's second output > mixer.in3
    p.connect(sp2.output(SPLITTER_OUT_B), m2.input(1)).unwrap();
    p.connect(sp1.output(SPLITTER_OUT_B), mx.input(1)).unwrap();
    p.connect(m2.output(1), mx.input(2)).unwrap();
    assert_eq!(p.source(m2.input(0)), Some(ma.output(0)));
    let mut inner = inverter(100);
    let both: Process = Box::new(move |v, io| {
        inner(v, io)?;
        let (first, second) = io.outputs.split_at_mut(1);
        for (to, from) in second[0].iter_mut().zip(&first[0]) {
            to.copy_from_slice(&from.map(|x| x * 4.0));
        }
        Ok(())
    });
    let (one, _) = fake(&info(a), inverter(37));
    let (sum, _) = fake(&info(two), both);
    let mut rack = MasterRack::with_ext(s, slots([one, sum])).unwrap();
    assert_eq!(rack.latency_samples(), 137);
    let mut x = vec![0.0; 1000];
    x[200] = 0.0625;
    x[203] = -0.125;
    // `two` gives -(-x + x): make the paths differ to see both
    let out = run(&mut rack, &x, 97);
    assert_eq!(out, late(&x, 137, 1.0), "the module's own paths cancel out");
    // without A's inverted path only in2 is left: -x, and -4x from the second output
    s.patch.disconnect(m2.input(0)).unwrap();
    let mut inner = inverter(100);
    let both: Process = Box::new(move |v, io| {
        inner(v, io)?;
        let (first, second) = io.outputs.split_at_mut(1);
        second[0] = first[0];
        Ok(())
    });
    let (sum, _) = fake(&info(two), both);
    let mut set = ExtSlots::default();
    set[m2.inst as usize] = Some(sum);
    let mut rack = MasterRack::with_ext(s, set).unwrap();
    assert_eq!(rack.latency_samples(), 100);
    assert_eq!(run(&mut rack, &x, 97), late(&x, 100, -1.0));
}

#[test]
fn a_path_over_the_limit_is_refused() {
    let big = |id| shape(id, 1, 1, 4096);
    let mut s = row(&[big(1)]);
    let before = s;
    let full = Err(PatchError::LatencyFull);
    assert_eq!(s.insert_ext(big(2), on(), 1), full);
    assert_eq!(s, before, "refused: nothing changed");
    // 3904 more is the limit exactly
    assert_eq!(MAX_PATH_LATENCY, 4096 + 3904);
    s.insert_ext(shape(3, 1, 1, 3904), on(), 1).unwrap();
    assert!(RunPlan::compile(&s.patch).is_ok());
    let with_limiter = s.insert(ModuleKind::Limiter, 0).map(|_| ());
    assert_eq!(with_limiter, Err(PatchError::LatencyFull));
    // beside each other they fit; a cable from one into the other does not
    let mut p = RackPatch::empty();
    let a = p.place_ext(big(1), 0).unwrap();
    let b = p.place_ext(big(2), 0).unwrap();
    assert!(RunPlan::compile(&p).is_ok());
    let before = p;
    let joined = p.connect(a.output(0), b.input(0));
    assert_eq!(joined, Err(PatchError::LatencyFull));
    assert_eq!(p, before);
    // nor one into the KEY IN of an ORB-ClassComp before the other: its audio would wait
    let cc = p.insert(ModuleKind::ClassComp, 0).unwrap().module;
    p.connect(cc.output(0), b.input(0)).unwrap_or_else(|_| {
        p.disconnect_output(cc.output(0));
        p.connect(cc.output(0), b.input(0)).unwrap();
    });
    let before = p;
    let keyed = p.connect(a.output(0), cc.key_in().unwrap());
    assert_eq!(keyed, Err(PatchError::LatencyFull));
    assert_eq!(p, before);
    // the longest path there can be, through the longest lines
    let x = tone(20_000);
    let (sa, sb) = (big(1), shape(3, 1, 1, 3904));
    let mut s = row(&[sa, sb]);
    let sp = s.insert(ModuleKind::Splitter, 0).unwrap().module;
    let mx = s.insert(ModuleKind::Mixer, 3).unwrap().module;
    s.patch
        .connect(sp.output(SPLITTER_OUT_B), mx.input(1))
        .unwrap();
    let (a, _) = fake(&info(sa), inverter(4096));
    let (b, _) = fake(&info(sb), inverter(3904));
    let mut rack = MasterRack::with_ext(s, slots([a, b])).unwrap();
    assert_eq!(rack.latency_samples(), MAX_PATH_LATENCY);
    assert_eq!(run(&mut rack, &x, 1024), late(&x, MAX_PATH_LATENCY, 2.0));
}

#[test]
fn a_denormal_does_not_leave_the_module() {
    let a = shape(1, 1, 1, 0);
    let (first, _) = fake(
        &info(a),
        Box::new(|_, io| {
            for ch in &mut io.outputs[0] {
                ch.fill(-1e-310);
            }
            Ok(())
        }),
    );
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    let b = shape(2, 1, 1, 0);
    let (second, _) = fake(
        &info(b),
        Box::new(move |_, io| {
            kept.lock().unwrap().push(io.inputs[0][1][io.frames - 1]);
            Ok(())
        }),
    );
    let mut rack = MasterRack::with_ext(row(&[a, b]), slots([first, second])).unwrap();
    run(&mut rack, &tone(100), 50);
    let seen = seen.lock().unwrap();
    assert!(seen.len() == 4 && seen.iter().all(|x| x.to_bits() == 0));
}

// ---- faults -------------------------------------------------------------------------------------

fn trap(_: &mut ExtIo) -> Result<(), ExtFault> {
    Err(ExtFault::Trap)
}

fn put_out(io: &mut ExtIo, x: f64) -> Result<(), ExtFault> {
    io.outputs[0][1][io.frames - 1] = x;
    Ok(())
}

/// AC #4: from the slice that fails on, the dry signal at the module's delay, reached over 64
/// samples without a jump.
#[test]
fn a_fault_leaves_the_dry_signal_in_time() {
    type End = fn(&mut ExtIo) -> Result<(), ExtFault>;
    let ways: [(End, ExtFault); 8] = [
        (trap, ExtFault::Trap),
        (|_| Err(ExtFault::OutOfFuel), ExtFault::OutOfFuel),
        (|_| Err(ExtFault::Returned(-7)), ExtFault::Returned(-7)),
        (|io| put_out(io, f64::NAN), ExtFault::NotFinite),
        (|io| put_out(io, f64::INFINITY), ExtFault::NotFinite),
        (|io| put_out(io, f64::NEG_INFINITY), ExtFault::NotFinite),
        (|io| put_out(io, 1e300), ExtFault::NotFinite),
        (
            |io| {
                put_out(io, f64::NAN)?;
                Err(ExtFault::Trap)
            },
            ExtFault::Trap,
        ),
    ];
    let x = tone(4000);
    let quiet = max_step(&x);
    for (end, fault) in ways {
        for latency in [0, 50, 1000] {
            let a = shape(1, 1, 1, latency);
            let (slot, log) = fake(&info(a), failing(latency, 60, end));
            let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
            let out = run(&mut rack, &x, SLICE);
            let at = 60 * SLICE;
            let (wet, dry) = (late(&x, latency, -1.0), late(&x, latency, 1.0));
            assert_eq!(out[..at], wet[..at], "{fault:?} {latency}");
            assert_eq!(out[at + SWAP_FADE..], dry[at + SWAP_FADE..]);
            // a step of the fade is at most pi/128 of what it goes over, 1.0 here
            assert!(max_step(&out) < quiet + 0.025, "{}", max_step(&out));
            assert_eq!(rack.latency_samples(), latency, "the timeline stays");
            assert_eq!(stop_of(&rack, 0), Some(ExtReason::Fault(fault)));
            assert_eq!(log.lock().unwrap().calls, 61, "not called again");
        }
    }
}

/// A module that fails before its first sample is dry from the start.
#[test]
fn a_fault_in_reset_or_controls_leaves_the_dry_signal() {
    let x = tone(1000);
    let a = shape(1, 1, 1, 20);
    for in_reset in [true, false] {
        let mut module = Fake {
            log: Shared::default(),
            values: Vec::new(),
            on_reset: Ok(()),
            on_controls: Ok(()),
            process: Box::new(|_, _| panic!("called after its fault")),
        };
        let bad = Err(ExtFault::Returned(3));
        if in_reset {
            module.on_reset = bad;
        } else {
            module.on_controls = bad;
        }
        let slot = ExtSlot::new(&info(a), Box::new(module)).unwrap();
        let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
        assert_eq!(run(&mut rack, &x, 100), late(&x, 20, 1.0));
        let reason = ExtReason::Fault(ExtFault::Returned(3));
        assert_eq!(stop_of(&rack, 0), Some(reason));
    }
}

/// AC #4: a knob moved while the module sounds, which `controls` does not take.
#[test]
fn a_fault_in_controls_while_it_runs_fades_to_the_dry_signal() {
    /// Its input upside down, until its control goes above 0.5.
    struct Picky(Arc<Mutex<Vec<&'static str>>>);
    impl ExtModule for Picky {
        fn reset(&mut self) -> Result<(), ExtFault> {
            Ok(())
        }
        fn controls(&mut self, values: &[f64], _: u64) -> Result<(), ExtFault> {
            self.0.lock().unwrap().push("controls");
            if values[0] > 0.5 {
                Err(ExtFault::Trap)
            } else {
                Ok(())
            }
        }
        fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
            self.0.lock().unwrap().push("process");
            for (out, x) in io.outputs[0].iter_mut().zip(io.inputs[0]) {
                for (out, x) in out[..io.frames].iter_mut().zip(x) {
                    *out = -x;
                }
            }
            Ok(())
        }
    }
    let a = shape(1, 1, 1, 0);
    let mut i = info(a);
    i.controls = vec![ControlSpec::SWITCH];
    let log = Arc::new(Mutex::new(Vec::new()));
    let slot = ExtSlot::new(&i, Box::new(Picky(log.clone()))).unwrap();
    let mut s = row(&[a]);
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let x = [0.25; 256];
    assert_eq!(run(&mut rack, &x, 128), [-0.25; 256]);
    s.ext[0] = Some(ExtSettings::new(true, &[1.0]));
    rack.update(RackUpdate::new(s).unwrap());
    let before = log.lock().unwrap().len();
    let out = run(&mut rack, &x, 128);
    assert_eq!(stop_of(&rack, 0), Some(ExtReason::Fault(ExtFault::Trap)));
    assert_eq!(
        log.lock().unwrap()[before..],
        ["controls"],
        "one call, the last"
    );
    assert!(
        (out[0] + 0.25).abs() < 1e-3,
        "from where it was: {}",
        out[0]
    );
    assert!(out.windows(2).all(|w| w[1] >= w[0]));
    assert!(max_step(&out) < 0.02, "{}", max_step(&out));
    assert_eq!(out[64..], x[64..], "dry after the fade");
}

/// AC #4: the module on the other path, and the built-in ones, do not notice.
#[test]
fn a_fault_changes_no_other_module() {
    let (a, b) = (shape(1, 1, 1, 64), shape(2, 1, 1, 10));
    let mut s = bare();
    s.banks[0].limiter.enabled = true;
    let sp = s.insert(ModuleKind::Splitter, 0).unwrap().module;
    s.insert_ext(a, on(), 1).unwrap();
    let mx = s.insert(ModuleKind::Mixer, 2).unwrap().module;
    let lim = s.insert(ModuleKind::Limiter, 3).unwrap().module;
    let mb = s.patch.place_ext(b, 0).unwrap();
    s.ext[mb.inst as usize] = Some(on());
    s.patch
        .connect(sp.output(SPLITTER_OUT_B), mb.input(0))
        .unwrap();
    s.patch.connect(mb.output(0), mx.input(1)).unwrap();
    assert!(s.patch.contains(lim));
    let x = tone(6000);
    let go = |bad: Process| {
        let (sa, _) = fake(&info(a), bad);
        let (sb, log) = fake(&info(b), inverter(10));
        let mut rack = MasterRack::with_ext(s, slots([sa, sb])).unwrap();
        let out = run(&mut rack, &x, 100);
        assert_eq!(stop_of(&rack, 1), None);
        let heard = log.lock().unwrap().out.clone();
        (out, heard, rack.latency_samples())
    };
    let (good, heard, latency) = go(inverter(64));
    let (bad, heard_bad, latency_bad) = go(failing(64, 40, trap));
    assert_eq!(heard, heard_bad);
    assert_eq!(latency, latency_bad);
    assert!(bad.iter().all(|x| x.is_finite()));
    // until the slice of the fault, and again once the failed one would have come out dry
    let at = 4 * 100 * 40 / 16;
    assert_eq!(good[..at], bad[..at]);
    assert_ne!(good, bad);
}

/// A stopped module stays so when it is switched, when the rack is and when the song changes;
/// a new instance starts again.
#[test]
fn a_stopped_module_waits_for_a_new_instance() {
    let a = shape(1, 1, 1, 0);
    let mut s = row(&[a]);
    let (slot, log) = fake(&info(a), failing(0, 3, trap));
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    rack.song_ticks = 960.0;
    let x = tone(2048);
    run(&mut rack, &x, 32);
    let stop = ExtStop {
        reason: ExtReason::Fault(ExtFault::Trap),
        ticks: 960.0,
    };
    let stopped = ExtStatus::Stopped(stop);
    assert_eq!(rack.meters.modules.ext[0].status, stopped);
    for on in [false, true] {
        s.ext[0].as_mut().unwrap().active = on;
        rack.update(RackUpdate::new(s).unwrap());
        assert_eq!(run(&mut rack, &x, 256)[1024..], x[1024..]);
    }
    for on in [false, true] {
        s.active = on;
        rack.update(RackUpdate::new(s).unwrap());
        assert_eq!(run(&mut rack, &x, 256)[1024..], x[1024..]);
        assert_eq!(rack.meters.modules.ext[0].status, stopped);
    }
    rack.reset();
    assert_eq!(rack.meters.modules.ext[0].status, stopped);
    run(&mut rack, &x, 256);
    assert_eq!(log.lock().unwrap().calls, 4);
    while rack.take_spent().is_some() {}
    // the new one comes in by the duck, and the old box comes back
    let (slot, _) = fake(&info(a), inverter(0));
    rack.update(RackUpdate::with_ext(s, slots([slot])).unwrap());
    assert!(rack.swap_pending());
    let out = run(&mut rack, &x, 256);
    assert_eq!(out[2 * SWAP_FADE..], late(&x, 0, -1.0)[2 * SWAP_FADE..]);
    assert_eq!(rack.meters.modules.ext[0].status, ExtStatus::Ready);
    let old = rack.take_spent().unwrap().into_ext();
    assert!(old[0].as_ref().unwrap().stop.is_some());
    assert!(rack.take_spent().is_none());
}

// ---- the panel and the CV cables ----------------------------------------------------------------

fn controls() -> Vec<ControlSpec> {
    let knob = ControlSpec {
        kind: Kind::Continuous,
        min: -10.0,
        max: 10.0,
        ..ControlSpec::SWITCH
    };
    let steps = ControlSpec {
        kind: Kind::Stepped { steps: 6 },
        max: 5.0,
        ..ControlSpec::SWITCH
    };
    vec![knob, ControlSpec::SWITCH, steps, knob]
}

#[test]
fn the_module_hears_of_what_changed() {
    let mut i = info(shape(1, 1, 1, 0));
    i.controls = controls();
    let (slot, log) = fake(&i, inverter(0));
    let mut s = bare();
    // out of range, between steps and not a number: brought into the range
    let panel = ExtSettings::new(true, &[50.0, 0.7, 2.4, f64::NAN]);
    s.insert_ext(i.shape, panel, 0).unwrap();
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let x = tone(256);
    run(&mut rack, &x, 32);
    let first = |v: f64| controls()[3].snap(v);
    let start = vec![10.0, 1.0, 2.0, first(f64::NAN)];
    assert_eq!(log.lock().unwrap().controls, [(start.clone(), 0b1111)]);
    s.ext[0].as_mut().unwrap().controls[2] = 4.0;
    rack.update(RackUpdate::new(s).unwrap());
    assert!(!rack.swap_pending(), "a knob ducks nothing");
    run(&mut rack, &x, 32);
    run(&mut rack, &x, 32);
    let mut then = start.clone();
    then[2] = 4.0;
    assert_eq!(log.lock().unwrap().controls[1..], [(then, 0b0100)]);
}

fn cable(out: usize, to: ExtControl, trim: f32) -> RackCvCable {
    RackCvCable {
        from: CvSource::first(CvOutput::from_index(out).unwrap()),
        to: ExtParam {
            slot: 0,
            control: to,
        }
        .into(),
        trim,
    }
}

/// AC #5: the three kinds of control, against [`ControlSpec::apply_cv`] with the LFO's meter.
#[test]
fn a_cable_moves_every_kind_of_control() {
    let mut i = info(shape(1, 1, 1, 0));
    i.controls = controls();
    let (slot, log) = fake(&i, inverter(0));
    let mut s = bare();
    s.insert(ModuleKind::Lfo, 0).unwrap();
    let panel = ExtSettings::new(true, &[-2.0, 0.0, 1.0, 3.0]);
    s.insert_ext(i.shape, panel, 1).unwrap();
    s.banks[0].lfo.lfo[0].on = true;
    s.banks[0].lfo.lfo[0].rate_hz = 5.0;
    let trims = [0.5, 1.0, -1.0];
    for (k, &trim) in trims.iter().enumerate() {
        s.cv.plug(cable(k, ExtControl::Nth(k as u8), trim)).unwrap();
    }
    // a control the module does not have: the cable does nothing
    s.cv.plug(cable(5, ExtControl::Nth(40), 1.0)).unwrap();
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let specs = controls();
    let mut holds = [CvHold::default(); 3];
    let x = tone(LFO_BLOCK);
    let mut seen = vec![Vec::new(); 3];
    for _ in 0..400 {
        run(&mut rack, &x, LFO_BLOCK);
        let lfo = rack.meters.modules.lfo[0];
        assert!(lfo.cv[5].is_none());
        let values = log.lock().unwrap().controls.last().unwrap().0.clone();
        assert_eq!(values[3], 3.0, "no cable: the panel's");
        for k in 0..3 {
            // LFO 1's first three outputs are the same
            let cv = f64::from(lfo.out[0]);
            let trim = f64::from(trims[k]);
            let want = specs[k].apply_cv(panel.controls[k], cv, trim, &mut holds[k]);
            assert!((values[k] - want).abs() < 1e-5, "{k}: {} {want}", values[k]);
            let m = lfo.cv[k].unwrap();
            assert_eq!(m.norm, specs[k].to_norm(values[k]) as f32, "control {k}");
            assert_eq!(m.to, cable(k, ExtControl::Nth(k as u8), 0.0).to);
            seen[k].push(values[k]);
        }
    }
    let distinct = |k: usize| {
        let mut v = seen[k].clone();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    assert!(distinct(0).len() > 50, "a knob moves smoothly");
    assert_eq!(distinct(1), [0.0, 1.0]);
    let steps = distinct(2);
    assert!(
        steps.len() >= 2 && steps.iter().all(|v| v.fract() == 0.0),
        "{steps:?}"
    );
    // pulled out: the panel's values again
    for k in 0..3 {
        s.cv.unplug_input(cable(k, ExtControl::Nth(k as u8), 0.0).to);
    }
    rack.update(RackUpdate::new(s).unwrap());
    run(&mut rack, &x, LFO_BLOCK);
    let last = log.lock().unwrap().controls.last().unwrap().0.clone();
    assert_eq!(last, [-2.0, 0.0, 1.0, 3.0]);
}

/// AC #5: a cable on the ON switch: the module runs and rests at the LFO's rate, starts anew each
/// time, and the audio stays in time.
#[test]
fn a_cable_switches_the_module() {
    let a = shape(1, 1, 1, 40);
    let (slot, log) = fake(&info(a), inverter(40));
    let mut s = bare();
    s.insert(ModuleKind::Lfo, 0).unwrap();
    s.insert_ext(a, ExtSettings::new(false, &[]), 1).unwrap();
    s.banks[0].lfo.lfo[0].on = true;
    s.banks[0].lfo.lfo[0].rate_hz = 5.0;
    s.cv.plug(cable(0, ExtControl::Active, 1.0)).unwrap();
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    assert_eq!(rack.latency_samples(), 40, "in the path while cabled");
    let x = tone(44_100);
    let out = run(&mut rack, &x, 1024);
    let (wet, dry) = (late(&x, 40, -1.0), late(&x, 40, 1.0));
    let count = |to: &[f32]| out.iter().zip(to).filter(|(a, b)| a == b).count();
    let (on, off) = (count(&wet), count(&dry));
    assert!(on > 15_000 && off > 15_000, "{on} {off}");
    assert!(on + off > 44_100 - 3_000, "{on} {off}");
    assert!(max_step(&out) < max_step(&x) + 0.026, "{}", max_step(&out));
    let log = log.lock().unwrap();
    assert!((4..=6).contains(&log.resets), "{}", log.resets);
    assert!(log.calls < 44_100 / SLICE * 3 / 4);
}

/// The panel's switch: the module leaves with its latency, and comes back.
#[test]
fn the_panels_switch_takes_the_module_out_of_the_path() {
    let a = shape(1, 1, 1, 300);
    let (slot, log) = fake(&info(a), inverter(300));
    let mut s = row(&[a]);
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let x = tone(8192);
    run(&mut rack, &x, 1024);
    s.ext[0].as_mut().unwrap().active = false;
    rack.update(RackUpdate::new(s).unwrap());
    assert_eq!(rack.latency_samples(), 0);
    assert_eq!(run(&mut rack, &x, 1024)[2048..], x[2048..]);
    let calls = log.lock().unwrap().calls;
    run(&mut rack, &x, 1024);
    assert_eq!(log.lock().unwrap().calls, calls, "off: not called");
    s.ext[0].as_mut().unwrap().active = true;
    rack.update(RackUpdate::new(s).unwrap());
    let out = run(&mut rack, &x, 1024);
    assert_eq!(out[2048..], late(&x, 300, -1.0)[2048..]);
    assert_eq!(log.lock().unwrap().resets, 2);
}

// ---- the overload guard
// ---------------------------------------------------------------------------

/// A row of modules, one per cost in nanoseconds, with a clock or without.
fn costly<const N: usize>(ns: [u64; N], clock: bool) -> MasterRack {
    let shapes: Vec<ExtShape> = (0..N as u32).map(|i| shape(i, 1, 1, 0)).collect();
    let mut i = 0;
    let set = ns.map(|ns| {
        i += 1;
        fake(&info(shapes[i - 1]), worker(ns)).0
    });
    let mut rack = MasterRack::with_ext(row(&shapes), slots(set)).unwrap();
    if clock {
        rack.set_clock(Some(now));
    }
    rack
}

fn slice(rack: &mut MasterRack) -> Vec<f32> {
    run(rack, &[0.25; SLICE], SLICE)
}

/// AC #8, #12.
#[test]
fn a_module_far_too_slow_stops_in_slice_6() {
    let mut g = Guard::default();
    for _ in 1..5 {
        assert_eq!(g.add(0, 40_000_000), None);
        g.end_of_slice(SLICE);
    }
    assert_eq!(g.add(0, 40_000_000), None);
    assert_eq!(g.debt, 197_097_508);

    let mut rack = costly([40_000_000], true);
    for k in 1..=6 {
        assert_eq!(stop_of(&rack, 0), None, "before slice {k}");
        assert_eq!(
            slice(&mut rack),
            [-0.25; SLICE],
            "slice {k} is the module's"
        );
        if k == 5 {
            assert_eq!(rack.ext.guard.debt, 197_097_508 - 725_623);
        }
    }
    assert_eq!(stop_of(&rack, 0), Some(ExtReason::Guard));
    let load = rack.meters.modules.ext[0].load.unwrap();
    assert!((load - 55.125).abs() < 1e-3, "40 ms in 0.7256: {load}");
    assert_eq!(rack.ext.guard.debt, 0);
    let fade = [slice(&mut rack), slice(&mut rack)].concat();
    assert!(
        (fade[0] + 0.25).abs() < 1e-3,
        "from where it was: {}",
        fade[0]
    );
    assert!(fade.windows(2).all(|w| w[1] >= w[0]));
    assert_eq!(slice(&mut rack), [0.25; SLICE], "dry");
    assert_eq!(rack.meters.modules.ext[0].load, Some(0.0));
}

/// AC #9: the one that used the most stops, not the one that went over.
#[test]
fn the_module_that_used_the_most_stops() {
    let ns = [300_000, 400_000, 300_000];
    let mut g = Guard::default();
    for k in 1..=727 {
        assert_eq!(g.add(0, ns[0]), None);
        assert_eq!(g.add(1, ns[1]), None);
        if k == 727 {
            assert_eq!(g.debt + ns[2], 200_197_702);
        }
        assert_eq!(g.add(2, ns[2]), (k == 727).then_some(1));
        g.end_of_slice(SLICE);
    }
    let mut rack = costly(ns, true);
    for _ in 1..=726 {
        slice(&mut rack);
    }
    assert_eq!([0, 1, 2].map(|m| stop_of(&rack, m)), [None; 3]);
    assert_eq!(slice(&mut rack), [-0.25; SLICE], "its last output is kept");
    let want = [None, Some(ExtReason::Guard), None];
    assert_eq!([0, 1, 2].map(|m| stop_of(&rack, m)), want);
    for _ in 0..10_000 {
        slice(&mut rack);
    }
    assert_eq!([0, 1, 2].map(|m| stop_of(&rack, m)), want);
}

/// AC #10: a computer that slept, and a rack at 96 % of the time there is.
#[test]
fn one_long_call_or_a_full_load_stops_nothing() {
    let a = shape(0, 1, 1, 0);
    let mut call = 0;
    let mut inner = inverter(0);
    let sleeper: Process = Box::new(move |v, io| {
        call += 1;
        spend(if call == 500 { 3_000_000_000 } else { 100_000 });
        inner(v, io)
    });
    let (slot, _) = fake(&info(a), sleeper);
    let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
    rack.set_clock(Some(now));
    let mut most = 0;
    for _ in 0..5_000 {
        slice(&mut rack);
        most = most.max(rack.ext.guard.debt);
    }
    assert_eq!(stop_of(&rack, 0), None);
    assert_eq!(most, GUARD_CAP - 725_623);
    let mut rack = costly([350_000, 350_000], true);
    for _ in 0..10_000 {
        slice(&mut rack);
    }
    assert_eq!([0, 1].map(|m| stop_of(&rack, m)), [None; 2]);
    assert_eq!(rack.ext.guard.debt, 0);
}

/// AC #11: an export has no clock.
#[test]
fn an_export_stops_nothing_for_its_time() {
    let mut rack = costly([40_000_000], false);
    for _ in 0..100 {
        assert_eq!(slice(&mut rack), [-0.25; SLICE]);
    }
    assert_eq!(stop_of(&rack, 0), None);
    assert_eq!(rack.meters.modules.ext[0].load, None);

    let a = shape(1, 1, 1, 333);
    let mut slow = inverter(333);
    let (slot, _) = fake(
        &info(a),
        Box::new(move |v, io| {
            spend(40_000_000);
            slow(v, io)
        }),
    );
    let s = row(&[a]);
    let samples: Vec<i16> = (0..6000).map(|i| (i % 200) * 50).collect();
    let (out, meters) = process_interleaved_f32_ext(
        &s,
        slots([slot]),
        &samples,
        &[],
        [&[]; 4],
        SongTransport::default(),
    );
    // moved back by the latency: in time with the song
    let want: Vec<f32> = samples.iter().map(|&x| -f32::from(x) / 32768.0).collect();
    assert_eq!(out, want);
    assert_eq!(meters[0].status, ExtStatus::Ready);
    // the other way, without instances, is this one with none
    let t = SongTransport::default();
    let out = process_interleaved_f32_routed(&s, &samples, &[], [&[]; 4], t);
    assert_eq!(out, want.iter().map(|x| -x).collect::<Vec<_>>());
    // a module that fails says so at the end
    let (slot, _) = fake(&info(a), failing(333, 5, trap));
    let (out, meters) = process_interleaved_f32_ext(&s, slots([slot]), &samples, &[], [&[]; 4], t);
    assert_eq!(out.len(), samples.len());
    assert!(matches!(meters[0].status, ExtStatus::Stopped(_)));
}

/// A clock that stands still or goes backwards during a call counts no time for it.
#[test]
fn a_clock_that_does_not_go_forward_stops_nothing() {
    for back in [0, 1_000_000_000] {
        let a = shape(0, 1, 1, 0);
        let mut inner = inverter(0);
        let process: Process = Box::new(move |v, io| {
            NOW.set(NOW.get() - back);
            inner(v, io)
        });
        let (slot, _) = fake(&info(a), process);
        let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
        NOW.set(u64::MAX);
        rack.set_clock(Some(now));
        for _ in 0..1000 {
            assert_eq!(slice(&mut rack), [-0.25; SLICE]);
        }
        assert_eq!(stop_of(&rack, 0), None);
        assert_eq!(rack.ext.guard.debt, 0);
        assert_eq!(rack.meters.modules.ext[0].load, Some(0.0));
        NOW.set(0);
    }
}

/// An instance off, with inputs that come at different times: its main input waits for the
/// other one, and is not changed.
#[test]
fn a_module_that_is_off_passes_its_aligned_main_input() {
    let (a, b) = (shape(1, 1, 1, 100), shape(2, 2, 1, 50));
    let mut s = bare();
    let sp = s.insert(ModuleKind::Splitter, 0).unwrap().module;
    let mb = s
        .insert_ext(b, ExtSettings::new(false, &[]), 1)
        .unwrap()
        .module;
    let ma = s.patch.place_ext(a, 0).unwrap();
    s.ext[ma.inst as usize] = Some(on());
    let mut cable = |from, to| s.patch.connect(from, to).unwrap();
    cable(sp.output(SPLITTER_OUT_B), ma.input(0));
    cable(ma.output(0), mb.input(1));
    let mut set = ExtSlots::default();
    set[ma.inst as usize] = Some(fake(&info(a), inverter(100)).0);
    set[mb.inst as usize] = Some(fake(&info(b), inverter(50)).0);
    let mut rack = MasterRack::with_ext(s, set).unwrap();
    assert_eq!(rack.latency_samples(), 100);
    let x = tone(2000);
    assert_eq!(run(&mut rack, &x, 333), late(&x, 100, 1.0));
}

#[test]
fn the_guard_forgets() {
    let mut g = Guard::default();
    g.add(3, 90_000_000);
    g.add(5, 50_000_000);
    g.forget(3);
    assert_eq!((g.debt, g.used[3], g.used[5]), (50_000_000, 0, 50_000_000));
    // paid off: nobody owes anything
    for _ in 0..69 {
        g.end_of_slice(SLICE);
    }
    assert_eq!((g.debt, g.used[5]), (0, 0));
    // the lowest slot of two that used as much
    let mut g = Guard::default();
    for m in [7, 2, 7] {
        assert_eq!(g.add(m, 60_000_000), None);
    }
    assert_eq!(g.add(2, 60_000_000), Some(2));
    // a module that fails leaves its debt behind it
    let a = shape(1, 1, 1, 0);
    let mut inner = failing(0, 2, trap);
    let (slot, _) = fake(
        &info(a),
        Box::new(move |v, io| {
            spend(50_000_000);
            inner(v, io)
        }),
    );
    let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
    rack.set_clock(Some(now));
    for _ in 0..3 {
        slice(&mut rack);
    }
    assert_eq!(stop_of(&rack, 0), Some(ExtReason::Fault(ExtFault::Trap)));
    assert_eq!(rack.ext.guard.debt, 0);
}

// ---- coming and going, the meters and the transport
// -------------------------------------------------

/// Every instance that goes in comes out once.
#[test]
fn the_boxes_come_back() {
    let (a, b) = (shape(1, 1, 1, 0), shape(2, 1, 1, 0));
    let mut rack = MasterRack::with_settings(bare()).unwrap();
    while rack.take_spent().is_some() {}
    let x = tone(1024);
    run(&mut rack, &x, 256);
    // A comes in; before the rack takes it, B is put in too, without sending A again
    let one = row(&[a]);
    let two = row(&[a, b]);
    let (sa, log_a) = fake(&info(a), inverter(0));
    rack.update(RackUpdate::with_ext(one, slots([sa])).unwrap());
    assert!(rack.take_spent().is_none(), "the rack holds it");
    let (sb, log_b) = fake(&info(b), inverter(0));
    let mut set = ExtSlots::default();
    set[1] = Some(sb);
    rack.update(RackUpdate::with_ext(two, set).unwrap());
    let old = rack.take_spent().expect("the first update").into_ext();
    assert!(old.iter().all(Option::is_none), "A goes on in the second");
    let out = run(&mut rack, &x, 256);
    assert_eq!(out[128..], x[128..], "two inverters");
    assert!(log_a.lock().unwrap().calls > 0 && log_b.lock().unwrap().calls > 0);
    let empty = rack.take_spent().expect("the second update").into_ext();
    assert!(empty.iter().all(Option::is_none));
    // a knob in between keeps the instances
    rack.update(RackUpdate::new(two).unwrap());
    assert!(rack.take_spent().is_some());
    // A leaves: its box comes back when the rack has let go of it, B starts from no new reset
    let mut left = two;
    left.remove(ModuleRef::ext(0)).unwrap();
    rack.update(RackUpdate::new(left).unwrap());
    assert!(rack.take_spent().is_none());
    let out = run(&mut rack, &x, 256);
    assert_eq!(out[128..], late(&x, 0, -1.0)[128..]);
    let gone = rack.take_spent().unwrap().into_ext();
    assert_eq!(gone[0].as_ref().unwrap().shape(), a);
    assert!(gone[1].is_none());
    assert_eq!(log_b.lock().unwrap().resets, 1);
    // an instance sent in vain: undone before the rack took it
    let (sa, log_a) = fake(&info(a), inverter(0));
    let mut again = left;
    again.insert_ext(a, on(), 0).unwrap();
    rack.update(RackUpdate::with_ext(again, slots([sa])).unwrap());
    rack.update(RackUpdate::new(left).unwrap());
    let mut back = 0;
    while let Some(u) = rack.take_spent() {
        back += u.into_ext().iter().flatten().count();
    }
    assert_eq!(back, 1);
    assert_eq!(log_a.lock().unwrap().resets, 0);
    // a song change takes in what waits
    rack.update(RackUpdate::new(bare()).unwrap());
    rack.reset();
    let gone = rack.take_spent().unwrap().into_ext();
    assert_eq!(gone[1].as_ref().unwrap().shape(), b);
    assert_eq!(run(&mut rack, &x, 256), x);
}

/// Another module in the same slot is not the old one's instance.
#[test]
fn a_slot_does_not_keep_another_modules_instance() {
    let a = shape(1, 1, 1, 0);
    let (slot, _) = fake(&info(a), inverter(0));
    let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
    let x = tone(1024);
    for other in [shape(2, 1, 1, 0), shape(1, 1, 1, 9)] {
        rack.set_settings(row(&[other])).unwrap();
        assert_eq!(run(&mut rack, &x, 100), x);
        assert_eq!(rack.meters.modules.ext[0].status, ExtStatus::Absent);
    }
}

/// POWER off and on, and a song change: the module starts over, once.
#[test]
fn power_and_a_song_change_start_the_module_over() {
    let a = shape(1, 1, 1, 100);
    let mut s = row(&[a]);
    let (slot, log) = fake(&info(a), inverter(100));
    let mut rack = MasterRack::with_ext(s, slots([slot])).unwrap();
    let x = tone(2048);
    run(&mut rack, &x, 512);
    for on in [false, true] {
        s.active = on;
        rack.update(RackUpdate::new(s).unwrap());
        run(&mut rack, &x, 512);
    }
    assert_eq!(log.lock().unwrap().resets, 2);
    rack.reset();
    run(&mut rack, &x, 512);
    assert_eq!(log.lock().unwrap().resets, 3);
}

#[test]
fn the_meters_hold_over_the_call_and_are_numbers() {
    let mut i = info(shape(1, 1, 1, 0));
    i.meters = vec![ExtHold::Max, ExtHold::Last, ExtHold::Last, ExtHold::Max];
    let mut call = 0;
    let process: Process = Box::new(move |_, io| {
        call += 1;
        assert_eq!(io.meters.len(), 4);
        // the loudest is the call's second slice, and below 0 a maximum is still one
        io.meters[0] = [1.0, 5.0, 2.0][(call - 1) % 3] - 10.0;
        io.meters[1] = call as f64;
        io.meters[2] = f64::NAN;
        io.meters[3] = 1e300;
        Ok(())
    });
    let (slot, _) = fake(&i, process);
    let mut rack = MasterRack::with_ext(row(&[i.shape]), slots([slot])).unwrap();
    run(&mut rack, &tone(96), 96);
    let m = rack.meters.modules.ext[0];
    assert_eq!(m.values[..4], [-5.0, 3.0, 0.0, f32::MAX]);
    assert_eq!(m.load, None);
}

#[test]
fn the_module_knows_where_the_song_is() {
    let a = shape(1, 1, 1, 0);
    let (slot, log) = fake(&info(a), inverter(0));
    let mut rack = MasterRack::with_ext(row(&[a]), slots([slot])).unwrap();
    rack.song_tempo = 120_000;
    rack.song_ticks = 1000.0;
    rack.transport_playing = true;
    run(&mut rack, &tone(100), 100);
    rack.transport_playing = false;
    run(&mut rack, &tone(32), 32);
    let log = log.lock().unwrap();
    let t = &log.transport;
    assert_eq!(t.len(), 5);
    assert!(t[..4].iter().all(|t| t.playing && t.tempo == 120.0));
    // 120 beats a minute are 384 ticks a second
    let per_slice = 384.0 * SLICE as f64 / SAMPLE_RATE;
    for (k, t) in t[..4].iter().enumerate() {
        let want = 1000.0 + k as f64 * per_slice;
        assert!((t.ticks - want).abs() < 1e-3, "{k}: {} {want}", t.ticks);
    }
    assert_eq!((t[4].playing, t[4].ticks), (false, 1000.0));
}

/// Everything at once, in calls of odd sizes: no sample is ever other than a finite one, and
/// nothing panics.
#[test]
fn a_rack_of_failing_modules_goes_on() {
    let mut s = bare();
    s.insert(ModuleKind::Lfo, 0).unwrap();
    let mut set = ExtSlots::default();
    let mut shapes = Vec::new();
    for k in 0..12 {
        let shape = shape(k as u32, k % 5, 1 + k % 2, 100 * (k % 4));
        let at = s.patch.len();
        let m = s.insert_ext(shape, on(), at).unwrap().module;
        let mut i = info(shape);
        i.controls = controls();
        let (late, at) = (100 * (k % 4), 40 * k + 7);
        let process = if k % 2 == 0 {
            failing(late, at, trap)
        } else {
            failing(late, at, |io| put_out(io, f64::NAN))
        };
        set[m.inst as usize] = Some(fake(&i, process).0);
        shapes.push(shape);
    }
    s.banks[0].lfo.lfo[0].on = true;
    s.banks[0].lfo.lfo[0].rate_hz = 9.0;
    s.cv.plug(cable(0, ExtControl::Active, 1.0)).unwrap();
    let mut rack = MasterRack::with_ext(s, set).unwrap();
    let x = tone(40_000);
    let mut o = 0;
    for (k, n) in [1, 7, 33, 64, 1024, 333, 0, 2, 31]
        .iter()
        .cycle()
        .enumerate()
    {
        if o + n > x.len() {
            break;
        }
        let (mut l, mut r) = (x[o..o + n].to_vec(), x[o..o + n].to_vec());
        rack.process_stereo(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        if k % 9 == 4 {
            s.reorder(ModuleRef::ext((k / 9 % 12) as u8), k % 12)
                .unwrap();
            rack.update(RackUpdate::new(s).unwrap());
            while rack.take_spent().is_some() {}
        }
        o += n;
    }
    let stopped = (0..12).filter(|&m| stop_of(&rack, m).is_some()).count();
    assert!(stopped >= 9, "{stopped}");
}

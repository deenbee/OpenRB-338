//! The routing modules' tests (task-213, docs/modular_rack.md 1.5, 3.3, 4 and 5): the splitter
//! and the 4-channel mixer as module kinds within the limits, auto-routed on their main ports;
//! the mixer's exact sum and exact zero; the plan with parallel paths; and the latency where
//! paths join: at the mixer's inputs, at each ORB-ClassComp's key, and for the export (the
//! worked example of 5.5).

use super::tests::{m, program, quiet_bank, same_bits, settings};
use super::*;
use crate::master_rack::CvOutput;
use crate::master_rack::ext::ExtPaths;
use crate::master_rack::params::ParamId;
use crate::master_rack::{
    CvCable, KeySource, LOOKAHEAD_SAMPLES, MIXER_OFF_DB, MasterRack, MixerChannel, SongTransport,
    Timeline, process_interleaved_f32, process_interleaved_f32_keyed,
};

use ModuleKind as K;

/// The timeline of a rack without third-party modules.
fn timeline(plan: &RunPlan, s: &RackSettings, cv: &RackCvPatch) -> Timeline {
    Timeline::new(plan, &s.banks, cv, ExtPaths::default())
}

/// Pulls every audio cable of `p` out.
fn unplug_all(p: &mut RackPatch) {
    for (_, to) in p.cables().collect::<Vec<_>>() {
        p.disconnect(to);
    }
}

/// The rack's output over `l` and `r` with the key buses `k808` and `k909`, in calls of
/// `call` frames.
fn run(rack: &mut MasterRack, input: [&[f32]; 4], call: usize) -> (Vec<f32>, Vec<f32>) {
    let [l, r, k808, k909] = input;
    let (mut l, mut r) = (l.to_vec(), r.to_vec());
    let n = l.len();
    let mut o = 0;
    while o < n {
        let e = (o + call).min(n);
        rack.process_stereo_keyed(&mut l[o..e], &mut r[o..e], Some([&k808[o..e], &k909[o..e]]));
        o = e;
    }
    (l, r)
}

/// `n` frames of silence with `value` at frame `at`.
fn impulse(n: usize, at: usize, value: f32) -> Vec<f32> {
    let mut v = vec![0.0; n];
    v[at] = value;
    v
}

/// The frames of `x` that are not zero, with their values.
fn nonzero(x: &[f32]) -> Vec<(usize, f32)> {
    x.iter()
        .enumerate()
        .filter(|&(_, &v)| v != 0.0)
        .map(|(i, &v)| (i, v))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The kinds and the patch

/// AC #1: the splitter (1 to 2) and the mixer (4 to 1) are movable kinds of 4 copies each,
/// counted in the 24; a full rack with every splitter compiles and runs.
#[test]
fn the_splitter_and_the_mixer_are_kinds_within_the_limits() {
    assert_eq!((K::Splitter.inputs(), K::Splitter.outputs()), (1, 2));
    assert_eq!((K::Mixer.inputs(), K::Mixer.outputs()), (4, 1));
    assert_eq!(K::Splitter.unit(), None);
    assert_eq!(K::Mixer.unit(), Some(Unit::Mixer));
    assert!(K::MOVABLE.contains(&K::Splitter) && K::MOVABLE.contains(&K::Mixer));
    assert!(!K::Splitter.is_fixed() && !K::Mixer.is_fixed());
    assert_eq!((K::Splitter.latency(), K::Mixer.latency()), (0, 0));
    let mut p = RackPatch::default();
    for kind in [K::Splitter, K::Mixer] {
        for inst in 0..MAX_COPIES as u8 {
            assert_eq!(p.insert(kind, 0).unwrap().module, m(kind, inst));
        }
        assert_eq!(p.insert(kind, 0), Err(PatchError::KindFull));
    }
    // 10 + 8 = 18: six more fill the rack
    for kind in [K::Eq, K::Eq, K::Vinyl, K::Rotary, K::Limiter, K::Saturation] {
        p.insert(kind, p.len()).unwrap();
    }
    assert_eq!(p.len(), MAX_MODULES);
    assert_eq!(p.insert(K::Stereo, 0), Err(PatchError::RackFull));
    let plan = RunPlan::compile(&p).unwrap();
    let bufs: usize = plan.steps().iter().map(|s| s.module.kind.outputs()).sum();
    assert!(bufs <= MAX_BUFS, "{bufs}");
    let mut rack = MasterRack::with_settings(settings(p, quiet_bank())).unwrap();
    let (l, r, k) = program(2_000);
    let (out, _) = run(&mut rack, [&l, &r, &k, &k], 333);
    // splitters and mixers in series at 0 dB: the program, unchanged
    same_bits("a chain of splitters and mixers", &out, &l);
}

/// AC #1: insert, remove and move use the main ports (`out_a`, `in1`); the signal goes to two
/// places only through the splitter; the examples of docs/modular_rack.md 4 with a splitter.
#[test]
fn the_splitter_and_the_mixer_auto_route_on_their_main_ports() {
    let mut p = RackPatch::default();
    let (vinyl, bitcrush, limiter) = (m(K::Vinyl, 0), m(K::Bitcrush, 0), m(K::Limiter, 0));
    // a splitter between ORB-Vinyl and F38-BCSH goes into the cable, by `out_a`
    let r = p
        .insert(K::Splitter, p.position(bitcrush).unwrap())
        .unwrap();
    let sp = r.module;
    assert!(!r.skipped_in && !r.skipped_out);
    assert_eq!(p.source(sp.input(0)), Some(vinyl.output(0)));
    assert_eq!(p.source(bitcrush.input(0)), Some(sp.output(SPLITTER_OUT_A)));
    assert_eq!(p.target(sp.output(SPLITTER_OUT_B)), None);
    // a mixer below it goes into `splitter.out_a -> bitcrush.in`, by `in1`
    let mx = p
        .insert(K::Mixer, p.position(bitcrush).unwrap())
        .unwrap()
        .module;
    assert_eq!(p.source(mx.input(0)), Some(sp.output(SPLITTER_OUT_A)));
    assert_eq!(p.source(bitcrush.input(0)), Some(mx.output(0)));
    // the second path by hand: `out_b` into `in2`; one cable per output, one per input
    p.connect(sp.output(SPLITTER_OUT_B), mx.input(1)).unwrap();
    assert_eq!(
        p.connect(vinyl.output(0), mx.input(2)),
        Err(PatchError::OutputTaken)
    );
    assert_eq!(
        p.connect(sp.output(SPLITTER_OUT_B), mx.input(2)),
        Err(PatchError::OutputTaken)
    );
    let key909 = ModuleRef::MASTER_IN.output(MASTER_IN_KEY909);
    assert_eq!(p.connect(key909, mx.input(1)), Err(PatchError::InputTaken));
    p.connect(key909, mx.input(3)).unwrap();
    assert_eq!(
        p.connect(sp.output(2), mx.input(2)),
        Err(PatchError::NoSuchPort)
    );
    assert_eq!(p.connect(key909, mx.input(4)), Err(PatchError::NoSuchPort));
    // the mixer's output feeds the chain down to the limiter: the limiter into `in3` would
    // close a loop
    let out = p.disconnect_output(limiter.output(0)).unwrap();
    assert_eq!(
        p.connect(limiter.output(0), mx.input(2)),
        Err(PatchError::Cycle)
    );
    p.connect(limiter.output(0), out).unwrap();
    let plan = RunPlan::compile(&p).unwrap();
    assert_eq!(plan.steps().iter().filter(|s| s.module == mx).count(), 1);
    // removing the mixer heals `in1`'s source into its output's target; `in2`..`in4` come off
    p.remove(mx).unwrap();
    assert_eq!(p.source(bitcrush.input(0)), Some(sp.output(SPLITTER_OUT_A)));
    assert_eq!(p.target(sp.output(SPLITTER_OUT_B)), None);
    assert_eq!(p.target(key909), None);
    // removing the splitter heals `in` into `out_a`'s target: today's chain again
    p.remove(sp).unwrap();
    let want: Vec<_> = RackPatch::default().cables().collect();
    assert_eq!(p.cables().collect::<Vec<_>>(), want);

    // docs/modular_rack.md 4: `vinyl.out -> splitter.in`, `splitter.out_a -> bitcrush.in` and
    // `splitter.out_b -> mixer.in2` by hand; an EQ inserted between the vinyl and the splitter
    // goes into `vinyl.out -> splitter.in`, the splitter's cables untouched
    let mut p = RackPatch::default();
    let at = p.position(bitcrush).unwrap();
    let sp = p.insert(K::Splitter, at).unwrap().module;
    let mx = p.insert(K::Mixer, p.len()).unwrap().module;
    p.connect(sp.output(SPLITTER_OUT_B), mx.input(1)).unwrap();
    let eq2 = p.insert(K::Eq, p.position(sp).unwrap()).unwrap().module;
    assert_eq!(eq2, m(K::Eq, 1));
    assert_eq!(p.source(eq2.input(0)), Some(vinyl.output(0)));
    assert_eq!(p.source(sp.input(0)), Some(eq2.output(0)));
    assert_eq!(p.source(bitcrush.input(0)), Some(sp.output(SPLITTER_OUT_A)));
    assert_eq!(p.source(mx.input(1)), Some(sp.output(SPLITTER_OUT_B)));
}

/// The machines (docs/modular_rack.md 13): in every rack, fixed, without a cable, and no edit
/// of the modules gives them one.
#[test]
fn the_machines_are_fixed_and_never_cabled_by_themselves() {
    let kinds: Vec<K> = K::MOVABLE.into_iter().collect();
    for mut p in [RackPatch::default(), RackPatch::empty()] {
        for c in 0..MACHINES {
            let k = ModuleRef::machine(c);
            assert!(p.contains(k) && k.kind.is_fixed() && k.kind.unit().is_none());
            assert_eq!((k.kind.inputs(), k.kind.outputs()), (0, 1));
            assert_eq!(p.remove(k), Err(PatchError::Fixed));
            assert_eq!(p.move_to(k, 0), Err(PatchError::Fixed));
            assert_eq!(p.reorder(k, 0), Err(PatchError::Fixed));
            assert_eq!(p.place_unrouted(k), Err(PatchError::Fixed));
            assert!(!p.modules().contains(&k));
        }
        assert_eq!(p.insert(K::Machine, 0), Err(PatchError::Fixed));
        for step in 0..60usize {
            let at = step * 7 % (p.len() + 1);
            match step % 3 {
                0 | 1 => drop(p.insert(kinds[step % kinds.len()], at)),
                _ if !p.is_empty() => {
                    let k = p.modules()[at.min(p.len() - 1)];
                    if step % 2 == 0 {
                        p.move_to(k, step % p.len()).unwrap();
                    } else {
                        p.remove(k).unwrap();
                    }
                }
                _ => {}
            }
            assert_eq!(p.machines(), [false; MACHINES], "step {step}");
        }
    }
}

/// A machine's cable obeys the rules of the others, and adds nothing to the plan but a source.
#[test]
fn a_machine_is_a_source_of_the_plan() {
    let (mut p, mx) = mixer_patch();
    let before = RunPlan::compile(&p).unwrap();
    let a = ModuleRef::machine(0).output(0);
    assert_eq!(p.connect(a, mx.input(0)), Err(PatchError::InputTaken));
    p.disconnect(mx.input(2)).unwrap();
    let free = RunPlan::compile(&p).unwrap();
    p.connect(a, mx.input(2)).unwrap();
    let mut two = p;
    two.disconnect(mx.input(3)).unwrap();
    assert_eq!(two.connect(a, mx.input(3)), Err(PatchError::OutputTaken));
    assert_eq!(p.machines(), [true, false, false, false]);
    assert!(p.is_heard(ModuleRef::machine(0)) && !p.is_heard(ModuleRef::machine(1)));
    let plan = RunPlan::compile(&p).unwrap();
    let step = plan.steps().iter().find(|s| s.module == mx).unwrap();
    assert_eq!(step.inputs[2], Some((MACHINE_STEP, 0)));
    // the steps and their buffers are the same: such a change needs no duck
    assert_eq!(plan.steps().len(), before.steps().len());
    assert!(plan.differs_in_machines_only(&free) && free.differs_in_machines_only(&plan));
    // but one that puts another source in the machine's place does
    assert!(!plan.differs_in_machines_only(&before));
    p.disconnect(mx.input(2)).unwrap();
    p.connect(ModuleRef::machine(1).output(0), mx.input(2))
        .unwrap();
    let other = RunPlan::compile(&p).unwrap();
    assert!(!plan.differs_in_machines_only(&other));
}

/// Taking away the mixer the four machines go into leaves the rack with the mix, and them in
/// it; a unit in a machine's cable leaves the cable.
#[test]
fn removing_what_a_machine_goes_into_silences_nothing() {
    let mut p = RackPatch::empty();
    let mx = p.insert(K::Mixer, 0).unwrap().module;
    p.disconnect(mx.input(0)).unwrap();
    for c in 0..MACHINES {
        p.connect(ModuleRef::machine(c).output(0), mx.input(c as u8))
            .unwrap();
    }
    let eq = p.insert(K::Eq, 0).unwrap().module;
    // ORB-EQ1 went into the cable of the first one (MIX OUT is free: rule 3)
    assert_eq!(p.source(eq.input(0)), Some(ModuleRef::machine(0).output(0)));
    assert_eq!(p.machines(), [true; MACHINES]);
    p.remove(eq).unwrap();
    assert_eq!(p.source(mx.input(0)), Some(ModuleRef::machine(0).output(0)));
    p.remove(mx).unwrap();
    assert_eq!(p.machines(), [false; MACHINES]);
    assert_eq!(
        p.source(ModuleRef::MASTER_OUT.input(0)),
        Some(ModuleRef::MASTER_IN.output(MASTER_IN_MIX))
    );
}

/// Where machine 0 goes and what of it the plan hears, over the ways its cable can take to a
/// KEY IN, to the audio and to nowhere (task-283, docs/modular_rack.md 15).
#[test]
fn a_machine_that_only_feeds_key_ins_stays_in_the_mix() {
    let out = |m: ModuleRef| m.output(0);
    let a = out(ModuleRef::machine(0));
    // ORB-ClassComp #1 in the audio, two more, ORB-EQ1, SPLITTER and MIXER with no cable
    let mut p = RackPatch::empty();
    let cc = p.insert(K::ClassComp, 0).unwrap().module;
    let loose = |p: &mut RackPatch, k: K, n: u8| {
        let m = ModuleRef::new(k, n);
        p.place_unrouted(m).unwrap();
        m
    };
    let cc2 = loose(&mut p, K::ClassComp, 1);
    let eq = loose(&mut p, K::Eq, 0);
    let sp = loose(&mut p, K::Splitter, 0);
    let mx = loose(&mut p, K::Mixer, 0);
    let ext = p
        .place_ext(
            ExtShape::new(crate::master_rack::ExtId(1), 2, 1, 0).unwrap(),
            0,
        )
        .unwrap();
    let [k1, k2] = [cc, cc2].map(|c| c.key_in().unwrap());
    let end = ModuleRef::MASTER_OUT.input(0);
    type Cables = Vec<(PortRef, PortRef)>;
    let ways: Vec<(&str, Cables, Route, bool)> = vec![
        ("no cable", vec![], Route::Mix, false),
        ("a KEY IN", vec![(a, k1)], Route::Tap, true),
        (
            "an audio input",
            vec![(a, eq.input(0))],
            Route::Direct,
            false,
        ),
        (
            "ORB-EQ1 to a KEY IN",
            vec![(a, eq.input(0)), (out(eq), k1)],
            Route::Tap,
            true,
        ),
        (
            "two KEY INs",
            vec![(a, sp.input(0)), (sp.output(0), k1), (sp.output(1), k2)],
            Route::Tap,
            true,
        ),
        (
            "a KEY IN and a free output of the SPLITTER",
            vec![(a, sp.input(0)), (sp.output(1), k1)],
            Route::Tap,
            true,
        ),
        (
            "a KEY IN and a dead end",
            vec![
                (a, sp.input(0)),
                (sp.output(0), k1),
                (sp.output(1), eq.input(0)),
            ],
            Route::Direct,
            true,
        ),
        (
            "a KEY IN and the audio of a compressor that only feeds a KEY IN",
            vec![
                (a, sp.input(0)),
                (sp.output(0), k2),
                (sp.output(1), cc2.input(0)),
                (out(cc2), k1),
            ],
            Route::Tap,
            true,
        ),
        // a third-party module's inputs are all audio: its manifest does not mark a key
        (
            "a third-party module",
            vec![(a, ext.input(1))],
            Route::Direct,
            false,
        ),
        (
            "a third-party module to a KEY IN",
            vec![(a, ext.input(1)), (out(ext), k1)],
            Route::Tap,
            true,
        ),
    ];
    for (what, cables, route, tap) in ways {
        let mut p = p;
        for (from, to) in cables {
            p.connect(from, to).unwrap();
        }
        assert_eq!(p.routes()[0], route, "{what}");
        assert!(!p.is_heard(ModuleRef::machine(0)), "{what}");
        let plan = RunPlan::compile(&p).unwrap();
        assert_eq!((plan.routes(), plan.taps()[0]), (p.routes(), tap), "{what}");
        // the KEYs and the switches change none of it
        let mut s = RackSettings {
            active: true,
            patch: p,
            ..RackSettings::default()
        };
        s.banks[0].classcomp.enabled = false;
        assert_eq!(s.direct(), p.routes(), "{what}");
        s.active = false;
        assert_eq!(s.direct(), [Route::Mix; MACHINES], "{what}");
    }
    // the KEY IN and the audio both: out of the mix, and the KEY IN hears it straight
    p.disconnect(end).unwrap();
    p.connect(out(mx), end).unwrap();
    p.connect(out(cc), mx.input(0)).unwrap();
    p.connect(a, sp.input(0)).unwrap();
    p.connect(sp.output(0), k1).unwrap();
    p.connect(sp.output(1), mx.input(1)).unwrap();
    assert_eq!(p.routes()[0], Route::Direct);
    assert!(p.is_heard(ModuleRef::machine(0)));
    let plan = RunPlan::compile(&p).unwrap();
    let step = |m| plan.steps().iter().find(|s| s.module == m).unwrap().inputs;
    assert_eq!(step(cc)[CLASSCOMP_KEY_IN as usize], Some((TAP_STEP, 0)));
    assert_eq!(step(sp)[0], Some((MACHINE_STEP, 0)));
}

/// A loop through a KEY IN is a loop: refused, and nothing changes.
#[test]
fn a_loop_through_a_key_in_is_refused() {
    let mut p = RackPatch::empty();
    let cc = p.insert(K::ClassComp, 0).unwrap().module;
    let sp = p.insert(K::Splitter, 1).unwrap().module;
    let key = cc.key_in().unwrap();
    let before = p;
    assert_eq!(p.connect(sp.output(1), key), Err(PatchError::Cycle));
    assert_eq!(p, before);
    p.disconnect_output(cc.output(0));
    assert_eq!(p.connect(cc.output(0), key), Err(PatchError::Cycle));
    // from before the compressor it is none
    p.insert(K::Splitter, 0).unwrap();
    let first = ModuleRef::new(K::Splitter, 1);
    assert_eq!(p.connect(first.output(1), key), Ok(()));
}

/// A KEY IN is cabled by hand only: no drop, move, reorder or removal plugs one or opens its
/// cable, and it goes with its module, unless from the new place it would close a loop.
#[test]
fn the_key_in_is_cabled_by_hand_and_stays_with_its_module() {
    let key808 = ModuleRef::MASTER_IN.output(MASTER_IN_KEY808);
    let mut s = RackSettings::default();
    let cc = ModuleRef::new(K::ClassComp, 0);
    let key = cc.key_in().unwrap();
    assert_eq!(s.patch.source(key), None);
    s.patch.connect(key808, key).unwrap();
    let was = RackPatch::default();
    assert!(s.follow_key_ins(&was) && s.banks[0].classcomp.key_in);
    for k in [K::Eq, K::Splitter, K::Mixer, K::ClassComp] {
        for pos in 0..=s.patch.len() {
            let mut t = s;
            let r = t.insert(k, pos).unwrap();
            assert_eq!(t.patch.source(key), Some(key808), "{k:?} at {pos}");
            let mine = r.module.key_in().and_then(|i| t.patch.source(i));
            assert_eq!(mine, None, "{k:?} at {pos}");
            t.remove(r.module).unwrap();
            assert_eq!(t.patch.modules(), s.patch.modules(), "{k:?} at {pos}");
            assert_eq!(cables(&t.patch), cables(&s.patch), "{k:?} at {pos}");
        }
    }
    for pos in 0..s.patch.len() {
        for up in [false, true] {
            let mut t = s;
            if up {
                t.reorder(cc, pos).unwrap();
            } else {
                assert!(!t.move_to(cc, pos).unwrap().skipped_key);
            }
            assert_eq!(t.patch.source(key), Some(key808), "to {pos}");
            assert!(t.banks[0].classcomp.key_in);
        }
    }
    // away with it, its cable goes; the KEY goes back
    let mut t = s;
    t.remove(cc).unwrap();
    assert_eq!(t.patch.target(key808), None);
    assert!(!t.banks[0].classcomp.key_in);

    // a splitter above feeds the KEY IN; moved above it, the compressor feeds the splitter
    let mut t = RackSettings {
        patch: RackPatch::empty(),
        ..RackSettings::default()
    };
    let sp = t.insert(K::Splitter, 0).unwrap().module;
    let cc = t.insert(K::ClassComp, 1).unwrap().module;
    let was = t.patch;
    t.patch.connect(sp.output(1), key).unwrap();
    t.follow_key_ins(&was);
    let r = t.move_to(cc, 0).unwrap();
    assert!(r.skipped_key && !r.skipped_in && !r.skipped_out);
    assert_eq!(t.patch.source(key), None);
    assert!(!t.banks[0].classcomp.key_in);
    assert_eq!(t.patch.target(cc.output(0)), Some(sp.input(0)));
    assert!(t.patch.is_heard(ModuleRef::MASTER_IN));
}

/// Around cables that only listen, no drop, move or removal leaves a module silent without a
/// word: a splitter with one output in a KEY IN and the other free, in the module below, in
/// another one, and with a module on the way to the KEY IN.
#[test]
fn the_auto_route_goes_around_the_key_cables() {
    let mi = ModuleRef::MASTER_IN;
    let mo = ModuleRef::MASTER_OUT.input(0);
    // MASTER IN > splitter, then ORB-ClassComp, an EQ and a STEREO, without cables between them
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let cc = p.insert(K::ClassComp, 1).unwrap().module;
    let eq = p.insert(K::Eq, 2).unwrap().module;
    let st = p.insert(K::Stereo, 3).unwrap().module;
    for to in [cc.input(0), eq.input(0), st.input(0), mo] {
        p.disconnect(to);
    }
    let key = cc.key_in().unwrap();
    let (a, b) = (sp.output(0), sp.output(1));
    let with = |new: &[(PortRef, PortRef)]| {
        let mut p = p;
        for &(from, to) in new {
            p.connect(from, to).unwrap();
        }
        p
    };
    let drop = |p: &RackPatch, pos| {
        let mut p = *p;
        let r = p.insert(K::Vinyl, pos).unwrap();
        (p, r, r.module)
    };

    // OUT A in the KEY IN and OUT B in a module that is not the one below: no output is free, so
    // nothing changes, and it is said
    let far = with(&[(a, key), (b, st.input(0)), (st.output(0), mo)]);
    let (q, r, m) = drop(&far, 1);
    assert!(r.no_output && !r.skipped_in && !r.skipped_out && r.opened.is_none());
    assert_eq!(cables(&q), cables(&far));
    assert_eq!((q.source(m.input(0)), q.target(m.output(0))), (None, None));
    // the same with a move
    let mut q = far;
    let loose = q.insert(K::Vinyl, 4).unwrap().module;
    let r = q.move_to(loose, 1).unwrap();
    assert!(r.no_output);
    assert_eq!(cables(&q), cables(&far));

    // OUT B in the module below: into that cable
    let near = with(&[(a, key), (b, cc.input(0)), (cc.output(0), mo)]);
    let (q, r, m) = drop(&near, 1);
    assert_eq!(r.opened, Some((b, cc.input(0))));
    assert!(!r.no_output && q.is_heard(m) && q.is_heard(mi));

    // OUT B free: the splitter only feeds the KEY IN, and the module takes that output
    let free = with(&[(a, key), (cc.output(0), mo)]);
    let (q, r, m) = drop(&free, 1);
    assert!(!r.no_output && r.opened.is_none());
    assert_eq!(q.source(m.input(0)), Some(b));
    assert_eq!(q.target(m.output(0)), Some(cc.input(0)));
    assert!(q.is_heard(mi) && q.source(key) == Some(a));
    // also through a module on the way to the KEY IN, whose cable is not opened
    let through = with(&[(a, eq.input(0)), (eq.output(0), key), (cc.output(0), mo)]);
    let (q, r, m) = drop(&through, 1);
    assert!(!r.no_output && r.opened.is_none());
    assert_eq!(q.source(m.input(0)), Some(b));
    assert_eq!(q.source(eq.input(0)), Some(a));

    // the mix straight in the KEY IN: the KEY OUTs are no way out for it
    let mut mix = RackPatch::empty();
    let cc = mix.insert(K::ClassComp, 0).unwrap().module;
    mix.disconnect(cc.input(0));
    mix.connect(mi.output(0), key).unwrap();
    let (q, r, _) = drop(&mix, 0);
    assert!(r.no_output);
    assert_eq!(cables(&q), cables(&mix));

    // the splitter goes, or moves: its input takes the audio's cable, not the KEY IN's
    for (what, p, to) in [
        ("far", &far, st.input(0)),
        ("near", &near, cc.input(0)),
        ("the KEY IN alone", &free, key),
    ] {
        let mut q = *p;
        q.remove(sp).unwrap();
        assert_eq!(q.source(to), Some(mi.output(0)), "{what}");
        assert_eq!(q.is_heard(mi), !to.is_key(), "{what}");
        if !to.is_key() {
            let mut q = *p;
            let r = q.move_to(sp, 3).unwrap();
            assert!(!r.no_output && q.is_heard(mi), "{what}");
        }
    }
    let both = with(&[
        (a, eq.input(0)),
        (eq.output(0), key),
        (b, cc.input(0)),
        (cc.output(0), mo),
    ]);
    let mut q = both;
    q.remove(sp).unwrap();
    assert_eq!(q.source(cc.input(0)), Some(mi.output(0)));
}

/// Over many racks with hand-made cables, key ones too: a module that comes in or moves has its
/// input and output cabled, or what is missing is said; one that comes in takes no other input's
/// cable; and none closes a loop.
#[test]
fn the_auto_route_says_every_cable_that_is_missing() {
    let kinds = [K::Splitter, K::ClassComp, K::Eq, K::Mixer, K::Splitter];
    let mut seed = 1u32;
    let mut rnd = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let (mut none, mut keyed) = (0, 0);
    for run in 0..60 {
        let mut p = RackPatch::empty();
        for k in kinds {
            p.insert(k, rnd(p.len() + 1)).unwrap();
        }
        let mut outs = vec![ModuleRef::MASTER_IN.output(0)];
        let mut ins = vec![ModuleRef::MASTER_OUT.input(0)];
        outs.extend((0..2).map(|k| ModuleRef::machine(k).output(0)));
        for &m in p.modules() {
            outs.extend((0..p.outputs(m)).map(|i| m.output(i as u8)));
            ins.extend((0..p.inputs(m)).map(|i| m.input(i as u8)));
        }
        for &to in &ins {
            p.disconnect(to);
        }
        for _ in 0..40 {
            let _ = p.connect(outs[rnd(outs.len())], ins[rnd(ins.len())]);
        }
        keyed += usize::from(p.cables().any(|(_, to)| to.is_key()));
        let mut said = |r: Routed, q: &RackPatch| {
            let m = r.module;
            none += usize::from(r.no_output);
            let input = q.source(m.input(0)).is_some() || r.skipped_in || r.no_output;
            let out = (0..q.outputs(m)).any(|i| q.target(m.output(i as u8)).is_some());
            assert!(input, "{run}: {r:?} {:?}", cables(q));
            assert!(
                out || r.skipped_out || r.no_output,
                "{run}: {r:?} {:?}",
                cables(q)
            );
            RunPlan::compile(q).unwrap();
        };
        for pos in 0..=p.len() {
            for k in [K::Vinyl, K::Splitter, K::ClassComp] {
                let mut q = p;
                let r = q.insert(k, pos).unwrap();
                said(r, &q);
                if r.no_output {
                    assert_eq!(cables(&q), cables(&p), "{run}");
                }
                for &to in &ins {
                    assert!(p.source(to).is_none() || q.source(to).is_some(), "{run}");
                }
            }
        }
        for &m in p.modules() {
            for pos in 0..p.len() {
                let mut q = p;
                let r = q.move_to(m, pos).unwrap();
                said(r, &q);
            }
            let mut q = p;
            q.remove(m).unwrap();
            RunPlan::compile(&q).unwrap();
        }
    }
    assert!(none > 20 && keyed > 30, "{none} {keyed}");
}

/// A mixer of machines goes: the mix takes its place, by the splitter's free output if the other
/// one only listens, and no machine is lost.
#[test]
fn a_removed_mixer_gives_its_place_to_the_mix_past_a_key_cable() {
    let mi = ModuleRef::MASTER_IN;
    let mo = ModuleRef::MASTER_OUT.input(0);
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let cc = p.insert(K::ClassComp, 1).unwrap().module;
    let mx = p.insert(K::Mixer, 2).unwrap().module;
    p.disconnect(cc.input(0));
    p.disconnect(mx.input(0));
    p.connect(sp.output(0), cc.key_in().unwrap()).unwrap();
    for k in 0..2 {
        let from = ModuleRef::machine(k).output(0);
        p.connect(from, mx.input(k as u8)).unwrap();
    }
    p.remove(mx).unwrap();
    assert_eq!(p.source(mo), Some(sp.output(1)));
    assert!(p.is_heard(mi));
    assert_eq!(p.machines(), [false; MACHINES]);
}

/// The KEY follows the cable: IN when it comes, the position from before when it goes; a hand on
/// the selector in between stays until then.
#[test]
fn the_key_selector_follows_the_cable() {
    let mut s = RackSettings::default();
    let key = ModuleRef::new(K::ClassComp, 0).key_in().unwrap();
    let plug = |s: &mut RackSettings, from: Option<PortRef>| {
        let was = s.patch;
        s.patch.disconnect(key);
        if let Some(from) = from {
            s.patch.connect(from, key).unwrap();
        }
        s.follow_key_ins(&was)
    };
    let at = |s: &RackSettings| (s.banks[0].classcomp.key_in, s.banks[0].classcomp.key);
    s.banks[0].classcomp.key = KeySource::Tr909;
    assert!(plug(&mut s, Some(ModuleRef::machine(0).output(0))));
    assert_eq!(at(&s), (true, KeySource::Tr909));
    // the cable from another machine
    s.banks[0].classcomp.key_in = false;
    assert!(!plug(&mut s, Some(ModuleRef::machine(1).output(0))));
    assert_eq!(at(&s), (false, KeySource::Tr909));
    s.banks[0].classcomp.key_in = true;
    assert!(plug(&mut s, None));
    assert_eq!(at(&s), (false, KeySource::Tr909));
}

/// docs/modular_rack.md 4, rule 4, its example as written: ORB-EQ1 above ORB-LIMAX,
/// `limiter.out -> splitter.in` and `splitter.out_a -> eq.in` by hand, the limiter's input
/// free. SATURATION inserted between ORB-EQ1 and ORB-LIMAX gets `eq.out -> saturation.in`, and
/// `saturation.out -> limiter.in`, which would close `limiter -> splitter -> eq -> saturation
/// -> limiter`, is skipped.
#[test]
fn the_cycle_example_with_a_splitter() {
    let mut p = RackPatch::empty();
    let eq = p.insert(K::Eq, 0).unwrap().module;
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    let sp = p.insert(K::Splitter, 2).unwrap().module;
    unplug_all(&mut p);
    p.connect(lim.output(0), sp.input(0)).unwrap();
    p.connect(sp.output(SPLITTER_OUT_A), eq.input(0)).unwrap();
    let r = p.insert(K::Saturation, 1).unwrap();
    assert_eq!((r.skipped_in, r.skipped_out), (false, true));
    assert_eq!(p.source(r.module.input(0)), Some(eq.output(0)));
    assert_eq!(p.source(lim.input(0)), None);
    assert!(RunPlan::compile(&p).is_ok());
}

/// AC #3: Kahn's order with parallel paths: MASTER IN -> splitter, `out_a` -> ORB-EQ1 ->
/// mixer `in1`, `out_b` -> STEREO -> mixer `in2`, mixer -> MASTER OUT, with the rack's order
/// against the cables (the mixer at the top). Of the modules ready, the highest runs first.
#[test]
fn the_plan_runs_parallel_paths_in_topological_order() {
    let mut p = RackPatch::empty();
    let mx = p.insert(K::Mixer, 0).unwrap().module;
    let st = p.insert(K::Stereo, 1).unwrap().module;
    let sp = p.insert(K::Splitter, 2).unwrap().module;
    let eq = p.insert(K::Eq, 3).unwrap().module;
    unplug_all(&mut p);
    for (from, to) in [
        (ModuleRef::MASTER_IN.output(MASTER_IN_MIX), sp.input(0)),
        (sp.output(SPLITTER_OUT_A), eq.input(0)),
        (sp.output(SPLITTER_OUT_B), st.input(0)),
        (eq.output(0), mx.input(0)),
        (st.output(0), mx.input(1)),
        (mx.output(0), ModuleRef::MASTER_OUT.input(0)),
    ] {
        p.connect(from, to).unwrap();
    }
    let plan = RunPlan::compile(&p).unwrap();
    let steps: Vec<_> = plan.steps().iter().map(|s| s.module).collect();
    assert_eq!(
        steps,
        [ModuleRef::MASTER_IN, sp, eq, st, mx, ModuleRef::MASTER_OUT]
    );
    let s = plan.steps();
    assert_eq!(s[1].inputs[0], Some((0, MASTER_IN_MIX)));
    // ORB-EQ1 from the splitter's `out_a`, STEREO from its `out_b`
    assert_eq!(s[2].inputs[0], Some((1, SPLITTER_OUT_A)));
    assert_eq!(s[3].inputs[0], Some((1, SPLITTER_OUT_B)));
    // the mixer: `in1` from ORB-EQ1, `in2` from STEREO, `in3` and `in4` silent
    assert_eq!(s[4].inputs, [Some((2, 0)), Some((3, 0)), None, None]);
    assert_eq!(s[5].inputs[0], Some((4, 0)));
    // each output its own buffer: MASTER IN 3, the splitter 2
    let bases: Vec<u8> = s.iter().map(|s| s.out_base).collect();
    assert_eq!(bases, [0, 3, 5, 6, 7, 8]);

    // in sound: both paths at unity (the units off) sum to twice the program
    let mut rack = MasterRack::with_settings(settings(p, quiet_bank())).unwrap();
    let (l, r, k) = program(5_000);
    let (out_l, out_r) = run(&mut rack, [&l, &r, &k, &k], 1024);
    let twice =
        |x: &[f32]| -> Vec<f32> { x.iter().map(|&v| (v as f64 + v as f64) as f32).collect() };
    same_bits("two paths, left", &out_l, &twice(&l));
    same_bits("two paths, right", &out_r, &twice(&r));
}

// ---------------------------------------------------------------------------------------------
// The mixer

/// A splitter feeding the mixer's `in1` and `in2`, MASTER IN's TR-808 bus into `in3` and its
/// TR-909 bus into `in4`.
fn mixer_patch() -> (RackPatch, ModuleRef) {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let mx = p.insert(K::Mixer, 1).unwrap().module;
    p.connect(sp.output(SPLITTER_OUT_B), mx.input(1)).unwrap();
    p.connect(ModuleRef::MASTER_IN.output(MASTER_IN_KEY808), mx.input(2))
        .unwrap();
    p.connect(ModuleRef::MASTER_IN.output(MASTER_IN_KEY909), mx.input(3))
        .unwrap();
    (p, mx)
}

/// AC #2: at 0 dB and centered the mixer is the exact sum `in1 + in2 + in3 + in4` (f64, in
/// that order); at -60 dB a channel is an exact zero gain (the others' sum, unchanged), also
/// after a glide down and back; PAN is a balance.
#[test]
fn the_mixer_is_an_exact_sum_and_off_is_an_exact_zero() {
    let (p, _) = mixer_patch();
    let n = 60_000;
    let (l, r, k909) = program(n);
    // a TR-808 bus unlike the others
    let k808: Vec<f32> = (0..n).map(|i| ((i as f32) * 0.013).cos() * 0.3).collect();
    let input = [&l[..], &r[..], &k808[..], &k909[..]];
    let sum = |x: &[f32], on: [bool; 4]| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let v = [x[i], x[i], k808[i], k909[i]];
                let mut s = 0.0f64;
                let mut first = true;
                for (v, on) in v.iter().zip(on) {
                    if on {
                        s = if first { *v as f64 } else { s + *v as f64 };
                        first = false;
                    }
                }
                s as f32
            })
            .collect()
    };
    // 0 dB, centered: the exact sum, bit for bit
    let mut rack = MasterRack::with_settings(settings(p, quiet_bank())).unwrap();
    let (out_l, out_r) = run(&mut rack, input, 1024);
    same_bits("the sum, left", &out_l, &sum(&l, [true; 4]));
    same_bits("the sum, right", &out_r, &sum(&r, [true; 4]));
    // channel 2 at -60 dB: an exact zero, the others' sum (equal values: a channel off adds a
    // zero)
    let mut bank = quiet_bank();
    bank.mixer.ch[1].level_db = MIXER_OFF_DB;
    let mut rack = MasterRack::with_settings(settings(p, bank)).unwrap();
    let (out_l, _) = run(&mut rack, input, 333);
    assert_eq!(out_l, sum(&l, [true, false, true, true]));
    // every channel off: silence; below -60 dB is off too
    for c in &mut bank.mixer.ch {
        c.level_db = -60.0;
    }
    bank.mixer.ch[0].level_db = -1e6;
    let mut rack = MasterRack::with_settings(settings(p, bank)).unwrap();
    let (out_l, out_r) = run(&mut rack, input, 1024);
    assert!(out_l.iter().chain(&out_r).all(|&x| x == 0.0));
    // PAN at the right end: the left side off, the right one whole
    let mut bank = quiet_bank();
    bank.mixer.ch[0].pan = 1.0;
    for c in &mut bank.mixer.ch[1..] {
        c.level_db = MIXER_OFF_DB;
    }
    let mut rack = MasterRack::with_settings(settings(p, bank)).unwrap();
    let (out_l, out_r) = run(&mut rack, input, 1024);
    assert!(out_l.iter().all(|&x| x == 0.0));
    assert_eq!(out_r, r);
    // a glide: channel 2 down to -60 dB reaches the exact zero, and back to 0 dB the exact sum
    let mut rack = MasterRack::with_settings(settings(p, quiet_bank())).unwrap();
    // primed at 0 dB
    let short = input.map(|x| &x[..64]);
    run(&mut rack, short, 64);
    rack.settings.banks[0].mixer.ch[1].level_db = MIXER_OFF_DB;
    let (out_l, _) = run(&mut rack, input, 1024);
    let tail = n - 1_000..;
    assert_eq!(
        out_l[tail.clone()],
        sum(&l, [true, false, true, true])[tail.clone()]
    );
    assert!(
        out_l[100] != sum(&l, [true, false, true, true])[100],
        "it glides"
    );
    rack.settings.banks[0].mixer.ch[1].level_db = 0.0;
    let (out_l, _) = run(&mut rack, input, 1024);
    same_bits(
        "back to 0 dB",
        &out_l[tail.clone()],
        &sum(&l, [true; 4])[tail],
    );
    // the gains themselves
    let ch = |level_db, pan| MixerChannel { level_db, pan }.gains();
    assert_eq!(ch(0.0, 0.0), [1.0, 1.0]);
    assert_eq!(ch(MIXER_OFF_DB, 0.3), [0.0, 0.0]);
    assert_eq!(ch(0.0, -1.0), [1.0, 0.0]);
    assert_eq!(ch(0.0, 0.25), [0.75, 1.0]);
    assert_eq!(ch(6.0, 0.0)[0], 10f64.powf(6.0 / 20.0));
}

// ---------------------------------------------------------------------------------------------
// The latency where paths join

/// AC #4: a dry path and a delayed one (ORB-LIMAX below its ceiling: a pure delay of 64) meet
/// at the mixer in time: an impulse comes out as one impulse, the two copies summed, with no
/// comb; the export compensates the 64 and gives it back at its own frame.
#[test]
fn a_dry_and_a_delayed_path_meet_without_a_comb() {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let mx = p.insert(K::Mixer, 1).unwrap().module;
    // the limiter into `splitter.out_a -> mixer.in1`; the dry `out_b` into `in2` by hand
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    assert_eq!(p.source(lim.input(0)), Some(sp.output(SPLITTER_OUT_A)));
    p.connect(sp.output(SPLITTER_OUT_B), mx.input(1)).unwrap();
    let mut bank = quiet_bank();
    bank.limiter.enabled = true;
    let s = settings(p, bank);
    let n = 1_000;
    let at = 100;
    let (l, r) = (impulse(n, at, 0.25), impulse(n, at, -0.125));
    let zero = vec![0.0; n];
    for call in [1024, 7, 32, 333] {
        let mut rack = MasterRack::with_settings(s).unwrap();
        assert_eq!(rack.latency_samples(), LOOKAHEAD_SAMPLES);
        let t = timeline(rack.plan(), &s, &RackCvPatch::default());
        let step = rack
            .plan()
            .steps()
            .iter()
            .position(|s| s.module == mx)
            .unwrap();
        assert_eq!(t.delay[step], [0, 64, 0, 0]);
        let (out_l, out_r) = run(&mut rack, [&l, &r, &zero, &zero], call);
        assert_eq!(nonzero(&out_l), [(at + 64, 0.5)], "call {call}");
        assert_eq!(nonzero(&out_r), [(at + 64, -0.25)], "call {call}");
    }
    // the export: back at its frame
    let samples: Vec<i16> = l
        .iter()
        .zip(&r)
        .flat_map(|(a, b)| [(a * 32_768.0) as i16, (b * 32_768.0) as i16])
        .collect();
    let out = process_interleaved_f32(&s, &samples);
    let (el, er): (Vec<f32>, Vec<f32>) =
        out.as_chunks::<2>().0.iter().map(|f| (f[0], f[1])).unzip();
    assert_eq!(nonzero(&el), [(at, 0.5)]);
    assert_eq!(nonzero(&er), [(at, -0.25)]);
}

/// AC #4: the sidechain key at every ORB-ClassComp is in time with its own input's audio, on
/// parallel paths. With SOLO an ORB-ClassComp outputs the TR-909 key it hears: #1 behind a
/// limiter (`A` = 64) on `out_a`, #2 straight on `out_b` (`A` = 0), the two met at the mixer
/// (`in2` waits 64). A key impulse comes out as one impulse at +64, both copies summed.
#[test]
fn the_key_is_in_time_at_every_classcomp_on_parallel_paths() {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    let cc1 = p.insert(K::ClassComp, 2).unwrap().module;
    let mx = p.insert(K::Mixer, 3).unwrap().module;
    let cc2 = p.insert(K::ClassComp, 4).unwrap().module;
    assert_eq!((cc1.inst, cc2.inst), (0, 1));
    unplug_all(&mut p);
    for (from, to) in [
        (ModuleRef::MASTER_IN.output(MASTER_IN_MIX), sp.input(0)),
        (sp.output(SPLITTER_OUT_A), lim.input(0)),
        (lim.output(0), cc1.input(0)),
        (cc1.output(0), mx.input(0)),
        (sp.output(SPLITTER_OUT_B), cc2.input(0)),
        (cc2.output(0), mx.input(1)),
        (mx.output(0), ModuleRef::MASTER_OUT.input(0)),
    ] {
        p.connect(from, to).unwrap();
    }
    let mut bank = quiet_bank();
    bank.limiter.enabled = true;
    bank.classcomp.enabled = true;
    bank.classcomp.key = KeySource::Tr909;
    bank.classcomp.solo = true;
    let s = settings(p, bank);
    let mut rack = MasterRack::with_settings(s).unwrap();
    let t = timeline(rack.plan(), &s, &RackCvPatch::default());
    let at_step = |mr| {
        rack.plan()
            .steps()
            .iter()
            .position(|s| s.module == mr)
            .unwrap()
    };
    assert_eq!(t.at_input[at_step(cc1)], 64, "#1's key delay");
    assert_eq!(t.at_input[at_step(cc2)], 0, "#2's key delay");
    assert_eq!(t.delay[at_step(mx)], [0, 64, 0, 0]);
    let n = 2_000;
    let key = impulse(n, 300, 0.25);
    let zero = vec![0.0; n];
    let (out_l, out_r) = run(&mut rack, [&zero, &zero, &zero, &key], 333);
    assert_eq!(nonzero(&out_l), [(364, 0.5)]);
    assert_eq!(nonzero(&out_r), [(364, 0.5)]);
}

/// AC #4: the worked example of docs/modular_rack.md 5.5, two parallel paths and the key:
/// `A`, `d` and the latency as its table gives them, the same with ORB-LIMAX #1's ON driven by
/// a CV cable (5.3), and the export dropping exactly the 256 frames of latency.
#[test]
fn the_worked_example_of_the_design() {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let vinyl = p.insert(K::Vinyl, 1).unwrap().module;
    let lim1 = p.insert(K::Limiter, 2).unwrap().module;
    let rot = p.insert(K::Rotary, 3).unwrap().module;
    let mx = p.insert(K::Mixer, 4).unwrap().module;
    let cc = p.insert(K::ClassComp, 5).unwrap().module;
    let lim2 = p.insert(K::Limiter, 6).unwrap().module;
    assert_eq!((lim1.inst, lim2.inst), (0, 1));
    unplug_all(&mut p);
    for (from, to) in [
        (ModuleRef::MASTER_IN.output(MASTER_IN_MIX), sp.input(0)),
        (sp.output(SPLITTER_OUT_A), vinyl.input(0)),
        (vinyl.output(0), mx.input(0)),
        (sp.output(SPLITTER_OUT_B), lim1.input(0)),
        (lim1.output(0), rot.input(0)),
        (rot.output(0), mx.input(1)),
        (mx.output(0), cc.input(0)),
        (cc.output(0), lim2.input(0)),
        (lim2.output(0), ModuleRef::MASTER_OUT.input(0)),
    ] {
        p.connect(from, to).unwrap();
    }
    let mut bank = quiet_bank();
    bank.vinyl.enabled = true;
    bank.rotary.enabled = true;
    bank.limiter.enabled = true;
    bank.classcomp.enabled = true;
    bank.classcomp.key = KeySource::Tr909;
    let mut s = settings(p, bank);
    let plan = RunPlan::compile(&p).unwrap();
    let step = |mr| plan.steps().iter().position(|s| s.module == mr).unwrap();
    let check = |t: &Timeline, d_in2: usize| {
        // `A` at each module's input (its table's column), the key's `d_key = A(cc)`
        for (mr, a) in [
            (sp, 0),
            (vinyl, 0),
            (lim1, 0),
            (rot, 64),
            (mx, 192),
            (cc, 192),
            (lim2, 192),
            (ModuleRef::MASTER_OUT, 256),
        ] {
            assert_eq!(t.at_input[step(mr)], a, "{mr:?}");
        }
        assert_eq!(t.delay[step(mx)], [0, d_in2, 0, 0]);
        assert_eq!(t.latency, 256);
    };
    check(&timeline(&plan, &s, &RackCvPatch::default()), 88);
    assert_eq!(MasterRack::with_settings(s).unwrap().latency_samples(), 256);
    // ORB-LIMAX #1 off on the panel: out of the path, the other path waits less
    let mut off = s;
    off.banks[0].limiter.enabled = false;
    let t = timeline(&plan, &off, &RackCvPatch::default());
    assert_eq!(t.delay[step(mx)], [0, 192 - 40, 0, 0]);
    // ...but driven by a CV cable it stays in the path: `d(Mixer, in2)` stays 88 (5.3)
    let mut cv = RackCvPatch::default();
    cv.plug(CvCable {
        from: CvOutput::from_index(0).unwrap(),
        to: ParamId::from_key("limiter.enabled").unwrap(),
        trim: 0.5,
    })
    .unwrap();
    check(&timeline(&plan, &off, &cv), 88);

    // the export: the live render moved earlier by exactly the latency
    s.banks[1].limiter.boost_db = 3.0;
    let n = 12_000;
    let (l, r, k909) = program(n);
    let samples: Vec<i16> = l
        .iter()
        .zip(&r)
        .flat_map(|(a, b)| [(a * 32_768.0) as i16, (b * 32_768.0) as i16])
        .collect();
    let keys: Vec<[f32; 2]> = k909.iter().map(|&k| [0.0, k]).collect();
    let export = process_interleaved_f32_keyed(&s, &samples, &keys, SongTransport::default());
    assert_eq!(export.len(), 2 * n);
    let pad = |v: Vec<f32>| -> Vec<f32> {
        let mut v = v;
        v.resize(n + 256, 0.0);
        v
    };
    let li = pad(samples
        .iter()
        .step_by(2)
        .map(|&v| v as f32 / 32_768.0)
        .collect());
    let ri = pad(samples
        .iter()
        .skip(1)
        .step_by(2)
        .map(|&v| v as f32 / 32_768.0)
        .collect());
    let k9 = pad(k909.clone());
    let k8 = vec![0.0; n + 256];
    let mut rack = MasterRack::with_settings(s).unwrap();
    let (live_l, live_r) = run(&mut rack, [&li, &ri, &k8, &k9], 4096);
    let (el, er): (Vec<f32>, Vec<f32>) = export
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| (f[0], f[1]))
        .unzip();
    same_bits("export, left", &el, &live_l[256..]);
    same_bits("export, right", &er, &live_r[256..]);
    assert!(el.iter().any(|&x| x != 0.0));
}

// ---------------------------------------------------------------------------------------------
// A move that keeps the cables (task-258)

/// Two parallel paths of different latency into the mixer, a serial tail and a module without
/// cables.
fn parallel_rack() -> (RackSettings, [ModuleRef; 2]) {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let mx = p.insert(K::Mixer, 1).unwrap().module;
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    let sat = ModuleRef::new(K::Saturation, 0);
    p.place_unrouted(sat).unwrap();
    p.connect(sp.output(SPLITTER_OUT_B), sat.input(0)).unwrap();
    p.connect(sat.output(0), mx.input(1)).unwrap();
    p.place_unrouted(ModuleRef::new(K::Eq, 0)).unwrap();
    let mut bank = quiet_bank();
    bank.limiter.enabled = true;
    bank.saturation.enabled = true;
    bank.eq.enabled = true;
    (settings(p, bank), [lim, sat])
}

/// The cables of `p`.
fn cables(p: &RackPatch) -> Vec<(PortRef, PortRef)> {
    p.cables().collect()
}

#[test]
fn a_reorder_changes_the_order_and_no_cable() {
    let (s, [_, sat]) = parallel_rack();
    let mut moved = s;
    moved.reorder(sat, 0).unwrap();
    assert_eq!(moved.patch.position(sat), Some(0));
    assert_eq!(moved.patch.len(), s.patch.len());
    assert_eq!(cables(&moved.patch), cables(&s.patch));
    assert_eq!(moved.cv, s.cv);
    moved.reorder(sat, 99).unwrap();
    assert_eq!(moved.patch.position(sat), Some(s.patch.len() - 1));
    assert!(moved.reorder(ModuleRef::MASTER_OUT, 0).is_err());
    assert!(moved.reorder(ModuleRef::new(K::Vinyl, 0), 0).is_err());
    // a chain in series keeps its plan, so the player swaps nothing
    let chain = RackSettings::default();
    let mut moved = chain;
    moved.reorder(ModuleRef::new(K::Eq, 0), 5).unwrap();
    let plan = |s: &RackSettings| RunPlan::compile(&s.patch).unwrap();
    assert_eq!(plan(&moved), plan(&chain));
}

/// A reorder of parallel paths compiles to the same plan, so the player swaps nothing and not
/// a sample differs, from the start or moved while playing.
#[test]
fn a_reorder_leaves_the_audio_as_it_was() {
    let (s, [lim, sat]) = parallel_rack();
    let n = 8_192;
    let (l, r, k) = program(n);
    let at = 4_096;
    let input = [&l[..], &r[..], &k[..], &k[..]];
    let head = [&l[..at], &r[..at], &k[..at], &k[..at]];
    let tail = [&l[at..], &r[at..], &k[at..], &k[at..]];
    let mut still = MasterRack::with_settings(s).unwrap();
    let (el, er) = run(&mut still, input, 333);
    assert!(el.iter().any(|&x| x != 0.0), "it sounds");
    for (first, second) in [(0, 4), (4, 0), (1, 3), (99, 0)] {
        let mut moved = s;
        moved.reorder(sat, first).unwrap();
        moved.reorder(lim, second).unwrap();
        assert_ne!(moved.patch, s.patch);
        assert_eq!(cables(&moved.patch), cables(&s.patch));
        let update = RackUpdate::new(moved).unwrap();
        assert_eq!(update.plan, *still.plan(), "{first} {second}");

        let mut fresh = MasterRack::with_settings(moved).unwrap();
        assert_eq!(fresh.latency_samples(), still.latency_samples());
        let (bl, br) = run(&mut fresh, input, 333);
        same_bits("moved from the start, left", &bl, &el);
        same_bits("moved from the start, right", &br, &er);

        let mut live = MasterRack::with_settings(s).unwrap();
        let (mut ll, mut lr) = run(&mut live, head, 333);
        live.update(update);
        assert!(!live.swap_pending(), "no duck");
        let (tl, tr) = run(&mut live, tail, 333);
        ll.extend(tl);
        lr.extend(tr);
        // the calls of the two halves fall elsewhere than one run's: compare with those
        let mut whole = MasterRack::with_settings(s).unwrap();
        let (mut wl, mut wr) = run(&mut whole, head, 333);
        let (tl, tr) = run(&mut whole, tail, 333);
        wl.extend(tl);
        wr.extend(tr);
        same_bits("moved while playing, left", &ll, &wl);
        same_bits("moved while playing, right", &lr, &wr);
    }
}

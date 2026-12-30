//! The patch model's tests (task-204, docs/modular_rack.md 3 to 6): the limits, auto-route,
//! hand cables, the run plan, the latency and the sidechain key along any series patch, the
//! real-time swap (state kept, the duck, the last update wins) and the per-instance meters.

use std::f64::consts::PI;

use super::*;
use crate::master_rack::params::ParamRef;
use crate::master_rack::{
    CvCable, CvOutput, CvSource, KeySource, LFO_BLOCK, LOOKAHEAD_SAMPLES, MasterRack, RackCvCable,
    SWAP_FADE, SongTransport, process_interleaved_f32_keyed,
};

use ModuleKind as K;

pub(super) fn m(kind: ModuleKind, inst: u8) -> ModuleRef {
    ModuleRef::new(kind, inst)
}

/// The kinds of `patch`'s modules, top to bottom.
fn kinds(patch: &RackPatch) -> Vec<(ModuleKind, u8)> {
    patch.modules().iter().map(|m| (m.kind, m.inst)).collect()
}

/// The chain from MASTER IN's mix, following the cables to MASTER OUT (or a dead end).
fn chain(patch: &RackPatch) -> Vec<ModuleRef> {
    let mut out = vec![ModuleRef::MASTER_IN];
    let mut at = ModuleRef::MASTER_IN.output(MASTER_IN_MIX);
    while let Some(to) = patch.target(at) {
        out.push(to.module);
        if to.module.kind.outputs() == 0 {
            break;
        }
        at = to.module.output(0);
    }
    out
}

fn series(mods: &[ModuleRef]) -> Vec<ModuleRef> {
    let mut v = vec![ModuleRef::MASTER_IN];
    v.extend_from_slice(mods);
    v.push(ModuleRef::MASTER_OUT);
    v
}

/// The plan's steps.
fn steps(plan: &RunPlan) -> Vec<ModuleRef> {
    plan.steps().iter().map(|s| s.module).collect()
}

// ---------------------------------------------------------------------------------------------
// The patch

#[test]
fn the_default_patch_is_todays_chain_in_series() {
    let p = RackPatch::default();
    let want: Vec<_> = DEFAULT_PATCH.iter().map(|&k| (k, 0)).collect();
    assert_eq!(kinds(&p), want);
    let audio: Vec<_> = DEFAULT_PATCH
        .iter()
        .filter(|k| k.has_audio())
        .map(|&k| m(k, 0))
        .collect();
    assert_eq!(chain(&p), series(&audio));
    assert_eq!(p.cables().count(), audio.len() + 1);
    // the plan runs it top to bottom; the LFO is not an audio step
    let plan = RunPlan::compile(&p).unwrap();
    assert_eq!(steps(&plan), series(&audio));
    assert_eq!(plan.lfos(), &[0]);
    assert_eq!(plan, RunPlan::default());
}

/// AC #1: 4 copies of a kind, 24 modules, the errors; the lowest free instance, kept for life.
#[test]
fn the_limits_are_four_per_kind_and_twenty_four_in_all() {
    let mut p = RackPatch::default();
    for inst in 1..4 {
        assert_eq!(p.insert(K::Eq, 0).unwrap().module, m(K::Eq, inst));
    }
    assert_eq!(p.insert(K::Eq, 0), Err(PatchError::KindFull));
    assert_eq!(p.count(K::Eq), 4);
    // fill the rack: 10 + 3 = 13, then 11 more
    for kind in [K::Limiter, K::Vinyl, K::Rotary, K::Compressor, K::Bitcrush] {
        p.insert(kind, p.len()).unwrap();
        p.insert(kind, p.len()).unwrap();
    }
    p.insert(K::Saturation, p.len()).unwrap();
    assert_eq!(p.len(), MAX_MODULES);
    assert_eq!(p.insert(K::Stereo, 3), Err(PatchError::RackFull));
    // the fixed modules do not come or go
    assert_eq!(p.insert(K::MasterOut, 0), Err(PatchError::Fixed));
    assert_eq!(p.remove(ModuleRef::MASTER_IN), Err(PatchError::Fixed));
    assert_eq!(p.move_to(ModuleRef::MASTER_OUT, 0), Err(PatchError::Fixed));
    // a module that is not there
    let mut q = RackPatch::empty();
    assert_eq!(q.remove(m(K::Eq, 0)), Err(PatchError::NoSuchModule));
    // instance numbers: #1 out, #2 stays #2, the next copy takes #1
    q.insert(K::Eq, 0).unwrap();
    q.insert(K::Eq, 1).unwrap();
    q.remove(m(K::Eq, 0)).unwrap();
    assert_eq!(kinds(&q), [(K::Eq, 1)]);
    assert_eq!(q.insert(K::Eq, 1).unwrap().module, m(K::Eq, 0));
    assert_eq!(kinds(&q), [(K::Eq, 1), (K::Eq, 0)]);
    // the plan of a full rack compiles
    let lfos = p.count(K::Lfo);
    assert_eq!(
        RunPlan::compile(&p).unwrap().steps().len(),
        MAX_MODULES - lfos + 2
    );
}

/// AC #2: insert, remove and move, with the examples of docs/modular_rack.md 4.
#[test]
fn insert_move_and_remove_auto_route() {
    let mut p = RackPatch::default();
    let (vinyl, bitcrush, rotary, saturation) = (
        m(K::Vinyl, 0),
        m(K::Bitcrush, 0),
        m(K::Rotary, 0),
        m(K::Saturation, 0),
    );
    // EQ #2 between ORB-Vinyl and F38-BCSH: into the cable vinyl -> bitcrush
    let pos = p.position(bitcrush).unwrap();
    let r = p.insert(K::Eq, pos).unwrap();
    let eq2 = r.module;
    assert_eq!(
        (eq2, r.skipped_in, r.skipped_out),
        (m(K::Eq, 1), false, false)
    );
    assert_eq!(p.source(eq2.input(0)), Some(vinyl.output(0)));
    assert_eq!(p.source(bitcrush.input(0)), Some(eq2.output(0)));
    // removing ORB-Rotary heals the gap: bitcrush -> saturation
    p.remove(rotary).unwrap();
    assert_eq!(p.source(saturation.input(0)), Some(bitcrush.output(0)));
    assert!(!p.contains(rotary));
    // EQ #2 to the bottom: out of its place (healed), between the limiter and MASTER OUT
    p.move_to(eq2, p.len() - 1).unwrap();
    assert_eq!(p.modules().last(), Some(&eq2));
    assert_eq!(p.source(bitcrush.input(0)), Some(vinyl.output(0)));
    let limiter = m(K::Limiter, 0);
    assert_eq!(p.source(eq2.input(0)), Some(limiter.output(0)));
    assert_eq!(
        p.source(ModuleRef::MASTER_OUT.input(0)),
        Some(eq2.output(0))
    );
    // and back to the top: the chain stays one series chain from MASTER IN to MASTER OUT
    p.move_to(eq2, 0).unwrap();
    let c = chain(&p);
    assert_eq!(c[1], eq2);
    assert_eq!(c.last(), Some(&ModuleRef::MASTER_OUT));
    assert_eq!(
        c.len(),
        2 + p.modules().iter().filter(|m| m.kind.has_audio()).count()
    );
    // an LFO takes no cable
    let cables = p.cables().count();
    let lfo2 = p.insert(K::Lfo, 3).unwrap().module;
    assert_eq!(p.cables().count(), cables);
    p.move_to(lfo2, 7).unwrap();
    p.remove(lfo2).unwrap();
    assert_eq!(p.cables().count(), cables);
}

/// ORB-EQ1 above ORB-LIMAX, ORB-LIMAX fed by hand from MASTER IN's TR-808 bus, and neither
/// module's output cabled.
fn hand_cabled() -> (RackPatch, ModuleRef, ModuleRef) {
    let mut p = RackPatch::empty();
    let eq = p.insert(K::Eq, 0).unwrap().module;
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    p.disconnect(lim.input(0)).unwrap();
    p.disconnect_output(lim.output(0)).unwrap();
    let key808 = ModuleRef::MASTER_IN.output(MASTER_IN_KEY808);
    p.connect(key808, lim.input(0)).unwrap();
    (p, eq, lim)
}

/// The cables of `a` that `b` does not have.
fn gone(a: &RackPatch, b: &RackPatch) -> Vec<(PortRef, PortRef)> {
    a.cables()
        .filter(|&(from, to)| b.source(to) != Some(from))
        .collect()
}

/// task-259, rule 2: A and B are not cabled to each other: into the cable out of A.
#[test]
fn insert_goes_into_the_cable_out_of_the_module_above() {
    let (mut p, eq, lim) = hand_cabled();
    let out = ModuleRef::MASTER_OUT.input(0);
    p.connect(eq.output(0), out).unwrap();
    let before = p;
    let r = p.insert(K::Saturation, 1).unwrap();
    let sat = r.module;
    assert_eq!(r.opened, Some((eq.output(0), out)));
    assert_eq!((r.skipped_in, r.skipped_out), (false, false));
    assert_eq!(p.source(sat.input(0)), Some(eq.output(0)));
    assert_eq!(p.source(out), Some(sat.output(0)));
    // ORB-LIMAX, the neighbor below, is as it was
    assert_eq!(p.source(lim.input(0)), before.source(lim.input(0)));
    assert_eq!(gone(&before, &p), [(eq.output(0), out)]);
    assert_eq!(gone(&p, &before).len(), 2);
}

/// task-259, rule 3: A's output is free: into the cable that feeds B.
#[test]
fn insert_goes_into_the_cable_into_the_module_below() {
    let (mut p, eq, lim) = hand_cabled();
    let before = p;
    let r = p.insert(K::Saturation, 1).unwrap();
    let sat = r.module;
    let key808 = ModuleRef::MASTER_IN.output(MASTER_IN_KEY808);
    assert_eq!(r.opened, Some((key808, lim.input(0))));
    assert_eq!(p.source(sat.input(0)), Some(key808));
    assert_eq!(p.source(lim.input(0)), Some(sat.output(0)));
    assert_eq!(p.target(eq.output(0)), None);
    assert_eq!(gone(&before, &p), [(key808, lim.input(0))]);
}

/// task-259, rule 4: nothing to go into: the free ports.
#[test]
fn insert_takes_the_free_ports_when_there_is_no_cable_to_go_into() {
    let (mut p, eq, lim) = hand_cabled();
    p.disconnect(lim.input(0)).unwrap();
    let before = p;
    let r = p.insert(K::Saturation, 1).unwrap();
    let sat = r.module;
    assert_eq!(r.opened, None);
    assert_eq!(p.source(sat.input(0)), Some(eq.output(0)));
    assert_eq!(p.source(lim.input(0)), Some(sat.output(0)));
    assert!(gone(&before, &p).is_empty());
}

/// task-259: a module moved with the arrows (task-258) keeps its cables, so the neighbors on
/// screen are not cabled to each other: a drop next to it goes into its cable.
#[test]
fn insert_next_to_an_arrow_moved_module_follows_its_cable() {
    let mut p = RackPatch::default();
    let (limiter, eq) = (m(K::Limiter, 0), m(K::Eq, 0));
    p.reorder(limiter, 1).unwrap();
    let before = p;
    // between ORB-LIMAX and ORB-EQ1 on screen; ORB-EQ1 is fed by MASTER IN
    let r = p.insert(K::Saturation, p.position(eq).unwrap()).unwrap();
    let out = ModuleRef::MASTER_OUT.input(0);
    assert_eq!(r.opened, Some((limiter.output(0), out)));
    assert_eq!(p.source(r.module.input(0)), Some(limiter.output(0)));
    assert_eq!(p.source(out), Some(r.module.output(0)));
    assert_eq!(p.source(eq.input(0)), before.source(eq.input(0)));
}

/// A rack cabled by hand with a splitter and a mixer: the splitter's `out_a` through ORB-EQ1
/// into the mixer's `in1`, its `out_b` into `in3`.
fn parallel_paths() -> RackPatch {
    let mut p = RackPatch::empty();
    let sp = p.insert(K::Splitter, 0).unwrap().module;
    let eq = p.insert(K::Eq, 1).unwrap().module;
    let mx = p.insert(K::Mixer, 2).unwrap().module;
    p.connect(sp.output(SPLITTER_OUT_B), mx.input(2)).unwrap();
    assert_eq!(p.source(mx.input(0)), Some(eq.output(0)));
    p
}

/// task-259: the racks a drop is tried on: the default, one moved about with the arrows, a
/// splitter and a mixer by hand, and hand-cabled ones with loose ends.
fn racks() -> Vec<RackPatch> {
    let mut moved = RackPatch::default();
    moved.reorder(m(K::Limiter, 0), 1).unwrap();
    moved.reorder(m(K::Eq, 0), 8).unwrap();
    let mut loose = RackPatch::default();
    loose.disconnect(m(K::Vinyl, 0).input(0)).unwrap();
    loose.disconnect(m(K::Saturation, 0).input(0)).unwrap();
    loose.disconnect(ModuleRef::MASTER_OUT.input(0)).unwrap();
    vec![
        RackPatch::default(),
        moved,
        loose,
        parallel_paths(),
        hand_cabled().0,
    ]
}

/// Checks what routing `after`'s module `r` did to `before` (the patch without its cables):
/// the cable it opened and no other one, and both its ports cabled whenever A's output or B's
/// input had a cable.
fn check_route(before: &RackPatch, after: &RackPatch, r: Routed, what: &str) {
    let x = r.module;
    let pos = after.position(x).unwrap();
    let mods = after.modules();
    // (a module that only feeds KEY INs is no neighbor)
    let a = mods[..pos]
        .iter()
        .rev()
        .find(|&&m| m.kind.outputs() > 0 && !before.only_feeds_keys(m));
    let a = a.map_or(ModuleRef::MASTER_IN, |&m| m);
    let b = mods[pos + 1..].iter().find(|m| m.kind.inputs() > 0);
    let b = b.map_or(ModuleRef::MASTER_OUT, |&m| m);
    let cabled = before.target(a.output(0)).is_some() || before.source(b.input(0)).is_some();
    assert_eq!(r.opened.is_some(), cabled, "{what}");
    assert_eq!(
        gone(before, after),
        r.opened.into_iter().collect::<Vec<_>>(),
        "{what}"
    );
    let new = gone(after, before);
    assert!(new.iter().all(|(f, t)| f.module == x || t.module == x));
    if let Some((from, to)) = r.opened {
        assert_eq!(after.source(x.input(0)), Some(from), "{what}");
        assert_eq!(after.source(to), Some(x.output(0)), "{what}");
        assert_eq!(new.len(), 2, "{what}");
    } else {
        assert!(after.source(x.input(0)).is_some(), "{what}");
    }
    assert!(RunPlan::compile(after).is_ok(), "{what}");
}

/// task-259: every movable kind dropped at every place of every rack, and every module moved
/// to every place, changes only the cable it opens (and, moved, its own).
#[test]
fn a_drop_changes_only_the_cable_it_opens() {
    for (n, rack) in racks().into_iter().enumerate() {
        for pos in 0..=rack.len() {
            for kind in ModuleKind::MOVABLE.into_iter().filter(|k| k.has_audio()) {
                let mut p = rack;
                let r = p.insert(kind, pos).unwrap();
                check_route(&rack, &p, r, &format!("rack {n}, {kind:?} at {pos}"));
            }
            for &x in rack.modules().iter().filter(|m| m.kind.has_audio()) {
                let mut p = rack;
                let r = p.move_to(x, pos).unwrap();
                // taken out first, the gap healed
                let mut healed = rack;
                healed.remove(x).unwrap();
                healed.place_unrouted(x).unwrap();
                healed.reorder(x, pos).unwrap();
                check_route(&healed, &p, r, &format!("rack {n}, move {x:?} to {pos}"));
            }
        }
    }
}

/// AC #2: hand cables: one per input and per output, no cycle, only existing ports.
#[test]
fn hand_cables_take_one_per_port_and_never_close_a_cycle() {
    let mut p = RackPatch::default();
    let (eq, stereo, limiter) = (m(K::Eq, 0), m(K::Stereo, 0), m(K::Limiter, 0));
    assert_eq!(
        p.connect(eq.output(0), limiter.input(0)),
        Err(PatchError::InputTaken)
    );
    let to = p.disconnect(limiter.input(0)).unwrap();
    assert_eq!(to, m(K::ClassComp, 0).output(0));
    assert_eq!(
        p.connect(eq.output(0), limiter.input(0)),
        Err(PatchError::OutputTaken)
    );
    // the limiter's output feeds MASTER OUT; back into the EQ it would close a loop
    p.disconnect_output(limiter.output(0)).unwrap();
    p.disconnect(eq.input(0)).unwrap();
    assert_eq!(
        p.connect(limiter.output(0), limiter.input(0)),
        Err(PatchError::Cycle)
    );
    // ClassComp's output is free now: limiter <- classcomp <- ... <- eq; eq <- limiter is fine
    // (the limiter is fed by nothing), then classcomp -> limiter would close the loop
    p.connect(limiter.output(0), eq.input(0)).unwrap();
    assert_eq!(
        p.connect(m(K::ClassComp, 0).output(0), limiter.input(0)),
        Err(PatchError::Cycle)
    );
    assert!(RunPlan::compile(&p).is_ok());
    // ports that are not there
    assert_eq!(
        p.connect(m(K::Lfo, 0).output(0), stereo.input(0)),
        Err(PatchError::NoSuchPort)
    );
    assert_eq!(
        p.connect(ModuleRef::MASTER_IN.output(3), limiter.input(0)),
        Err(PatchError::NoSuchPort)
    );
    assert_eq!(
        p.connect(m(K::Eq, 2).output(0), limiter.input(0)),
        Err(PatchError::NoSuchPort)
    );
    assert_eq!(
        p.connect(limiter.output(0), ModuleRef::MASTER_IN.input(0)),
        Err(PatchError::NoSuchPort)
    );
}

/// AC #3: docs/modular_rack.md 4, rule 4, the example (with a direct cable where the example
/// has a splitter, which part 1 does not have: the loop is the same less one node). ORB-EQ1
/// above ORB-LIMAX, `limiter.out -> eq.in` by hand, the limiter's input free: SATURATION
/// inserted between them gets `eq.out -> saturation.in`, and `saturation.out -> limiter.in`,
/// which would close `limiter -> eq -> saturation -> limiter`, is skipped. Moving it away and
/// back skips it again.
#[test]
fn an_auto_route_cable_that_would_close_a_cycle_is_skipped() {
    let mut p = RackPatch::empty();
    let eq = p.insert(K::Eq, 0).unwrap().module;
    let lim = p.insert(K::Limiter, 1).unwrap().module;
    p.disconnect(lim.input(0)).unwrap();
    p.disconnect(eq.input(0)).unwrap();
    p.disconnect_output(lim.output(0)).unwrap();
    p.connect(lim.output(0), eq.input(0)).unwrap();
    let r = p.insert(K::Saturation, 1).unwrap();
    let sat = r.module;
    assert_eq!(kinds(&p), [(K::Eq, 0), (K::Saturation, 0), (K::Limiter, 0)]);
    assert_eq!((r.skipped_in, r.skipped_out), (false, true));
    assert_eq!(p.source(sat.input(0)), Some(eq.output(0)));
    assert_eq!(p.source(lim.input(0)), None);
    assert_eq!(p.target(sat.output(0)), None);
    assert!(RunPlan::compile(&p).is_ok());
    // moved to the top: MASTER IN's mix is free, so into the cable that feeds the EQ
    let r = p.move_to(sat, 0).unwrap();
    assert_eq!((r.skipped_in, r.skipped_out), (false, false));
    assert_eq!(p.source(sat.input(0)), Some(lim.output(0)));
    assert_eq!(p.source(eq.input(0)), Some(sat.output(0)));
    // and back between the EQ and the limiter: skipped again, the module moved all the same
    let r = p.move_to(sat, 1).unwrap();
    assert_eq!((r.skipped_in, r.skipped_out), (false, true));
    assert_eq!(p.position(sat), Some(1));
    assert_eq!(p.source(sat.input(0)), Some(eq.output(0)));
    assert_eq!(p.source(lim.input(0)), None);
}

/// AC #4: Kahn's order: a series chain cabled against the rack's order, copies of one kind in
/// series, a module without cables.
#[test]
fn the_plan_runs_in_topological_order() {
    // the rack shows EQ above STEREO, the cables run MASTER IN -> STEREO -> EQ -> MASTER OUT
    let mut p = RackPatch::empty();
    let eq = p.insert(K::Eq, 0).unwrap().module;
    let st = p.insert(K::Stereo, 1).unwrap().module;
    for (from, to) in p.cables().collect::<Vec<_>>() {
        p.disconnect(to);
        let _ = from;
    }
    p.connect(ModuleRef::MASTER_IN.output(0), st.input(0))
        .unwrap();
    p.connect(st.output(0), eq.input(0)).unwrap();
    p.connect(eq.output(0), ModuleRef::MASTER_OUT.input(0))
        .unwrap();
    let plan = RunPlan::compile(&p).unwrap();
    assert_eq!(steps(&plan), series(&[st, eq]));
    // each input comes from the step before it
    for (s, step) in plan.steps().iter().enumerate().skip(1) {
        assert_eq!(step.inputs[0], Some((s as u8 - 1, 0)));
    }
    // copies in series, and one without cables: it runs too, in its node's place
    let mut p = RackPatch::empty();
    let a = p.insert(K::Eq, 0).unwrap().module;
    let b = p.insert(K::Eq, 1).unwrap().module;
    let lone = p.insert(K::Compressor, 1).unwrap().module;
    let from = p.disconnect(lone.input(0)).unwrap();
    let to = p.disconnect_output(lone.output(0)).unwrap();
    p.connect(from, to).unwrap();
    assert_eq!(chain(&p), series(&[a, b]));
    let plan = RunPlan::compile(&p).unwrap();
    assert_eq!(steps(&plan), series(&[a, b, lone]));
    assert_eq!(plan.steps()[3].inputs[0], None);
    assert!(plan.contains(lone));
}

// ---------------------------------------------------------------------------------------------
// The rack running a patch

/// Every unit off (the rack on): each test turns on what it needs.
pub(super) fn quiet_bank() -> MasterRackSettings {
    let mut b = MasterRackSettings::default();
    b.sub_clean.enabled = false;
    b.eq.enabled = false;
    b.stereo.enabled = false;
    b.saturation.enabled = false;
    b.compressor.enabled = false;
    b.limiter.enabled = false;
    b
}

pub(super) fn settings(patch: RackPatch, bank: MasterRackSettings) -> RackSettings {
    RackSettings {
        active: true,
        banks: [bank; MAX_COPIES],
        patch,
        cv: RackCvPatch::default(),
        ext: [None; EXT_SLOTS],
    }
}

/// A patch of `kinds` in series, cabled by inserting them top to bottom.
fn patch_of(kinds: &[ModuleKind]) -> RackPatch {
    let mut p = RackPatch::empty();
    for &k in kinds {
        p.insert(k, p.len()).unwrap();
    }
    p
}

/// A program (two partials) and a TR-909 key bus (decaying hits) that differs from it.
pub(super) fn program(n: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let s = |f: f64, a: f64| -> Vec<f32> {
        (0..n)
            .map(|i| (a * (2.0 * PI * f * i as f64 / 44_100.0).sin()) as f32)
            .collect()
    };
    let (l, r) = (s(220.0, 0.2), s(330.0, 0.15));
    let key = (0..n)
        .map(|i| {
            let age = (i % 5_000) as f64;
            ((-age / 1_500.0).exp() * (2.0 * PI * 70.0 * age / 44_100.0).sin() * 0.9) as f32
        })
        .collect();
    (l, r, key)
}

/// The rack's output over the program in calls of `call` frames, `pad` silent frames added.
fn render(rack: &mut MasterRack, n: usize, pad: usize, call: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r, k909) = program(n);
    l.resize(n + pad, 0.0);
    r.resize(n + pad, 0.0);
    let mut k909 = k909;
    k909.resize(n + pad, 0.0);
    let k808 = vec![0.0f32; n + pad];
    let mut o = 0;
    while o < n + pad {
        let e = (o + call).min(n + pad);
        rack.process_stereo_keyed(&mut l[o..e], &mut r[o..e], Some([&k808[o..e], &k909[o..e]]));
        o = e;
    }
    (l, r)
}

pub(super) fn same_bits(what: &str, a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    if let Some(i) = a
        .iter()
        .zip(b)
        .position(|(x, y)| x.to_bits() != y.to_bits())
    {
        panic!("{what}: sample {i} differs: {} / {}", a[i], b[i]);
    }
}

/// AC #4 in sound: a chain cabled against the rack's order sounds as the same chain in the
/// rack's order; two copies of ORB-EQ1 in series add their gains; a module without cables
/// changes nothing.
#[test]
fn the_audio_follows_the_cables() {
    let mut bank = quiet_bank();
    bank.eq.enabled = true;
    bank.eq.bands[1].gain_db = 9.0;
    bank.stereo.enabled = true;
    bank.stereo.width = 1.7;
    // STEREO then EQ, by the rack's order and by hand cables against it
    let rack_order = settings(patch_of(&[K::Stereo, K::Eq]), bank);
    let mut p = patch_of(&[K::Eq, K::Stereo]);
    let (eq, st) = (m(K::Eq, 0), m(K::Stereo, 0));
    for (_, to) in p.cables().collect::<Vec<_>>() {
        p.disconnect(to);
    }
    p.connect(ModuleRef::MASTER_IN.output(0), st.input(0))
        .unwrap();
    p.connect(st.output(0), eq.input(0)).unwrap();
    p.connect(eq.output(0), ModuleRef::MASTER_OUT.input(0))
        .unwrap();
    let cabled = settings(p, bank);
    let n = 20_000;
    let a = render(
        &mut MasterRack::with_settings(rack_order).unwrap(),
        n,
        0,
        1024,
    );
    let b = render(&mut MasterRack::with_settings(cabled).unwrap(), n, 0, 1024);
    same_bits("cabled against the order, left", &a.0, &b.0);
    same_bits("cabled against the order, right", &a.1, &b.1);
    // EQ to EQ: +6 dB of output gain each, +12 dB in all
    let mut bank = quiet_bank();
    bank.eq.enabled = true;
    bank.eq.output_db = 6.0;
    let two = settings(patch_of(&[K::Eq, K::Eq]), bank);
    let (l, _) = render(&mut MasterRack::with_settings(two).unwrap(), n, 0, 1024);
    let (dry, _, _) = program(n);
    let ratio = l[1000] as f64 / dry[1000] as f64;
    assert!((20.0 * ratio.log10() - 12.0).abs() < 1e-3, "{ratio}");
    // a compressor without cables (squashing its silence) changes nothing
    let mut lone = two;
    lone.banks[0].compressor.enabled = true;
    lone.banks[0].compressor.threshold_db = -30.0;
    let c = lone.insert(K::Compressor, 1).unwrap().module;
    let from = lone.patch.disconnect(c.input(0)).unwrap();
    let to = lone.patch.disconnect_output(c.output(0)).unwrap();
    lone.patch.connect(from, to).unwrap();
    let (l2, _) = render(&mut MasterRack::with_settings(lone).unwrap(), n, 0, 1024);
    same_bits("an unconnected module", &l, &l2);
    // MASTER OUT without a cable: silence
    let mut cut = two;
    cut.patch.disconnect(ModuleRef::MASTER_OUT.input(0));
    let (l3, r3) = render(&mut MasterRack::with_settings(cut).unwrap(), n, 0, 1024);
    assert!(l3.iter().chain(&r3).all(|&x| x == 0.0));
}

/// AC #5: for a series patch the sidechain key reaches every ORB-ClassComp in time with its
/// audio, and the export compensates the latency, with the delaying modules before and after
/// ORB-ClassComp. The vinyl unit is a pure delay here (MIX 0) and the limiter below its
/// ceiling: each patch is the reference (ORB-ClassComp on the TR-909's key, then the limiter)
/// moved later in time by exactly its latency, bit for bit.
#[test]
fn the_key_and_the_latency_follow_any_series_patch() {
    let mut bank = quiet_bank();
    bank.vinyl.enabled = true;
    bank.vinyl.mix = 0.0;
    bank.classcomp.enabled = true;
    bank.classcomp.key = KeySource::Tr909;
    bank.classcomp.threshold_db = -24.0;
    bank.classcomp.ratio = 8.0;
    bank.limiter.enabled = true;
    let reference = settings(patch_of(&[K::ClassComp, K::Limiter]), bank);
    let n = 30_000;
    let pad = 2 * VINYL_DELAY_TEST + 64;
    let mut ref_rack = MasterRack::with_settings(reference).unwrap();
    assert_eq!(ref_rack.latency_samples(), 64);
    let want = render(&mut ref_rack, n, pad, 1024);
    // the key must have moved: with the key from the mix it compresses otherwise
    let mut mix_bank = bank;
    mix_bank.classcomp.key = KeySource::Mix;
    let mix = settings(patch_of(&[K::ClassComp, K::Limiter]), mix_bank);
    let other = render(&mut MasterRack::with_settings(mix).unwrap(), n, pad, 1024);
    assert_ne!(want.0, other.0, "the key makes a difference");
    for (name, kinds, delay) in [
        (
            "vinyl before",
            &[K::Vinyl, K::ClassComp, K::Limiter][..],
            192,
        ),
        ("vinyl after", &[K::ClassComp, K::Vinyl, K::Limiter], 192),
        (
            "two vinyls around",
            &[K::Vinyl, K::ClassComp, K::Vinyl, K::Limiter],
            384,
        ),
        (
            "two in series before",
            &[K::Vinyl, K::Vinyl, K::ClassComp, K::Limiter],
            384,
        ),
    ] {
        let s = settings(patch_of(kinds), bank);
        let mut rack = MasterRack::with_settings(s).unwrap();
        assert_eq!(rack.latency_samples(), 64 + delay, "{name}");
        let got = render(&mut rack, n, pad, 333);
        let extra = delay;
        same_bits(name, &got.0[extra..], &want.0[..n + pad - extra]);
        same_bits(name, &got.1[extra..], &want.1[..n + pad - extra]);
        // the export: in time with the input, the same as the reference's
        let (l, r, k909) = program(n);
        let samples: Vec<i16> = l
            .iter()
            .zip(&r)
            .flat_map(|(a, b)| [(a * 32_768.0) as i16, (b * 32_768.0) as i16])
            .collect();
        let keys: Vec<[f32; 2]> = k909.iter().map(|&k| [0.0, k]).collect();
        let t = SongTransport::default();
        let a = process_interleaved_f32_keyed(&s, &samples, &keys, t);
        let b = process_interleaved_f32_keyed(&reference, &samples, &keys, t);
        same_bits(&format!("{name}, export"), &a, &b);
    }
}

/// The rack's output in calls of 333 frames and its export, for a program and a TR-909 key.
fn render_and_export(s: RackSettings, n: usize, pad: usize) -> ((Vec<f32>, Vec<f32>), Vec<f32>) {
    let live = render(&mut MasterRack::with_settings(s).unwrap(), n, pad, 333);
    let (l, r, k909) = program(n);
    let samples: Vec<i16> = l
        .iter()
        .zip(&r)
        .flat_map(|(a, b)| [(a * 32_768.0) as i16, (b * 32_768.0) as i16])
        .collect();
    let keys: Vec<[f32; 2]> = k909.iter().map(|&k| [0.0, k]).collect();
    let export = process_interleaved_f32_keyed(&s, &samples, &keys, SongTransport::default());
    (live, export)
}

/// AC #5, the key itself: with SOLO, ORB-ClassComp outputs what its detector hears, the
/// TR-909's key (scaled by its unity gains), whatever its audio input. So behind any delaying
/// module the output must be the key delayed by exactly that module's delay `A(cc)`: ORB-Rotary
/// (40), ORB-LIMAX (64) and ORB-Vinyl (192) each placed before ORB-ClassComp, at any settings
/// (the rotary and the vinyl at their defaults, not pure delays). Two ORB-ClassComp instances
/// at different `A(cc)` (192 and 256, with a limiter below its ceiling as the delay between
/// them) are each aligned: SOLO on #1 shows #1's key through the limiter, SOLO on #2 shows
/// #2's. The export, which compensates the latency, equals the reference's.
#[test]
fn every_classcomp_hears_its_key_in_time() {
    let mut bank = quiet_bank();
    bank.classcomp.enabled = true;
    bank.classcomp.key = KeySource::Tr909;
    bank.classcomp.solo = true;
    bank.rotary.enabled = true;
    bank.vinyl.enabled = true;
    bank.limiter.enabled = true;
    let n = 20_000;
    let pad = 512;
    let (want, want_export) = render_and_export(settings(patch_of(&[K::ClassComp]), bank), n, pad);
    // the key, not the program
    let (_, _, k909) = program(n);
    assert_eq!(want.0[..n], k909[..]);
    let check = |name: &str, got: &(Vec<f32>, Vec<f32>), delay: usize| {
        same_bits(name, &got.0[delay..], &want.0[..n + pad - delay]);
        same_bits(name, &got.1[delay..], &want.1[..n + pad - delay]);
        assert!(
            got.0[..delay].iter().all(|&x| x == 0.0),
            "{name}: before the key"
        );
    };
    for (name, kind, delay) in [
        ("rotary before", K::Rotary, 40),
        ("limiter before", K::Limiter, 64),
        ("vinyl before", K::Vinyl, 192),
    ] {
        let s = settings(patch_of(&[kind, K::ClassComp]), bank);
        assert_eq!(
            MasterRack::with_settings(s).unwrap().latency_samples(),
            delay
        );
        let (got, export) = render_and_export(s, n, pad);
        check(name, &got, delay);
        same_bits(&format!("{name}, export"), &export, &want_export);
    }
    // two instances: vinyl, #1 (A = 192), limiter, #2 (A = 256)
    bank.vinyl.mix = 0.0;
    let two = patch_of(&[K::Vinyl, K::ClassComp, K::Limiter, K::ClassComp]);
    let mut s = settings(two, bank);
    s.banks[1].classcomp.enabled = false;
    // #1 SOLO, #2 off: #1's key, then the limiter's 64
    let (got, _) = render_and_export(s, n, pad);
    check("two, #1", &got, 256);
    // #1 off, #2 SOLO: #2's key
    s.banks[0].classcomp.enabled = false;
    s.banks[1].classcomp.enabled = true;
    let (got, _) = render_and_export(s, n, pad);
    check("two, #2", &got, 256);
    // #1 SOLO into the limiter only (#2 out of the chain): #1 alone is at 192
    let mut s1 = s;
    s1.banks[0].classcomp.enabled = true;
    s1.remove(m(K::ClassComp, 1)).unwrap();
    s1.remove(m(K::Limiter, 0)).unwrap();
    let (got, _) = render_and_export(s1, n, pad);
    check("one after vinyl", &got, 192);
}

/// The vinyl unit's delay, as the test above counts it.
const VINYL_DELAY_TEST: usize = crate::master_rack::VINYL_DELAY;

/// AC #5: the latency counts only the delaying modules on the way to MASTER OUT.
#[test]
fn the_latency_is_the_delay_at_master_out() {
    let mut bank = quiet_bank();
    bank.vinyl.enabled = true;
    bank.rotary.enabled = true;
    bank.limiter.enabled = true;
    let mut s = settings(RackPatch::default(), bank);
    let rack = |s: RackSettings| MasterRack::with_settings(s).unwrap().latency_samples();
    assert_eq!(rack(s), 192 + 40 + 64);
    // the rotary off the chain (its output nowhere): it delays nothing that is heard
    let rot = m(K::Rotary, 0);
    let from = s.patch.disconnect(rot.input(0)).unwrap();
    let to = s.patch.disconnect_output(rot.output(0)).unwrap();
    s.patch.connect(from, to).unwrap();
    assert_eq!(rack(s), 192 + 64);
    // a second limiter in series
    s.insert(K::Limiter, s.patch.len()).unwrap();
    assert_eq!(rack(s), 192 + 64 + 64);
    // bypass: none
    s.active = false;
    assert_eq!(rack(s), 0);
}

/// AC #6: a plan change ducks the output, 64 samples out with the old plan and 64 in with the
/// new one, and every module that stays keeps its state: past the duck the rack sounds as one
/// that never changed. A settings change does not duck.
#[test]
fn a_patch_swap_ducks_and_keeps_the_state() {
    let mut bank = quiet_bank();
    bank.vinyl.enabled = true;
    bank.compressor.enabled = true;
    bank.limiter.enabled = true;
    bank.limiter.boost_db = 6.0;
    let s = settings(RackPatch::default(), bank);
    // the new plan: a second compressor off the chain (the audio path is the same)
    let mut s2 = s;
    let c = s2.insert(K::Compressor, 3).unwrap().module;
    let from = s2.patch.disconnect(c.input(0)).unwrap();
    let to = s2.patch.disconnect_output(c.output(0)).unwrap();
    s2.patch.connect(from, to).unwrap();
    let u2 = RackUpdate::new(s2).unwrap();
    assert_ne!(u2.plan, RunPlan::default());
    let n = 6 * 1024;
    let (l0, r0, k909) = program(n);
    let k808 = vec![0.0; n];
    let run = |rack: &mut MasterRack, swap_at: Option<usize>| {
        let (mut l, mut r) = (l0.clone(), r0.clone());
        for c in 0..n / 1024 {
            if swap_at == Some(c) {
                rack.update(u2.clone());
                assert!(rack.swap_pending());
            }
            let w = c * 1024..(c + 1) * 1024;
            rack.process_stereo_keyed(
                &mut l[w.clone()],
                &mut r[w.clone()],
                Some([&k808[w.clone()], &k909[w]]),
            );
        }
        (l, r)
    };
    let plain = run(&mut MasterRack::with_settings(s).unwrap(), None);
    let mut rack = MasterRack::with_settings(s).unwrap();
    let swapped = run(&mut rack, Some(3));
    assert!(!rack.swap_pending());
    assert_eq!(rack.plan(), &u2.plan);
    assert_eq!(rack.settings, s2);
    let at = 3 * 1024;
    same_bits("before the swap", &swapped.0[..at], &plain.0[..at]);
    for j in 0..2 * SWAP_FADE {
        let g = if j < SWAP_FADE {
            0.5 * (1.0 + (PI * (j + 1) as f64 / SWAP_FADE as f64).cos())
        } else {
            1.0 - 0.5 * (1.0 + (PI * (j - SWAP_FADE + 1) as f64 / SWAP_FADE as f64).cos())
        };
        let want = (plain.0[at + j] as f64 * g) as f32;
        assert_eq!(
            swapped.0[at + j].to_bits(),
            want.to_bits(),
            "duck sample {j}"
        );
    }
    assert!(swapped.0[at + SWAP_FADE - 1] == 0.0);
    same_bits(
        "after the duck, left",
        &swapped.0[at + 2 * SWAP_FADE..],
        &plain.0[at + 2 * SWAP_FADE..],
    );
    same_bits(
        "after the duck, right",
        &swapped.1[at + 2 * SWAP_FADE..],
        &plain.1[at + 2 * SWAP_FADE..],
    );
    // a settings change keeps the plan: no duck, the new settings at once
    let mut s3 = s2;
    s3.banks[0].limiter.boost_db = 3.0;
    rack.update(RackUpdate::new(s3).unwrap());
    assert!(!rack.swap_pending());
    assert_eq!(rack.settings, s3);
}

/// task-259: a module dropped into a hand-cabled splitter and mixer while the rack runs: the
/// swap's duck and nothing else (the new module, ORB-EQ1 switched off, changes no sample).
#[test]
fn a_drop_into_parallel_paths_while_playing_only_ducks() {
    let bank = quiet_bank();
    let s = settings(parallel_paths(), bank);
    let mut s2 = s;
    let mixer = s.patch.position(m(K::Mixer, 0)).unwrap();
    let r = s2.insert(K::Eq, mixer).unwrap();
    assert!(r.opened.is_some());
    let u2 = RackUpdate::new(s2).unwrap();
    let n = 6 * 1024;
    let (l0, r0, k909) = program(n);
    let k808 = vec![0.0; n];
    let run = |rack: &mut MasterRack, swap_at: Option<usize>| {
        let (mut l, mut r) = (l0.clone(), r0.clone());
        for c in 0..n / 1024 {
            if swap_at == Some(c) {
                rack.update(u2.clone());
            }
            let w = c * 1024..(c + 1) * 1024;
            let keys = Some([&k808[w.clone()], &k909[w.clone()]]);
            rack.process_stereo_keyed(&mut l[w.clone()], &mut r[w], keys);
        }
        (l, r)
    };
    let plain = run(&mut MasterRack::with_settings(s).unwrap(), None);
    let mut rack = MasterRack::with_settings(s).unwrap();
    let swapped = run(&mut rack, Some(3));
    assert_eq!(rack.plan(), &u2.plan);
    let at = 3 * 1024;
    for (a, b) in [(&swapped.0, &plain.0), (&swapped.1, &plain.1)] {
        same_bits("before", &a[..at], &b[..at]);
        for j in 0..2 * SWAP_FADE {
            assert!(a[at + j].abs() <= b[at + j].abs(), "duck sample {j}");
        }
        same_bits("after", &a[at + 2 * SWAP_FADE..], &b[at + 2 * SWAP_FADE..]);
    }
}

/// AC #6: a module that comes into the rack starts fresh, also in a slot used before.
#[test]
fn a_module_that_comes_back_starts_fresh() {
    let mut bank = quiet_bank();
    bank.limiter.enabled = true;
    bank.limiter.boost_db = 12.0;
    let with = settings(patch_of(&[K::Limiter]), bank);
    let without = settings(RackPatch::empty(), bank);
    let n = 4096;
    let mut rack = MasterRack::with_settings(with).unwrap();
    render(&mut rack, n, 0, 1024);
    rack.set_settings(without).unwrap();
    render(&mut rack, n, 0, 1024);
    rack.set_settings(with).unwrap();
    let again = render(&mut rack, n, 0, 1024);
    let fresh = render(&mut MasterRack::with_settings(with).unwrap(), n, 0, 1024);
    same_bits("a limiter put back", &again.0, &fresh.0);
}

/// AC #7: every update replaces the pending one. A settings-only update after a plan change
/// in the same drain carries that plan: both arrive. A plan change and its undo: no duck.
#[test]
fn the_last_update_wins() {
    let bank = quiet_bank();
    let s = settings(RackPatch::default(), bank);
    let mut s2 = s;
    s2.insert(K::Eq, 2).unwrap();
    let mut s3 = s2;
    s3.banks[1].eq.output_db = -6.0;
    let mut rack = MasterRack::with_settings(s).unwrap();
    rack.update(RackUpdate::new(s2).unwrap());
    rack.update(RackUpdate::new(s3).unwrap());
    assert!(rack.swap_pending());
    render(&mut rack, 1024, 0, 1024);
    assert!(!rack.swap_pending());
    assert_eq!(rack.settings, s3);
    assert_eq!(rack.plan(), &RunPlan::compile(&s3.patch).unwrap());
    // a change and its undo in one drain: the settings of the undo, now, without a duck
    let mut back = s3;
    back.patch = s.patch;
    back.banks[0].eq.output_db = 1.0;
    rack.update(RackUpdate::new(s).unwrap());
    rack.update(RackUpdate::new(back).unwrap());
    // ...relative to the plan running (s3's): s is a change, and `back` has s's plan too
    assert!(rack.swap_pending());
    rack.update(RackUpdate::new(s3).unwrap());
    assert!(!rack.swap_pending());
    let a = render(&mut rack, 2048, 0, 1024);
    let mut steady = MasterRack::with_settings(s3).unwrap();
    render(&mut steady, 1024, 0, 1024);
    let b = render(&mut steady, 2048, 0, 1024);
    same_bits("no duck after an undo", &a.0, &b.0);
    // the rack off before or after: no duck, the swap at once
    let mut off = s;
    off.active = false;
    let mut rack = MasterRack::with_settings(off).unwrap();
    rack.update(RackUpdate::new(s2).unwrap());
    assert!(!rack.swap_pending());
    assert_eq!(rack.plan(), &RunPlan::compile(&s2.patch).unwrap());
}

/// AC #8: the meters of each instance, and the legacy fields from the lowest-numbered one.
#[test]
fn each_instance_has_its_meters() {
    let mut bank = quiet_bank();
    bank.compressor.enabled = true;
    bank.compressor.attack_ms = 0.1;
    let mut s = settings(
        patch_of(&[K::Compressor, K::Compressor, K::Lfo, K::Lfo]),
        bank,
    );
    s.banks[0].compressor.threshold_db = -30.0;
    s.banks[1].compressor.threshold_db = -60.0;
    s.banks[0].lfo.lfo[0].on = true;
    s.banks[1].lfo.lfo[0].on = true;
    s.banks[1].lfo.lfo[0].phase_deg = 180.0;
    let mut rack = MasterRack::with_settings(s).unwrap();
    render(&mut rack, 4096, 0, 1024);
    let mm = rack.meters.modules;
    assert!(mm.compressor_gr_db[0] > 0.0, "{mm:?}");
    assert!(mm.compressor_gr_db[1] > 0.0 && mm.compressor_gr_db[1] != mm.compressor_gr_db[0]);
    assert_eq!(mm.compressor_gr_db[2..], [0.0, 0.0]);
    assert_eq!(rack.meters.compressor_gr_db, mm.compressor_gr_db[0]);
    assert_ne!(mm.lfo[0].out, mm.lfo[1].out);
    assert_eq!(rack.meters.lfo, mm.lfo[0].out);
    // the limiter is not in the rack: its fields read their defaults
    assert_eq!(rack.meters.limiter_gr_db, 0.0);
    assert_eq!(rack.meters.rotary_drum, 0.25);
    // without #1, the fields are #2's
    s.remove(m(K::Compressor, 0)).unwrap();
    s.remove(m(K::Lfo, 0)).unwrap();
    rack.set_settings(s).unwrap();
    render(&mut rack, 1024, 0, 1024);
    let mm = rack.meters.modules;
    assert_eq!(mm.compressor_gr_db[0], 0.0);
    assert!(mm.compressor_gr_db[1] > 0.0 && mm.compressor_gr_db[1] != mm.compressor_gr_db[0]);
    assert_eq!(rack.meters.compressor_gr_db, mm.compressor_gr_db[1]);
    assert_eq!(rack.meters.lfo, mm.lfo[1].out);
    assert_eq!(mm.lfo[0], Default::default());
}

/// Removing a module takes its CV cables off (docs/modular_rack.md 4); moving keeps them.
#[test]
fn remove_takes_the_cv_cables_of_the_module() {
    let mut s = RackSettings::default();
    let cable = |from, key| CvCable {
        from,
        to: crate::master_rack::params::ParamId::from_key(key).unwrap(),
        trim: 0.5,
    };
    s.cv.plug(cable(CvOutput::normal(0, 0), "eq.band3.gain_db"))
        .unwrap();
    s.cv.plug(cable(CvOutput::normal(0, 1), "limiter.boost_db"))
        .unwrap();
    s.move_to(m(K::Eq, 0), 5).unwrap();
    assert_eq!(s.cv.cables().count(), 2);
    s.remove(m(K::Eq, 0)).unwrap();
    assert_eq!(s.cv.cables().count(), 1);
    // ORB-LFO2000 #1 takes every cable with it: they all leave its outputs
    s.remove(m(K::Lfo, 0)).unwrap();
    assert!(s.cv.is_empty());
}

/// AC #8: two instances of the metered units, each with its own meter, and the legacy fields
/// from the lowest-numbered instance in the rack (then from #2 when #1 goes).
#[test]
fn each_unit_instance_has_its_meters() {
    let mut bank = quiet_bank();
    bank.vinyl.enabled = true;
    bank.bitcrush.enabled = true;
    bank.rotary.enabled = true;
    bank.classcomp.enabled = true;
    bank.classcomp.threshold_db = -30.0;
    bank.classcomp.ratio = 8.0;
    bank.limiter.enabled = true;
    bank.limiter.boost_db = 30.0;
    let kinds = [
        K::Vinyl,
        K::Bitcrush,
        K::Bitcrush,
        K::Rotary,
        K::ClassComp,
        K::ClassComp,
        K::Limiter,
        K::Limiter,
    ];
    let mut s = settings(patch_of(&kinds), bank);
    // the two of each differ: F38-BCSH #1 quieter (its peak is its input's, so #2 sees
    // less), the others' #2 with other settings
    s.banks[0].bitcrush.level_db = -12.0;
    s.banks[1].classcomp.threshold_db = -50.0;
    s.banks[1].limiter.boost_db = 6.0;
    s.banks[1].rotary.speed = crate::master_rack::rotary::RotorSpeed::Fast;
    let mut rack = MasterRack::with_settings(s).unwrap();
    render(&mut rack, 8192, 0, 1024);
    // a second vinyl and rotary come in later: their turns start over
    s.insert(K::Vinyl, 1).unwrap();
    s.insert(K::Rotary, 5).unwrap();
    rack.set_settings(s).unwrap();
    render(&mut rack, 2048, 0, 1024);
    let mm = rack.meters.modules;
    let both = |name: &str, a: [f32; 4]| {
        assert!(a[0] > 0.0 && a[1] > 0.0 && a[0] != a[1], "{name}: {a:?}");
        assert_eq!(a[2..], [0.0, 0.0], "{name}");
    };
    both("ORB-ClassComp GR", mm.classcomp_gr_db);
    both("ORB-LIMAX GR", mm.limiter_gr_db);
    both("F38-BCSH peak", mm.crush_peak);
    both("ORB-Vinyl turn", mm.vinyl_turn);
    both("ORB-Rotary horn", mm.rotary.map(|r| r.horn));
    assert!(mm.crush_peak[0] > mm.crush_peak[1]);
    assert!(!mm.rotary[0].fast && mm.rotary[1].fast);
    let legacy = |rack: &MasterRack, i: usize| {
        let (m, mm) = (&rack.meters, &rack.meters.modules);
        assert_eq!(m.classcomp_gr_db, mm.classcomp_gr_db[i]);
        assert_eq!(m.limiter_gr_db, mm.limiter_gr_db[i]);
        assert_eq!(m.crush_peak, mm.crush_peak[i]);
        assert_eq!(m.vinyl_turn, mm.vinyl_turn[i]);
        let r = mm.rotary[i];
        assert_eq!(
            (m.rotary_horn, m.rotary_drum, m.rotary_fast),
            (r.horn, r.drum, r.fast)
        );
    };
    legacy(&rack, 0);
    // without the #1s: #2's, and #1's meters read their defaults
    for kind in [K::Vinyl, K::Bitcrush, K::Rotary, K::ClassComp, K::Limiter] {
        s.remove(m(kind, 0)).unwrap();
    }
    rack.set_settings(s).unwrap();
    render(&mut rack, 2048, 0, 1024);
    legacy(&rack, 1);
    let mm = rack.meters.modules;
    assert_eq!(mm.limiter_gr_db[0], 0.0);
    assert_eq!(mm.rotary[0], Default::default());
    assert!(rack.meters.rotary_fast);
}

/// The gain the next sample gets in the duck state `d` (the swap is due at `Out(64)`).
fn applied(d: crate::master_rack::Duck) -> f64 {
    use crate::master_rack::{Duck, duck_gain};
    match d {
        Duck::None => 1.0,
        Duck::Out(k) if k >= SWAP_FADE => duck_gain(false, 0),
        Duck::Out(k) => duck_gain(true, k),
        Duck::In(k) => duck_gain(false, k),
    }
}

/// AC #6, review round 1: a fade turned around halfway (the plan change undone during the fade
/// out, or another plan change during the fade in) goes on from the gain it had, without a
/// step, at any point of the fade, and ends.
#[test]
fn a_duck_turned_around_has_no_step() {
    use crate::master_rack::Duck;
    let s = settings(RackPatch::default(), quiet_bank());
    let mut s2 = s;
    s2.insert(K::Eq, 2).unwrap();
    let (u0, u2) = (RackUpdate::new(s).unwrap(), RackUpdate::new(s2).unwrap());
    // the largest step of a raised cosine over 64 samples: π/128
    let max_step = PI / 128.0 + 1e-12;
    // runs one frame at a time until the duck ends; returns the gains applied
    let run = |rack: &mut MasterRack, frames: Option<usize>| {
        let mut gains = vec![];
        let mut f = 0;
        while frames.map_or(rack.duck != Duck::None, |n| f < n) {
            gains.push(applied(rack.duck));
            rack.process_stereo(&mut [0.1], &mut [0.1]);
            f += 1;
            assert!(f < 1000, "the duck does not end");
        }
        gains
    };
    let smooth = |name: &str, g: &[f64]| {
        for w in g.windows(2) {
            assert!(
                (w[1] - w[0]).abs() <= max_step,
                "{name}: {} -> {}",
                w[0],
                w[1]
            );
        }
    };
    for k in [1, 2, 7, 31, 32, 33, 50, 62, 63] {
        // the change undone after k samples of the fade out
        let mut rack = MasterRack::with_settings(s).unwrap();
        rack.update(u2.clone());
        let before = run(&mut rack, Some(k));
        rack.update(u0.clone());
        assert_eq!(rack.duck, Duck::In(SWAP_FADE - 1 - k));
        assert!(!rack.swap_pending());
        let last = *before.last().unwrap();
        assert!((applied(rack.duck) - last).abs() < 1e-12, "out, k {k}");
        let after = run(&mut rack, None);
        smooth(&format!("out, k {k}"), &[before, after].concat());
        assert_eq!(rack.plan(), &u0.plan);
        // another change after k samples of the fade in
        let mut rack = MasterRack::with_settings(s).unwrap();
        rack.update(u2.clone());
        let before = run(&mut rack, Some(SWAP_FADE + k));
        assert_eq!(rack.plan(), &u2.plan);
        assert_eq!(rack.duck, Duck::In(k));
        rack.update(u0.clone());
        assert_eq!(rack.duck, Duck::Out(SWAP_FADE - 1 - k));
        let last = *before.last().unwrap();
        assert!((applied(rack.duck) - last).abs() < 1e-12, "in, k {k}");
        let after = run(&mut rack, None);
        smooth(&format!("in, k {k}"), &[before, after].concat());
        assert_eq!(rack.plan(), &u0.plan);
    }
}

// ---- CV per instance (task-205, docs/modular_rack.md 7.3) -----------------------------------

fn pref(key: &str) -> ParamRef {
    ParamRef::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

fn rack_cable(inst: u8, out: CvOutput, to: &str, trim: f32) -> RackCvCable {
    RackCvCable {
        from: CvSource::new(inst, out).unwrap(),
        to: pref(to).into(),
        trim,
    }
}

/// MASTER IN, ORB-LFO2000 #1 and #2 (the same default LFOs), ORB-EQ1 #1 and #2 in series,
/// each EQ with band 3 at 900 Hz, Q 1, 0 dB.
fn two_eq_settings() -> RackSettings {
    let mut bank = quiet_bank();
    bank.eq.enabled = true;
    bank.eq.bands[2].enabled = true;
    bank.eq.bands[2].freq = 900.0;
    bank.eq.bands[2].q = 1.0;
    settings(patch_of(&[K::Lfo, K::Lfo, K::Eq, K::Eq]), bank)
}

/// AC #2: CV cables from any ORB-LFO2000 instance into any instance's control; each applies to
/// its instance's bank only (two ORB-EQ1).
#[test]
fn a_cable_drives_the_control_of_its_instance_only() {
    let o = CvOutput::normal(0, 0);
    let gain1 = CvTarget::from(pref("eq.band3.gain_db"));
    let gain2 = CvTarget::from(pref("eq#2.band3.gain_db"));
    let p = pref("eq.band3.gain_db").param();
    // LFO #2 into EQ #2 alone: EQ #1 and the other banks stay the panel's
    let mut s = two_eq_settings();
    s.cv.plug(rack_cable(1, o, "eq#2.band3.gain_db", 0.5))
        .unwrap();
    let mut rack = MasterRack::with_settings(s).unwrap();
    let (mut l, mut r) = ([0.0f32; LFO_BLOCK], [0.0f32; LFO_BLOCK]);
    let mut gains = Vec::new();
    for _ in 0..200 {
        rack.process_stereo(&mut l, &mut r);
        assert!(rack.eff_valid);
        assert_eq!(rack.eff[0], s.banks[0]);
        assert_eq!(rack.eff[2..], s.banks[2..]);
        let g = rack.eff[1].eq.bands[2].gain_db;
        let mut want = s.banks[1];
        want.eq.bands[2].gain_db = g;
        assert_eq!(rack.eff[1], want, "only the cabled control moves");
        let lfo = &rack.meters.modules.lfo;
        let m = lfo[1].cv[o.index()].expect("LFO #2's jack meters its cable");
        assert_eq!((m.to, m.norm), (gain2, p.to_norm(g as f64) as f32));
        assert!(lfo[0].cv.iter().all(Option::is_none), "LFO #1 has no cable");
        gains.push(g);
    }
    let (lo, hi) = gains
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &g| (a.min(g), b.max(g)));
    assert!(lo == 0.0 && hi > 6.0, "EQ #2's gain swings ({lo} to {hi})");

    // and LFO #1 into EQ #1 with the opposite trim: the same LFO output moves the two EQs
    // opposite ways, each in its own bank
    s.cv.plug(rack_cable(0, o, "eq.band3.gain_db", -0.5))
        .unwrap();
    let mut rack = MasterRack::with_settings(s).unwrap();
    for (i, &g2) in gains.iter().enumerate() {
        rack.process_stereo(&mut l, &mut r);
        let (e1, e2) = (
            rack.eff[0].eq.bands[2].gain_db,
            rack.eff[1].eq.bands[2].gain_db,
        );
        assert_eq!(e2, g2, "block {i}: EQ #2 as with its cable alone");
        assert!((e1 + e2).abs() < 1e-4, "block {i}: {e1} and {e2}");
        let lfo = &rack.meters.modules.lfo;
        assert_eq!(lfo[0].cv[o.index()].map(|m| m.to), Some(gain1));
        assert_eq!(lfo[1].cv[o.index()].map(|m| m.to), Some(gain2));
    }
    // the legacy fields are the lowest instance's: LFO #1's
    assert_eq!(rack.meters.cv[o.index()].map(|m| m.to), Some(gain1));

    // the sound: EQ #2's cable changes it, a cable from an LFO not in the rack does not
    let n = 20_000;
    let plain = render(
        &mut MasterRack::with_settings(two_eq_settings()).unwrap(),
        n,
        0,
        333,
    );
    let mut one = two_eq_settings();
    one.cv
        .plug(rack_cable(1, o, "eq#2.band3.gain_db", 0.5))
        .unwrap();
    let moved = render(&mut MasterRack::with_settings(one).unwrap(), n, 0, 333);
    assert_ne!(moved.0, plain.0);
    let mut absent = two_eq_settings();
    absent
        .cv
        .plug(rack_cable(2, o, "eq#2.band3.gain_db", 0.5))
        .unwrap();
    let mut rack = MasterRack::with_settings(absent).unwrap();
    let dead = render(&mut rack, n, 0, 333);
    same_bits("left", &dead.0, &plain.0);
    same_bits("right", &dead.1, &plain.1);
    assert!(!rack.eff_valid);
    assert!(
        rack.meters
            .modules
            .lfo
            .iter()
            .all(|m| m.cv.iter().all(Option::is_none))
    );
}

/// Inserting ORB-LFO2000 #2 while #1 runs with cables leaves #1 alone (6.4): its outputs, its
/// cables' input state and the bank it modulates go on as without the insert. LFO #1's cables
/// drive its own rate (so a block on the panel's controls would move its phase for good), a
/// switch (its toggle state) and EQ #1's gain.
#[test]
fn inserting_an_lfo_keeps_the_running_lfos_state() {
    let mut bank = quiet_bank();
    bank.eq.enabled = true;
    bank.lfo.lfo[0].rate_hz = 2.0;
    bank.lfo.lfo[1].rate_hz = 0.7;
    let mut s = settings(patch_of(&[K::Lfo, K::Eq]), bank);
    for c in [
        rack_cable(0, CvOutput::normal(1, 0), "lfo.lfo1.rate_hz", 0.5),
        rack_cable(0, CvOutput::normal(0, 0), "eq.band3.enabled", 1.0),
        rack_cable(0, CvOutput::normal(0, 1), "eq.band3.gain_db", 0.5),
    ] {
        s.cv.plug(c).unwrap();
    }
    let mut with_lfo2 = s;
    with_lfo2.insert(K::Lfo, 0).unwrap();
    assert!(with_lfo2.patch.contains(m(K::Lfo, 1)));
    let insert = RackUpdate::new(with_lfo2).unwrap();

    let mut plain = MasterRack::with_settings(s).unwrap();
    let mut grown = MasterRack::with_settings(s).unwrap();
    let call = 100;
    for i in 0..400 {
        if i == 123 {
            grown.update(insert.clone());
        }
        for rack in [&mut plain, &mut grown] {
            rack.process_stereo(&mut [0.1f32; 100][..call], &mut [-0.1f32; 100][..call]);
        }
        let (a, b) = (&plain.meters.modules.lfo[0], &grown.meters.modules.lfo[0]);
        assert_eq!(a, b, "call {i}: LFO #1's outputs and cables");
        assert_eq!(
            plain.eff[0], grown.eff[0],
            "call {i}: the bank LFO #1 modulates"
        );
        assert_eq!(
            plain.slots.lfo[0].cv_hold, grown.slots.lfo[0].cv_hold,
            "call {i}"
        );
        assert_eq!(plain.ctl_left, grown.ctl_left, "call {i}: the control grid");
    }
    assert!(grown.plan().contains(m(K::Lfo, 1)), "the insert happened");
}

/// A cable on instance #2's ON switch keeps that instance in the path, as on #1 (5.3).
#[test]
fn a_cable_on_an_instances_on_switch_keeps_it_in_the_path() {
    let s = settings(patch_of(&[K::Lfo, K::Limiter, K::Limiter]), quiet_bank());
    assert_eq!(MasterRack::with_settings(s).unwrap().latency_samples(), 0);
    let mut cabled = s;
    cabled
        .cv
        .plug(rack_cable(0, CvOutput::SUM, "limiter#2.enabled", 1.0))
        .unwrap();
    let rack = MasterRack::with_settings(cabled).unwrap();
    assert_eq!(rack.latency_samples(), LOOKAHEAD_SAMPLES);
    // from an LFO that is not in the rack the cable does nothing
    let mut dead = s;
    dead.cv
        .plug(rack_cable(1, CvOutput::SUM, "limiter#2.enabled", 1.0))
        .unwrap();
    assert_eq!(
        MasterRack::with_settings(dead).unwrap().latency_samples(),
        0
    );
}

/// Removing an instance takes off the cables into its controls and, for ORB-LFO2000, out of
/// its outputs; the cables of the other instances stay.
#[test]
fn remove_takes_the_cv_cables_of_that_instance_only() {
    let mut s = two_eq_settings();
    let o = |j| CvOutput::normal(0, j);
    for c in [
        rack_cable(0, o(0), "eq.band3.gain_db", 0.5),
        rack_cable(0, o(1), "eq#2.band3.gain_db", 0.5),
        rack_cable(1, o(0), "eq#2.band3.freq", 0.5),
        rack_cable(1, o(1), "lfo.lfo1.rate_hz", 0.5),
    ] {
        s.cv.plug(c).unwrap();
    }
    let into = |s: &RackSettings| -> Vec<String> {
        s.cv.cables()
            .map(|c| format!("{}>{}", c.from, c.to.param().unwrap()))
            .collect()
    };
    s.remove(m(K::Eq, 1)).unwrap();
    assert_eq!(
        into(&s),
        [
            "lfo1.out1>eq.band3.gain_db",
            "lfo#2.lfo1.out2>lfo.lfo1.rate_hz"
        ]
    );
    s.remove(m(K::Lfo, 1)).unwrap();
    assert_eq!(into(&s), ["lfo1.out1>eq.band3.gain_db"]);
    s.remove(m(K::Eq, 0)).unwrap();
    assert!(s.cv.is_empty());
}

/// `place_unrouted` (task-206): a module with its own instance and no cable; the limits.
#[test]
fn place_unrouted_keeps_the_instance_adds_no_cable_and_keeps_the_limits() {
    let mut p = RackPatch::empty();
    // the instance it has, at the bottom, without a cable
    p.place_unrouted(m(K::Eq, 2)).unwrap();
    p.place_unrouted(m(K::Splitter, 0)).unwrap();
    assert_eq!(kinds(&p), [(K::Eq, 2), (K::Splitter, 0)]);
    assert_eq!(p.cables().count(), 0);
    // a module that is there is left as it is
    let before = p;
    p.place_unrouted(m(K::Eq, 2)).unwrap();
    assert_eq!(p, before);
    // a fixed module and an instance past the limit are refused
    assert_eq!(
        p.place_unrouted(ModuleRef::MASTER_IN),
        Err(PatchError::Fixed)
    );
    assert_eq!(
        p.place_unrouted(ModuleRef::MASTER_OUT),
        Err(PatchError::Fixed)
    );
    assert_eq!(p.place_unrouted(m(K::Eq, 4)), Err(PatchError::KindFull));
    assert_eq!(p, before);
    // the 24th fits, the 25th is refused
    let mut full = RackPatch::empty();
    let kinds = [
        K::Eq,
        K::Vinyl,
        K::Bitcrush,
        K::Rotary,
        K::Saturation,
        K::Compressor,
    ];
    for k in kinds {
        for inst in 0..MAX_COPIES as u8 {
            full.place_unrouted(m(k, inst)).unwrap();
        }
    }
    assert_eq!(full.len(), MAX_MODULES);
    assert_eq!(
        full.place_unrouted(m(K::Limiter, 0)),
        Err(PatchError::RackFull)
    );
    // a patch built this way takes cables like any other
    p.connect(m(K::Eq, 2).output(0), m(K::Splitter, 0).input(0))
        .unwrap();
    assert_eq!(p.cables().count(), 1);
}

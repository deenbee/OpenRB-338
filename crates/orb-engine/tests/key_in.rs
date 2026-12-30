//! ORB-ClassComp's KEY IN (task-283, docs/modular_rack.md 15): what the detector and SOLO hear
//! of the cable in it, when it arrives, and that without one nothing changes. The rack alone, fed
//! by hand; `machines.rs` runs it with the engine.

use orb_engine::frame::Route;
use orb_engine::master_rack::{
    CLASSCOMP_KEY_IN, LOOKAHEAD_SAMPLES, MACHINES, MASTER_IN_KEY808, MachineIn, MasterRack,
    ModuleKind, ModuleRef, PortRef, RackSettings, RackUpdate,
};

const N: usize = 256;
const CC: ModuleRef = ModuleRef::new(ModuleKind::ClassComp, 0);
const CC2: ModuleRef = ModuleRef::new(ModuleKind::ClassComp, 1);
const LIM: ModuleRef = ModuleRef::new(ModuleKind::Limiter, 0);

/// A machine that is not in the way: the 909.
const M: usize = 3;

fn machine() -> PortRef {
    ModuleRef::machine(M).output(0)
}

/// A rack that is on with ORB-ClassComps only, `n` in series, on IN, 4:1 above -20 dB.
fn comps(n: usize) -> RackSettings {
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let movable: Vec<ModuleRef> = s.patch.modules().to_vec();
    for m in movable {
        s.patch.remove(m).unwrap();
    }
    for k in 0..n {
        s.insert(ModuleKind::ClassComp, k).unwrap();
        let c = &mut s.banks[k].classcomp;
        (c.enabled, c.key_in, c.ratio, c.threshold_db) = (true, true, 4.0, -20.0);
        (c.attack_ms, c.release_ms) = (1.0, 50.0);
    }
    s
}

/// `s` with a cable, the KEYs after it.
fn plugged(mut s: RackSettings, from: PortRef, to: PortRef) -> RackSettings {
    let was = s.patch;
    s.patch.connect(from, to).unwrap();
    s.follow_key_ins(&was);
    s
}

type Pair = [Vec<f32>; 2];

/// The rack over `mix`, with `tap` as what the 909 plays and `drum` as the 808's key. The
/// updates come before the call they are for. The output and the gain reduction of each call.
fn run(
    updates: &[(usize, RackSettings)],
    mix: &Pair,
    tap: &Pair,
    drum: &[f32],
) -> (Pair, Vec<[f32; 2]>) {
    let mut rack = MasterRack::with_settings(updates[0].1).unwrap();
    let mut out = mix.clone();
    let mut gr = Vec::new();
    let quiet = vec![0.0; N];
    for call in 0..mix[0].len() / N {
        for (_, s) in updates[1..].iter().filter(|u| u.0 == call) {
            rack.update(RackUpdate::new(*s).unwrap());
        }
        let r = call * N..(call + 1) * N;
        let fed = Some(tap.each_ref().map(|t| &t[r.clone()]));
        let mut ins: [MachineIn; 2] = [[None; MACHINES]; 2];
        match rack.direct()[M] {
            Route::Mix => {}
            Route::Tap => ins[1][M] = fed,
            Route::Direct => (ins[0][M], ins[1][M]) = (fed, fed),
        }
        let [left, right] = &mut out;
        let key = Some([&drum[r.clone()], &quiet[..]]);
        let (l, r) = (&mut left[r.clone()], &mut right[r]);
        rack.process_stereo_tapped(l, r, key, ins[0], ins[1]);
        let [a, b, ..] = rack.meters.modules.classcomp_gr_db;
        gr.push([a, b]);
    }
    (out, gr)
}

fn tone(hz: f64, amp: f64, len: usize) -> Vec<f32> {
    let w = 2.0 * std::f64::consts::PI * hz / 44_100.0;
    (0..len)
        .map(|i| (amp * (w * i as f64).sin()) as f32)
        .collect()
}

fn silence(len: usize) -> Pair {
    [vec![0.0; len], vec![0.0; len]]
}

/// An impulse at `at`, a different one per side.
fn impulse(at: usize, len: usize) -> Pair {
    let mut p = silence(len);
    (p[0][at], p[1][at]) = (0.1, 0.05);
    p
}

/// Where the largest sample is, and that it is the same place on both sides.
fn peak(p: &Pair) -> usize {
    let at = |v: &[f32]| {
        let m = v.iter().map(|x| x.abs()).fold(0.0, f32::max);
        assert!(m > 0.01, "nothing arrives: {m}");
        v.iter().position(|x| x.abs() == m).unwrap()
    };
    assert_eq!(at(&p[0]), at(&p[1]));
    at(&p[0])
}

/// The cable drives the detector, in stereo and without being heard; SOLO lets it be heard.
#[test]
fn the_key_in_compresses_the_mix_and_only_solo_plays_it() {
    let len = 64 * N;
    let mix = [tone(500.0, 0.05, len), tone(500.0, 0.05, len)];
    // loud in calls 16 to 31, on the right only
    let mut key = silence(len);
    key[1][16 * N..32 * N].copy_from_slice(&tone(200.0, 0.8, 16 * N));
    let s = plugged(comps(1), machine(), CC.input(CLASSCOMP_KEY_IN));
    let (out, gr) = run(&[(0, s)], &mix, &key, &vec![0.0; len]);
    assert_eq!(gr[14][0], 0.0);
    assert!(gr[24][0] > 6.0, "{}", gr[24][0]);
    // three releases later
    assert!(gr[60][0] < 0.1 * gr[24][0], "{}", gr[60][0]);
    // the mix is only turned down: silence stays silence
    for i in 0..len {
        assert!(out[0][i].abs() <= mix[0][i].abs() + 1e-7, "{i}");
    }
    let (out, _) = run(&[(0, s)], &silence(len), &key, &vec![0.0; len]);
    assert!(out.iter().flatten().all(|&x| x == 0.0));
    // SOLO
    let mut solo = s;
    solo.banks[0].classcomp.solo = true;
    solo.banks[0].classcomp.sidechain = false;
    let (out, _) = run(&[(0, solo)], &mix, &key, &vec![0.0; len]);
    for i in 0..len {
        for side in 0..2 {
            assert!((out[side][i] - key[side][i]).abs() < 1e-6, "{side} {i}");
        }
    }
    // HPF takes the lows out of it, as of the other keys
    solo.banks[0].classcomp.sidechain = true;
    let low = [tone(30.0, 0.5, len), tone(30.0, 0.5, len)];
    let (out, _) = run(&[(0, solo)], &mix, &low, &vec![0.0; len]);
    let top = out[0][len / 2..]
        .iter()
        .fold(0.0, |m: f32, x| m.max(x.abs()));
    assert!(top < 0.25, "{top}");
}

/// On IN with no cable the compressor hears nothing: the mix passes, however loud.
#[test]
fn in_without_a_cable_does_not_compress() {
    let len = 32 * N;
    let mix = [tone(500.0, 0.9, len), tone(700.0, 0.9, len)];
    let (out, gr) = run(&[(0, comps(1))], &mix, &mix, &mix[0]);
    assert!(gr.iter().all(|g| g[0] == 0.0));
    for (o, m) in out.iter().flatten().zip(mix.iter().flatten()) {
        assert!((o - m).abs() < 1e-6);
    }
}

/// With MIX or the 808 selected, a cable in the KEY IN changes no sample.
#[test]
fn a_cable_that_is_not_selected_changes_nothing() {
    use orb_engine::master_rack::KeySource;
    let len = 32 * N;
    let mix = [tone(500.0, 0.5, len), tone(700.0, 0.6, len)];
    let drum = tone(90.0, 0.7, len);
    for key in [KeySource::Mix, KeySource::Tr808] {
        let mut s = comps(1);
        s.banks[0].classcomp.key = key;
        s.banks[0].classcomp.key_in = false;
        let (want, _) = run(&[(0, s)], &mix, &mix, &drum);
        assert!(want != mix, "{key:?} compresses nothing");
        s = plugged(s, machine(), CC.input(CLASSCOMP_KEY_IN));
        assert!(s.banks[0].classcomp.key_in);
        s.banks[0].classcomp.key_in = false;
        let (got, _) = run(&[(0, s)], &mix, &mix, &drum);
        assert!(got == want, "{key:?}");
    }
}

/// The key and the audio meet in time whichever of the two comes through a limiter, and the
/// 808's internal key with them.
#[test]
fn the_key_arrives_with_the_audio_on_every_path() {
    const AT: usize = 1000;
    let len = 32 * N;
    let key_in = CC.input(CLASSCOMP_KEY_IN);
    let limited = |s: &mut RackSettings| {
        s.banks[0].limiter.enabled = true;
        s.banks[0].limiter.boost_db = 0.0;
        s.banks[0].limiter.soft_clip = false;
    };
    // the limiter on the audio
    let mut on_audio = comps(1);
    on_audio.insert(ModuleKind::Limiter, 0).unwrap();
    limited(&mut on_audio);
    let on_audio = plugged(on_audio, machine(), key_in);
    // the limiter on the key
    let mut on_key = comps(1);
    on_key.insert(ModuleKind::Limiter, 1).unwrap();
    limited(&mut on_key);
    let end = ModuleRef::MASTER_OUT.input(0);
    on_key.patch.disconnect(end);
    on_key.patch.disconnect(LIM.input(0));
    on_key.patch.connect(CC.output(0), end).unwrap();
    on_key.patch.connect(LIM.output(0), key_in).unwrap();
    let on_key = plugged(on_key, machine(), LIM.input(0));
    // none
    let plain = plugged(comps(1), machine(), key_in);
    for (what, s, late) in [
        ("on the audio", on_audio, LOOKAHEAD_SAMPLES),
        ("on the key", on_key, LOOKAHEAD_SAMPLES),
        ("nowhere", plain, 0),
    ] {
        assert_eq!(s.direct()[M], Route::Tap, "{what}");
        let mut rack = MasterRack::with_settings(s).unwrap();
        rack.process_stereo(&mut [0.0; N], &mut [0.0; N]);
        assert_eq!(rack.latency_samples(), late, "{what}");
        let hit = impulse(AT, len);
        let no = silence(len);
        let quiet = vec![0.0; len];
        // the audio
        let mut s = s;
        s.banks[0].classcomp.key_in = true;
        let (out, _) = run(&[(0, s)], &hit, &no, &quiet);
        assert_eq!(peak(&out), AT + late, "the audio, the limiter {what}");
        // the cable, by SOLO
        let c = &mut s.banks[0].classcomp;
        (c.solo, c.sidechain) = (true, false);
        let (out, _) = run(&[(0, s)], &no, &hit, &quiet);
        assert_eq!(peak(&out), AT + late, "the cable, the limiter {what}");
        // the 808, by the selector
        s.banks[0].classcomp.key_in = false;
        s.banks[0].classcomp.key = orb_engine::master_rack::KeySource::Tr808;
        let (out, _) = run(&[(0, s)], &no, &no, &hit[0]);
        assert_eq!(peak(&out), AT + late, "the 808, the limiter {what}");
    }
}

/// Each copy has a KEY IN of its own, and MASTER IN's KEY OUTs go there as any output does.
#[test]
fn the_copies_listen_to_their_own_cables() {
    let len = 32 * N;
    let mix = [tone(500.0, 0.05, len), tone(500.0, 0.05, len)];
    let loud = [tone(200.0, 0.8, len), tone(200.0, 0.8, len)];
    let quiet = vec![0.0; len];
    let key808 = ModuleRef::MASTER_IN.output(MASTER_IN_KEY808);
    let s = plugged(comps(2), machine(), CC.input(CLASSCOMP_KEY_IN));
    let s = plugged(s, key808, CC2.input(CLASSCOMP_KEY_IN));
    let last = |tap: &Pair, drum: &[f32]| *run(&[(0, s)], &mix, tap, drum).1.last().unwrap();
    let [a, b] = last(&loud, &quiet);
    assert!(a > 6.0 && b == 0.0, "{a} {b}");
    let [a, b] = last(&silence(len), &loud[0]);
    assert!(a == 0.0 && b > 6.0, "{a} {b}");
}

/// Turning the KEY between MIX, 808 and IN while SOLO plays the key and while it does not: no
/// step. (Plugging and pulling is the engine's fade too: `machines.rs`.)
#[test]
fn the_selector_crosses_without_a_click() {
    let len = 160 * N;
    let mix = [tone(110.0, 0.4, len), tone(110.0, 0.4, len)];
    let tap = [tone(82.0, 0.4, len), tone(82.0, 0.4, len)];
    let drum = tone(55.0, 0.4, len);
    let click = |p: &Pair| {
        p[0][16 * N..]
            .windows(3)
            .map(|w| (w[2] as f64 - 2.0 * w[1] as f64 + w[0] as f64).abs())
            .fold(0.0, f64::max)
    };
    for solo in [false, true] {
        let mut base = comps(1);
        let c = &mut base.banks[0].classcomp;
        (c.key_in, c.solo, c.attack_ms) = (false, solo, 10.0);
        let cabled = plugged(base, machine(), CC.input(CLASSCOMP_KEY_IN));
        let mut on_mix = cabled;
        on_mix.banks[0].classcomp.key_in = false;
        let mut on_808 = on_mix;
        on_808.banks[0].classcomp.key = orb_engine::master_rack::KeySource::Tr808;
        let steps = [
            (0, on_mix),
            (40, cabled),
            (60, on_mix),
            (80, on_808),
            (100, cabled),
            (101, on_808),
            (120, cabled),
        ];
        let (still, _) = run(&[(0, on_mix)], &mix, &tap, &drum);
        let (x, _) = run(&steps, &mix, &tap, &drum);
        let (c, s) = (click(&x), click(&still));
        println!("solo {solo}: {c:.6} (still {s:.6})");
        assert!(c < s + 0.002, "solo {solo}: {c} (still {s})");
    }
}

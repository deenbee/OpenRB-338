//! Clicks of the controls while the audio plays (task-269, 270): each control moved by hand steps
//! (a new value per UI frame, about 60 a second, taken at a call's start), by one jump, and by
//! an ORB-LFO2000 cable (a new value per control block), against runs with the control still.
//!
//! The measure is the largest second difference of the output, `|x[n+1] - 2 x[n] + x[n-1]|`:
//! a low tone's is tiny, a step of the waveform reads its height, a spike of one sample twice
//! its height, and a slow change of the sound next to nothing.
//!
//! `cargo test --release -p orb-engine --lib -- --ignored --nocapture survey` prints the table
//! of every control, `... rack_cost` the cost of the units, `... saturation_cost` SATURATION's.

use super::params::{self, Kind, Param, ParamId, Unit};
use super::*;

/// Samples per call: one UI frame at 60 Hz.
const FRAME: usize = 735;
/// Calls before the first move, which the measure skips.
const LEAD: usize = 20;
/// Calls of a run.
const CALLS: usize = 120;

fn id(key: &str) -> ParamId {
    ParamId::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

/// The left and the right signal: sines `(Hz, amplitude)`, the right a little out of phase.
fn signal(parts: &[(f64, f64)]) -> [Vec<f32>; 2] {
    [0.0, 0.7].map(|phase| {
        (0..CALLS * FRAME)
            .map(|i| {
                let t = 2.0 * PI * i as f64 / SAMPLE_RATE;
                let x: f64 = parts
                    .iter()
                    .map(|(hz, amp)| amp * (hz * t + phase).sin())
                    .sum();
                x as f32
            })
            .collect()
    })
}

/// A low sine, where a jump has nothing to hide behind.
fn tone() -> [Vec<f32>; 2] {
    signal(&[(110.0, 0.3)])
}

/// A bass-heavy mix.
fn bass_mix() -> [Vec<f32>; 2] {
    signal(&[(46.0, 0.45), (92.0, 0.2), (225.0, 0.1), (890.0, 0.02)])
}

/// The largest second difference of a run from [`LEAD`] on: `moves` changes the settings
/// before each call from then on.
fn measure(
    sig: &[Vec<f32>; 2],
    start: &RackSettings,
    mut moves: impl FnMut(usize, &mut RackSettings),
) -> f64 {
    let mut s = *start;
    let mut rack = MasterRack::with_settings(s).unwrap();
    let [mut l, mut r] = sig.clone();
    for (call, (cl, cr)) in l.chunks_mut(FRAME).zip(r.chunks_mut(FRAME)).enumerate() {
        if call >= LEAD {
            let before = s;
            moves(call - LEAD, &mut s);
            if s != before {
                rack.update(RackUpdate::new(s).unwrap());
            }
        }
        let (k8, k9) = (cl.to_vec(), cr.to_vec());
        rack.process_stereo_keyed(cl, cr, Some([&k8, &k9]));
        rack.song_ticks += 1.0;
    }
    let mut worst = 0.0f64;
    for x in [&l, &r] {
        for w in x[(LEAD - 1) * FRAME..].windows(3) {
            worst = worst.max((w[2] as f64 - 2.0 * w[1] as f64 + w[0] as f64).abs());
        }
    }
    worst
}

/// `p` still at the 0..1 position `t`.
fn still(sig: &[Vec<f32>; 2], base: &RackSettings, p: &Param, t: f64) -> f64 {
    let mut s = *base;
    p.set_norm(&mut s.banks[0], t);
    measure(sig, &s, |_, _| ())
}

/// The still runs' largest measure over the positions from `a` to `b`.
fn still_worst(sig: &[Vec<f32>; 2], base: &RackSettings, p: &Param, a: f64, b: f64) -> f64 {
    (0..=4)
        .map(|i| still(sig, base, p, a + (b - a) * i as f64 / 4.0))
        .fold(0.0, f64::max)
}

/// A hand's drag between `a` and `b` and back, `step` of the knob's turn per UI frame.
fn drag(sig: &[Vec<f32>; 2], base: &RackSettings, p: &Param, (a, b): (f64, f64), step: f64) -> f64 {
    let mut s = *base;
    p.set_norm(&mut s.banks[0], a);
    let mut t = a;
    let mut dir = 1.0;
    measure(sig, &s, |_, s| {
        t += dir * step;
        if t >= b || t <= a {
            t = t.clamp(a, b);
            dir = -dir;
        }
        p.set_norm(&mut s.banks[0], t);
    })
}

/// Jumps between `a` and `b` every 7 calls (a double click, a preset, a switch, a selector).
fn jumps(sig: &[Vec<f32>; 2], base: &RackSettings, p: &Param, (a, b): (f64, f64)) -> f64 {
    let mut s = *base;
    p.set_norm(&mut s.banks[0], a);
    measure(sig, &s, |call, s| {
        p.set_norm(&mut s.banks[0], if (call / 7) % 2 == 0 { b } else { a });
    })
}

/// An LFO's 3 Hz sine through a cable, around the middle of `a` and `b` and up to both.
fn cabled(sig: &[Vec<f32>; 2], base: &RackSettings, key: &str, (a, b): (f64, f64)) -> f64 {
    let mut s = *base;
    let to = id(key);
    let p = to.param();
    // a switch toggles half of the time, from its position in the bank
    let t = if p.kind == Kind::Switch {
        a
    } else {
        (a + b) / 2.0
    };
    p.set_norm(&mut s.banks[0], t);
    s.banks[0].lfo.lfo[0].rate_hz = 3.0;
    let trim = if p.kind == Kind::Switch {
        1.0
    } else {
        ((b - a) / 2.0) as f32
    };
    s.cv.plug(CvCable {
        from: CvOutput::normal(0, 0),
        to,
        trim,
    })
    .unwrap();
    measure(sig, &s, |_, _| ())
}

/// A rack that is on with every unit off but `unit`, whose controls are set so that each of
/// them can be heard.
fn only(unit: Unit) -> RackSettings {
    let mut s = MasterRackSettings {
        active: true,
        ..MasterRackSettings::default()
    };
    for key in [
        "eq.sub_clean.enabled",
        "eq.enabled",
        "stereo.enabled",
        "vinyl.enabled",
        "bitcrush.enabled",
        "rotary.enabled",
        "saturation.enabled",
        "compressor.enabled",
        "classcomp.enabled",
        "limiter.enabled",
    ] {
        let p = id(key).param();
        p.set(&mut s, f64::from(u8::from(p.unit == unit)));
    }
    s.eq.low_cut.enabled = unit == Unit::Eq;
    for (band, hz) in
        s.eq.bands
            .iter_mut()
            .zip([80.0, 60.0, 110.0, 200.0, 900.0, 1500.0])
    {
        band.freq = hz;
        band.gain_db = 6.0;
    }
    s.vinyl.crackle = 0.0;
    s.vinyl.hiss = 0.0;
    s.vinyl.rumble = 0.0;
    s.bitcrush.rate = 0.0;
    s.bitcrush.bits = 16.0;
    s.rotary.drive = 0.5;
    s.saturation.drive = 4.0;
    s.saturation.mix = 1.0;
    s.compressor.threshold_db = -20.0;
    s.classcomp.threshold_db = -20.0;
    s.limiter.boost_db = 6.0;
    let mut rs = RackSettings::from_panel(&s);
    if unit == Unit::Mixer {
        rs.insert(ModuleKind::Mixer, 0).unwrap();
    }
    rs
}

/// AC #1: DRIVE, WARMTH and MIX moved by hand (slowly and fast), by a jump, and by a cable
/// make nothing above the still runs but the smooth change itself.
#[test]
fn saturation_knobs_do_not_click() {
    let mut worst: Vec<String> = Vec::new();
    for (name, sig) in [("tone", tone()), ("mix", bass_mix())] {
        for key in ["saturation.drive", "saturation.warmth", "saturation.mix"] {
            let base = only(Unit::Saturation);
            let p = id(key).param();
            let span = (0.1, 0.9);
            let quiet = still_worst(&sig, &base, p, span.0, span.1);
            let runs = [
                ("drag 0.2 %", drag(&sig, &base, p, span, 0.002)),
                ("drag 1 %", drag(&sig, &base, p, span, 0.01)),
                ("drag 10 %", drag(&sig, &base, p, span, 0.1)),
                ("jumps", jumps(&sig, &base, p, span)),
                ("cable", cabled(&sig, &base, key, span)),
            ];
            for (what, got) in runs {
                println!("{name:5} {key:18} {what:10} still {quiet:.6} moving {got:.6}");
                if got > quiet + CLICK {
                    worst.push(format!("{name} {key} {what}: {got:.6}, still {quiet:.6}"));
                }
            }
        }
    }
    assert!(worst.is_empty(), "clicks:\n{}", worst.join("\n"));
}

/// AC #2: ACTIVE on and off, and DRIVE through 0 (where the effect switches off), by hand and
/// by a cable.
#[test]
fn saturation_on_and_off_do_not_click() {
    let mut worst: Vec<String> = Vec::new();
    for (name, sig) in [("tone", tone()), ("mix", bass_mix())] {
        for drive in [4.0, 10.0] {
            let mut base = only(Unit::Saturation);
            base.banks[0].saturation.drive = drive;
            let on = id("saturation.enabled").param();
            let dr = id("saturation.drive").param();
            let quiet = still_worst(&sig, &base, dr, 0.0, drive as f64 / 10.0);
            let runs = [
                ("ACTIVE", jumps(&sig, &base, on, (1.0, 0.0))),
                (
                    "ACTIVE cable",
                    cabled(&sig, &base, "saturation.enabled", (1.0, 1.0)),
                ),
                ("DRIVE to 0", jumps(&sig, &base, dr, (0.0, 0.4))),
                ("DRIVE drag", drag(&sig, &base, dr, (0.0, 0.02), 0.002)),
                (
                    "DRIVE cable",
                    cabled(&sig, &base, "saturation.drive", (-0.2, 0.4)),
                ),
            ];
            for (what, got) in runs {
                println!("{name:5} drive {drive:4} {what:12} still {quiet:.6} moving {got:.6}");
                if got > quiet + CLICK {
                    worst.push(format!("{name} {drive} {what}: {got:.6}, still {quiet:.6}"));
                }
            }
        }
    }
    assert!(worst.is_empty(), "clicks:\n{}", worst.join("\n"));
}

/// The other controls task-269 smoothed: the ACTIVE of COMPRESSOR and ORB-ClassComp, and
/// ORB-Rotary's BLEND and MIC DISTANCE.
#[test]
fn the_other_smoothed_controls_do_not_click() {
    let sig = tone();
    for key in [
        "compressor.enabled",
        "classcomp.enabled",
        "rotary.blend",
        "rotary.mic_distance",
    ] {
        let p = id(key).param();
        let base = only(p.unit);
        let span = if p.kind == Kind::Switch {
            (0.0, 1.0)
        } else {
            (0.1, 0.9)
        };
        let quiet = still_worst(&sig, &base, p, span.0, span.1);
        for (what, got) in [
            ("jumps", jumps(&sig, &base, p, span)),
            ("cable", cabled(&sig, &base, key, span)),
        ] {
            println!("{key:20} {what} still {quiet:.6} moving {got:.6}");
            assert!(got <= quiet + 2.0 * CLICK, "{key} {what}: {got}, {quiet}");
        }
    }
}

/// A glide lands on the knob: from then on the output is, bit for bit, that of a rack which
/// never moved, also after DRIVE went through 0 and ACTIVE off and on.
#[test]
fn a_still_saturation_forgets_the_moves() {
    let shaped = |moves: bool| {
        let mut m = Saturator::default();
        m.start([if moves { 9.0 } else { 4.0 }, 0.3]);
        let sig = &bass_mix()[0];
        sig.iter()
            .map(|&x| m.process([x as f64; 2], [4.0, 0.3])[0].to_bits())
            .collect::<Vec<_>>()
    };
    let (a, b) = (shaped(true), shaped(false));
    assert_ne!(a[..1000], b[..1000]);
    assert_eq!(a[8820..], b[8820..], "after 0.2 s");
    // and the switch: exact ends, no fade in the first slice
    let mut on = OnFade::default();
    assert!(on.begin(true));
    assert_eq!(on.step(true), 1.0);
    let mut last = 1.0;
    for _ in 0..ON_FADE {
        let g = on.step(false);
        assert!(g < last && last - g < 0.004, "{last} {g}");
        last = g;
    }
    assert_eq!(last, 0.0);
    assert!(on.begin(true), "back after being out of the signal");
    assert!(on.step(true) > 0.0);
    assert!(!on.begin(true), "still in the signal");
}

/// DRIVE and WARMTH under cables sound the same whatever the calls' length: the glide keeps
/// its own grid of samples.
#[test]
fn a_modulated_saturation_does_not_depend_on_the_calls() {
    let mut s = only(Unit::Saturation);
    s.banks[0].lfo.lfo[1].waveform = Waveform::Square;
    s.banks[0].lfo.lfo[1].rate_hz = 7.0;
    for (from, key) in [(0, "saturation.drive"), (1, "saturation.warmth")] {
        s.cv.plug(CvCable {
            from: CvOutput::normal(from, 0),
            to: id(key),
            trim: 0.5,
        })
        .unwrap();
    }
    let render = |call: usize| {
        let mut rack = MasterRack::with_settings(s).unwrap();
        let [mut l, mut r] = bass_mix();
        for (cl, cr) in l.chunks_mut(call).zip(r.chunks_mut(call)) {
            rack.process_stereo(cl, cr);
        }
        (l, r)
    };
    assert_eq!(render(1024), render(333));
}

/// task-268: PAD switched by hand or by a cable is as TRIM jumping by the same 10 dB: the
/// corner of the gain's 10 ms glide, no step.
#[test]
fn the_pad_does_not_click() {
    let pad = id("input.pad").param();
    let trim = id("input.trim_db").param();
    let at = |db: f64| trim.to_norm(db);
    for (name, sig) in [("tone", tone()), ("mix", bass_mix())] {
        let base = only(Unit::Input);
        let quiet = still_worst(&sig, &base, pad, 0.0, 1.0);
        let knob = jumps(&sig, &base, trim, (at(0.0), at(-10.0)));
        for (what, got) in [
            ("jumps", jumps(&sig, &base, pad, (0.0, 1.0))),
            ("cable", cabled(&sig, &base, "input.pad", (0.0, 0.0))),
        ] {
            println!("{name:5} PAD {what} still {quiet:.6} moving {got:.6}, TRIM {knob:.6}");
            assert!(
                got <= 1.05 * knob.max(quiet),
                "{name} {what}: {got}, TRIM {knob}"
            );
            assert!(got <= quiet + 0.001, "{name} {what}: {got}, still {quiet}");
        }
    }
}

/// What a move may add to the second difference: -70 dB of full scale.
const CLICK: f64 = 0.0003;

/// What AC #1 of task-270 lets a move add.
const MOVE: f64 = 0.0006;

/// The rack in which control `p` is heard: [`only`] its unit, with what the control needs.
fn heard(p: &Param) -> RackSettings {
    let mut base = only(p.unit);
    let b = &mut base.banks[0];
    match p.key {
        "eq.low_cut.enabled" => b.eq.low_cut.freq = 100.0,
        "eq.high_cut.freq" | "eq.high_cut.steep" => b.eq.high_cut.enabled = true,
        "bitcrush.enabled" | "bitcrush.mode" => b.bitcrush.bits = 6.0,
        "vinyl.density" => b.vinyl.crackle = 0.4,
        "limiter.soft_clip_amount" => b.limiter.soft_clip = true,
        "limiter.true_peak" => b.limiter.boost_db = 9.0,
        "classcomp.solo" => b.classcomp.sidechain = true,
        "stereo.bass_mono" | "stereo.bass_mono_hz" => b.stereo.bass_mono_enabled = true,
        _ => {}
    }
    base
}

/// The measure of `p` still, dragged, jumping and moved by a cable.
fn every_move(sig: &[Vec<f32>; 2], base: &RackSettings, p: &Param) -> [f64; 4] {
    let (span, step) = match p.kind {
        Kind::Continuous => ((0.25, 0.75), 0.01),
        Kind::Switch => ((0.0, 1.0), 1.0),
        Kind::Stepped { steps } => ((0.0, 1.0), 1.0 / f64::from(steps - 1)),
    };
    [
        still_worst(sig, base, p, span.0, span.1),
        drag(sig, base, p, span, step),
        jumps(sig, base, p, span),
        cabled(sig, base, p.key, span),
    ]
}

/// The moves of the controls `keys` that add more than [`MOVE`] to the still runs fail;
/// `change` sets up the rack each control is heard in.
fn no_clicks(keys: &[&str], change: impl Fn(&mut RackSettings)) {
    let mut bad = Vec::new();
    for (name, sig) in [("tone", tone()), ("mix", bass_mix())] {
        for key in keys {
            let p = id(key).param();
            let mut base = heard(p);
            change(&mut base);
            let [still, moves @ ..] = every_move(&sig, &base, p);
            println!("{name:5} {key:24} still {still:.5} moving {moves:.5?}");
            if moves.iter().any(|&m| m > still + MOVE) {
                bad.push(format!(
                    "{name} {key}: still {still:.5}, moving {moves:.5?}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "clicks:\n{}", bad.join("\n"));
}

/// task-270: ORB-EQ1's switches, SUB CLEAN and the cuts.
#[test]
fn the_eq_switches_and_cuts_do_not_click() {
    let keys = [
        "eq.enabled",
        "eq.sub_clean.enabled",
        "eq.sub_clean.cutoff_hz",
        "eq.low_cut.enabled",
        "eq.low_cut.freq",
        "eq.low_cut.steep",
        "eq.high_cut.enabled",
        "eq.high_cut.freq",
        "eq.high_cut.steep",
    ];
    no_clicks(&keys, |_| ());
}

/// task-270: the bands' ON and STEREO / MID / SIDE.
#[test]
fn the_eq_bands_come_and_go_without_a_click() {
    let keys: Vec<String> = (1..=EQ_BANDS)
        .flat_map(|b| ["enabled", "target"].map(|c| format!("eq.band{b}.{c}")))
        .collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    no_clicks(&keys, |_| ());
}

/// task-270: the bands' GAIN (through 0 dB), FREQ and Q.
#[test]
fn the_eq_bands_knobs_do_not_click() {
    let keys: Vec<String> = (1..=EQ_BANDS)
        .flat_map(|b| ["gain_db", "freq", "q"].map(|c| format!("eq.band{b}.{c}")))
        .collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    no_clicks(&keys, |_| ());
}

/// task-270: STEREO, and ORB-ClassComp's SOLO.
#[test]
fn stereo_and_solo_do_not_click() {
    let keys = [
        "stereo.enabled",
        "stereo.bass_mono",
        "stereo.bass_mono_hz",
        "classcomp.solo",
    ];
    no_clicks(&keys, |_| ());
}

/// task-270: ORB-ClassComp's KEY and HPF while SOLO lets hear the key.
#[test]
fn the_key_does_not_click_in_solo() {
    no_clicks(&["classcomp.key"], |s| s.banks[0].classcomp.solo = true);
    no_clicks(&["classcomp.key"], |s| {
        s.banks[0].classcomp.solo = true;
        s.banks[0].classcomp.sidechain = true;
    });
    for key in KeySource::ALL {
        no_clicks(&["classcomp.sidechain"], |s| {
            s.banks[0].classcomp.solo = true;
            s.banks[0].classcomp.key = key;
        });
    }
}

/// task-270: ORB-Vinyl. Its ACTIVE by hand moves the rack's latency.
#[test]
fn the_vinyl_unit_does_not_click() {
    let keys = [
        "vinyl.enabled",
        "vinyl.cartridge",
        "vinyl.rpm45",
        "vinyl.wow",
        "vinyl.flutter",
        "vinyl.wear",
    ];
    no_clicks(&keys, |_| ());
}

/// task-270: ORB-Rotary, in SMOOTH and in CRUNCH.
#[test]
fn the_rotary_does_not_click() {
    let keys = [
        "rotary.enabled",
        "rotary.crunch",
        "rotary.drive",
        "rotary.xover_hz",
    ];
    no_clicks(&keys, |_| ());
    no_clicks(&["rotary.drive"], |s| s.banks[0].rotary.crunch = true);
}

/// task-270: ORB-LIMAX, pushed by its BOOST.
#[test]
fn the_limiter_does_not_click() {
    let keys = [
        "limiter.enabled",
        "limiter.ceiling_db",
        "limiter.soft_clip",
        "limiter.soft_clip_amount",
    ];
    no_clicks(&keys, |_| ());
}

/// task-270: F38-BCSH's ACTIVE and MODE where the crusher itself makes no steps to hide a
/// jump: at the full RATE and 16 bits, LEVEL down for ACTIVE.
#[test]
fn the_crushers_switches_do_not_click() {
    no_clicks(&["bitcrush.enabled"], |s| {
        s.banks[0].bitcrush.bits = 16.0;
        s.banks[0].bitcrush.level_db = -9.0;
    });
    // between BITCRUSH and HIGH CRUSH, whose signals are the same at 16 bits but for the
    // rounding, and with SINE CRUSH at a depth whose steps are heard: the switch adds nothing
    // to what the depth makes by itself
    for bits in [16.0, 6.0] {
        no_clicks(&["bitcrush.mode"], |s| s.banks[0].bitcrush.bits = bits);
    }
}

/// task-270: the ACTIVE of a delaying unit in one of two parallel paths. The other path's wait
/// at the mixer changes with it, and the key of an ORB-ClassComp below, heard by its SOLO.
#[test]
fn a_latency_change_does_not_click_where_paths_join() {
    for (name, sig) in [("tone", tone()), ("mix", bass_mix())] {
        for key in ["vinyl.enabled", "rotary.enabled", "limiter.enabled"] {
            for solo in [false, true] {
                let p = id(key).param();
                let mut base = only(p.unit);
                let sp = base.insert(ModuleKind::Splitter, 0).unwrap().module;
                let end = base.patch.len();
                let mx = base.insert(ModuleKind::Mixer, end).unwrap().module;
                base.patch.connect(sp.output(1), mx.input(1)).unwrap();
                let end = base.patch.len();
                let cc = base.insert(ModuleKind::ClassComp, end).unwrap().module;
                let bank = &mut base.banks[cc.inst as usize];
                bank.classcomp.enabled = solo;
                bank.classcomp.key = KeySource::Tr808;
                bank.classcomp.solo = true;
                let quiet = still_worst(&sig, &base, p, 0.0, 1.0);
                let got = jumps(&sig, &base, p, (0.0, 1.0));
                println!("{name:5} {key} solo {solo}: still {quiet:.5} moving {got:.5}");
                assert!(got <= quiet + MOVE, "{name} {key} {solo}: {got}, {quiet}");
            }
        }
    }
}

/// The output of a rack over `sig`, its settings changed before the calls `moves` says.
fn render(
    sig: &[Vec<f32>; 2],
    start: &RackSettings,
    call: usize,
    mut moves: impl FnMut(usize, &mut RackSettings),
) -> [Vec<f32>; 2] {
    let mut s = *start;
    let mut rack = MasterRack::with_settings(s).unwrap();
    let mut out = sig.clone();
    let [l, r] = &mut out;
    for (i, (l, r)) in l.chunks_mut(call).zip(r.chunks_mut(call)).enumerate() {
        let before = s;
        moves(i, &mut s);
        if s != before {
            rack.update(RackUpdate::new(s).unwrap());
        }
        rack.process_stereo(l, r);
    }
    out
}

/// The level of `x` in dB.
fn level_db(x: &[f32]) -> f64 {
    let sum: f64 = x.iter().map(|&x| f64::from(x).powi(2)).sum();
    10.0 * (sum / x.len() as f64 + 1e-20).log10()
}

/// White noise, the same in both channels.
fn noise() -> [Vec<f32>; 2] {
    let mut rng = Rng(0x270);
    let x: Vec<f32> = (0..CALLS * FRAME)
        .map(|_| (0.3 * rng.bipolar()) as f32)
        .collect();
    [x.clone(), x]
}

/// task-270: the ACTIVE of a delaying unit crosses from the one delay to the other without a
/// hole, where a duck (a plan change's) makes one of 3 ms. Measured as the lowest level of 64
/// samples around the switch against the whole signal's.
#[test]
fn a_latency_change_leaves_no_hole() {
    let sig = noise();
    let whole = level_db(&sig[0]);
    let at = 40 * FRAME;
    let hole = |out: &[Vec<f32>; 2]| {
        out[0][at - 256..at + 1024]
            .windows(64)
            .map(|w| level_db(w) - whole)
            .fold(0.0, f64::min)
    };
    let quiet = hole(&sig);
    // the units' sound out of the way: the delay alone
    let mut base = only(Unit::Input);
    let b = &mut base.banks[0];
    b.vinyl.mix = 0.0;
    b.rotary.mix = 0.0;
    b.limiter.boost_db = 0.0;
    for key in ["vinyl.enabled", "rotary.enabled", "limiter.enabled"] {
        let p = id(key).param();
        for on in [1.0, 0.0] {
            let mut s = base;
            p.set(&mut s.banks[0], 1.0 - on);
            let out = render(&sig, &s, FRAME, |call, s| {
                if call == 40 {
                    p.set(&mut s.banks[0], on);
                }
            });
            let got = hole(&out);
            println!("{key} to {on}: {got:.1} dB (still {quiet:.1})");
            assert!(got > quiet - 3.5, "{key} to {on}: {got}, still {quiet}");
        }
    }
    let duck = hole(&render(&sig, &base, FRAME, |call, s| {
        if call == 40 {
            s.insert(ModuleKind::Splitter, 0).unwrap();
        }
    }));
    println!("a plan change's duck: {duck:.1} dB");
    assert!(duck < -10.0, "{duck}");
}

/// task-270: while ORB-LIMAX switches, by hand or by a cable, its BOOST is never heard without
/// the limiter: the output stays under the input's peak and the ceiling. The ceiling holds
/// while its knob comes down too.
#[test]
fn the_limiter_switches_without_a_burst() {
    let sig = signal(&[(110.0, 0.5), (1_310.0, 0.3)]);
    let peak = |out: &[Vec<f32>; 2]| {
        out.iter()
            .flatten()
            .fold(0.0f64, |m, &x| m.max(f64::from(x).abs()))
    };
    let mut base = only(Unit::Limiter);
    base.banks[0].limiter.boost_db = 12.0;
    let ceiling = 10.0f64.powf(f64::from(base.banks[0].limiter.ceiling_db) / 20.0);
    let top = peak(&sig).max(ceiling);
    let on = id("limiter.enabled").param();
    let by_hand = peak(&render(&sig, &base, FRAME, |call, s| {
        on.set(&mut s.banks[0], f64::from(u8::from((call / 5) % 2 == 0)));
    }));
    let mut cable = base;
    cable.banks[0].lfo.lfo[0].rate_hz = 9.0;
    cable
        .cv
        .plug(CvCable {
            from: CvOutput::normal(0, 0),
            to: id("limiter.enabled"),
            trim: 1.0,
        })
        .unwrap();
    let by_cable = peak(&render(&sig, &cable, FRAME, |_, _| ()));
    println!("by hand {by_hand:.4}, by a cable {by_cable:.4}, top {top:.4}");
    assert!(by_hand <= top * 1.01 && by_cable <= top * 1.01);
}

/// The review of task-269: a compressor switched off and on again starts without the gain
/// reduction it had. Against one that has had the same level all the time, in 10 ms windows
/// after the switch's own fade: switched off in a loud part and on in a quiet one it is right
/// at once (the stale reduction held the quiet part down for its release), and on in a loud
/// part it is too loud only for its attack.
#[test]
fn a_compressor_comes_back_without_its_old_reduction() {
    let mut bad = Vec::new();
    for (name, level, limit) in [("quiet", 0.02f32, 0), ("loud", 1.0, 5)] {
        let mut all = signal(&[(110.0, 0.5)]);
        let mut sig = all.clone();
        for ch in 0..2 {
            for i in 0..CALLS * FRAME {
                all[ch][i] *= level;
                if i >= 40 * FRAME {
                    sig[ch][i] *= level;
                }
            }
        }
        for unit in [Unit::Compressor, Unit::ClassComp] {
            let mut base = only(unit);
            let b = &mut base.banks[0];
            b.compressor.threshold_db = -24.0;
            b.compressor.ratio = 8.0;
            b.compressor.makeup_db = 6.0;
            b.classcomp.threshold_db = -24.0;
            b.classcomp.ratio = 8.0;
            b.classcomp.output_db = 6.0;
            // off between the calls 35 and 60; the level changes meanwhile
            let through = render(&all, &base, FRAME, |_, _| ());
            let back = render(&sig, &base, FRAME, |call, s| {
                let on = !(35..60).contains(&call);
                s.banks[0].compressor.enabled = on && unit == Unit::Compressor;
                s.banks[0].classcomp.enabled = on && unit == Unit::ClassComp;
            });
            let from = 60 * FRAME + ON_FADE;
            let errors: Vec<f64> = (0..50)
                .map(|w| from + w * 441)
                .map(|o| level_db(&back[0][o..o + 441]) - level_db(&through[0][o..o + 441]))
                .collect();
            let long = errors.iter().filter(|e| e.abs() > 1.0).count();
            println!("{unit:?} {name}: {errors:+.1?}, over 1 dB for {long}0 ms");
            if long > limit {
                bad.push(format!("{unit:?} {name}: over 1 dB for {long}0 ms"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Controls under cables sound the same whatever the calls' length: the filters' glide has its
/// own grid of samples, and a switch starts its fade at a control block.
#[test]
fn modulated_filters_do_not_depend_on_the_calls() {
    let mut s = only(Unit::Eq);
    for unit in ["stereo", "vinyl", "bitcrush", "rotary", "limiter"] {
        id(&format!("{unit}.enabled"))
            .param()
            .set(&mut s.banks[0], 1.0);
    }
    s.banks[0].eq.high_cut.enabled = true;
    let keys = [
        "eq.enabled",
        "eq.sub_clean.enabled",
        "eq.low_cut.steep",
        "eq.high_cut.freq",
        "eq.band2.freq",
        "eq.band3.gain_db",
        "eq.band4.target",
        "eq.band5.q",
        "stereo.bass_mono",
        "vinyl.wear",
        "vinyl.enabled",
        "bitcrush.mode",
        "rotary.drive",
        "rotary.crunch",
        "limiter.enabled",
        "limiter.ceiling_db",
    ];
    for (i, key) in keys.iter().enumerate() {
        s.cv.plug(CvCable {
            from: CvOutput::from_index(i).unwrap(),
            to: id(key),
            trim: 0.7,
        })
        .unwrap();
    }
    s.banks[0].lfo.lfo[1].rate_hz = 7.0;
    let sig = bass_mix();
    let bits = |call: usize| {
        render(&sig, &s, call, |_, _| ()).map(|x| x.iter().map(|x| x.to_bits()).collect::<Vec<_>>())
    };
    assert!(bits(1024) == bits(333));
}

/// When a knob has arrived, the sound is the one of a rack that never moved.
#[test]
fn moved_filters_arrive() {
    let sig = bass_mix();
    let still = heard(id("eq.high_cut.freq").param());
    let moved = render(&sig, &still, FRAME, |call, s| {
        let there = call >= 40;
        let b = &mut s.banks[0];
        let home = &still.banks[0];
        let eq = &mut b.eq;
        eq.high_cut.freq = if there { home.eq.high_cut.freq } else { 700.0 };
        eq.bands[2].gain_db = if there { 6.0 } else { -9.0 };
        eq.bands[3].enabled = there;
        eq.bands[4].target = if there {
            EqTarget::Stereo
        } else {
            EqTarget::Side
        };
        eq.enabled = call != 30;
    });
    let still = render(&sig, &still, FRAME, |_, _| ());
    let worst = (100 * FRAME..CALLS * FRAME)
        .map(|i| (moved[0][i] - still[0][i]).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1e-6, "{worst}");
}

/// The survey of task-269 (AC #4): every control of every unit, moved every way. Prints; the
/// findings are in the task's notes.
#[test]
#[ignore = "a survey to read, not a check"]
fn survey_every_control() {
    let sigs = [tone(), bass_mix()];
    println!(
        "{:24} {:>8} {:>8} {:>8} {:>8} | {:>8} {:>8} {:>8} {:>8}",
        "control", "still", "drag", "jump", "cable", "still", "drag", "jump", "cable"
    );
    for pid in params::ids() {
        let p = pid.param();
        if p.unit == Unit::Lfo {
            continue; // no audio of its own: what it moves is the cable's column
        }
        let base = heard(p);
        let mut row = format!("{:24}", p.key);
        for sig in &sigs {
            for x in every_move(sig, &base, p) {
                row += &format!(" {x:8.5}");
            }
            row += " |";
        }
        println!("{row}");
    }
}

/// task-270 (AC #4): what a rack with one unit on takes per control block of 32 samples: still,
/// its knobs dragged by hand (a new value of each per UI frame), and each of them on a cable (a
/// new value per control block). And four ORB-EQ1 with every band and cut on.
#[test]
#[ignore = "a measurement, not a check"]
fn rack_cost() {
    let sig = bass_mix();
    // the best of 9 runs of a rack, ns per block
    let time = |base: &RackSettings, hand: &[(ParamId, u8)]| {
        let mut best = f64::MAX;
        for _ in 0..9 {
            let mut s = *base;
            let mut rack = MasterRack::with_settings(s).unwrap();
            let [mut l, mut r] = sig.clone();
            let updates: Vec<Option<Box<RackUpdate>>> = (0..CALLS)
                .map(|call| {
                    let t = 0.3 + 0.4 * (call as f64 * 0.37).sin().abs();
                    for &(id, inst) in hand {
                        id.param().set_norm(&mut s.banks[inst as usize], t);
                    }
                    (!hand.is_empty()).then(|| RackUpdate::new(s).unwrap())
                })
                .collect();
            let mut spent = Vec::with_capacity(CALLS);
            let t0 = std::time::Instant::now();
            for ((l, r), u) in l.chunks_mut(FRAME).zip(r.chunks_mut(FRAME)).zip(updates) {
                if let Some(u) = u {
                    rack.update(u);
                    // kept, so that nothing is freed in the time measured
                    spent.extend(std::iter::from_fn(|| rack.take_spent()));
                }
                rack.process_stereo(l, r);
            }
            std::hint::black_box(&l);
            best = best.min(t0.elapsed().as_secs_f64());
        }
        best * 1e9 / (CALLS * FRAME) as f64 * SLICE as f64
    };
    let real = SLICE as f64 / SAMPLE_RATE * 1e9;
    let base = time(&only(Unit::Input), &[]);
    println!("every unit off {base:7.0} ns per block of {SLICE}");
    let bands: Vec<String> = (1..=EQ_BANDS)
        .flat_map(|b| ["gain_db", "freq"].map(|c| format!("eq.band{b}.{c}")))
        .chain(
            [
                "eq.low_cut.freq",
                "eq.high_cut.freq",
                "eq.sub_clean.cutoff_hz",
            ]
            .map(String::from),
        )
        .collect();
    let bands: Vec<&str> = bands.iter().map(String::as_str).collect();
    let stereo = ["stereo.bass_mono_hz", "stereo.width"];
    let limiter = ["limiter.ceiling_db", "limiter.soft_clip_amount"];
    let rows: [(&str, Unit, usize, &[&str]); 8] = [
        ("ORB-EQ1", Unit::Eq, 1, &bands),
        ("4 x ORB-EQ1", Unit::Eq, 4, &bands),
        ("STEREO", Unit::Stereo, 1, &stereo),
        ("ORB-Vinyl", Unit::Vinyl, 1, &["vinyl.wow", "vinyl.wear"]),
        ("F38-BCSH", Unit::Bitcrush, 1, &["bitcrush.mode"]),
        (
            "ORB-Rotary",
            Unit::Rotary,
            1,
            &["rotary.drive", "rotary.xover_hz"],
        ),
        ("ORB-LIMAX", Unit::Limiter, 1, &limiter),
        ("ORB-ClassComp", Unit::ClassComp, 1, &["classcomp.solo"]),
    ];
    for (name, unit, copies, keys) in rows {
        let mut s = only(unit);
        let b = &mut s.banks[0];
        b.stereo.bass_mono_enabled = true;
        b.limiter.soft_clip = true;
        if unit == Unit::Eq {
            b.sub_clean.enabled = true;
            for cut in [&mut b.eq.low_cut, &mut b.eq.high_cut] {
                (cut.enabled, cut.steep) = (true, true);
            }
            for (i, band) in b.eq.bands.iter_mut().enumerate() {
                band.enabled = true;
                band.target = [EqTarget::Stereo, EqTarget::Mid, EqTarget::Side][i % 3];
            }
        }
        for i in 1..copies {
            s.insert(ModuleKind::Eq, 0).unwrap();
            s.banks[i] = s.banks[0];
        }
        let ids: Vec<(ParamId, u8)> = (0..copies as u8)
            .flat_map(|i| keys.iter().map(move |k| (id(k), i)))
            .collect();
        let mut cables = s;
        for _ in 1..copies {
            cables.insert(ModuleKind::Lfo, 0).unwrap();
        }
        for (n, &(id, inst)) in ids.iter().enumerate() {
            let out = CvOutput::from_index(n % keys.len()).unwrap();
            let cable = RackCvCable {
                from: CvSource::new(inst, out).unwrap(),
                to: params::ParamRef::new(id, inst).unwrap().into(),
                trim: 0.3,
            };
            cables.cv.plug(cable).unwrap();
        }
        let runs = [time(&s, &[]), time(&s, &ids), time(&cables, &[])];
        print!("{name:12}");
        for (what, ns) in ["still", "by hand", "cables"].iter().zip(runs) {
            print!("  {what} {ns:6.0} ns ({:.2} %)", ns / real * 100.0);
        }
        println!();
    }
}

/// The time SATURATION takes per control block of 32 samples: still, and gliding all the time.
#[test]
#[ignore = "a measurement, not a check"]
fn saturation_cost() {
    use super::modules::{ModuleAcc, RackModule, SaturationModule, SliceCtx, smooth_k};
    let sig = bass_mix();
    let mut inp = SILENCE;
    let mut out = [SILENCE];
    let mut bank = only(Unit::Saturation).banks[0];
    for (name, moving, on) in [
        ("still", false, true),
        ("moving", true, true),
        ("off", false, false),
    ] {
        let mut m = SaturationModule::default();
        bank.saturation.enabled = on;
        let blocks = sig[0].len() / SLICE;
        let mut best = f64::MAX;
        for _ in 0..20 {
            let t0 = std::time::Instant::now();
            for b in 0..blocks {
                for ch in 0..2 {
                    for i in 0..SLICE {
                        inp[ch][i] = sig[ch][b * SLICE + i] as f64;
                    }
                }
                if moving {
                    bank.saturation.drive = 2.0 + (b % 64) as f32 * 0.1;
                }
                let ctx = SliceCtx {
                    n: SLICE,
                    transport_playing: true,
                    smooth_k: smooth_k(),
                    path: Path::In,
                    share: &[1.0; SLICE],
                    key: &SILENCE,
                    key_delay: [0; 2],
                    in_delay: [[0; MAX_INPUTS]; 2],
                };
                m.process(&ctx, &bank, &[&inp], &mut out, &mut ModuleAcc::default());
                std::hint::black_box(&out);
            }
            best = best.min(t0.elapsed().as_secs_f64() / blocks as f64);
        }
        println!(
            "{name:7} {:7.0} ns per block of {SLICE}, {:.3} % of real time",
            best * 1e9,
            best * SAMPLE_RATE / SLICE as f64 * 100.0
        );
    }
}

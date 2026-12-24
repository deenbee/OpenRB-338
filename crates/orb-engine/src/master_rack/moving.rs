//! Clicks of the controls while the audio plays (task-269): each control moved by hand steps
//! (a new value per UI frame, about 60 a second, taken at a call's start), by one jump, and by
//! an ORB-LFO2000 cable (a new value per control block), against runs with the control still.
//!
//! The measure is the largest second difference of the output, `|x[n+1] - 2 x[n] + x[n-1]|`:
//! a low tone's is tiny, a step of the waveform reads its height, a spike of one sample twice
//! its height, and a slow change of the sound next to nothing.
//!
//! `cargo test --release -p orb-engine --lib -- --ignored --nocapture survey` prints the table
//! of every control, `... saturation_cost` the cost of SATURATION.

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
                rack.update(&RackUpdate::new(s).unwrap());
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
        let mut base = only(p.unit);
        // what the control needs to be heard
        let b = &mut base.banks[0];
        match p.key {
            "eq.low_cut.enabled" => b.eq.low_cut.freq = 100.0,
            "eq.high_cut.freq" | "eq.high_cut.steep" => b.eq.high_cut.enabled = true,
            "bitcrush.enabled" | "bitcrush.mode" => b.bitcrush.bits = 6.0,
            "vinyl.density" => b.vinyl.crackle = 0.4,
            "limiter.soft_clip_amount" => b.limiter.soft_clip = true,
            "limiter.true_peak" => b.limiter.boost_db = 9.0,
            "classcomp.solo" => b.classcomp.sidechain = true,
            "stereo.bass_mono" => b.stereo.bass_mono_enabled = true,
            _ => {}
        }
        let (span, step) = match p.kind {
            Kind::Continuous => ((0.25, 0.75), 0.01),
            Kind::Switch => ((0.0, 1.0), 1.0),
            Kind::Stepped { steps } => ((0.0, 1.0), 1.0 / f64::from(steps - 1)),
        };
        let mut row = format!("{:24}", p.key);
        for sig in &sigs {
            let v = [
                still_worst(sig, &base, p, span.0, span.1),
                drag(sig, &base, p, span, step),
                jumps(sig, &base, p, span),
                cabled(sig, &base, p.key, span),
            ];
            for x in v {
                row += &format!(" {x:8.5}");
            }
            row += " |";
        }
        println!("{row}");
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
                    in_path: true,
                    key: &SILENCE,
                    key_delay: 0,
                    in_delay: [0; MAX_INPUTS],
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

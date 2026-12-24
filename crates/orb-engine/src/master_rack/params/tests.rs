use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// Every key the registry has ever had, in the order they were added. A key never changes or
/// goes away (files and cables store it); a new control appends its key here. The one change:
/// SUB CLEAN's `sub_clean.enabled` and `sub_clean.cutoff_hz` became ORB-EQ1's
/// `eq.sub_clean.*` (task-235, decided in task-234); the `.rbr` reader maps the old keys.
const FROZEN_KEYS: &[&str] = &[
    "input.trim_db",
    "eq.sub_clean.enabled",
    "eq.sub_clean.cutoff_hz",
    "eq.enabled",
    "eq.low_cut.enabled",
    "eq.low_cut.freq",
    "eq.low_cut.steep",
    "eq.high_cut.enabled",
    "eq.high_cut.freq",
    "eq.high_cut.steep",
    "eq.band1.enabled",
    "eq.band1.freq",
    "eq.band1.gain_db",
    "eq.band1.q",
    "eq.band1.target",
    "eq.band2.enabled",
    "eq.band2.freq",
    "eq.band2.gain_db",
    "eq.band2.q",
    "eq.band2.target",
    "eq.band3.enabled",
    "eq.band3.freq",
    "eq.band3.gain_db",
    "eq.band3.q",
    "eq.band3.target",
    "eq.band4.enabled",
    "eq.band4.freq",
    "eq.band4.gain_db",
    "eq.band4.q",
    "eq.band4.target",
    "eq.band5.enabled",
    "eq.band5.freq",
    "eq.band5.gain_db",
    "eq.band5.q",
    "eq.band5.target",
    "eq.band6.enabled",
    "eq.band6.freq",
    "eq.band6.gain_db",
    "eq.band6.q",
    "eq.band6.target",
    "eq.output_db",
    "stereo.enabled",
    "stereo.bass_mono",
    "stereo.bass_mono_hz",
    "stereo.width",
    "vinyl.enabled",
    "vinyl.cartridge",
    "vinyl.rpm45",
    "vinyl.crackle",
    "vinyl.density",
    "vinyl.hiss",
    "vinyl.rumble",
    "vinyl.wow",
    "vinyl.flutter",
    "vinyl.wear",
    "vinyl.mix",
    "bitcrush.enabled",
    "bitcrush.mode",
    "bitcrush.rate",
    "bitcrush.bits",
    "bitcrush.mix",
    "bitcrush.level_db",
    "rotary.enabled",
    "rotary.slow_trim",
    "rotary.fast",
    "rotary.fast_trim",
    "rotary.stop",
    "rotary.auto_s",
    "rotary.drive",
    "rotary.crunch",
    "rotary.xover_hz",
    "rotary.accel",
    "rotary.doppler",
    "rotary.blend",
    "rotary.mic_distance",
    "rotary.mix",
    "rotary.volume_db",
    "saturation.enabled",
    "saturation.drive",
    "saturation.warmth",
    "saturation.mix",
    "compressor.enabled",
    "compressor.threshold_db",
    "compressor.ratio",
    "compressor.attack_ms",
    "compressor.release_ms",
    "compressor.release_auto",
    "compressor.knee_db",
    "compressor.makeup_db",
    "compressor.mix",
    "compressor.sidechain_hpf",
    "compressor.sidechain_hz",
    "classcomp.enabled",
    "classcomp.input_db",
    "classcomp.threshold_db",
    "classcomp.soft_knee",
    "classcomp.ratio",
    "classcomp.key",
    "classcomp.sidechain",
    "classcomp.solo",
    "classcomp.attack_ms",
    "classcomp.release_ms",
    "classcomp.adapt_release",
    "classcomp.output_db",
    "limiter.enabled",
    "limiter.boost_db",
    "limiter.ceiling_db",
    "limiter.release_ms",
    "limiter.true_peak",
    "limiter.soft_clip",
    "limiter.soft_clip_amount",
    // task-194: ORB-LFO2000
    "lfo.lfo1.on",
    "lfo.lfo1.rate_hz",
    "lfo.lfo1.sync",
    "lfo.lfo1.division",
    "lfo.lfo1.waveform",
    "lfo.lfo1.level",
    "lfo.lfo1.phase_deg",
    "lfo.lfo1.shuffle",
    "lfo.lfo1.lag",
    "lfo.lfo2.on",
    "lfo.lfo2.rate_hz",
    "lfo.lfo2.sync",
    "lfo.lfo2.division",
    "lfo.lfo2.waveform",
    "lfo.lfo2.level",
    "lfo.lfo2.phase_deg",
    "lfo.lfo2.shuffle",
    "lfo.lfo2.lag",
    "lfo.cross",
    // task-213: the 4-channel mixer
    "mixer.ch1.level_db",
    "mixer.ch1.pan",
    "mixer.ch2.level_db",
    "mixer.ch2.pan",
    "mixer.ch3.level_db",
    "mixer.ch3.pan",
    "mixer.ch4.level_db",
    "mixer.ch4.pan",
    "input.pad",
];

fn id(key: &str) -> ParamId {
    ParamId::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

/// Settings with every control away from its default, inside its range.
fn varied() -> MasterRackSettings {
    let mut s = MasterRackSettings {
        active: true,
        input_trim_db: -3.5,
        input_pad: true,
        ..Default::default()
    };
    s.sub_clean = super::super::SubCleanSettings {
        enabled: false,
        cutoff_hz: 33.0,
    };
    s.eq.enabled = false;
    s.eq.low_cut.enabled = true;
    s.eq.low_cut.freq = 61.0;
    s.eq.low_cut.steep = true;
    s.eq.high_cut.enabled = true;
    s.eq.high_cut.freq = 12_345.0;
    s.eq.high_cut.steep = true;
    for (i, b) in s.eq.bands.iter_mut().enumerate() {
        b.enabled = i % 2 == 0;
        b.freq = 37.0 * (i as f32 + 1.5).powi(3);
        b.gain_db = -11.0 + 4.3 * i as f32;
        b.q = 0.4 + 1.7 * i as f32;
        b.target = EQ_TARGETS[(i + 1) % 3];
    }
    s.eq.output_db = 2.25;
    s.stereo.enabled = false;
    s.stereo.bass_mono_enabled = false;
    s.stereo.bass_mono_freq = 140.0;
    s.stereo.width = 1.7;
    let v = &mut s.vinyl;
    v.enabled = true;
    v.cartridge = Cartridge::Ceramic;
    v.rpm45 = true;
    (v.crackle, v.density, v.hiss, v.rumble) = (0.1, 0.9, 0.55, 0.0);
    (v.wow, v.flutter, v.wear, v.mix) = (1.0, 0.77, 0.33, 0.6);
    let b = &mut s.bitcrush;
    b.enabled = true;
    b.mode = CrushMode::SineCrush;
    (b.rate, b.bits, b.mix, b.level_db) = (0.8, 3.3, 0.25, -7.0);
    let r = &mut s.rotary;
    r.enabled = true;
    (r.drive, r.crunch, r.xover_hz, r.accel) = (0.9, true, 1_234.0, 0.1);
    (r.speed, r.stop, r.slow_trim, r.fast_trim) = (RotorSpeed::Fast, true, -0.6, 0.45);
    (r.auto_s, r.doppler, r.blend, r.mic_distance) = (12.5, 0.95, 0.15, 0.85);
    (r.mix, r.volume_db) = (0.4, -9.0);
    let sat = &mut s.saturation;
    (sat.enabled, sat.drive, sat.warmth, sat.mix) = (false, 7.5, 0.2, 0.85);
    let c = &mut s.compressor;
    (c.enabled, c.threshold_db, c.ratio, c.attack_ms) = (false, -21.0, 6.5, 0.7);
    (c.release_ms, c.sidechain_hpf, c.sidechain_hz) = (640.0, false, 150.0);
    (c.makeup_db, c.mix, c.knee_db) = (9.0, 0.35, 0.0);
    let cc = &mut s.classcomp;
    (cc.enabled, cc.input_db, cc.threshold_db, cc.soft_knee) = (true, 5.0, -30.0, false);
    (cc.ratio, cc.attack_ms, cc.release_ms) = (CLASSCOMP_RATIO_INF, 55.0, 15.0);
    (cc.adapt_release, cc.key, cc.sidechain) = (true, KeySource::Tr909, true);
    (cc.solo, cc.output_db) = (true, 18.0);
    let l = &mut s.limiter;
    (l.enabled, l.boost_db, l.ceiling_db, l.release_ms) = (false, 7.0, -2.2, 125.0);
    (l.true_peak, l.soft_clip, l.soft_clip_amount) = (false, true, 0.9);
    for (i, o) in s.lfo.lfo.iter_mut().enumerate() {
        (o.on, o.rate_hz, o.sync, o.division) = (i == 1, 0.3 + 7.0 * i as f32, i == 0, 5 + i as u8);
        (o.waveform, o.level, o.phase_deg) = (Waveform::ALL[3 + i], 0.6, 45.0 + 90.0 * i as f32);
        (o.shuffle, o.lag) = (0.2 + 0.3 * i as f32, 0.7 - 0.5 * i as f32);
    }
    s.lfo.cross = -0.35;
    for (i, c) in s.mixer.ch.iter_mut().enumerate() {
        (c.level_db, c.pan) = (-45.0 + 12.5 * i as f32, -0.75 + 0.5 * i as f32);
    }
    s
}

/// The leaves of a value's `Debug` form, by path (`eq.bands[2].freq`).
fn flatten(debug: &str) -> BTreeMap<String, String> {
    struct P<'a> {
        b: &'a [u8],
        i: usize,
    }
    impl P<'_> {
        fn ws(&mut self) {
            while self.i < self.b.len() && self.b[self.i] == b' ' {
                self.i += 1;
            }
        }
        fn peek(&mut self) -> u8 {
            self.ws();
            self.b.get(self.i).copied().unwrap_or(0)
        }
        fn token(&mut self) -> String {
            self.ws();
            let start = self.i;
            while self.i < self.b.len() && !b" ,:{}[]".contains(&self.b[self.i]) {
                self.i += 1;
            }
            String::from_utf8(self.b[start..self.i].to_vec()).unwrap()
        }
        fn join(path: &str, name: &str) -> String {
            if path.is_empty() {
                name.to_string()
            } else {
                format!("{path}.{name}")
            }
        }
        fn value(&mut self, path: &str, out: &mut BTreeMap<String, String>) {
            if self.peek() == b'[' {
                self.i += 1;
                let mut k = 0;
                while self.peek() != b']' {
                    self.value(&format!("{path}[{k}]"), out);
                    k += 1;
                    if self.peek() == b',' {
                        self.i += 1;
                    }
                }
                self.i += 1;
                return;
            }
            let tok = self.token();
            if self.peek() != b'{' {
                out.insert(path.to_string(), tok);
                return;
            }
            self.i += 1;
            while self.peek() != b'}' {
                let name = self.token();
                assert_eq!(self.peek(), b':', "{path}.{name}");
                self.i += 1;
                self.value(&Self::join(path, &name), out);
                if self.peek() == b',' {
                    self.i += 1;
                }
            }
            self.i += 1;
        }
    }
    let mut out = BTreeMap::new();
    let mut p = P {
        b: debug.as_bytes(),
        i: 0,
    };
    p.value("", &mut out);
    assert_eq!(p.i, debug.len(), "unparsed Debug tail");
    out
}

fn leaves(s: &MasterRackSettings) -> BTreeMap<String, String> {
    flatten(&format!("{s:?}"))
}

#[test]
fn the_table_is_well_formed() {
    let mut keys = BTreeSet::new();
    let mut labels = BTreeSet::new();
    for p in params() {
        assert!(keys.insert(p.key), "duplicate key {}", p.key);
        assert!(
            labels.insert((p.unit, p.label)),
            "duplicate label {}",
            p.label
        );
        assert!(
            p.key.starts_with(&format!("{}.", p.unit.key())),
            "{} is not in unit {:?}",
            p.key,
            p.unit
        );
        assert!(
            p.key
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._".contains(&c)),
            "{}",
            p.key
        );
        assert!(
            !p.label.is_empty() && p.label.len() <= 10,
            "label {:?}",
            p.label
        );
        assert!(p.min < p.max, "{}", p.key);
        match p.kind {
            Kind::Continuous => {}
            Kind::Switch => assert_eq!((p.min, p.max, p.curve), (0.0, 1.0, Curve::Linear)),
            Kind::Stepped { steps } => {
                assert!(steps >= 2, "{}", p.key);
                assert_eq!((p.min, p.max), (0.0, f64::from(steps - 1)), "{}", p.key);
                assert_eq!(p.curve, Curve::Linear, "{}", p.key);
            }
        }
        if p.curve == Curve::Log {
            assert!(p.min > 0.0, "{}", p.key);
        }
        // the default sits inside the range
        let d = p.default_value();
        assert!((p.min..=p.max).contains(&d), "{} default {d}", p.key);
    }
    for unit in Unit::ALL {
        assert!(ids_of(unit).count() > 0, "{unit:?} has no controls");
    }
    for (i, id) in ids().enumerate() {
        assert_eq!(id.index(), i);
        assert_eq!(ParamId::from_key(id.key()), Some(id));
    }
    assert_eq!(ParamId::from_key("eq.band7.freq"), None);
}

#[test]
fn keys_never_change() {
    let have: Vec<&str> = params().iter().map(|p| p.key).collect();
    for key in FROZEN_KEYS {
        assert!(
            have.contains(key),
            "the key {key} disappeared: keys never change"
        );
    }
    for key in &have {
        assert!(
            FROZEN_KEYS.contains(key),
            "new key {key}: append it to FROZEN_KEYS"
        );
    }
    assert_eq!(have.len(), FROZEN_KEYS.len());
}

#[test]
fn every_control_round_trips_through_its_normalized_value() {
    for base in [MasterRackSettings::default(), varied()] {
        for p in params() {
            let t = p.get_norm(&base);
            assert!((0.0..=1.0).contains(&t), "{} {t}", p.key);
            let mut s = base;
            p.set_norm(&mut s, t);
            assert_eq!(s, base, "{} at {t} does not round-trip", p.key);
            assert_eq!(p.get(&s), p.get(&base), "{}", p.key);
        }
    }
    // from any position: the position read back is stable, and for a continuous control
    // it is the position written (within f32 precision)
    for p in params() {
        for k in 0..=40 {
            let t = k as f64 / 40.0;
            let mut s = MasterRackSettings::default();
            p.set_norm(&mut s, t);
            let a = p.get_norm(&s);
            p.set_norm(&mut s, a);
            assert_eq!(p.get_norm(&s), a, "{} at {t}", p.key);
            match p.kind {
                Kind::Continuous => assert!((a - t).abs() < 1e-6, "{} at {t}: {a}", p.key),
                Kind::Switch => assert_eq!(a, f64::from(u8::from(t >= 0.5)), "{}", p.key),
                Kind::Stepped { steps } => {
                    let n = f64::from(steps - 1);
                    assert_eq!(a, (t * n).round() / n, "{} at {t}", p.key);
                }
            }
        }
    }
}

#[test]
fn values_are_clamped_to_the_range() {
    for p in params() {
        let (mut s, mut at) = (MasterRackSettings::default(), MasterRackSettings::default());
        p.set(&mut s, p.max + 1e6);
        p.set(&mut at, p.max);
        assert_eq!(s, at, "{}", p.key);
        // within the f32 store of the range's ends
        assert!(p.get_norm(&s) > 1.0 - 1e-6, "{}", p.key);
        p.set(&mut s, p.min - 1e6);
        p.set(&mut at, p.min);
        assert_eq!(s, at, "{}", p.key);
        assert!(p.get_norm(&s) < 1e-6, "{}", p.key);
        let before = s;
        p.set(&mut s, f64::NAN);
        assert_eq!(s, before, "{}: NaN writes nothing", p.key);
        assert_eq!(p.to_norm(f64::NAN), 0.0);
        assert_eq!(p.from_norm(f64::NAN), p.from_norm(0.0));
    }
}

#[test]
fn special_controls() {
    let mut s = MasterRackSettings::default();
    // the compressor's AUTO release: a switch over the negative release, which locks the knob
    let (rel, auto) = (id("compressor.release_ms"), id("compressor.release_auto"));
    assert_eq!(auto.param().get(&s), 0.0);
    auto.param().set(&mut s, 1.0);
    assert_eq!(s.compressor.release_ms, -1.0);
    assert_eq!(rel.param().get(&s), COMPRESSOR_AUTO_KNOB_MS);
    rel.param().set(&mut s, 900.0);
    assert_eq!(s.compressor.release_ms, -1.0, "the knob is locked in AUTO");
    auto.param().set(&mut s, 0.0);
    assert_eq!(s.compressor.release_ms, 200.0);
    rel.param().set(&mut s, 900.0);
    assert_eq!(s.compressor.release_ms, 900.0);
    auto.param().set(&mut s, 0.0);
    assert_eq!(s.compressor.release_ms, 900.0, "already off: unchanged");

    // ORB-Rotary's AUTO: the bottom of the knob is OFF
    let a = id("rotary.auto_s").param();
    assert_eq!(a.get(&s), ROTARY_AUTO_OFF_S as f64);
    a.set(&mut s, 4.7);
    assert_eq!(s.rotary.auto_s, 0.0);
    a.set(&mut s, 4.9);
    assert_eq!(s.rotary.auto_s, AUTO_MIN_S);
    a.set_norm(&mut s, 1.0);
    assert_eq!(s.rotary.auto_s, AUTO_MAX_S);
    a.set_norm(&mut s, 0.0);
    assert_eq!(s.rotary.auto_s, 0.0);

    // the speed lever
    let fast = id("rotary.fast").param();
    fast.set(&mut s, 1.0);
    assert_eq!(s.rotary.speed, RotorSpeed::Fast);
    fast.set(&mut s, 0.0);
    assert_eq!(s.rotary.speed, RotorSpeed::Slow);

    // ORB-ClassComp's RATIO: the printed marks and the ∞:1 stop
    let ratio = id("classcomp.ratio").param();
    for (r, t) in CLASSCOMP_RATIO_MARKS {
        assert!((ratio.to_norm(r) - t).abs() < 1e-12, "{r}");
        if t < 1.0 {
            assert!((ratio.from_norm(t) - r).abs() < r * 1e-12, "{t}");
        }
    }
    ratio.set_norm(&mut s, 0.9991);
    assert_eq!(s.classcomp.ratio, CLASSCOMP_RATIO_INF);

    // the enums, step by step
    let cart = id("vinyl.cartridge").param();
    for (k, c) in Cartridge::ALL.iter().enumerate() {
        cart.set(&mut s, k as f64);
        assert_eq!(s.vinyl.cartridge, *c);
    }
    let target = id("eq.band3.target").param();
    target.set(&mut s, 2.0);
    assert_eq!(s.eq.bands[2].target, EqTarget::Side);
    assert_eq!(s.eq.bands[1].target, EqTarget::Stereo);
}

#[test]
fn a_field_without_a_control_or_an_exclusion_fails() {
    let base = MasterRackSettings::default();
    let all = leaves(&base);
    // the paths really are the settings' fields
    assert!(all.contains_key("eq.bands[2].freq"));
    assert!(all.contains_key("rotary.speed"));
    assert!(all.contains_key("lfo.lfo[1].phase_deg"));
    for path in NOT_CV_TARGETS {
        assert!(
            all.keys().any(|p| is_excluded(p) && p.starts_with(path)),
            "the exclusion {path} is not a field"
        );
    }
    assert!(is_excluded("cables.cables[3]") && is_excluded("active"));
    assert!(!is_excluded("activeness") && !is_excluded("eq.enabled"));
    let mut reached = BTreeSet::new();
    for p in params() {
        let mut values = vec![p.min, p.max];
        if let Kind::Stepped { steps } = p.kind {
            values = (0..steps).map(f64::from).collect();
        }
        let mut mine = BTreeSet::new();
        for v in values {
            let mut s = base;
            p.set(&mut s, v);
            for (path, leaf) in leaves(&s) {
                if all[&path] != leaf {
                    mine.insert(path);
                }
            }
        }
        assert!(!mine.is_empty(), "{} changes no field", p.key);
        reached.extend(mine);
    }
    for path in all.keys() {
        assert!(
            reached.contains(path) || is_excluded(path),
            "the settings field {path} has no registry entry and is not in NOT_CV_TARGETS"
        );
    }
    for path in &reached {
        assert!(
            !is_excluded(path),
            "{path} is excluded but a control writes it"
        );
    }
}

#[test]
fn flatten_reads_nested_structs_and_arrays() {
    let f = flatten("A { x: 1.0, b: [B { y: true }, B { y: false }], e: Mid, n: -0.5 }");
    let want: BTreeMap<String, String> = [
        ("x", "1.0"),
        ("b[0].y", "true"),
        ("b[1].y", "false"),
        ("e", "Mid"),
        ("n", "-0.5"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    assert_eq!(f, want);
}

#[test]
fn cv_moves_a_continuous_control_by_trim_times_its_range() {
    let s = MasterRackSettings::default();
    let mut h = CvHold::default();
    // linear: the input trim at 0 dB over -24..+3
    let trim = id("input.trim_db");
    let cases = [
        (-1.0, -1.0, 3.0),
        (-1.0, 0.0, 0.0),
        (-1.0, 1.0, -24.0),
        (0.0, -1.0, 0.0),
        (0.0, 0.0, 0.0),
        (0.0, 1.0, 0.0),
        (1.0, -1.0, -24.0),
        (1.0, 0.0, 0.0),
        (1.0, 1.0, 3.0),
        (1.0, 0.5, 3.0),
        (0.25, -0.5, -3.375),
        (-0.5, 0.5, -6.75),
    ];
    for (cv, tr, want) in cases {
        assert_eq!(
            apply_cv(&s, trim, cv, tr, &mut h),
            want,
            "cv {cv} trim {tr}"
        );
    }
    // clamped at the top of the range: the ceiling sits at its maximum
    let ceil = id("limiter.ceiling_db");
    assert_eq!(apply_cv(&s, ceil, 1.0, 1.0, &mut h), -0.1);
    assert_eq!(apply_cv(&s, ceil, -1.0, -1.0, &mut h), -0.1);
    assert!((apply_cv(&s, ceil, -1.0, 1.0, &mut h) - -3.0).abs() < 1e-6);
    assert!((apply_cv(&s, ceil, -1.0, 0.5, &mut h) - (-0.1 - 1.45)).abs() < 1e-6);
    // out of range inputs are clamped, NaN reads 0
    assert_eq!(apply_cv(&s, trim, 7.0, 3.0, &mut h), 3.0);
    assert_eq!(apply_cv(&s, trim, f64::NAN, 1.0, &mut h), 0.0);
    assert_eq!(apply_cv(&s, trim, 1.0, f64::NAN, &mut h), 0.0);

    // logarithmic: the compressor's attack at 10 ms over 0.1..100 ms is 2/3 up its curve
    let att = id("compressor.attack_ms");
    let near = |a: f64, b: f64| (a - b).abs() < b * 1e-9;
    assert!(near(apply_cv(&s, att, 0.0, 1.0, &mut h), 10.0));
    assert!(near(
        apply_cv(&s, att, -1.0, 0.5, &mut h),
        0.1 * 1000f64.powf(1.0 / 6.0)
    ));
    assert!(near(apply_cv(&s, att, 1.0, 1.0, &mut h), 100.0));
    assert!(near(apply_cv(&s, att, -1.0, 1.0, &mut h), 0.1));
    assert!(near(apply_cv(&s, att, 1.0, -1.0, &mut h), 0.1));
    assert!(near(
        apply_cv(&s, att, 0.25, 0.4, &mut h),
        0.1 * 1000f64.powf(2.0 / 3.0 + 0.1)
    ));

    // every continuous control, every corner: the position moves by cv * trim, clamped
    for id in ids().filter(|id| id.param().kind == Kind::Continuous) {
        let p = id.param();
        for base in [s, varied()] {
            let k = p.get_norm(&base);
            for cv in [-1.0, 0.0, 1.0] {
                for tr in [-1.0, 0.0, 1.0] {
                    let v = apply_cv(&base, id, cv, tr, &mut h);
                    assert!((p.min..=p.max).contains(&v), "{} {v}", p.key);
                    let want = (k + cv * tr).clamp(0.0, 1.0);
                    assert!(
                        (p.to_norm(v) - want).abs() < 1e-9,
                        "{} cv {cv} trim {tr}",
                        p.key
                    );
                }
            }
        }
    }

    // the value goes into the settings the audio uses
    let mut live = s;
    trim.param()
        .set(&mut live, apply_cv(&s, trim, 0.25, 0.5, &mut h));
    assert_eq!(live.input_trim_db, 3.0);
}

#[test]
fn cv_toggles_a_switch_with_hysteresis() {
    let s = MasterRackSettings::default();
    let tp = id("limiter.true_peak"); // on by default
    let sc = id("limiter.soft_clip"); // off by default
    for (cv, tr, toggled) in [
        (-1.0, -1.0, true),
        (-1.0, 0.0, false),
        (-1.0, 1.0, false),
        (0.0, -1.0, false),
        (0.0, 0.0, false),
        (0.0, 1.0, false),
        (1.0, -1.0, false),
        (1.0, 0.0, false),
        (1.0, 1.0, true),
        (0.6, 0.5, true),
        (0.4, 0.5, false),
    ] {
        let mut h = CvHold::default();
        let on = apply_cv(&s, tp, cv, tr, &mut h);
        assert_eq!(on, if toggled { 0.0 } else { 1.0 }, "cv {cv} trim {tr}");
        let mut h = CvHold::default();
        let on = apply_cv(&s, sc, cv, tr, &mut h);
        assert_eq!(on, if toggled { 1.0 } else { 0.0 }, "cv {cv} trim {tr}");
    }
    // hysteresis: on above CV_SWITCH_ON, off below CV_SWITCH_OFF, held in between
    let mut h = CvHold::default();
    let run = [
        (0.2, 0.0),
        (0.25, 0.0),
        (0.3, 1.0),
        (0.2, 1.0),
        (0.15, 1.0),
        (0.1, 0.0),
        (0.2, 0.0),
        (0.26, 1.0),
        (-1.0, 0.0),
    ];
    for (u, want) in run {
        assert_eq!(apply_cv(&s, sc, u, 1.0, &mut h), want, "u {u}");
    }
    // the front switch moves under a held toggle: the output follows it, inverted
    let mut h = CvHold::default();
    assert_eq!(apply_cv(&s, sc, 1.0, 1.0, &mut h), 1.0);
    let mut flipped = s;
    flipped.limiter.soft_clip = true;
    assert_eq!(apply_cv(&flipped, sc, 1.0, 1.0, &mut h), 0.0);
    h.reset();
    assert_eq!(h, CvHold::default());
    // every switch obeys the same rule
    for id in ids().filter(|id| id.param().kind == Kind::Switch) {
        let knob = id.param().get(&s);
        let mut h = CvHold::default();
        assert_eq!(apply_cv(&s, id, 0.0, 1.0, &mut h), knob, "{}", id.key());
        assert_eq!(
            apply_cv(&s, id, 1.0, 1.0, &mut h),
            1.0 - knob,
            "{}",
            id.key()
        );
        assert_eq!(apply_cv(&s, id, -1.0, 1.0, &mut h), knob, "{}", id.key());
    }
}

#[test]
fn cv_steps_a_stepped_control_with_hysteresis() {
    let s = MasterRackSettings::default();
    let cart = id("vinyl.cartridge"); // moving magnet: step 0 of 4
    for (cv, tr, want) in [
        (-1.0, -1.0, 3.0),
        (-1.0, 0.0, 0.0),
        (-1.0, 1.0, 0.0),
        (0.0, -1.0, 0.0),
        (0.0, 0.0, 0.0),
        (0.0, 1.0, 0.0),
        (1.0, -1.0, 0.0),
        (1.0, 0.0, 0.0),
        (1.0, 1.0, 3.0),
        (1.0, 0.5, 2.0),
        (0.3, 0.5, 0.0),
    ] {
        let mut h = CvHold::default();
        assert_eq!(
            apply_cv(&s, cart, cv, tr, &mut h),
            want,
            "cv {cv} trim {tr}"
        );
    }
    // hysteresis: x = cv * 3 steps; a step is left 0.1 step past the middle
    let mut h = CvHold::default();
    for (x, want) in [
        (1.0, 1.0),
        (1.55, 1.0),
        (1.58, 1.0),
        (1.65, 2.0),
        (1.45, 2.0),
        (1.42, 2.0),
        (1.35, 1.0),
        (3.0, 3.0),
        (0.0, 0.0),
    ] {
        assert_eq!(apply_cv(&s, cart, x / 3.0, 1.0, &mut h), want, "x {x}");
    }
    // from a middle step, both ways
    let mut mid = s;
    mid.classcomp.key = KeySource::Tr808;
    let key = id("classcomp.key");
    for (cv, tr, want) in [
        (-1.0, -1.0, 2.0),
        (-1.0, 1.0, 0.0),
        (0.0, 1.0, 1.0),
        (1.0, 0.0, 1.0),
        (1.0, -1.0, 0.0),
        (1.0, 1.0, 2.0),
    ] {
        let mut h = CvHold::default();
        assert_eq!(
            apply_cv(&mid, key, cv, tr, &mut h),
            want,
            "cv {cv} trim {tr}"
        );
    }
}

// ---- the instances (task-205, docs/modular_rack.md 7) ---------------------------------------

fn pref(key: &str) -> ParamRef {
    ParamRef::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

/// AC #1: instance #1 keeps the frozen key; #n prints and parses as `<unit>#n.<control>`.
#[test]
fn instance_keys_print_and_parse() {
    let freq = id("eq.band3.freq");
    let eq2 = ParamRef::new(freq, 1).unwrap();
    assert_eq!(eq2.key(), "eq#2.band3.freq");
    assert_eq!(pref("eq#2.band3.freq"), eq2);
    assert_eq!((eq2.id(), eq2.inst()), (freq, 1));
    assert_eq!(ParamRef::first(freq).key(), "eq.band3.freq");
    assert_eq!(ParamRef::from(freq), ParamRef::first(freq));
    // `#1` reads as the plain key and is never written
    assert_eq!(pref("eq#1.band3.freq"), ParamRef::first(freq));
    assert_eq!(pref("eq.band3.freq"), ParamRef::first(freq));
    // the design's examples
    for (key, unit_key, inst) in [
        ("eq#3.sub_clean.cutoff_hz", "eq.sub_clean.cutoff_hz", 2),
        ("lfo#2.lfo1.rate_hz", "lfo.lfo1.rate_hz", 1),
        ("mixer#2.ch1.pan", "mixer.ch1.pan", 1),
        ("limiter#4.ceiling_db", "limiter.ceiling_db", 3),
        ("lfo#4.cross", "lfo.cross", 3),
    ] {
        let r = pref(key);
        assert_eq!((r.id(), r.inst()), (id(unit_key), inst), "{key}");
        assert_eq!(r.key(), key);
        assert_eq!(format!("{r}"), key);
    }
    // MASTER IN's trim has one instance
    assert_eq!(ParamRef::new(id("input.trim_db"), 1), None);
    assert_eq!(
        pref("input#1.trim_db"),
        ParamRef::first(id("input.trim_db"))
    );
    for bad in [
        "input#2.trim_db",
        "eq#5.band3.freq",
        "eq#0.band3.freq",
        "eq#02.band3.freq",
        "eq#22.band3.freq",
        "eq#.band3.freq",
        "eq#2band3.freq",
        "eq#2",
        "eq#2.",
        "eq#2.band7.freq",
        "vinyl#2.band3.freq",
        "#2.eq.band3.freq",
        "eq.band3#2.freq",
        "eq#2.eq.band3.freq",
        "",
    ] {
        assert_eq!(ParamRef::from_key(bad), None, "{bad}");
    }
    assert_eq!(ParamRef::new(freq, MAX_COPIES as u8), None);
}

/// AC #3: the coverage test over every control of every instance: each has one key that reads
/// back, #1's are the frozen keys, and the controls of instance `n` reach every field of bank
/// `n` (bar the exclusions, and MASTER IN's trim outside bank 0) and no other bank.
#[test]
fn every_control_of_every_instance_has_a_key_and_reaches_its_bank() {
    let mut keys = BTreeSet::new();
    for r in refs() {
        let key = r.key();
        assert_eq!(ParamRef::from_key(&key), Some(r), "{key}");
        assert!(keys.insert(key.clone()), "duplicate key {key}");
        if r.inst() == 0 {
            assert!(FROZEN_KEYS.contains(&key.as_str()), "{key}");
        } else {
            let unit = r.param().unit.key();
            assert!(
                key.starts_with(&format!("{unit}#{}.", r.inst() + 1)),
                "{key}"
            );
        }
    }
    let one = Unit::ALL.iter().filter(|u| u.copies() == 1);
    let single: usize = one.map(|&u| ids_of(u).count()).sum();
    assert_eq!(single, 2, "only MASTER IN's TRIM and PAD");
    assert_eq!(
        keys.len(),
        MAX_COPIES * params().len() - (MAX_COPIES - 1) * single
    );
    for unit in Unit::ALL {
        for inst in 0..MAX_COPIES as u8 {
            let n = if usize::from(inst) < unit.copies() {
                ids_of(unit).count()
            } else {
                0
            };
            assert_eq!(refs_of(unit, inst).count(), n, "{unit:?} #{}", inst + 1);
        }
    }

    let base = [MasterRackSettings::default(); MAX_COPIES];
    let all = leaves(&base[0]);
    for inst in 0..MAX_COPIES {
        let mut reached = BTreeSet::new();
        for r in refs().filter(|r| usize::from(r.inst()) == inst) {
            let p = r.param();
            let mut values = vec![p.min, p.max];
            if let Kind::Stepped { steps } = p.kind {
                values = (0..steps).map(f64::from).collect();
            }
            let mut mine = BTreeSet::new();
            for v in values {
                let mut banks = base;
                r.set(&mut banks, v);
                assert_eq!(r.get(&banks), p.get(&banks[inst]), "{r}");
                for (b, bank) in banks.iter().enumerate() {
                    if b != inst {
                        assert_eq!(bank, &base[b], "{r} wrote bank {b}");
                    }
                }
                for (path, leaf) in leaves(&banks[inst]) {
                    if all[&path] != leaf {
                        mine.insert(path);
                    }
                }
            }
            assert!(!mine.is_empty(), "{r} changes no field");
            reached.extend(mine);
        }
        for path in all.keys() {
            let master_in = ["input_trim_db", "input_pad"].contains(&path.as_str());
            let expected = !is_excluded(path) && (inst == 0 || !master_in);
            assert_eq!(reached.contains(path), expected, "bank {inst}: {path}");
        }
    }
}

/// `apply_cv` on instance `n`'s bank reads that bank's front position only.
#[test]
fn cv_reads_the_bank_of_its_instance() {
    let gain = pref("eq#2.band3.gain_db");
    let mut banks = [MasterRackSettings::default(); MAX_COPIES];
    banks[0].eq.bands[2].gain_db = -6.0;
    banks[1].eq.bands[2].gain_db = 6.0;
    let mut h = CvHold::default();
    let b = usize::from(gain.inst());
    // +6 dB plus a quarter of the 24 dB range: the top
    assert_eq!(apply_cv(&banks[b], gain.id(), 1.0, 0.25, &mut h), 12.0);
    assert_eq!(apply_cv(&banks[0], gain.id(), 1.0, 0.25, &mut h), 0.0);
}

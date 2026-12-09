use super::*;

fn unit(f: impl FnOnce(&mut LfoSettings)) -> LfoUnitSettings {
    let mut s = LfoUnitSettings::default();
    f(&mut s.lfo[0]);
    s
}

/// LFO 1's outputs over `blocks` control blocks at a fixed song position.
fn outputs(s: &LfoUnitSettings, blocks: usize) -> Vec<f64> {
    let mut lfo = Lfo::default();
    (0..blocks)
        .map(|_| lfo.step(s, Clock { ticks: 0.0 })[0])
        .collect()
}

#[test]
fn the_divisions_run_from_the_longest_to_the_shortest() {
    for w in SYNC_DIVISIONS.windows(2) {
        assert!(w[0].bars > w[1].bars, "{} {}", w[0].label, w[1].label);
    }
    assert_eq!(SYNC_DIVISIONS[SYNC_QUARTER as usize].label, "1/4");
    assert_eq!(SYNC_DIVISIONS[SYNC_QUARTER as usize].bars, 0.25);
    // 8 lengths, each straight, dotted and triplet
    for base in [4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125] {
        for bars in [base, base * 1.5, base * 2.0 / 3.0] {
            assert!(
                SYNC_DIVISIONS.iter().any(|d| (d.bars - bars).abs() < 1e-12),
                "{bars}"
            );
        }
    }
}

#[test]
fn the_waveforms_have_their_shapes() {
    // 1 cycle = 1378.125 blocks at 1 Hz; read the first quarter
    let quarter = (SAMPLE_RATE / 4.0 / LFO_BLOCK as f64) as usize;
    let at = |w: Waveform, k: usize| outputs(&unit(|o| o.waveform = w), k + 1)[k];
    assert_eq!(at(Waveform::Sine, 0), 0.0);
    assert!((at(Waveform::Sine, quarter) - 1.0).abs() < 1e-3);
    assert_eq!(at(Waveform::Triangle, 0), 0.0);
    assert!((at(Waveform::Triangle, quarter) - 1.0).abs() < 0.01);
    assert_eq!(at(Waveform::SawUp, 0), -1.0);
    assert!((at(Waveform::SawUp, quarter) + 0.5).abs() < 0.01);
    assert_eq!(at(Waveform::SawDown, 0), 1.0);
    assert_eq!(at(Waveform::Square, 0), 1.0);
    assert_eq!(at(Waveform::Square, 3 * quarter), -1.0);
    // the random step holds its value through the cycle and changes at the next
    let r = outputs(&unit(|o| o.waveform = Waveform::RandomStep), 3000);
    assert!(r[..1378].iter().all(|v| *v == r[0]));
    assert_ne!(r[1379], r[0]);
    assert!(r.iter().all(|v| (-1.0..1.0).contains(v)));
    // the smooth one glides: no step larger than a cycle's cosine allows
    let s = outputs(&unit(|o| o.waveform = Waveform::RandomSmooth), 3000);
    for w in s.windows(2) {
        assert!((w[1] - w[0]).abs() < 2.0 * std::f64::consts::PI / 1378.0 + 1e-9);
    }
}

#[test]
fn level_off_phase_lag_and_shuffle() {
    let quarter = (SAMPLE_RATE / 4.0 / LFO_BLOCK as f64) as usize;
    let v = outputs(
        &unit(|o| {
            o.level = 0.5;
            o.phase_deg = 90.0;
        }),
        1,
    );
    assert!((v[0] - 0.5).abs() < 1e-12);
    assert!(
        outputs(&unit(|o| o.on = false), 100)
            .iter()
            .all(|v| *v == 0.0)
    );
    // LAG slows the square's edges
    let sharp = outputs(&unit(|o| o.waveform = Waveform::Square), 3 * quarter);
    let lagged = outputs(
        &unit(|o| {
            o.waveform = Waveform::Square;
            o.lag = 0.3;
        }),
        3 * quarter,
    );
    let edge = 2 * quarter + 5;
    assert_eq!(sharp[edge], -1.0);
    assert!(lagged[edge] > -0.9 && lagged[edge] < 1.0);
    // SHUFFLE: the first cycle of a pair is longer (the square's first low part moves later)
    let first_low = |sh: f32| {
        let v = outputs(
            &unit(|o| {
                o.waveform = Waveform::Square;
                o.shuffle = sh;
            }),
            4000,
        );
        v.iter().position(|x| *x < 0.0).unwrap()
    };
    let (plain, swung) = (first_low(0.0), first_low(0.5));
    assert!((plain as f64 - 689.0).abs() <= 1.0, "{plain}");
    assert!((swung as f64 - 1.5 * 689.0).abs() <= 2.0, "{swung}");
}

#[test]
fn the_cross_knob_moves_lfo1s_rate() {
    // LFO 2 held at +1 (a square in its first half) at full cross: LFO 1 runs at the top
    let mut s = unit(|o| o.waveform = Waveform::SawUp);
    s.lfo[1].waveform = Waveform::Square;
    s.lfo[1].rate_hz = LFO_RATE_MIN_HZ;
    s.cross = 1.0;
    let v = outputs(&s, 200);
    // 30 Hz: a saw cycle every 45.9 blocks
    let wraps = v.windows(2).filter(|w| w[1] < w[0]).count();
    assert_eq!(wraps, 4, "{wraps}");
    s.cross = 0.0;
    let v = outputs(&s, 200);
    assert_eq!(v.windows(2).filter(|w| w[1] < w[0]).count(), 0);
}

#[test]
fn the_output_jacks_and_their_keys() {
    let out = [0.25, -0.75];
    for j in 0..CvOutput::JACKS {
        assert_eq!(CvOutput::normal(0, j).value(out), 0.25);
        assert_eq!(CvOutput::inverted(0, j).value(out), -0.25);
        assert_eq!(CvOutput::normal(1, j).value(out), -0.75);
        assert_eq!(CvOutput::inverted(1, j).value(out), 0.75);
    }
    assert_eq!(CvOutput::SUM.value(out), -0.5);
    assert_eq!(CvOutput::SUM.value([0.8, 0.9]), 1.0);
    let all: Vec<CvOutput> = CvOutput::all().collect();
    assert_eq!(all.len(), CvOutput::COUNT);
    for o in all {
        assert_eq!(CvOutput::from_key(o.key()), Some(o));
        assert_eq!(CvOutput::from_index(o.index()), Some(o));
    }
    assert_eq!(CvOutput::normal(1, 2).key(), "lfo2.out3");
    assert_eq!(CvOutput::inverted(0, 3).key(), "lfo1.inv4");
    assert_eq!(CvOutput::from_index(17), None);
}

#[test]
fn a_patch_takes_one_cable_per_jack() {
    let gain = ParamId::from_key("eq.band3.gain_db").unwrap();
    let freq = ParamId::from_key("eq.band3.freq").unwrap();
    let mut p = CvPatch::default();
    assert!(p.is_empty());
    let c = |from, to, trim| CvCable { from, to, trim };
    let o1 = CvOutput::normal(0, 0);
    let o2 = CvOutput::inverted(1, 1);
    assert_eq!(p.plug(c(o1, gain, 0.5)), Ok(()));
    assert_eq!(p.plug(c(o1, freq, 0.5)), Err(PatchError::OutputTaken));
    assert_eq!(p.plug(c(o2, gain, 0.5)), Err(PatchError::InputTaken));
    assert_eq!(p.plug(c(o2, freq, 1.5)), Err(PatchError::BadTrim));
    assert_eq!(p.plug(c(o2, freq, f32::NAN)), Err(PatchError::BadTrim));
    assert_eq!(p.plug(c(o2, freq, -1.0)), Ok(()));
    assert_eq!(p.cables().count(), 2);
    assert_eq!(p.cable_into(freq).map(|c| c.from), Some(o2));
    assert!(p.set_trim(freq, 3.0));
    assert_eq!(p.cable_from(o2).unwrap().trim, 1.0);
    assert!(!p.set_trim(freq, f32::NAN));
    assert_eq!(p.unplug_input(gain).map(|c| c.from), Some(o1));
    assert_eq!(p.unplug_output(o2).map(|c| c.to), Some(freq));
    assert!(p.is_empty());
}

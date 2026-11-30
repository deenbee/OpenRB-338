use super::*;

const BLOCK: usize = 512;

/// A rack that is active but with every stage off: the signal passes through unchanged.
fn neutral_rack() -> MasterRack {
    let mut rack = MasterRack::new();
    rack.settings.active = true;
    rack.settings.sub_clean.enabled = false;
    rack.settings.eq.enabled = false;
    rack.settings.stereo.enabled = false;
    rack.settings.saturation.enabled = false;
    rack.settings.compressor.enabled = false;
    rack.settings.limiter.enabled = false;
    rack.recalculate_filters();
    rack
}

/// Runs `l` and `r` through the rack in blocks, like the audio callback does.
fn run(rack: &mut MasterRack, l: &mut [f32], r: &mut [f32]) {
    for (cl, cr) in l.chunks_mut(BLOCK).zip(r.chunks_mut(BLOCK)) {
        rack.process_stereo(cl, cr);
    }
}

fn sine(amp: f64, freq: f64, phase: f64, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (amp * (2.0 * PI * freq * i as f64 / SAMPLE_RATE + phase).sin()) as f32)
        .collect()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

/// The largest absolute value, including the points between samples (8x windowed-sinc).
fn true_peak(x: &[f32]) -> f64 {
    let mut peak = 0.0f64;
    for i in 16..x.len() - 16 {
        for k in 0..8 {
            let frac = k as f64 / 8.0;
            let mut v = 0.0;
            for j in -15i32..=16 {
                let t = j as f64 - frac;
                let sinc = if t.abs() < 1e-12 {
                    1.0
                } else {
                    (PI * t).sin() / (PI * t)
                };
                let hann = 0.5 + 0.5 * (PI * t / 16.0).cos();
                v += x[(i as i32 + j) as usize] as f64 * sinc * hann;
            }
            peak = peak.max(v.abs());
        }
    }
    peak
}

#[test]
fn bypass_leaves_samples_untouched() {
    let mut rack = MasterRack::new();
    assert!(!rack.settings.active);

    let mut left = [0.1f32, -0.5, 0.25, -0.125, 0.75];
    let mut right = [-0.1f32, 0.5, -0.25, 0.125, -0.75];
    let orig_left = left;
    let orig_right = right;

    rack.process_stereo(&mut left, &mut right);

    assert_eq!(left, orig_left);
    assert_eq!(right, orig_right);
    assert_eq!(rack.latency_samples(), 0);
}

#[test]
fn neutral_active_rack_is_transparent() {
    let mut rack = neutral_rack();
    let orig = sine(0.5, 440.0, 0.0, 4096);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    assert_eq!(l, orig);
    assert_eq!(r, orig);
}

#[test]
fn eq_at_zero_gain_is_identity_and_response_is_flat() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.recalculate_filters();
    let orig = sine(0.5, 1000.0, 0.3, 4096);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&orig) {
        assert!((a - b).abs() < 1e-6);
    }
    for f in [30.0, 100.0, 1000.0, 10000.0] {
        assert!(response_db(&rack.settings, f).abs() < 1e-6);
    }
}

#[test]
fn eq_bell_boosts_at_its_center_in_the_curve_and_in_the_audio() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.bands[3].freq = 3000.0;
    rack.settings.eq.bands[3].gain_db = 6.0;
    rack.recalculate_filters();

    let curve = response_db(&rack.settings, 3000.0);
    assert!((curve - 6.0).abs() < 0.01, "curve {curve}");
    // far from the bell the curve is flat
    assert!(response_db(&rack.settings, 100.0).abs() < 0.3);

    let orig = sine(0.1, 3000.0, 0.0, 22050);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    let gain = db(rms(&l[11025..])) - db(rms(&orig[11025..]));
    assert!((gain - 6.0).abs() < 0.1, "audio gain {gain}");
}

#[test]
fn eq_shelves_reach_their_gain() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.bands[0].gain_db = 6.0;
    rack.settings.eq.bands[5].gain_db = -6.0;
    rack.recalculate_filters();
    assert!((response_db(&rack.settings, 20.0) - 6.0).abs() < 0.3);
    assert!((response_db(&rack.settings, 20000.0) + 6.0).abs() < 0.6);
}

#[test]
fn sub_clean_removes_infrasonic_and_keeps_the_bass() {
    let mut rack = neutral_rack();
    rack.settings.sub_clean.enabled = true;
    rack.settings.sub_clean.cutoff_hz = 30.0;
    rack.recalculate_filters();
    // 24 dB/oct: an octave below the cutoff is about -24 dB, an octave above is nearly flat
    let below = response_db(&rack.settings, 15.0);
    let above = response_db(&rack.settings, 120.0);
    assert!(below < -20.0, "{below}");
    assert!(above.abs() < 0.3, "{above}");
}

#[test]
fn width_zero_makes_mono_and_bass_mono_collapses_the_lows() {
    let mut rack = neutral_rack();
    rack.settings.stereo.enabled = true;
    rack.settings.stereo.bass_mono_enabled = false;
    rack.settings.stereo.width = 0.0;
    rack.recalculate_filters();
    let mut l = sine(0.4, 1000.0, 0.0, 4096);
    let mut r = sine(0.4, 1500.0, 0.5, 4096);
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&r) {
        assert!((a - b).abs() < 1e-6);
    }

    // bass mono: an out-of-phase 40 Hz tone disappears, a 4 kHz one stays
    let mut rack = neutral_rack();
    rack.settings.stereo.enabled = true;
    rack.settings.stereo.bass_mono_enabled = true;
    rack.settings.stereo.bass_mono_freq = 120.0;
    rack.settings.stereo.width = 1.0;
    rack.recalculate_filters();
    let n = 44100;
    let mut l = sine(0.4, 40.0, 0.0, n);
    let mut r: Vec<f32> = l.iter().map(|v| -v).collect();
    run(&mut rack, &mut l, &mut r);
    assert!(db(rms(&l[n / 2..])) < -40.0, "{}", db(rms(&l[n / 2..])));

    let mut rack2 = rack.clone();
    rack2.reset();
    let mut l = sine(0.4, 4000.0, 0.0, n);
    let mut r: Vec<f32> = l.iter().map(|v| -v).collect();
    run(&mut rack2, &mut l, &mut r);
    assert!(db(rms(&l[n / 2..])) > -12.0);
}

#[test]
fn bass_mono_is_transparent_for_a_mono_signal() {
    let mut rack = neutral_rack();
    rack.settings.stereo.enabled = true;
    rack.recalculate_filters();
    let orig = sine(0.5, 60.0, 0.0, 8192);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&orig) {
        assert!((a - b).abs() < 1e-5);
    }
}

#[test]
fn saturation_keeps_the_level_at_the_reference_and_has_no_dc() {
    let n = 44100;
    for drive in [1.0f32, 3.0, 6.0, 10.0] {
        let mut rack = neutral_rack();
        rack.settings.saturation.enabled = true;
        rack.settings.saturation.drive = drive;
        rack.settings.saturation.warmth = 1.0;
        rack.settings.saturation.mix = 1.0;
        rack.recalculate_filters();
        // a sine whose peak is the reference level
        let orig = sine(SAT_REFERENCE, 997.0, 0.0, n);
        let (mut l, mut r) = (orig.clone(), orig.clone());
        run(&mut rack, &mut l, &mut r);
        let tail = &l[n / 2..];
        let change = db(rms(tail)) - db(rms(&orig[n / 2..]));
        assert!(change.abs() < 0.5, "drive {drive}: {change} dB");
        let mean = tail.iter().map(|&v| v as f64).sum::<f64>() / tail.len() as f64;
        assert!(mean.abs() < 2e-3, "drive {drive}: DC {mean}");
    }
}

#[test]
fn saturation_adds_harmonics_and_more_drive_adds_more() {
    let n = 44100;
    let thd = |drive: f32| {
        let mut rack = neutral_rack();
        rack.settings.saturation.enabled = true;
        rack.settings.saturation.drive = drive;
        rack.settings.saturation.warmth = 0.0;
        rack.settings.saturation.mix = 1.0;
        rack.recalculate_filters();
        let orig = sine(0.3, 1000.0, 0.0, n);
        let (mut l, mut r) = (orig.clone(), orig);
        run(&mut rack, &mut l, &mut r);
        // the 3rd harmonic over the fundamental, by correlation over whole periods
        let tail = &l[n / 2..n / 2 + 4410];
        let bin = |f: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &v) in tail.iter().enumerate() {
                let w = 2.0 * PI * f * i as f64 / SAMPLE_RATE;
                re += v as f64 * w.cos();
                im += v as f64 * w.sin();
            }
            (re * re + im * im).sqrt()
        };
        bin(3000.0) / bin(1000.0)
    };
    let low = thd(1.0);
    let high = thd(8.0);
    assert!(low > 1e-4);
    assert!(high > 3.0 * low, "{low} {high}");
}

#[test]
fn compressor_reaches_the_expected_gain_reduction() {
    let n = 44100 * 2;
    let mut rack = neutral_rack();
    rack.settings.compressor.enabled = true;
    rack.settings.compressor.threshold_db = -18.0;
    rack.settings.compressor.ratio = 4.0;
    rack.settings.compressor.knee_db = 0.0;
    rack.settings.compressor.attack_ms = 1.0;
    rack.settings.compressor.release_ms = 200.0;
    rack.settings.compressor.sidechain_hpf = false;
    rack.settings.compressor.makeup_db = 0.0;
    rack.recalculate_filters();
    // peak -6 dBFS: 12 dB over, at 4:1 the reduction at the peak is 12 * 3/4 = 9 dB
    let orig = sine(10f64.powf(-6.0 / 20.0), 997.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig);
    run(&mut rack, &mut l, &mut r);
    let gr = rack.meters.compressor_gr_db as f64;
    assert!(gr > 7.0 && gr < 9.1, "gr {gr}");
    // the output is quieter than the input by about that much
    let out = db(rms(&l[n / 2..]));
    let inp = db(10f64.powf(-6.0 / 20.0) / 2f64.sqrt());
    assert!(out < inp - 4.0, "{out} {inp}");
}

#[test]
fn compressor_soft_knee_is_continuous_and_gentler_than_hard() {
    let hard = gain_reduction_db(-12.0, -12.0, 4.0, 0.0);
    let soft = gain_reduction_db(-12.0, -12.0, 4.0, 6.0);
    assert_eq!(hard, 0.0);
    assert!(soft > 0.0 && soft < 1.0, "{soft}");
    // below the knee: nothing; far above: the hard-knee value
    assert_eq!(gain_reduction_db(-30.0, -12.0, 4.0, 6.0), 0.0);
    let far = gain_reduction_db(0.0, -12.0, 4.0, 6.0);
    assert!((far - 9.0).abs() < 1e-9);
    // continuous at both ends of the knee
    let a = gain_reduction_db(-15.0 - 1e-9, -12.0, 4.0, 6.0);
    let b = gain_reduction_db(-15.0 + 1e-9, -12.0, 4.0, 6.0);
    assert!((a - b).abs() < 1e-6);
    let a = gain_reduction_db(-9.0 - 1e-9, -12.0, 4.0, 6.0);
    let b = gain_reduction_db(-9.0 + 1e-9, -12.0, 4.0, 6.0);
    assert!((a - b).abs() < 1e-6);
}

#[test]
fn compressor_auto_release_is_slower_after_sustained_compression() {
    // After a long loud passage the auto release lets go slowly; after a short burst, quickly.
    let recover = |loud_seconds: f64| {
        let mut rack = neutral_rack();
        rack.settings.compressor.enabled = true;
        rack.settings.compressor.threshold_db = -20.0;
        rack.settings.compressor.ratio = 4.0;
        rack.settings.compressor.knee_db = 0.0;
        rack.settings.compressor.attack_ms = 1.0;
        rack.settings.compressor.release_ms = -1.0; // auto
        rack.settings.compressor.sidechain_hpf = false;
        rack.settings.compressor.makeup_db = 0.0;
        rack.recalculate_filters();
        let loud = (loud_seconds * SAMPLE_RATE) as usize;
        let mut l = sine(0.8, 997.0, 0.0, loud);
        let mut r = l.clone();
        run(&mut rack, &mut l, &mut r);
        // silence for 150 ms, then read the gain reduction left
        let mut l = vec![0.0f32; 6615];
        let mut r = l.clone();
        // the meter is the block maximum: take the last block only
        let last = l.len() - BLOCK;
        run(&mut rack, &mut l[..last], &mut r[..last]);
        let (a, b) = (&mut l[last..], &mut r[last..]);
        rack.process_stereo(a, b);
        rack.meters.compressor_gr_db as f64
    };
    let short = recover(0.1);
    let long = recover(6.0);
    assert!(long > short + 1.0, "short {short}, long {long}");
}

#[test]
fn limiter_never_exceeds_the_ceiling_and_the_true_peak_stays_close() {
    // a sine at fs/4 with a 45 degree phase: every sample is +-0.707 A, the true peak is A
    let n = 8192;
    let mut rack = neutral_rack();
    rack.settings.limiter.enabled = true;
    rack.settings.limiter.boost_db = 0.0;
    rack.settings.limiter.ceiling_db = -1.0;
    rack.settings.limiter.true_peak = true;
    rack.recalculate_filters();
    let orig = sine(1.4, SAMPLE_RATE / 4.0, PI / 4.0, n);
    let (mut l, mut r) = (orig.clone(), orig);
    run(&mut rack, &mut l, &mut r);

    let ceiling = 10.0f64.powf(-1.0 / 20.0);
    let sample_peak = l.iter().fold(0.0f64, |m, &v| m.max((v as f64).abs()));
    assert!(sample_peak <= ceiling + 1e-9, "sample peak {sample_peak}");
    let tp = true_peak(&l[2048..]);
    assert!(
        tp <= ceiling * 10f64.powf(0.3 / 20.0),
        "true peak {} dB",
        db(tp)
    );
    assert!(rack.meters.limiter_gr_db > 1.0);
}

#[test]
fn limiter_without_true_peak_can_let_intersample_peaks_through() {
    let n = 8192;
    let run_tp = |true_peak_on: bool| {
        let mut rack = neutral_rack();
        rack.settings.limiter.enabled = true;
        rack.settings.limiter.ceiling_db = -1.0;
        rack.settings.limiter.true_peak = true_peak_on;
        rack.recalculate_filters();
        let orig = sine(1.4, SAMPLE_RATE / 4.0, PI / 4.0, n);
        let (mut l, mut r) = (orig.clone(), orig);
        run(&mut rack, &mut l, &mut r);
        true_peak(&l[2048..])
    };
    assert!(run_tp(false) > run_tp(true) * 1.1);
}

#[test]
fn limiter_is_a_pure_delay_below_the_ceiling() {
    let n = 4096;
    let mut rack = neutral_rack();
    rack.settings.limiter.enabled = true;
    rack.recalculate_filters();
    assert_eq!(rack.latency_samples(), LOOKAHEAD_SAMPLES);
    let orig = sine(0.3, 440.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    for i in LOOKAHEAD_SAMPLES..n {
        assert!(
            (l[i] - orig[i - LOOKAHEAD_SAMPLES]).abs() < 1e-7,
            "sample {i}: {} vs {}",
            l[i],
            orig[i - LOOKAHEAD_SAMPLES]
        );
    }
    assert!(rack.meters.limiter_gr_db < 1e-6);
}

#[test]
fn limiter_gain_ramps_instead_of_stepping() {
    // quiet, then a loud burst: the gain must fall smoothly over the lookahead
    let mut rack = neutral_rack();
    rack.settings.limiter.enabled = true;
    rack.settings.limiter.ceiling_db = -1.0;
    rack.recalculate_filters();
    // long enough for the 50 ms release to finish after the true-peak overshoot of the edge
    let n = 24000;
    let orig: Vec<f32> = (0..n).map(|i| if i < 2000 { 0.2 } else { 1.0 }).collect();
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    let ceiling = 10f32.powf(-1.0 / 20.0);
    assert!(l.iter().all(|&v| v.abs() <= ceiling + 1e-6));
    // the gain applied to each output sample (the signal itself steps, the gain must not)
    let gain: Vec<f32> = (LOOKAHEAD_SAMPLES..n)
        .map(|i| l[i] / orig[i - LOOKAHEAD_SAMPLES])
        .collect();
    let max_step = gain
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    // a 1 -> 0.89 reduction spread over about 60 samples
    assert!(max_step < 0.01, "max gain step {max_step}");
    // and it did reduce: settled, the burst's gain is ceiling / 1.0
    let last = *gain.last().unwrap();
    assert!((last - ceiling).abs() < 0.002, "{last}");
}

#[test]
fn true_peak_estimator_is_accurate_across_the_band() {
    let isp = IspFir::new();
    let mid = ISP_TAPS / 2;
    let mut worst = 0.0f64;
    for freq in [1000.0, 5000.0, 10000.0, 14000.0, 17000.0] {
        for step in 0..12 {
            let phase = step as f64 * PI / 12.0;
            // 64 periods of a sine with a unit peak, in windows of ISP_TAPS samples
            let x = sine(1.0, freq, phase, 4096);
            let mut estimated = 0.0f64;
            for w in x.windows(ISP_TAPS) {
                let mut window = [0.0f64; ISP_TAPS];
                for (d, &s) in window.iter_mut().zip(w) {
                    *d = s as f64;
                }
                estimated = estimated.max(isp.peak(&window));
            }
            // The estimate never exceeds the true peak by more than rounding, and the
            // underestimate is bounded.
            let _ = mid;
            assert!(estimated < 1.002, "{freq} Hz: {estimated}");
            worst = worst.max(db(1.0) - db(estimated));
        }
    }
    assert!(worst < 0.7, "worst underestimate {worst} dB");
}

#[test]
fn limiter_boost_raises_the_level_until_the_ceiling() {
    let n = 44100;
    let mut rack = neutral_rack();
    rack.settings.limiter.enabled = true;
    rack.settings.limiter.boost_db = 6.0;
    rack.settings.limiter.ceiling_db = -0.1;
    rack.recalculate_filters();
    let orig = sine(0.25, 997.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    let gain = db(rms(&l[n / 2..])) - db(rms(&orig[n / 2..]));
    assert!((gain - 6.0).abs() < 0.1, "{gain}");
}

#[test]
fn full_chain_with_extreme_settings_stays_finite_and_under_the_ceiling() {
    let n = 44100;
    let mut rack = MasterRack::new();
    rack.settings.active = true;
    rack.settings.input_trim_db = 12.0;
    for b in &mut rack.settings.eq.bands {
        b.gain_db = 9.0;
    }
    rack.settings.eq.bands[2].target = EqTarget::Side;
    rack.settings.eq.low_cut.enabled = true;
    rack.settings.eq.high_cut.enabled = true;
    rack.settings.eq.high_cut.freq = 8000.0;
    rack.settings.saturation.drive = 10.0;
    rack.settings.saturation.mix = 1.0;
    rack.settings.compressor.threshold_db = -30.0;
    rack.settings.compressor.ratio = 10.0;
    rack.settings.compressor.makeup_db = 15.0;
    rack.settings.limiter.boost_db = 12.0;
    rack.settings.limiter.ceiling_db = -0.1;
    rack.recalculate_filters();

    // a loud, bright, noisy mix: deterministic pseudo noise plus a few tones
    let mut seed = 0x1234_5678u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    let mut l: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE;
            (0.5 * (2.0 * PI * 55.0 * t).sin() + 0.3 * (2.0 * PI * 3000.0 * t).sin()) as f32
                + 0.3 * noise()
        })
        .collect();
    let mut r: Vec<f32> = l.iter().map(|&v| v * 0.8 + 0.1 * noise()).collect();
    run(&mut rack, &mut l, &mut r);

    let ceiling = 10f32.powf(-0.1 / 20.0);
    assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()));
    assert!(l.iter().chain(r.iter()).all(|&v| v.abs() <= ceiling + 1e-6));
}

#[test]
fn loudness_meter_reads_the_ebu_reference_tone() {
    // a 1 kHz sine at -23 dBFS peak in both channels reads about -23 LUFS
    let n = 44100 * 5;
    let mut rack = neutral_rack();
    let amp = 10f64.powf(-23.0 / 20.0);
    let (mut l, mut r) = (sine(amp, 1000.0, 0.0, n), sine(amp, 1000.0, 0.0, n));
    run(&mut rack, &mut l, &mut r);
    let m = rack.meters.lufs_momentary as f64;
    let s = rack.meters.lufs_short as f64;
    assert!((m + 23.0).abs() < 0.3, "momentary {m}");
    assert!((s + 23.0).abs() < 0.3, "short-term {s}");
    // 6 dB louder reads 6 LU louder
    let mut rack = neutral_rack();
    let amp2 = amp * 2.0;
    let (mut l, mut r) = (sine(amp2, 1000.0, 0.0, n), sine(amp2, 1000.0, 0.0, n));
    run(&mut rack, &mut l, &mut r);
    let m2 = rack.meters.lufs_momentary as f64;
    assert!((m2 - m - 6.02).abs() < 0.05, "{m} {m2}");
}

#[test]
fn loudness_meter_floors_on_silence() {
    let mut rack = neutral_rack();
    let (mut l, mut r) = (vec![0.0f32; 44100], vec![0.0f32; 44100]);
    run(&mut rack, &mut l, &mut r);
    assert_eq!(rack.meters.lufs_momentary as f64, LUFS_FLOOR);
    assert_eq!(rack.meters.lufs_short as f64, LUFS_FLOOR);
}

#[test]
fn correlation_meter_reads_mono_and_out_of_phase() {
    let n = 44100;
    let mut rack = neutral_rack();
    let mut l = sine(0.4, 500.0, 0.0, n);
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    assert!(
        rack.meters.correlation > 0.99,
        "{}",
        rack.meters.correlation
    );

    let mut rack = neutral_rack();
    let mut l = sine(0.4, 500.0, 0.0, n);
    let mut r: Vec<f32> = l.iter().map(|v| -v).collect();
    run(&mut rack, &mut l, &mut r);
    assert!(
        rack.meters.correlation < -0.99,
        "{}",
        rack.meters.correlation
    );
}

#[test]
fn peak_meters_follow_the_input_trim() {
    let mut rack = neutral_rack();
    rack.settings.input_trim_db = 6.0;
    let mut l = vec![0.25f32; 2048];
    let mut r = vec![-0.1f32; 2048];
    run(&mut rack, &mut l, &mut r);
    let m = rack.meters;
    // the smoother starts at its target, so the first block is already at +6 dB
    assert!((m.input_peak_l - 0.25 * 1.9953).abs() < 1e-3);
    assert!((m.input_peak_r - 0.1 * 1.9953).abs() < 1e-3);
}

#[test]
fn moving_a_knob_does_not_click() {
    // a trim change is smoothed: no sample-to-sample jump larger than the signal's own slope
    let mut rack = neutral_rack();
    let orig = sine(0.3, 200.0, 0.0, 8192);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l[..4096], &mut r[..4096]);
    rack.settings.input_trim_db = 12.0;
    run(&mut rack, &mut l[4096..], &mut r[4096..]);
    let max_step = l
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    // a 200 Hz sine at 0.3 x 4 has a slope of at most 2 pi 200 / 44100 * 1.2 = 0.034
    assert!(max_step < 0.05, "{max_step}");
}

#[test]
fn reset_clears_the_meters_and_the_delay_lines() {
    let mut rack = MasterRack::new();
    rack.settings.active = true;
    let mut l = sine(0.9, 300.0, 0.0, 8192);
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    rack.reset();
    assert_eq!(rack.meters, MasterRackMeters::default());
    let mut l = vec![0.0f32; 256];
    let mut r = vec![0.0f32; 256];
    rack.process_stereo(&mut l, &mut r);
    assert!(l.iter().chain(r.iter()).all(|&v| v == 0.0));
}

#[test]
fn k_weighting_matches_the_standard_at_1_khz() {
    // BS.1770 K-weighting is about +0.7 dB at 1 kHz and strongly high-passed at 20 Hz
    let mut shelf = Biquad::default();
    shelf.set_k_shelf();
    let mut hp = Biquad::default();
    hp.set_k_highpass();
    let g = |f: f64| db(shelf.magnitude(f) * hp.magnitude(f));
    assert!((g(1000.0) - 0.691).abs() < 0.1, "{}", g(1000.0));
    assert!(g(20.0) < -2.0, "{}", g(20.0));
    assert!((g(10000.0) - 4.0).abs() < 0.6, "{}", g(10000.0));
}

#[test]
fn eq_cuts_have_the_requested_slope() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.low_cut = CutSettings {
        enabled: true,
        freq: 100.0,
        steep: false,
    };
    rack.settings.eq.high_cut = CutSettings {
        enabled: true,
        freq: 5000.0,
        steep: true,
    };
    rack.recalculate_filters();
    let r = |f| response_db(&rack.settings, f);
    // 12 dB/oct low cut: about -12 dB an octave below (Butterworth), flat well above
    assert!((r(50.0) + 12.3).abs() < 1.5, "{}", r(50.0));
    assert!(r(1000.0).abs() < 0.3);
    // 24 dB/oct high cut: about -24 dB an octave above, -6 dB at the cutoff (Linkwitz-Riley)
    assert!((r(5000.0) + 6.0).abs() < 0.2, "{}", r(5000.0));
    assert!(r(10000.0) < -20.0, "{}", r(10000.0));
}

#[test]
fn eq_band_on_the_side_leaves_a_mono_signal_alone_and_boosts_the_side() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.bands[3].freq = 3000.0;
    rack.settings.eq.bands[3].gain_db = 6.0;
    rack.settings.eq.bands[3].target = EqTarget::Side;
    rack.recalculate_filters();

    // mono: no side signal, nothing changes
    let orig = sine(0.2, 3000.0, 0.0, 22050);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&orig) {
        assert!((a - b).abs() < 1e-5);
    }
    // anti-phase: all side, +6 dB
    rack.reset();
    let (mut l, mut r) = (orig.clone(), orig.iter().map(|x| -x).collect::<Vec<_>>());
    run(&mut rack, &mut l, &mut r);
    let gain = db(rms(&l[11025..])) - db(rms(&orig[11025..]));
    assert!((gain - 6.0).abs() < 0.1, "{gain}");
}

#[test]
fn eq_band_on_the_mid_leaves_an_antiphase_signal_alone() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.bands[2].freq = 900.0;
    rack.settings.eq.bands[2].gain_db = -6.0;
    rack.settings.eq.bands[2].target = EqTarget::Mid;
    rack.recalculate_filters();
    let orig = sine(0.2, 900.0, 0.0, 22050);
    let (mut l, mut r) = (orig.clone(), orig.iter().map(|x| -x).collect::<Vec<_>>());
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&orig) {
        assert!((a - b).abs() < 1e-5);
    }
}

#[test]
fn eq_output_gain_and_disabled_band() {
    let mut rack = neutral_rack();
    rack.settings.eq.enabled = true;
    rack.settings.eq.output_db = -3.0;
    rack.settings.eq.bands[1].gain_db = 9.0;
    rack.settings.eq.bands[1].enabled = false;
    rack.recalculate_filters();
    assert!((response_db(&rack.settings, 250.0) + 3.0).abs() < 1e-6);
    let orig = sine(0.5, 250.0, 0.0, 22050);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    let gain = db(rms(&l[11025..])) - db(rms(&orig[11025..]));
    assert!((gain + 3.0).abs() < 0.05, "{gain}");
}

#[test]
fn eq_shelf_q_changes_the_shape_and_bell_q_the_width() {
    let mut s = MasterRackSettings::default();
    s.eq.bands[2].gain_db = 8.0;
    s.eq.bands[2].freq = 1000.0;
    s.eq.bands[2].q = 0.5;
    let wide = response_db(&s, 2000.0);
    s.eq.bands[2].q = 4.0;
    let narrow = response_db(&s, 2000.0);
    assert!(wide > narrow + 3.0, "{wide} {narrow}");
}

#[test]
fn compressor_sidechain_frequency_moves_the_filter() {
    let run_at = |hz: f32| {
        let mut rack = neutral_rack();
        rack.settings.compressor.enabled = true;
        rack.settings.compressor.threshold_db = -30.0;
        rack.settings.compressor.ratio = 4.0;
        rack.settings.compressor.makeup_db = 0.0;
        rack.settings.compressor.sidechain_hpf = true;
        rack.settings.compressor.sidechain_hz = hz;
        rack.recalculate_filters();
        let orig = sine(0.3, 120.0, 0.0, 44100);
        let (mut l, mut r) = (orig.clone(), orig.clone());
        run(&mut rack, &mut l, &mut r);
        rack.meters.compressor_gr_db
    };
    // a high sidechain cutoff hears less of a 120 Hz tone, so it reduces less
    assert!(run_at(300.0) < run_at(30.0) - 0.5);
}

#[test]
fn offline_processing_keeps_the_length_and_the_time_and_respects_bypass() {
    let n = 20_000;
    let tone = sine(0.5, 440.0, 0.0, n);
    let mut pcm = Vec::with_capacity(n * 2);
    for &v in &tone {
        let s = (v * 32767.0) as i16;
        pcm.push(s);
        pcm.push(s);
    }
    // bypass: untouched
    let off = MasterRackSettings::default();
    assert_eq!(process_interleaved_i16(&off, &pcm), pcm);
    // an active rack with every stage off but the limiter, far below its ceiling: the same audio
    // at the same time (the lookahead delay is compensated), the same length
    let mut s = MasterRackSettings {
        active: true,
        ..Default::default()
    };
    s.sub_clean.enabled = false;
    s.eq.enabled = false;
    s.stereo.enabled = false;
    s.saturation.enabled = false;
    s.compressor.enabled = false;
    let out = process_interleaved_i16(&s, &pcm);
    assert_eq!(out.len(), pcm.len());
    let worst = out
        .iter()
        .zip(&pcm)
        .map(|(a, b)| (*a as i32 - *b as i32).abs())
        .max()
        .unwrap();
    assert!(worst <= 2, "worst difference {worst}");
}

#[test]
fn offline_processing_keeps_the_tail_and_the_ceiling() {
    // a loud burst at the very end must not be cut by the delay compensation
    let n = 10_000;
    let mut pcm = vec![0i16; n * 2];
    for i in n - 200..n {
        let v = if i % 2 == 0 { 30_000 } else { -30_000 };
        pcm[i * 2] = v;
        pcm[i * 2 + 1] = v;
    }
    let mut s = MasterRackSettings {
        active: true,
        ..Default::default()
    };
    s.limiter.boost_db = 6.0;
    s.limiter.ceiling_db = -1.0;
    let out = process_interleaved_i16(&s, &pcm);
    assert_eq!(out.len(), pcm.len());
    let tail_peak = out[(n - 200) * 2..]
        .iter()
        .map(|v| v.unsigned_abs())
        .max()
        .unwrap();
    assert!(tail_peak > 10_000, "the tail survived: {tail_peak}");
    let ceiling = 32768.0 * 10f64.powf(-1.0 / 20.0);
    assert!(
        out.iter()
            .all(|v| (v.unsigned_abs() as f64) <= ceiling + 1.0)
    );
}

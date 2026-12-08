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

// ---- the vinyl simulator ------------------------------------------------------------------

/// A neutral rack with the vinyl unit on, every noise and modulation at `level`.
fn vinyl_rack(cartridge: Cartridge, level: f32) -> MasterRack {
    let mut rack = neutral_rack();
    let v = &mut rack.settings.vinyl;
    v.enabled = true;
    v.cartridge = cartridge;
    v.crackle = level;
    v.hiss = level;
    v.rumble = level;
    v.wow = level;
    v.flutter = level;
    v.wear = 0.0;
    v.mix = 1.0;
    rack
}

/// White noise from a fixed seed (for a frequency response).
fn white(n: usize, amp: f64) -> Vec<f32> {
    let mut rng = Rng(12345);
    (0..n).map(|_| (amp * rng.bipolar()) as f32).collect()
}

#[test]
fn the_vinyl_unit_is_off_by_default() {
    assert!(!VinylSettings::default().enabled);
    assert!(!MasterRackSettings::default().vinyl.enabled);
}

#[test]
fn two_vinyl_renders_are_equal() {
    let render = || {
        let mut rack = vinyl_rack(Cartridge::Ceramic, 0.8);
        rack.settings.vinyl.wear = 0.5;
        let mut l = sine(0.3, 440.0, 0.0, 44_100);
        let mut r = sine(0.3, 660.0, 0.0, 44_100);
        run(&mut rack, &mut l, &mut r);
        (l, r)
    };
    let a = render();
    let b = render();
    assert!(
        a.0.iter()
            .zip(&b.0)
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
    assert!(
        a.1.iter()
            .zip(&b.1)
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
    // and a reset rack renders the same again
    let mut rack = vinyl_rack(Cartridge::Ceramic, 0.8);
    rack.settings.vinyl.wear = 0.5;
    let mut l = sine(0.3, 440.0, 0.0, 44_100);
    let mut r = sine(0.3, 660.0, 0.0, 44_100);
    run(&mut rack, &mut l, &mut r);
    rack.reset();
    let mut l2 = sine(0.3, 440.0, 0.0, 44_100);
    let mut r2 = sine(0.3, 660.0, 0.0, 44_100);
    run(&mut rack, &mut l2, &mut r2);
    assert_eq!(l, a.0);
    assert_eq!(r2, b.1);
}

#[test]
fn a_rack_with_the_vinyl_unit_off_is_unchanged() {
    let input_l = sine(0.4, 220.0, 0.0, 20_000);
    let input_r = sine(0.4, 330.0, 0.5, 20_000);
    let mut plain = MasterRack::new();
    plain.settings.active = true;
    plain.recalculate_filters();
    let mut with_off_unit = plain.clone();
    // settings of a unit that is off do nothing
    with_off_unit.settings.vinyl = VinylSettings {
        enabled: false,
        crackle: 1.0,
        hiss: 1.0,
        wear: 1.0,
        cartridge: Cartridge::Shellac,
        ..VinylSettings::default()
    };
    let (mut a_l, mut a_r) = (input_l.clone(), input_r.clone());
    let (mut b_l, mut b_r) = (input_l.clone(), input_r.clone());
    run(&mut plain, &mut a_l, &mut a_r);
    run(&mut with_off_unit, &mut b_l, &mut b_r);
    assert_eq!(a_l, b_l);
    assert_eq!(a_r, b_r);
    // and a rack in bypass with the unit on leaves the samples alone
    let mut bypass = vinyl_rack(Cartridge::Shellac, 1.0);
    bypass.settings.active = false;
    let (mut c_l, mut c_r) = (input_l.clone(), input_r.clone());
    run(&mut bypass, &mut c_l, &mut c_r);
    assert_eq!(c_l, input_l);
    assert_eq!(c_r, input_r);
}

#[test]
fn the_vinyl_unit_delays_the_signal_by_its_latency() {
    let mut rack = vinyl_rack(Cartridge::MovingCoil, 0.0);
    rack.settings.vinyl.mix = 0.0;
    assert_eq!(rack.latency_samples(), VINYL_DELAY);
    let mut l = vec![0.0f32; 512];
    l[10] = 0.5;
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    // dry only, nothing modulated: the impulse moved by exactly the delay
    assert_eq!(l[10 + VINYL_DELAY], 0.5);
    assert_eq!(l.iter().filter(|v| **v != 0.0).count(), 1);
}

#[test]
fn the_record_makes_noise_while_it_plays_and_none_while_stopped() {
    let mut rack = vinyl_rack(Cartridge::MovingMagnet, 1.0);
    let mut l = vec![0.0f32; 44_100];
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    let playing = rms(&l[22_050..]);
    assert!(
        db(playing) > -60.0,
        "noise while playing: {:.1} dB",
        db(playing)
    );

    let mut stopped = vinyl_rack(Cartridge::MovingMagnet, 1.0);
    stopped.transport_playing = false;
    let mut l = vec![0.0f32; 44_100];
    let mut r = l.clone();
    run(&mut stopped, &mut l, &mut r);
    assert!(l.iter().chain(&r).all(|v| v.abs() < 1e-6));
    assert_eq!(stopped.meters.vinyl_turn, 0.0);

    // the record turns while it plays (33 1/3: a turn in 1.8 s; after 1 s, 0.56 of a turn)
    assert!(
        (rack.meters.vinyl_turn - 0.5556).abs() < 0.01,
        "{}",
        rack.meters.vinyl_turn
    );
}

#[test]
fn each_cartridge_has_its_own_response() {
    // the level, in dB, of white noise through each cartridge, in three bands
    let bands = [(100.0, 200.0), (1_000.0, 2_000.0), (8_000.0, 12_000.0)];
    let response = |c: Cartridge| -> Vec<f64> {
        let mut rack = vinyl_rack(c, 0.0);
        let mut l = white(32_768, 0.1);
        let mut r = l.clone();
        run(&mut rack, &mut l, &mut r);
        bands
            .iter()
            .map(|&(lo, hi)| {
                // the band's level: a band-pass of two biquads, then the RMS
                let mut hp = [Biquad::default(); 2];
                let mut lp = [Biquad::default(); 2];
                for b in &mut hp {
                    b.set_highpass(lo);
                }
                for b in &mut lp {
                    b.set_lowpass(hi);
                }
                let y: Vec<f32> = l
                    .iter()
                    .map(|&x| cascade(&mut lp, cascade(&mut hp, x as f64)) as f32)
                    .collect();
                db(rms(&y[4_096..]))
            })
            .collect()
    };
    let curves: Vec<Vec<f64>> = Cartridge::ALL.iter().map(|&c| response(c)).collect();
    for i in 0..curves.len() {
        for j in i + 1..curves.len() {
            let diff = curves[i]
                .iter()
                .zip(&curves[j])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            assert!(
                diff > 1.0,
                "{:?} and {:?} differ by {diff:.2} dB",
                Cartridge::ALL[i],
                Cartridge::ALL[j]
            );
        }
    }
    // the shellac and the ceramic lose the highs against the moving coil
    assert!(curves[3][2] < curves[1][2] - 6.0);
    assert!(curves[2][2] < curves[1][2] - 3.0);
}

#[test]
fn wow_bends_the_pitch() {
    // a 1 kHz tone through full wow: its zero crossings drift against the dry tone's
    let mut rack = vinyl_rack(Cartridge::MovingCoil, 0.0);
    rack.settings.vinyl.wow = 1.0;
    let n = 88_200;
    let mut l = sine(0.3, 1000.0, 0.0, n);
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    let dry = sine(0.3, 1000.0, 0.0, n);
    let diff: Vec<f32> = l[VINYL_DELAY..]
        .iter()
        .zip(&dry)
        .map(|(a, b)| a - b)
        .collect();
    // moving coil alone colors little; the wow moves the tone by up to about 38 samples
    assert!(rms(&diff) > 0.1, "{}", rms(&diff));
}

/// The largest pitch deviation of a 1 kHz tone through the vinyl unit, as a fraction: from the
/// spacing of its rising zero crossings (linearly interpolated) over `seconds`.
fn pitch_deviation(wow: f32, flutter: f32, seconds: f64) -> f64 {
    let mut rack = vinyl_rack(Cartridge::MovingCoil, 0.0);
    rack.settings.vinyl.wow = wow;
    rack.settings.vinyl.flutter = flutter;
    let n = (seconds * SAMPLE_RATE) as usize;
    let mut l = sine(0.3, 1000.0, 0.0, n);
    let mut r = l.clone();
    run(&mut rack, &mut l, &mut r);
    let mut crossings = Vec::new();
    for i in 4_096..n - 1 {
        let (a, b) = (l[i] as f64, l[i + 1] as f64);
        if a < 0.0 && b >= 0.0 {
            crossings.push(i as f64 + a / (a - b));
        }
    }
    // the frequency over 20 periods at a time (smooths the cartridge's ripple)
    let freqs: Vec<f64> = crossings
        .windows(21)
        .map(|w| 20.0 * SAMPLE_RATE / (w[20] - w[0]))
        .collect();
    let (lo, hi) = freqs
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &f| (lo.min(f), hi.max(f)));
    (hi - lo) / 2.0 / 1000.0
}

#[test]
fn full_wow_and_flutter_are_clearly_audible() {
    // full wow: about 1.2 % (some 20 cents) over a turn of the record
    let wow = pitch_deviation(1.0, 0.0, 4.0);
    assert!(wow > 0.009 && wow < 0.014, "wow {wow}");
    // full flutter: around 0.6 %
    let flutter = pitch_deviation(0.0, 1.0, 1.0);
    assert!(flutter > 0.003 && flutter < 0.008, "flutter {flutter}");
    // the knobs at zero leave the pitch alone
    assert!(pitch_deviation(0.0, 0.0, 1.0) < 1e-4);
}

#[test]
fn soft_clip_bends_above_the_knee_and_never_reaches_the_ceiling() {
    let c = 0.9;
    // below the knee (0.9 * 0.65 at amount 0.5) and at amount 0: untouched
    assert_eq!(soft_clip(0.5, c, 0.5), 0.5);
    assert_eq!(soft_clip(-0.5, c, 0.5), -0.5);
    assert_eq!(soft_clip(3.0, c, 0.0), 3.0);
    // above it: under the ceiling, odd, rising, and continuous at the knee
    let mut last = 0.0;
    for i in 0..400 {
        let x = i as f64 * 0.01;
        let y = soft_clip(x, c, 0.5);
        assert!(y < c && y >= last, "{x} -> {y}");
        assert_eq!(soft_clip(-x, c, 0.5), -y);
        last = y;
    }
    let knee = c * 0.65;
    assert!((soft_clip(knee + 1e-6, c, 0.5) - (knee + 1e-6)).abs() < 1e-9);
}

#[test]
fn soft_clip_lowers_the_limiters_gain_reduction() {
    let gr = |clip: bool| {
        let mut rack = neutral_rack();
        rack.settings.limiter.enabled = true;
        rack.settings.limiter.boost_db = 6.0;
        rack.settings.limiter.soft_clip = clip;
        rack.settings.limiter.soft_clip_amount = 1.0;
        let mut l = sine(0.8, 200.0, 0.0, 8_192);
        let mut r = l.clone();
        run(&mut rack, &mut l, &mut r);
        rack.meters.limiter_gr_db
    };
    let (plain, clipped) = (gr(false), gr(true));
    assert!(clipped < plain - 1.0, "{plain} vs {clipped}");
}

/// A rack with only the bitcrusher on, fully wet.
fn crush_rack(mode: CrushMode, rate: f32, bits: f32) -> MasterRack {
    let mut rack = neutral_rack();
    rack.settings.bitcrush = BitcrushSettings {
        enabled: true,
        mode,
        rate,
        bits,
        mix: 1.0,
        level_db: 0.0,
    };
    rack
}

#[test]
fn the_bitcrusher_is_off_by_default_and_transparent_when_dry() {
    assert!(!BitcrushSettings::default().enabled);
    let mut rack = crush_rack(CrushMode::Bitcrush, 1.0, 1.0);
    rack.settings.bitcrush.mix = 0.0;
    let input = sine(0.5, 440.0, 0.0, 4096);
    let (mut l, mut r) = (input.clone(), input.clone());
    run(&mut rack, &mut l, &mut r);
    for (a, b) in l.iter().zip(&input) {
        assert!((a - b).abs() < 1e-6);
    }
}

#[test]
fn the_bitcrusher_quantizes_to_its_bits_and_holds_at_its_rate() {
    // 3 bits at the full rate: every sample is on the 8-step grid
    let mut rack = crush_rack(CrushMode::Bitcrush, 0.0, 3.0);
    let input = sine(0.9, 440.0, 0.3, 4096);
    let (mut l, mut r) = (input.clone(), input);
    run(&mut rack, &mut l, &mut r);
    let step = 2.0 / 8.0;
    for &v in &l {
        let k = v as f64 / step;
        assert!((k - k.round()).abs() < 1e-5, "{v}");
    }
    // the lowest rate holds each sample for about 44 samples
    let mut rack = crush_rack(CrushMode::Bitcrush, 1.0, 16.0);
    assert!((rack.settings.bitcrush.rate_hz() - CRUSH_MIN_HZ).abs() < 1e-6);
    let input = sine(0.9, 110.0, 0.3, 8192);
    let (mut l, mut r) = (input.clone(), input);
    run(&mut rack, &mut l, &mut r);
    let changes = l.windows(2).filter(|w| w[0] != w[1]).count();
    let expected = 8192.0 * CRUSH_MIN_HZ / SAMPLE_RATE;
    assert!(
        (changes as f64 - expected).abs() <= 2.0,
        "{changes} vs {expected}"
    );
}

#[test]
fn high_crush_keeps_the_bass_and_sine_crush_is_smoother() {
    // at 1 bit plain bitcrush wrecks a 50 Hz tone; high crush loses only the little of it that
    // is above its one-pole crossover (about 0.2 of it at 50 Hz)
    let input = sine(0.5, 50.0, 0.0, 44_100);
    let err = |mode| {
        let mut rack = crush_rack(mode, 0.0, 1.0);
        let (mut l, mut r) = (input.clone(), input.clone());
        run(&mut rack, &mut l, &mut r);
        let diff: Vec<f32> = l[4410..]
            .iter()
            .zip(&input[4410..])
            .map(|(a, b)| a - b)
            .collect();
        rms(&diff) / rms(&input[4410..])
    };
    let (hard, high) = (err(CrushMode::Bitcrush), err(CrushMode::HighCrush));
    assert!(high < 0.25 && hard > 0.9, "high {high}, hard {hard}");
    // the rounded staircase is continuous where the hard one jumps
    let step = 2.0 / 16.0;
    let jump = |sine| {
        crush_sample(step / 2.0 + 1e-9, 16.0, sine) - crush_sample(step / 2.0 - 1e-9, 16.0, sine)
    };
    assert!(jump(false) > step * 0.9 && jump(true).abs() < 1e-6);
}

// ---- ORB-ClassComp --------------------------------------------------------------------------

fn classcomp_rack(f: impl FnOnce(&mut ClassCompSettings)) -> MasterRack {
    let mut rack = neutral_rack();
    let c = &mut rack.settings.classcomp;
    c.enabled = true;
    c.soft_knee = false;
    c.attack_ms = 1.0;
    f(c);
    rack.recalculate_filters();
    rack
}

#[test]
fn the_new_units_are_off_by_default() {
    let s = MasterRackSettings::default();
    assert!(!s.classcomp.enabled && !s.rotary.enabled);
    let rack = MasterRack::new();
    assert_eq!(rack.latency_samples(), 0);
}

#[test]
fn classcomp_reaches_its_static_curve() {
    let n = 44_100 * 2;
    let mut rack = classcomp_rack(|c| {
        c.threshold_db = -18.0;
        c.ratio = 4.0;
    });
    // peak -6 dBFS: 12 dB over, at 4:1 the reduction at the peak is 9 dB
    let orig = sine(10f64.powf(-6.0 / 20.0), 997.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig);
    run(&mut rack, &mut l, &mut r);
    let gr = rack.meters.classcomp_gr_db as f64;
    assert!(gr > 7.0 && gr < 9.1, "gr {gr}");
    let inp = db(10f64.powf(-6.0 / 20.0) / 2f64.sqrt());
    assert!(db(rms(&l[n / 2..])) < inp - 4.0);
}

#[test]
fn classcomp_at_infinity_holds_the_threshold() {
    let c = ClassCompSettings {
        ratio: CLASSCOMP_RATIO_INF,
        threshold_db: -20.0,
        soft_knee: false,
        ..Default::default()
    };
    // everything above the threshold is taken away
    assert!((c.static_gr_db(-5.0) - 15.0).abs() < 1e-9);
    assert_eq!(c.static_gr_db(-25.0), 0.0);
    // the soft knee starts earlier and is continuous at the threshold
    let soft = ClassCompSettings {
        soft_knee: true,
        ..c
    };
    assert!(soft.static_gr_db(-22.0) > 0.0);
    assert!((soft.static_gr_db(-20.0) - CLASSCOMP_SOFT_KNEE_DB / 8.0).abs() < 1e-9);
}

#[test]
fn classcomp_gains_and_the_sidechain() {
    let n = 44_100;
    // below the threshold only the input and output gains act
    let mut rack = classcomp_rack(|c| {
        c.threshold_db = 0.0;
        c.input_db = 6.0;
        c.output_db = -12.0;
    });
    let orig = sine(0.1, 1000.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    let change = db(rms(&l[n / 2..])) - db(rms(&orig[n / 2..]));
    assert!((change + 6.0).abs() < 0.05, "{change}");
    // a bass tone drives the compressor without the key filter, hardly with it
    let bass = sine(0.5, 40.0, 0.0, n);
    let gr = |sidechain| {
        let mut rack = classcomp_rack(|c| {
            c.threshold_db = -20.0;
            c.ratio = 8.0;
            c.sidechain = sidechain;
        });
        let (mut l, mut r) = (bass.clone(), bass.clone());
        run(&mut rack, &mut l, &mut r);
        rack.meters.classcomp_gr_db
    };
    let (open, keyed) = (gr(false), gr(true));
    assert!(
        open > 10.0 && keyed < open - 6.0,
        "open {open}, keyed {keyed}"
    );
    // SOLO plays the key: the bass is mostly gone
    let mut rack = classcomp_rack(|c| {
        c.sidechain = true;
        c.solo = true;
    });
    let (mut l, mut r) = (bass.clone(), bass.clone());
    run(&mut rack, &mut l, &mut r);
    assert!(db(rms(&l[n / 2..])) < db(rms(&bass[n / 2..])) - 6.0);
}

// ---- ORB-Rotary -----------------------------------------------------------------------------

fn rotary_rack(f: impl FnOnce(&mut RotarySettings)) -> MasterRack {
    let mut rack = neutral_rack();
    rack.settings.rotary.enabled = true;
    f(&mut rack.settings.rotary);
    rack.recalculate_filters();
    rack
}

#[test]
fn rotary_dry_is_a_pure_delay_and_counts_in_the_latency() {
    let mut rack = rotary_rack(|r| r.mix = 0.0);
    assert_eq!(rack.latency_samples(), ROTARY_DELAY);
    let n = 4096;
    let l0 = white(n, 0.3);
    let r0: Vec<f32> = l0.iter().rev().copied().collect();
    let (mut l, mut r) = (l0.clone(), r0.clone());
    run(&mut rack, &mut l, &mut r);
    for i in ROTARY_DELAY..n {
        assert_eq!(l[i], l0[i - ROTARY_DELAY], "{i}");
        assert_eq!(r[i], r0[i - ROTARY_DELAY], "{i}");
    }
}

#[test]
fn rotary_rotors_speed_up_slow_down_and_stop() {
    let fast = RotarySettings {
        speed: RotorSpeed::Fast,
        ..Default::default()
    };
    assert_eq!(fast.target_hz(), (HORN_FAST_HZ, DRUM_FAST_HZ));
    let stop = RotarySettings { stop: true, ..fast };
    assert_eq!(stop.target_hz(), (0.0, 0.0));
    let trimmed = RotarySettings {
        slow_trim: 1.0,
        ..Default::default()
    };
    assert!((trimmed.target_hz().0 - HORN_SLOW_HZ * 2f64.sqrt()).abs() < 1e-9);
    // the trims reach down to a tenth of the speed (-90 %)
    let slowest = RotarySettings {
        slow_trim: -1.0,
        ..Default::default()
    };
    assert!((slowest.target_hz().0 - HORN_SLOW_HZ * 0.1).abs() < 1e-9);
    assert!((trim_factor(-0.5) - 10f64.powf(-0.5)).abs() < 1e-12);
    assert_eq!(trim_factor(0.0), 1.0);
    // the horn turns faster on FAST: count its turns over 2 s
    let turns = |speed| {
        let mut rack = rotary_rack(|r| {
            r.speed = speed;
            r.accel = 1.0;
        });
        let mut total = 0.0;
        let mut last = rack.meters.rotary_horn;
        let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        for _ in 0..(2 * 44_100 / BLOCK) {
            rack.process_stereo(&mut l, &mut r);
            total += (rack.meters.rotary_horn - last).rem_euclid(1.0);
            last = rack.meters.rotary_horn;
        }
        total
    };
    let (slow, fast) = (turns(RotorSpeed::Slow), turns(RotorSpeed::Fast));
    assert!(slow > 1.0 && slow < 2.0, "slow {slow}");
    assert!(fast > slow * 4.0, "fast {fast}, slow {slow}");
}

/// The times (seconds, to a block) at which ORB-Rotary's speed changes over `secs` seconds.
fn rotary_switches(rack: &mut MasterRack, secs: usize) -> Vec<f64> {
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut last = rack.meters.rotary_fast;
    let mut out = Vec::new();
    for b in 0..(secs * 44_100 / BLOCK) {
        rack.process_stereo(&mut l, &mut r);
        if rack.meters.rotary_fast != last {
            out.push(((b + 1) * BLOCK) as f64 / 44_100.0);
            last = rack.meters.rotary_fast;
        }
    }
    out
}

#[test]
fn rotary_auto_switches_by_itself_a_random_second_off_its_time() {
    let mut rack = rotary_rack(|r| r.auto_s = 6.0);
    let times = rotary_switches(&mut rack, 40);
    // every 6 s, a second early or late at most: 5 or 6 switches in 40 s, the first from SLOW
    assert!(times.len() >= 5 && times.len() <= 8, "{times:?}");
    let mut prev = 0.0;
    let mut gaps = Vec::new();
    for &t in &times {
        let gap = t - prev;
        assert!((4.9..=7.1).contains(&gap), "gap {gap} in {times:?}");
        gaps.push(gap);
        prev = t;
    }
    // not like a clock: the waits differ
    assert!(
        gaps.windows(2).any(|w| (w[0] - w[1]).abs() > 0.05),
        "{gaps:?}"
    );
    // and a render is the same every time
    let mut again = rotary_rack(|r| r.auto_s = 6.0);
    assert_eq!(rotary_switches(&mut again, 40), times);
    // off, the lever alone sets the speed
    let mut off = rotary_rack(|_| {});
    assert!(rotary_switches(&mut off, 20).is_empty());
}

#[test]
fn rotary_wet_moves_the_sound_and_stays_finite() {
    let n = 44_100 * 2;
    let mut rack = rotary_rack(|r| {
        r.speed = RotorSpeed::Fast;
        r.drive = 1.0;
        r.crunch = true;
        r.doppler = 1.0;
        r.mic_distance = 0.0;
    });
    let orig = sine(0.5, 3000.0, 0.0, n);
    let (mut l, mut r) = (orig.clone(), orig.clone());
    run(&mut rack, &mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 4.0));
    // the horn's swing makes the two mics differ and the level wobble
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff[n / 2..]) > 0.05, "{}", rms(&diff[n / 2..]));
    let win = 441;
    let levels: Vec<f64> = l[n / 2..].chunks(win).map(rms).collect();
    let lo = levels.iter().copied().fold(f64::MAX, f64::min);
    let hi = levels.iter().copied().fold(0.0, f64::max);
    assert!(hi > lo * 1.3, "{lo} {hi}");
}

#[test]
fn classcomp_follows_a_drum_machine_key() {
    let n = 44_100;
    // a quiet steady tone in the mix, under the threshold; the 909's channel hits hard in the
    // second half
    let mix = sine(0.05, 440.0, 0.0, n);
    let k909: Vec<f32> = (0..n).map(|i| if i >= n / 2 { 0.8 } else { 0.0 }).collect();
    let k808 = vec![0.0f32; n];
    let run_keyed = |key: KeySource| {
        let mut rack = classcomp_rack(|c| {
            c.threshold_db = -20.0;
            c.ratio = 8.0;
            c.key = key;
        });
        let (mut l, mut r) = (mix.clone(), mix.clone());
        for ((cl, cr), (a, b)) in l
            .chunks_mut(BLOCK)
            .zip(r.chunks_mut(BLOCK))
            .zip(k808.chunks(BLOCK).zip(k909.chunks(BLOCK)))
        {
            rack.process_stereo_keyed(cl, cr, Some([a, b]));
        }
        l
    };
    let level = |x: &[f32]| db(rms(x));
    // keyed by the 909: untouched while it is silent, ducked while it hits
    let by909 = run_keyed(KeySource::Tr909);
    assert!((level(&by909[n / 8..n / 2]) - level(&mix[n / 8..n / 2])).abs() < 0.1);
    assert!(level(&by909[3 * n / 4..]) < level(&mix[3 * n / 4..]) - 10.0);
    // the 808 is silent: no reduction; nor from the mix, under the threshold
    for key in [KeySource::Tr808, KeySource::Mix] {
        let out = run_keyed(key);
        assert!(
            (level(&out[3 * n / 4..]) - level(&mix[3 * n / 4..])).abs() < 0.1,
            "{key:?}"
        );
    }
}

#[test]
fn the_key_waits_for_the_vinyl_and_rotary_delays() {
    // a single key click: with the vinyl unit and ORB-Rotary on, the compressor reacts only
    // after their delays, when the audio they delayed reaches it
    let n = 4096;
    let mut rack = classcomp_rack(|c| {
        c.threshold_db = -30.0;
        c.ratio = CLASSCOMP_RATIO_INF;
        c.attack_ms = 0.1;
        c.key = KeySource::Tr808;
    });
    rack.settings.vinyl.enabled = true;
    rack.settings.rotary.enabled = true;
    rack.settings.rotary.mix = 0.0;
    let mut k808 = vec![0.0f32; n];
    k808[100] = 1.0;
    let k909 = vec![0.0f32; n];
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut first_gr = None;
    for (b, ((cl, cr), (a, z))) in l
        .chunks_mut(1)
        .zip(r.chunks_mut(1))
        .zip(k808.chunks(1).zip(k909.chunks(1)))
        .enumerate()
    {
        rack.process_stereo_keyed(cl, cr, Some([a, z]));
        if first_gr.is_none() && rack.meters.classcomp_gr_db > 0.0 {
            first_gr = Some(b);
        }
    }
    assert_eq!(first_gr, Some(100 + VINYL_DELAY + ROTARY_DELAY));
}

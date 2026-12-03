//! The 24-bit WAV export through the Master Rack: the rack's float output written at 24 bits,
//! at 44.1 kHz or resampled to 48 kHz. Without the rack the export stays the original's 16-bit
//! 44.1 kHz render (`orb render`); this module is only for an export through the rack.

/// The engine's rate.
const ENGINE_RATE: u32 = 44_100;

/// 44.1 kHz to 48 kHz is 160/147: the resampler's phases (up) and its step (down).
const UP: usize = 160;
const DOWN: usize = 147;
/// Input samples on each side of an output sample (64 taps).
const HALF: usize = 32;
/// The low-pass cutoff in cycles per input sample (0.5 is 22.05 kHz): 21 kHz, so the band up
/// to 20 kHz passes flat and the images above the input's Nyquist are gone.
const CUTOFF: f64 = 21_000.0 / ENGINE_RATE as f64;

/// The kernel of each phase: `UP` rows of `2 * HALF` taps, each row summing to 1.
fn kernel() -> Vec<[f64; 2 * HALF]> {
    use std::f64::consts::PI;
    (0..UP)
        .map(|p| {
            let frac = p as f64 / UP as f64;
            let mut row = [0.0; 2 * HALF];
            for (k, tap) in row.iter_mut().enumerate() {
                // the distance from the output point to input sample (base - HALF + 1 + k)
                let x = k as f64 - (HALF as f64 - 1.0) - frac;
                let sinc = if x == 0.0 {
                    2.0 * CUTOFF
                } else {
                    (2.0 * PI * CUTOFF * x).sin() / (PI * x)
                };
                // Blackman-Harris over the kernel's span
                let w = (x / HALF as f64 + 1.0) / 2.0 * 2.0 * PI;
                let window = 0.35875 - 0.48829 * w.cos() + 0.14128 * (2.0 * w).cos()
                    - 0.01168 * (3.0 * w).cos();
                *tap = sinc * window.max(0.0);
            }
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|t| *t /= sum);
            row
        })
        .collect()
}

/// Resamples interleaved stereo from 44.1 kHz to 48 kHz (a windowed-sinc polyphase filter).
pub fn resample_44k_to_48k(samples: &[f32]) -> Vec<f32> {
    let frames = samples.len() / 2;
    let out_frames = (frames * UP).div_ceil(DOWN);
    let table = kernel();
    let at = |i: isize, ch: usize| -> f64 {
        if i < 0 || i as usize >= frames {
            0.0
        } else {
            samples[i as usize * 2 + ch] as f64
        }
    };
    let mut out = Vec::with_capacity(out_frames * 2);
    for n in 0..out_frames {
        let pos = n * DOWN;
        let base = (pos / UP) as isize;
        let row = &table[pos % UP];
        for ch in 0..2 {
            let mut acc = 0.0;
            for (k, tap) in row.iter().enumerate() {
                acc += tap * at(base - HALF as isize + 1 + k as isize, ch);
            }
            out.push(acc as f32);
        }
    }
    out
}

/// A 24-bit PCM stereo WAV file of interleaved `samples` (full scale 1.0, clipped) at `rate`.
pub fn wav24(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() / 2 * 6) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&2u16.to_le_bytes()); // stereo
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 6).to_le_bytes());
    b.extend_from_slice(&6u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for &v in &samples[..samples.len() / 2 * 2] {
        let i = (v as f64 * 8_388_608.0)
            .round()
            .clamp(-8_388_608.0, 8_388_607.0) as i32;
        b.extend_from_slice(&i.to_le_bytes()[..3]);
    }
    b
}

/// The 24-bit WAV of the rack's output `samples` (44.1 kHz interleaved floats) at `rate`
/// (44100 or 48000).
pub fn encode(samples: &[f32], rate: u32) -> Vec<u8> {
    if rate == ENGINE_RATE {
        wav24(samples, rate)
    } else {
        wav24(&resample_44k_to_48k(samples), rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_and_the_samples() {
        let w = wav24(&[0.0, 1.0, -1.0, 0.5], 48_000);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 12);
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 48_000);
        assert_eq!(u16::from_le_bytes(w[34..36].try_into().unwrap()), 24);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 12);
        assert_eq!(&w[44..47], &[0, 0, 0]);
        assert_eq!(&w[47..50], &[0xff, 0xff, 0x7f]); // clipped to the largest
        assert_eq!(&w[50..53], &[0x00, 0x00, 0x80]);
        assert_eq!(&w[53..56], &[0x00, 0x00, 0x40]);
        assert_eq!(w.len(), 56);
    }

    #[test]
    fn a_tone_keeps_its_pitch_and_level_at_48k() {
        let f = 1_000.0;
        let n = 44_100;
        let input: Vec<f32> = (0..n)
            .flat_map(|i| {
                let v = (0.5 * (2.0 * std::f64::consts::PI * f * i as f64 / 44_100.0).sin()) as f32;
                [v, -v]
            })
            .collect();
        let out = resample_44k_to_48k(&input);
        assert_eq!(out.len() / 2, 48_000);
        // away from the edges, the samples are the tone at 48 kHz
        let mut err = 0.0f64;
        for i in 1_000..47_000 {
            let want = 0.5 * (2.0 * std::f64::consts::PI * f * i as f64 / 48_000.0).sin();
            err = err.max((out[i * 2] as f64 - want).abs());
            assert_eq!(out[i * 2], -out[i * 2 + 1]);
        }
        assert!(err < 1e-3, "{err}");
    }
}

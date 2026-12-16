//! Turn voiced speech into a whisper: keep how the mouth shapes each moment,
//! and replace the vocal cords with breath noise.

use std::f64::consts::TAU;

use anyhow::Result;
use realfft::num_complex::Complex;

use super::stft::{Stft, BINS, N_FFT};

/// Wide enough to hide the harmonics of a high voice, so no pitch is left.
const SMOOTH_HZ: f64 = 190.0;
/// A whisper carries almost no energy below the first formant.
const LOW_CUT_HZ: f64 = 420.0;

pub fn whisper(input: &[f32], sample_rate: u32) -> Result<Vec<f32>> {
    if input.len() < N_FFT {
        return Ok(input.to_vec());
    }
    let hz = f64::from(sample_rate) / N_FFT as f64;
    let reach = (SMOOTH_HZ / hz).round() as usize;
    let tilt: Vec<f64> = (0..BINS)
        .map(|bin| {
            let f = bin as f64 * hz;
            let low = (f / LOW_CUT_HZ).powi(2).min(1.0);
            // Breath noise falls off less steeply than the voice it replaces.
            low * (1.0 + f / 2500.0).min(2.6)
        })
        .collect();
    let mut random = fastrand::Rng::with_seed(0x51EE7);
    let stft = Stft::default();
    let mut frames = stft.forward(input)?;
    for frame in &mut frames {
        let mut sums = vec![0.0; BINS + 1];
        for (bin, value) in frame.iter().enumerate() {
            sums[bin + 1] = sums[bin] + value.norm_sqr();
        }
        for (bin, value) in frame.iter_mut().enumerate() {
            let (from, to) = (bin.saturating_sub(reach), (bin + reach + 1).min(BINS));
            let level = ((sums[to] - sums[from]) / (to - from) as f64).sqrt();
            let loudness = (-(1.0 - random.f64()).ln()).sqrt();
            *value = Complex::from_polar(level * loudness * tilt[bin], random.f64() * TAU);
        }
    }
    stft.inverse(&frames, input.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How strongly the signal repeats at `lag`, 1.0 for a perfect tone.
    fn periodicity(x: &[f32], lag: usize) -> f32 {
        let (mut cross, mut power) = (0.0, 0.0);
        for i in 0..x.len() - lag {
            cross += x[i] * x[i + lag];
            power += x[i] * x[i];
        }
        cross / power
    }

    #[test]
    fn the_pitch_is_gone_and_silence_stays_silent() {
        let buzz = |i: usize| (1..20).map(|k| (i as f32 * k as f32 * 200.0 / 48_000.0 * 6.283_185).sin()).sum::<f32>() * 0.04;
        let mut voice: Vec<f32> = (0..48_000).map(buzz).collect();
        voice.extend(vec![0.0; 48_000]);
        let out = whisper(&voice, 48_000).unwrap();
        assert_eq!(out.len(), voice.len());
        assert!(periodicity(&voice[..48_000], 240) > 0.9);
        assert!(periodicity(&out[..48_000], 240).abs() < 0.2);
        assert!(out[52_000..].iter().all(|s| s.abs() < 1e-3));
    }
}

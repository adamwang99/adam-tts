//! Turn voiced speech into a whisper: keep how the mouth shapes each moment,
//! and replace the vocal cords with breath noise. Consonants made without the
//! vocal cords are already breath, so they stay as spoken; most of the words
//! are understood from them.

use anyhow::Result;

use super::resample::resample;
use super::stft::{Stft, BINS, HOP, N_FFT};

/// Pitch is tracked at this rate, over windows of 40 ms.
const PITCH_RATE: u32 = 8_000;
const PITCH_WINDOW: usize = 320;
/// 400 Hz down to 70 Hz.
const LAGS: std::ops::Range<usize> = 20..115;
/// How much of the pitch the mouth shape is smoothed over, to each side. Less
/// lets single harmonics through, more blurs the vowels.
const REACH: f64 = 0.7;
const REACH_HZ: std::ops::RangeInclusive<f64> = 60.0..=190.0;
/// Vowels are told apart by their peaks; these are raised by this power over
/// their surroundings to stand out from the noise.
const SHARPEN: f64 = 1.3;
const SURROUNDINGS_HZ: f64 = 700.0;
/// A whisper carries almost no energy below the first formant.
const LOW_CUT_HZ: f64 = 420.0;
/// Louder for a high tone, softer for a low one: decibels per octave. This is
/// how tones survive in a real whisper.
const TONE_DB: f64 = 6.0;
/// Consonants next to the breath that replaces the voice.
const CONSONANTS: f64 = 1.6;

struct Pitch {
    hz: f64,
    /// 0 for breath and silence, 1 for a clear voice.
    voiced: f64,
}

fn pitch(input: &[f32], sample_rate: u32, frames: usize) -> Result<Vec<Pitch>> {
    let low = resample(input, sample_rate, PITCH_RATE)?;
    let step = HOP as f64 * f64::from(PITCH_RATE) / f64::from(sample_rate);
    let measured: Vec<(f64, f64, f64)> = (0..frames)
        .map(|frame| {
            let start = (frame as f64 * step) as isize - PITCH_WINDOW as isize / 2;
            let at = |i: usize| usize::try_from(start + i as isize).ok().and_then(|i| low.get(i)).map_or(0.0, |s| f64::from(*s));
            let mut x: Vec<f64> = (0..PITCH_WINDOW).map(at).collect();
            let mean = x.iter().sum::<f64>() / PITCH_WINDOW as f64;
            x.iter_mut().for_each(|s| *s -= mean);
            let power = x.iter().map(|s| s * s).sum::<f64>();
            let repeats = |lag: usize| {
                let sum: f64 = x[lag..].iter().zip(&x).map(|(a, b)| a * b).sum();
                sum / power.max(1e-12) / (1.0 - lag as f64 / PITCH_WINDOW as f64)
            };
            let (lag, periodicity) =
                LAGS.map(|lag| (lag, repeats(lag))).fold((LAGS.start, 0.0), |best, now| if now.1 > best.1 { now } else { best });
            (f64::from(PITCH_RATE) / lag as f64, periodicity, (power / PITCH_WINDOW as f64).sqrt())
        })
        .collect();
    let loudest = measured.iter().map(|m| m.2).fold(0.0, f64::max);
    let clear = |m: &(f64, f64, f64)| if m.2 > loudest * 0.01 { ((m.1 - 0.35) / 0.3).clamp(0.0, 1.0) } else { 0.0 };
    let voiced = around(&measured.iter().map(clear).collect::<Vec<_>>(), 1);
    Ok(measured.iter().zip(voiced).map(|(m, voiced)| Pitch { hz: m.0, voiced }).collect())
}

/// The mean of each value and `reach` neighbours to each side.
fn around(values: &[f64], reach: usize) -> Vec<f64> {
    let mut sums = vec![0.0; values.len() + 1];
    for (i, value) in values.iter().enumerate() {
        sums[i + 1] = sums[i] + value;
    }
    (0..values.len())
        .map(|i| {
            let (from, to) = (i.saturating_sub(reach), (i + reach + 1).min(values.len()));
            (sums[to] - sums[from]) / (to - from) as f64
        })
        .collect()
}

pub fn whisper(input: &[f32], sample_rate: u32) -> Result<Vec<f32>> {
    if input.len() < N_FFT {
        return Ok(input.to_vec());
    }
    let hz = f64::from(sample_rate) / N_FFT as f64;
    let bins = |width: f64| (width / hz).round() as usize;
    let stft = Stft::default();
    let mut frames = stft.forward(input)?;
    let mut random = fastrand::Rng::with_seed(0x51EE7);
    let noise: Vec<f32> = (0..input.len()).map(|_| random.f32() - 0.5).collect();
    let noise = stft.forward(&noise)?;
    // Uniform noise of variance 1/12 under a Hann window, whose squares sum to 3/8.
    let noise_level = (N_FFT as f64 * 0.375 / 12.0).sqrt();

    let pitch = pitch(input, sample_rate, frames.len())?;
    let mut clear: Vec<f64> = pitch.iter().filter(|p| p.voiced > 0.8).map(|p| p.hz).collect();
    clear.sort_by(f64::total_cmp);
    let usual = clear.get(clear.len() / 2).copied().unwrap_or(150.0);
    let reach = bins((REACH * usual).clamp(*REACH_HZ.start(), *REACH_HZ.end()));
    let octaves: Vec<f64> = pitch.iter().map(|p| if p.voiced > 0.5 { (p.hz / usual).log2() } else { 0.0 }).collect();
    let octaves = around(&octaves, 2);

    for (index, (frame, breath)) in frames.iter_mut().zip(&noise).enumerate() {
        let power: Vec<f64> = frame.iter().map(|v| v.norm_sqr()).collect();
        let shape: Vec<f64> = around(&power, reach).iter().map(|p| (p.sqrt() + 1e-7).ln()).collect();
        let surroundings = around(&shape, bins(SURROUNDINGS_HZ));
        let voiced = pitch[index].voiced;
        let tone = TONE_DB * octaves[index].clamp(-0.6, 0.6);
        for bin in 0..BINS {
            let f = bin as f64 * hz;
            let level = (surroundings[bin] + (shape[bin] - surroundings[bin]) * SHARPEN).exp();
            // Breath noise falls off less steeply than the voice it replaces.
            let tilt = (f / LOW_CUT_HZ).powi(2).min(1.0) * (1.0 + f / 2500.0).min(2.6);
            let gain = 10f64.powf(tone * (0.4 + 0.6 * (f / 2500.0).min(1.0)) / 20.0);
            // Half the ups and downs of plain noise, which drown short sounds.
            let grain = breath[bin] / noise_level;
            let grain = grain / (grain.norm() + 1e-3).sqrt();
            let spoken = frame[bin] * ((f / 250.0).powi(2).min(1.0) * CONSONANTS);
            frame[bin] = grain * (level * tilt * gain * voiced) + spoken * (1.0 - voiced);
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

    /// An "s" must come through as spoken, not as a new noise of the same colour.
    #[test]
    fn consonants_stay_as_spoken() {
        let mut random = fastrand::Rng::with_seed(7);
        let mut last = 0.0;
        let hiss: Vec<f32> = (0..24_000)
            .map(|_| {
                let white = random.f32() * 0.2 - 0.1;
                (white - std::mem::replace(&mut last, white)) / 2.0
            })
            .collect();
        let out = whisper(&hiss, 48_000).unwrap();
        let (mut cross, mut a, mut b) = (0.0f32, 0.0f32, 0.0f32);
        for (x, y) in hiss.iter().zip(&out).skip(2_000).take(20_000) {
            cross += x * y;
            a += x * x;
            b += y * y;
        }
        assert!(cross / (a * b).sqrt() > 0.9);
    }
}

//! Voice cloning: judge the sample, pick its best stretch, clean it, enroll it.

use std::path::Path;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use vieneu_core::dsp::resample::resample;
use vieneu_core::enroll::{denoise, read_mono, reference_codes, speaker_embedding};
use vieneu_core::voice::Voice;

use crate::audio::{self, from_db, levels, SAMPLE_WINDOW};
use crate::SAMPLE_RATE;

const DENOISE_RATE: u32 = 44_100;
const REFERENCE_SECONDS: f32 = 8.0;
const MIN_SPEECH_SECONDS: f32 = 3.0;
const MAX_SECONDS: f32 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Cleaning {
    Off,
    #[default]
    Light,
    Medium,
    Strong,
}

impl Cleaning {
    /// Share of the denoised signal in the result; the rest keeps the voice natural.
    fn wet(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Light => 0.6,
            Self::Medium => 0.85,
            Self::Strong => 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub seconds: f32,
    pub speech_seconds: f32,
    pub sample_rate: u32,
    pub noise_db: f32,
    pub snr_db: f32,
    pub clipped_percent: f32,
    pub best_start: f32,
    pub best_seconds: f32,
    /// 0 to 100.
    pub score: u32,
    pub issues: Vec<&'static str>,
    pub suggested: Cleaning,
    pub peaks: Vec<f32>,
}

fn load(path: &Path) -> Result<(Vec<f32>, u32)> {
    let (audio, rate) = read_mono(path)?;
    if audio.is_empty() {
        bail!("the file has no audio");
    }
    if audio.len() as f32 / rate as f32 > MAX_SECONDS {
        bail!("the sample is longer than ten minutes; cut it first");
    }
    Ok((audio, rate))
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * p) as usize]
}

pub fn analyze(path: &Path) -> Result<Report> {
    let (audio, rate) = load(path)?;
    Ok(judge(&audio, rate))
}

fn judge(audio: &[f32], rate: u32) -> Report {
    let frame = (rate as usize / SAMPLE_WINDOW).max(1);
    let frames = levels(audio, frame);
    let mut sorted = frames.clone();
    sorted.sort_by(f32::total_cmp);
    let (noise_db, speech_db) = (percentile(&sorted, 0.08), percentile(&sorted, 0.9));
    let snr_db = (speech_db - noise_db).clamp(0.0, 80.0);
    let threshold = speech_db - (snr_db * 0.6).min(25.0);
    let speaking: Vec<bool> = frames.iter().map(|l| *l > threshold).collect();
    let per_second = SAMPLE_WINDOW as f32;
    let speech_seconds = speaking.iter().filter(|s| **s).count() as f32 / per_second;
    let clipped = audio.iter().filter(|s| s.abs() >= 0.985).count();
    let clipped_percent = clipped as f32 * 100.0 / audio.len() as f32;

    // The window with the most speech; earlier wins a tie.
    let window = ((REFERENCE_SECONDS * per_second) as usize).min(frames.len());
    let hop = SAMPLE_WINDOW / 4;
    let (mut best, mut best_count) = (0, 0);
    for start in (0..=frames.len() - window).step_by(hop) {
        let count = speaking[start..start + window].iter().filter(|s| **s).count();
        if count > best_count {
            (best, best_count) = (start, count);
        }
    }
    let lead = speaking[best..best + window].iter().position(|s| *s).unwrap_or(0);
    let tail = speaking[best..best + window].iter().rposition(|s| *s).map_or(window, |t| t + 1);
    let seconds = audio.len() as f32 / rate as f32;

    let mut issues = Vec::new();
    let mut score = 100i32;
    let mut flag = |bad: bool, code: &'static str, cost: i32| {
        if bad {
            issues.push(code);
            score -= cost;
        }
    };
    flag(speech_seconds < MIN_SPEECH_SECONDS, "tooShort", 45);
    flag((MIN_SPEECH_SECONDS..5.0).contains(&speech_seconds), "shortish", 12);
    flag(snr_db < 18.0, "noisy", 30);
    flag((18.0..30.0).contains(&snr_db), "someNoise", 12);
    flag(clipped_percent > 0.1, "clipped", 20);
    flag(speech_db < -38.0, "quiet", 12);
    flag(rate < 16_000, "lowRate", 25);
    Report {
        seconds,
        speech_seconds,
        sample_rate: rate,
        noise_db,
        snr_db,
        clipped_percent,
        best_start: (best + lead) as f32 / per_second,
        best_seconds: (tail.saturating_sub(lead)) as f32 / per_second,
        score: score.max(5) as u32,
        issues,
        suggested: match snr_db {
            s if s >= 45.0 => Cleaning::Off,
            s if s >= 28.0 => Cleaning::Light,
            s if s >= 18.0 => Cleaning::Medium,
            _ => Cleaning::Strong,
        },
        peaks: audio::peaks(audio, 400),
    }
}

/// The stretch `start..start + 8 s`, cleaned and levelled, at 48 kHz.
pub fn prepare(models: &Path, path: &Path, start: f32, cleaning: Cleaning, threads: usize) -> Result<Vec<f32>> {
    let (audio, rate) = load(path)?;
    let from = ((start.max(0.0) * rate as f32) as usize).min(audio.len());
    let to = (from + (REFERENCE_SECONDS * rate as f32) as usize).min(audio.len());
    let clip = &audio[from..to];
    if (clip.len() as f32) < rate as f32 * 1.5 {
        bail!("the chosen part is too short");
    }
    let wet = cleaning.wet();
    let mut clip = if wet == 0.0 {
        resample(clip, rate, SAMPLE_RATE)?
    } else {
        let clean = denoise(models, clip, rate, threads)?;
        // Both come from the same resampler, so they line up sample for sample.
        let dry = resample(clip, rate, DENOISE_RATE)?;
        let mixed: Vec<f32> = clean.iter().zip(&dry).map(|(c, d)| c * wet + d * (1.0 - wet)).collect();
        resample(&mixed, DENOISE_RATE, SAMPLE_RATE)?
    };
    let peak = clip.iter().fold(0f32, |p, s| p.max(s.abs())).max(1e-6);
    let gain = (from_db(-3.0) / peak).min(from_db(24.0));
    clip.iter_mut().for_each(|s| *s *= gain);
    Ok(audio::trim(&clip, 60).to_vec())
}

pub fn enroll(models: &Path, clip: &[f32], threads: usize) -> Result<Voice> {
    Ok(Voice {
        speaker_emb: speaker_embedding(models, clip, SAMPLE_RATE, threads)?,
        ref_codes: reference_codes(models, clip, SAMPLE_RATE, threads)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(speech: &[(f32, f32)], seconds: f32, noise: f32) -> Vec<f32> {
        let rate = 48_000f32;
        let mut rng = fastrand_like(7);
        (0..(seconds * rate) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let on = speech.iter().any(|(a, b)| (*a..*b).contains(&t));
                (if on { (t * 900.0).sin() * 0.3 } else { 0.0 }) + rng() * noise
            })
            .collect()
    }

    fn fastrand_like(mut seed: u32) -> impl FnMut() -> f32 {
        move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed as f32 / u32::MAX as f32 - 0.5
        }
    }

    #[test]
    fn clean_speech_scores_high_and_noise_is_flagged() {
        let clean = judge(&signal(&[(0.5, 4.0), (4.5, 9.5)], 10.0, 0.0001), 48_000);
        assert!(clean.score >= 90, "{clean:?}");
        assert_eq!(clean.suggested, Cleaning::Off);
        let noisy = judge(&signal(&[(0.5, 4.0), (4.5, 9.5)], 10.0, 0.2), 48_000);
        assert!(noisy.issues.contains(&"noisy") && noisy.suggested == Cleaning::Strong, "{noisy:?}");
    }

    #[test]
    fn finds_the_stretch_with_the_most_speech() {
        let report = judge(&signal(&[(1.0, 2.0), (20.0, 28.0)], 30.0, 0.0005), 48_000);
        assert!((19.0..=20.6).contains(&report.best_start), "{}", report.best_start);
        assert!(report.best_seconds > 7.0);
    }

    #[test]
    fn a_short_clip_is_flagged() {
        assert!(judge(&signal(&[(0.2, 1.8)], 2.0, 0.0001), 48_000).issues.contains(&"tooShort"));
    }
}

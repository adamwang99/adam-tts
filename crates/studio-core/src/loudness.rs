//! Loudness of exported files: measured as ITU-R BS.1770 does (LUFS), raised or
//! lowered to a target, with a look-ahead limiter so nothing clips.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::audio::from_db;
use crate::SAMPLE_RATE;

/// Highest sample level. The margin below 0 dB leaves room for peaks between
/// samples and for those an MP3 or AAC encoder adds.
const CEILING_DB: f32 = -2.0;
const STEP: usize = SAMPLE_RATE as usize / 10;
/// 400 ms windows, every 100 ms.
const WINDOW: usize = 4;
const ABSOLUTE_GATE: f64 = -70.0;
const RELATIVE_GATE: f64 = -10.0;
/// The limiter turns down this many samples (5 ms) ahead of a peak.
const AHEAD: usize = SAMPLE_RATE as usize / 200;
const RELEASE_SECONDS: f32 = 0.08;
/// Limiting takes a little loudness away, so the gain is corrected and tried again.
const PASSES: usize = 4;
const CLOSE_ENOUGH: f64 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loudness {
    /// As the voices were read.
    Keep,
    /// Podcasts and audiobooks.
    #[default]
    Podcast,
    /// YouTube, TikTok and other video sites.
    Video,
}

impl Loudness {
    pub fn lufs(self) -> Option<f64> {
        match self {
            Self::Keep => None,
            Self::Podcast => Some(-16.0),
            Self::Video => Some(-14.0),
        }
    }
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 2]) -> Self {
        Self { b, a, x: [0.0; 2], y: [0.0; 2] }
    }

    fn step(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

fn to_lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.max(1e-12).log10()
}

/// Integrated loudness of mono audio; `None` when it is silent or under 0.4 s.
pub fn measure(audio: &[f32]) -> Option<f64> {
    // The two K-weighting filters of BS.1770, for 48 kHz.
    let mut shelf = Biquad::new(
        [1.53512485958697, -2.69169618940638, 1.19839281085285],
        [-1.69065929318241, 0.73248077421585],
    );
    let mut high_pass = Biquad::new([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]);
    let steps: Vec<f64> = audio
        .chunks_exact(STEP)
        .map(|c| c.iter().map(|s| high_pass.step(shelf.step(f64::from(*s))).powi(2)).sum::<f64>() / STEP as f64)
        .collect();
    let windows: Vec<f64> = steps.windows(WINDOW).map(|w| w.iter().sum::<f64>() / WINDOW as f64).collect();
    let mean_above = |gate: f64| {
        let (sum, count) =
            windows.iter().filter(|p| to_lufs(**p) > gate).fold((0.0, 0), |(sum, n), p| (sum + p, n + 1));
        (count > 0).then(|| sum / f64::from(count))
    };
    let gate = to_lufs(mean_above(ABSOLUTE_GATE)?) + RELATIVE_GATE;
    mean_above(gate).map(to_lufs)
}

/// Multiply by `gain`, turning down smoothly around whatever would pass `ceiling`.
fn amplify(audio: &mut [f32], gain: f32, ceiling: f32) {
    let release = 1.0 - (-1.0 / (RELEASE_SECONDS * SAMPLE_RATE as f32)).exp();
    let needed = |s: f32| (ceiling / (s * gain).abs().max(1e-9)).min(1.0);
    // Smallest factor needed among the next samples, by position.
    let mut ahead: VecDeque<(usize, f32)> = VecDeque::new();
    let push = |ahead: &mut VecDeque<(usize, f32)>, at: usize, value: f32| {
        while ahead.back().is_some_and(|(_, v)| *v >= value) {
            ahead.pop_back();
        }
        ahead.push_back((at, value));
    };
    for (at, sample) in audio.iter().enumerate().take(AHEAD) {
        push(&mut ahead, at, needed(*sample));
    }
    // The average of factors that each cover this sample is never above what it needs.
    let mut recent: VecDeque<f32> = std::iter::repeat_n(1.0, AHEAD + 1).collect();
    let mut sum = (AHEAD + 1) as f64;
    let mut held = 1.0f32;
    for i in 0..audio.len() {
        if let Some(sample) = audio.get(i + AHEAD) {
            push(&mut ahead, i + AHEAD, needed(*sample));
        }
        while ahead.front().is_some_and(|(at, _)| *at < i) {
            ahead.pop_front();
        }
        held = ahead.front().map_or(1.0, |(_, v)| *v).min(held + (1.0 - held) * release);
        recent.push_back(held);
        sum += f64::from(held) - f64::from(recent.pop_front().unwrap_or(1.0));
        let factor = (sum / (AHEAD + 1) as f64) as f32;
        audio[i] = (audio[i] * gain * factor).clamp(-ceiling, ceiling);
    }
}

/// Bring audio to `target` LUFS without passing the peak ceiling.
pub fn set(audio: &mut [f32], target: f64) {
    for _ in 0..PASSES {
        let Some(now) = measure(audio) else { return };
        let change = target - now;
        if change.abs() < CLOSE_ENOUGH {
            return;
        }
        amplify(audio, from_db(change as f32), from_db(CEILING_DB));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, amp: f32) -> Vec<f32> {
        let step = 997.0 * std::f32::consts::TAU / SAMPLE_RATE as f32;
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|i| (i as f32 * step).sin() * amp).collect()
    }

    /// Quiet speech-like bursts with a click far above them.
    fn spiky() -> Vec<f32> {
        let mut audio: Vec<f32> = (0..20).flat_map(|i| tone(0.3, if i % 4 == 3 { 0.0 } else { 0.05 })).collect();
        for at in (20_000..audio.len()).step_by(30_000) {
            audio[at..at + 40].fill(0.8);
        }
        audio
    }

    #[test]
    fn measures_the_reference_tone() {
        // BS.1770: a 997 Hz sine at 0 dBFS in one channel reads -3.01 LUFS.
        let got = measure(&tone(3.0, 1.0)).unwrap();
        assert!((got + 3.01).abs() < 0.05, "{got}");
        assert!(measure(&vec![0.0; 96_000]).is_none());
        assert!(measure(&tone(0.2, 1.0)).is_none());
    }

    #[test]
    fn silence_between_words_does_not_count() {
        // Long enough that the windows half in the gap hardly weigh.
        let speech = tone(10.0, 0.1);
        let with_gap = [speech.clone(), vec![0.0; 480_000], speech.clone()].concat();
        assert!((measure(&speech).unwrap() - measure(&with_gap).unwrap()).abs() < 0.3);
    }

    #[test]
    fn reaches_the_target_from_both_sides() {
        for amp in [0.02, 0.9] {
            let mut audio = tone(2.0, amp);
            set(&mut audio, -16.0);
            let got = measure(&audio).unwrap();
            assert!((got + 16.0).abs() < 0.25, "{amp}: {got}");
        }
    }

    #[test]
    fn peaks_stay_under_the_ceiling_without_jumps() {
        let mut audio = spiky();
        let before = audio.len();
        set(&mut audio, -14.0);
        assert_eq!(audio.len(), before);
        let peak = audio.iter().fold(0f32, |p, s| p.max(s.abs()));
        assert!(peak <= from_db(CEILING_DB) + 1e-4, "{peak}");
        assert!(measure(&audio).unwrap() > measure(&spiky()).unwrap() + 3.0);
        // Limited by turning down around the click, not by cutting its top.
        let mut one = tone(1.0, 0.3);
        one[24_000] = 1.0;
        amplify(&mut one, 2.0, 0.8);
        assert!((one[24_000] - 0.8).abs() < 1e-3);
        assert!(one[23_900..24_100].iter().enumerate().all(|(i, s)| i == 100 || s.abs() < 0.5));
    }

    #[test]
    fn silence_and_short_clips_are_left_alone() {
        let mut quiet = vec![0.0f32; 1000];
        set(&mut quiet, -16.0);
        assert!(quiet.iter().all(|s| *s == 0.0));
        set(&mut [], -16.0);
    }
}

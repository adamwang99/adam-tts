//! Level measurement, trimming and WAV files (48 kHz mono, 16 bit).

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

use crate::SAMPLE_RATE;

/// Analysis windows per second.
pub const SAMPLE_WINDOW: usize = 50;
const FRAME: usize = SAMPLE_RATE as usize / SAMPLE_WINDOW;
const TARGET_DB: f32 = -20.0;
const PEAK_CEILING: f32 = 0.89;
const AI_NOTE: &str = "AI-generated speech. Made with Chicken TTS.";

pub fn db(level: f32) -> f32 {
    20.0 * level.max(1e-7).log10()
}

pub fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

/// RMS level in dB of every `frame`-sample window.
pub fn levels(audio: &[f32], frame: usize) -> Vec<f32> {
    audio.chunks(frame).map(|f| db(rms(f))).collect()
}

/// Bring speech to one loudness, so voices from different engines match.
pub fn normalize(audio: &mut [f32]) {
    let frames = levels(audio, FRAME);
    let top = frames.iter().copied().fold(f32::MIN, f32::max);
    let voiced: Vec<f32> = frames.into_iter().filter(|l| *l > top - 25.0).collect();
    if voiced.is_empty() || top < -60.0 {
        return;
    }
    let power = voiced.iter().map(|l| 10f32.powf(l / 10.0)).sum::<f32>() / voiced.len() as f32;
    let peak = audio.iter().fold(0f32, |p, s| p.max(s.abs())).max(1e-6);
    let gain = from_db(TARGET_DB - 10.0 * power.log10()).min(PEAK_CEILING / peak);
    audio.iter_mut().for_each(|s| *s *= gain);
}

/// Cut silence at both ends, leaving `keep_ms` of it.
pub fn trim(audio: &[f32], keep_ms: usize) -> &[f32] {
    let frames = levels(audio, FRAME);
    let top = frames.iter().copied().fold(f32::MIN, f32::max);
    let loud = |l: &f32| *l > (top - 40.0).max(-60.0);
    let (Some(first), Some(last)) = (frames.iter().position(loud), frames.iter().rposition(loud)) else {
        return audio;
    };
    let keep = keep_ms * SAMPLE_RATE as usize / 1000;
    &audio[(first * FRAME).saturating_sub(keep)..((last + 1) * FRAME + keep).min(audio.len())]
}

pub fn silence(ms: u64) -> Vec<f32> {
    vec![0.0; samples(ms)]
}

pub fn samples(ms: u64) -> usize {
    (ms * u64::from(SAMPLE_RATE) / 1000) as usize
}

pub fn millis(samples: usize) -> u64 {
    samples as u64 * 1000 / u64::from(SAMPLE_RATE)
}

/// Append a `LIST/INFO` comment, the machine-readable note that this is AI speech.
fn mark_ai(path: &Path) -> Result<()> {
    let mut bytes = fs::read(path)?;
    let mut note = AI_NOTE.as_bytes().to_vec();
    note.push(0);
    if note.len() % 2 == 1 {
        note.push(0);
    }
    bytes.extend(b"LIST");
    bytes.extend((12 + note.len() as u32).to_le_bytes());
    bytes.extend(b"INFOICMT");
    bytes.extend((note.len() as u32).to_le_bytes());
    bytes.extend(note);
    let riff = bytes.len() as u32 - 8;
    bytes[4..8].copy_from_slice(&riff.to_le_bytes());
    fs::write(path, bytes)?;
    Ok(())
}

pub fn write_wav(path: &Path, audio: &[f32]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let spec = WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let part = path.with_extension("wavpart");
    let mut writer =
        WavWriter::create(&part, spec).with_context(|| format!("creating {}", part.display()))?;
    for sample in audio {
        writer.write_sample((sample.clamp(-1.0, 1.0) * 32767.0) as i16)?;
    }
    writer.finalize()?;
    mark_ai(&part)?;
    fs::rename(&part, path)?;
    Ok(())
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut reader = WavReader::open(path).with_context(|| format!("opening {}", path.display()))?;
    Ok(reader.samples::<i16>().map(|s| s.map(|s| f32::from(s) / 32768.0)).collect::<Result<_, _>>()?)
}

/// Peak per bin for drawing a waveform.
pub fn peaks(audio: &[f32], bins: usize) -> Vec<f32> {
    let size = audio.len().div_ceil(bins.max(1)).max(1);
    audio.chunks(size).map(|c| c.iter().fold(0f32, |p, s| p.max(s.abs()))).collect()
}

pub fn ai_note() -> &'static str {
    AI_NOTE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u64, amp: f32) -> Vec<f32> {
        (0..samples(ms)).map(|i| (i as f32 * 0.05).sin() * amp).collect()
    }

    #[test]
    fn different_levels_end_up_alike_without_clipping() {
        let (mut quiet, mut loud) = (tone(1000, 0.02), tone(1000, 0.9));
        normalize(&mut quiet);
        normalize(&mut loud);
        assert!((db(rms(&quiet)) - db(rms(&loud))).abs() < 0.5);
        assert!(quiet.iter().all(|s| s.abs() <= PEAK_CEILING + 1e-3));
    }

    #[test]
    fn trims_to_the_kept_margin() {
        let audio = [silence(500), tone(1000, 0.5), silence(700)].concat();
        let ms = millis(trim(&audio, 50).len());
        assert!((1080..=1140).contains(&ms), "{ms}");
        assert_eq!(trim(&silence(300), 50).len(), samples(300));
    }

    #[test]
    fn wav_round_trips_with_the_ai_note() {
        let path = std::env::temp_dir().join(format!("chicken-wav-{}.wav", std::process::id()));
        write_wav(&path, &tone(200, 0.5)).unwrap();
        assert_eq!(read_wav(&path).unwrap().len(), samples(200));
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"ICMT"));
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize, bytes.len() - 8);
        fs::remove_file(path).unwrap();
    }
}

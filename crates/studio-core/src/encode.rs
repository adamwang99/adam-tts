//! MP3 and M4A through Windows Media Foundation, so no codec is bundled.

use std::path::Path;

use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compressed {
    Mp3,
    M4a,
}

#[cfg(not(windows))]
pub fn encode(_audio: &[f32], _path: &Path, _format: Compressed, _kbps: u32) -> Result<()> {
    anyhow::bail!("MP3 and M4A export needs Windows")
}

#[cfg(windows)]
pub fn encode(audio: &[f32], path: &Path, format: Compressed, kbps: u32) -> Result<()> {
    use anyhow::Context;
    std::fs::create_dir_all(path.parent().context("no output folder")?)?;
    // Media Foundation picks the container from the extension.
    let part = path.with_file_name(format!(
        "~{}",
        path.file_name().context("no file name")?.to_string_lossy()
    ));
    let written = media_foundation::write(audio, &part, format, kbps);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&part);
        return Err(error.context("encoding audio"));
    }
    if format == Compressed::Mp3 {
        let mut tagged = id3_comment(crate::audio::ai_note());
        tagged.extend(std::fs::read(&part)?);
        std::fs::write(&part, tagged)?;
    }
    std::fs::rename(&part, path)?;
    Ok(())
}

/// An ID3v2.3 tag holding one comment.
#[cfg_attr(not(windows), allow(dead_code))]
fn id3_comment(text: &str) -> Vec<u8> {
    let mut body = vec![0u8];
    body.extend(b"eng\0");
    body.extend(text.as_bytes());
    let mut frame = b"COMM".to_vec();
    frame.extend((body.len() as u32).to_be_bytes());
    frame.extend([0, 0]);
    frame.extend(body);
    let size = frame.len() as u32;
    let mut tag = b"ID3\x03\0\0".to_vec();
    tag.extend([(size >> 21) as u8 & 127, (size >> 14) as u8 & 127, (size >> 7) as u8 & 127, size as u8 & 127]);
    tag.extend(frame);
    tag
}

#[cfg(windows)]
mod media_foundation {
    use std::path::Path;

    use anyhow::{Context, Result};
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    use super::Compressed;
    use crate::SAMPLE_RATE;

    const BLOCK: usize = SAMPLE_RATE as usize;
    const TICKS: i64 = 10_000_000;

    struct Runtime {
        com: bool,
    }

    impl Runtime {
        fn start() -> Result<Self> {
            unsafe {
                // An already initialized thread keeps its mode and must not be uninitialized here.
                let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
                Ok(Self { com })
            }
        }
    }

    impl Drop for Runtime {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                if self.com {
                    CoUninitialize();
                }
            }
        }
    }

    fn output_type(format: Compressed, kbps: u32) -> Result<IMFMediaType> {
        let subtype = match format {
            Compressed::Mp3 => MFAudioFormat_MP3,
            Compressed::M4a => MFAudioFormat_AAC,
        };
        unsafe {
            let types = MFTranscodeGetAudioOutputAvailableTypes(&subtype, MFT_ENUM_FLAG_ALL.0 as u32, None)
                .context("this Windows has no encoder for the format")?;
            let mut best: Option<(u32, IMFMediaType)> = None;
            for i in 0..types.GetElementCount()? {
                let item: IMFMediaType = types.GetElement(i)?.cast()?;
                let value = |key| item.GetUINT32(key).unwrap_or(0);
                if value(&MF_MT_AUDIO_SAMPLES_PER_SECOND) != SAMPLE_RATE || value(&MF_MT_AUDIO_NUM_CHANNELS) != 1 {
                    continue;
                }
                let distance = value(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND).abs_diff(kbps * 125);
                if best.as_ref().is_none_or(|(d, _)| distance < *d) {
                    best = Some((distance, item));
                }
            }
            Ok(best.context("no 48 kHz mono encoder setting")?.1)
        }
    }

    fn input_type() -> Result<IMFMediaType> {
        unsafe {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
            kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
            kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
            kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * 2)?;
            Ok(kind)
        }
    }

    fn sample(block: &[f32], start: usize) -> Result<IMFSample> {
        let bytes: Vec<u8> =
            block.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(start as i64 * TICKS / i64::from(SAMPLE_RATE))?;
            sample.SetSampleDuration(block.len() as i64 * TICKS / i64::from(SAMPLE_RATE))?;
            Ok(sample)
        }
    }

    pub fn write(audio: &[f32], path: &Path, format: Compressed, kbps: u32) -> Result<()> {
        let _runtime = Runtime::start()?;
        unsafe {
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
            let stream = writer.AddStream(&output_type(format, kbps)?)?;
            writer.SetInputMediaType(stream, &input_type()?, None)?;
            writer.BeginWriting()?;
            for (i, block) in audio.chunks(BLOCK).enumerate() {
                writer.WriteSample(stream, &sample(block, i * BLOCK)?)?;
            }
            writer.Finalize()?;
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn encodes_playable_files_of_the_right_length() {
        let audio: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.03).sin() * 0.4).collect();
        for (format, extension) in [(Compressed::Mp3, "mp3"), (Compressed::M4a, "m4a")] {
            let path = std::env::temp_dir().join(format!("chicken-{}.{extension}", std::process::id()));
            encode(&audio, &path, format, 160).unwrap();
            let (decoded, rate) = vieneu_core::enroll::read_mono(&path).unwrap();
            let seconds = decoded.len() as f32 / rate as f32;
            assert!((seconds - 2.0).abs() < 0.15, "{extension}: {seconds}");
            std::fs::remove_file(path).unwrap();
        }
    }
}

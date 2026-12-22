//! "Suỵt" and "shh" as a breath. The voice models read the letters out, which
//! nobody does, so a recorded breath is played instead.
//!
//! The breaths are 48 kHz mono, 16 bit little endian, level with a whisper.
//! VoxCPM2 (Apache-2.0) made them without copying anyone's voice.

/// Silence between the breath and the words after it.
pub const GAP_MS: u64 = 300;

static FEMALE: [&[u8]; 2] =
    [include_bytes!("../assets/shush-female-short.pcm"), include_bytes!("../assets/shush-female-long.pcm")];
static MALE: [&[u8]; 2] =
    [include_bytes!("../assets/shush-male-short.pcm"), include_bytes!("../assets/shush-male-long.pcm")];

pub fn breath(female: bool, long: bool) -> Vec<f32> {
    let bytes = if female { FEMALE } else { MALE }[usize::from(long)];
    bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::millis;

    #[test]
    fn breaths_are_whole_and_quiet() {
        for female in [false, true] {
            let (short, long) = (breath(female, false), breath(female, true));
            assert!((450..=600).contains(&millis(short.len())) && (750..=900).contains(&millis(long.len())));
            for audio in [short, long] {
                let peak = audio.iter().fold(0f32, |p, s| p.max(s.abs()));
                assert!((0.2..0.7).contains(&peak), "{peak}");
                assert!(audio[0].abs() < 0.01 && audio[audio.len() - 1].abs() < 0.01);
            }
        }
    }
}

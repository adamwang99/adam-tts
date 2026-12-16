//! Kyutai Pocket TTS as a library. The modules come from the official Rust port
//! (https://github.com/kyutai-labs/pocket-tts, `rust/`, MIT) with the CLI, the
//! server and the Hugging Face client removed: every file is read from a local
//! folder that the caller fills, so this crate never touches the network.
#![allow(dead_code)]

mod audio;
mod config;
mod defaults;
mod download;
mod model;
mod rng;
mod text;
mod tokenizer;
mod weights;

use std::path::Path;
use std::sync::atomic::AtomicBool;

use anyhow::Result;

type Backend = xn::Unquantized<f32, xn::CpuDevice>;

/// The speaker state every generation starts from.
pub struct Voice(model::VoiceState<Backend>);

pub struct PocketTts(model::TtsModel<Backend>);

impl PocketTts {
    /// Load the English model from `root`, laid out as `<owner>/<repo>/<file>`.
    pub fn open(root: &Path, temperature: Option<f32>) -> Result<Self> {
        download::set_root(root);
        let (config, origin) = config::Config::load(None, None)?;
        let options = model::LoadOptions { temperature, ..Default::default() };
        Ok(Self(model::TtsModel::load(config, origin, &options)?))
    }

    pub fn sample_rate(&self) -> u32 {
        self.0.sample_rate() as u32
    }

    /// `source` is a built-in voice name, or an audio file when the cloning
    /// weights are installed.
    pub fn voice(&self, source: &str) -> Result<Voice> {
        Ok(Voice(self.0.get_state_for_audio_prompt(source, true)?))
    }

    /// Generate mono audio at [`Self::sample_rate`].
    pub fn speak(&self, voice: &Voice, text: &str, stop: &AtomicBool) -> Result<Vec<f32>> {
        let mut out = Vec::new();
        self.0.generate_audio_stream(
            &voice.0,
            text,
            defaults::MAX_TOKEN_PER_CHUNK,
            None,
            stop,
            &mut |pcm| {
                out.extend_from_slice(pcm);
                Ok(())
            },
        )?;
        Ok(out)
    }
}

/// Threads for tensor operations; the model is too small to gain from more than four.
pub fn set_threads(threads: usize) {
    xn::set_num_threads(threads.clamp(1, 4));
}

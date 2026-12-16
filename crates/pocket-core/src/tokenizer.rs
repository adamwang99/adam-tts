//! Port of `pocket_tts/modules/text_conditioner.py`, `tokenizer.json` files only.

use anyhow::{Context, Result, bail};
use std::sync::Arc;

pub struct Tokenizer(tokenizers::Tokenizer);

impl Tokenizer {
    pub fn load(n_bins: usize, tokenizer_path: &str, _kind: &str) -> Result<Self> {
        let local = crate::download::download_if_necessary(tokenizer_path)?;
        let tokenizer = tokenizers::Tokenizer::from_file(&local)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .with_context(|| format!("cannot load {}", local.display()))?;
        let vocab_size = tokenizer.get_vocab_size(true);
        if vocab_size != n_bins {
            bail!("tokenizer has vocab size={vocab_size} but nbins={n_bins} was specified")
        }
        Ok(Self(tokenizer))
    }

    pub fn encode(&self, text: &str) -> Result<Vec<u32>> {
        let encoding = self.0.encode(text, true).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(encoding.get_ids().to_vec())
    }

    pub fn decode(&self, ids: &[u32]) -> Result<String> {
        self.0.decode(ids, true).map_err(|e| anyhow::anyhow!("{e}"))
    }
}

/// The tokenizer as xn-ptts's flow LM holds it, shared with the text chunking.
pub struct SharedTokenizer(pub Arc<Tokenizer>);

impl ptts::Tokenizer for SharedTokenizer {
    fn encode(&self, text: &str) -> xn::Result<Vec<u32>> {
        self.0.encode(text).map_err(|e| xn::Error::msg(format!("{e:#}")))
    }

    fn decode(&self, tokens: &[u32]) -> xn::Result<String> {
        self.0.decode(tokens).map_err(|e| xn::Error::msg(format!("{e:#}")))
    }
}

//! Chicken TTS application core: text preparation, engine routing, rendering,
//! voice library and task history. It has no UI dependency, so the desktop app
//! and tests drive the same code.

pub mod assets;
pub mod audio;
pub mod avatar;
pub mod clone;
pub mod dictionary;
pub mod encode;
pub mod lang;
pub mod loudness;
pub mod markup;
pub mod paths;
pub mod render;
pub mod script;
pub mod shush;
pub mod srt;
pub mod store;
pub mod studio;
pub mod voices;

pub use vieneu_core::engine::{Precision, SAMPLE_RATE};

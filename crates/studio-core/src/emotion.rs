//! How a line is spoken.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emotion {
    Slow,
    Whisper,
    Happy,
    Excited,
    Angry,
    Tired,
    Breathless,
    Afraid,
}

//! Saved state: tasks, settings, the pronunciation dictionary and daily totals.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::loudness::Loudness;
use crate::paths::{write_atomic, Paths};
use crate::render::Tuning;
use crate::script::Emotion;
use crate::srt::Cue;
use crate::Precision;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Text,
    Script,
    Srt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Wav,
    Mp3,
    M4a,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskBlock {
    pub text: String,
    pub voice: String,
    #[serde(default)]
    pub voice_name: String,
    pub speed: f32,
    /// Who speaks, in a script.
    #[serde(default)]
    pub speaker: String,
    #[serde(default)]
    pub emotion: Option<Emotion>,
    /// Silence after the block; ignored for subtitles.
    #[serde(default)]
    pub pause_ms: u64,
    #[serde(default)]
    pub start_ms: Option<u64>,
    #[serde(default)]
    pub end_ms: Option<u64>,
    #[serde(default)]
    pub done: bool,
    /// Bumped on every render, so players do not replay a cached file.
    #[serde(default)]
    pub take: u32,
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub cues: Vec<Cue>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub kind: TaskKind,
    pub status: Status,
    pub created_at: u64,
    #[serde(default)]
    pub finished_at: u64,
    pub blocks: Vec<TaskBlock>,
    pub tuning: Tuning,
    #[serde(default)]
    pub english_voice: Option<String>,
    pub format: Format,
    pub subtitles: bool,
    pub chars: usize,
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub render_seconds: f32,
    #[serde(default)]
    pub output: Option<PathBuf>,
    #[serde(default)]
    pub error: Option<String>,
    /// Subtitles that could not fit their time slot.
    #[serde(default)]
    pub late_cues: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrecisionChoice {
    #[default]
    Auto,
    Int8,
    Fp32,
}

impl PrecisionChoice {
    pub fn resolve(self) -> Precision {
        match self {
            Self::Auto => Precision::detect(),
            Self::Int8 => Precision::Int8,
            Self::Fp32 => Precision::Fp32,
        }
    }
}

/// A person in scripts, remembered with their voice.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub name: String,
    pub voice: String,
    pub speed: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub output_dir: Option<PathBuf>,
    pub workers: usize,
    pub threads: usize,
    pub precision: PrecisionChoice,
    pub format: Format,
    pub kbps: u32,
    pub loudness: Loudness,
    pub subtitles: bool,
    /// Fastest rate a subtitle may be sped up to so it fits its slot.
    pub max_fit: f32,
    pub last_voice: String,
    pub favorites: Vec<String>,
    pub tuning: Tuning,
    pub speed: f32,
    pub accepted_terms: bool,
    pub cast: Vec<Character>,
}

impl Default for Settings {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(4, usize::from);
        let workers = (cores / 8).clamp(1, 4);
        Self {
            output_dir: None,
            workers,
            threads: (cores / 2 / workers).clamp(1, 6),
            precision: PrecisionChoice::Auto,
            format: Format::Mp3,
            kbps: 192,
            loudness: Loudness::default(),
            subtitles: true,
            max_fit: 1.4,
            last_voice: String::new(),
            favorites: Vec::new(),
            tuning: Tuning::default(),
            speed: 1.0,
            accepted_terms: false,
            cast: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub seconds: f32,
    pub chars: usize,
    pub files: usize,
    pub render_seconds: f32,
}

/// Totals by local date (`YYYY-MM-DD`). Kept apart from tasks, so deleting a
/// task does not erase it from the dashboard.
pub type Days = BTreeMap<String, Day>;

pub fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis() as u64
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn load<T: serde::de::DeserializeOwned + Default>(paths: &Paths, name: &str) -> T {
    let path = paths.root.join(name);
    let Ok(bytes) = std::fs::read(&path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        // Keep the unreadable file for inspection instead of overwriting it.
        let _ = std::fs::rename(&path, path.with_extension("damaged"));
        T::default()
    })
}

pub fn save<T: Serialize>(paths: &Paths, name: &str, value: &T) -> anyhow::Result<()> {
    write_atomic(&paths.root.join(name), &serde_json::to_vec_pretty(value)?)
}

pub fn load_tasks(paths: &Paths) -> Vec<Task> {
    let Ok(entries) = std::fs::read_dir(paths.tasks()) else { return Vec::new() };
    let mut tasks: Vec<Task> = entries
        .flatten()
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path().join("task.json")).ok()?).ok())
        .collect();
    for task in &mut tasks {
        // The app closed in the middle of these; finished blocks are kept.
        if matches!(task.status, Status::Queued | Status::Running) {
            task.status = Status::Cancelled;
        }
    }
    tasks.sort_by_key(|t| std::cmp::Reverse(t.created_at));
    tasks
}

pub fn save_task(paths: &Paths, task: &Task) -> anyhow::Result<()> {
    write_atomic(&paths.tasks().join(&task.id).join("task.json"), &serde_json::to_vec(task)?)
}

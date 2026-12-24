//! Saved state: tasks, settings, the pronunciation dictionary and daily totals.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::emotion::Emotion;
use crate::loudness::Loudness;
use crate::paths::{write_atomic, Paths};
use crate::render::Tuning;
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
    /// What was read before the block was read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Take>,
}

/// One reading of a block, kept so the user can go back to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub text: String,
    pub voice: String,
    pub voice_name: String,
    pub speed: f32,
    pub emotion: Option<Emotion>,
    pub seconds: f32,
    pub cues: Vec<Cue>,
}

impl TaskBlock {
    pub fn reading(&self) -> Take {
        Take {
            text: self.text.clone(),
            voice: self.voice.clone(),
            voice_name: self.voice_name.clone(),
            speed: self.speed,
            emotion: self.emotion,
            seconds: self.seconds,
            cues: self.cues.clone(),
        }
    }

    pub fn use_reading(&mut self, take: Take) {
        (self.text, self.voice, self.voice_name) = (take.text, take.voice, take.voice_name);
        (self.speed, self.emotion) = (take.speed, take.emotion);
        (self.seconds, self.cues) = (take.seconds, take.cues);
    }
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

impl Task {
    pub fn is_active(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Running)
    }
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
    /// Look for a new version from time to time.
    pub check_updates: bool,
    /// Hold off sleep while something is being read.
    pub keep_awake: bool,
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
            check_updates: true,
            keep_awake: true,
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
        if task.is_active() {
            task.status = Status::Cancelled;
        }
    }
    tasks.sort_by_key(|t| std::cmp::Reverse(t.created_at));
    tasks
}

/// The last copy made by `keep_copy`.
pub const BEFORE_UPDATE: &str = "before-update";

/// Copy what cannot be downloaded or made again, except the audio: settings,
/// dictionary, cloned voices and the texts of the tasks. An update does not
/// touch the data; this is for a new version that reads it wrongly.
pub fn keep_copy(paths: &Paths) -> anyhow::Result<()> {
    let is_json = |p: &Path| p.extension().is_some_and(|e| e == "json");
    let part = paths.root.join(format!("{BEFORE_UPDATE}.part"));
    let _ = fs::remove_dir_all(&part);
    fs::create_dir_all(part.join("voices"))?;
    for entry in fs::read_dir(&paths.root)?.flatten().filter(|e| is_json(&e.path())) {
        fs::copy(entry.path(), part.join(entry.file_name()))?;
    }
    for entry in fs::read_dir(paths.voices()).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
        fs::copy(entry.path(), part.join("voices").join(entry.file_name()))?;
    }
    for entry in fs::read_dir(paths.tasks()).into_iter().flatten().flatten() {
        let task = entry.path().join("task.json");
        if task.is_file() {
            let folder = part.join("tasks").join(entry.file_name());
            fs::create_dir_all(&folder)?;
            fs::copy(task, folder.join("task.json"))?;
        }
    }
    let kept = paths.root.join(BEFORE_UPDATE);
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    fs::rename(part, kept)?;
    Ok(())
}

pub fn save_task(paths: &Paths, task: &Task) -> anyhow::Result<()> {
    write_atomic(&paths.tasks().join(&task.id).join("task.json"), &serde_json::to_vec(task)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_before_an_update_holds_what_cannot_be_made_again() {
        let paths = Paths { root: std::env::temp_dir().join(format!("chicken-copy-{}", std::process::id())) };
        let put = |name: &str, text: &str| write_atomic(&paths.root.join(name), text.as_bytes()).unwrap();
        let kept = |name: &str| fs::read_to_string(paths.root.join(BEFORE_UPDATE).join(name)).ok();
        for name in ["settings.json", "voices/a.json", "voices/a.wav", "tasks/t1/task.json", "tasks/t1/block-0.wav", "models/m.bin"] {
            put(name, "old");
        }
        keep_copy(&paths).unwrap();
        put("settings.json", "new");
        fs::remove_file(paths.root.join("voices/a.wav")).unwrap();
        for name in ["settings.json", "voices/a.json", "voices/a.wav", "tasks/t1/task.json"] {
            assert_eq!(kept(name).as_deref(), Some("old"), "{name}");
        }
        // Audio and models are large and can be made or downloaded again.
        assert_eq!((kept("tasks/t1/block-0.wav"), kept("models/m.bin")), (None, None));

        keep_copy(&paths).unwrap();
        assert_eq!((kept("settings.json").as_deref(), kept("voices/a.wav")), (Some("new"), None));
        assert!(!paths.root.join("before-update.part").exists());
        fs::remove_dir_all(&paths.root).unwrap();
    }
}

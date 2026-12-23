//! Where the app keeps its data. A `portable.txt` next to the executable keeps
//! everything in a sibling `data` folder, as Chicken TTS 2.x did.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn locate() -> Self {
        if let Some(dir) = std::env::var_os("CHICKEN_TTS_DATA") {
            return Self { root: dir.into() };
        }
        if let Some(dir) = portable_folder() {
            return Self { root: dir.join("data") };
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_DATA_HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self { root: base.join("ChickenTTS") }
    }

    /// Whether this copy runs from its own folder, without an installer.
    pub fn is_portable() -> bool {
        portable_folder().is_some()
    }

    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }
    pub fn voices(&self) -> PathBuf {
        self.root.join("voices")
    }
    pub fn auditions(&self) -> PathBuf {
        self.root.join("auditions")
    }
    pub fn tasks(&self) -> PathBuf {
        self.root.join("tasks")
    }
    pub fn recordings(&self) -> PathBuf {
        self.root.join("recordings")
    }
    pub fn default_output(&self) -> PathBuf {
        self.root.join("output")
    }
}

fn portable_folder() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    folder.join("portable.txt").is_file().then_some(folder)
}

/// Write through a sibling temporary file, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent")?;
    std::fs::create_dir_all(parent)?;
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, path).with_context(|| format!("writing {}", path.display()))
}

//! What the free edition may do. The limits are enforced here, in the core;
//! the UI only explains them. Refusals start with `PRO_`, which the UI turns
//! into an offer of the Pro edition.

use anyhow::{bail, Result};

use crate::store::{Task, TaskBlock, TaskKind};

/// Whether this build is the Pro edition.
pub const PRO: bool = false;

/// The longest file the free edition makes.
pub const FREE_SECONDS: f32 = 30.0 * 60.0;
/// Cloned voices the free edition makes. Voices made earlier stay usable.
pub const FREE_CLONES: usize = 1;

/// A file of exactly thirty minutes may end with a little silence.
const GRACE_SECONDS: f32 = 5.0;
/// Faster than any voice reads. Text longer than this allows is refused
/// before any time is spent on it; the rest is measured while reading.
const FASTEST_CHARS_PER_SECOND: f32 = 25.0;

/// Refuse a request the free edition cannot finish.
pub fn check_request(kind: TaskKind, files: &[Vec<TaskBlock>]) -> Result<()> {
    if kind == TaskKind::Script {
        bail!("PRO_SCRIPT");
    }
    if files.len() > 1 {
        bail!("PRO_BATCH");
    }
    let blocks = files.iter().flatten();
    let shortest = match kind {
        TaskKind::Srt => blocks.filter_map(|b| b.end_ms).max().unwrap_or(0) as f32 / 1000.0,
        _ => blocks.map(|b| b.text.chars().count() as f32 / FASTEST_CHARS_PER_SECOND / b.speed.clamp(0.5, 2.0)).sum(),
    };
    check_length(shortest)
}

pub fn check_length(seconds: f32) -> Result<()> {
    if seconds > FREE_SECONDS + GRACE_SECONDS {
        bail!("PRO_LENGTH");
    }
    Ok(())
}

pub fn check_clones(existing: usize) -> Result<()> {
    if existing >= FREE_CLONES {
        bail!("PRO_CLONE");
    }
    Ok(())
}

/// The length of what has been read so far. Subtitles wait for their own
/// time, so only the joined file tells their length.
pub fn read_so_far(task: &Task) -> f32 {
    if task.kind == TaskKind::Srt {
        return 0.0;
    }
    task.blocks.iter().filter(|b| b.done).map(|b| b.seconds).sum()
}

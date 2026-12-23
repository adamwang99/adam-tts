//! Data of an earlier copy that ended up somewhere else, found and brought home.
//!
//! An installer started from inside a packaged app (Claude, an app from the
//! Microsoft Store and the like) runs in that app's private view of the disk,
//! so Windows keeps all it writes under `Packages\<app>\LocalCache`, out of
//! sight of the app started normally. A portable copy keeps its data beside
//! itself. Both kinds are looked for here.
//!
//! Restoring copies and only adds: what this copy has is never replaced.
//! Removing takes the old data folder alone, never a program or exported audio,
//! and sends it to the Recycle Bin.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::merge::{self, Small, Summary};
use crate::paths::Paths;
use crate::store::{load, load_tasks, save, save_task, Settings};
use crate::studio::Studio;
use crate::voices::Voices;

/// Name under which the data folder of an installed copy lives.
const DATA: &str = "ChickenTTS";
/// A random mark in this copy's data folder, to know it when seen elsewhere.
const MARK: &str = "home.id";
/// Old data the user chose to keep where it is.
const MEMORY: &str = "old-data.json";
/// The small files merged, not copied.
const SMALL: [&str; 4] = ["settings.json", "dictionary.json", "avatars.json", "stats.json"];
/// Folders a portable copy is not kept in.
const SKIP: [&str; 9] = [
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "node_modules",
    ".git",
];
/// Enough for the usual places, short enough to stay quick on a slow disk.
const MAX_FOLDERS: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// In the private view of a packaged app.
    Packaged,
    /// Beside a portable copy.
    Portable,
    /// A folder the user pointed to.
    Chosen,
}

/// Old data and what it holds.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub path: PathBuf,
    pub place: Place,
    /// The packaged app holding it, such as "Claude", or the portable folder.
    pub owner: String,
    pub projects: usize,
    pub voices: usize,
    pub favorites: usize,
    pub models: bool,
    pub bytes: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Memory {
    kept: BTreeSet<PathBuf>,
}

/// Where to look: the folder with the packages of this user, and the folders
/// a portable copy is usually unpacked in.
pub struct Places {
    pub packages: Option<PathBuf>,
    pub folders: Vec<PathBuf>,
}

impl Places {
    pub fn of_this_computer() -> Self {
        // A data folder set by hand, as tests do, is not second-guessed; they
        // may point at a packages folder of their own.
        if std::env::var_os("CHICKEN_TTS_DATA").is_some() {
            return Self { packages: std::env::var_os("CHICKEN_TTS_PACKAGES").map(PathBuf::from), folders: Vec::new() };
        }
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let mut folders: Vec<PathBuf> = ["Desktop", "Downloads", "Documents", "OneDrive\\Desktop", "OneDrive\\Documents"]
            .iter()
            .filter_map(|name| home.as_ref().map(|h| h.join(name)))
            .collect();
        folders.extend((b'C'..=b'Z').map(|d| PathBuf::from(format!("{}:\\", d as char))).filter(|p| p.is_dir()));
        Self { packages: std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Packages")), folders }
    }
}

fn same(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
        _ => false,
    }
}

/// The mark of this copy, made on first use.
fn mark(paths: &Paths) -> Result<String> {
    let path = paths.root.join(MARK);
    if let Ok(text) = fs::read_to_string(&path) {
        if text.trim().len() >= 16 {
            return Ok(text.trim().to_string());
        }
    }
    // Unique, not secret: the time, the process and the place say enough.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seed = format!("{nanos}/{}/{}", std::process::id(), paths.root.display());
    let text: String = Sha256::digest(seed.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect();
    fs::create_dir_all(&paths.root)?;
    fs::write(&path, &text)?;
    Ok(text)
}

/// Whether `folder` is this copy's own data, seen directly or, when this copy
/// itself runs inside a packaged app, through that app's private view.
fn is_own(paths: &Paths, folder: &Path) -> bool {
    if same(&paths.root, folder) {
        return true;
    }
    let Ok(mine) = mark(paths) else { return true };
    fs::read_to_string(folder.join(MARK)).is_ok_and(|t| t.trim() == mine)
}

fn size(folder: &Path) -> u64 {
    files(folder).iter().map(|(_, bytes)| bytes).sum()
}

/// Every file below `folder` with its size, links left alone.
fn files(folder: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(relative) = stack.pop() {
        let Ok(entries) = fs::read_dir(folder.join(&relative)) else { continue };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
            let name = relative.join(entry.file_name());
            if meta.is_dir() {
                stack.push(name);
            } else if meta.is_file() {
                out.push((name, meta.len()));
            }
        }
    }
    out
}

/// What a data folder holds, or nothing when it holds nothing of the user's.
fn describe(folder: &Path, place: Place, owner: String) -> Option<Found> {
    if !folder.is_dir() {
        return None;
    }
    let paths = Paths { root: folder.to_path_buf() };
    let settings: Settings = load(&paths, "settings.json");
    let projects = load_tasks(&paths).len();
    let voices = Voices::new(paths.voices()).files().len();
    let models = fs::read_dir(paths.models()).is_ok_and(|mut d| d.next().is_some());
    if projects == 0 && voices == 0 && settings.favorites.is_empty() && !models {
        return None;
    }
    let favorites = settings.favorites.len();
    Some(Found { path: folder.to_path_buf(), place, owner, projects, voices, favorites, models, bytes: size(folder) })
}

/// Folders below `base`, `base` itself included, at most two levels down.
fn near(base: &Path, budget: &mut usize, out: &mut Vec<PathBuf>) {
    let mut level = vec![base.to_path_buf()];
    for depth in 0..=2 {
        let mut next = Vec::new();
        for folder in level {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            out.push(folder.clone());
            if depth == 2 {
                continue;
            }
            let Ok(entries) = fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let is_dir = fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir());
                if is_dir && !SKIP.contains(&name.as_str()) {
                    next.push(entry.path());
                }
            }
        }
        level = next;
    }
}

/// Data folders that may hold old data, with where they are and whose.
fn candidates(places: &Places) -> Vec<(PathBuf, Place, String)> {
    let mut out = Vec::new();
    if let Some(Ok(entries)) = places.packages.as_ref().map(fs::read_dir) {
        for entry in entries.flatten() {
            let folder = entry.path().join("LocalCache").join("Local").join(DATA);
            if folder.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let owner = name.split('_').next().unwrap_or(&name).to_string();
                out.push((folder, Place::Packaged, owner));
            }
        }
    }
    let mut budget = MAX_FOLDERS;
    let mut folders = Vec::new();
    for base in &places.folders {
        near(base, &mut budget, &mut folders);
    }
    for folder in folders {
        if folder.join("portable.txt").is_file() && folder.join("data").is_dir() {
            out.push((folder.join("data"), Place::Portable, folder.display().to_string()));
        }
    }
    out
}

fn memory(paths: &Paths) -> Memory {
    load(paths, MEMORY)
}

/// Old data worth asking about, the kept left out.
pub fn find(paths: &Paths, places: &Places) -> Vec<Found> {
    let kept = memory(paths).kept;
    let mut found: Vec<Found> = Vec::new();
    for (folder, place, owner) in candidates(places) {
        if kept.contains(&folder) || is_own(paths, &folder) || found.iter().any(|f| same(&f.path, &folder)) {
            continue;
        }
        found.extend(describe(&folder, place, owner));
    }
    found
}

/// A folder the user pointed to: the data folder itself, a portable copy, or
/// a folder holding either.
pub fn inspect(paths: &Paths, folder: &Path) -> Result<Found> {
    let tries = [
        folder.to_path_buf(),
        folder.join("data"),
        folder.join(DATA),
        folder.join("LocalCache").join("Local").join(DATA),
    ];
    for path in tries {
        if path.is_dir() && is_own(paths, &path) {
            bail!("THIS_IS_CURRENT_DATA");
        }
        if let Some(found) = describe(&path, Place::Chosen, folder.display().to_string()) {
            return Ok(found);
        }
    }
    bail!("NO_OLD_DATA")
}

/// Check a folder named from outside before it is read or removed.
fn checked(paths: &Paths, folder: &Path) -> Result<Found> {
    if !folder.is_absolute() {
        bail!("NO_OLD_DATA");
    }
    if is_own(paths, folder) || paths.root.starts_with(folder) {
        bail!("THIS_IS_CURRENT_DATA");
    }
    describe(folder, Place::Chosen, String::new()).context("NO_OLD_DATA")
}

/// The same place in this copy's folder, for a path inside the old one.
fn moved(old: &Path, new: &Path, path: &Path) -> Option<PathBuf> {
    path.strip_prefix(old).ok().map(|rest| new.join(rest))
}

/// Whether a file of the old folder is copied as it is.
fn is_plain_file(relative: &Path) -> bool {
    let parts: Vec<String> = relative.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
    let top = parts[0].as_str();
    let name = parts[parts.len() - 1].as_str();
    let is_task = parts.len() == 3 && top == "tasks" && name == "task.json";
    let skipped = [MARK, MEMORY, "license.json", "before-import", "import.part", "export.part"].contains(&top);
    !(parts.len() == 1 && SMALL.contains(&top)) && !is_task && !skipped && !name.ends_with(".part")
}

/// Copy the old data into this copy. `progress` hears bytes done and in all.
pub fn restore(studio: &Studio, folder: &Path, mut progress: impl FnMut(u64, u64)) -> Result<Summary> {
    checked(&studio.paths, folder)?;
    studio.change_files(|paths| copy_in(paths, folder, &mut progress))
}

fn copy_in(paths: &Paths, folder: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<Summary> {
    merge::keep_before(paths)?;
    let unused = merge::is_unused(paths);
    let mut todo: Vec<(PathBuf, u64)> = files(folder)
        .into_iter()
        .filter(|(relative, _)| is_plain_file(relative) && !paths.root.join(relative).exists())
        .collect();
    // Descriptions last: a voice appears once its sample is there.
    todo.sort_by_key(|(relative, _)| relative.extension().is_some_and(|e| e == "json"));
    let total: u64 = todo.iter().map(|(_, bytes)| bytes).sum();
    let mut done = 0;
    let mut summary = Summary::default();
    progress(0, total);
    for (relative, bytes) in &todo {
        let target = paths.root.join(relative);
        fs::create_dir_all(target.parent().context("no parent")?)?;
        let part = PathBuf::from(format!("{}.part", target.display()));
        fs::copy(folder.join(relative), &part).with_context(|| format!("copying {}", relative.display()))?;
        fs::rename(&part, &target)?;
        let is_voice = relative.starts_with("voices") && relative.extension().is_some_and(|e| e == "json");
        summary.voices += usize::from(is_voice);
        done += bytes;
        progress(done, total);
    }

    let old = Paths { root: folder.to_path_buf() };
    for mut task in load_tasks(&old) {
        if paths.tasks().join(&task.id).join("task.json").exists() {
            continue;
        }
        task.output = task.output.map(|p| moved(folder, &paths.root, &p).unwrap_or(p));
        save_task(paths, &task)?;
        summary.projects += 1;
    }

    let settings: Settings = load(&old, "settings.json");
    let (output_dir, accepted) = (settings.output_dir.clone(), settings.accepted_terms);
    let small = Small {
        settings,
        dictionary: load(&old, "dictionary.json"),
        avatars: load(&old, "avatars.json"),
        days: load(&old, "stats.json"),
    };
    merge::merge_small(paths, small, unused, &mut summary)?;
    if unused {
        // Same computer, same person: the folder and the consent still hold.
        let mut settings: Settings = load(paths, "settings.json");
        settings.accepted_terms |= accepted;
        let output_dir = output_dir.map(|p| moved(folder, &paths.root, &p).unwrap_or(p));
        if settings.output_dir.is_none() {
            settings.output_dir = output_dir.filter(|p| p.is_dir());
        }
        save(paths, "settings.json", &settings)?;
    }
    Ok(summary)
}

/// Stop asking about this folder.
pub fn keep(paths: &Paths, folder: &Path) -> Result<()> {
    let mut memory = memory(paths);
    memory.kept.insert(folder.to_path_buf());
    save(paths, MEMORY, &memory)
}

/// Send the old data folder to the Recycle Bin, after checking it is one.
pub fn remove(paths: &Paths, folder: &Path) -> Result<()> {
    checked(paths, folder)?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if name != DATA.to_lowercase() && name != "data" {
        bail!("NO_OLD_DATA");
    }
    if std::env::current_exe().is_ok_and(|exe| exe.starts_with(folder)) {
        bail!("THIS_IS_CURRENT_DATA");
    }
    recycle(folder)?;
    let mut memory = memory(paths);
    memory.kept.remove(folder);
    save(paths, MEMORY, &memory)
}

#[cfg(windows)]
fn recycle(folder: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
    };

    // A list ended by two zeros; the shell wants no `\\?\` form.
    let from: Vec<u16> = folder.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        // Without room in the Recycle Bin Windows asks before deleting for good.
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_WANTNUKEWARNING.0) as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut operation) };
    if operation.fAnyOperationsAborted.as_bool() {
        bail!("REMOVE_CANCELLED");
    }
    if code != 0 || folder.exists() {
        bail!("REMOVE_FAILED");
    }
    Ok(())
}

#[cfg(not(windows))]
fn recycle(_folder: &Path) -> Result<()> {
    bail!("REMOVE_FAILED")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::tests::{clone, full, project, studio};
    use crate::store::Status;

    fn place(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("adam-recover-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// Old data as a copy started from inside a packaged app leaves it.
    fn packaged(base: &Path, app: &str, fill: impl FnOnce(&Paths)) -> PathBuf {
        let root = base.join(format!("{app}_pzs8sxrjxfjjc")).join("LocalCache").join("Local").join(DATA);
        fill(&Paths { root: root.clone() });
        root
    }

    #[test]
    fn old_data_is_found_in_packaged_and_portable_places() {
        let base = place("find");
        let packages = base.join("Packages");
        let old = packaged(&packages, "Claude", full);
        packaged(&packages, "Empty", |p| fs::create_dir_all(p.tasks()).unwrap());
        let portable = base.join("Desktop").join("Chicken TTS 2");
        clone(&Paths { root: portable.join("data") }, "Giọng cũ", 0xccc);
        fs::write(portable.join("portable.txt"), "").unwrap();
        let deep = base.join("Desktop").join("a").join("b").join("c");
        clone(&Paths { root: deep.join("data") }, "Quá sâu", 0xddd);
        fs::write(deep.join("portable.txt"), "").unwrap();

        let me = studio("finder", false, |_| {});
        let places = Places { packages: Some(packages.clone()), folders: vec![base.join("Desktop")] };
        let found = find(&me.paths, &places);
        assert_eq!(found.len(), 2, "{found:?}");
        let claude = found.iter().find(|f| f.place == Place::Packaged).unwrap();
        assert_eq!((claude.owner.as_str(), claude.projects, claude.voices, claude.favorites), ("Claude", 1, 1, 2));
        assert!(claude.bytes > 0 && claude.path == old);
        let near = found.iter().find(|f| f.place == Place::Portable).unwrap();
        assert_eq!((near.voices, near.path.clone()), (1, portable.join("data")));

        keep(&me.paths, &old).unwrap();
        assert_eq!(find(&me.paths, &places).len(), 1, "a kept folder is not asked about again");
    }

    #[test]
    fn this_copys_own_data_is_never_offered() {
        let base = place("own");
        let me = studio("own", false, full);
        let mine = mark(&me.paths).unwrap();
        // Seen through the private view of a packaged app this copy runs in.
        let seen = packaged(&base, "Claude", full);
        fs::write(seen.join(MARK), &mine).unwrap();
        let places = Places { packages: Some(base.clone()), folders: vec![] };
        assert!(find(&me.paths, &places).is_empty());
        for folder in [&seen, &me.paths.root] {
            assert_eq!(remove(&me.paths, folder).unwrap_err().to_string(), "THIS_IS_CURRENT_DATA");
            assert_eq!(restore(&me, folder, |_, _| {}).unwrap_err().to_string(), "THIS_IS_CURRENT_DATA");
            assert!(folder.join("tasks").is_dir());
        }
        assert_eq!(remove(&me.paths, me.paths.root.parent().unwrap()).unwrap_err().to_string(), "THIS_IS_CURRENT_DATA");
    }

    #[test]
    fn a_pointed_folder_is_read_in_its_usual_shapes() {
        let base = place("point");
        let me = studio("point", false, |_| {});
        let old = packaged(&base, "Claude", full);
        let app = old.parent().unwrap().parent().unwrap().parent().unwrap();
        for given in [old.clone(), old.parent().unwrap().to_path_buf(), app.to_path_buf()] {
            assert_eq!(inspect(&me.paths, &given).unwrap().path, old, "{}", given.display());
        }
        assert_eq!(inspect(&me.paths, &base).unwrap_err().to_string(), "NO_OLD_DATA");
        assert_eq!(inspect(&me.paths, &me.paths.root).unwrap_err().to_string(), "THIS_IS_CURRENT_DATA");
        assert_eq!(remove(&me.paths, &base).unwrap_err().to_string(), "NO_OLD_DATA");
    }

    #[test]
    fn restoring_brings_everything_home() {
        let base = place("home");
        let old = packaged(&base, "Claude", |paths| {
            full(paths);
            fs::create_dir_all(paths.models().join("vieneu")).unwrap();
            fs::write(paths.models().join("vieneu").join("model.onnx"), vec![1; 5000]).unwrap();
            fs::write(paths.root.join("half.part"), b"x").unwrap();
        });
        let me = studio("home", false, |_| {});
        let mut heard = Vec::new();
        let summary = restore(&me, &old, |done, total| heard.push((done, total))).unwrap();
        assert_eq!(summary, Summary { projects: 1, voices: 1, favorites: 2, words: 2 });
        assert_eq!(heard.last().map(|&(d, t)| d == t && t > 5000), Some(true));

        let task = me.task("b1").unwrap();
        let output = task.output.unwrap();
        assert!(task.status == Status::Done && output.starts_with(&me.paths.root), "{}", output.display());
        assert_eq!(fs::read(&output).unwrap(), "Tập 1".as_bytes());
        assert!(me.block_path("b1", 0).exists() && me.voices().sample("clone:aaa").unwrap().exists());
        assert!(me.paths.models().join("vieneu").join("model.onnx").exists());
        assert!(!me.paths.root.join("half.part").exists());
        let settings = me.settings();
        assert_eq!((settings.kbps, settings.cast.len()), (320, 1));
        assert_eq!(settings.output_dir, Some(me.paths.default_output()), "the folder follows the data");
        assert!(old.join("tasks").join("b1").join("task.json").exists(), "the old data stays until removed");

        assert_eq!(restore(&me, &old, |_, _| {}).unwrap(), Summary::default(), "a second restore adds nothing");
    }

    #[test]
    fn restoring_never_replaces_what_is_there() {
        let base = place("keep");
        let old = packaged(&base, "Claude", full);
        let me = studio("keep", false, |paths| {
            project(paths, "b1", "Của tôi");
            save(paths, "settings.json", &Settings { kbps: 128, favorites: vec!["en:alba".into()], ..Settings::default() }).unwrap();
        });
        let summary = restore(&me, &old, |_, _| {}).unwrap();
        assert_eq!((summary.projects, summary.voices, summary.favorites), (0, 1, 2));
        assert_eq!(me.task("b1").unwrap().title, "Của tôi");
        assert_eq!((me.settings().kbps, me.settings().favorites.len(), me.settings().output_dir), (128, 3, None));
    }
}

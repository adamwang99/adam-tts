//! Adding another copy's data to this one, shared by the import of a file and
//! the restore of old data found on this computer. What is here stays.

use std::collections::BTreeMap;
use std::fs;

use anyhow::Result;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::avatar::Avatars;
use crate::dictionary::Entry;
use crate::paths::Paths;
use crate::store::{load, load_tasks, now_ms, save, Days, Settings};
use crate::voices::Voices;

/// The small files an import changes; everything else it only adds.
const CHANGED: [&str; 4] = ["settings.json", "dictionary.json", "avatars.json", "stats.json"];

/// What went into a file, or what an import added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub projects: usize,
    pub voices: usize,
    pub favorites: usize,
    pub words: usize,
}

/// Keep the small files an import or a restore changes, in case it surprises.
pub(crate) fn keep_before(paths: &Paths) -> Result<()> {
    let before = paths.root.join("before-import").join(format!("{:x}", now_ms()));
    fs::create_dir_all(&before)?;
    for name in CHANGED {
        let path = paths.root.join(name);
        if path.is_file() {
            fs::copy(&path, before.join(name))?;
        }
    }
    Ok(())
}

/// Whether this copy holds nothing of the user's yet.
pub(crate) fn is_unused(paths: &Paths) -> bool {
    let settings: Settings = load(paths, "settings.json");
    settings.favorites.is_empty() && Voices::new(paths.voices()).files().is_empty() && load_tasks(paths).is_empty()
}

/// The small files of another copy, read before anything changes.
pub(crate) struct Small {
    pub settings: Settings,
    pub dictionary: Vec<Entry>,
    pub avatars: Avatars,
    pub days: Days,
}

/// Add favourites, characters, dictionary words, pictures and statistics. A
/// copy still unused also takes over the habits, but not what belongs to the
/// computer.
pub(crate) fn merge_small(paths: &Paths, new: Small, unused: bool, summary: &mut Summary) -> Result<()> {
    let mut settings: Settings = load(paths, "settings.json");
    for favorite in new.settings.favorites {
        if !settings.favorites.contains(&favorite) {
            settings.favorites.push(favorite);
            summary.favorites += 1;
        }
    }
    for person in new.settings.cast {
        if !settings.cast.iter().any(|c| c.name == person.name) {
            settings.cast.push(person);
        }
    }
    if unused {
        settings = Settings {
            format: new.settings.format,
            kbps: new.settings.kbps,
            subtitles: new.settings.subtitles,
            max_fit: new.settings.max_fit,
            last_voice: new.settings.last_voice,
            tuning: new.settings.tuning,
            speed: new.settings.speed,
            ..settings
        };
    }
    save(paths, "settings.json", &settings)?;

    let mut dictionary: Vec<Entry> = load(paths, "dictionary.json");
    for entry in new.dictionary {
        if !dictionary.iter().any(|e| e.from == entry.from) {
            dictionary.push(entry);
            summary.words += 1;
        }
    }
    save(paths, "dictionary.json", &dictionary)?;
    add_missing(paths, "avatars.json", new.avatars)?;
    add_missing(paths, "stats.json", new.days)
}

fn add_missing<T: Serialize + DeserializeOwned>(paths: &Paths, name: &str, new: BTreeMap<String, T>) -> Result<()> {
    let mut all: BTreeMap<String, T> = load(paths, name);
    for (key, value) in new {
        all.entry(key).or_insert(value);
    }
    save(paths, name, &all)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::sync::Arc;

    use vieneu_core::voice::Voice;

    use crate::avatar::Avatars;
    use crate::dictionary::Entry;
    use crate::paths::{write_atomic, Paths};
    use crate::store::{save, save_task, Character, Days, Settings, Task};
    use crate::studio::Studio;
    use crate::voices::{Consent, NewClone, Voices};

    pub(crate) fn studio(tag: &str, pro: bool, prepare: impl FnOnce(&Paths)) -> Arc<Studio> {
        let root = std::env::temp_dir().join(format!("chicken-backup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = Paths { root };
        prepare(&paths);
        Studio::start_as(pro, paths, |_| {}).unwrap()
    }

    pub(crate) fn clone(paths: &Paths, name: &str, at: u64) {
        let consent = Consent { basis: "self".into(), statement: "ok".into(), at };
        let new = NewClone { name: name.into(), gender: "male".into(), description: String::new(), cleaning: Default::default(), consent };
        let voice = Voice { speaker_emb: vec![0.5; 192], ref_codes: vec![vec![1; 16]] };
        Voices::new(paths.voices()).save(new, voice, &[0.1; 4800], at).unwrap();
    }

    /// A finished project with its drafts, file and subtitles.
    pub(crate) fn project(paths: &Paths, id: &str, title: &str) {
        let output = paths.default_output().join(format!("{title}.mp3"));
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "kind": "text", "status": "done", "createdAt": u64::from_str_radix(id, 16).unwrap(),
            "blocks": [{ "text": "Xin chào", "voice": "donated:g001", "speed": 1.0, "done": true, "take": 2 }],
            "tuning": Settings::default().tuning, "format": "mp3", "subtitles": true, "chars": 8, "output": output,
        }))
        .unwrap();
        save_task(paths, &task).unwrap();
        write_atomic(&paths.tasks().join(id).join("block-0.wav"), b"draft").unwrap();
        write_atomic(&output, title.as_bytes()).unwrap();
        fs::write(output.with_extension("srt"), b"1").unwrap();
    }

    pub(crate) fn word(from: &str, to: &str) -> Entry {
        Entry { from: from.into(), to: to.into(), match_case: false }
    }

    pub(crate) fn full(paths: &Paths) {
        clone(paths, "Giọng Adam", 0xaaa);
        project(paths, "b1", "Tập 1");
        let settings = Settings {
            favorites: vec!["donated:g001".into(), "clone:aaa".into()],
            cast: vec![Character { name: "Lan".into(), voice: "donated:g002".into(), speed: 1.1 }],
            kbps: 320,
            threads: 5,
            output_dir: Some(paths.default_output()),
            ..Settings::default()
        };
        save(paths, "settings.json", &settings).unwrap();
        save(paths, "dictionary.json", &vec![word("AI", "ây ai"), word("SEO", "xeo")]).unwrap();
        save(paths, "avatars.json", &Avatars::from([("clone:aaa".into(), "m03".into())])).unwrap();
        save(paths, "stats.json", &Days::from([("2026-12-01".into(), Default::default())])).unwrap();
    }
}

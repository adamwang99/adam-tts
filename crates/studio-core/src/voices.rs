//! The voice library: English stock voices, Vietnamese trial presets, and the
//! user's own clones, each clone one JSON file next to its cleaned sample.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use vieneu_core::library::{Library as Presets, VoiceKind as PresetKind};
use vieneu_core::voice::Voice;

use crate::clone::Cleaning;
use crate::paths::write_atomic;

pub struct EnglishVoice {
    pub key: &'static str,
    pub name: &'static str,
    pub gender: &'static str,
    pub licence: &'static str,
    pub credit: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Pocket TTS voices whose source allows commercial use. Upstream also ships
/// `cosette` (Expresso) and `jean` (EARS), which are non-commercial.
pub const ENGLISH: &[EnglishVoice] = &[
    EnglishVoice { key: "alba", name: "Alba", gender: "female", licence: "CC BY 4.0", credit: "Alba MacKenna", size: 6244152, sha256: "5850f417028fb2bf6de31e5e395e56ee7a21ac0e52ef31aebd4a6a2847d72e9c" },
    EnglishVoice { key: "anna", name: "Anna", gender: "female", licence: "CC BY 4.0", credit: "VCTK p228", size: 7620408, sha256: "626a19a37e3cbf5cac1e6893748c3f0dd2081b26b1ce787ae0deb42cb1ddb7f6" },
    EnglishVoice { key: "azelma", name: "Azelma", gender: "female", licence: "CC BY 4.0", credit: "VCTK p303", size: 7178040, sha256: "3073cbb90cd659fbfe15aa38449ddd4588c6d6c1a1de64fa36422bbb95f96b4e" },
    EnglishVoice { key: "bill_boerst", name: "Bill", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 6539064, sha256: "a4510681c5ca6ac978b9fee83fc8a0d6569f7627b380caab0c5d23c53e4c0607" },
    EnglishVoice { key: "caro_davy", name: "Caro", gender: "female", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 5064504, sha256: "90309a130521328aa79f33b5ccc6008ba26163f621967455c0ed5c7b9e2854fd" },
    EnglishVoice { key: "charles", name: "Charles", gender: "male", licence: "CC BY 4.0", credit: "VCTK p254", size: 6195000, sha256: "007c66f069aa3a564139974e5d4e1e1902ae95d91e76963bee64f4309a75cf8f" },
    EnglishVoice { key: "eponine", name: "Eponine", gender: "female", licence: "CC BY 4.0", credit: "VCTK p262", size: 6932280, sha256: "ea923ff050147966af1c7ebd0978fd16f099ead813dfcd1fd2f927d709307f50" },
    EnglishVoice { key: "eve", name: "Eve", gender: "female", licence: "CC BY 4.0", credit: "VCTK p361", size: 6145848, sha256: "4444e6c2671a068ce385bba95fa6dd079e6432e51979ad1bfccd48d618363412" },
    EnglishVoice { key: "fantine", name: "Fantine", gender: "female", licence: "CC BY 4.0", credit: "VCTK p244", size: 6440760, sha256: "2c3cde0d2324a9bf4d77dc28f9bfb9fe78e8e1f8c29a412f035fb4855b09fda3" },
    EnglishVoice { key: "george", name: "George", gender: "male", licence: "CC BY 4.0", credit: "VCTK p315", size: 5900088, sha256: "566330f66e20f95efd4fbea1e399e26dd84cf8e3ab1606e0114604e473dbc9fd" },
    EnglishVoice { key: "jane", name: "Jane", gender: "female", licence: "CC BY 4.0", credit: "VCTK p339", size: 7325496, sha256: "f802b7b0ce91578dc5448e1cdf4827695e64a34cc6b2f95989dc335082522887" },
    EnglishVoice { key: "javert", name: "Javert", gender: "male", licence: "CC0", credit: "Unmute Voice Donation", size: 6145848, sha256: "2bfe465c053195e9650cbdee889de3c941971ced3f2c69f71ad3e91cde202948" },
    EnglishVoice { key: "marius", name: "Marius", gender: "male", licence: "CC0", credit: "Unmute Voice Donation", size: 6244152, sha256: "05621a1fa88bfe110063dd6fd206d0262891e374a36a04edc309317e961f14c9" },
    EnglishVoice { key: "mary", name: "Mary", gender: "female", licence: "CC BY 4.0", credit: "VCTK p333", size: 5949240, sha256: "fc75f7c7cefa8c0b1957ac564037dfaac053dd067ceeffff27982f87314b5a35" },
    EnglishVoice { key: "michael", name: "Michael", gender: "male", licence: "CC BY 4.0", credit: "VCTK p360", size: 7128888, sha256: "9f6538650ed3b664ab847d05244f51f04db22ce7ea00e2b285f51d91d6308ce0" },
    EnglishVoice { key: "paul", name: "Paul", gender: "male", licence: "CC BY 4.0", credit: "VCTK p259", size: 6833976, sha256: "940ebd4c051aec0a9f7802f5ba36f3265be68029f5ae01c4b1322d50cfb4e03d" },
    EnglishVoice { key: "peter_yearsley", name: "Peter", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 3639088, sha256: "f0eb3f23bb8e2ce5203a27ee4369ebeba07eda564cecebd84ccbdb4d9507cbca" },
    EnglishVoice { key: "stuart_bell", name: "Stuart", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 5064504, sha256: "5f1131db588c711127179a65f9eaaeb23b1ff0f5d460352e066c447858abdeb8" },
    EnglishVoice { key: "vera", name: "Vera", gender: "female", licence: "CC BY 4.0", credit: "VCTK p229", size: 6686520, sha256: "fe136ebb9c88b65803e73ab8fc04fcc7faaa5aa790559bdab3d2382826eea44a" },
];

const CLONE: &str = "clone:";
const ENGLISH_PREFIX: &str = "en:";
const PRESET: &str = "vi:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Clone,
    Trial,
    English,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub gender: String,
    pub region: String,
    pub description: String,
    pub licence: String,
    pub credit: String,
    pub created_at: u64,
}

/// What the user declared when cloning a voice.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Consent {
    pub basis: String,
    pub statement: String,
    pub at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedClone {
    name: String,
    gender: String,
    description: String,
    cleaning: Cleaning,
    consent: Consent,
    created_at: u64,
    voice: Voice,
}

/// What renders a voice.
pub enum Source {
    VieNeu(Box<Voice>),
    Pocket(&'static str),
}

pub struct NewClone {
    pub name: String,
    pub gender: String,
    pub description: String,
    pub cleaning: Cleaning,
    pub consent: Consent,
}

pub struct Voices {
    dir: PathBuf,
}

impl Voices {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, id: &str) -> Result<PathBuf> {
        let key = id.strip_prefix(CLONE).context("not a cloned voice")?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("unknown voice {id}");
        }
        Ok(self.dir.join(format!("{key}.json")))
    }

    pub fn sample(&self, id: &str) -> Result<PathBuf> {
        Ok(self.file(id)?.with_extension("wav"))
    }

    fn read(path: &Path) -> Result<SavedClone> {
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    fn info(id: String, saved: &SavedClone) -> VoiceInfo {
        VoiceInfo {
            id,
            name: saved.name.clone(),
            kind: Kind::Clone,
            gender: saved.gender.clone(),
            region: String::new(),
            description: saved.description.clone(),
            licence: String::new(),
            credit: String::new(),
            created_at: saved.created_at,
        }
    }

    fn clones(&self) -> Vec<VoiceInfo> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut all: Vec<_> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                // A damaged file must not hide the rest of the library.
                let path = e.path();
                let saved = Self::read(&path).ok()?;
                Some(Self::info(format!("{CLONE}{}", path.file_stem()?.to_str()?), &saved))
            })
            .collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.created_at));
        all
    }

    pub fn list(&self) -> Vec<VoiceInfo> {
        let mut all = self.clones();
        if cfg!(feature = "trial-voices") {
            let presets = Presets::new(PathBuf::new()).list();
            all.extend(presets.into_iter().filter(|v| v.kind == PresetKind::Preset).map(|v| VoiceInfo {
                id: format!("{PRESET}{}", v.id),
                name: v.name,
                kind: Kind::Trial,
                gender: v.gender,
                region: v.region,
                description: v.description,
                licence: "trial".into(),
                credit: "VieNeu-TTS".into(),
                created_at: 0,
            }));
        }
        all.extend(ENGLISH.iter().map(|v| VoiceInfo {
            id: format!("{ENGLISH_PREFIX}{}", v.key),
            name: v.name.into(),
            kind: Kind::English,
            gender: v.gender.into(),
            region: String::new(),
            description: String::new(),
            licence: v.licence.into(),
            credit: v.credit.into(),
            created_at: 0,
        }));
        all
    }

    pub fn is_male(&self, id: &str) -> bool {
        self.list().iter().any(|v| v.id == id && v.gender == "male")
    }

    pub fn source(&self, id: &str) -> Result<Source> {
        if let Some(key) = id.strip_prefix(ENGLISH_PREFIX) {
            let voice = ENGLISH.iter().find(|v| v.key == key).with_context(|| format!("unknown voice {id}"))?;
            return Ok(Source::Pocket(voice.key));
        }
        if let Some(name) = id.strip_prefix(PRESET) {
            if !cfg!(feature = "trial-voices") {
                bail!("trial voices are not part of this build");
            }
            return Ok(Source::VieNeu(Box::new(Presets::new(PathBuf::new()).voice(name)?)));
        }
        let saved = Self::read(&self.file(id)?).context("the voice no longer exists")?;
        Ok(Source::VieNeu(Box::new(saved.voice)))
    }

    pub fn is_english(id: &str) -> bool {
        id.starts_with(ENGLISH_PREFIX)
    }

    pub fn save(&self, new: NewClone, voice: Voice, sample: &[f32], now_ms: u64) -> Result<VoiceInfo> {
        let name = new.name.trim().to_string();
        if name.is_empty() {
            bail!("the voice needs a name");
        }
        if new.consent.basis.is_empty() || new.consent.statement.is_empty() {
            bail!("the right to use this voice was not confirmed");
        }
        let id = format!("{CLONE}{now_ms:x}");
        let path = self.file(&id)?;
        crate::audio::write_wav(&path.with_extension("wav"), sample)?;
        let saved = SavedClone {
            name,
            gender: new.gender,
            description: new.description,
            cleaning: new.cleaning,
            consent: new.consent,
            created_at: now_ms,
            voice,
        };
        write_atomic(&path, &serde_json::to_vec(&saved)?)?;
        Ok(Self::info(id, &saved))
    }

    pub fn rename(&self, id: &str, name: &str, gender: &str, description: &str) -> Result<()> {
        let path = self.file(id)?;
        let mut saved = Self::read(&path)?;
        if name.trim().is_empty() {
            bail!("the voice needs a name");
        }
        saved.name = name.trim().into();
        saved.gender = gender.into();
        saved.description = description.into();
        write_atomic(&path, &serde_json::to_vec(&saved)?)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let path = self.file(id)?;
        for file in [path.with_extension("wav"), path] {
            match fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voices(tag: &str) -> Voices {
        let dir = std::env::temp_dir().join(format!("chicken-voices-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Voices::new(dir)
    }

    fn new(basis: &str) -> NewClone {
        let consent = Consent { basis: basis.into(), statement: "ok".into(), at: 1 };
        NewClone { name: " Giọng tôi ".into(), gender: "male".into(), description: String::new(), cleaning: Cleaning::Light, consent }
    }

    fn voice() -> Voice {
        Voice { speaker_emb: vec![1.0; 192], ref_codes: vec![vec![1; 16]] }
    }

    #[test]
    fn a_clone_is_saved_renamed_and_removed() {
        let voices = voices("life");
        let info = voices.save(new("self"), voice(), &[0.1; 4800], 1234).unwrap();
        assert_eq!(info.name, "Giọng tôi");
        voices.rename(&info.id, "Mới", "female", "").unwrap();
        assert_eq!(voices.list()[0].name, "Mới");
        assert!(matches!(voices.source(&info.id).unwrap(), Source::VieNeu(_)));
        assert!(voices.sample(&info.id).unwrap().exists());
        voices.remove(&info.id).unwrap();
        assert!(voices.list().iter().all(|v| v.kind != Kind::Clone));
    }

    #[test]
    fn cloning_needs_consent_and_ids_cannot_escape() {
        let voices = voices("safe");
        assert!(voices.save(new(""), voice(), &[0.1; 4800], 1).is_err());
        assert!(voices.remove("clone:../../x").is_err());
        assert!(voices.source("en:cosette").is_err());
    }
}

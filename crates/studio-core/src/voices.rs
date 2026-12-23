//! The voice library: donated voices that read Vietnamese and English, English
//! stock voices, Vietnamese trial presets, and the user's own clones, each clone
//! one JSON file next to its cleaned sample.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use vieneu_core::library::{Library as Presets, VoiceKind as PresetKind};
use vieneu_core::voice::Voice;

use crate::clone::Cleaning;
use crate::paths::write_atomic;

pub struct EnglishVoice {
    /// Shown to the user; never reused.
    pub code: &'static str,
    pub key: &'static str,
    /// Country of the accent and age when recorded, from the VCTK speaker list.
    /// Empty where the source does not say.
    pub accent: &'static str,
    pub age: &'static str,
    /// Measured on the sample sentence, as for donated voices.
    pub pitch: &'static str,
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
    EnglishVoice { code: "E01", key: "alba", accent: "", age: "", pitch: "low", name: "Alba", gender: "female", licence: "CC BY 4.0", credit: "Alba MacKenna", size: 6244152, sha256: "5850f417028fb2bf6de31e5e395e56ee7a21ac0e52ef31aebd4a6a2847d72e9c" },
    EnglishVoice { code: "E02", key: "anna", accent: "england", age: "22", pitch: "mid", name: "Anna", gender: "female", licence: "CC BY 4.0", credit: "VCTK p228", size: 7620408, sha256: "626a19a37e3cbf5cac1e6893748c3f0dd2081b26b1ce787ae0deb42cb1ddb7f6" },
    EnglishVoice { code: "E03", key: "azelma", accent: "canada", age: "24", pitch: "high", name: "Azelma", gender: "female", licence: "CC BY 4.0", credit: "VCTK p303", size: 7178040, sha256: "3073cbb90cd659fbfe15aa38449ddd4588c6d6c1a1de64fa36422bbb95f96b4e" },
    EnglishVoice { code: "E04", key: "bill_boerst", accent: "", age: "", pitch: "mid", name: "Bill", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 6539064, sha256: "a4510681c5ca6ac978b9fee83fc8a0d6569f7627b380caab0c5d23c53e4c0607" },
    EnglishVoice { code: "E05", key: "caro_davy", accent: "", age: "", pitch: "low", name: "Caro", gender: "female", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 5064504, sha256: "90309a130521328aa79f33b5ccc6008ba26163f621967455c0ed5c7b9e2854fd" },
    EnglishVoice { code: "E06", key: "charles", accent: "england", age: "21", pitch: "low", name: "Charles", gender: "male", licence: "CC BY 4.0", credit: "VCTK p254", size: 6195000, sha256: "007c66f069aa3a564139974e5d4e1e1902ae95d91e76963bee64f4309a75cf8f" },
    EnglishVoice { code: "E07", key: "eponine", accent: "scotland", age: "23", pitch: "low", name: "Eponine", gender: "female", licence: "CC BY 4.0", credit: "VCTK p262", size: 6932280, sha256: "ea923ff050147966af1c7ebd0978fd16f099ead813dfcd1fd2f927d709307f50" },
    EnglishVoice { code: "E08", key: "eve", accent: "usa", age: "19", pitch: "low", name: "Eve", gender: "female", licence: "CC BY 4.0", credit: "VCTK p361", size: 6145848, sha256: "4444e6c2671a068ce385bba95fa6dd079e6432e51979ad1bfccd48d618363412" },
    EnglishVoice { code: "E09", key: "fantine", accent: "england", age: "22", pitch: "mid", name: "Fantine", gender: "female", licence: "CC BY 4.0", credit: "VCTK p244", size: 6440760, sha256: "2c3cde0d2324a9bf4d77dc28f9bfb9fe78e8e1f8c29a412f035fb4855b09fda3" },
    EnglishVoice { code: "E10", key: "george", accent: "", age: "", pitch: "mid", name: "George", gender: "male", licence: "CC BY 4.0", credit: "VCTK p315", size: 5900088, sha256: "566330f66e20f95efd4fbea1e399e26dd84cf8e3ab1606e0114604e473dbc9fd" },
    EnglishVoice { code: "E11", key: "jane", accent: "usa", age: "21", pitch: "mid", name: "Jane", gender: "female", licence: "CC BY 4.0", credit: "VCTK p339", size: 7325496, sha256: "f802b7b0ce91578dc5448e1cdf4827695e64a34cc6b2f95989dc335082522887" },
    EnglishVoice { code: "E12", key: "javert", accent: "", age: "", pitch: "low", name: "Javert", gender: "male", licence: "CC0", credit: "Unmute Voice Donation", size: 6145848, sha256: "2bfe465c053195e9650cbdee889de3c941971ced3f2c69f71ad3e91cde202948" },
    EnglishVoice { code: "E13", key: "marius", accent: "", age: "", pitch: "mid", name: "Marius", gender: "male", licence: "CC0", credit: "Unmute Voice Donation", size: 6244152, sha256: "05621a1fa88bfe110063dd6fd206d0262891e374a36a04edc309317e961f14c9" },
    EnglishVoice { code: "E14", key: "mary", accent: "usa", age: "19", pitch: "mid", name: "Mary", gender: "female", licence: "CC BY 4.0", credit: "VCTK p333", size: 5949240, sha256: "fc75f7c7cefa8c0b1957ac564037dfaac053dd067ceeffff27982f87314b5a35" },
    EnglishVoice { code: "E15", key: "michael", accent: "usa", age: "19", pitch: "low", name: "Michael", gender: "male", licence: "CC BY 4.0", credit: "VCTK p360", size: 7128888, sha256: "9f6538650ed3b664ab847d05244f51f04db22ce7ea00e2b285f51d91d6308ce0" },
    EnglishVoice { code: "E16", key: "paul", accent: "england", age: "23", pitch: "mid", name: "Paul", gender: "male", licence: "CC BY 4.0", credit: "VCTK p259", size: 6833976, sha256: "940ebd4c051aec0a9f7802f5ba36f3265be68029f5ae01c4b1322d50cfb4e03d" },
    EnglishVoice { code: "E17", key: "peter_yearsley", accent: "", age: "", pitch: "low", name: "Peter", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 3639088, sha256: "f0eb3f23bb8e2ce5203a27ee4369ebeba07eda564cecebd84ccbdb4d9507cbca" },
    EnglishVoice { code: "E18", key: "stuart_bell", accent: "", age: "", pitch: "high", name: "Stuart", gender: "male", licence: "CC0", credit: "Voice-Zero / LibriVox", size: 5064504, sha256: "5f1131db588c711127179a65f9eaaeb23b1ff0f5d460352e066c447858abdeb8" },
    EnglishVoice { code: "E19", key: "vera", accent: "england", age: "23", pitch: "low", name: "Vera", gender: "female", licence: "CC BY 4.0", credit: "VCTK p229", size: 6686520, sha256: "fe136ebb9c88b65803e73ab8fc04fcc7faaa5aa790559bdab3d2382826eea44a" },
];

/// A voice cloned from a CC0 recording of Kyutai's Unmute Voice Donation
/// Project. The names are ours; `source` is the recording's name upstream.
#[derive(Deserialize)]
struct Donated {
    key: String,
    name: String,
    /// From the pitch, or by ear where that did not settle it.
    gender: String,
    /// `Bắc`, `Trung` or `Nam`, and the likely age. Judged by ear, never by a
    /// machine; empty until somebody has listened for it.
    region: String,
    age: String,
    /// What else the listener heard, such as "Khàn".
    note: String,
    /// `low`, `mid` or `high` for the gender, measured on a Vietnamese reading.
    pitch: String,
    /// `warm`, `bright` or empty, measured as well.
    tone: String,
    /// Work the voice may suit (`story`, `news`, `ads`, `blog`): picked from
    /// pace, pitch and tone, then approved by ear.
    uses: Vec<String>,
    source: String,
    voice: Voice,
}

/// One voice per line. When a donor withdraws, delete the line and never use its
/// key again: finished files keep playing, and reading with it again asks for
/// another voice.
static DONATED: LazyLock<Vec<Donated>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/donated_voices.json")).expect("the bundled voices are valid")
});

const CLONE: &str = "clone:";
const DONATED_PREFIX: &str = "donated:";
const ENGLISH_PREFIX: &str = "en:";
const PRESET: &str = "vi:";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Clone,
    Donated,
    Trial,
    English,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    /// Short number to tell voices apart by; empty for trial voices.
    pub code: String,
    pub name: String,
    pub kind: Kind,
    pub gender: String,
    pub region: String,
    pub accent: String,
    pub age: String,
    pub pitch: String,
    pub tone: String,
    pub uses: Vec<String>,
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

    /// The name and path of every clone on disk.
    pub fn files(&self) -> Vec<(String, PathBuf)> {
        let names = self.clones().into_iter().filter_map(|v| Some(v.id.strip_prefix(CLONE)?.to_string()));
        names.map(|name| (name.clone(), self.dir.join(format!("{name}.json")))).collect()
    }

    /// Refuse a clone from elsewhere that the engine could not read with.
    pub fn check(bytes: &[u8]) -> Result<()> {
        let saved: SavedClone = serde_json::from_slice(bytes)?;
        let Voice { speaker_emb, ref_codes } = &saved.voice;
        let embedding = speaker_emb.len() == 192 && speaker_emb.iter().all(|x| x.is_finite());
        if !embedding || ref_codes.is_empty() || ref_codes.iter().any(|frame| frame.len() != 16) {
            bail!("a voice is incomplete");
        }
        if saved.consent.basis.is_empty() || saved.consent.statement.is_empty() {
            bail!("a voice without the right to use it");
        }
        Ok(())
    }

    fn info(id: String, saved: &SavedClone) -> VoiceInfo {
        VoiceInfo {
            // The end of the time it was made is enough among a user's own.
            code: format!("C{:05X}", saved.created_at & 0xf_ffff),
            id,
            name: saved.name.clone(),
            kind: Kind::Clone,
            gender: saved.gender.clone(),
            description: saved.description.clone(),
            created_at: saved.created_at,
            ..VoiceInfo::default()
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
                ..VoiceInfo::default()
            }));
        }
        all.extend(DONATED.iter().map(|v| VoiceInfo {
            id: format!("{DONATED_PREFIX}{}", v.key),
            code: v.key.to_uppercase(),
            name: v.name.clone(),
            kind: Kind::Donated,
            gender: v.gender.clone(),
            region: v.region.clone(),
            age: v.age.clone(),
            description: v.note.clone(),
            pitch: v.pitch.clone(),
            tone: v.tone.clone(),
            uses: v.uses.clone(),
            licence: "CC0".into(),
            credit: v.source.clone(),
            ..VoiceInfo::default()
        }));
        all.extend(ENGLISH.iter().map(|v| VoiceInfo {
            id: format!("{ENGLISH_PREFIX}{}", v.key),
            code: v.code.into(),
            name: v.name.into(),
            kind: Kind::English,
            gender: v.gender.into(),
            accent: v.accent.into(),
            age: v.age.into(),
            pitch: v.pitch.into(),
            licence: v.licence.into(),
            credit: v.credit.into(),
            ..VoiceInfo::default()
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
        if let Some(key) = id.strip_prefix(DONATED_PREFIX) {
            let found = DONATED.iter().find(|v| v.key == key).with_context(|| format!("VOICE_MISSING: {id}"))?;
            return Ok(Source::VieNeu(Box::new(found.voice.clone())));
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
    fn donated_voices_are_complete_and_told_apart() {
        let list = voices("donated").list();
        let donated: Vec<_> = list.iter().filter(|v| v.kind == Kind::Donated).collect();
        assert_eq!(donated.len(), DONATED.len());
        assert!(donated.len() > 200);
        let names: std::collections::HashSet<_> = list.iter().map(|v| v.name.to_lowercase()).collect();
        let ids: std::collections::HashSet<_> = list.iter().map(|v| &v.id).collect();
        assert_eq!((names.len(), ids.len()), (list.len(), list.len()));
        let coded: Vec<_> = list.iter().filter(|v| v.kind != Kind::Trial).map(|v| &v.code).collect();
        assert_eq!(coded.iter().collect::<std::collections::HashSet<_>>().len(), coded.len());
        assert!(coded.iter().all(|c| !c.is_empty()));
        for work in ["story", "news", "ads", "blog"] {
            assert!(DONATED.iter().filter(|v| v.uses.iter().any(|u| u == work)).count() >= 10, "{work}");
        }
        for v in DONATED.iter() {
            assert!(["male", "female"].contains(&v.gender.as_str()), "{}", v.key);
            assert!(["Bắc", "Trung", "Nam", ""].contains(&v.region.as_str()), "{}", v.key);
            assert!(["low", "mid", "high"].contains(&v.pitch.as_str()), "{}", v.key);
            assert!(["warm", "bright", ""].contains(&v.tone.as_str()), "{}", v.key);
            assert!(!v.source.is_empty(), "{}", v.key);
            assert_eq!(v.voice.speaker_emb.len(), 192, "{}", v.key);
            assert!(v.voice.speaker_emb.iter().all(|x| x.is_finite()), "{}", v.key);
            assert!(!v.voice.ref_codes.is_empty() && v.voice.ref_codes.iter().all(|f| f.len() == 16), "{}", v.key);
        }
    }

    #[test]
    fn a_withdrawn_voice_is_reported_as_missing() {
        let voices = voices("withdrawn");
        assert!(matches!(voices.source(&format!("{DONATED_PREFIX}{}", DONATED[0].key)).unwrap(), Source::VieNeu(_)));
        let error = voices.source("donated:gone").err().unwrap().to_string();
        assert!(error.starts_with("VOICE_MISSING"), "{error}");
    }

    #[test]
    fn cloning_needs_consent_and_ids_cannot_escape() {
        let voices = voices("safe");
        assert!(voices.save(new(""), voice(), &[0.1; 4800], 1).is_err());
        assert!(voices.remove("clone:../../x").is_err());
        assert!(voices.source("en:cosette").is_err());
    }
}

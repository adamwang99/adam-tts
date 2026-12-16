//! Model files: what they are and how they are fetched. Every file is pinned to
//! a revision, a size and a SHA-256, so a finished install is reproducible.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::voices::ENGLISH;
use crate::Precision;

const VIENEU: &str =
    "https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Turbo/resolve/61b85e3d937fbbacb387714180e8182823512523";
const CODEC: &str =
    "https://huggingface.co/OpenMOSS-Team/MOSS-Audio-Tokenizer-Nano-ONNX/resolve/ceff0d0749bfb3fa2d61149794ec6feef0d1e1ae";
const G2P: &str =
    "https://raw.githubusercontent.com/pnnbao97/sea-g2p/e825173f235d08ea19315b2b279fb11153b44cea/python/sea_g2p";
const POCKET: &str = "https://huggingface.co/kyutai/pocket-tts-without-voice-cloning/resolve";
const POCKET_MODEL_REV: &str = "a7056f505a4a8ca72d8b5fb1440071d6f1a35739";
const POCKET_TOKENIZER_REV: &str = "00eac05ed3d16bdc3f6b5d598874019c34a89214";
const POCKET_VOICES_REV: &str = "0fc18535ef60b43603130f82832a2b6dbbe6b04b";
const POCKET_LOCAL: &str = "pocket/kyutai/pocket-tts-without-voice-cloning/languages/english";
const ATTEMPTS: usize = 4;

pub struct Asset {
    url: String,
    local: String,
    pub size: u64,
    sha256: &'static str,
}

type Row = (&'static str, &'static str, u64, &'static str);

const SHARED_VIENEU: &[Row] = &[
    ("speaker_encoder.onnx", "vieneu/speaker_encoder.onnx", 28303423, "a6ac6a63997761ae2997373e2ee1c47040854b4b759ea41ec48e4e42df0f4d73"),
    ("denoiser.onnx", "vieneu/denoiser.onnx", 42661414, "b7621953291cfe05e695a9c0ff4255aa2f93239fc17c26627e18b7b6b8f72f0b"),
];
const SHARED_CODEC: &[Row] = &[
    ("codec_browser_onnx_meta.json", "codec/codec_browser_onnx_meta.json", 17036, "3e291c883bb7d11ff2fe8e964e3e495519760358859f35c951254c7741592731"),
    ("moss_audio_tokenizer_decode_shared.data", "codec/moss_audio_tokenizer_decode_shared.data", 44198912, "e69d52e0f4e84ca27850557ee54face46632d3a5a16c89bd246c7c408466dcad"),
    ("moss_audio_tokenizer_decode_step.onnx", "codec/moss_audio_tokenizer_decode_step.onnx", 351400, "9527c86a29e1837edec1f74db57d5eeaadb3a715af3382703566460afed25855"),
    ("moss_audio_tokenizer_encode.data", "codec/moss_audio_tokenizer_encode.data", 44507136, "aa751265b2bab2887eac224484546b194875aa7494b607115439b3dc6b228a2c"),
    ("moss_audio_tokenizer_encode.onnx", "codec/moss_audio_tokenizer_encode.onnx", 815775, "eadea4a645abdcf98714c7aead122ee2ce7da6e080f9f80b977cd1ca8e19473a"),
];
const SHARED_G2P: &[Row] =
    &[("sea_g2p.bin", "sea_g2p.bin", 62829820, "4346e690d0711ebc5231e7a42c5c88aaf6e40377e894b4617c018fd81c6f4096")];
const INT8: &[Row] = &[
    ("onnx_int8/config.json", "vieneu-int8/config.json", 2152, "a9f8d9c4b4736448ab355d1a98cfe48f5e39aecf2916c37b0806c228612e9a2d"),
    ("onnx_int8/tokenizer.json", "vieneu-int8/tokenizer.json", 22320, "6cc6bcbe380b8c37bd9f2514e37c5dfa3e00e122c6e3125dae5c4afe48e39158"),
    ("onnx_int8/vieneu_acoustic_cached.onnx", "vieneu-int8/vieneu_acoustic_cached.onnx", 7207223, "f631e3387c788c3d8b9a5ac5df94952af5bc4c4d1049ff8a751e76a246fff2d4"),
    ("onnx_int8/vieneu_backbone_shared.data", "vieneu-int8/vieneu_backbone_shared.data", 103891968, "bb683925f7c8d826fadca4f8a0252ae4d5fc5b7837c14f6857e18f4c6666588d"),
    ("onnx_int8/vieneu_decode_step.onnx", "vieneu-int8/vieneu_decode_step.onnx", 1062040, "2c5b30bd8ccb751c58d651f44c074df10c4113efd08719adaa8e3dec6a6ce2ca"),
    ("onnx_int8/vieneu_prefill.onnx", "vieneu-int8/vieneu_prefill.onnx", 1090823, "c6a80dabf67c820de798f8deb7d4e0f37d81b5d76e33fbe20ab5a67f2d371f4e"),
    ("onnx_int8/vieneu_v3_heads.npz", "vieneu-int8/vieneu_v3_heads.npz", 52219622, "fb22484baa424bbb775133a6e5f0d00d6299b2b256fbe3312a864b85b9aed01e"),
];
const FP32: &[Row] = &[
    ("onnx_update/config.json", "vieneu-fp32/config.json", 2152, "17d89d414ee302a82db7b330bf57b4cdf8541569392119c81f552178cafcb79b"),
    ("onnx_update/tokenizer.json", "vieneu-fp32/tokenizer.json", 22320, "6cc6bcbe380b8c37bd9f2514e37c5dfa3e00e122c6e3125dae5c4afe48e39158"),
    ("onnx_update/vieneu_acoustic_cached.onnx", "vieneu-fp32/vieneu_acoustic_cached.onnx", 7207223, "f631e3387c788c3d8b9a5ac5df94952af5bc4c4d1049ff8a751e76a246fff2d4"),
    ("onnx_update/vieneu_backbone_shared.data", "vieneu-fp32/vieneu_backbone_shared.data", 415319040, "c7c072193db33d0542457e2612c7272c44c4279d1cafaf0aa4c379964911db2f"),
    ("onnx_update/vieneu_decode_step.onnx", "vieneu-fp32/vieneu_decode_step.onnx", 306134, "bedc379cea61ea5d616312750d95ad3924e055856662d19187a889a5edc24ceb"),
    ("onnx_update/vieneu_prefill.onnx", "vieneu-fp32/vieneu_prefill.onnx", 324499, "27f8b064f6b57b5448e95d095f1959588c005d614678045c2b97ecccf3b7a0f7"),
    ("onnx_update/vieneu_v3_heads.npz", "vieneu-fp32/vieneu_v3_heads.npz", 52219622, "fb22484baa424bbb775133a6e5f0d00d6299b2b256fbe3312a864b85b9aed01e"),
];

fn rows(base: &str, rows: &[Row]) -> Vec<Asset> {
    let asset = |(remote, local, size, sha256): &Row| Asset {
        url: format!("{base}/{remote}"),
        local: (*local).to_string(),
        size: *size,
        sha256,
    };
    rows.iter().map(asset).collect()
}

/// Files for Vietnamese and voice cloning.
pub fn vietnamese(precision: Precision) -> Vec<Asset> {
    let mut all = rows(VIENEU, SHARED_VIENEU);
    all.extend(rows(CODEC, SHARED_CODEC));
    all.extend(rows(G2P, SHARED_G2P));
    all.extend(rows(VIENEU, if precision == Precision::Int8 { INT8 } else { FP32 }));
    all
}

/// Files for the English voices.
pub fn english() -> Vec<Asset> {
    let file = |rev: &str, name: String, size, sha256| Asset {
        url: format!("{POCKET}/{rev}/languages/english/{name}"),
        local: format!("{POCKET_LOCAL}/{name}"),
        size,
        sha256,
    };
    let mut all = vec![
        file(POCKET_MODEL_REV, "model.safetensors".into(), 219029196, "4c56cbd171c63e8a26ea61f5d48b8a0cd8f3c51f4652c0ab9a19bfcced8c931d"),
        file(POCKET_TOKENIZER_REV, "tokenizer.json".into(), 245020, "f498428e1eafee50492f7be13dc9bfafcfc12e508cd0eb1b01c92ecd5d8c6687"),
    ];
    all.extend(ENGLISH.iter().map(|voice| {
        file(POCKET_VOICES_REV, format!("embeddings/{}.safetensors", voice.key), voice.size, voice.sha256)
    }));
    all
}

pub fn total(assets: &[Asset]) -> u64 {
    assets.iter().map(|a| a.size).sum()
}

fn present(models: &Path, asset: &Asset) -> bool {
    fs::metadata(models.join(&asset.local)).is_ok_and(|m| m.len() == asset.size)
}

/// True when every file has its pinned size. Hashes are checked at download.
pub fn installed(models: &Path, assets: &[Asset]) -> bool {
    assets.iter().all(|a| present(models, a))
}

fn hash(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn fetch(agent: &ureq::Agent, asset: &Asset, part: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<()> {
    let have = fs::metadata(part).map_or(0, |m| m.len());
    if have == asset.size {
        return Ok(());
    }
    let response = agent
        .get(&asset.url)
        .set("Range", &format!("bytes={have}-"))
        .call()
        .with_context(|| format!("downloading {}", asset.local))?;
    let resumed = response.status() == 206;
    let mut out = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(part)?;
    let mut written = if resumed { have } else { 0 };
    let mut reader = response.into_reader();
    let mut buffer = vec![0; 1 << 16];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        out.write_all(&buffer[..read])?;
        written += read as u64;
        progress(written);
    }
}

/// Download whatever is missing, resuming partial files. Safe to run again.
/// `progress` receives the bytes present out of [`total`].
pub fn install(models: &Path, assets: &[Asset], cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<()> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(45))
        .build();
    let mut done = 0;
    for asset in assets {
        if !present(models, asset) {
            let path = models.join(&asset.local);
            fs::create_dir_all(path.parent().context("model path has a parent")?)?;
            let part = path.with_extension("part");
            if fs::metadata(&part).is_ok_and(|m| m.len() > asset.size) {
                fs::remove_file(&part)?;
            }
            for attempt in 1.. {
                let result = fetch(&agent, asset, &part, cancel, &mut |bytes| progress(done + bytes));
                match result {
                    Ok(()) if fs::metadata(&part)?.len() == asset.size => break,
                    _ if cancel.load(Ordering::Relaxed) => bail!("cancelled"),
                    Err(error) if attempt >= ATTEMPTS => return Err(error),
                    Ok(()) if attempt >= ATTEMPTS => bail!("{} arrived incomplete", asset.local),
                    _ => std::thread::sleep(Duration::from_secs(attempt as u64 * 2)),
                }
            }
            let actual = hash(&part)?;
            if actual != asset.sha256 {
                fs::remove_file(&part)?;
                bail!("{} failed verification", asset.local);
            }
            fs::rename(&part, &path)?;
        }
        done += asset.size;
        progress(done);
    }
    Ok(())
}

//! Reads the sample sentence with every built-in voice, for `assets/auditions.bin`.
//! Run it again after adding or removing a built-in voice:
//! `cargo run --release -p studio-core --example make_auditions -- <data folder> <out folder>`
//! It keeps the files already in the output folder, so delete one to read it again.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result};
use studio_core::dictionary::Dictionary;
use studio_core::encode::{encode, Compressed};
use studio_core::paths::Paths;
use studio_core::render::{Block, Progress, Renderer, Tuning};
use studio_core::store::Settings;
use studio_core::studio::sample_text;
use studio_core::voices::{Kind, Voices};

const KBPS: u32 = 64;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let paths = Paths { root: args.next().context("no data folder given")? };
    let out = args.next().context("no output folder given")?;
    std::fs::create_dir_all(&out)?;
    let settings = Settings::default();
    let voices = Voices::new(out.join("none"));
    let bundled = voices.list().into_iter().filter(|v| matches!(v.kind, Kind::Donated | Kind::English));
    let files: Vec<(String, PathBuf)> =
        bundled.map(|v| (v.id.clone(), out.join(format!("{}.mp3", v.id.replace(':', "_"))))).collect();

    let missing: Vec<_> = files.iter().filter(|(_, file)| !file.is_file()).collect();
    let block = |id: &String| Block {
        text: sample_text(id).into(),
        voice: id.clone(),
        english_voice: None,
        speed: 1.0,
        emotion: None,
    };
    let blocks: Vec<Block> = missing.iter().map(|(id, _)| block(id)).collect();
    if !blocks.is_empty() {
        let mut on = |progress: Progress| {
            if let Progress::Block { index, rendered } = progress {
                encode(&rendered.audio, &missing[index].1, Compressed::Mp3, KBPS)?;
                println!("{}", missing[index].0);
            }
            Ok(())
        };
        let mut renderer =
            Renderer::new(paths.models(), settings.precision.resolve(), settings.workers, settings.threads);
        let (dictionary, tuning) = (Dictionary::new(&[]), Tuning::default());
        renderer.render(&blocks, &voices, &dictionary, &tuning, &AtomicBool::new(false), &mut on)?;
    }

    let mut pack = Vec::new();
    for (id, file) in &files {
        let sound = std::fs::read(file)?;
        pack.push(id.len() as u8);
        pack.extend(id.as_bytes());
        pack.extend((sound.len() as u32).to_le_bytes());
        pack.extend(sound);
    }
    let path = out.join("auditions.bin");
    std::fs::write(&path, &pack)?;
    println!("{} bytes in {}", pack.len(), path.display());
    Ok(())
}

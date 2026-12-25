//! Text blocks to audio. Blocks are cut into chunks, the chunks are read in
//! parallel by a pool of engines, then put back in order.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use anyhow::{anyhow, bail, Context, Result};
use pocket_core::PocketTts;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use vieneu_core::dsp::resample::resample;
use vieneu_core::dsp::whisper::whisper;
use vieneu_core::dsp::wsola::time_stretch;
use vieneu_core::engine::{Engine, Flow, Pacing};
use vieneu_core::frontend::Frontend;
use vieneu_core::sampling::Sampling;
use vieneu_core::text::{
    classify_gap, merge_short_chunks, pack_sentences_into_chunks, split_into_sentences, Gap, Plan,
};
use vieneu_core::voice::Voice;

use crate::audio::{self, levels, millis, SAMPLE_WINDOW};
use crate::dictionary::Dictionary;
use crate::emotion::Emotion;
use crate::lang::{detect, Lang};
use crate::node::Node;
use crate::markup::{pieces, without_cues, Piece};
use crate::shush;
use crate::srt::Cue;
use crate::voices::{Source, Voices};
use crate::{Precision, SAMPLE_RATE};

const CHUNK_CHARS: usize = 190;
const MIN_CHUNK_CHARS: usize = 20;
const TRIES: usize = 3;
const POCKET_WORKERS: usize = 2;
const MINOR_PAUSE_MS: u64 = 60;
/// A slow reading is about a quarter longer, with more of it in the pauses.
const SLOW_SPEED: f32 = 0.8;
const SLOW_PAUSES: f32 = 1.8;
/// Level of a whisper next to normal speech.
const WHISPER_DB: f32 = -5.0;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Tuning {
    /// Lower is steadier, higher is livelier. Vietnamese and cloned voices only.
    pub temperature: f32,
    /// Silence between sentences and paragraphs, in milliseconds.
    pub sentence_pause: u64,
    pub paragraph_pause: u64,
    /// The language of the whole text, when the user says so. Without it
    /// each sentence is told apart on its own.
    pub lang: Option<Lang>,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { temperature: 0.8, sentence_pause: 180, paragraph_pause: 450, lang: None }
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub text: String,
    pub voice: String,
    /// Reads fully English sentences instead of `voice`, when set.
    pub english_voice: Option<String>,
    pub speed: f32,
    /// Only slow and whisper change the sound; the rest are read plainly.
    pub emotion: Option<Emotion>,
}

pub struct Rendered {
    pub audio: Vec<f32>,
    pub cues: Vec<Cue>,
}

pub enum Progress {
    Loading,
    Planned { chunks: usize },
    Chunk { done: usize },
    Block { index: usize, rendered: Rendered },
}

#[derive(Clone)]
enum Reader {
    VieNeu(Arc<Voice>),
    Pocket(&'static str),
}

struct Chunk {
    block: usize,
    order: usize,
    /// As typed, for subtitles.
    shown: String,
    /// After the dictionary; phonemes for VieNeu, text for Pocket.
    spoken: String,
    english: bool,
    reader: Reader,
    speed: f32,
    whisper: bool,
}

enum Part {
    Chunk(usize),
    Silence(u64),
    Shush { female: bool, long: bool },
}

/// Sentence-aligned chunks of raw text and the gap after each.
fn chunk_text(text: &str) -> Plan {
    let chunks = pack_sentences_into_chunks(&split_into_sentences(text), CHUNK_CHARS);
    let gaps = chunks.iter().take(chunks.len().saturating_sub(1)).map(|c| classify_gap(c)).collect();
    let mut plan = Plan { chunks, gaps };
    merge_short_chunks(&mut plan, MIN_CHUNK_CHARS);
    plan
}

/// Runs of sentences in one language, in order.
fn language_runs(text: &str) -> Vec<(Lang, String)> {
    let mut runs: Vec<(Lang, String)> = Vec::new();
    for sentence in split_into_sentences(text) {
        let lang = detect(&without_cues(&sentence));
        match runs.last_mut() {
            Some((last, run)) if *last == lang => {
                run.push(' ');
                run.push_str(&sentence);
            }
            _ => runs.push((lang, sentence)),
        }
    }
    runs
}

/// The runs a piece of speech is read in: all of it in the language the user
/// chose, sentence by sentence when English sentences get their own voice,
/// else all of it in the language it looks like.
fn runs_for(chosen: Option<Lang>, english_voice: bool, speech: String) -> Vec<(Lang, String)> {
    match chosen {
        Some(lang) => vec![(lang, speech)],
        None if english_voice => language_runs(&speech),
        None => vec![(detect(&without_cues(&speech)), speech)],
    }
}

/// VieNeu sometimes adds a word after an English sentence, or babbles. Such
/// takes end in a short burst after a gap the text does not call for, or run
/// far longer than the text.
fn looks_wrong(audio: &[f32], text: &str, english: bool) -> bool {
    let seconds = audio.len() as f32 / SAMPLE_RATE as f32;
    let chars = text.chars().filter(|c| c.is_alphanumeric()).count() as f32;
    if seconds > chars / 5.0 + 2.0 || seconds < chars / 45.0 {
        return true;
    }
    if !english {
        return false;
    }
    let pause_expected =
        text.split_whitespace().rev().skip(1).take(3).any(|w| w.ends_with([',', ';', ':', '.', '!', '?', '…', '-', '—']));
    if pause_expected {
        return false;
    }
    let frames = levels(audio, SAMPLE_RATE as usize / SAMPLE_WINDOW);
    let top = frames.iter().copied().fold(f32::MIN, f32::max);
    let mut backwards = frames.iter().rev().map(|l| *l > top - 35.0).skip_while(|loud| !loud).peekable();
    let mut run = |loud: bool| {
        let mut count = 0;
        while backwards.next_if_eq(&loud).is_some() {
            count += 1;
        }
        count * 1000 / SAMPLE_WINDOW
    };
    let (burst_ms, gap_ms, before_ms) = (run(true), run(false), run(true));
    gap_ms >= 220 && burst_ms <= 900 && before_ms > 0
}

struct Pocket {
    tts: PocketTts,
    voices: HashMap<&'static str, pocket_core::Voice>,
}

pub struct Renderer {
    models: PathBuf,
    precision: Precision,
    threads: usize,
    workers: usize,
    frontend: Option<Frontend>,
    engines: Vec<Engine>,
    pocket: Option<Pocket>,
}

/// The node of the engine at `index`: engines take the nodes in turn, and an
/// engine keeps its node for as long as it is loaded.
fn beside(nodes: &[Node], index: usize) -> Option<Node> {
    (!nodes.is_empty()).then(|| nodes[index % nodes.len()])
}

impl Renderer {
    pub fn new(models: PathBuf, precision: Precision, workers: usize, threads: usize) -> Self {
        Self {
            models,
            precision,
            threads,
            workers: workers.max(1),
            frontend: None,
            engines: Vec::new(),
            pocket: None,
        }
    }

    /// Free every loaded model.
    pub fn unload(&mut self) {
        self.frontend = None;
        self.engines.clear();
        self.pocket = None;
    }

    pub fn configure(&mut self, precision: Precision, workers: usize, threads: usize) {
        if (precision, threads) != (self.precision, self.threads) {
            self.engines.clear();
        }
        (self.precision, self.threads, self.workers) = (precision, threads, workers.max(1));
        self.engines.truncate(self.workers);
    }

    fn plan(
        &mut self,
        blocks: &[Block],
        voices: &Voices,
        dictionary: &Dictionary,
        tuning: &Tuning,
    ) -> Result<(Vec<Chunk>, Vec<Vec<Part>>)> {
        let mut readers: HashMap<String, Reader> = HashMap::new();
        let mut reader = |id: &str| -> Result<Reader> {
            if let Some(found) = readers.get(id) {
                return Ok(found.clone());
            }
            let made = match voices.source(id)? {
                Source::VieNeu(voice) => Reader::VieNeu(Arc::new(*voice)),
                Source::Pocket(key) => Reader::Pocket(key),
            };
            readers.insert(id.to_string(), made.clone());
            Ok(made)
        };
        let (mut chunks, mut layout) = (Vec::<Chunk>::new(), Vec::new());
        for (index, block) in blocks.iter().enumerate() {
            let mut parts = Vec::new();
            let text: String = block.text.nfc().collect();
            let main = reader(&block.voice)?;
            let female = !voices.is_male(&block.voice);
            let slow = block.emotion == Some(Emotion::Slow);
            let pause = |ms: u64| if slow { (ms as f32 * SLOW_PAUSES) as u64 } else { ms };
            for paragraph in text.split(['\r', '\n']).filter(|p| !p.trim().is_empty()) {
                if matches!(parts.last(), Some(Part::Chunk(_) | Part::Shush { .. })) {
                    parts.push(Part::Silence(pause(tuning.paragraph_pause)));
                }
                for piece in pieces(paragraph) {
                    let speech = match piece {
                        Piece::Pause(ms) => {
                            parts.push(Part::Silence(ms));
                            continue;
                        }
                        Piece::Shush { long } => {
                            if matches!(parts.last(), Some(Part::Chunk(_) | Part::Shush { .. })) {
                                parts.push(Part::Silence(pause(tuning.sentence_pause)));
                            }
                            parts.push(Part::Shush { female, long });
                            continue;
                        }
                        Piece::Speech(speech) => speech,
                    };
                    let runs = runs_for(tuning.lang, block.english_voice.is_some(), speech);
                    for (lang, run) in runs {
                        let reader = match (&block.english_voice, lang) {
                            (Some(id), Lang::En) => reader(id)?,
                            _ => main.clone(),
                        };
                        let pocket = matches!(reader, Reader::Pocket(_));
                        // The English engine would read the cues out loud.
                        let run = if pocket { without_cues(&run) } else { run };
                        if !run.chars().any(char::is_alphanumeric) {
                            continue;
                        }
                        if pocket && lang == Lang::Vi && run.chars().any(char::is_alphabetic) {
                            bail!("ENGLISH_VOICE_ONLY: {}", run.chars().take(60).collect::<String>());
                        }
                        let plan = chunk_text(&run);
                        for (i, shown) in plan.chunks.into_iter().enumerate() {
                            if matches!(parts.last(), Some(Part::Shush { .. })) {
                                parts.push(Part::Silence(shush::GAP_MS));
                            } else if matches!(parts.last(), Some(Part::Chunk(_))) {
                                let gap = if i == 0 { Gap::Sentence } else { plan.gaps[i - 1] };
                                parts.push(Part::Silence(match gap {
                                    Gap::Minor => pause(MINOR_PAUSE_MS),
                                    Gap::Sentence | Gap::Para => pause(tuning.sentence_pause),
                                }));
                            }
                            let order = chunks.len();
                            parts.push(Part::Chunk(order));
                            chunks.push(Chunk {
                                block: index,
                                order,
                                spoken: dictionary.apply(&shown),
                                shown,
                                english: lang == Lang::En,
                                reader: reader.clone(),
                                speed: if slow { block.speed * SLOW_SPEED } else { block.speed },
                                whisper: block.emotion == Some(Emotion::Whisper),
                            });
                        }
                    }
                }
            }
            layout.push(parts);
        }
        let breaths = layout.iter().flatten().any(|part| matches!(part, Part::Shush { .. }));
        if chunks.is_empty() && !breaths {
            bail!("NOTHING_TO_READ");
        }
        if chunks.iter().any(|c| matches!(c.reader, Reader::VieNeu(_))) {
            if self.frontend.is_none() {
                self.frontend = Some(Frontend::open(&self.models.join("sea_g2p.bin"))?);
            }
            let frontend = self.frontend.as_ref().expect("opened above");
            for chunk in chunks.iter_mut().filter(|c| matches!(c.reader, Reader::VieNeu(_))) {
                chunk.spoken = frontend.phonemize(&chunk.spoken);
            }
        }
        Ok((chunks, layout))
    }

    fn load(&mut self, chunks: &[Chunk]) -> Result<()> {
        let vieneu = chunks.iter().filter(|c| matches!(c.reader, Reader::VieNeu(_))).count();
        let wanted = self.workers.min(vieneu);
        let (models, precision, threads, nodes) = (&self.models, self.precision, self.threads, Node::all());
        // All at once, each from its own node, so that its model lies in the
        // memory beside the processors that will read it.
        let opened: Vec<Result<Engine>> = std::thread::scope(|scope| {
            let open = |index: usize| {
                let node = beside(&nodes, index);
                scope.spawn(move || {
                    let processors = node.map(|node| {
                        node.hold();
                        node.processors()
                    });
                    Engine::open_beside(models, precision, threads, processors.as_deref())
                })
            };
            let opening: Vec<_> = (self.engines.len()..wanted).map(open).collect();
            opening.into_iter().map(|engine| engine.join().expect("opening an engine")).collect()
        });
        for engine in opened {
            self.engines.push(engine?);
        }
        for chunk in chunks {
            let Reader::Pocket(key) = chunk.reader else { continue };
            if self.pocket.is_none() {
                pocket_core::set_threads(4);
                let tts =
                    PocketTts::open(&self.models.join("pocket"), None).context("loading the English model")?;
                self.pocket = Some(Pocket { tts, voices: HashMap::new() });
            }
            let pocket = self.pocket.as_mut().expect("opened above");
            if !pocket.voices.contains_key(key) {
                let voice = pocket.tts.voice(key)?;
                pocket.voices.insert(key, voice);
            }
        }
        Ok(())
    }

    /// Render every block. Returns `false` when cancelled; blocks finished
    /// before that were already reported.
    pub fn render(
        &mut self,
        blocks: &[Block],
        voices: &Voices,
        dictionary: &Dictionary,
        tuning: &Tuning,
        cancel: &AtomicBool,
        on: &mut dyn FnMut(Progress) -> Result<()>,
    ) -> Result<bool> {
        on(Progress::Loading)?;
        let (chunks, layout) = self.plan(blocks, voices, dictionary, tuning)?;
        self.load(&chunks)?;
        on(Progress::Planned { chunks: chunks.len() })?;

        let mut missing = vec![0usize; blocks.len()];
        for chunk in &chunks {
            missing[chunk.block] += 1;
        }
        let queue = |pocket: bool| -> Mutex<VecDeque<&Chunk>> {
            Mutex::new(chunks.iter().filter(|c| matches!(c.reader, Reader::Pocket(_)) == pocket).collect())
        };
        let (vieneu_queue, pocket_queue) = (queue(false), queue(true));
        let temperature = tuning.temperature.clamp(0.1, 1.2);
        let sampling = Sampling { temperature, ..Sampling::default() };
        // Set once collecting ends, so a failure in one worker stops the others.
        let stop = AtomicBool::new(false);
        let (send, receive) = mpsc::channel::<Result<(usize, Vec<f32>)>>();
        let pocket = self.pocket.as_ref();
        let engines = &mut self.engines;

        let nodes = Node::all();
        std::thread::scope(|scope| {
            for (index, engine) in engines.iter_mut().enumerate() {
                let (send, queue, sampling, stop) = (send.clone(), &vieneu_queue, &sampling, &stop);
                let node = beside(&nodes, index);
                scope.spawn(move || {
                    if let Some(node) = node {
                        node.hold();
                    }
                    while let Some(chunk) = next(queue, stop, cancel) {
                        let take = read_vieneu(engine, chunk, sampling, cancel);
                        if send.send(take.map(|a| (chunk.order, a))).is_err() {
                            return;
                        }
                    }
                });
            }
            if let Some(pocket) = pocket {
                for _ in 0..POCKET_WORKERS {
                    let (send, queue, stop) = (send.clone(), &pocket_queue, &stop);
                    scope.spawn(move || {
                        while let Some(chunk) = next(queue, stop, cancel) {
                            let take = read_pocket(pocket, chunk, cancel);
                            if send.send(take.map(|a| (chunk.order, a))).is_err() {
                                return;
                            }
                        }
                    });
                }
            }
            drop(send);

            let mut takes: Vec<Option<Vec<f32>>> = chunks.iter().map(|_| None).collect();
            let mut done = 0;
            let mut collect = || -> Result<bool> {
                // Blocks made of pauses only.
                for index in (0..layout.len()).filter(|i| missing[*i] == 0).collect::<Vec<_>>() {
                    on(Progress::Block { index, rendered: assemble(&layout[index], &mut takes, &chunks) })?;
                }
                for result in &receive {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(false);
                    }
                    let (order, take) = result?;
                    takes[order] = Some(take);
                    done += 1;
                    on(Progress::Chunk { done })?;
                    let index = chunks[order].block;
                    missing[index] -= 1;
                    if missing[index] == 0 {
                        on(Progress::Block { index, rendered: assemble(&layout[index], &mut takes, &chunks) })?;
                    }
                }
                Ok(done == chunks.len())
            };
            let outcome = collect();
            stop.store(true, Ordering::Relaxed);
            outcome
        })
    }
}

fn next<'a>(queue: &Mutex<VecDeque<&'a Chunk>>, stop: &AtomicBool, cancel: &AtomicBool) -> Option<&'a Chunk> {
    if stop.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
        return None;
    }
    queue.lock().expect("queue lock").pop_front()
}

fn finish(take: &[f32], chunk: &Chunk) -> Result<Vec<f32>> {
    let mut take = audio::trim(take, 40).to_vec();
    if chunk.whisper {
        take = whisper(&take, SAMPLE_RATE)?;
    }
    audio::normalize(&mut take);
    if chunk.whisper {
        let gain = audio::from_db(WHISPER_DB);
        take.iter_mut().for_each(|s| *s *= gain);
    }
    Ok(time_stretch(&take, chunk.speed, SAMPLE_RATE))
}

fn read_vieneu(engine: &mut Engine, chunk: &Chunk, sampling: &Sampling, cancel: &AtomicBool) -> Result<Vec<f32>> {
    let Reader::VieNeu(voice) = &chunk.reader else { return Err(anyhow!("chunk sent to the wrong engine")) };
    let mut best: Option<Vec<f32>> = None;
    for _ in 0..TRIES {
        let mut take = Vec::new();
        let (flow, _) =
            engine.synthesize(&chunk.spoken, voice, sampling, Pacing::Whole, cancel, &mut |a| take.extend(a))?;
        if flow == Flow::Cancelled {
            return Ok(Vec::new());
        }
        let wrong = looks_wrong(&take, &chunk.shown, chunk.english);
        // Extra speech makes a take longer, so the shortest is the safest fallback.
        if !wrong || best.as_ref().is_none_or(|b| take.len() < b.len()) {
            best = Some(take);
        }
        if !wrong {
            break;
        }
    }
    finish(&best.unwrap_or_default(), chunk)
}

fn read_pocket(pocket: &Pocket, chunk: &Chunk, cancel: &AtomicBool) -> Result<Vec<f32>> {
    let Reader::Pocket(key) = chunk.reader else { return Err(anyhow!("chunk sent to the wrong engine")) };
    let voice = pocket.voices.get(key).context("voice not loaded")?;
    let take = pocket.tts.speak(voice, &chunk.spoken, cancel)?;
    if take.is_empty() {
        return Ok(take);
    }
    finish(&resample(&take, pocket.tts.sample_rate(), SAMPLE_RATE)?, chunk)
}

fn assemble(parts: &[Part], takes: &mut [Option<Vec<f32>>], chunks: &[Chunk]) -> Rendered {
    let (mut audio, mut cues) = (Vec::new(), Vec::new());
    for part in parts {
        match part {
            Part::Silence(ms) => audio.extend(audio::silence(*ms)),
            Part::Shush { female, long } => audio.extend(shush::breath(*female, *long)),
            Part::Chunk(order) => {
                let start_ms = millis(audio.len());
                audio.extend(takes[*order].take().unwrap_or_default());
                let text = without_cues(&chunks[*order].shown);
                if !text.is_empty() {
                    cues.push(Cue { start_ms, end_ms: millis(audio.len()), text });
                }
            }
        }
    }
    Rendered { audio, cues }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{samples, silence};

    fn tone(ms: u64) -> Vec<f32> {
        (0..samples(ms)).map(|i| (i as f32 * 0.05).sin() * 0.3).collect()
    }

    #[test]
    fn an_added_word_after_the_sentence_is_caught() {
        let text = "especially when he is carrying such a cheap looking shop sword.";
        let good = [tone(3200), silence(200)].concat();
        let extra = [tone(3200), silence(300), tone(350), silence(100)].concat();
        assert!(!looks_wrong(&good, text, true));
        assert!(looks_wrong(&extra, text, true));
        assert!(!looks_wrong(&extra, text, false));
        let with_pause = "This is a rather long sentence that really ends like this, yes.";
        assert!(!looks_wrong(&extra, with_pause, true));
    }

    #[test]
    fn runaway_and_cut_takes_are_caught() {
        assert!(looks_wrong(&tone(12_000), "Xin chào các bạn nhé", false));
        assert!(looks_wrong(&tone(300), &"một câu khá dài ".repeat(6), false));
    }

    #[test]
    fn sentences_group_by_language() {
        let runs = language_runs("Xin chào anh. How are you today? I am fine. Cảm ơn nhé.");
        assert_eq!(runs.iter().map(|(l, _)| *l).collect::<Vec<_>>(), [Lang::Vi, Lang::En, Lang::Vi]);
    }

    #[test]
    fn a_chosen_language_holds_for_the_whole_text() {
        let text = || "Xin chào anh. How are you today?".to_string();
        let langs = |runs: Vec<(Lang, String)>| runs.into_iter().map(|(l, _)| l).collect::<Vec<_>>();
        assert_eq!(langs(runs_for(Some(Lang::Vi), true, text())), [Lang::Vi]);
        assert_eq!(langs(runs_for(Some(Lang::En), false, text())), [Lang::En]);
        assert_eq!(langs(runs_for(None, true, text())), [Lang::Vi, Lang::En]);
        assert_eq!(langs(runs_for(None, false, "xin chao cac ban, toi la Nam".into())), [Lang::Vi]);
        assert_eq!(langs(runs_for(None, false, "[cười] How are you today?".into())), [Lang::En], "a sound is not a word");
    }

    #[test]
    fn chunks_cover_the_whole_text() {
        let plan = chunk_text(&"Đây là câu thứ nhất khá dài. ".repeat(30));
        assert_eq!(plan.gaps.len() + 1, plan.chunks.len());
        assert_eq!(plan.chunks.join(" ").matches("thứ nhất").count(), 30);
        assert!(plan.chunks.iter().all(|c| c.chars().count() <= CHUNK_CHARS + MIN_CHUNK_CHARS));
    }
}

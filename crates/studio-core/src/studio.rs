//! The application service: owns the state, runs one job at a time on a worker
//! thread, and reports through events.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use vieneu_core::dsp::wsola::time_stretch;

use crate::audio::{self, millis, samples};
use crate::avatar::{self, Avatars};
use crate::clone::{self, Cleaning};
use crate::dictionary::{Dictionary, Entry};
use crate::edition;
use crate::power::{self, FullSpeed};
use crate::emotion::Emotion;
use crate::encode::{self, Compressed};
use crate::loudness;
use crate::markup::{split_batch, without_cues};
use crate::paths::{write_atomic, Paths};
use crate::render::{Block, Progress, Renderer, Tuning};
use crate::srt::{self, Cue};
use crate::store::{
    load, load_tasks, now_ms, save, save_task, today, Days, Format, Settings, Status, Task, TaskBlock, TaskKind,
};
use crate::voices::{Consent, Kind, NewClone, VoiceInfo, Voices};
use crate::{assets, SAMPLE_RATE};

const IDLE_UNLOAD: Duration = Duration::from_secs(240);
/// How long the window has to itself before samples are read ahead.
const START_QUIET: Duration = Duration::from_secs(5);
const VI_SAMPLE: &str = "Xin chào, đây là giọng đọc của tôi. Rất vui được đồng hành cùng bạn hôm nay.";
const EN_SAMPLE: &str = "Hello there, this is how I sound. I hope you enjoy listening to my voice.";

/// What a voice says when it is tried out.
pub fn sample_text(voice: &str) -> &'static str {
    if Voices::is_english(voice) { EN_SAMPLE } else { VI_SAMPLE }
}

/// The samples of the bundled voices as MP3, read ahead by
/// `examples/make_auditions.rs`: length and id, then length and sound.
static AUDITIONS: &[u8] = include_bytes!("../assets/auditions.bin");

fn bundled_auditions() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    let mut rest = AUDITIONS;
    std::iter::from_fn(move || {
        let (&id_len, tail) = rest.split_first()?;
        let (id, tail) = tail.split_at_checked(id_len.into())?;
        let (len, tail) = tail.split_first_chunk::<4>()?;
        let (sound, tail) = tail.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        rest = tail;
        Some((std::str::from_utf8(id).ok()?, sound))
    })
}

fn bundled_audition(voice: &str) -> Option<&'static [u8]> {
    bundled_auditions().find(|(id, _)| *id == voice).map(|(_, sound)| sound)
}
const TITLE_CHARS: usize = 60;

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    Task { task: Box<Task> },
    Loading { task: String },
    Progress { task: String, done: usize, total: usize },
    Audition { voice: String, path: PathBuf },
    AuditionFailed { voice: String, message: String },
    ClonePrepared { path: PathBuf, seconds: f32 },
    Cloned { voice: VoiceInfo },
    CloneFailed { message: String },
    Install { bytes: u64, total: u64 },
    Installed,
    InstallFailed { message: String },
    /// The queue ran dry: nothing is waiting or being read.
    Idle,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    pub kind: TaskKind,
    pub blocks: Vec<TaskBlock>,
    pub tuning: Tuning,
    pub english_voice: Option<String>,
    pub format: Format,
    pub subtitles: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneRequest {
    pub name: String,
    pub gender: String,
    pub description: String,
    pub cleaning: Cleaning,
    /// Why the user may use this voice, and the sentence they agreed to.
    pub basis: String,
    pub statement: String,
}

enum Job {
    Task(String),
    Audition(String),
    /// Read a sample ahead of the first click, without telling anybody.
    ReadAhead(String),
    PrepareClone { path: PathBuf, start: f32, cleaning: Cleaning },
    Enroll(CloneRequest),
    Reload,
}

/// What to tell the UI when a job crashes.
enum Failure {
    Task(String),
    Audition(String),
    Clone,
    Nothing,
}

impl Job {
    fn failure(&self) -> Failure {
        match self {
            Self::Task(id) => Failure::Task(id.clone()),
            Self::Audition(voice) => Failure::Audition(voice.clone()),
            Self::PrepareClone { .. } | Self::Enroll(_) => Failure::Clone,
            Self::Reload | Self::ReadAhead(_) => Failure::Nothing,
        }
    }
}

struct State {
    tasks: Vec<Task>,
    settings: Settings,
    dictionary: Vec<Entry>,
    days: Days,
    avatars: Avatars,
}

impl State {
    fn load(paths: &Paths) -> Self {
        Self {
            tasks: load_tasks(paths),
            settings: load(paths, "settings.json"),
            dictionary: load(paths, "dictionary.json"),
            days: load(paths, "stats.json"),
            avatars: load(paths, "avatars.json"),
        }
    }
}

type Emit = Box<dyn Fn(Event) + Send + Sync>;

pub struct Studio {
    pub paths: Paths,
    /// Whether this is the Pro edition; tests start either.
    pro: bool,
    state: Mutex<State>,
    jobs: Sender<Job>,
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    installing: AtomicBool,
    stop_install: AtomicBool,
    emit: Emit,
}

impl Studio {
    pub fn start(paths: Paths, emit: impl Fn(Event) + Send + Sync + 'static) -> Result<Arc<Self>> {
        Self::start_as(edition::PRO, paths, emit)
    }

    pub fn start_licensed(paths: Paths, emit: impl Fn(Event) + Send + Sync + 'static) -> Result<Arc<Self>> {
        Self::start(paths, emit)
    }

    /// Start as the Pro or the free edition, whatever this build is.
    pub fn start_as(pro: bool, paths: Paths, emit: impl Fn(Event) + Send + Sync + 'static) -> Result<Arc<Self>> {
        fs::create_dir_all(&paths.root).with_context(|| format!("creating {}", paths.root.display()))?;
        let state = State::load(&paths);
        let (jobs, queue) = channel();
        let studio = Arc::new(Self {
            paths,
            pro,
            state: Mutex::new(state),
            jobs,
            cancels: Mutex::default(),
            installing: AtomicBool::new(false),
            stop_install: AtomicBool::new(false),
            emit: Box::new(emit),
        });
        let s = studio.settings();
        let mut renderer = Renderer::new(studio.paths.models(), s.precision.resolve(), s.workers, s.threads);
        // The worker holds a weak handle, so dropping the studio ends the thread.
        let weak = Arc::downgrade(&studio);
        std::thread::Builder::new().name("render".into()).spawn(move || worker(&weak, &queue, &mut renderer))?;
        Ok(studio)
    }

    /// Every update under the lock is a plain assignment, so data stays sound
    /// even if a holder panicked.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_pro(&self) -> bool {
        self.pro
    }

    fn idle(&self) -> bool {
        !self.state().tasks.iter().any(Task::is_active)
    }

    /// The waiting task that was made first.
    fn next_queued(&self) -> Option<String> {
        let state = self.state();
        let waiting = state.tasks.iter().filter(|t| t.status == Status::Queued);
        waiting.min_by_key(|t| t.created_at).map(|t| t.id.clone())
    }

    /// Change the saved files directly, then take over what they say. Nothing
    /// else can save in between.
    pub fn change_files<T>(&self, change: impl FnOnce(&Paths) -> Result<T>) -> Result<T> {
        let mut state = self.state();
        if state.tasks.iter().any(Task::is_active) {
            bail!("STILL_WORKING");
        }
        let result = change(&self.paths);
        // Even a failed change may have done part of its work.
        *state = State::load(&self.paths);
        result
    }

    pub fn voices(&self) -> Voices {
        Voices::new(self.paths.voices())
    }

    // ---- settings and dictionary ----

    pub fn settings(&self) -> Settings {
        self.state().settings.clone()
    }

    pub fn set_settings(&self, mut settings: Settings) -> Result<()> {
        settings.workers = settings.workers.clamp(1, 8);
        settings.threads = settings.threads.clamp(1, 32);
        settings.max_fit = settings.max_fit.clamp(1.0, 2.0);
        save(&self.paths, "settings.json", &settings)?;
        let engine = |s: &Settings| (s.workers, s.threads, s.precision);
        let changed = {
            let mut state = self.state();
            let changed = engine(&state.settings) != engine(&settings);
            state.settings = settings;
            changed
        };
        if changed {
            self.jobs.send(Job::Reload)?;
        }
        Ok(())
    }

    pub fn dictionary(&self) -> Vec<Entry> {
        self.state().dictionary.clone()
    }

    pub fn set_dictionary(&self, entries: Vec<Entry>) -> Result<()> {
        save(&self.paths, "dictionary.json", &entries)?;
        self.state().dictionary = entries;
        Ok(())
    }

    pub fn days(&self) -> Days {
        self.state().days.clone()
    }

    pub fn output_dir(&self) -> PathBuf {
        self.state().settings.output_dir.clone().unwrap_or_else(|| self.paths.default_output())
    }

    // ---- models ----

    /// Whether each engine is installed and its size: Vietnamese, then English.
    pub fn model_status(&self) -> [(bool, u64); 2] {
        let models = self.paths.models();
        let status = |list: Vec<assets::Asset>| (assets::installed(&models, &list), assets::total(&list));
        [status(assets::vietnamese(self.settings().precision.resolve())), status(assets::english())]
    }

    pub fn install(self: &Arc<Self>, vietnamese: bool, english: bool) {
        if self.installing.swap(true, Ordering::SeqCst) {
            return;
        }
        self.stop_install.store(false, Ordering::Relaxed);
        let studio = self.clone();
        std::thread::spawn(move || {
            let mut list = Vec::new();
            if vietnamese {
                list.extend(assets::vietnamese(studio.settings().precision.resolve()));
            }
            if english {
                list.extend(assets::english());
            }
            let total = assets::total(&list);
            let mut last = Instant::now();
            let result = assets::install(&studio.paths.models(), &list, &studio.stop_install, &mut |bytes| {
                if last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    (studio.emit)(Event::Install { bytes, total });
                }
            });
            studio.installing.store(false, Ordering::SeqCst);
            (studio.emit)(match result {
                Ok(()) => Event::Installed,
                Err(error) => Event::InstallFailed { message: format!("{error:#}") },
            });
        });
    }

    pub fn cancel_install(&self) {
        self.stop_install.store(true, Ordering::Relaxed);
    }

    // ---- tasks ----

    pub fn tasks(&self) -> Vec<Task> {
        self.state().tasks.clone()
    }

    pub fn task(&self, id: &str) -> Result<Task> {
        self.state().tasks.iter().find(|t| t.id == id).cloned().context("the task no longer exists")
    }

    /// Change a task, save it and tell the UI.
    fn update(&self, id: &str, change: impl FnOnce(&mut Task)) -> Result<Task> {
        let task = {
            let mut state = self.state();
            let task = state.tasks.iter_mut().find(|t| t.id == id).context("the task no longer exists")?;
            change(task);
            let task = task.clone();
            // Saved under the lock, so two updates cannot land on disk out of order.
            save_task(&self.paths, &task)?;
            task
        };
        (self.emit)(Event::Task { task: Box::new(task.clone()) });
        Ok(task)
    }

    fn submit(&self, id: &str) -> Result<()> {
        self.cancels.lock().expect("cancel lock").insert(id.to_string(), Arc::default());
        self.update(id, |t| {
            t.status = Status::Queued;
            t.error = None;
        })?;
        self.jobs.send(Job::Task(id.to_string()))?;
        Ok(())
    }

    /// Queue a request. Text split by `||` makes one task per part.
    pub fn create(&self, new: NewTask) -> Result<Vec<String>> {
        let groups = match new.kind {
            TaskKind::Text => text_groups(&new.blocks),
            TaskKind::Script | TaskKind::Srt => vec![new.blocks.clone()],
        };
        if !self.is_pro() {
            edition::check_request(new.kind, &groups)?;
        }
        let names: HashMap<String, String> = self.voices().list().into_iter().map(|v| (v.id, v.name)).collect();
        let many = groups.len() > 1;
        let mut tasks = Vec::new();
        for (i, mut blocks) in groups.into_iter().enumerate() {
            blocks.retain(|b| b.text.chars().any(char::is_alphanumeric));
            if blocks.is_empty() {
                continue;
            }
            for block in &mut blocks {
                block.voice_name =
                    names.get(&block.voice).cloned().with_context(|| format!("VOICE_MISSING: {}", block.voice))?;
                block.speed = block.speed.clamp(0.5, 2.0);
                block.done = false;
                block.cues.clear();
            }
            let title = match (new.title.trim(), many) {
                ("", _) => short_title(&blocks[0].text),
                (title, true) => format!("{title} - {}", i + 1),
                (title, false) => title.to_string(),
            };
            let created_at = self.free_id(now_ms() + i as u64);
            tasks.push(Task {
                id: format!("{created_at:x}"),
                title,
                kind: new.kind,
                status: Status::Queued,
                created_at,
                finished_at: 0,
                chars: blocks.iter().map(|b| b.text.chars().count()).sum(),
                blocks,
                tuning: new.tuning.clone(),
                english_voice: new.english_voice.clone().filter(|v| !v.is_empty()),
                format: new.format,
                subtitles: new.subtitles,
                seconds: 0.0,
                render_seconds: 0.0,
                output: None,
                error: None,
                late_cues: 0,
            });
        }
        if tasks.is_empty() {
            bail!("NOTHING_TO_READ");
        }
        // Nothing is queued unless every part is valid.
        let ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
        for task in tasks {
            self.state().tasks.insert(0, task);
        }
        for id in &ids {
            self.submit(id)?;
        }
        Ok(ids)
    }

    fn free_id(&self, mut at: u64) -> u64 {
        let state = self.state();
        while state.tasks.iter().any(|t| t.created_at == at) {
            at += 1;
        }
        at
    }

    fn busy(&self, id: &str) -> Result<bool> {
        Ok(self.task(id)?.is_active())
    }

    /// Refuse while something is being read or downloaded.
    pub fn check_idle(&self) -> Result<()> {
        let active = self.state().tasks.iter().any(Task::is_active);
        if active || self.installing.load(Ordering::SeqCst) {
            bail!("STILL_WORKING");
        }
        Ok(())
    }

    /// Run again, keeping the blocks already done.
    pub fn resume(&self, id: &str) -> Result<()> {
        if self.busy(id)? {
            return Ok(());
        }
        self.submit(id)
    }

    /// Read one block again with the given text, voice, speed and mood.
    pub fn regenerate(
        &self,
        id: &str,
        index: usize,
        text: String,
        voice: String,
        speed: f32,
        emotion: Option<Emotion>,
    ) -> Result<()> {
        if self.busy(id)? {
            bail!("BUSY");
        }
        if !text.chars().any(char::is_alphanumeric) {
            bail!("NOTHING_TO_READ");
        }
        if !self.is_pro() {
            // A long file made by an older version stays as it is.
            edition::check_length(self.task(id)?.seconds)?;
        }
        let name = self.voices().list().into_iter().find(|v| v.id == voice).map(|v| v.name);
        let name = name.with_context(|| format!("VOICE_MISSING: {voice}"))?;
        // A reading that was stopped halfway does not replace the one kept.
        let whole = self.task(id)?.blocks.get(index).is_some_and(|b| b.done);
        let kept = whole && fs::rename(self.block_path(id, index), self.previous_path(id, index)).is_ok();
        self.update(id, |t| {
            t.status = Status::Queued;
            if let Some(block) = t.blocks.get_mut(index) {
                if whole {
                    block.previous = kept.then(|| block.reading());
                }
                (block.text, block.voice, block.voice_name) = (text, voice, name);
                block.speed = speed.clamp(0.5, 2.0);
                block.emotion = emotion;
                block.done = false;
            }
            t.chars = t.blocks.iter().map(|b| b.text.chars().count()).sum();
        })?;
        self.submit(id)
    }

    /// Go back to what a block sounded like before it was read again. The new
    /// reading is kept in turn, so this can be undone the same way.
    pub fn use_previous(&self, id: &str, index: usize) -> Result<()> {
        if self.busy(id)? {
            bail!("BUSY");
        }
        let block = self.task(id)?.blocks.get(index).cloned().context("NO_PREVIOUS")?;
        let previous = block.previous.clone().context("NO_PREVIOUS")?;
        let (now, before) = (self.block_path(id, index), self.previous_path(id, index));
        if !before.is_file() {
            bail!("NO_PREVIOUS");
        }
        let both = block.done && now.is_file();
        if both {
            let aside = now.with_extension("aside");
            fs::rename(&now, &aside)?;
            fs::rename(&before, &now)?;
            fs::rename(&aside, &before)?;
        } else {
            fs::rename(&before, &now)?;
        }
        self.update(id, |t| {
            t.status = Status::Queued;
            if let Some(block) = t.blocks.get_mut(index) {
                block.previous = both.then(|| block.reading());
                block.use_reading(previous);
                block.done = true;
                block.take += 1;
            }
            t.chars = t.blocks.iter().map(|b| b.text.chars().count()).sum();
        })?;
        // Nothing is left to read: this only joins the file again.
        self.submit(id)
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        if let Some(flag) = self.cancels.lock().expect("cancel lock").get(id) {
            flag.store(true, Ordering::Relaxed);
        }
        if self.task(id)?.status == Status::Queued {
            self.update(id, |t| t.status = Status::Cancelled)?;
        }
        Ok(())
    }

    /// Forget tasks. Exported files stay unless `files` is set.
    pub fn delete(&self, ids: &[String], files: bool) -> Result<()> {
        let ids: HashSet<&String> = ids.iter().collect();
        for id in &ids {
            // An unknown id has nothing to cancel.
            let _ = self.cancel(id);
        }
        let gone: Vec<Task> = {
            let mut state = self.state();
            let (gone, kept) = std::mem::take(&mut state.tasks).into_iter().partition(|t| ids.contains(&t.id));
            state.tasks = kept;
            gone
        };
        for task in gone {
            if let Some(output) = task.output.filter(|_| files) {
                // The user may have moved or deleted these already.
                let _ = fs::remove_file(output.with_extension("srt"));
                let _ = fs::remove_file(output);
            }
            let folder = self.paths.tasks().join(&task.id);
            if folder.exists() {
                fs::remove_dir_all(folder)?;
            }
        }
        Ok(())
    }

    pub fn block_path(&self, id: &str, index: usize) -> PathBuf {
        self.paths.tasks().join(id).join(format!("block-{index}.wav"))
    }

    /// The reading before the current one, if the block was read again.
    pub fn previous_path(&self, id: &str, index: usize) -> PathBuf {
        self.paths.tasks().join(id).join(format!("previous-{index}.wav"))
    }

    /// Write the finished task somewhere else, possibly in another format.
    pub fn export(&self, id: &str, path: &Path, format: Format) -> Result<()> {
        let task = self.task(id)?;
        let (audio, cues, _) = self.mix(&task)?;
        self.write_output(audio, &cues, path, format, task.subtitles)
    }

    /// Delete the cached audio of finished tasks; returns the bytes freed.
    /// Those tasks keep their exported file, and are read again if edited.
    pub fn clean_cache(&self) -> Result<u64> {
        let finished: Vec<(String, usize)> = self
            .tasks()
            .into_iter()
            .filter(|t| !matches!(t.status, Status::Queued | Status::Running))
            .map(|t| (t.id, t.blocks.len()))
            .collect();
        let mut freed = 0;
        for (id, blocks) in finished {
            for path in (0..blocks).flat_map(|i| [self.block_path(&id, i), self.previous_path(&id, i)]) {
                if let Ok(meta) = fs::metadata(&path) {
                    fs::remove_file(&path)?;
                    freed += meta.len();
                }
            }
            if self.task(&id)?.blocks.iter().any(|b| b.previous.is_some()) {
                self.update(&id, |t| t.blocks.iter_mut().for_each(|b| b.previous = None))?;
            }
        }
        Ok(freed)
    }

    // ---- voices ----

    pub fn audition(&self, voice: &str) -> Result<()> {
        let path = self.audition_path(voice);
        if path.is_file() {
            // Made before: play at once, even while a task is running.
            (self.emit)(Event::Audition { voice: voice.to_string(), path });
            return Ok(());
        }
        if let Some(sound) = bundled_audition(voice) {
            let path = path.with_extension("mp3");
            if fs::metadata(&path).map_or(true, |m| m.len() != sound.len() as u64) {
                write_atomic(&path, sound)?;
            }
            (self.emit)(Event::Audition { voice: voice.to_string(), path });
            return Ok(());
        }
        self.jobs.send(Job::Audition(voice.to_string()))?;
        Ok(())
    }

    fn audition_path(&self, voice: &str) -> PathBuf {
        let name: String = voice.bytes().map(|b| format!("{b:02x}")).collect();
        self.paths.auditions().join(format!("{name}.wav"))
    }

    /// The next voice whose first click would have to wait: a clone, mostly.
    fn without_audition(&self, tried: &HashSet<String>) -> Option<String> {
        let waits = |id: &String| {
            !tried.contains(id) && bundled_audition(id).is_none() && !self.audition_path(id).is_file()
        };
        self.voices().list().into_iter().map(|v| v.id).find(waits)
    }

    fn prepared_clone(&self) -> PathBuf {
        self.paths.recordings().join("prepared.wav")
    }

    pub fn prepare_clone(&self, path: PathBuf, start: f32, cleaning: Cleaning) -> Result<()> {
        self.jobs.send(Job::PrepareClone { path, start, cleaning })?;
        Ok(())
    }

    pub fn enroll(&self, request: CloneRequest) -> Result<()> {
        self.check_clones()?;
        self.jobs.send(Job::Enroll(request))?;
        Ok(())
    }

    fn check_clones(&self) -> Result<()> {
        if self.is_pro() {
            return Ok(());
        }
        edition::check_clones(self.voices().list().iter().filter(|v| v.kind == Kind::Clone).count())
    }

    pub fn avatars(&self) -> Avatars {
        self.state().avatars.clone()
    }

    /// Give a voice a picture, or with `None` go back to the app's own choice.
    pub fn set_avatar(&self, voice: &str, picture: Option<String>) -> Result<()> {
        if let Some(picture) = &picture {
            avatar::check(picture)?;
        }
        let mut state = self.state();
        let mut avatars = state.avatars.clone();
        match picture {
            Some(picture) => avatars.insert(voice.to_string(), picture),
            None => avatars.remove(voice),
        };
        save(&self.paths, "avatars.json", &avatars)?;
        state.avatars = avatars;
        Ok(())
    }

    pub fn remove_voice(&self, id: &str) -> Result<()> {
        self.voices().remove(id)?;
        self.set_avatar(id, None)?;
        // The sample may never have been made.
        let _ = fs::remove_file(self.audition_path(id));
        Ok(())
    }

    // ---- rendering, on the worker thread ----

    fn run_task(&self, id: &str, renderer: &mut Renderer) -> Result<()> {
        let cancel = self.cancels.lock().expect("cancel lock").get(id).cloned().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) || self.task(id).is_err() {
            return Ok(());
        }
        let task = self.update(id, |t| t.status = Status::Running)?;
        let first_run = task.output.is_none();
        match self.render_task(&task, renderer, &cancel) {
            Ok(true) => {
                let task = self.update(id, |t| {
                    t.status = Status::Done;
                    t.finished_at = now_ms();
                })?;
                // Reading a block again is not a new file.
                if first_run { self.count(&task) } else { Ok(()) }
            }
            Ok(false) => {
                // Gone if the user deleted it while it ran.
                let _ = self.update(id, |t| t.status = Status::Cancelled);
                Ok(())
            }
            Err(error) => {
                let _ = self.update(id, |t| {
                    t.status = Status::Failed;
                    t.error = Some(format!("{error:#}"));
                });
                Ok(())
            }
        }
    }

    fn render_task(&self, task: &Task, renderer: &mut Renderer, cancel: &AtomicBool) -> Result<bool> {
        let mut started = Instant::now();
        let todo: Vec<usize> = (0..task.blocks.len())
            .filter(|i| !task.blocks[*i].done || !self.block_path(&task.id, *i).is_file())
            .collect();
        if !todo.is_empty() {
            let block = |i: &usize| {
                let b = &task.blocks[*i];
                let english_voice = task.english_voice.clone();
                Block { text: b.text.clone(), voice: b.voice.clone(), english_voice, speed: b.speed, emotion: b.emotion }
            };
            let blocks: Vec<Block> = todo.iter().map(block).collect();
            let dictionary = Dictionary::new(&self.dictionary());
            let mut total = 0;
            let mut on = |progress: Progress| -> Result<()> {
                match progress {
                    Progress::Loading => (self.emit)(Event::Loading { task: task.id.clone() }),
                    Progress::Planned { chunks } => {
                        // Loading the models says nothing about reading speed.
                        started = Instant::now();
                        total = chunks;
                        (self.emit)(Event::Progress { task: task.id.clone(), done: 0, total });
                    }
                    Progress::Chunk { done } => {
                        (self.emit)(Event::Progress { task: task.id.clone(), done, total });
                    }
                    Progress::Block { index, rendered } => {
                        let index = todo[index];
                        audio::write_wav(&self.block_path(&task.id, index), &rendered.audio)?;
                        let task = self.update(&task.id, |t| {
                            let block = &mut t.blocks[index];
                            block.done = true;
                            block.take += 1;
                            block.seconds = rendered.audio.len() as f32 / SAMPLE_RATE as f32;
                            block.cues = rendered.cues;
                        })?;
                        if !self.is_pro() {
                            edition::check_length(edition::read_so_far(&task))?;
                        }
                    }
                }
                Ok(())
            };
            if !renderer.render(&blocks, &self.voices(), &dictionary, &task.tuning, cancel, &mut on)? {
                // Counted as well, or a task that was stopped looks faster than it is.
                // The update fails when the user deleted the task while it ran.
                let _ = self.update(&task.id, |t| t.render_seconds += started.elapsed().as_secs_f32());
                return Ok(false);
            }
        }
        let task = self.task(&task.id)?;
        let (audio, cues, late) = self.mix(&task)?;
        if !self.is_pro() {
            edition::check_length(audio.len() as f32 / SAMPLE_RATE as f32)?;
        }
        let output = match &task.output {
            // Reading a block again replaces the file the user already knows.
            Some(path) => path.clone(),
            None => free_path(&self.output_dir(), &task.title, task.format.extension()),
        };
        let seconds = audio.len() as f32 / SAMPLE_RATE as f32;
        self.write_output(audio, &cues, &output, task.format, task.subtitles)?;
        self.update(&task.id, |t| {
            t.output = Some(output);
            t.seconds = seconds;
            t.late_cues = late;
            t.render_seconds += started.elapsed().as_secs_f32();
        })?;
        Ok(true)
    }

    /// Join the blocks. Subtitles go to their own time and are sped up when
    /// longer than their slot; the count of those still late is returned.
    fn mix(&self, task: &Task) -> Result<(Vec<f32>, Vec<Cue>, usize)> {
        let max_fit = self.settings().max_fit;
        let (mut out, mut cues, mut late) = (Vec::new(), Vec::new(), 0);
        for (i, block) in task.blocks.iter().enumerate() {
            let mut take = audio::read_wav(&self.block_path(&task.id, i))?;
            let mut rate = 1.0;
            if let Some(start) = block.start_ms {
                let start = samples(start);
                if out.len() < start {
                    out.resize(start, 0.0);
                }
                // Free time before the next subtitle may be used as well.
                if let Some(next) = task.blocks.get(i + 1).and_then(|b| b.start_ms) {
                    let room = samples(next).saturating_sub(out.len()).max(1);
                    let needed = take.len() as f32 / room as f32;
                    if needed > 1.0 {
                        rate = needed.min(max_fit);
                        take = time_stretch(&take, rate, SAMPLE_RATE);
                        late += usize::from(needed > max_fit * 1.02);
                    }
                }
            }
            let offset = millis(out.len());
            let at = |ms: u64| offset + (ms as f32 / rate) as u64;
            for cue in &block.cues {
                let cue = Cue { start_ms: at(cue.start_ms), end_ms: at(cue.end_ms), text: cue.text.clone() };
                cues.extend(srt::split_cue(&cue));
            }
            out.extend(take);
            if block.start_ms.is_none() && i + 1 < task.blocks.len() {
                out.extend(audio::silence(block.pause_ms));
            }
        }
        Ok((out, cues, late))
    }

    fn write_output(&self, mut audio: Vec<f32>, cues: &[Cue], path: &Path, format: Format, subtitles: bool) -> Result<()> {
        let Settings { kbps, loudness, .. } = self.settings();
        if let Some(target) = loudness.lufs() {
            loudness::set(&mut audio, target);
        }
        match format {
            Format::Wav => audio::write_wav(path, &audio)?,
            Format::Mp3 => encode::encode(&audio, path, Compressed::Mp3, kbps)?,
            Format::M4a => encode::encode(&audio, path, Compressed::M4a, kbps)?,
        }
        if subtitles {
            fs::write(path.with_extension("srt"), srt::format(cues))?;
        }
        Ok(())
    }

    fn count(&self, task: &Task) -> Result<()> {
        let days = {
            let mut state = self.state();
            let day = state.days.entry(today()).or_default();
            day.seconds += task.seconds;
            day.chars += task.chars;
            day.files += 1;
            day.render_seconds += task.render_seconds;
            state.days.clone()
        };
        save(&self.paths, "stats.json", &days)
    }

    fn run_audition(&self, voice: &str, renderer: &mut Renderer) -> Result<PathBuf> {
        let path = self.audition_path(voice);
        if !path.is_file() {
            let block = Block { text: sample_text(voice).into(), voice: voice.into(), english_voice: None, speed: 1.0, emotion: None };
            let mut on = |progress: Progress| match progress {
                Progress::Block { rendered, .. } => audio::write_wav(&path, &rendered.audio),
                _ => Ok(()),
            };
            let (dictionary, tuning) = (Dictionary::new(&[]), Tuning::default());
            renderer.render(&[block], &self.voices(), &dictionary, &tuning, &AtomicBool::new(false), &mut on)?;
        }
        Ok(path)
    }

    fn run_enroll(&self, request: CloneRequest) -> Result<VoiceInfo> {
        // Again, for two requests sent before the first voice was saved.
        self.check_clones()?;
        let clip = audio::read_wav(&self.prepared_clone()).context("prepare the sample first")?;
        let voice = clone::enroll(&self.paths.models(), &clip, self.settings().threads)?;
        let new = NewClone {
            name: request.name,
            gender: request.gender,
            description: request.description,
            cleaning: request.cleaning,
            consent: Consent { basis: request.basis, statement: request.statement, at: now_ms() },
        };
        self.voices().save(new, voice, &clip, now_ms())
    }

    fn report(&self, failure: Failure) {
        let message = "ENGINE_CRASHED".to_string();
        match failure {
            Failure::Task(id) => {
                // Gone if the user deleted it while it ran.
                let _ = self.update(&id, |t| {
                    t.status = Status::Failed;
                    t.error = Some(message);
                });
            }
            Failure::Audition(voice) => (self.emit)(Event::AuditionFailed { voice, message }),
            Failure::Clone => (self.emit)(Event::CloneFailed { message }),
            Failure::Nothing => {}
        }
    }

    fn handle(&self, job: Job, renderer: &mut Renderer) {
        // Samples made in advance are in no hurry.
        let _fast = (!matches!(job, Job::ReadAhead(_) | Job::Reload)).then(FullSpeed::new);
        match job {
            Job::Reload => {
                let s = self.settings();
                renderer.configure(s.precision.resolve(), s.workers, s.threads);
            }
            Job::Task(id) => {
                // The screen may still go dark; only sleep is held off.
                power::keep_awake(self.settings().keep_awake);
                if let Err(error) = self.run_task(&id, renderer) {
                    eprintln!("task {id}: {error:#}");
                }
                if self.idle() {
                    power::keep_awake(false);
                    (self.emit)(Event::Idle);
                }
            }
            Job::Audition(voice) => (self.emit)(match self.run_audition(&voice, renderer) {
                Ok(path) => Event::Audition { voice, path },
                Err(error) => Event::AuditionFailed { voice, message: format!("{error:#}") },
            }),
            Job::ReadAhead(voice) => {
                if let Err(error) = self.run_audition(&voice, renderer) {
                    eprintln!("sample of {voice}: {error:#}");
                }
            }
            Job::PrepareClone { path, start, cleaning } => {
                let out = self.prepared_clone();
                let made = clone::prepare(&self.paths.models(), &path, start, cleaning, self.settings().threads)
                    .and_then(|clip| audio::write_wav(&out, &clip).map(|()| clip.len()));
                (self.emit)(match made {
                    Ok(len) => Event::ClonePrepared { path: out, seconds: len as f32 / SAMPLE_RATE as f32 },
                    Err(error) => Event::CloneFailed { message: format!("{error:#}") },
                });
            }
            Job::Enroll(request) => (self.emit)(match self.run_enroll(request) {
                Ok(voice) => Event::Cloned { voice },
                Err(error) => Event::CloneFailed { message: format!("{error:#}") },
            }),
        }
    }
}

fn worker(studio: &std::sync::Weak<Studio>, queue: &Receiver<Job>, renderer: &mut Renderer) {
    // Voices read ahead already, so one that fails is not tried forever.
    let mut tried = HashSet::new();
    let mut quiet = START_QUIET;
    loop {
        // What the user asked for always goes before reading ahead.
        let job = match queue.recv_timeout(std::mem::take(&mut quiet)) {
            Err(RecvTimeoutError::Timeout) => {
                let Some(studio) = studio.upgrade() else { return };
                let [(vietnamese, _), _] = studio.model_status();
                match studio.without_audition(&tried).filter(|_| vietnamese) {
                    Some(voice) => {
                        tried.insert(voice.clone());
                        Ok(Job::ReadAhead(voice))
                    }
                    None => {
                        drop(studio);
                        queue.recv_timeout(IDLE_UNLOAD)
                    }
                }
            }
            received => received,
        };
        match job {
            Ok(job) => {
                let Some(studio) = studio.upgrade() else { return };
                // A job for a task says that one waits, not which: tasks are read
                // in the order they were made, so one that was stopped and taken
                // up again keeps its place among those still waiting.
                let job = match job {
                    Job::Task(_) => match studio.next_queued() {
                        Some(id) => Job::Task(id),
                        None => continue,
                    },
                    other => other,
                };
                let failed = job.failure();
                // A crash inside an engine fails this job, not the queue behind it.
                if catch_unwind(AssertUnwindSafe(|| studio.handle(job, renderer))).is_err() {
                    renderer.unload();
                    studio.report(failed);
                }
            }
            Err(RecvTimeoutError::Timeout) => renderer.unload(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One group of blocks per `||` part; inside a part, one block per paragraph,
/// so a single paragraph can be read again later.
fn text_groups(blocks: &[TaskBlock]) -> Vec<Vec<TaskBlock>> {
    let mut groups = Vec::new();
    for block in blocks {
        for part in split_batch(&block.text) {
            let paragraphs = part.lines().map(str::trim).filter(|l| !l.is_empty());
            groups.push(paragraphs.map(|line| TaskBlock { text: line.to_string(), ..block.clone() }).collect());
        }
    }
    groups
}

fn short_title(text: &str) -> String {
    let line = without_cues(text).split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(TITLE_CHARS) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line,
    }
}

/// A path in `dir` that no file uses yet, from a title made safe for Windows.
fn free_path(dir: &Path, title: &str, extension: &str) -> PathBuf {
    let safe = |c: char| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c };
    let clean: String = title.chars().map(safe).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches(['.', ' ', '…']);
    let reserved = ["con", "prn", "aux", "nul"].contains(&clean.to_lowercase().as_str());
    let stem = if clean.is_empty() || reserved { "audio" } else { clean };
    (1..)
        .map(|n| if n == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({n}).{extension}") })
        .map(|name| dir.join(name))
        .find(|path| !path.exists())
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str) -> TaskBlock {
        let json = serde_json::json!({ "text": text, "voice": "v", "speed": 1.0, "pauseMs": 300 });
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn text_splits_into_files_and_paragraphs() {
        let groups = text_groups(&[block("Tập một\n\nđoạn hai || Tập hai")]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Tập một", "đoạn hai"]);
    }

    #[test]
    fn file_names_are_safe_and_unique() {
        let dir = std::env::temp_dir().join(format!("chicken-names-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let name = |title: &str, ext: &str| free_path(&dir, title, ext).file_name().unwrap().to_owned();
        assert_eq!(name("Tập 1: \"Mở đầu\"?", "mp3"), "Tập 1 Mở đầu.mp3");
        fs::write(dir.join("Tập 1 Mở đầu.mp3"), b"x").unwrap();
        assert_eq!(name("Tập 1: \"Mở đầu\"?", "mp3"), "Tập 1 Mở đầu (2).mp3");
        assert_eq!(name("..", "wav"), "audio.wav");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn titles_leave_out_the_sounds() {
        assert_eq!(short_title("[cười] Chào  anh"), "Chào anh");
    }

    #[test]
    fn pictures_survive_a_restart() {
        let root = std::env::temp_dir().join(format!("chicken-avatars-{}", std::process::id()));
        let studio = Studio::start(Paths { root: root.clone() }, |_| {}).unwrap();
        studio.set_avatar("vi:a", Some("f03".into())).unwrap();
        studio.set_avatar("vi:b", Some("m04".into())).unwrap();
        studio.set_avatar("vi:b", None).unwrap();
        assert!(studio.set_avatar("vi:a", Some("nonsense".into())).is_err());
        drop(studio);
        let studio = Studio::start(Paths { root: root.clone() }, |_| {}).unwrap();
        assert_eq!(studio.avatars(), [("vi:a".to_string(), "f03".to_string())].into());
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_reading_before_can_be_used_again() {
        let (studio, root) = free_studio("previous");
        let tone = |level: f32| vec![level; samples(500)];
        let mut first = block("bản một");
        (first.done, first.seconds, first.take) = (true, 0.5, 1);
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": "t", "title": "t", "kind": "text", "status": "done", "createdAt": 1, "blocks": [first],
            "tuning": Tuning::default(), "format": "wav", "subtitles": false, "chars": 7,
            "output": root.join("t.wav")
        }))
        .unwrap();
        studio.state().tasks.push(task);
        assert_eq!(studio.use_previous("t", 0).unwrap_err().to_string(), "NO_PREVIOUS");
        audio::write_wav(&studio.block_path("t", 0), &tone(0.1)).unwrap();
        let wait = || {
            let until = Instant::now() + std::time::Duration::from_secs(20);
            while studio.task("t").unwrap().is_active() && Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            studio.task("t").unwrap()
        };
        let voice = studio.voices().list()[0].id.clone();
        // No engine is installed here, so the new reading fails: the old one is still kept.
        studio.regenerate("t", 0, "bản hai".into(), voice.clone(), 1.2, None).unwrap();
        let failed = wait();
        assert!(failed.status == Status::Failed && failed.blocks[0].previous.is_some(), "{failed:?}");
        studio.regenerate("t", 0, "bản ba".into(), voice, 1.2, None).unwrap();
        assert_eq!(wait().blocks[0].previous.as_ref().unwrap().text, "bản một");
        // Going back needs no engine and joins the file again.
        studio.use_previous("t", 0).unwrap();
        let back = wait();
        assert!(back.status == Status::Done && back.blocks[0].text == "bản một" && back.blocks[0].previous.is_none(), "{back:?}");
        assert!(root.join("t.wav").is_file() && studio.block_path("t", 0).is_file());
        // With two whole readings, they change places each time.
        audio::write_wav(&studio.previous_path("t", 0), &tone(0.3)).unwrap();
        let other = crate::store::Take { text: "bản mới".into(), ..back.blocks[0].reading() };
        studio.update("t", |t| t.blocks[0].previous = Some(other)).unwrap();
        for (text, level) in [("bản mới", 0.3), ("bản một", 0.1)] {
            studio.use_previous("t", 0).unwrap();
            let task = wait();
            let sound = audio::read_wav(&studio.block_path("t", 0)).unwrap();
            assert!(task.blocks[0].text == text && (sound[100] - level).abs() < 0.01, "{task:?}");
        }
        studio.clean_cache().unwrap();
        assert!(studio.task("t").unwrap().blocks[0].previous.is_none() && !studio.previous_path("t", 0).exists());
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn subtitles_keep_their_time_and_speed_up_to_fit() {
        let root = std::env::temp_dir().join(format!("chicken-mix-{}", std::process::id()));
        let studio = Studio::start(Paths { root: root.clone() }, |_| {}).unwrap();
        let mut blocks = vec![block("một"), block("hai"), block("ba")];
        for (b, (start, end)) in blocks.iter_mut().zip([(1000, 2000), (2000, 2500), (6000, 7000)]) {
            (b.start_ms, b.end_ms) = (Some(start), Some(end));
            b.cues = vec![Cue { start_ms: 0, end_ms: 1200, text: b.text.clone() }];
        }
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": "t", "title": "t", "kind": "srt", "status": "done", "createdAt": 1, "blocks": blocks,
            "tuning": Tuning::default(), "format": "wav", "subtitles": true, "chars": 3
        }))
        .unwrap();
        let tone: Vec<f32> = (0..samples(1200)).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        for i in 0..3 {
            audio::write_wav(&studio.block_path("t", i), &tone).unwrap();
        }
        let (audio, cues, late) = studio.mix(&task).unwrap();
        assert_eq!(late, 0);
        // 1.2 s squeezed into a 1 s slot; the second may use the free time after it.
        assert!((1990..=2010).contains(&cues[1].start_ms), "{cues:?}");
        assert!((3190..=3210).contains(&cues[1].end_ms), "{cues:?}");
        assert_eq!(cues[2].start_ms, 6000);
        assert!((7190..=7210).contains(&millis(audio.len())));
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_bundled_voice_plays_its_sample_at_once() {
        // Made again with `examples/make_auditions.rs` when the voices change,
        // so the sample of a withdrawn voice goes with it.
        let root = std::env::temp_dir().join(format!("chicken-auditions-{}", std::process::id()));
        let (send, events) = channel();
        let send = Mutex::new(send);
        let studio = Studio::start_as(false, Paths { root: root.clone() }, move |e| {
            let _ = send.lock().unwrap().send(e);
        })
        .unwrap();
        let bundled = |v: &VoiceInfo| matches!(v.kind, Kind::Donated | Kind::English);
        let voices: HashSet<_> = studio.voices().list().into_iter().filter(bundled).map(|v| v.id).collect();
        assert_eq!(bundled_auditions().map(|(id, _)| id.to_string()).collect::<HashSet<_>>(), voices);
        // No engine is installed here, so nothing could be read on the spot.
        for id in &voices {
            studio.audition(id).unwrap();
            let Ok(Event::Audition { voice, path }) = events.try_recv() else { panic!("{id} has to wait") };
            assert_eq!(&voice, id);
            let (sound, rate) = vieneu_core::enroll::read_mono(&path).unwrap();
            assert!((2.0..12.0).contains(&(sound.len() as f32 / rate as f32)), "{id}");
        }
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_clone_is_read_ahead_once() {
        let (studio, root) = free_studio("ahead");
        let consent = Consent { basis: "self".into(), statement: "ok".into(), at: 1 };
        let new = NewClone { name: "Tôi".into(), gender: String::new(), description: String::new(), cleaning: Cleaning::Light, consent };
        let voice = vieneu_core::voice::Voice { speaker_emb: vec![1.0; 192], ref_codes: vec![vec![1; 16]] };
        let id = studio.voices().save(new, voice, &[0.1; 4800], 1234).unwrap().id;
        assert_eq!(studio.without_audition(&HashSet::new()), Some(id.clone()));
        assert_ne!(studio.without_audition(&HashSet::from([id.clone()])), Some(id.clone()));
        audio::write_wav(&studio.audition_path(&id), &[0.1; 4800]).unwrap();
        assert_ne!(studio.without_audition(&HashSet::new()), Some(id));
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    fn free_studio(name: &str) -> (Arc<Studio>, PathBuf) {
        let root = std::env::temp_dir().join(format!("chicken-free-{name}-{}", std::process::id()));
        (Studio::start_as(false, Paths { root: root.clone() }, |_| {}).unwrap(), root)
    }

    fn request(kind: TaskKind, blocks: Vec<TaskBlock>) -> NewTask {
        let (tuning, format) = (Tuning::default(), Format::Wav);
        NewTask { title: String::new(), kind, blocks, tuning, english_voice: None, format, subtitles: false }
    }

    #[test]
    fn a_task_taken_up_again_keeps_its_place() {
        let (studio, root) = free_studio("order");
        let task = |id: &str, at: u64, status: &str| -> Task {
            serde_json::from_value(serde_json::json!({
                "id": id, "title": id, "kind": "text", "status": status, "createdAt": at, "blocks": [block("một")],
                "tuning": Tuning::default(), "format": "wav", "subtitles": false, "chars": 3
            }))
            .unwrap()
        };
        studio.state().tasks.extend([task("c", 3, "queued"), task("a", 1, "done"), task("b", 2, "cancelled")]);
        assert_eq!(studio.next_queued().as_deref(), Some("c"));
        // Stopped, then taken up again: it goes before what was made after it.
        studio.state().tasks.iter_mut().find(|t| t.id == "b").unwrap().status = Status::Queued;
        assert_eq!(studio.next_queued().as_deref(), Some("b"));
        studio.state().tasks.iter_mut().for_each(|t| t.status = Status::Done);
        assert_eq!(studio.next_queued(), None);
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_free_edition_makes_one_short_file_at_a_time() {
        let (studio, root) = free_studio("limits");
        let refused = |kind, blocks| studio.create(request(kind, blocks)).unwrap_err().to_string();
        assert_eq!(refused(TaskKind::Text, vec![block("một || hai")]), "PRO_BATCH");
        assert_eq!(refused(TaskKind::Text, vec![block("một"), block("hai")]), "PRO_BATCH");
        assert_eq!(refused(TaskKind::Script, vec![block("một")]), "PRO_SCRIPT");
        assert_eq!(refused(TaskKind::Text, vec![block(&"một ".repeat(12_000))]), "PRO_LENGTH");
        let cue = |end: u64| TaskBlock { start_ms: Some(end - 1000), end_ms: Some(end), ..block("một") };
        assert_eq!(refused(TaskKind::Srt, vec![cue(2_000), cue(31 * 60_000)]), "PRO_LENGTH");
        // Within the limits, only the made-up voice is refused.
        assert!(refused(TaskKind::Srt, vec![cue(2_000), cue(30 * 60_000)]).starts_with("VOICE_MISSING"));
        assert!(refused(TaskKind::Text, vec![block("một\nhai")]).starts_with("VOICE_MISSING"));
        assert!(studio.tasks().is_empty());
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_free_edition_stops_at_thirty_minutes_of_sound() {
        let part = |seconds: f32| TaskBlock { done: true, seconds, ..block("một") };
        let task = |kind: &str, blocks: Vec<TaskBlock>| -> Task {
            serde_json::from_value(serde_json::json!({
                "id": "t", "title": "t", "kind": kind, "status": "running", "createdAt": 1, "blocks": blocks,
                "tuning": Tuning::default(), "format": "wav", "subtitles": false, "chars": 3
            }))
            .unwrap()
        };
        let read = |t: &Task| edition::check_length(edition::read_so_far(t));
        assert!(read(&task("text", vec![part(1000.0), part(800.0)])).is_ok());
        assert!(read(&task("text", vec![part(1000.0), part(900.0)])).is_err());
        // Blocks not read yet do not count.
        assert!(read(&task("text", vec![part(1000.0), TaskBlock { done: false, ..part(900.0) }])).is_ok());
    }

    #[test]
    fn pro_has_no_limits() {
        let root = std::env::temp_dir().join(format!("chicken-pro-{}", std::process::id()));
        let studio = Studio::start_as(true, Paths { root: root.clone() }, |_| {}).unwrap();
        let error = studio.create(request(TaskKind::Script, vec![block(&"một ".repeat(12_000))])).unwrap_err();
        assert!(error.to_string().starts_with("VOICE_MISSING"), "{error}");
        drop(studio);
        fs::remove_dir_all(root).unwrap();
    }
}

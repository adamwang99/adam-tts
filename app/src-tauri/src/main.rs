#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod recover;
mod update;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use studio_core::avatar::Avatars;
use studio_core::clone::{self, Cleaning, Report};
use studio_core::dictionary::Entry;
use studio_core::edition;
use studio_core::emotion::Emotion;
use studio_core::lang::{detect, Lang};
use studio_core::markup::without_cues;
use studio_core::paths::Paths;
use studio_core::store::{Days, Format, Settings, Task};
use studio_core::studio::{CloneRequest, NewTask, Studio};
use studio_core::voices::VoiceInfo;
use studio_core::{audio, srt};
use sysinfo::{Disks, System};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_opener::OpenerExt;
use vieneu_core::import::import_document;

type Shared<'a> = State<'a, Arc<Studio>>;
type Reply<T> = Result<T, String>;

const MAX_RECORDING_BYTES: usize = 200 << 20;

fn message(error: impl Into<anyhow::Error>) -> String {
    format!("{:#}", error.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Engine {
    installed: bool,
    bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    version: &'static str,
    pro: bool,
    /// The longest file the free edition makes, in seconds.
    free_seconds: f32,
    free_clones: usize,
    vietnamese: Engine,
    english: Engine,
    settings: Settings,
    dictionary: Vec<Entry>,
    voices: Vec<VoiceInfo>,
    tasks: Vec<Task>,
    days: Days,
    avatars: Avatars,
    output_dir: PathBuf,
    data_dir: PathBuf,
    precision: String,
    cores: usize,
}

#[tauri::command(async)]
fn boot(studio: Shared) -> Boot {
    let [vietnamese, english] = studio.model_status().map(|(installed, bytes)| Engine { installed, bytes });
    let settings = studio.settings();
    Boot {
        version: env!("CARGO_PKG_VERSION"),
        pro: studio.is_pro(),
        free_seconds: edition::FREE_SECONDS,
        free_clones: edition::FREE_CLONES,
        vietnamese,
        english,
        precision: format!("{:?}", settings.precision.resolve()).to_lowercase(),
        settings,
        dictionary: studio.dictionary(),
        voices: studio.voices().list(),
        tasks: studio.tasks(),
        days: studio.days(),
        avatars: studio.avatars(),
        output_dir: studio.output_dir(),
        data_dir: studio.paths.root.clone(),
        cores: std::thread::available_parallelism().map_or(1, usize::from),
    }
}

#[tauri::command(async)]
fn days(studio: Shared) -> Days {
    studio.days()
}

#[tauri::command(async)]
fn set_settings(app: AppHandle, studio: Shared, settings: Settings) -> Reply<()> {
    studio.set_settings(settings).map_err(message)?;
    allow_folder(&app, &studio.output_dir());
    Ok(())
}

#[tauri::command(async)]
fn set_dictionary(studio: Shared, entries: Vec<Entry>) -> Reply<()> {
    studio.set_dictionary(entries).map_err(message)
}

#[tauri::command]
fn install(studio: Shared, vietnamese: bool, english: bool) {
    studio.install(vietnamese, english);
}

#[tauri::command]
fn cancel_install(studio: Shared) {
    studio.cancel_install();
}

#[tauri::command(async)]
fn create_task(studio: Shared, request: NewTask) -> Reply<Vec<String>> {
    studio.create(request).map_err(message)
}

#[tauri::command(async)]
fn cancel_task(studio: Shared, id: String) -> Reply<()> {
    studio.cancel(&id).map_err(message)
}

#[tauri::command(async)]
fn resume_task(studio: Shared, id: String) -> Reply<()> {
    studio.resume(&id).map_err(message)
}

#[tauri::command(async)]
fn regenerate(
    studio: Shared,
    id: String,
    index: usize,
    text: String,
    voice: String,
    speed: f32,
    emotion: Option<Emotion>,
) -> Reply<()> {
    studio.regenerate(&id, index, text, voice, speed, emotion).map_err(message)
}

#[tauri::command(async)]
fn use_previous(studio: Shared, id: String, index: usize) -> Reply<()> {
    studio.use_previous(&id, index).map_err(message)
}

#[tauri::command(async)]
fn delete_tasks(studio: Shared, ids: Vec<String>, files: bool) -> Reply<()> {
    studio.delete(&ids, files).map_err(message)
}

#[tauri::command(async)]
fn export_task(studio: Shared, id: String, path: PathBuf) -> Reply<()> {
    let format = match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("wav") => Format::Wav,
        Some("mp3") => Format::Mp3,
        Some("m4a") => Format::M4a,
        _ => return Err("UNKNOWN_FORMAT".into()),
    };
    studio.export(&id, &path, format).map_err(message)
}

#[tauri::command(async)]
fn clean_cache(studio: Shared) -> Reply<u64> {
    studio.clean_cache().map_err(message)
}

#[tauri::command(async)]
fn waveform(path: PathBuf, bins: usize) -> Reply<Vec<f32>> {
    let (samples, _) = vieneu_core::enroll::read_mono(&path).map_err(message)?;
    Ok(audio::peaks(&samples, bins.clamp(10, 2000)))
}

#[tauri::command]
fn block_path(studio: Shared, id: String, index: usize, previous: bool) -> PathBuf {
    if previous { studio.previous_path(&id, index) } else { studio.block_path(&id, index) }
}

#[tauri::command(async)]
fn voices(studio: Shared) -> Vec<VoiceInfo> {
    studio.voices().list()
}

#[tauri::command(async)]
fn audition(studio: Shared, voice: String) -> Reply<()> {
    studio.audition(&voice).map_err(message)
}

#[tauri::command(async)]
fn remove_voice(studio: Shared, id: String) -> Reply<()> {
    studio.remove_voice(&id).map_err(message)
}

#[tauri::command(async)]
fn rename_voice(studio: Shared, id: String, name: String, gender: String, description: String) -> Reply<()> {
    studio.voices().rename(&id, &name, &gender, &description).map_err(message)
}

#[tauri::command(async)]
fn set_avatar(studio: Shared, voice: String, picture: Option<String>) -> Reply<()> {
    studio.set_avatar(&voice, picture).map_err(message)
}

#[tauri::command(async)]
fn analyze_sample(app: AppHandle, path: PathBuf) -> Reply<Report> {
    let report = clone::analyze(&path).map_err(message)?;
    // Lets the page play back the file the user picked.
    let _ = app.asset_protocol_scope().allow_file(&path);
    Ok(report)
}

/// Keep a microphone recording, sent by the page as a WAV file.
#[tauri::command(async)]
fn save_recording(studio: Shared, request: tauri::ipc::Request<'_>) -> Reply<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("expected audio bytes".into()) };
    if bytes.len() > MAX_RECORDING_BYTES || !bytes.starts_with(b"RIFF") {
        return Err("not a WAV recording".into());
    }
    let path = studio.paths.recordings().join("recording.wav");
    fs::create_dir_all(studio.paths.recordings()).map_err(message)?;
    fs::write(&path, bytes).map_err(message)?;
    Ok(path)
}

#[tauri::command(async)]
fn prepare_clone(studio: Shared, path: PathBuf, start: f32, cleaning: Cleaning) -> Reply<()> {
    studio.prepare_clone(path, start, cleaning).map_err(message)
}

#[tauri::command(async)]
fn enroll_voice(studio: Shared, request: CloneRequest) -> Reply<()> {
    studio.enroll(request).map_err(message)
}

#[derive(Serialize)]
struct Document {
    name: String,
    text: String,
}

#[tauri::command(async)]
fn read_documents(paths: Vec<PathBuf>) -> Reply<Vec<Document>> {
    let mut documents = Vec::new();
    for path in paths {
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = import_document(&path).map_err(|e| format!("{name}: {e:#}"))?;
        documents.push(Document { name, text });
    }
    Ok(documents)
}

/// The readable documents of a folder, in natural name order.
#[tauri::command(async)]
fn list_documents(folder: PathBuf) -> Reply<Vec<PathBuf>> {
    let known = |p: &Path| {
        let extension = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        ["txt", "md", "docx", "pdf"].contains(&extension.as_str())
    };
    let entries = fs::read_dir(folder).map_err(message)?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file() && known(p)).collect();
    paths.sort_by_cached_key(|p| natural_key(&p.file_name().unwrap_or_default().to_string_lossy()));
    Ok(paths)
}

/// Pads numbers, so "tập 2" sorts before "tập 10".
fn natural_key(name: &str) -> String {
    let (mut out, mut digits) = (String::new(), String::new());
    for c in name.to_lowercase().chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push_str(&format!("{digits:0>12}"));
            digits.clear();
        }
        out.push(c);
    }
    if !digits.is_empty() {
        out.push_str(&format!("{digits:0>12}"));
    }
    out
}

#[tauri::command(async)]
fn read_srt(path: PathBuf) -> Reply<Vec<srt::Cue>> {
    let bytes = fs::read(&path).map_err(message)?;
    let source = String::from_utf8(bytes).map_err(|_| "NOT_UTF8".to_string())?;
    srt::parse(&source).map_err(message)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Detected {
    lang: Lang,
    /// Vietnamese typed without its marks.
    unaccented: bool,
}

#[tauri::command(async)]
fn detect_language(text: String) -> Detected {
    // The names of sounds, as in `[cười]`, say nothing about the language.
    let text = without_cues(&text);
    Detected { lang: detect(&text), unaccented: studio_core::lang::is_unaccented_vietnamese(&text) }
}

/// Show a produced file in Explorer, or open the output folder.
#[tauri::command(async)]
fn reveal(app: AppHandle, studio: Shared, path: Option<PathBuf>) -> Reply<()> {
    if let Some(path) = path {
        let ours = studio.tasks().iter().any(|t| t.output.as_ref() == Some(&path));
        if !ours {
            return Err("not a file made by this app".into());
        }
        if path.exists() {
            return app.opener().reveal_item_in_dir(path).map_err(message);
        }
    }
    let folder = studio.output_dir();
    fs::create_dir_all(&folder).map_err(message)?;
    app.opener().open_path(folder.to_string_lossy(), None::<&str>).map_err(message)
}

/// Pages the app may open in the browser; nothing else.
const SITES: [&str; 3] = ["https://adamusesai.com/", "https://www.facebook.com/", "https://github.com/adamwang99"];

#[tauri::command(async)]
fn open_site(app: AppHandle, url: String) -> Reply<()> {
    if !SITES.iter().any(|site| url.starts_with(site)) {
        return Err("not a page of this app".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(message)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Machine {
    cpu_percent: f32,
    memory_used: u64,
    memory_total: u64,
    app_memory: u64,
    disk_free: u64,
}

#[tauri::command(async)]
fn machine(studio: Shared, system: State<'_, Mutex<System>>) -> Machine {
    let mut system = system.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    system.refresh_cpu_usage();
    system.refresh_memory();
    let pid = sysinfo::Pid::from_u32(std::process::id());
    system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    let disks = Disks::new_with_refreshed_list();
    let home = disks
        .list()
        .iter()
        .filter(|d| studio.paths.root.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    Machine {
        cpu_percent: system.global_cpu_usage(),
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        app_memory: system.process(pid).map_or(0, |p| p.memory()),
        disk_free: home.map_or(0, |d| d.available_space()),
    }
}

/// Let the page play audio from a folder.
fn allow_folder(app: &AppHandle, folder: &Path) {
    let _ = fs::create_dir_all(folder);
    let _ = app.asset_protocol_scope().allow_directory(folder, false);
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let studio = Studio::start_licensed(Paths::locate(), move |event| {
                // The window is gone only during shutdown, when nobody listens.
                let _ = handle.emit("studio", event);
            })?;
            let paths = &studio.paths;
            for folder in [paths.auditions(), paths.recordings(), paths.voices(), studio.output_dir()] {
                allow_folder(app.handle(), &folder);
            }
            app.asset_protocol_scope().allow_directory(paths.tasks(), true)?;
            for task in studio.tasks() {
                // Files made before the output folder was changed.
                if let Some(output) = task.output {
                    let _ = app.asset_protocol_scope().allow_file(output);
                }
            }
            app.manage(studio);
            app.manage(Mutex::new(System::new()));
            app.manage(update::Found::default());
            app.manage(update::Package::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot,
            days,
            set_settings,
            set_dictionary,
            install,
            cancel_install,
            create_task,
            cancel_task,
            resume_task,
            regenerate,
            use_previous,
            delete_tasks,
            export_task,
            clean_cache,
            waveform,
            block_path,
            voices,
            audition,
            remove_voice,
            rename_voice,
            set_avatar,
            analyze_sample,
            save_recording,
            prepare_clone,
            enroll_voice,
            read_documents,
            list_documents,
            read_srt,
            detect_language,
            reveal,
            open_site,
            machine,
            update::check_update,
            update::download_update,
            update::install_update,
            recover::find_old_data,
            recover::inspect_old_data,
            recover::restore_old_data,
            recover::keep_old_data,
            recover::remove_old_data,
        ])
        .build(tauri::generate_context!())
        .expect("the app window could not start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                update::install_on_exit(app);
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_sort_by_number() {
        let mut names = vec!["Tập 10.txt", "Tập 2.txt", "tập 1.txt"];
        names.sort_by_cached_key(|n| super::natural_key(n));
        assert_eq!(names, ["tập 1.txt", "Tập 2.txt", "Tập 10.txt"]);
    }
}

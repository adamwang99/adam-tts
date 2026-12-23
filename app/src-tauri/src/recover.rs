//! Old data left by an earlier copy somewhere else: found, brought home or removed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use studio_core::merge::Summary;
use studio_core::recover::{self, Found, Places};
use studio_core::studio::Studio;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{allow_folder, message, Reply};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Copied {
    done: u64,
    total: u64,
}

#[tauri::command(async)]
pub fn find_old_data(studio: State<'_, Arc<Studio>>) -> Vec<Found> {
    recover::find(&studio.paths, &Places::of_this_computer())
}

#[tauri::command(async)]
pub fn inspect_old_data(studio: State<'_, Arc<Studio>>, path: PathBuf) -> Reply<Found> {
    recover::inspect(&studio.paths, &path).map_err(message)
}

#[tauri::command(async)]
pub fn restore_old_data(app: AppHandle, studio: State<'_, Arc<Studio>>, path: PathBuf) -> Reply<Summary> {
    let mut last = Instant::now() - Duration::from_secs(1);
    let summary = recover::restore(&studio, &path, |done, total| {
        if done == total || last.elapsed() >= Duration::from_millis(150) {
            last = Instant::now();
            let _ = app.emit("restore", Copied { done, total });
        }
    })
    .map_err(message)?;
    // The window may play what came home without a restart.
    allow_folder(&app, &studio.output_dir());
    for output in studio.tasks().into_iter().filter_map(|task| task.output) {
        let _ = app.asset_protocol_scope().allow_file(output);
    }
    Ok(summary)
}

#[tauri::command(async)]
pub fn keep_old_data(studio: State<'_, Arc<Studio>>, path: PathBuf) -> Reply<()> {
    recover::keep(&studio.paths, &path).map_err(message)
}

#[tauri::command(async)]
pub fn remove_old_data(studio: State<'_, Arc<Studio>>, path: PathBuf) -> Reply<()> {
    recover::remove(&studio.paths, &path).map_err(message)
}

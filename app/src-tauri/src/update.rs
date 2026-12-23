//! New versions of the free edition: look for one, fetch it in the background,
//! and install it when the app closes, or at once when the user says so. The feed and the public key are in `tauri.conf.json`. A package must
//! carry our signature, made for exactly the version the feed announces.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use studio_core::edition;
use studio_core::paths::Paths;
use studio_core::power;
use studio_core::store::keep_copy;
use studio_core::studio::Studio;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The version found last, kept until the user installs it.
#[derive(Default)]
pub struct Found(Mutex<Option<Update>>);

/// The installer fetched and checked against our signature.
#[derive(Default)]
pub struct Package(Mutex<Option<(Update, Vec<u8>)>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVersion {
    version: String,
    notes: String,
    /// A portable copy has no installer to replace it; the user downloads it.
    installable: bool,
}

/// The newer version, if there is one.
#[tauri::command]
pub async fn check_update(app: AppHandle, found: State<'_, Found>) -> Result<Option<NewVersion>, String> {
    if edition::PRO {
        // The public feed holds the free edition, which must not replace Pro.
        return Ok(None);
    }
    let failed = |error| format!("UPDATE_CHECK: {error}");
    let update = app.updater().map_err(failed)?.check().await.map_err(failed)?;
    let new = update.as_ref().map(|u| NewVersion {
        version: u.version.clone(),
        notes: u.body.clone().unwrap_or_default(),
        installable: !Paths::is_portable(),
    });
    *lock(&found.0) = update;
    Ok(new)
}

fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Fetch the version found, unless it is here already.
async fn fetch(app: &AppHandle) -> Result<(), String> {
    let update = lock(&app.state::<Found>().0).clone().ok_or("UPDATE_CHECK: nothing to install")?;
    if lock(&app.state::<Package>().0).as_ref().is_some_and(|(have, _)| have.version == update.version) {
        return Ok(());
    }
    let (mut got, mut shown) = (0, 101);
    let package = update
        .download(
            |bytes, total| {
                got += bytes as u64;
                let percent = total.filter(|t| *t > 0).map_or(0, |t| got * 100 / t);
                if percent != shown {
                    shown = percent;
                    // Without a window there is nobody to tell.
                    let _ = app.emit("update", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("UPDATE_DOWNLOAD: {e}"))?;
    *lock(&app.state::<Package>().0) = Some((update, package));
    Ok(())
}

/// Fetch the version found, to be installed when the app closes.
#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<(), String> {
    fetch(&app).await
}

/// Close the app, install the version found and open it again. Returns only
/// when that did not work.
#[tauri::command]
pub async fn install_update(app: AppHandle, studio: State<'_, Arc<Studio>>) -> Result<(), String> {
    studio.check_idle().map_err(|e| e.to_string())?;
    fetch(&app).await?;
    // Reading may have started while the package came in.
    studio.check_idle().map_err(|e| e.to_string())?;
    keep_copy(&studio.paths).map_err(|e| format!("UPDATE_DOWNLOAD: {e:#}"))?;
    let (update, package) = lock(&app.state::<Package>().0).clone().ok_or("UPDATE_CHECK: nothing to install")?;
    update.install(package).map_err(|e| format!("UPDATE_DOWNLOAD: {e}"))
}

/// The user closed the app: install what was fetched, and stay closed. When
/// anything is wrong, this version simply stays; the next start tries again.
pub fn install_on_exit(app: &AppHandle) {
    let Some((update, package)) = lock(&app.state::<Package>().0).take() else { return };
    let studio = app.state::<Arc<Studio>>();
    // An installer that Windows stops halfway would leave no program behind.
    if !studio.settings().check_updates || Paths::is_portable() || power::session_is_ending() {
        return;
    }
    if keep_copy(&studio.paths).is_ok() {
        let _ = update.restart_after_install(false).install(package);
    }
}

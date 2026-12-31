//! New versions of OpenRack. The installer must be signed with our key, and for that exact version.

use tauri::{ipc::Channel, AppHandle};
#[cfg(windows)]
use {std::sync::Mutex, std::time::Duration, tauri::Manager, tauri_plugin_updater::{Update, UpdaterExt}};

/// The version found by the last check.
#[cfg(windows)]
#[derive(Default)]
pub struct Found(Mutex<Option<Update>>);

/// The number of the new version, or nothing when this is the latest.
#[cfg(windows)]
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    let updater = app.updater_builder().timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let found = updater.check().await.map_err(|e| e.to_string())?.map(|mut u| {
        // The limit above is for the question, not for the download.
        u.timeout = Some(Duration::from_secs(900));
        u
    });
    let version = found.as_ref().map(|u| u.version.clone());
    *app.state::<Found>().0.lock().unwrap() = found;
    Ok(version)
}

/// Downloads and installs what the last check found, telling the percentage. OpenRack closes and opens again.
#[cfg(windows)]
#[tauri::command]
pub async fn install_update(app: AppHandle, progress: Channel<u64>) -> Result<(), String> {
    use tauri_plugin_window_state::{AppHandleExt, StateFlags};
    let update = app.state::<Found>().0.lock().unwrap().clone().ok_or("nothing to install")?;
    let (mut done, mut last) = (0, 0);
    let bytes = update
        .download(
            |n, total| {
                done += n as u64;
                let now = total.filter(|t| *t > 0).map_or(0, |t| (done * 100 / t).min(100));
                if now != last {
                    last = now;
                    let _ = progress.send(now);
                }
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    // Installing ends the program at once, so the usual save on exit does not happen.
    let _ = app.save_window_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
    // It is opened again with the same arguments, which can say to stay hidden.
    let mark = crate::updated_mark(&app)?;
    let _ = std::fs::write(&mark, "");
    update.install(bytes).map_err(|e| {
        let _ = std::fs::remove_file(mark);
        e.to_string()
    })
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn check_update(_app: AppHandle) -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn install_update(_app: AppHandle, _progress: Channel<u64>) -> Result<(), String> {
    Err("not available here".into())
}

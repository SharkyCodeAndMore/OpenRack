#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod after;
mod art;
#[cfg(windows)]
mod direct;
mod lock;
mod open;
mod themes;
mod update;

use openrack_scan::{Game, Launch};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

/// The last scan. The interface only sends ids, never paths to run.
#[derive(Default)]
struct Games(Mutex<Vec<Game>>);

type Res<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct Folders {
    config: PathBuf,
    covers: PathBuf,
    art: PathBuf,
    icons: PathBuf,
}

fn folders(app: &AppHandle) -> Res<Folders> {
    let data = app.path().app_data_dir().map_err(err)?;
    let cache = app.path().app_cache_dir().map_err(err)?;
    Ok(Folders { config: data.join("config.json"), covers: data.join("covers"), art: cache.join("art"), icons: cache.join("icons") })
}

/// Games added by hand live in the settings file.
#[derive(Deserialize)]
struct Manual {
    name: String,
    path: PathBuf,
}

fn manual(config: &Path) -> Vec<Game> {
    let text = std::fs::read_to_string(config).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let list: Vec<Manual> = serde_json::from_value(v["manual"].clone()).unwrap_or_default();
    list.into_iter()
        .filter(|m| m.path.exists())
        .map(|m| {
            let mut g = Game::new("manual", &m.path.to_string_lossy(), &m.name, Launch::Exe { path: m.path.clone(), args: vec![] });
            g.dir = m.path.parent().map(Path::to_path_buf);
            g
        })
        .collect()
}

/// Adds saved art and lets the window read those pictures, and only those.
fn finish(app: &AppHandle, f: &Folders, g: &mut Game) {
    art::apply_saved(&f.art, g);
    if let Some(c) = art::custom(&f.covers, &g.id) {
        g.cover = Some(c);
    }
    for p in [&g.cover, &g.hero, &g.logo, &g.icon].into_iter().flatten() {
        let _ = app.asset_protocol_scope().allow_file(p);
    }
}

#[tauri::command]
async fn games(app: AppHandle, state: State<'_, Games>) -> Res<Vec<Game>> {
    let a = app.clone();
    let list = tauri::async_runtime::spawn_blocking(move || -> Res<Vec<Game>> {
        let f = folders(&a)?;
        let mut list = openrack_scan::scan(&f.icons);
        #[allow(unused_mut)]
        for mut g in manual(&f.config) {
            #[cfg(windows)]
            if let Launch::Exe { path, .. } = &g.launch {
                g.icon = openrack_scan::icon::cached(path, &f.icons);
            }
            if !list.iter().any(|o| o.id == g.id) {
                list.push(g);
            }
        }
        list.iter_mut().for_each(|g| finish(&a, &f, g));
        Ok(list)
    })
    .await
    .map_err(err)??;
    *state.0.lock().unwrap() = list.clone();
    Ok(list)
}

fn find(state: &State<'_, Games>, id: &str) -> Res<Game> {
    state.0.lock().unwrap().iter().find(|g| g.id == id).cloned().ok_or_else(|| "unknown game".into())
}

fn put(state: &State<'_, Games>, g: &Game) {
    if let Some(o) = state.0.lock().unwrap().iter_mut().find(|o| o.id == g.id) {
        *o = g.clone();
    }
}

/// Looks online for the cover of one game and returns the game with it.
#[tauri::command]
async fn find_art(app: AppHandle, state: State<'_, Games>, id: String) -> Res<Game> {
    let mut g = find(&state, &id)?;
    let g = tauri::async_runtime::spawn_blocking(move || -> Res<Game> {
        let f = folders(&app)?;
        art::download(&f.art, &g).map_err(err)?;
        finish(&app, &f, &mut g);
        Ok(g)
    })
    .await
    .map_err(err)??;
    put(&state, &g);
    Ok(g)
}

/// Uses a picture as the cover, or goes back to the original when there is no path.
#[tauri::command]
fn set_cover(app: AppHandle, id: String, path: Option<PathBuf>) -> Res<()> {
    art::set_custom(&folders(&app)?.covers, &id, path.as_deref()).map_err(err)
}

/// Opens a game. With `direct`, tries without the launcher first.
/// Returns true or false when that attempt showed whether the game can do it, and null when it was not tried.
#[tauri::command]
async fn launch(state: State<'_, Games>, id: String, direct: bool, close: bool) -> Res<Option<bool>> {
    let g = find(&state, &id)?;
    tauri::async_runtime::spawn_blocking(move || start(&g, direct, close)).await.map_err(err)?.map_err(err)
}

fn start(g: &Game, direct: bool, close: bool) -> std::io::Result<Option<bool>> {
    #[cfg(windows)]
    let ours = g.source == "steam" && !direct::launcher_running(g);
    #[cfg(not(windows))]
    let _ = close;
    #[allow(unused_mut)]
    let mut learned = None;
    #[cfg(windows)]
    // With the launcher already open there is nothing to avoid, and it keeps the time and the cloud saves.
    if direct && matches!(g.source.as_str(), "steam" | "epic") && !direct::launcher_running(g) {
        match direct::program(g).map(|exe| direct::attempt(g, &exe)) {
            Some(direct::Outcome::Direct) => return Ok(Some(true)),
            Some(direct::Outcome::Needs { started: true }) => {
                if ours {
                    after::watch(g, close);
                }
                return Ok(Some(false));
            }
            _ => learned = Some(false),
        }
    }
    #[cfg(not(windows))]
    let _ = direct;
    open::launch(&g.launch)?;
    #[cfg(windows)]
    if ours {
        after::watch(g, close);
    } else if g.source == "riot" {
        after::watch_riot();
    }
    Ok(learned)
}

#[tauri::command]
async fn open_folder(state: State<'_, Games>, id: String) -> Res<()> {
    let dir = find(&state, &id)?.dir.filter(|d| d.is_dir()).ok_or("no folder")?;
    tauri::async_runtime::spawn_blocking(move || open::folder(&dir)).await.map_err(err)?.map_err(err)
}

fn lock_file(app: &AppHandle) -> Res<PathBuf> {
    Ok(folders(app)?.config.with_file_name("lock.txt"))
}

#[tauri::command]
fn has_password(app: AppHandle) -> Res<bool> {
    Ok(lock::is_set(&lock_file(&app)?))
}

#[tauri::command]
async fn check_password(app: AppHandle, password: String) -> Res<bool> {
    let f = lock_file(&app)?;
    tauri::async_runtime::spawn_blocking(move || slow_no(lock::matches(&f, &password))).await.map_err(err)
}

#[tauri::command]
async fn change_password(app: AppHandle, current: String, new: String) -> Res<bool> {
    let f = lock_file(&app)?;
    tauri::async_runtime::spawn_blocking(move || lock::change(&f, &current, &new).map(slow_no)).await.map_err(err)?
}

/// A wrong password takes a moment, so that trying many is not practical.
fn slow_no(ok: bool) -> bool {
    if !ok {
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    ok
}

#[tauri::command]
fn load_config(app: AppHandle) -> Res<Option<serde_json::Value>> {
    let Ok(t) = std::fs::read_to_string(folders(&app)?.config) else { return Ok(None) };
    Ok(serde_json::from_str(&t).ok())
}

#[tauri::command]
fn save_config(app: AppHandle, config: serde_json::Value) -> Res<()> {
    let p = folders(&app)?.config;
    std::fs::create_dir_all(p.parent().unwrap()).map_err(err)?;
    // Written aside and renamed, so a power cut cannot leave half a file.
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&config).map_err(err)?).map_err(err)?;
    std::fs::rename(tmp, p).map_err(err)
}

fn main() {
    #[cfg(windows)]
    if after::handled() {
        return;
    }
    use tauri_plugin_window_state::StateFlags;
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build()).manage(update::Found::default());
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED).build())
        .plugin(tauri_plugin_dialog::init())
        .manage(Games::default())
        .setup(|app| {
            themes::watch(app.handle().clone());
            Ok(())
        })
        .on_page_load(|w, p| {
            // Shown once the page is there, to avoid a blank flash.
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = w.window().show();
            }
        })
        .invoke_handler(tauri::generate_handler![games, find_art, set_cover, launch, open_folder, load_config, save_config, has_password, check_password, change_password, themes::themes, themes::install_theme, themes::share_theme, themes::open_themes, themes::picture, themes::pick_picture, themes::save_picture, themes::set_mine, update::check_update, update::install_update])
        .run(tauri::generate_context!())
        .expect("OpenRack could not start");
}

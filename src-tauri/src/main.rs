#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod after;
mod art;
#[cfg(windows)]
mod back;
#[cfg(windows)]
mod direct;
#[cfg(windows)]
mod hello;
mod home;
mod lock;
mod open;
mod themes;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod tray;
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
fn finish(app: &AppHandle, f: &Folders, images: &art::Images, g: &mut Game) {
    art::apply_saved(&f.art, g);
    if let Some(c) = images.get(&g.id, false) {
        g.cover = Some(c);
    }
    if let Some(h) = images.get(&g.id, true) {
        g.hero = Some(h);
    }
    for p in [&g.cover, &g.hero, &g.logo, &g.icon].into_iter().flatten() {
        let _ = app.asset_protocol_scope().allow_file(p);
    }
}

#[tauri::command]
async fn games(app: AppHandle, state: State<'_, Games>, labels: [String; 2]) -> Res<Vec<Game>> {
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
        art::rename_old(&f.covers, &list, &labels);
        let images = art::Images::load(&f.covers);
        list.iter_mut().for_each(|g| finish(&a, &f, &images, g));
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
        finish(&app, &f, &art::Images::load(&f.covers), &mut g);
        Ok(g)
    })
    .await
    .map_err(err)??;
    put(&state, &g);
    Ok(g)
}

/// Uses a picture as the cover or the background, or goes back to the original when there is no path.
/// Away from the window, like everything that can wait for a disk or another program.
#[tauri::command(async)]
fn set_cover(app: AppHandle, state: State<'_, Games>, id: String, background: bool, path: Option<PathBuf>, label: String) -> Res<()> {
    let g = find(&state, &id)?;
    let f = folders(&app)?;
    let done = art::set_custom(&f.covers, &id, background, path.as_deref(), &g.name, &label).map_err(err);
    let small = small_file(&f);
    if path.is_some_and(|p| p == small) {
        let _ = std::fs::remove_file(small);
    }
    done
}

fn small_file(f: &Folders) -> PathBuf {
    f.art.with_file_name("smaller.webp")
}

/// Keeps for `set_cover` a picture that the window made smaller, and says where.
#[tauri::command(async)]
fn keep_smaller(app: AppHandle, request: tauri::ipc::Request<'_>) -> Res<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("not a picture".into()) };
    if !bytes.starts_with(b"RIFF") {
        return Err("not a picture".into());
    }
    let p = small_file(&folders(&app)?);
    std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&p, bytes)).map_err(err)?;
    Ok(p)
}

/// Shows where OpenRack keeps the pictures chosen for a game: its cover, its background or both.
#[tauri::command]
async fn show_picture(app: AppHandle, id: String) -> Res<()> {
    let covers = folders(&app)?.covers;
    let images = art::Images::load(&covers);
    let all: Vec<_> = [false, true].into_iter().filter_map(|hero| images.get(&id, hero)).collect();
    tauri::async_runtime::spawn_blocking(move || open::files(&all)).await.map_err(err)?.map_err(err)
}

/// Opens a game. With `direct`, tries without the launcher first.
/// With `back`, the window comes back when the game ends, or now if it could not be opened.
/// Returns true or false when that attempt showed whether the game can do it, and null when it was not tried.
#[tauri::command]
async fn launch(app: AppHandle, state: State<'_, Games>, id: String, direct: bool, close: bool, back: bool) -> Res<Option<bool>> {
    let g = find(&state, &id)?;
    let game = g.clone();
    #[cfg(windows)]
    let copies = if back { back::Copies::of(&g, &state.0.lock().unwrap()) } else { None };
    let done = tauri::async_runtime::spawn_blocking(move || {
        start(&g, direct, close).map_err(err)
    })
    .await
    .map_err(err)?;
    #[cfg(windows)]
    if back {
        match done {
            Ok(_) => back::when_it_ends(&app, game, copies),
            Err(_) => tray::bring(&app),
        }
    }
    #[cfg(not(windows))]
    let _ = (app, back, game);
    done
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

/// Games that their launcher wants to update, by id. It only reads small files that the launchers write.
#[tauri::command]
async fn updates() -> Res<std::collections::HashMap<String, openrack_scan::Update>> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(|| {
        let awake = direct::win::processes().iter().any(|p| p.name == "steam.exe");
        openrack_scan::windows::updates(awake).into_iter().collect()
    })
    .await
    .map_err(err);
    #[cfg(not(windows))]
    Ok(Default::default())
}

/// Asks Steam to update a game without opening it. Steam has no request only for that, but checking
/// the files goes first in its queue and brings the game up to date.
#[tauri::command]
async fn update_game(state: State<'_, Games>, id: String, close: bool) -> Res<()> {
    let g = find(&state, &id)?;
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || {
        let ours = !direct::launcher_running(&g);
        // First the watcher, to be ready when the window comes up. With Steam already in sight, it stays as it is.
        if !after::steam_in_sight() {
            after::watch_update(&g, ours && close);
        }
        open::update(&g.id)?;
        Ok(())
    })
    .await
    .map_err(err)?
    .map_err(|e: std::io::Error| err(e));
    #[cfg(not(windows))]
    {
        let _ = (g, close);
        Err("not available".into())
    }
}

/// Achievements unlocked and in total, as they are now.
#[tauri::command]
async fn achievements(state: State<'_, Games>, id: String) -> Res<Option<(u32, u32)>> {
    let g = find(&state, &id)?;
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || openrack_scan::windows::achievements(&g.id)).await.map_err(err);
    #[cfg(not(windows))]
    Ok(g.achievements)
}

/// Steam's own list of downloads, to pause or cancel there.
#[tauri::command(async)]
fn open_downloads() -> Res<()> {
    open::launch(&Launch::Uri("steam://open/downloads".into())).map_err(err)
}

/// The launchers that can be opened on their own.
#[tauri::command(async)]
fn launchers() -> Vec<&'static str> {
    #[cfg(windows)]
    return ["steam", "epic", "xbox", "riot", "battlenet", "ea", "ubisoft", "gog", "rockstar"].into_iter().filter(|s| openrack_scan::windows::launcher(s).is_some()).collect();
    #[cfg(not(windows))]
    Vec::new()
}

#[tauri::command]
async fn open_launcher(source: String) -> Res<()> {
    #[cfg(windows)]
    {
        let l = openrack_scan::windows::launcher(&source).ok_or("not installed")?;
        tauri::async_runtime::spawn_blocking(move || open::launch(&l)).await.map_err(err)?.map_err(err)
    }
    #[cfg(not(windows))]
    Err(format!("not available: {source}"))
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

/// What can be done about a forgotten password.
#[derive(serde::Serialize)]
struct Forgotten {
    /// Windows Hello can confirm who it is.
    hello: bool,
    /// The file to delete by hand when it cannot.
    file: PathBuf,
}

#[tauri::command]
async fn forgot_password(app: AppHandle) -> Res<Forgotten> {
    let file = lock_file(&app)?;
    #[cfg(windows)]
    let hello = tauri::async_runtime::spawn_blocking(hello::ready).await.map_err(err)?;
    #[cfg(not(windows))]
    let hello = false;
    Ok(Forgotten { hello, file })
}

/// Saves a new password once Windows Hello says yes. The interface cannot skip that step.
#[cfg(windows)]
#[tauri::command]
async fn reset_password(app: AppHandle, window: tauri::WebviewWindow, new: String, why: String) -> Res<bool> {
    if new.is_empty() {
        return Err("empty".into());
    }
    let (f, w) = (lock_file(&app)?, window.hwnd().map_err(err)?.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        let yes = hello::confirms(w, &why)?;
        if yes {
            lock::set(&f, &new)?;
        }
        Ok(yes)
    })
    .await
    .map_err(err)?
}

#[cfg(not(windows))]
#[tauri::command]
fn reset_password() -> Res<bool> {
    Err("not available".into())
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

#[cfg(windows)]
use tray::{asked, come_back, is_quiet, quit, rest, step_aside, tray};

/// Whether Windows opens OpenRack when it starts.
#[tauri::command]
fn startup(app: AppHandle) -> bool {
    #[cfg(windows)]
    return startup::is_on(&app.package_info().name);
    #[cfg(not(windows))]
    drop(app);
    #[cfg(not(windows))]
    false
}

#[tauri::command]
fn set_startup(app: AppHandle, on: bool) -> Res<()> {
    #[cfg(windows)]
    return startup::set(&app.package_info().name, on).map_err(err);
    #[cfg(not(windows))]
    Err(format!("not available: {} {on}", app.package_info().name))
}

/// Left by an update, so OpenRack comes back in sight even if Windows had opened it hidden.
#[cfg(windows)]
fn updated_mark(app: &AppHandle) -> Res<PathBuf> {
    Ok(folders(app)?.config.with_file_name(".updated"))
}

/// Opened by Windows, and the person wants only the icon.
#[cfg(windows)]
fn starts_hidden(app: &AppHandle) -> bool {
    let updated = updated_mark(app).is_ok_and(|p| std::fs::remove_file(p).is_ok());
    if updated || !std::env::args().any(|a| a == startup::FLAG) {
        return false;
    }
    let text = folders(app).ok().and_then(|f| std::fs::read_to_string(f.config).ok()).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    v["startHidden"].as_bool().unwrap_or(true) && v["tray"].as_bool().unwrap_or(true)
}

#[cfg(not(windows))]
#[tauri::command]
fn asked() -> Option<String> {
    None
}

#[cfg(not(windows))]
#[tauri::command]
fn is_quiet() -> bool {
    false
}

#[cfg(not(windows))]
#[tauri::command]
fn rest() {}

#[cfg(not(windows))]
#[tauri::command]
fn come_back() {}

#[cfg(not(windows))]
#[tauri::command]
fn tray() {}

#[cfg(not(windows))]
#[tauri::command]
fn step_aside() {}

#[cfg(not(windows))]
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

fn main() {
    #[cfg(windows)]
    if after::handled() {
        return;
    }
    use tauri_plugin_window_state::StateFlags;
    let mut context = tauri::generate_context!();
    context.config_mut().identifier = home::identifier(&context.config().identifier, &context.package_info().name);
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build()).manage(update::Found::default()).manage(tray::Stay::default()).manage(back::Last::default()).on_window_event(tray::on_window_event);
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _| {
            #[cfg(windows)]
            if !_args.iter().any(|a| a == startup::FLAG) {
                tray::bring(app);
            }
            #[cfg(not(windows))]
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
            #[cfg(windows)]
            if starts_hidden(app.handle()) {
                tray::set_quiet(app.handle());
            }
            themes::watch(app.handle().clone());
            Ok(())
        })
        .on_page_load(|w, p| {
            // Shown once the page is there, to avoid a blank flash.
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                #[cfg(windows)]
                if is_quiet(w.app_handle().clone()) {
                    return;
                }
                let _ = w.window().show();
                #[cfg(windows)]
                tray::raise(&w.window());
                #[cfg(not(windows))]
                let _ = w.window().set_focus();
            }
        })
        .invoke_handler(tauri::generate_handler![games, find_art, set_cover, keep_smaller, show_picture, launch, launchers, open_launcher, updates, update_game, achievements, open_downloads, open_folder, load_config, save_config, has_password, check_password, change_password, forgot_password, reset_password, tray, quit, step_aside, asked, is_quiet, rest, come_back, startup, set_startup, themes::themes, themes::install_theme, themes::share_theme, themes::open_themes, themes::picture, themes::pick_picture, themes::save_picture, themes::set_mine, update::check_update, update::install_update])
        .build(context)
        .expect("OpenRack could not start")
        .run(|_app, _event| {
            #[cfg(windows)]
            tray::on_run_event(_app, _event);
        });
}

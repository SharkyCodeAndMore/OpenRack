//! The icon next to the clock. With it, closing the window leaves OpenRack there.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindow, Window, WindowEvent};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

const ID: &str = "main";

/// Whether closing the window keeps OpenRack open. Off until the interface says so: without it, closing has to close.
#[derive(Default)]
pub struct Stay {
    on: AtomicBool,
    /// Goes up each time the window leaves or comes back.
    turn: AtomicU32,
    /// A window is on its way, so a double click does not make two.
    making: AtomicBool,
    /// The page is there without its window: Windows opened OpenRack, or a game was chosen in the icon.
    quiet: AtomicBool,
    /// The game chosen in the icon, until the page takes it.
    asked: Mutex<Option<String>>,
    /// What the menu shows. A page that is still loading does not know its games yet.
    games: Mutex<Vec<Group>>,
}

/// Some games under a title, for the menu of the icon.
#[derive(Clone, serde::Deserialize)]
pub struct Group {
    title: String,
    /// Id and name.
    games: Vec<(String, String)>,
}

/// Before the ids of games in the menu.
const GAME: &str = "game:";

/// Puts the icon with these texts and games, or takes it away.
#[tauri::command]
pub fn tray(app: AppHandle, on: bool, open: String, quit: String, games: Option<Vec<Group>>) -> Result<(), String> {
    if let Some(g) = games {
        *app.state::<Stay>().games.lock().unwrap() = g;
    }
    let done = if on { put(&app, &open, &quit) } else { Ok(drop(app.remove_tray_by_id(ID))) };
    // Without an icon there would be no way back to the window.
    let on = on && done.is_ok();
    app.state::<Stay>().on.store(on, Relaxed);
    if !on && app.state::<Stay>().quiet.load(Relaxed) {
        bring(&app);
    }
    done.map_err(|e| e.to_string())
}

fn put(app: &AppHandle, open: &str, quit: &str) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    for g in app.state::<Stay>().games.lock().unwrap().iter() {
        menu.append(&MenuItem::new(app, plain(&g.title), false, None::<&str>)?)?;
        for (id, name) in &g.games {
            menu.append(&MenuItem::with_id(app, format!("{GAME}{id}"), plain(name), true, None::<&str>)?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    menu.append(&MenuItem::with_id(app, "open", open, true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", quit, true, None::<&str>)?)?;
    if let Some(t) = app.tray_by_id(ID) {
        t.set_icon(Some(figure()))?;
        return t.set_menu(Some(menu));
    }
    TrayIconBuilder::with_id(ID).tooltip(&app.package_info().name).menu(&menu).show_menu_on_left_click(false).icon(figure())
    .on_menu_event(|app, e| match e.id().as_ref() {
        "open" => bring(app),
        "quit" => app.exit(0),
        id => {
            if let Some(id) = id.strip_prefix(GAME) {
                ask(app, id);
            }
        }
    })
    .on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            bring(t.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

/// In a menu, & marks the letter to press.
fn plain(s: &str) -> String {
    s.replace('&', "&&")
}

/// Opens a game from the icon. The page does it, as with its own button; without one, it is made out of sight.
fn ask(app: &AppHandle, id: &str) {
    let s = app.state::<Stay>();
    *s.asked.lock().unwrap() = Some(id.into());
    let w = app.get_webview_window("main");
    if !w.as_ref().is_some_and(|w| w.is_visible().unwrap_or(false)) {
        s.quiet.store(true, Relaxed);
        // The page stays until it says that it is done.
        s.turn.fetch_add(1, Relaxed);
    }
    match w {
        Some(w) => drop(w.emit("asked", ())),
        None => make(app),
    }
}

/// The game chosen in the icon, once.
#[tauri::command]
pub fn asked(app: AppHandle) -> Option<String> {
    app.state::<Stay>().asked.lock().unwrap().take()
}

/// Whether the page is there without its window.
#[tauri::command]
pub fn is_quiet(app: AppHandle) -> bool {
    app.state::<Stay>().quiet.load(Relaxed)
}

pub fn set_quiet(app: &AppHandle) {
    app.state::<Stay>().quiet.store(true, Relaxed);
}

/// The page has nothing left to do out of sight, so it can go. If the window was opened meanwhile, it stays.
#[tauri::command]
pub fn rest(app: AppHandle) {
    if app.state::<Stay>().quiet.load(Relaxed) {
        if let Some(w) = app.get_webview_window("main") {
            tuck(&w);
        }
    }
}

/// Shows the window from the page.
#[tauri::command]
pub fn come_back(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || bring(&a));
}

/// Only the figure, like the icons beside it: white, or black on a light taskbar.
fn figure() -> tauri::image::Image<'static> {
    if openrack_scan::windows::light_taskbar() {
        tauri::include_image!("icons/tray/dark.png")
    } else {
        tauri::include_image!("icons/tray/light.png")
    }
}

/// Closes for real, for the setting that closes OpenRack when a game opens.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

/// Out of the way while a game is open. Without the icon it is only minimized.
#[tauri::command]
pub fn step_aside(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if app.state::<Stay>().on.load(Relaxed) {
            tuck(&w);
        } else {
            let _ = w.minimize();
        }
    }
}

pub fn on_window_event(w: &Window, e: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = e {
        if w.state::<Stay>().on.load(Relaxed) {
            if let Some(w) = w.get_webview_window(w.label()) {
                api.prevent_close();
                tuck(&w);
            }
        }
    }
}

/// Hides the window, and soon after lets it go with its page: only the icon is left, and almost no memory.
fn tuck(w: &WebviewWindow) {
    let app = w.app_handle().clone();
    let _ = w.emit("tucked", true);
    let _ = app.save_window_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
    let _ = w.hide();
    let _ = w.as_ref().hide();
    let turn = app.state::<Stay>().turn.fetch_add(1, Relaxed) + 1;
    std::thread::spawn(move || {
        // The page may still be saving, and coming right back is instant.
        std::thread::sleep(Duration::from_secs(30));
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            if a.state::<Stay>().turn.load(Relaxed) == turn {
                if let Some(w) = a.get_webview_window("main") {
                    let _ = w.destroy();
                }
            }
        });
    });
}

/// Without its window OpenRack goes on, unless it was asked to quit.
pub fn on_run_event(app: &AppHandle, e: RunEvent) {
    if let RunEvent::ExitRequested { code: None, api, .. } = e {
        if app.state::<Stay>().on.load(Relaxed) {
            api.prevent_exit();
        }
    }
}

/// Puts the window over the rest. Windows can refuse the focus when a game has just closed, but not this.
pub fn raise(w: &Window) {
    let _ = w.set_always_on_top(true);
    let _ = w.set_always_on_top(false);
    let _ = w.set_focus();
}

/// Makes the window. It shows itself once its page is there, unless it is to stay out of sight.
fn make(app: &AppHandle) {
    if !app.state::<Stay>().making.swap(true, Relaxed) {
        let app = app.clone();
        // On Windows a window cannot be made from inside an event.
        std::thread::spawn(move || {
            let _ = tauri::WebviewWindowBuilder::from_config(&app, &app.config().app.windows[0]).and_then(|b| b.build());
            app.state::<Stay>().making.store(false, Relaxed);
        });
    }
}

/// Shows the window, wherever it was.
pub fn bring(app: &AppHandle) {
    app.state::<Stay>().turn.fetch_add(1, Relaxed);
    app.state::<Stay>().quiet.store(false, Relaxed);
    let Some(w) = app.get_webview_window("main") else {
        return make(app);
    };
    let was = w.is_visible().unwrap_or(true);
    let _ = w.as_ref().show();
    let _ = w.unminimize();
    let _ = w.show();
    raise(&w.as_ref().window());
    if !was {
        let _ = w.emit("tucked", false);
    }
}

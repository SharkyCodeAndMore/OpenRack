//! The icon next to the clock. With it, closing the window leaves OpenRack there.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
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
}

/// Puts the icon with these texts, or takes it away.
#[tauri::command]
pub fn tray(app: AppHandle, on: bool, open: String, quit: String) -> Result<(), String> {
    let done = if on { put(&app, &open, &quit) } else { Ok(drop(app.remove_tray_by_id(ID))) };
    // Without an icon there would be no way back to the window.
    app.state::<Stay>().on.store(on && done.is_ok(), Relaxed);
    done.map_err(|e| e.to_string())
}

fn put(app: &AppHandle, open: &str, quit: &str) -> tauri::Result<()> {
    let menu = Menu::with_items(app, &[&MenuItem::with_id(app, "open", open, true, None::<&str>)?, &MenuItem::with_id(app, "quit", quit, true, None::<&str>)?])?;
    if let Some(t) = app.tray_by_id(ID) {
        t.set_icon(Some(figure()))?;
        return t.set_menu(Some(menu));
    }
    TrayIconBuilder::with_id(ID).tooltip("OpenRack").menu(&menu).show_menu_on_left_click(false).icon(figure())
    .on_menu_event(|app, e| match e.id().as_ref() {
        "open" => bring(app),
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            bring(t.app_handle());
        }
    })
    .build(app)?;
    Ok(())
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

/// Shows the window, wherever it was.
pub fn bring(app: &AppHandle) {
    app.state::<Stay>().turn.fetch_add(1, Relaxed);
    let Some(w) = app.get_webview_window("main") else {
        // On Windows a window cannot be made from inside an event. It shows itself once its page is there.
        if !app.state::<Stay>().making.swap(true, Relaxed) {
            let app = app.clone();
            std::thread::spawn(move || {
                let _ = tauri::WebviewWindowBuilder::from_config(&app, &app.config().app.windows[0]).and_then(|b| b.build());
                app.state::<Stay>().making.store(false, Relaxed);
            });
        }
        return;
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

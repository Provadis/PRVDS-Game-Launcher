//! The window and the tray icon: closing the window keeps the app running in
//! the tray, so playtime is still counted.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, Window, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

use crate::commands::{CmdResult, unexpected};
use crate::state::AppState;

/// Passed by the autostart entry: start in the tray, without a window.
pub const HIDDEN_ARG: &str = "--hidden";
/// Set before an update restarts the app, which passes on the arguments of
/// this start; the window should show again even if the app was autostarted.
pub const SHOW_AFTER_UPDATE: &str = "showAfterUpdate";

pub struct TrayMenu {
    open: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Öffnen", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("PRVDS Game Launcher")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(TrayMenu { open, quit });
    Ok(())
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Brings the window to the front, also out of the tray.
pub fn show(app: &AppHandle) {
    if let Some(w) = window(app) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Shows the window at the start, unless Windows started the app.
pub fn show_at_start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let updated = {
        let lib = state.lib.lock().unwrap();
        let set = matches!(lib.setting(SHOW_AFTER_UPDATE), Ok(Some(_)));
        if set {
            let _ = lib.set_setting(SHOW_AFTER_UPDATE, None);
        }
        set
    };
    let hidden = std::env::args().any(|a| a == HIDDEN_ARG);
    let problem = state.problem.lock().unwrap().is_some();
    if !hidden || updated || problem {
        show(app);
    }
}

/// Closing the window hides it, unless that is turned off. The first time,
/// the interface explains it before the window goes.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    static EXPLAINING: AtomicBool = AtomicBool::new(false);
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle();
    let state = app.state::<AppState>();
    if state.problem.lock().unwrap().is_some() {
        return;
    }
    let (to_tray, explained) = {
        let lib = state.lib.lock().unwrap();
        let get = |key| lib.setting(key).ok().flatten();
        (
            get("closeToTray").as_deref() != Some("false"),
            get("trayExplained").is_some(),
        )
    };
    if !to_tray {
        return;
    }
    api.prevent_close();
    // A second click on close hides it anyway, whatever the interface does.
    if explained || EXPLAINING.swap(true, Ordering::SeqCst) {
        let _ = window.hide();
    } else {
        let _ = window.emit("explain-tray", ());
    }
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(w) = window(&app) {
        let _ = w.hide();
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// The interface knows the language, so it names the menu entries.
#[tauri::command]
pub fn set_tray_texts(menu: State<TrayMenu>, open: String, quit: String) -> CmdResult<()> {
    menu.open.set_text(open).map_err(unexpected)?;
    menu.quit.set_text(quit).map_err(unexpected)
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> CmdResult<bool> {
    app.autolaunch().is_enabled().map_err(unexpected)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) -> CmdResult<()> {
    let auto = app.autolaunch();
    if on { auto.enable() } else { auto.disable() }.map_err(unexpected)
}

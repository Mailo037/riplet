//! Tray icon, single instance and quiet start. Tauri covers these on every system.
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

use crate::words::word;

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        super::set_webview_suspended(&window, false);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn single_instance() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_single_instance::init(|app, args, _| {
        // Lets any desktop start and stop dictation with a shortcut of its own.
        if args.iter().any(|arg| arg == "--toggle") {
            crate::toggle_from_outside(app);
            return;
        }
        if !args.iter().any(|arg| arg == "--background") {
            show_main(app);
        }
    })
}

pub fn background_launch() -> bool {
    std::env::args_os().skip(1).any(|arg| arg == "--background")
}

/// What Riplet does right now, in English.
static STATUS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(app, "open", word("Open Riplet"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", word("Quit Riplet"), true, None::<&str>)?;
    Menu::with_items(app, &[&open, &quit])
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut tray = TrayIconBuilder::with_id("riplet")
        .tooltip(format!("Riplet · {}", word("Ready")))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_main(tray.app_handle());
            }
        });
    // The menu bar of a Mac is light or dark, and macOS colours a plain shape to match.
    #[cfg(target_os = "macos")]
    {
        tray = tray
            .icon(tauri::include_image!("icons/menubar.png"))
            .icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn tray_status(app: &AppHandle, status: &str) {
    if let Ok(mut previous) = STATUS.lock() {
        if *previous == status {
            return;
        }
        *previous = status.to_owned();
    }
    show_status(app, status);
}

fn show_status(app: &AppHandle, status: &str) {
    if let Some(tray) = app.tray_by_id("riplet") {
        let _ = tray.set_tooltip(Some(format!("Riplet · {}", word(status))));
    }
}

/// Shows the menu and the status in the new language of the app.
pub fn translate_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("riplet"), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
    let status = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    show_status(app, if status.is_empty() { "Ready" } else { &status });
}

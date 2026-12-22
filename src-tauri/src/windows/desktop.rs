use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

use crate::words::word;

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        crate::windows::set_webview_suspended(&window, false);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn single_instance() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_single_instance::init(|app, args, _| {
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

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
    };
    let key = windows_sys::w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = windows_sys::w!("Riplet");
    let status = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = std::iter::once(b'"' as u16)
            .chain(exe.as_os_str().encode_wide())
            .chain("\" --background\0".encode_utf16())
            .collect::<Vec<_>>();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) }
    };
    if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(format!(
            "Could not update Windows startup settings: {}",
            std::io::Error::from_raw_os_error(status as i32)
        ))
    }
}

#[cfg(windows)]
pub fn pick_audio() -> Result<Option<std::path::PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let wide = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let title = wide(&format!("{}\0", word("Open audio")));
    let filter = wide(&format!(
        "{}\0*.wav;*.mp3;*.flac;*.m4a;*.ogg\0\0",
        word("Audio files")
    ));
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | OFN_EXPLORER,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            _ => Err("Windows could not open the file picker.".into()),
        };
    }
    let end = path.iter().position(|v| *v == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..end]).into()))
}

#[cfg(windows)]
pub fn process_name(target: isize) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    };
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(target as HWND, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
    }
    let exe = String::from_utf16_lossy(&path[..size as usize]);
    Some(
        std::path::Path::new(&exe)
            .file_name()?
            .to_str()?
            .to_lowercase(),
    )
}

#[cfg(not(windows))]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled {
        Err("Startup is supported on Windows only.".into())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
pub fn pick_audio() -> Result<Option<std::path::PathBuf>, String> {
    Err("The file picker is supported on Windows only.".into())
}
#[cfg(not(windows))]
pub fn process_name(_: isize) -> Option<String> {
    None
}

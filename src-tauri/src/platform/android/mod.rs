//! Riplet on Android. The app has the same pages and the same engines as on a computer. The
//! keyboard takes the place of the small bar, so there are no shortcuts, no tray and no pill.
mod host;
mod keyboard;
pub mod secrets;
pub mod update;

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{atomic::AtomicBool, mpsc::Sender};

use tauri::Manager;

use super::{Action, Permission, Permissions};
use crate::model_config::Engine;
use crate::whisper::EnginePackage;

pub const WHISPER: Option<EnginePackage> = None;

pub fn data_home() -> Option<PathBuf> {
    host::data()
}
pub fn prepare_app() {}

/// The engines are part of the app, see `scripts/android-engines.sh`.
pub fn bundled_engine(kind: &str) -> Option<Engine> {
    let name = match kind {
        "speech" => "libnemo-speech.so",
        _ => "libllama-server.so",
    };
    Some(Engine {
        path: host::engines()?.join(name),
        device: None,
        backend: Some("CPU".into()),
    })
}
pub fn install_engines(_: bool, _: &AtomicBool) -> Result<(), String> {
    let settings = crate::storage::Settings::default();
    if crate::runtime::status(&settings).speech.available {
        return Ok(());
    }
    Err("This phone is too old for Riplet.".into())
}
/// The engines look for their libraries next to them. When Riplet ends, Android ends them too.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    if let Some(folder) = host::engines() {
        command.env("LD_LIBRARY_PATH", folder);
    }
    command.spawn()
}
pub struct ProcessTree;
impl ProcessTree {
    pub fn attach(_: &Child) -> Result<Self, String> {
        Ok(Self)
    }
}

pub fn adapt_window(_: &mut tauri::utils::config::WindowConfig) {}
pub fn prepare_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let _ = keyboard::APP.set(window.app_handle().clone());
    Ok(())
}
/// Android closed the window and the person opens Riplet again, while the keyboard kept it running.
fn reopen() {
    let Some(app) = keyboard::APP.get() else { return };
    // The old window can still be on its way out. If it stays, Android only drew it anew.
    for _ in 0..300 {
        if app.get_webview_window("main").is_none() {
            let config = app.config().app.windows.iter().find(|config| config.label == "main");
            if let Some(Err(error)) = config.map(|config| crate::create_window(app, config)) {
                eprintln!("Could not open the window: {error}");
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
pub fn set_webview_suspended(_: &tauri::WebviewWindow, _: bool) {}
pub fn window_handle(_: &tauri::WebviewWindow) -> Option<isize> {
    None
}

pub fn system_language() -> &'static str {
    let language = host::call("language", &[]).unwrap_or_default();
    crate::words::CODES
        .into_iter()
        .find(|code| language.starts_with(code))
        .unwrap_or("en")
}
pub fn set_dialog_language(_: &str) {}

fn permission(name: &str) -> Permission {
    match host::call("permission", &[name]).as_deref() {
        Some("granted") => Permission::Granted,
        Some("denied") => Permission::Denied,
        _ => Permission::Open,
    }
}
/// Typing means that Riplet is turned on and chosen as the keyboard.
pub fn permissions() -> Permissions {
    Permissions {
        typing: permission("typing"),
        microphone: permission("microphone"),
    }
}
pub fn ask_for(name: &str) -> Result<(), String> {
    host::call("ask", &[name]);
    Ok(())
}
pub fn microphone_ready() -> Result<(), String> {
    if permission("microphone") != Permission::Granted {
        ask_for("microphone")?;
    }
    if permission("microphone") == Permission::Granted {
        return Ok(());
    }
    Err("Riplet may not use the microphone. Allow it in the settings of your phone.".into())
}

/// Other sound gets quieter for as long as this exists.
pub struct DuckGuard;
impl DuckGuard {
    pub fn start() -> Result<Self, String> {
        host::call("lowerOtherAudio", &["on"]);
        Ok(Self)
    }
}
impl Drop for DuckGuard {
    fn drop(&mut self) {
        host::call("lowerOtherAudio", &["off"]);
    }
}

/// Lets a download go on in the background and with the screen off, for as long as this exists.
pub struct KeepWorking;
impl KeepWorking {
    pub fn start() -> Self {
        host::call("keepWorking", &["on"]);
        Self
    }
}
impl Drop for KeepWorking {
    fn drop(&mut self) {
        host::call("keepWorking", &["off"]);
    }
}

pub fn insertion_target(target: isize) -> isize {
    target
}
pub fn foreground_window() -> isize {
    0
}
pub fn process_name(_: isize) -> Option<String> {
    None
}
/// `target` is the text field that was open when the dictation started.
pub fn insert(target: isize, text: &str, _: &str) -> Result<(), String> {
    match host::call("insert", &[&target.to_string(), text]) {
        Some(_) => Ok(()),
        None => Err("The text field is gone. Your text is in Riplet.".into()),
    }
}
pub fn selected_text(_: isize) -> Result<String, String> {
    Err("Voice editing does not work on Android yet.".into())
}
pub fn replace_selection(_: isize, _: &str, _: &str, _: &str) -> Result<(), String> {
    Err("Voice editing does not work on Android yet.".into())
}
pub fn copy(text: &str) -> Result<(), String> {
    host::call("copy", &[text]);
    Ok(())
}
pub fn pick_audio() -> Result<Option<PathBuf>, String> {
    Ok(host::call("pickAudio", &[]).map(Into::into))
}

pub fn set_shortcut(_: &str, _: &str, _: bool, _: bool, _: bool) -> Result<(), String> {
    Ok(())
}
pub fn set_recording(_: bool) {}
/// The keyboard sees the text before the cursor and adds the space itself, see `Keyboard.kt`.
pub fn typed() -> Option<u64> {
    None
}
pub fn start_hook(_: Sender<Action>) -> Result<(), String> {
    Ok(())
}
pub fn set_autostart(_: bool) -> Result<(), String> {
    Ok(())
}
pub fn background_launch() -> bool {
    false
}
pub fn install_tray(_: &tauri::AppHandle) -> tauri::Result<()> {
    Ok(())
}
pub fn translate_tray(_: &tauri::AppHandle) {}
pub fn tray_status(_: &tauri::AppHandle, _: &str) {}

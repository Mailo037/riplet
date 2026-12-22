//! The macOS version. So far it only lets Riplet start.
pub use super::keys::{set_recording, set_shortcut};
use super::Action;
use crate::engines::Pair;
use crate::whisper::EnginePackage;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{atomic::AtomicBool, mpsc::Sender};

pub const WHISPER: Option<EnginePackage> = None;
const ENGINES: &[Pair] = &[];

pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
}
pub fn prepare_app() {}
pub fn install_engines(cpu_only: bool, cancelled: &AtomicBool) -> Result<(), String> {
    crate::engines::install(ENGINES, cpu_only, cancelled)
}
pub fn prepare_window(_: &tauri::WebviewWindow) -> tauri::Result<()> {
    Ok(())
}
pub fn set_click_area(_: &tauri::WebviewWindow, _: (i32, i32, i32, i32)) {}
pub fn system_language() -> &'static str {
    "en"
}
pub fn set_dialog_language(_: &str) {}
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.spawn()
}
/// Closes a program with everything it started when it is dropped.
pub struct ProcessTree;
impl ProcessTree {
    pub fn attach(_: &Child) -> Result<Self, String> {
        Ok(Self)
    }
}
pub mod secrets {
    pub fn save(_origin: &str, _key: &str) -> Result<(), String> {
        Err("Riplet could not save the API key.".into())
    }
    pub fn load(_origin: &str) -> Option<String> {
        None
    }
    pub fn forget(_origin: &str) -> Result<(), String> {
        Ok(())
    }
}
pub fn start_hook(_: Sender<Action>) -> Result<(), String> {
    Err("Global dictation is not supported yet.".into())
}
pub fn insertion_target(target: isize) -> isize {
    target
}
pub fn foreground_window() -> isize {
    0
}
pub fn foreground_is_fullscreen(_: Option<(i32, i32, i32, i32)>) -> bool {
    false
}
pub fn cursor_work_area() -> Option<(i32, i32, i32, i32)> {
    None
}
pub fn window_handle(_: &tauri::WebviewWindow) -> Option<isize> {
    None
}
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}
pub fn primary_button_down() -> bool {
    false
}
pub fn move_window(_: isize, _: i32, _: i32) {}
pub fn insert(_: isize, _: &str, _: &str) -> Result<(), String> {
    Err("Text insertion is not supported yet.".into())
}
pub fn selected_text(_: isize) -> Result<String, String> {
    Err("Selected text is not supported yet.".into())
}
pub fn replace_selection(_: isize, _: &str, _: &str, _: &str) -> Result<(), String> {
    Err("Selected text is not supported yet.".into())
}
pub fn process_name(_: isize) -> Option<String> {
    None
}
pub fn pick_audio() -> Result<Option<std::path::PathBuf>, String> {
    Err("The file picker is not supported yet.".into())
}
pub fn copy(_: &str) -> Result<(), String> {
    Err("Clipboard access is not supported yet.".into())
}
pub fn set_autostart(_: bool) -> Result<(), String> {
    Ok(())
}
pub fn set_webview_suspended(_: &tauri::WebviewWindow, _: bool) {}
pub fn set_window_webview_suspended(_: &tauri::Window, _: bool) {}
pub struct DuckGuard;
impl DuckGuard {
    pub fn start() -> Result<Self, String> {
        Ok(Self)
    }
}

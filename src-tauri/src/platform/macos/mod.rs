//! Riplet on macOS, for Macs with Apple silicon.
mod access;
mod clipboard;
mod desktop;
mod insert;
mod keyboard;
pub mod secrets;
mod pill;
mod process;
mod sound;

pub use super::keys::{set_recording, set_shortcut};
pub use desktop::{
    ask_for, microphone_ready, permissions, pick_audio, set_autostart, system_language,
};
pub use insert::{insert, replace_selection, selected_text};
pub use keyboard::start_hook;
pub use pill::{
    cursor_position, cursor_work_area, foreground_is_fullscreen, move_window, primary_button_down,
    window_handle, window_position,
};
pub use process::ProcessTree;
pub use sound::DuckGuard;

use crate::engines::{Graphics, Package, Pair};
use crate::whisper::EnginePackage;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::AtomicBool;
use tauri::utils::config::{LogicalPosition, WindowConfig};
use tauri::utils::TitleBarStyle;

const NO_ACCESS: &str =
    "Riplet may not type yet. Allow it in System Settings → Privacy & Security → Accessibility.";

/// `scripts/package-macos.sh` builds it into the app.
pub const WHISPER: Option<EnginePackage> = Some(EnginePackage {
    version: "1.9.2",
    binary: "whisper-cli",
    archive: None,
});

const TEXT: Package = Package {
    folder: "llama-b13550-macos",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-macos-arm64.tar.gz",
    sha256: "4c187006461715dba4b1e19cbafae12ceeb2da7ab8faaf776dfc65206a4aea91",
    binary: "llama-server",
};

/// Every Mac with Apple silicon has a graphics chip that shares the memory of the computer.
const ENGINES: &[Pair] = &[
    Pair {
        graphics: Some(Graphics {
            name: "MTL",
            speech_device: "metal:",
            min_memory: 0,
        }),
        speech: Package {
            folder: "nemo-speech-0.3.1-metal",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-macos-aarch64-metal.tar.gz",
            sha256: "97f776f7dfb2c17c591105b1fab5125908ce7ac235d8d34fe0193e47595df326",
            binary: "bin/nemo-speech",
        },
        text: TEXT,
    },
    Pair {
        graphics: None,
        speech: Package {
            folder: "nemo-speech-0.3.1-cpu",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-macos-aarch64-cpu.tar.gz",
            sha256: "d829fedaf29a397c7ce2ff86761c465323efdeab1c61851e2b249cf8e8f85122",
            binary: "bin/nemo-speech",
        },
        text: TEXT,
    },
];

/// The folder for the data of all apps.
pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
}

/// Runs before the first window opens.
pub fn prepare_app() {}

pub fn install_engines(cpu_only: bool, cancelled: &AtomicBool) -> Result<(), String> {
    crate::engines::install(ENGINES, cpu_only, cancelled)
}

/// The last changes to a window before it opens. It gets the round buttons of the Mac, and a
/// click on the pill counts at once, although another app is in front.
pub fn adapt_window(config: &mut WindowConfig) {
    if config.label == "overlay" {
        config.focusable = false;
        config.accept_first_mouse = true;
        return;
    }
    let x = if config.label == "main" { 16.0 } else { 14.0 };
    config.decorations = true;
    config.title_bar_style = TitleBarStyle::Overlay;
    config.hidden_title = true;
    config.traffic_light_position = Some(LogicalPosition { x, y: 22.0 });
}

/// Called once for every new window.
pub fn prepare_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    if window.label() == "overlay" {
        pill::prepare(window);
    }
    Ok(())
}

/// Only this part of the window takes clicks: left, top, right, bottom.
pub fn set_click_area(window: &tauri::WebviewWindow, area: (i32, i32, i32, i32)) {
    if let Some(handle) = window_handle(window) {
        pill::set_window_area(handle, area.0, area.1, area.2, area.3);
    }
}

/// All screens of a Mac share one grid of points, so nothing has to be converted.
pub fn window_scale(_: &tauri::WebviewWindow) -> f64 {
    1.0
}

pub fn place_window(window: &tauri::WebviewWindow, x: i32, y: i32) {
    if let Some(handle) = window_handle(window) {
        move_window(handle, x, y);
    }
}

/// The file window follows the language of the Mac.
pub fn set_dialog_language(_: &str) {}

pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.spawn()
}

pub fn foreground_window() -> isize {
    access::front_window()
}

pub fn insertion_target(target: isize) -> isize {
    if access::pid_of(target) == std::process::id() as i32 {
        0
    } else {
        target
    }
}

/// The name under the icon of the app, in small letters.
pub fn process_name(target: isize) -> Option<String> {
    access::app_name(access::pid_of(target)).map(|name| name.to_lowercase())
}

pub fn copy(text: &str) -> Result<(), String> {
    clipboard::write(text, false)
}

/// macOS lets a hidden page rest by itself.
pub fn set_webview_suspended(_: &tauri::WebviewWindow, _: bool) {}
pub fn set_window_webview_suspended(_: &tauri::Window, _: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "downloads both engines into the data folder"]
    fn the_real_engines_install_and_start() {
        install_engines(false, &AtomicBool::new(false)).unwrap();
        let file = crate::model_config::data_directory().unwrap();
        let file = file.join("runtimes/runtimes.json");
        println!("{}", std::fs::read_to_string(file).unwrap());
    }
}

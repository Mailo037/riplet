//! Everything that differs between Windows, Linux, macOS and Android. The rest of Riplet only calls
//! `platform::…`, and every system offers the same functions with the same names.
//! What one system cannot do returns an error with a clear message, or does nothing.
#[cfg(desktop)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod keys;
#[cfg(desktop)]
mod tray;
#[cfg(target_os = "macos")]
pub use tray::show_main;
#[cfg(desktop)]
pub use keys::typed;
#[cfg(desktop)]
pub use tray::{background_launch, install_tray, single_instance, translate_tray, tray_status};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(not(any(target_os = "macos", target_os = "android")))]
mod shared;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub use shared::*;

/// The shortcuts this system can offer.
#[cfg(not(target_os = "linux"))]
pub fn shortcuts() -> &'static [&'static str] {
    &["Ctrl+Win", "Ctrl+Alt+Space", "Ctrl+Shift+Space"]
}
/// False if the system does not let apps listen for a shortcut at all.
#[cfg(not(target_os = "linux"))]
pub fn shortcut_works() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(not(any(target_os = "macos", target_os = "android")), allow(dead_code))]
pub enum Permission {
    /// The system will ask the next time.
    Open,
    Denied,
    Granted,
}

/// What the system lets Riplet do.
#[derive(serde::Serialize)]
pub struct Permissions {
    pub typing: Permission,
    pub microphone: Permission,
}

/// A phone has one window, and its engines come with the app.
pub const PHONE: bool = cfg!(mobile);

/// The engine that comes with the app, if there is one.
#[cfg(desktop)]
pub fn bundled_engine(_kind: &str) -> Option<crate::model_config::Engine> {
    None
}

/// Lets a download go on while Riplet is not in front. Only a phone would stop it.
#[cfg(desktop)]
pub struct KeepWorking;
#[cfg(desktop)]
impl KeepWorking {
    pub fn start() -> Self {
        Self
    }
}

/// What the dictation shortcut asks for. The number is the window that gets the text.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(mobile, allow(dead_code))]
pub enum Action {
    /// The main window's microphone starts a copyable preview.
    Preview,
    Toggle(isize),
    Start(isize),
    Stop,
    Cancel,
    PasteLast(isize),
    Translate(isize),
    Edit(isize),
    /// The running dictation becomes a prompt for an AI.
    Prompt,
}

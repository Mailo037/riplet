//! Everything that differs between Windows, Linux and macOS. The rest of Riplet only calls
//! `platform::…`, and every system offers the same functions with the same names.
//! What one system cannot do returns an error with a clear message, or does nothing.
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod keys;
mod tray;
#[cfg(target_os = "macos")]
pub use tray::show_main;
pub use keys::typed;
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

#[cfg(not(target_os = "macos"))]
mod shared;
#[cfg(not(target_os = "macos"))]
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
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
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

/// What the dictation shortcut asks for. The number is the window that gets the text.
#[derive(Debug, Clone, Copy)]
pub enum Action {
    Toggle(isize),
    Start(isize),
    Stop,
    Cancel,
    PasteLast(isize),
    Translate(isize),
    Edit(isize),
}

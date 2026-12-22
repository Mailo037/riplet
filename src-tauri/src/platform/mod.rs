//! Everything that differs between Windows, Linux and macOS. The rest of Riplet only calls
//! `platform::…`, and every system offers the same functions with the same names.
//! What one system cannot do returns an error with a clear message, or does nothing.
#[cfg_attr(not(windows), allow(dead_code))]
mod keys;
mod tray;
#[cfg(target_os = "macos")]
pub use tray::show_main;
pub use tray::{background_launch, install_tray, single_instance, translate_tray, tray_status};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod shared;
#[cfg(not(target_os = "macos"))]
pub use shared::*;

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

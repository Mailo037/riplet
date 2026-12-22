//! Everything that differs between Windows, Linux and macOS. The rest of Riplet only calls
//! `platform::…`, and every system offers the same functions with the same names.
//! What one system cannot do returns an error with a clear message, or does nothing.
#[cfg_attr(not(windows), allow(dead_code))]
mod keys;
mod tray;
pub use tray::{background_launch, install_tray, single_instance, translate_tray, tray_status};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod macos;
#[cfg(not(windows))]
pub use macos::*;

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

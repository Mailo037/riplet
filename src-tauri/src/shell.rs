//! Where a dictation shows its progress and puts its text. In the app these are Riplet's windows.
//! On a phone it can also be the keyboard, which works without any window.
use std::path::PathBuf;
use tauri::{Emitter, Manager};

use crate::{platform, scratchpad, spacing};

pub trait Shell: Clone + Send + 'static {
    /// Tells the pages about a change.
    fn send<T: serde::Serialize + Clone>(&self, event: &str, payload: T);
    fn data_directory(&self) -> Result<PathBuf, String>;
    /// What Riplet does right now, in English.
    fn show_status(&self, status: &str);
    fn show_bar(&self);
    fn show_main(&self);
    /// Whether the text goes into a Riplet window instead of another app.
    fn is_scratchpad(&self, target: isize) -> bool;
    fn insert(&self, target: isize, text: &str, method: &str) -> Result<(), String>;
}

impl Shell for tauri::AppHandle {
    fn send<T: serde::Serialize + Clone>(&self, event: &str, payload: T) {
        let _ = self.emit(event, payload);
    }
    fn data_directory(&self) -> Result<PathBuf, String> {
        self.path().app_local_data_dir().map_err(|e| e.to_string())
    }
    fn show_status(&self, status: &str) {
        platform::tray_status(self, status);
    }
    fn show_bar(&self) {
        if let Some(window) = self.get_webview_window("overlay") {
            platform::set_webview_suspended(&window, false);
            let _ = window.show();
        }
    }
    fn show_main(&self) {
        if let Some(window) = self.get_webview_window("main") {
            platform::set_webview_suspended(&window, false);
            #[cfg(desktop)]
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    fn is_scratchpad(&self, target: isize) -> bool {
        scratchpad::label_of(self, target).is_some()
    }
    fn insert(&self, target: isize, text: &str, method: &str) -> Result<(), String> {
        match scratchpad::label_of(self, target) {
            Some(label) => self
                .emit_to(label, "scratchpad-insert", text)
                .map_err(|e| e.to_string()),
            None => {
                platform::insert(target, &spacing::before(target, text), method)?;
                spacing::remember(target, text);
                Ok(())
            }
        }
    }
}

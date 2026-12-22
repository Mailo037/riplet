//! Scratchpad windows. The first one hides when it is closed, every further one ends.
use crate::platform;
use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};
use tauri::{Emitter, Manager};

const FIRST: &str = "scratchpad";

/// The note each window shows. A note is open in one window only, so no window overwrites another.
static OPEN_NOTES: Mutex<BTreeMap<String, i64>> = Mutex::new(BTreeMap::new());

#[derive(Clone, serde::Serialize)]
struct NotesChange {
    by: String,
    deleted: Option<i64>,
}

pub fn is_scratchpad(label: &str) -> bool {
    label == FIRST || label.starts_with("scratchpad-")
}

pub fn is_first(label: &str) -> bool {
    label == FIRST
}

/// The Scratchpad window behind a native window handle.
pub fn label_of(app: &tauri::AppHandle, target: isize) -> Option<String> {
    app.webview_windows()
        .into_iter()
        .find(|(label, window)| {
            target != 0
                && is_scratchpad(label)
                && platform::window_handle(window) == Some(target)
        })
        .map(|(label, _)| label)
}

/// Whether the Scratchpad window behind the handle is on the screen.
pub fn is_shown(app: &tauri::AppHandle, target: isize) -> bool {
    label_of(app, target)
        .and_then(|label| app.get_webview_window(&label))
        .is_some_and(|window| {
            window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
        })
}

/// Gives the note to `label`, or returns the window that already shows it.
fn claim_in(
    notes: &mut BTreeMap<String, i64>,
    label: &str,
    note: Option<i64>,
) -> Result<(), String> {
    let Some(note) = note else {
        notes.remove(label);
        return Ok(());
    };
    match notes
        .iter()
        .find(|(other, open)| **open == note && *other != label)
    {
        Some((other, _)) => Err(other.clone()),
        None => {
            notes.insert(label.into(), note);
            Ok(())
        }
    }
}

fn claim_for(label: &str, note: Option<i64>) -> Result<(), String> {
    // The map stays valid even if a thread stopped while holding it.
    let mut notes = OPEN_NOTES.lock().unwrap_or_else(|e| e.into_inner());
    claim_in(&mut notes, label, note)
}

pub fn forget(label: &str) {
    let _ = claim_for(label, None);
}

/// Returns false if another window shows the note. With `focus` that window comes to the front.
pub fn claim(window: &tauri::WebviewWindow, note: Option<i64>, focus: bool) -> bool {
    let Err(other) = claim_for(window.label(), note) else {
        return true;
    };
    if focus {
        if let Some(other) = window.app_handle().get_webview_window(&other) {
            let _ = show(&other);
        }
    }
    false
}

/// The note a new window was opened for.
pub fn claimed(label: &str) -> Option<i64> {
    let notes = OPEN_NOTES.lock().unwrap_or_else(|e| e.into_inner());
    notes.get(label).copied()
}

/// Tells the other windows to load their list again.
pub fn changed(window: &tauri::WebviewWindow, deleted: Option<i64>) {
    let by = window.label().to_string();
    let _ = window
        .app_handle()
        .emit("notes-changed", NotesChange { by, deleted });
}

fn show(window: &tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(desktop)]
    let _ = window.unminimize();
    platform::set_webview_suspended(window, false);
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

fn create(app: &tauri::AppHandle, label: &str) -> Result<tauri::WebviewWindow, String> {
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == FIRST)
        .cloned()
        .ok_or("The scratchpad window is unavailable.")?;
    config.label = label.into();
    crate::create_window(app, &config).map_err(|e| e.to_string())
}

pub fn open_first(app: &tauri::AppHandle) -> Result<(), String> {
    // Serialize double clicks.
    static OPEN: Mutex<()> = Mutex::new(());
    let _guard = OPEN.lock().map_err(|e| e.to_string())?;
    let window = match app.get_webview_window(FIRST) {
        Some(window) => window,
        None => create(app, FIRST)?,
    };
    show(&window)
}

/// Opens one more window next to `from`, with a note or a blank sheet.
pub fn open_another(from: &tauri::WebviewWindow, note: Option<i64>) -> Result<(), String> {
    static NEXT: AtomicU32 = AtomicU32::new(2);
    let app = from.app_handle();
    let label = format!("{FIRST}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    if let Err(other) = claim_for(&label, note) {
        return match app.get_webview_window(&other) {
            Some(other) => show(&other),
            None => Err("This note is open in another window.".into()),
        };
    }
    let window = create(app, &label).inspect_err(|_| forget(&label))?;
    if let (Ok(position), Ok(scale)) = (from.outer_position(), from.scale_factor()) {
        let step = (32.0 * scale) as i32;
        let _ = window.set_position(tauri::PhysicalPosition::new(
            position.x + step,
            position.y + step,
        ));
    }
    show(&window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_open_in_one_window_only() {
        let mut notes = BTreeMap::new();
        let mut claim = |label: &str, note| claim_in(&mut notes, label, note);
        assert_eq!(claim("scratchpad", Some(1)), Ok(()));
        assert_eq!(claim("scratchpad", Some(1)), Ok(()));
        assert_eq!(claim("scratchpad-2", Some(1)), Err("scratchpad".into()));
        assert_eq!(claim("scratchpad-2", Some(2)), Ok(()));
        // Moving on to another note frees the old one.
        assert_eq!(claim("scratchpad", Some(3)), Ok(()));
        assert_eq!(claim("scratchpad-2", Some(1)), Ok(()));
        assert_eq!(claim("scratchpad-2", None), Ok(()));
        assert_eq!(claim("scratchpad", Some(1)), Ok(()));
    }

    #[test]
    fn only_scratchpad_windows_count() {
        assert!(is_scratchpad("scratchpad") && is_scratchpad("scratchpad-2"));
        assert!(!is_scratchpad("main") && !is_scratchpad("overlay"));
    }
}

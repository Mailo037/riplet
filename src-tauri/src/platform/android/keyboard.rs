//! Riplet as an Android keyboard. It takes the place of the small bar and works without any window.
use std::path::PathBuf;
use std::sync::{atomic::Ordering, Arc, OnceLock};

use serde_json::{json, Value};
use tauri::Emitter;

use super::{host, Action};
use crate::phase::Phase;
use crate::shell::Shell;
use crate::{streaming, words, DictationManager};

/// The app, once it was opened. The keyboard can also run without it.
pub static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Shows a dictation on the keyboard and types through it.
#[derive(Clone)]
struct Keyboard;

impl Shell for Keyboard {
    fn send<T: serde::Serialize + Clone>(&self, event: &str, payload: T) {
        if let Ok(text) = serde_json::to_string(&payload) {
            host::call("send", &[event, &text]);
        }
        // The app shows the same dictation if it is open.
        if let Some(app) = APP.get() {
            let _ = app.emit(event, payload);
        }
    }
    fn data_directory(&self) -> Result<PathBuf, String> {
        host::data().ok_or_else(|| "Cannot locate the data folder.".into())
    }
    fn show_status(&self, _: &str) {}
    fn show_bar(&self) {}
    fn show_main(&self) {
        host::call("openRiplet", &[]);
    }
    fn is_scratchpad(&self, _: isize) -> bool {
        false
    }
    fn insert(&self, target: isize, text: &str, _: &str) -> Result<(), String> {
        super::insert(target, text, "")
    }
}

fn manager() -> Result<Arc<DictationManager>, String> {
    DictationManager::shared(&Keyboard.data_directory()?)
}

fn idle(manager: &DictationManager) -> bool {
    !manager.worker_running.load(Ordering::Acquire)
        && manager.snapshot.lock().is_ok_and(|snapshot| {
            matches!(
                snapshot.phase,
                Phase::Idle | Phase::Completed | Phase::Cancelled | Phase::Error
            )
        })
}

fn answer(command: &str, target: isize) -> Result<Value, String> {
    let manager = manager()?;
    let settings = || manager.storage.get_settings();
    match command {
        "get_app_language" => return Ok(words::resolve(&settings()?.app_language).into()),
        "get_settings" => return serde_json::to_value(settings()?).map_err(|e| e.to_string()),
        "get_snapshot" => {
            let snapshot = manager.snapshot.lock().map_err(|e| e.to_string())?.clone();
            return serde_json::to_value(snapshot).map_err(|e| e.to_string());
        }
        // Loads both engines while the keyboard slides up, speech first.
        "prepare" => {
            let settings = settings()?;
            // A dictation that still runs has the engines, and they would start a second time.
            if settings.warm_minutes > 0 && idle(&manager) {
                streaming::keep_ready(&settings);
                if idle(&manager) {
                    crate::workflow::prepare_text(&settings);
                }
            }
        }
        "toggle_dictation_here" => manager.toggle(&Keyboard, target)?,
        // The keyboard closes. What was said so far is kept.
        "finish_dictation" => manager.handle(&Keyboard, Action::Stop)?,
        "cancel_dictation" => manager.cancel(&Keyboard)?,
        "pause_dictation" => crate::workflow::pause_dictation(&Keyboard, &manager)?,
        _ => return Err(format!("The keyboard does not know {command}.")),
    }
    Ok(Value::Null)
}

/// `{"value": …}` or `{"error": "…"}`.
pub fn invoke(command: &str, target: isize) -> Value {
    match answer(command, target) {
        Ok(value) => json!({ "value": value }),
        Err(error) => json!({ "error": error }),
    }
}

/// A file of the shared pages, as they are built into this program.
pub fn asset(path: &str) -> Option<Vec<u8>> {
    static CONTEXT: OnceLock<tauri::Context> = OnceLock::new();
    let context = CONTEXT.get_or_init(crate::context);
    context.assets().get(&path.into()).map(|file| file.into_owned())
}

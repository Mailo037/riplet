//! Puts text into the app in front, and reads what is selected there.
use super::windows::{foreground_window, modifiers_held, WAYLAND_APP};
use super::x11::X;
use super::{portal, typing};
use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind, SetExtLinux};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window,
};

const FAILED: &str = "Riplet could not insert the text. Copy it from History instead.";

/// An app has to keep running to hand out what it copied, so the clipboard stays open.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with_clipboard<T>(work: impl FnOnce(&mut Clipboard) -> Result<T, String>) -> Result<T, String> {
    let mut shared = CLIPBOARD.lock().map_err(|e| e.to_string())?;
    if shared.is_none() {
        *shared = Some(Clipboard::new().map_err(|e| e.to_string())?);
    }
    work(shared.as_mut().expect("just opened"))
}

pub fn copy(text: &str) -> Result<(), String> {
    with_clipboard(|clipboard| clipboard.set_text(text).map_err(|e| e.to_string()))
}

fn focus_target(target: isize) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while modifiers_held() {
        if Instant::now() >= deadline {
            return Err("Release the modifier keys and copy your text from History.".into());
        }
        sleep(Duration::from_millis(20));
    }
    if target > 0 && foreground_window() != target {
        let x = X::get().ok_or(FAILED)?;
        activate(x, target as Window)
            .ok_or("The original window is no longer available. Copy the text instead.")?;
        let deadline = Instant::now() + Duration::from_millis(700);
        while foreground_window() != target && Instant::now() < deadline {
            sleep(Duration::from_millis(20));
        }
        sleep(Duration::from_millis(50));
    }
    check_target(target)
}

/// Asks the window manager, as a click in the task bar would.
fn activate(x: &X, window: Window) -> Option<()> {
    x.conn.get_window_attributes(window).ok()?.reply().ok()?;
    let request =
        ClientMessageEvent::new(32, window, x.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    x.conn.send_event(false, x.root, mask, request).ok()?;
    x.conn.flush().ok()
}

fn check_target(target: isize) -> Result<(), String> {
    if target == 0 || foreground_window() != target || modifiers_held() {
        return Err("Focus or shortcut keys changed. Copy the text instead.".into());
    }
    Ok(())
}

pub fn insert(target: isize, text: &str, method: &str) -> Result<(), String> {
    focus_target(target)?;
    // Typed line breaks could send a message, so a text with several lines is pasted.
    if method != "direct" || super::wayland() || text.contains(['\n', '\r']) {
        return paste(target, text, method == "clipboard_keep");
    }
    // Never retry automatically after partial typing.
    check_target(target)?;
    let x = X::get().ok_or(FAILED)?;
    typing::type_text(x, text).map_err(|error| {
        eprintln!("Typing: {error}");
        FAILED.to_owned()
    })
}

/// What the clipboard held before. Riplet gives it back after pasting.
enum Before {
    Nothing,
    Text(String),
    Html(String, Option<String>),
    Image(arboard::ImageData<'static>),
}

fn read(clipboard: &mut Clipboard) -> Before {
    let text = clipboard.get_text().ok();
    if let Ok(html) = clipboard.get().html() {
        return Before::Html(html, text);
    }
    match (text, clipboard.get_image()) {
        (Some(text), _) => Before::Text(text),
        (None, Ok(image)) => Before::Image(image),
        _ => Before::Nothing,
    }
}

/// With `keep` the text stays in the clipboard. Otherwise the old content comes back.
fn paste(target: isize, text: &str, keep: bool) -> Result<(), String> {
    // A terminal pastes what is selected, every other app what is copied. So both get the text.
    with_clipboard(|clipboard| {
        let before = (!keep).then(|| read(clipboard));
        let selected = clipboard
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text()
            .ok();
        clipboard.set_text(text).map_err(|e| e.to_string())?;
        let _ = clipboard
            .set()
            .clipboard(LinuxClipboardKind::Primary)
            .text(text);
        let result = check_target(target).and_then(|()| {
            if super::wayland() {
                portal::press_paste()
            } else {
                X::get()
                    .ok_or(FAILED)
                    .and_then(|x| typing::press_paste(x).map_err(|_| FAILED))
                    .map_err(str::to_owned)
            }
        });
        // The app reads the clipboard when it gets to it.
        sleep(Duration::from_millis(350));
        // A newer copy always belongs to the user.
        if let Some(before) = before {
            if clipboard.get_text().is_ok_and(|now| now == text) {
                let _ = match before {
                    Before::Nothing => clipboard.clear(),
                    Before::Text(old) => clipboard.set_text(old),
                    Before::Html(html, old) => clipboard.set_html(html, old),
                    Before::Image(image) => clipboard.set_image(image),
                };
            }
        }
        if let Some(old) = selected {
            let _ = clipboard
                .set()
                .clipboard(LinuxClipboardKind::Primary)
                .text(old);
        }
        result
    })
}

/// The selection belongs to the whole desktop. It only counts if the app in front owns it.
fn selection_of(target: isize) -> Option<String> {
    let x = X::get()?;
    let owner = x
        .conn
        .get_selection_owner(u32::from(AtomEnum::PRIMARY))
        .ok()?
        .reply()
        .ok()?
        .owner;
    if owner == 0 || x.pid(owner)? != x.pid(target as Window)? {
        return None;
    }
    with_clipboard(|clipboard| {
        clipboard
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text()
            .map_err(|e| e.to_string())
    })
    .ok()
}

pub fn selected_text(target: isize) -> Result<String, String> {
    focus_target(target)?;
    let text = (target != WAYLAND_APP)
        .then(|| selection_of(target))
        .flatten()
        .ok_or(
            "This app does not expose a single text selection. Select text in a supported app.",
        )?;
    if text.trim().is_empty() || text.chars().count() > 4000 {
        return Err("Select between 1 and 4,000 characters.".into());
    }
    Ok(text)
}

pub fn replace_selection(
    target: isize,
    original: &str,
    replacement: &str,
    method: &str,
) -> Result<(), String> {
    if selected_text(target)? != original {
        return Err("The selection changed. Nothing was replaced. Copy the result instead.".into());
    }
    if replacement.trim().is_empty() {
        return Err("The edit is empty. Nothing was replaced.".into());
    }
    insert(target, replacement, method)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Focus an empty text field before running it.
    #[test]
    #[ignore = "types into the focused window"]
    fn typing_and_pasting_keep_every_character() {
        let target = foreground_window();
        assert_ne!(target, 0);
        copy("before").unwrap();
        insert(target, "Größe äöü €, 漢字 😀 «ça»\n", "direct").unwrap();
        insert(target, "Größe äöü €, 漢字 😀 «ça»\n", "clipboard").unwrap();
    }
}

//! Types or pastes into the window that was in front when the dictation began.
use std::thread;
use std::time::{Duration, Instant};

use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};

use super::{access, clipboard};

/// Marks Riplet's own key presses, so its shortcut does not react to them.
pub const OWN_EVENT: i64 = 0x5249_504c;

const RETURN: u16 = 36;
const TAB: u16 = 48;
const V: u16 = 9;
/// macOS takes this many UTF-16 units with one key press.
const UNITS: usize = 20;
/// Without a pause some apps drop or swap letters of a long text.
const PAUSE: Duration = Duration::from_millis(3);

const LOST: &str = "The original window is no longer available. Copy the text instead.";

#[derive(Debug, PartialEq)]
enum Stroke {
    Text(Vec<u16>),
    Key(u16),
}

/// Cuts the text into key presses, never in the middle of a character.
fn strokes(text: &str) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    let mut part: Vec<u16> = Vec::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let key = match character {
            '\r' => {
                characters.next_if_eq(&'\n');
                Some(RETURN)
            }
            '\n' => Some(RETURN),
            '\t' => Some(TAB),
            _ => None,
        };
        if key.is_some() || part.len() + character.len_utf16() > UNITS {
            if !part.is_empty() {
                strokes.push(Stroke::Text(std::mem::take(&mut part)));
            }
        }
        match key {
            Some(key) => strokes.push(Stroke::Key(key)),
            None => part.extend_from_slice(character.encode_utf16(&mut [0; 2])),
        }
    }
    if !part.is_empty() {
        strokes.push(Stroke::Text(part));
    }
    strokes
}

fn press(key: u16, text: Option<&[u16]>, flags: CGEventFlags) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.as_deref(), key, down)
            .ok_or("The text could not be inserted. Copy it from Riplet instead.")?;
        if let Some(text) = text {
            // SAFETY: the pointer and the length describe the same slice.
            unsafe {
                CGEvent::keyboard_set_unicode_string(Some(&event), text.len() as _, text.as_ptr())
            };
        }
        CGEvent::set_flags(Some(&event), flags);
        CGEvent::set_integer_value_field(
            Some(&event),
            CGEventField::EventSourceUserData,
            OWN_EVENT,
        );
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    Ok(())
}

fn modifiers_held() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).intersects(
        CGEventFlags::MaskControl
            | CGEventFlags::MaskCommand
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskShift,
    )
}

fn check_target(target: isize) -> Result<(), String> {
    if !access::same(access::front_window(), target) || modifiers_held() {
        Err("Focus or shortcut keys changed. Copy the text instead.".into())
    } else {
        Ok(())
    }
}

fn focus_target(target: isize) -> Result<(), String> {
    if !access::trusted() {
        return Err(super::NO_ACCESS.into());
    }
    if target == 0 || !access::running(access::pid_of(target)) {
        return Err(LOST.into());
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while modifiers_held() {
        if Instant::now() >= deadline {
            return Err("Release the modifier keys and copy your text from History.".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    if access::same(access::front_window(), target) {
        return Ok(());
    }
    if !access::raise(target) {
        return Err("Could not focus the original window. Copy the text instead.".into());
    }
    // Another app needs a moment to come to the front, more so from another desktop.
    let deadline = Instant::now() + Duration::from_millis(800);
    while !access::same(access::front_window(), target) {
        if Instant::now() >= deadline {
            return Err(
                "The original window lost focus. Copy the text from History instead.".into(),
            );
        }
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(Duration::from_millis(50));
    Ok(())
}

pub fn insert(target: isize, text: &str, method: &str) -> Result<(), String> {
    focus_target(target)?;
    insert_focused(target, text, method)
}

fn insert_focused(target: isize, text: &str, method: &str) -> Result<(), String> {
    // Typed line breaks could send a message, so a text with several lines is pasted.
    if method != "direct" || text.contains(['\n', '\r']) {
        return paste(target, text, method == "clipboard_keep");
    }
    // Never retry automatically after a part was typed.
    check_target(target)?;
    let pid = access::pid_of(target);
    for stroke in strokes(text) {
        // The rest of a long text must not end up in another app.
        if access::front_app() != Some(pid) {
            return Err("Focus or shortcut keys changed. Copy the text instead.".into());
        }
        match stroke {
            Stroke::Text(units) => press(0, Some(&units), CGEventFlags::empty())?,
            Stroke::Key(key) => press(key, None, CGEventFlags::empty())?,
        }
        thread::sleep(PAUSE);
    }
    Ok(())
}

/// With `keep` the text stays in the clipboard. Otherwise the old content comes back.
fn paste(target: isize, text: &str, keep: bool) -> Result<(), String> {
    let before = clipboard::revision();
    let saved = (!keep).then(clipboard::save);
    check_target(target)?;
    if clipboard::revision() != before {
        return Err("The clipboard changed. Copy the text instead.".into());
    }
    clipboard::write(text, !keep)?;
    let revision = clipboard::revision();
    // The letter goes along, so it also works on keyboards that have V elsewhere.
    let result = check_target(target)
        .and_then(|_| press(V, Some(&[u16::from(b'v')]), CGEventFlags::MaskCommand));
    let Some(saved) = saved else {
        return result;
    };
    if result.is_ok() {
        thread::sleep(Duration::from_millis(250));
    }
    // A newer copy always belongs to the user.
    if clipboard::revision() == revision {
        clipboard::restore(saved)?;
    }
    result
}

/// Cmd+C can copy a whole line if nothing is selected, so Riplet only asks for a selection.
fn read_selection(target: isize) -> Option<String> {
    let app = access::Element::app(access::pid_of(target))?;
    let field = app.child("AXFocusedUIElement")?;
    if field.text("AXSubrole").as_deref() == Some("AXSecureTextField")
        || field.children("AXSelectedTextRanges").len() > 1
    {
        return None;
    }
    let text = field.text("AXSelectedText")?;
    (app.child("AXFocusedUIElement")? == field).then_some(text)
}

pub fn selected_text(target: isize) -> Result<String, String> {
    if access::pid_of(target) == std::process::id() as i32 {
        return Err(LOST.into());
    }
    focus_target(target)?;
    let text = read_selection(target).ok_or(
        "This app does not expose a single text selection. Select text in a supported app.",
    )?;
    check_target(target)?;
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
    if selected_text(target)? != original || original.trim().is_empty() {
        return Err("The selection changed. Nothing was replaced. Copy the result instead.".into());
    }
    if replacement.trim().is_empty() {
        return Err("The edit is empty. Nothing was replaced.".into());
    }
    insert_focused(target, replacement, method)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_keeps_characters_whole_and_presses_real_keys() {
        assert_eq!(
            strokes("ä\r\n\t😀"),
            [
                Stroke::Text(vec!['ä' as u16]),
                Stroke::Key(RETURN),
                Stroke::Key(TAB),
                Stroke::Text(vec![0xD83D, 0xDE00]),
            ]
        );
        // 19 letters leave one place, which is not enough for an emoji.
        let long = format!("{}😀b", "a".repeat(19));
        let parts = strokes(&long);
        assert_eq!(parts[0], Stroke::Text(vec![u16::from(b'a'); 19]));
        assert_eq!(parts[1], Stroke::Text(vec![0xD83D, 0xDE00, 0x62]));
        assert!(strokes("").is_empty());
    }
}

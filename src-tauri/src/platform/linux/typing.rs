//! Types text with the keyboard of the X server. Letters that have no key get a free one.
use super::x11::{Keyboard, TYPING, X};
use std::sync::atomic::Ordering;
use std::thread::sleep;
use std::time::Duration;

use x11rb::protocol::xproto::{
    ConnectionExt as _, KeyButMask, Keycode, Keysym, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;

const SHIFT: Keysym = 0xffe1;
const INSERT: Keysym = 0xff63;

fn symbol(letter: char) -> Keysym {
    match letter {
        '\n' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => letter as Keysym,
        _ => 0x0100_0000 | letter as Keysym,
    }
}

fn letters(text: &str) -> Vec<char> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|letter| matches!(letter, '\n' | '\t') || !letter.is_control())
        .collect()
}

/// Blocks the shortcut listener while Riplet presses keys.
struct Quiet;
impl Quiet {
    fn start() -> Self {
        TYPING.store(true, Ordering::Release);
        Self
    }
}
impl Drop for Quiet {
    fn drop(&mut self) {
        // The listener gets the last keys a moment later.
        sleep(Duration::from_millis(60));
        TYPING.store(false, Ordering::Release);
    }
}

type Failure = Box<dyn std::error::Error>;

fn press(x: &X, key: Keycode, down: bool) -> Result<(), Failure> {
    let kind = if down {
        KEY_PRESS_EVENT
    } else {
        KEY_RELEASE_EVENT
    };
    x.conn.xtest_fake_input(kind, key, 0, x.root, 0, 0, 0)?;
    Ok(())
}

/// Waits until the server has done everything so far.
fn settle(x: &X) -> Result<(), Failure> {
    x.conn.get_input_focus()?.reply()?;
    Ok(())
}

/// The key for a letter, and whether Shift belongs to it.
fn direct(keyboard: &Keyboard, wanted: Keysym) -> Option<(Keycode, bool)> {
    keyboard.keys().find_map(|(code, symbols)| {
        // A key with one letter only gives the big one with Shift.
        let pair = [symbols[0], symbols.get(1).copied().unwrap_or(0)];
        match pair {
            [first, _] if first == wanted => Some((code, false)),
            [_, second] if second == wanted => Some((code, true)),
            _ => None,
        }
    })
}

pub fn type_text(x: &X, text: &str) -> Result<(), Failure> {
    let _quiet = Quiet::start();
    let keyboard = x.keyboard().ok_or("no keyboard")?;
    let shift = keyboard.find(SHIFT).ok_or("no Shift key")?;
    let free: Vec<Keycode> = keyboard
        .keys()
        .filter(|(_, symbols)| symbols.iter().all(|symbol| *symbol == 0))
        .map(|(code, _)| code)
        .collect();
    let state = x.conn.query_pointer(x.root)?.reply()?.mask;
    // With Caps Lock or a second keyboard layout the usual keys give other letters.
    let usual = !state.contains(KeyButMask::LOCK) && u16::from(state) & 0x6000 == 0;
    let letters = letters(text);
    let mut rest = &letters[..];
    let mut used = false;
    let outcome = (|| -> Result<(), Failure> {
        while !rest.is_empty() {
            // As many letters as the free keys allow before they need other meanings.
            let mut borrowed: Vec<Keysym> = Vec::new();
            let mut plan = Vec::new();
            for letter in rest {
                let wanted = symbol(*letter);
                let own = (usual || wanted >= 0xff00 && wanted < 0x10000)
                    .then(|| direct(&keyboard, wanted))
                    .flatten();
                if let Some(key) = own {
                    plan.push(key);
                    continue;
                }
                let place = match borrowed.iter().position(|symbol| *symbol == wanted) {
                    Some(place) => place,
                    None if borrowed.len() < free.len() => {
                        borrowed.push(wanted);
                        borrowed.len() - 1
                    }
                    None => break,
                };
                plan.push((free[place], false));
            }
            if plan.is_empty() {
                return Err("no free key".into());
            }
            for (key, symbol) in free.iter().zip(&borrowed) {
                x.conn
                    .change_keyboard_mapping(1, *key, 2, &[*symbol, *symbol])?;
                used = true;
            }
            if !borrowed.is_empty() {
                settle(x)?;
                // Apps read the new meaning on their own time.
                sleep(Duration::from_millis(80));
            }
            for (key, big) in &plan {
                if *big {
                    press(x, shift, true)?;
                }
                press(x, *key, true)?;
                press(x, *key, false)?;
                if *big {
                    press(x, shift, false)?;
                }
                settle(x)?;
                sleep(Duration::from_millis(1));
            }
            rest = &rest[plan.len()..];
            if !borrowed.is_empty() {
                sleep(Duration::from_millis(80));
            }
        }
        Ok(())
    })();
    if used {
        for key in &free {
            x.conn.change_keyboard_mapping(1, *key, 1, &[0])?;
        }
        settle(x)?;
    }
    outcome
}

/// Shift+Insert pastes in text fields and in terminals, where Ctrl+V does something else.
pub fn press_paste(x: &X) -> Result<(), Failure> {
    let _quiet = Quiet::start();
    let keyboard = x.keyboard().ok_or("no keyboard")?;
    let shift = keyboard.find(SHIFT).ok_or("no Shift key")?;
    let insert = keyboard.find(INSERT).ok_or("no Insert key")?;
    for (key, down) in [(shift, true), (insert, true), (insert, false), (shift, false)] {
        press(x, key, down)?;
    }
    settle(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_become_keys_of_the_x_server() {
        assert_eq!(letters("a\r\nb\u{7}\rc"), ['a', '\n', 'b', '\n', 'c']);
        assert_eq!(symbol('ä'), 0xe4);
        assert_eq!(symbol('\n'), 0xff0d);
        assert_eq!(symbol('€'), 0x0100_20ac);
        assert_eq!(symbol('😀'), 0x0101_f600);
    }
}

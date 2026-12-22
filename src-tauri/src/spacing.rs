//! Puts a space between two dictations that follow each other in the same window.
//! Riplet cannot see the text of other apps, so it only does this while nothing else was typed.
use std::borrow::Cow;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::platform;

/// Later the cursor is probably somewhere else.
const RECENT: Duration = Duration::from_secs(120);

struct Last {
    target: isize,
    end: char,
    typed: u64,
    at: Instant,
}

static LAST: Mutex<Option<Last>> = Mutex::new(None);

/// Chinese and Japanese are written without spaces.
fn spaceless(letter: char) -> bool {
    matches!(letter, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

fn needs_space(end: char, start: char) -> bool {
    !(end.is_whitespace()
        || start.is_whitespace()
        || matches!(end, '(' | '[' | '{')
        || matches!(
            start,
            '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')' | ']' | '}'
        )
        || spaceless(end)
        || spaceless(start))
}

fn follows(last: &Last, target: isize, typed: u64) -> bool {
    last.target == target && last.typed == typed && last.at.elapsed() < RECENT
}

/// The text for this window, with a space in front if it continues the last dictation.
pub fn before(target: isize, text: &str) -> Cow<'_, str> {
    let (Ok(last), Some(typed), Some(start)) =
        (LAST.lock(), platform::typed(), text.chars().next())
    else {
        return text.into();
    };
    match &*last {
        Some(last) if follows(last, target, typed) && needs_space(last.end, start) => {
            format!(" {text}").into()
        }
        _ => text.into(),
    }
}

/// Call after the text arrived in the window.
pub fn remember(target: isize, text: &str) {
    if let Ok(mut last) = LAST.lock() {
        *last = platform::typed()
            .zip(text.chars().last())
            .map(|(typed, end)| Last {
                target,
                end,
                typed,
                at: Instant::now(),
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_get_a_space() {
        assert!(needs_space('.', 'T') && needs_space('a', 'b') && needs_space(',', 'ü'));
        for (end, start) in [
            (' ', 'a'),
            ('\n', 'a'),
            ('a', ','),
            ('(', 'a'),
            ('。', '今'),
            ('a', '\n'),
        ] {
            assert!(!needs_space(end, start), "{end:?} {start:?}");
        }
    }

    #[test]
    fn a_key_or_another_window_ends_the_text() {
        let last = Last {
            target: 7,
            end: '.',
            typed: 3,
            at: Instant::now(),
        };
        assert!(follows(&last, 7, 3));
        assert!(!follows(&last, 7, 4));
        assert!(!follows(&last, 8, 3));
    }
}

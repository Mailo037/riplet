//! The dictation shortcut: holding, double taps and Escape. Every system only reports its key
//! presses here, so the shortcut behaves the same everywhere.
use super::{foreground_window, Action};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc::Sender, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const HOLD: Duration = Duration::from_millis(250);
const DOUBLE_TAP: Duration = Duration::from_millis(400);

/// The keys that matter. `Win` is the Windows key, which is Super on Linux and Command on a Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Ctrl,
    Win,
    Alt,
    Shift,
    Space,
    Escape,
    V,
    T,
    E,
    Other,
}

/// What the system has to do after a key event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reply {
    /// Keep the key away from the app in front, if the system can.
    pub swallow: bool,
    /// Call `hold_elapsed` after `HOLD`, unless a later reply says otherwise.
    pub waiting: bool,
}

#[derive(Clone, Copy)]
enum Press {
    Toggle(isize),
    Pending(isize, Instant),
    Holding,
    Consumed,
}

/// The extra key that turns the running dictation into a prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Extra {
    #[default]
    No,
    Seen,
    Sent,
}

#[derive(Default)]
struct Keys {
    ctrl: bool,
    win: bool,
    alt: bool,
    shift: bool,
    space: bool,
    pressed: Option<Press>,
    last_tap: Option<Instant>,
    recording: bool,
    blocked: bool,
    consumed: Option<Key>,
    shortcut: String,
    mode: String,
    translate: bool,
    edit: bool,
    prompt: bool,
    extra: Extra,
}

static KEYS: OnceLock<Mutex<Keys>> = OnceLock::new();
static EVENTS: OnceLock<Sender<Action>> = OnceLock::new();


/// Systems can occasionally miss a key-up while they are busy
/// switching desktops, locking the session, or waking from sleep. Clear
/// stale modifier state before handling the next event so one missed
/// release cannot disable the shortcut until the app is restarted.
fn resync_stale_keys(keys: &mut Keys, is_down: impl Fn(Key) -> bool) -> Option<Action> {
    let win_relevant = keys.shortcut == "Ctrl+Win";
    let alt_relevant = keys.shortcut == "Ctrl+Alt+Space";
    let shift_relevant = keys.shortcut == "Ctrl+Shift+Space";
    let mut changed = false;
    let mut relevant_released = false;
    for (held, down, relevant) in [
        (&mut keys.ctrl, is_down(Key::Ctrl), true),
        (&mut keys.win, is_down(Key::Win), win_relevant),
        (&mut keys.alt, is_down(Key::Alt), alt_relevant),
        (&mut keys.shift, is_down(Key::Shift), shift_relevant),
        (&mut keys.space, is_down(Key::Space), !win_relevant),
    ] {
        if *held && !down {
            *held = false;
            changed = true;
            relevant_released |= relevant;
        }
    }
    if !changed || !relevant_released {
        return None;
    }
    keys.blocked = false;
    match keys.pressed.take()? {
        Press::Holding => Some(Action::Stop),
        Press::Toggle(target) => Some(Action::Toggle(target)),
        Press::Pending(_, started) => {
            if started.elapsed() < HOLD {
                keys.last_tap = Some(Instant::now());
            }
            None
        }
        Press::Consumed => None,
    }
}

pub fn set_recording(recording: bool) {
    if let Some(mut keys) = KEYS.get().and_then(|lock| lock.lock().ok()) {
        keys.recording = recording;
        if recording {
            keys.last_tap = None;
        }
    }
}

fn begin_hold(keys: &mut Keys) -> Option<Action> {
    if let Some(Press::Pending(target, _)) = keys.pressed {
        keys.pressed = Some(Press::Holding);
        return Some(Action::Start(target));
    }
    None
}

/// Shift joins the shortcut, or Alt where Shift already belongs to it.
fn extra_key(shortcut: &str) -> Key {
    if shortcut == "Ctrl+Shift+Space" {
        Key::Alt
    } else {
        Key::Shift
    }
}

/// Puts the wish for a prompt next to `action`. The extra key counts whenever it is held together
/// with the shortcut: at the start, while speaking or for the stop.
fn with_prompt(keys: &mut Keys, action: Option<Action>) -> [Option<Action>; 2] {
    let held = match extra_key(&keys.shortcut) {
        Key::Alt => keys.alt,
        _ => keys.shift,
    };
    if keys.prompt && held && keys.pressed.is_some() && keys.extra == Extra::No {
        keys.extra = Extra::Seen;
    }
    let begun = matches!(
        action,
        Some(Action::Start(_) | Action::Toggle(_) | Action::Stop)
    ) || matches!(keys.pressed, Some(Press::Holding | Press::Consumed));
    let prompt = (keys.extra == Extra::Seen && begun && !matches!(action, Some(Action::Cancel)))
        .then_some(Action::Prompt);
    if prompt.is_some() {
        keys.extra = Extra::Sent;
    }
    if keys.pressed.is_none() {
        keys.extra = Extra::No;
    }
    // A dictation has to run before it can become a prompt, and must not end before that.
    if keys.recording {
        [prompt, action]
    } else {
        [action, prompt]
    }
}

fn advance(keys: &mut Keys, code: Key, down: bool) -> Option<Action> {
    let ctrl = code == Key::Ctrl;
    let win = code == Key::Win;
    let alt = code == Key::Alt;
    let shift = code == Key::Shift;
    let space = code == Key::Space;
    let new_space = space && down && !keys.space;
    if ctrl {
        keys.ctrl = down;
    }
    if win {
        keys.win = down;
    }
    if alt {
        keys.alt = down;
    }
    if shift {
        keys.shift = down;
    }
    if space {
        keys.space = down;
    }
    if !keys.ctrl && !keys.win {
        keys.blocked = false;
    }
    if code == Key::Escape && down {
        keys.pressed = None;
        keys.last_tap = None;
        keys.blocked = keys.ctrl || keys.win;
        return Some(Action::Cancel);
    }
    if down && !ctrl && !win && !shift && !alt && !space {
        keys.last_tap = None;
    }
    if down && keys.ctrl && keys.alt && keys.shift && !keys.win && keys.consumed.is_none() {
        let action = match code {
            Key::V => Some(Action::PasteLast(foreground_window())),
            Key::T if keys.translate => Some(Action::Translate(foreground_window())),
            Key::E if keys.edit => Some(Action::Edit(foreground_window())),
            _ => None,
        };
        if action.is_some() {
            keys.consumed = Some(code);
            return action;
        }
    }

    let modifiers_only = keys.shortcut == "Ctrl+Win";
    let joins = keys.prompt && code == extra_key(&keys.shortcut);
    if modifiers_only && down && !ctrl && !win && !joins && (keys.ctrl || keys.win) {
        keys.blocked = true;
        if matches!(keys.pressed.take(), Some(Press::Holding)) {
            return Some(Action::Cancel);
        }
    }
    let release = if modifiers_only {
        if keys.mode == "hold" {
            !keys.ctrl && !keys.win
        } else {
            ctrl || win
        }
    } else {
        space
            || ctrl
            || (alt && keys.shortcut == "Ctrl+Alt+Space")
            || (shift && keys.shortcut == "Ctrl+Shift+Space")
    };
    if !down && release {
        return match keys.pressed.take()? {
            Press::Holding => Some(Action::Stop),
            Press::Toggle(target) => Some(Action::Toggle(target)),
            Press::Pending(_, started) => {
                if started.elapsed() < HOLD {
                    keys.last_tap = Some(Instant::now());
                }
                None
            }
            Press::Consumed => None,
        };
    }

    let trigger = if modifiers_only {
        (ctrl || win) && keys.ctrl && keys.win && !keys.alt && (!keys.shift || keys.prompt) && !keys.blocked
    } else {
        new_space
            && keys.ctrl
            && !keys.win
            && ((keys.shortcut == "Ctrl+Alt+Space" && keys.alt && (!keys.shift || keys.prompt))
                || (keys.shortcut == "Ctrl+Shift+Space" && keys.shift && (!keys.alt || keys.prompt)))
    };
    if down && trigger && keys.pressed.is_none() {
        let target = foreground_window();
        keys.pressed = Some(Press::Consumed);
        if !modifiers_only {
            keys.consumed = Some(code);
        }
        return match keys.mode.as_str() {
            "hold" => {
                keys.pressed = Some(Press::Holding);
                Some(Action::Start(target))
            }
            "hybrid" if keys.recording => Some(Action::Stop),
            "hybrid" => {
                if keys
                    .last_tap
                    .take()
                    .is_some_and(|tap| tap.elapsed() <= DOUBLE_TAP)
                {
                    Some(Action::Start(target))
                } else {
                    keys.pressed = Some(Press::Pending(target, Instant::now()));
                    None
                }
            }
            _ if modifiers_only => {
                keys.pressed = Some(Press::Toggle(target));
                None
            }
            _ => Some(Action::Toggle(target)),
        };
    }
    None
}


pub fn set_shortcut(
    shortcut: &str,
    mode: &str,
    translate: bool,
    edit: bool,
    prompt: bool,
) -> Result<(), String> {
    if !matches!(shortcut, "Ctrl+Win" | "Ctrl+Alt+Space" | "Ctrl+Shift+Space") {
        return Err("Choose Ctrl+Win, Ctrl+Alt+Space, or Ctrl+Shift+Space.".into());
    }
    if !matches!(mode, "toggle" | "hold" | "hybrid") {
        return Err("Choose tap, hold or both.".into());
    }
    let mut keys = KEYS
        .get_or_init(|| Mutex::new(Keys::default()))
        .lock()
        .map_err(|e| e.to_string())?;
    if keys.shortcut != shortcut || keys.mode != mode {
        if keys.pressed.is_some() {
            return Err("Release your dictation shortcut first.".into());
        }
        keys.last_tap = None;
        keys.shortcut = shortcut.into();
        keys.mode = mode.into();
    }
    keys.translate = translate;
    keys.edit = edit;
    keys.prompt = prompt;
    Ok(())
}

/// What a system has to register to keep the keys away from other apps.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(windows, allow(dead_code))]
pub struct Wanted {
    pub shortcut: String,
    pub translate: bool,
    pub edit: bool,
    pub prompt: bool,
}

#[cfg_attr(windows, allow(dead_code))]
pub fn wanted() -> Option<Wanted> {
    let keys = KEYS.get()?.lock().ok()?;
    Some(Wanted {
        shortcut: keys.shortcut.clone(),
        translate: keys.translate,
        edit: keys.edit,
        prompt: keys.prompt,
    })
}

/// Riplet reports what it wants here. Call it once, before the first key.
pub fn listen(sender: Sender<Action>) -> Result<(), String> {
    EVENTS
        .set(sender)
        .map_err(|_| "Keyboard listener is already running".to_owned())
}

fn send(action: Option<Action>) {
    if let (Some(action), Some(sender)) = (action, EVENTS.get()) {
        let _ = sender.send(action);
    }
}

/// Counts the keys that go to other apps. Riplet's own typing never gets here.
static TYPED: AtomicU64 = AtomicU64::new(0);
/// Some systems only report the shortcut. Any other key shows that this one reports them all.
static SEES_ALL: AtomicBool = AtomicBool::new(false);

/// Changes with every key that may have changed a text or moved its cursor.
/// `None` if this system does not tell.
pub fn typed() -> Option<u64> {
    SEES_ALL
        .load(Ordering::Acquire)
        .then(|| TYPED.load(Ordering::Acquire))
}

fn count(key: Key) {
    if key == Key::Other {
        SEES_ALL.store(true, Ordering::Release);
    }
    if matches!(key, Key::Other | Key::Space | Key::V | Key::T | Key::E) {
        TYPED.fetch_add(1, Ordering::AcqRel);
    }
}

/// Every key press and release, in order. `is_down` tells what is held right now, so a release
/// that got lost does not block the shortcut.
pub fn handle(key: Key, down: bool, is_down: impl Fn(Key) -> bool) -> Reply {
    let Some(mut keys) = KEYS.get().and_then(|lock| lock.lock().ok()) else {
        return Reply::default();
    };
    let stale = resync_stale_keys(&mut keys, is_down);
    with_prompt(&mut keys, stale).into_iter().for_each(send);
    let action = advance(&mut keys, key, down);
    with_prompt(&mut keys, action).into_iter().for_each(send);
    let swallow = keys.consumed == Some(key);
    if swallow && !down {
        keys.consumed = None;
    }
    if down && !swallow {
        count(key);
    }
    Reply {
        swallow,
        waiting: matches!(keys.pressed, Some(Press::Pending(..))),
    }
}

/// The shortcut is held long enough to start.
pub fn hold_elapsed() {
    if let Some(mut keys) = KEYS.get().and_then(|lock| lock.lock().ok()) {
        let action = begin_hold(&mut keys);
        with_prompt(&mut keys, action).into_iter().for_each(send);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_shortcuts_require_all_modifiers_and_respect_opt_in() {
        for key in [Key::V, Key::T, Key::E] {
            let mut keys = Keys::default();
            for modifier in [Key::Ctrl, Key::Alt, Key::Shift] {
                assert!(advance(&mut keys, key, true).is_none());
                advance(&mut keys, modifier, true);
            }
            if key != Key::V {
                assert!(advance(&mut keys, key, true).is_none());
                keys.translate = true;
                keys.edit = true;
            }
            let event = advance(&mut keys, key, true);
            assert!(matches!(
                (key, event),
                (Key::V, Some(Action::PasteLast(_)))
                    | (Key::T, Some(Action::Translate(_)))
                    | (Key::E, Some(Action::Edit(_)))
            ));
            assert!(advance(&mut keys, key, true).is_none());
        }
    }

    #[test]
    fn hybrid_double_tap_latches_hold_stops_and_escape_cancels() {
        for (modifier, shortcut) in [
            (Key::Alt, "Ctrl+Alt+Space"),
            (Key::Shift, "Ctrl+Shift+Space"),
        ] {
            let mut keys = Keys {
                mode: "hybrid".into(),
                shortcut: shortcut.into(),
                ..Keys::default()
            };
            advance(&mut keys, Key::Ctrl, true);
            advance(&mut keys, modifier, true);
            let space = Key::Space;
            assert!(advance(&mut keys, space, true).is_none());
            assert!(advance(&mut keys, space, true).is_none());
            assert!(advance(&mut keys, space, false).is_none());
            assert!(begin_hold(&mut keys).is_none());
            assert!(matches!(
                advance(&mut keys, space, true),
                Some(Action::Start(_))
            ));
            assert!(advance(&mut keys, space, false).is_none());
            keys.recording = true;
            assert!(matches!(
                advance(&mut keys, space, true),
                Some(Action::Stop)
            ));
            assert!(advance(&mut keys, space, false).is_none());
            keys.recording = false;
            advance(&mut keys, space, true);
            assert!(matches!(begin_hold(&mut keys), Some(Action::Start(_))));
            assert!(matches!(
                advance(&mut keys, modifier, false),
                Some(Action::Stop)
            ));
            assert!(advance(&mut keys, space, false).is_none());
            advance(&mut keys, modifier, true);
            advance(&mut keys, space, true);
            assert!(matches!(
                advance(&mut keys, Key::Escape, true),
                Some(Action::Cancel)
            ));
            assert!(advance(&mut keys, space, false).is_none());
        }
    }

    #[test]
    fn hybrid_ctrl_win_stops_on_first_release_and_expires_single_taps() {
        let mut keys = Keys {
            shortcut: "Ctrl+Win".into(),
            mode: "hybrid".into(),
            ..Keys::default()
        };
        let ctrl = Key::Ctrl;
        let win = Key::Win;
        advance(&mut keys, ctrl, true);
        assert!(advance(&mut keys, win, true).is_none());
        assert!(advance(&mut keys, win, false).is_none());
        keys.last_tap = Some(Instant::now() - Duration::from_secs(1));
        assert!(advance(&mut keys, win, true).is_none());
        assert!(matches!(begin_hold(&mut keys), Some(Action::Start(_))));
        assert!(matches!(
            advance(&mut keys, ctrl, false),
            Some(Action::Stop)
        ));
        assert!(advance(&mut keys, win, false).is_none());
    }

    #[test]
    fn shortcut_releases_once_and_ignores_other_chords() {
        let mut keys = Keys {
            shortcut: "Ctrl+Win".into(),
            ..Keys::default()
        };
        assert!(advance(&mut keys, Key::Ctrl, true).is_none());
        assert!(advance(&mut keys, Key::Win, true).is_none());
        assert!(matches!(
            advance(&mut keys, Key::Win, false),
            Some(Action::Toggle(_))
        ));
        assert!(advance(&mut keys, Key::Ctrl, false).is_none());
        advance(&mut keys, Key::Ctrl, true);
        advance(&mut keys, Key::Win, true);
        advance(&mut keys, Key::E, true);
        assert!(advance(&mut keys, Key::Win, false).is_none());
        assert!(matches!(
            advance(&mut keys, Key::Escape, true),
            Some(Action::Cancel)
        ));
    }

    /// Everything one key sends, in order.
    fn press(keys: &mut Keys, key: Key, down: bool) -> Vec<Action> {
        let action = advance(keys, key, down);
        with_prompt(keys, action).into_iter().flatten().collect()
    }

    #[test]
    fn extra_key_makes_a_prompt_at_the_start_or_while_speaking() {
        for (shortcut, held, last, extra) in [
            ("Ctrl+Win", Key::Ctrl, Key::Win, Key::Shift),
            ("Ctrl+Alt+Space", Key::Alt, Key::Space, Key::Shift),
            ("Ctrl+Shift+Space", Key::Shift, Key::Space, Key::Alt),
        ] {
            for before in [true, false] {
                let mut keys = Keys {
                    shortcut: shortcut.into(),
                    mode: "hybrid".into(),
                    prompt: true,
                    ..Keys::default()
                };
                press(&mut keys, Key::Ctrl, true);
                press(&mut keys, held, true);
                if before {
                    assert!(press(&mut keys, extra, true).is_empty());
                }
                assert!(press(&mut keys, last, true).is_empty());
                let start = begin_hold(&mut keys);
                let sent = with_prompt(&mut keys, start);
                assert!(matches!(sent[0], Some(Action::Start(_))));
                assert_eq!(matches!(sent[1], Some(Action::Prompt)), before);
                keys.recording = true;
                let sent = press(&mut keys, extra, true);
                assert_eq!(matches!(sent[..], [Action::Prompt]), !before);
                // Held keys repeat, but one dictation is asked for a prompt only once.
                assert!(press(&mut keys, extra, true).is_empty());
                assert!(press(&mut keys, extra, false).is_empty());
                assert!(matches!(press(&mut keys, last, false)[..], [Action::Stop]));
                assert_eq!(keys.extra, Extra::No);
            }
        }
    }

    #[test]
    fn extra_key_works_for_taps_and_needs_its_switch() {
        let mut keys = Keys {
            shortcut: "Ctrl+Win".into(),
            mode: "toggle".into(),
            prompt: true,
            ..Keys::default()
        };
        for recording in [false, true] {
            keys.recording = recording;
            for key in [Key::Ctrl, Key::Shift, Key::Win] {
                assert!(press(&mut keys, key, true).is_empty());
            }
            let sent = press(&mut keys, Key::Win, false);
            assert!(if recording {
                matches!(sent[..], [Action::Prompt, Action::Toggle(_)])
            } else {
                matches!(sent[..], [Action::Toggle(_), Action::Prompt])
            });
            press(&mut keys, Key::Shift, false);
            press(&mut keys, Key::Ctrl, false);
        }
        keys.prompt = false;
        for key in [Key::Ctrl, Key::Shift, Key::Win] {
            press(&mut keys, key, true);
        }
        assert!(press(&mut keys, Key::Win, false).is_empty());
    }

    #[test]
    fn hold_mode_waits_for_both_ctrl_win_keys() {
        let mut keys = Keys {
            shortcut: "Ctrl+Win".into(),
            mode: "hold".into(),
            ..Keys::default()
        };
        assert!(advance(&mut keys, Key::Ctrl, true).is_none());
        assert!(matches!(
            advance(&mut keys, Key::Win, true),
            Some(Action::Start(_))
        ));
        assert!(advance(&mut keys, Key::Ctrl, false).is_none());
        assert!(matches!(
            advance(&mut keys, Key::Win, false),
            Some(Action::Stop)
        ));
    }
}

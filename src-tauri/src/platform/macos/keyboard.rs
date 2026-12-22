//! Listens for the shortcut in every app and keeps its keys away from them.
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use objc2_core_foundation::{kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

use super::{access, insert::OWN_EVENT};
use crate::platform::keys::{self, Key};
use crate::platform::Action;

/// How often Riplet looks whether it may still listen.
const CHECK: Duration = Duration::from_secs(1);
const SPACE: u16 = 49;

thread_local! {
    /// When the shortcut has been held long enough. Everything here runs on one thread.
    static HOLD_ENDS: Cell<Option<Instant>> = const { Cell::new(None) };
}
/// macOS switches a slow listener off. The loop below switches it on again.
static STOPPED: AtomicBool = AtomicBool::new(false);

fn key(code: i64) -> Key {
    match code {
        55 | 54 => Key::Win,
        59 | 62 => Key::Ctrl,
        58 | 61 => Key::Alt,
        56 | 60 => Key::Shift,
        49 => Key::Space,
        53 => Key::Escape,
        9 => Key::V,
        17 => Key::T,
        14 => Key::E,
        _ => Key::Other,
    }
}

/// macOS reports modifiers as one event for both directions. The flags say which it was.
fn modifier_down(key: Key, flags: CGEventFlags) -> Option<bool> {
    let flag = match key {
        Key::Win => CGEventFlags::MaskCommand,
        Key::Ctrl => CGEventFlags::MaskControl,
        Key::Alt => CGEventFlags::MaskAlternate,
        Key::Shift => CGEventFlags::MaskShift,
        _ => return None,
    };
    Some(flags.contains(flag))
}

/// True when the key must not reach the app in front.
fn react(kind: CGEventType, event: &CGEvent) -> bool {
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    if field(CGEventField::EventSourceUserData) == OWN_EVENT {
        return false;
    }
    let code = key(field(CGEventField::KeyboardEventKeycode));
    let flags = CGEvent::flags(Some(event));
    let down = match kind {
        CGEventType::KeyDown => true,
        CGEventType::KeyUp => false,
        _ => match modifier_down(code, flags) {
            Some(down) => down,
            None => return false,
        },
    };
    let is_down = |other: Key| {
        // The flags already include this event, but the shortcut has not seen it yet.
        other == code
            || modifier_down(other, flags).unwrap_or_else(|| {
                CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, SPACE)
            })
    };
    let reply = keys::handle(code, down, is_down);
    HOLD_ENDS.with(|ends| {
        let end = ends.get().unwrap_or_else(|| Instant::now() + keys::HOLD);
        ends.set(reply.waiting.then_some(end));
    });
    reply.swallow
}

unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    if matches!(
        kind,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        STOPPED.store(true, Ordering::Release);
        return event.as_ptr();
    }
    // SAFETY: macOS keeps the event alive during this call.
    if react(kind, unsafe { event.as_ref() }) {
        null_mut()
    } else {
        event.as_ptr()
    }
}

fn open_tap() -> Option<CFRetained<CFMachPort>> {
    let mask = [
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
    ]
    .iter()
    .fold(0, |mask, kind| mask | 1u64 << kind.0);
    // SAFETY: the callback has the right shape and needs no extra data.
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(on_event),
            null_mut(),
        )
    }?;
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)?;
    // SAFETY: a constant of the system.
    CFRunLoop::current()?.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
    CGEvent::tap_enable(&tap, true);
    Some(tap)
}

/// Ends when Riplet may no longer listen.
fn follow(tap: &CFMachPort) {
    let mut checked = Instant::now();
    loop {
        let left = HOLD_ENDS
            .get()
            .map_or(CHECK, |end| end.saturating_duration_since(Instant::now()));
        // SAFETY: a constant of the system.
        let mode = unsafe { kCFRunLoopDefaultMode };
        CFRunLoop::run_in_mode(mode, left.as_secs_f64(), true);
        if HOLD_ENDS.get().is_some_and(|end| end <= Instant::now()) {
            HOLD_ENDS.set(None);
            keys::hold_elapsed();
        }
        if checked.elapsed() >= CHECK {
            if !access::trusted() {
                return;
            }
            checked = Instant::now();
        }
        if STOPPED.swap(false, Ordering::AcqRel) {
            CGEvent::tap_enable(tap, true);
        }
    }
}

/// The permission can come and go while Riplet runs. A listener without permission would hold
/// up every key on this Mac, so it is removed at once.
pub fn start_hook(sender: Sender<Action>) -> Result<(), String> {
    keys::listen(sender)?;
    thread::Builder::new()
        .name("shortcut".into())
        .spawn(|| loop {
            if access::trusted() {
                if let Some(tap) = open_tap() {
                    follow(&tap);
                    tap.invalidate();
                    HOLD_ENDS.set(None);
                }
            }
            thread::sleep(CHECK);
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_go_down_and_up_with_their_flag() {
        let both = CGEventFlags::MaskControl | CGEventFlags::MaskCommand;
        assert_eq!((key(55), key(59)), (Key::Win, Key::Ctrl));
        assert_eq!(modifier_down(Key::Ctrl, both), Some(true));
        assert_eq!(modifier_down(Key::Shift, both), Some(false));
        assert_eq!(modifier_down(Key::Space, both), None);
    }
}

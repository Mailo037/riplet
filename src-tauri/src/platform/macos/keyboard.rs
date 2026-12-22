//! Listens for the shortcut in every app and keeps its keys away from them.
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use objc2_core_foundation::{kCFRunLoopDefaultMode, CFMachPort, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

use super::{access, insert::OWN_EVENT};
use crate::platform::keys::{self, Key};
use crate::platform::Action;

fn key(code: i64) -> Key {
    match code {
        55 | 54 => Key::Super,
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
        Key::Super => CGEventFlags::MaskCommand,
        Key::Ctrl => CGEventFlags::MaskControl,
        Key::Alt => CGEventFlags::MaskAlternate,
        Key::Shift => CGEventFlags::MaskShift,
        _ => return None,
    };
    Some(flags.contains(flag))
}

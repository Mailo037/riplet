//! Other apps, seen through the accessibility interface of macOS. All of it needs the
//! permission under System Settings → Privacy & Security → Accessibility.
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{
    kCFBooleanTrue, CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint,
};
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};

type AxError = i32;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: &CFType, seconds: f32) -> AxError;
    fn AXUIElementCopyAttributeValue(
        element: &CFType,
        attribute: &CFString,
        value: *mut *mut CFType,
    ) -> AxError;
    fn AXUIElementSetAttributeValue(
        element: &CFType,
        attribute: &CFString,
        value: &CFType,
    ) -> AxError;
    fn AXUIElementPerformAction(element: &CFType, action: &CFString) -> AxError;
    fn AXValueGetValue(value: &CFType, kind: u32, target: *mut c_void) -> u8;
}

/// An app that hangs may not hold up Riplet, least of all the keyboard.
const TIMEOUT: f32 = 0.2;

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Lets macOS show its own question, which also puts Riplet on the list in System Settings.
pub fn ask_for_trust() -> bool {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(true)]);
    unsafe { AXIsProcessTrustedWithOptions((&raw const *options).cast()) != 0 }
}

pub struct Element(CFRetained<CFType>);

impl Element {
    pub fn app(pid: i32) -> Option<Self> {
        let element = NonNull::new(unsafe { AXUIElementCreateApplication(pid) })?;
        // SAFETY: the name of the function says that the caller owns the result.
        let element = unsafe { CFRetained::from_raw(element) };
        unsafe { AXUIElementSetMessagingTimeout(&element, TIMEOUT) };
        Some(Self(element))
    }

    fn value(&self, name: &str) -> Option<CFRetained<CFType>> {
        let mut value = std::ptr::null_mut();
        let error = unsafe {
            AXUIElementCopyAttributeValue(&self.0, &CFString::from_str(name), &mut value)
        };
        let value = NonNull::new(value)?;
        // SAFETY: a copied value belongs to the caller.
        let value = unsafe { CFRetained::from_raw(value) };
        (error == 0).then_some(value)
    }

    pub fn child(&self, name: &str) -> Option<Self> {
        self.value(name).map(Self)
    }

    pub fn children(&self, name: &str) -> Vec<Self> {
        let Some(Ok(list)) = self.value(name).map(|value| value.downcast::<CFArray>()) else {
            return Vec::new();
        };
        // SAFETY: accessibility lists hold Core Foundation objects only.
        let list = unsafe { list.cast_unchecked::<CFType>() };
        (0..list.len())
            .filter_map(|index| list.get(index).map(Self))
            .collect()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let text = self.value(name)?.downcast::<CFString>().ok()?;
        Some(text.to_string())
    }

    pub fn is(&self, name: &str) -> bool {
        self.value(name)
            .and_then(|value| value.downcast::<CFBoolean>().ok())
            .is_some_and(|value| value.as_bool())
    }

    pub fn turn_on(&self, name: &str) -> bool {
        let Some(yes) = (unsafe { kCFBooleanTrue }) else {
            return false;
        };
        unsafe { AXUIElementSetAttributeValue(&self.0, &CFString::from_str(name), yes) == 0 }
    }

    pub fn perform(&self, action: &str) -> bool {
        unsafe { AXUIElementPerformAction(&self.0, &CFString::from_str(action)) == 0 }
    }

    /// The left top corner, counted from the left top corner of the main screen.
    pub fn position(&self) -> Option<(f64, f64)> {
        const POINT: u32 = 1;
        let value = self.value("AXPosition")?;
        let mut point = CGPoint { x: 0.0, y: 0.0 };
        (unsafe { AXValueGetValue(&value, POINT, (&raw mut point).cast()) } != 0)
            .then_some((point.x, point.y))
    }

    /// The number macOS gives this window. There is no public way to ask for it, so a future
    /// macOS may not answer. Then Riplet only knows the app.
    pub fn window_number(&self) -> Option<u32> {
        type GetWindow = unsafe extern "C" fn(&CFType, *mut u32) -> AxError;
        static GET: std::sync::OnceLock<Option<GetWindow>> = std::sync::OnceLock::new();
        let get = (*GET.get_or_init(|| unsafe {
            let found = libc::dlsym(libc::RTLD_DEFAULT, c"_AXUIElementGetWindow".as_ptr());
            (!found.is_null()).then(|| std::mem::transmute::<*mut c_void, GetWindow>(found))
        }))?;
        let mut number = 0;
        (unsafe { get(&self.0, &mut number) } == 0 && number != 0).then_some(number)
    }
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

/// A window of any app as one number: the process in the upper half, the window in the lower.
/// The lower half is 0 if only the app is known.
pub fn pack(pid: i32, window: u32) -> isize {
    ((pid as i64) << 32 | i64::from(window)) as isize
}

pub fn pid_of(target: isize) -> i32 {
    (target as i64 >> 32) as i32
}

pub fn window_of(target: isize) -> u32 {
    target as i64 as u32
}

/// The same window, or the same app if one of the windows is unknown.
pub fn same(a: isize, b: isize) -> bool {
    a != 0
        && pid_of(a) == pid_of(b)
        && (window_of(a) == window_of(b) || window_of(a) == 0 || window_of(b) == 0)
}

pub fn front_app() -> Option<i32> {
    let pid = NSWorkspace::sharedWorkspace()
        .frontmostApplication()?
        .processIdentifier();
    (pid > 0).then_some(pid)
}

pub fn app_name(pid: i32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?
        .localizedName()
        .map(|name| name.to_string())
}

pub fn running(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|app| !app.isTerminated())
}

/// The front window of an app from the list of windows, which needs no permission.
fn listed_window(pid: i32) -> Option<u32> {
    use objc2_core_foundation::CFNumber;
    let list = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    )?;
    // SAFETY: the list holds one dictionary with text keys per window.
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    let number = |window: &CFDictionary<CFString, CFType>, key: &'static str| {
        window
            .get(&CFString::from_static_str(key))?
            .downcast::<CFNumber>()
            .ok()?
            .as_i64()
    };
    (0..list.len())
        .filter_map(|index| list.get(index))
        .find(|window| {
            number(window, "kCGWindowOwnerPID") == Some(pid.into())
                && number(window, "kCGWindowLayer") == Some(0)
        })
        .and_then(|window| number(&window, "kCGWindowNumber"))
        .and_then(|number| u32::try_from(number).ok())
}

pub fn front_window() -> isize {
    let Some(pid) = front_app() else {
        return 0;
    };
    // Riplet never asks itself: the answer would have to come from the thread that may be waiting.
    let own = pid == std::process::id() as i32;
    let number = (!own && trusted())
        .then(|| Element::app(pid)?.child("AXFocusedWindow")?.window_number())
        .flatten()
        .or_else(|| listed_window(pid));
    pack(pid, number.unwrap_or(0))
}

/// Brings one window of another app to the front.
pub fn raise(target: isize) -> bool {
    let Some(app) = Element::app(pid_of(target)) else {
        return false;
    };
    if let Some(window) = app
        .children("AXWindows")
        .into_iter()
        .find(|window| window.window_number() == Some(window_of(target)))
    {
        window.turn_on("AXMain");
        window.perform("AXRaise");
    }
    app.turn_on("AXFrontmost")
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_holds_the_app_and_its_window() {
        let target = pack(4321, u32::MAX);
        assert_eq!((pid_of(target), window_of(target)), (4321, u32::MAX));
        assert!(same(target, target));
        assert!(same(target, pack(4321, 0)));
        assert!(!same(target, pack(4321, 7)));
        assert!(!same(target, pack(1234, u32::MAX)));
        assert!(!same(0, 0));
    }
}

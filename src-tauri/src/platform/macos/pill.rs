//! The pill floats above every app and never takes the keyboard away from the one in front.
//! All positions here are points, counted from the left top corner of the main screen.
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSPopUpMenuWindowLevel, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_graphics::{CGEvent, CGEventSource, CGEventSourceStateID, CGMouseButton};
use objc2_foundation::{NSPoint, NSRect};
use tauri::Emitter;

use super::access;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn holds(&self, (x, y): (f64, f64)) -> bool {
        (self.left..self.left + self.width).contains(&x)
            && (self.top..self.top + self.height).contains(&y)
    }

    fn whole(&self) -> (i32, i32, i32, i32) {
        (
            self.left.round() as i32,
            self.top.round() as i32,
            self.width.round() as i32,
            self.height.round() as i32,
        )
    }
}

/// macOS counts from the bottom, everything else here from the top.
fn from_top(rect: NSRect, main_height: f64) -> Area {
    Area {
        left: rect.origin.x,
        top: main_height - rect.origin.y - rect.size.height,
        width: rect.size.width,
        height: rect.size.height,
    }
}

/// Every screen with the part that the menu bar and the Dock leave free.
static SCREENS: Mutex<(Option<Instant>, Vec<(Area, Area)>)> = Mutex::new((None, Vec::new()));

fn main_height(main: MainThreadMarker) -> f64 {
    NSScreen::screens(main)
        .firstObject()
        .map_or(0.0, |screen| screen.frame().size.height)
}

fn read_screens(main: MainThreadMarker) {
    let height = main_height(main);
    let screens = NSScreen::screens(main)
        .iter()
        .map(|screen| {
            (
                from_top(screen.frame(), height),
                from_top(screen.visibleFrame(), height),
            )
        })
        .collect();
    if let Ok(mut known) = SCREENS.lock() {
        *known = (Some(Instant::now()), screens);
    }
}

/// Only the main thread may ask for screens. Waiting for it could block Riplet, so this
/// answers with what is known and asks for news in the background.
fn screens() -> Vec<(Area, Area)> {
    if let Some(main) = MainThreadMarker::new() {
        read_screens(main);
    }
    let Ok(mut known) = SCREENS.lock() else {
        return Vec::new();
    };
    if known
        .0
        .is_none_or(|time| time.elapsed() > Duration::from_millis(500))
    {
        known.0 = Some(Instant::now());
        DispatchQueue::main().exec_async(|| {
            if let Some(main) = MainThreadMarker::new() {
                read_screens(main);
            }
        });
    }
    known.1.clone()
}

fn pointer() -> Option<(f64, f64)> {
    let point = CGEvent::location(Some(&*CGEvent::new(None)?));
    Some((point.x, point.y))
}

pub fn cursor_position() -> Option<(i32, i32)> {
    pointer().map(|(x, y)| (x.round() as i32, y.round() as i32))
}

fn screen_at(point: (f64, f64)) -> Option<(Area, Area)> {
    let screens = screens();
    screens
        .iter()
        .find(|(whole, _)| whole.holds(point))
        .or(screens.first())
        .copied()
}

pub fn cursor_work_area() -> Option<(i32, i32, i32, i32)> {
    Some(screen_at(pointer()?)?.1.whole())
}

/// The button that clicks, also when the mouse buttons are swapped.
pub fn primary_button_down() -> bool {
    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

/// True when another app fills the screen that `area` belongs to.
pub fn foreground_is_fullscreen(area: Option<(i32, i32, i32, i32)>) -> bool {
    let Some(pid) = access::front_app().filter(|pid| *pid != std::process::id() as i32) else {
        return false;
    };
    let Some(window) = access::trusted()
        .then(|| access::Element::app(pid)?.child("AXFocusedWindow"))
        .flatten()
        .filter(|window| window.is("AXFullScreen"))
    else {
        return false;
    };
    match (area, window.position().and_then(screen_at)) {
        (Some(area), Some((_, free))) => free.whole() == area,
        _ => true,
    }
}

/// The same kind of number that `foreground_window` gives for windows of other apps.
pub fn window_handle(window: &tauri::WebviewWindow) -> Option<isize> {
    let window = window.ns_window().ok()?.cast::<NSWindow>();
    // SAFETY: Tauri keeps the window alive, and its number never changes.
    let number = unsafe { window.as_ref() }?.windowNumber();
    Some(access::pack(
        std::process::id() as i32,
        u32::try_from(number).ok()?,
    ))
}

pub fn window_position(window: &tauri::WebviewWindow) -> Option<(i32, i32)> {
    let place = window.outer_position().ok()?;
    let scale = window.scale_factor().ok()?;
    let points = |value: i32| (f64::from(value) / scale).round() as i32;
    Some((points(place.x), points(place.y)))
}

fn on_window(window: isize, work: impl FnOnce(MainThreadMarker, &NSWindow) + Send + 'static) {
    let run = move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let number = access::window_of(window) as isize;
        if let Some(window) = NSApplication::sharedApplication(main).windowWithWindowNumber(number)
        {
            work(main, &window);
        }
    };
    if MainThreadMarker::new().is_some() {
        run();
    } else {
        DispatchQueue::main().exec_async(run);
    }
}

pub fn move_window(window: isize, x: i32, y: i32) {
    on_window(window, move |main, window| {
        window.setFrameTopLeftPoint(NSPoint::new(x.into(), main_height(main) - f64::from(y)));
        follow_pointer();
    });
}

/// The pill and the part of its window that takes clicks. macOS can only switch the mouse on
/// or off for a whole window, so this follows the pointer.
struct Pill {
    app: tauri::AppHandle,
    window: isize,
    area: Mutex<Area>,
    inside: AtomicBool,
}

static PILL: OnceLock<Pill> = OnceLock::new();

pub fn set_window_area(window: isize, left: i32, top: i32, right: i32, bottom: i32) {
    let Some(pill) = PILL.get().filter(|pill| pill.window == window) else {
        return;
    };
    if let Ok(mut area) = pill.area.lock() {
        *area = Area {
            left: left.into(),
            top: top.into(),
            width: (right - left).into(),
            height: (bottom - top).into(),
        };
    }
    on_window(window, |_, _| follow_pointer());
}

/// Call on the main thread only. Also tells the page where the pointer is: a web view in the
/// background does not notice it by itself.
fn follow_pointer() {
    let (Some(pill), Some(pointer)) = (PILL.get(), pointer()) else {
        return;
    };
    on_window(pill.window, move |main, window| {
        let frame = from_top(window.frame(), main_height(main));
        let place = (pointer.0 - frame.left, pointer.1 - frame.top);
        let inside = window.isVisible() && pill.area.lock().is_ok_and(|area| area.holds(place));
        let was_inside = pill.inside.swap(inside, Ordering::AcqRel);
        if inside != was_inside {
            window.setIgnoresMouseEvents(!inside);
        }
        if inside || was_inside {
            let _ = pill
                .app
                .emit_to("overlay", "overlay-pointer", inside.then_some(place));
        }
        if inside && !was_inside {
            // The pointer can leave without any event for this app, so look until it has left.
            std::thread::spawn(|| {
                while PILL
                    .get()
                    .is_some_and(|pill| pill.inside.load(Ordering::Acquire))
                {
                    std::thread::sleep(Duration::from_millis(33));
                    DispatchQueue::main().exec_async(follow_pointer);
                }
            });
        }
    });
}

extern "C-unwind" fn takes_keyboard(_: &AnyObject, _: Sel) -> Bool {
    Bool::NO
}

/// A click on a normal window brings its app to the front. Only a panel can stay behind, but
/// Tauri has no panels. So the finished window becomes one, which works because both look the
/// same in memory. That is checked, and without it only clicks on the pill take the focus.
fn become_panel(window: &NSWindow) {
    const FOCUSABLE: &CStr = c"focusable";
    static PANEL: OnceLock<Option<&'static AnyClass>> = OnceLock::new();
    let panel = PANEL.get_or_init(|| {
        let mut panel = ClassBuilder::new(c"RipletPill", class!(NSPanel))?;
        // SAFETY: both methods take nothing and return a BOOL.
        unsafe {
            panel.add_method(
                sel!(canBecomeKeyWindow),
                takes_keyboard as extern "C-unwind" fn(_, _) -> _,
            );
            panel.add_method(
                sel!(canBecomeMainWindow),
                takes_keyboard as extern "C-unwind" fn(_, _) -> _,
            );
        }
        // The window library reads this field of its own windows.
        panel.add_ivar::<Bool>(FOCUSABLE);
        Some(panel.register())
    });
    let object: &AnyObject = window;
    let Some(panel) = panel.filter(|panel| {
        let before = object.class();
        let field = |class: &AnyClass| class.instance_variable(FOCUSABLE).map(|f| f.offset());
        panel.instance_size() <= before.instance_size() && field(panel) == field(before)
    }) else {
        eprintln!("The pill stays a normal window on this version of macOS.");
        return;
    };
    // SAFETY: the new class has the same fields in the same places, as checked above.
    unsafe { AnyObject::set_class(object, panel) };
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    window.setHidesOnDeactivate(false);
    // macOS reads the style only while a panel is made. This tells it afterwards.
    let late = sel!(_setPreventsActivation:);
    if object.class().responds_to(late) {
        // SAFETY: the method exists and takes one BOOL.
        let _: () = unsafe { msg_send![window, _setPreventsActivation: true] };
    }
}

/// Call once, on the main thread, for the finished pill window.
pub fn prepare(window: &tauri::WebviewWindow) {
    let (Some(main), Some(handle)) = (MainThreadMarker::new(), window_handle(window)) else {
        return;
    };
    read_screens(main);
    let pill = Pill {
        app: tauri::Manager::app_handle(window).clone(),
        window: handle,
        area: Mutex::new(Area {
            left: 0.0,
            top: 0.0,
            width: 0.0,
            height: 0.0,
        }),
        inside: AtomicBool::new(false),
    };
    if PILL.set(pill).is_err() {
        return;
    }
    on_window(handle, |_, window| {
        become_panel(window);
        window.setLevel(NSPopUpMenuWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setIgnoresMouseEvents(true);
    });
    let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp;
    let elsewhere = RcBlock::new(|_: std::ptr::NonNull<NSEvent>| follow_pointer());
    let here = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| {
        follow_pointer();
        event.as_ptr()
    });
    // They stay for as long as Riplet runs.
    std::mem::forget(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        mask, &elsewhere,
    ));
    // SAFETY: the event goes back unchanged.
    std::mem::forget(unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &here) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSSize;

    #[test]
    fn screens_are_counted_from_the_top_of_the_main_one() {
        // A second screen that stands above the main one, which is 900 points high.
        let rect = NSRect::new(NSPoint::new(100.0, 900.0), NSSize::new(1920.0, 1080.0));
        let area = from_top(rect, 900.0);
        assert_eq!(area.whole(), (100, -1080, 1920, 1080));
        assert!(area.holds((100.0, -1.0)) && !area.holds((100.0, 0.0)));
    }
}

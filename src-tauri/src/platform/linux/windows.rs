//! Riplet's own windows and the window in front.
use super::x11::X;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use gtk::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, KeyButMask, StackMode, Window,
};

/// An app that only speaks Wayland. Riplet cannot know which one it is.
pub const WAYLAND_APP: isize = -1;

/// The toolkit may only be asked on the main thread, so the numbers are kept.
static OWN: Mutex<Option<HashMap<String, Window>>> = Mutex::new(None);

pub fn window_handle(window: &tauri::WebviewWindow) -> Option<isize> {
    let own = OWN.lock().ok()?;
    own.as_ref()?.get(window.label()).map(|id| *id as isize)
}

/// Called once for every new window.
pub fn prepare_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use webkit2gtk::WebViewExt;
    // A browser menu with "Reload" does not belong into an app.
    window.with_webview(|webview| {
        webview.inner().connect_context_menu(|_, _, _, _| true);
    })?;
    let (done, ready) = std::sync::mpsc::channel();
    let own = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(frame) = own.gtk_window() {
            frame.realize();
            let native = frame.window();
            if let Some(native) = &native {
                // The window manager would move the pill back onto the screen and give it
                // the keyboard. So the pill does without one.
                native.set_override_redirect(own.label() == "overlay");
            }
            if let Some(native) = native.and_then(|w| w.downcast::<gdkx11::X11Window>().ok()) {
                if let Ok(mut all) = OWN.lock() {
                    all.get_or_insert_default()
                        .insert(own.label().into(), native.xid() as Window);
                }
            }
        }
        let _ = done.send(());
    })?;
    let _ = ready.recv();
    if window.label() == "overlay" {
        if let Some(pill) = window_handle(window) {
            std::thread::spawn(move || stay_on_top(pill as Window));
        }
    }
    Ok(())
}

/// Without a window manager nobody lifts the pill above a window that just came to the front.
fn stay_on_top(pill: Window) {
    let Some(x) = X::get() else { return };
    let mut last = 0;
    loop {
        let active = x.active();
        if active != last {
            last = active;
            let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            if let Ok(cookie) = x.conn.configure_window(pill, &above) {
                cookie.ignore_error();
            }
            let _ = x.conn.flush();
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// Only this part of the window takes clicks, in real pixels: left, top, right, bottom.
pub fn set_click_area(window: &tauri::WebviewWindow, area: (i32, i32, i32, i32)) {
    let own = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(frame) = own.gtk_window() else { return };
        let scale = frame.scale_factor().max(1);
        let part = gtk::cairo::RectangleInt::new(
            area.0 / scale,
            area.1 / scale,
            (area.2 - area.0) / scale,
            (area.3 - area.1) / scale,
        );
        let region = gtk::cairo::Region::create_rectangle(&part);
        frame.input_shape_combine_region(Some(&region));
        // A simple desktop cannot draw see-through windows. There the rest is cut off.
        let see_through = WidgetExt::screen(&frame).is_some_and(|screen| screen.is_composited());
        frame.shape_combine_region((!see_through).then_some(&region));
    });
}

/// WebKit already slows down pages that nobody sees.
pub fn set_webview_suspended(_: &tauri::WebviewWindow, _: bool) {}
pub fn set_window_webview_suspended(_: &tauri::Window, _: bool) {}

pub fn foreground_window() -> isize {
    match X::get().map(X::active) {
        Some(window) if window != 0 => window as isize,
        _ if super::wayland() => WAYLAND_APP,
        _ => 0,
    }
}

/// Nothing is typed into Riplet itself.
pub fn insertion_target(target: isize) -> isize {
    if target <= 0 {
        return target;
    }
    let own = X::get().and_then(|x| x.pid(target as Window)) == Some(std::process::id());
    if own {
        0
    } else {
        target
    }
}

/// The class of the window, such as `slack` or `firefox`. It is the same however the app was
/// installed, unlike the name of the program.
pub fn process_name(target: isize) -> Option<String> {
    let x = X::get().filter(|_| target > 0)?;
    let class = x
        .conn
        .get_property(
            false,
            target as Window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            0,
            256,
        )
        .ok()?
        .reply()
        .ok()?
        .value;
    let class = class.split(|byte| *byte == 0).nth(1)?;
    Some(String::from_utf8_lossy(class).to_lowercase()).filter(|name| !name.is_empty())
}

pub fn move_window(window: isize, left: i32, top: i32) {
    if let Some(x) = X::get() {
        let place = ConfigureWindowAux::new().x(left).y(top);
        if let Ok(cookie) = x.conn.configure_window(window as Window, &place) {
            cookie.ignore_error();
        }
        let _ = x.conn.flush();
    }
}

fn pointer(x: &X) -> Option<((i32, i32), KeyButMask)> {
    let reply = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
    Some(((reply.root_x.into(), reply.root_y.into()), reply.mask))
}

pub fn cursor_position() -> Option<(i32, i32)> {
    pointer(X::get()?).map(|(place, _)| place)
}

pub fn primary_button_down() -> bool {
    X::get()
        .and_then(pointer)
        .is_some_and(|(_, mask)| mask.contains(KeyButMask::BUTTON1))
}

pub fn modifiers_held() -> bool {
    let modifiers = [
        KeyButMask::CONTROL,
        KeyButMask::SHIFT,
        KeyButMask::MOD1,
        KeyButMask::MOD4,
    ];
    X::get()
        .and_then(pointer)
        .is_some_and(|(_, mask)| modifiers.iter().any(|key| mask.contains(*key)))
}

type Area = (i32, i32, i32, i32);

/// The screen with the pointer, without the panels: left, top, width, height.
pub fn cursor_work_area() -> Option<Area> {
    let x = X::get()?;
    let (point, _) = pointer(x)?;
    let screens: Vec<Area> = x
        .conn
        .randr_get_monitors(x.root, true)
        .ok()?
        .reply()
        .ok()?
        .monitors
        .iter()
        .map(|m| (m.x.into(), m.y.into(), m.width.into(), m.height.into()))
        .collect();
    let screen = *screens
        .iter()
        .find(|area| inside(**area, point))
        .or(screens.first())?;
    let work: Vec<i32> = x
        .numbers(x.root, x.atoms._NET_WORKAREA)
        .iter()
        .map(|value| *value as i32)
        .collect();
    let [left, top, width, height] = work[..] else {
        // Several workspaces, or a desktop that does not tell.
        return Some(match work.get(..4) {
            Some(w) => common(screen, (w[0], w[1], w[2], w[3])),
            None => screen,
        });
    };
    Some(common(screen, (left, top, width, height)))
}

fn inside(area: Area, point: (i32, i32)) -> bool {
    (area.0..area.0 + area.2).contains(&point.0) && (area.1..area.1 + area.3).contains(&point.1)
}

fn common(screen: Area, work: Area) -> Area {
    let (left, top) = (screen.0.max(work.0), screen.1.max(work.1));
    let right = (screen.0 + screen.2).min(work.0 + work.2);
    let bottom = (screen.1 + screen.3).min(work.1 + work.3);
    if right <= left || bottom <= top {
        return screen;
    }
    (left, top, right - left, bottom - top)
}

/// True when another app in front covers the screen of `area` (games, video, F11).
pub fn foreground_is_fullscreen(area: Option<Area>) -> bool {
    let Some(x) = X::get() else { return false };
    let window = x.active();
    if window == 0
        || !x
            .numbers(window, x.atoms._NET_WM_STATE)
            .contains(&x.atoms._NET_WM_STATE_FULLSCREEN)
        || x.pid(window) == Some(std::process::id())
    {
        return false;
    }
    let Some(area) = area else { return true };
    let place = || {
        let size = x.conn.get_geometry(window).ok()?.reply().ok()?;
        let corner = x.conn.translate_coordinates(window, x.root, 0, 0);
        let corner = corner.ok()?.reply().ok()?;
        Some((
            corner.dst_x.into(),
            corner.dst_y.into(),
            size.width.into(),
            size.height.into(),
        ))
    };
    let middle = (area.0 + area.2 / 2, area.1 + area.3 / 2);
    place().is_some_and(|window| inside(window, middle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_are_left_out_on_their_own_screen_only() {
        let left = (0, 0, 1920, 1080);
        let right = (1920, 0, 2560, 1440);
        let work = (0, 32, 4480, 1408);
        assert_eq!(common(left, work), (0, 32, 1920, 1048));
        assert_eq!(common(right, work), (1920, 32, 2560, 1408));
        assert_eq!(common(right, (0, 0, 100, 100)), right);
        assert!(inside(right, (1920, 0)) && !inside(left, (1920, 0)));
    }
}

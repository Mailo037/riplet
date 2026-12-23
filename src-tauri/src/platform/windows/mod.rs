use super::keys::{self, Key};
pub use super::keys::{set_recording, set_shortcut};
use super::Action;
use crate::downloader::ModelSpec;
use crate::whisper::EnginePackage;
use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{atomic::AtomicBool, mpsc::Sender, OnceLock};
use std::thread;
use std::time::Duration;

mod audio;
mod desktop;
mod process;
pub mod secrets;
pub use audio::DuckGuard;
pub use desktop::{pick_audio, process_name, set_autostart, set_dialog_language, system_language};
pub use process::{spawn, ProcessTree};

/// Built by `.github/workflows/afrikaans.yml` with graphics card support.
pub const WHISPER: Option<EnginePackage> = Some(EnginePackage {
    version: "1.9.2-riplet1",
    binary: "whisper-cli.exe",
    archive: Some(ModelSpec {
        name: "whisper-vulkan-x64.zip",
        url: "https://github.com/Mailo037/riplet/releases/download/afrikaans-1/whisper-vulkan-x64.zip",
        size: 19_610_648,
        sha256: "c69886f3b6d393e3d173ecec91a5b30e571506444cb24ad29a8a5735482713df",
    }),
});

/// The folder for the data of all apps.
pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// Runs before the first window opens.
pub fn prepare_app() {}

/// The checked download of both engines, with a graphics card if it fits.
pub fn install_engines(cpu_only: bool, cancelled: &AtomicBool) -> Result<(), String> {
    let file = tempfile::Builder::new()
        .suffix(".ps1")
        .tempfile()
        .map_err(|e| e.to_string())?
        .into_temp_path();
    std::fs::write(
        &file,
        include_str!("../../../../scripts/setup-runtimes.ps1"),
    )
    .map_err(|e| e.to_string())?;
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&file)
        .args(["-Backend", if cpu_only { "cpu" } else { "auto" }]);
    crate::inference::execute(&mut command, cancelled).map(|_| ())
}

/// Called once for every new window.
pub fn prepare_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let _ = window.with_webview(disable_browser_shortcuts);
    let handle = window.hwnd()?.0 as isize;
    set_theme_icon(handle, window.theme()? == tauri::Theme::Dark);
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::ThemeChanged(theme) = event {
            set_theme_icon(handle, *theme == tauri::Theme::Dark);
        }
    });
    Ok(())
}

/// Only this part of the window takes clicks, in real pixels: left, top, right, bottom.
pub fn set_click_area(window: &tauri::WebviewWindow, area: (i32, i32, i32, i32)) {
    if let Some(handle) = window_handle(window) {
        set_window_area(handle, area.0, area.1, area.2, area.3);
    }
}

/// Limits a window to one rectangle of what it draws. Clicks outside it reach the window behind.
fn set_window_area(window: isize, left: i32, top: i32, right: i32, bottom: i32) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, DeleteObject, SetWindowRgn,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    unsafe {
        // Windows counts from the outer frame, which is a bit bigger than what is drawn.
        let mut frame: RECT = std::mem::zeroed();
        let mut inner = POINT { x: 0, y: 0 };
        GetWindowRect(window as HWND, &mut frame);
        ClientToScreen(window as HWND, &mut inner);
        let (x, y) = (inner.x - frame.left, inner.y - frame.top);
        // Keep the transparent overlay clipped to the pill shape. A plain rectangle
        // becomes visible while the pill changes size because Windows clips the
        // whole transparent window to this region.
        let corner = ((bottom - top).clamp(1, 44)) * 2;
        let area = CreateRoundRectRgn(
            left + x,
            top + y,
            right + x,
            bottom + y,
            corner,
            corner,
        );
        // Windows owns the area once it is set.
        if SetWindowRgn(window as HWND, area, 1) == 0 {
            DeleteObject(area);
        }
    }
}

fn set_platform_webview_suspended(webview: tauri::webview::PlatformWebview, suspended: bool) {
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        use windows_core::Interface;
        let Ok(core) =
            core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3>()
        else {
            return;
        };
        if suspended {
            let handler = webview2_com::TrySuspendCompletedHandler::create(Box::new(
                |result, _suspended| result,
            ));
            let _ = core.TrySuspend(&handler);
        } else {
            let _ = core.Resume();
        }
    }
}

/// Riplet is an app surface, so WebView2 must not expose browser commands
/// such as reload, find, zoom or developer tools through native shortcuts.
fn disable_browser_shortcuts(webview: tauri::webview::PlatformWebview) {
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let Ok(settings) = core.Settings() else {
            return;
        };
        let _ = settings.SetAreDefaultContextMenusEnabled(false);
        let _ = settings.SetAreDevToolsEnabled(false);
        use windows_core::Interface;
        if let Ok(settings3) = settings
            .cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3>()
        {
            let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(false);
        }
    }
}

/// Ask WebView2 to release renderer resources while a window is hidden.
/// Resuming keeps the existing page and event listeners intact.
pub fn set_webview_suspended(window: &tauri::WebviewWindow, suspended: bool) {
    let _ =
        window.with_webview(move |webview| set_platform_webview_suspended(webview, suspended));
}

pub fn set_window_webview_suspended(window: &tauri::Window, suspended: bool) {
    for webview in window.webviews() {
        let _ = webview
            .with_webview(move |webview| set_platform_webview_suspended(webview, suspended));
    }
}

/// Shows the window and taskbar icon that fits light or dark mode.
fn set_theme_icon(window: isize, dark: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, SendMessageW, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
        WM_SETICON,
    };
    // Made once and kept, because the window keeps using them.
    static ICONS: OnceLock<[isize; 4]> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        let load = |png: &[u8], size: i32| unsafe {
            CreateIconFromResourceEx(
                png.as_ptr(),
                png.len() as u32,
                1,
                0x0003_0000,
                size,
                size,
                LR_DEFAULTCOLOR,
            ) as isize
        };
        [
            load(include_bytes!("../../../icons/light-32.png"), 32),
            load(include_bytes!("../../../icons/light-64.png"), 64),
            load(include_bytes!("../../../icons/dark-32.png"), 32),
            load(include_bytes!("../../../icons/dark-64.png"), 64),
        ]
    });
    let first = if dark { 2 } else { 0 };
    for (kind, icon) in [(ICON_SMALL, icons[first]), (ICON_BIG, icons[first + 1])] {
        if icon != 0 {
            unsafe { SendMessageW(window as HWND, WM_SETICON, kind as usize, icon) };
        }
    }
}

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IsWindow,
    KillTimer, SetForegroundWindow, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

fn key(code: u32) -> Key {
    match code as u16 {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Key::Ctrl,
        VK_LWIN | VK_RWIN => Key::Win,
        VK_MENU | VK_LMENU | VK_RMENU => Key::Alt,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Key::Shift,
        VK_SPACE => Key::Space,
        VK_ESCAPE => Key::Escape,
        0x56 => Key::V,
        0x54 => Key::T,
        0x45 => Key::E,
        _ => Key::Other,
    }
}

/// Low-level hooks can miss a key-up, so ask Windows what is really held.
fn physically_down(key: Key) -> bool {
    let codes: &[u16] = match key {
        Key::Ctrl => &[VK_LCONTROL, VK_RCONTROL],
        Key::Win => &[VK_LWIN, VK_RWIN],
        Key::Alt => &[VK_LMENU, VK_RMENU],
        Key::Shift => &[VK_LSHIFT, VK_RSHIFT],
        Key::Space => &[VK_SPACE],
        _ => &[],
    };
    codes
        .iter()
        .any(|code| unsafe { GetAsyncKeyState(*code as i32) } < 0)
}

thread_local! {
    /// Runs on the message loop of the hook, in order with key-up.
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let down = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
        let up = wparam as u32 == WM_KEYUP || wparam as u32 == WM_SYSKEYUP;
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        if (down || up) && event.flags & LLKHF_INJECTED == 0 {
            let reply = keys::handle(key(event.vkCode), down, physically_down);
            let timer = TIMER.get();
            if reply.waiting && timer == 0 {
                TIMER.set(SetTimer(
                    std::ptr::null_mut(),
                    0,
                    keys::HOLD.as_millis() as u32,
                    None,
                ));
            } else if !reply.waiting && timer != 0 {
                KillTimer(std::ptr::null_mut(), timer);
                TIMER.set(0);
            }
            if reply.swallow {
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

pub fn start_hook(sender: Sender<Action>) -> Result<(), String> {
    keys::listen(sender)?;
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    thread::spawn(move || unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), std::ptr::null_mut(), 0);
        let _ = ready_tx.send(!hook.is_null());
        if hook.is_null() {
            return;
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            let timer = TIMER.get();
            if message.message == WM_TIMER && timer != 0 && message.wParam == timer {
                KillTimer(std::ptr::null_mut(), timer);
                TIMER.set(0);
                keys::hold_elapsed();
            }
        }
        UnhookWindowsHookEx(hook);
    });
    if ready_rx.recv().map_err(|e| e.to_string())? {
        Ok(())
    } else {
        Err("Could not register the global keyboard listener.".into())
    }
}

pub fn insertion_target(target: isize) -> isize {
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(target as HWND, &mut process);
    }
    if process == std::process::id() {
        0
    } else {
        target
    }
}

pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

/// True when another app's window in front covers its whole monitor (games, video, F11).
pub fn foreground_is_fullscreen(area: Option<(i32, i32, i32, i32)>) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowRect};
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, &mut process);
        if process == std::process::id() {
            return false;
        }
        // The desktop and taskbar span the monitor without being an app in fullscreen.
        let mut class = [0u16; 64];
        let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(window, &mut rect) == 0 {
            return false;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            &mut info,
        ) == 0
        {
            return false;
        }
        let work = info.rcWork;
        if area.is_some_and(|(x, y, _, _)| (x, y) != (work.left, work.top)) {
            return false;
        }
        let monitor = info.rcMonitor;
        rect.left <= monitor.left
            && rect.top <= monitor.top
            && rect.right >= monitor.right
            && rect.bottom >= monitor.bottom
    }
}

pub fn window_handle(window: &tauri::WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|handle| handle.0 as isize)
}

pub fn cursor_position() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

/// The button that clicks, also when Windows has the mouse buttons swapped.
pub fn primary_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(button as i32) < 0
    }
}

pub fn move_window(window: isize, x: i32, y: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };
    unsafe {
        SetWindowPos(
            window as HWND,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

pub fn cursor_work_area() -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut point = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let area = info.rcWork;
        Some((
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
        ))
    }
}

fn unicode_event(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_event(key: u16, up: bool) -> INPUT {
    let mut event = unicode_event(0, up);
    event.Anonymous.ki.wVk = key;
    event.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
    event
}

/// Line breaks go out as Shift+Enter, because Enter alone sends the message in a chat.
fn text_events(text: &str) -> Vec<INPUT> {
    let mut events = Vec::new();
    let mut units = text.encode_utf16().peekable();
    while let Some(unit) = units.next() {
        let key = match unit {
            13 => {
                if units.peek() == Some(&10) {
                    units.next();
                }
                Some(VK_RETURN)
            }
            10 => Some(VK_RETURN),
            9 => Some(VK_TAB),
            _ => None,
        };
        if key == Some(VK_RETURN) {
            events.push(key_event(VK_SHIFT, false));
        }
        for up in [false, true] {
            events.push(match key {
                Some(key) => key_event(key, up),
                None => unicode_event(unit, up),
            });
        }
        if key == Some(VK_RETURN) {
            events.push(key_event(VK_SHIFT, true));
        }
    }
    events
}

fn modifiers_held() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(*key as i32) } < 0)
}

fn focus_target(target: isize) -> Result<(), String> {
    if target == 0 || unsafe { IsWindow(target as HWND) } == 0 {
        return Err(
            "The original window is no longer available. Copy the text instead.".into(),
        );
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while modifiers_held() {
        if std::time::Instant::now() >= deadline {
            return Err("Release the modifier keys and copy your text from History.".into());
        }
        thread::sleep(std::time::Duration::from_millis(20));
    }
    unsafe {
        if GetForegroundWindow() != target as HWND && SetForegroundWindow(target as HWND) == 0 {
            return Err("Could not focus the original window. Copy the text instead.".into());
        }
    }
    thread::sleep(std::time::Duration::from_millis(50));
    if unsafe { GetForegroundWindow() } != target as HWND {
        return Err(
            "The original window lost focus. Copy the text from History instead.".into(),
        );
    }
    Ok(())
}

fn key_chord(key: u16) -> Vec<INPUT> {
    let mut events = Vec::with_capacity(4);
    for (vk, up) in [
        (VK_CONTROL, false),
        (key, false),
        (key, true),
        (VK_CONTROL, true),
    ] {
        events.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    events
}

fn send_events(events: &[INPUT]) -> Result<(), String> {
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent == events.len() as u32 {
        Ok(())
    } else {
        Err("The text could not be inserted. Copy it from Riplet instead.".into())
    }
}

fn check_target(target: isize) -> Result<(), String> {
    if target == 0 || foreground_window() != target || modifiers_held() {
        Err("Focus or shortcut keys changed. Copy the text instead.".into())
    } else {
        Ok(())
    }
}

pub fn insert(target: isize, text: &str, method: &str) -> Result<(), String> {
    focus_target(target)?;
    insert_focused(target, text, method)
}

/// Many apps work through typed letters one by one, which makes a long text crawl in.
const TYPED_LENGTH: usize = 40;

/// Typed line breaks could also send a message.
fn better_pasted(text: &str) -> bool {
    text.contains(['\n', '\r']) || text.chars().nth(TYPED_LENGTH).is_some()
}

/// Some terminals use Ctrl+V for something else.
fn takes_ctrl_v(target: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut class = [0u16; 64];
    let length =
        unsafe { GetClassNameW(target as HWND, class.as_mut_ptr(), class.len() as i32) }.max(0);
    let class = String::from_utf16_lossy(&class[..length as usize]);
    !matches!(class.as_str(), "mintty" | "PuTTY" | "KiTTY")
}

fn insert_focused(target: isize, text: &str, method: &str) -> Result<(), String> {
    if method != "direct" {
        return paste(target, text, method == "clipboard_keep");
    }
    if better_pasted(text) && takes_ctrl_v(target) && can_borrow_clipboard(text) {
        return paste(target, text, false);
    }
    let events = text_events(text);
    // Never retry automatically after partial injection.
    check_target(target)?;
    send_events(&events)
}

fn clipboard_revision() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

fn plain_format(format: u32) -> bool {
    use windows_sys::Win32::System::Ole::{CF_LOCALE, CF_OEMTEXT, CF_TEXT, CF_UNICODETEXT};
    [CF_UNICODETEXT, CF_TEXT, CF_OEMTEXT, CF_LOCALE]
        .into_iter()
        .any(|id| id as u32 == format)
}

fn previous_text(clipboard: &mut arboard::Clipboard) -> Result<(u32, Option<String>), String> {
    use windows_sys::Win32::System::DataExchange::{
        CountClipboardFormats, EnumClipboardFormats,
    };
    // arboard's Windows builders open the clipboard for their lifetime.
    // A text preview of a file, image or rich selection cannot restore the original.
    let reader = clipboard.get();
    let revision = clipboard_revision();
    let count = unsafe { CountClipboardFormats() };
    let mut format = 0;
    for _ in 0..count {
        format = unsafe { EnumClipboardFormats(format) };
        if !plain_format(format) {
            return Err("The clipboard contains more than plain text. Use direct typing to keep it intact.".into());
        }
    }
    match reader.text() {
        Ok(text) => Ok((revision, Some(text))),
        Err(arboard::Error::ContentNotAvailable) if count == 0 => Ok((revision, None)),
        _ => Err("The clipboard is busy. Try again.".into()),
    }
}

/// Whether Riplet can paste this text and put everything back afterwards.
fn can_borrow_clipboard(text: &str) -> bool {
    !text.contains('\0')
        && arboard::Clipboard::new()
            .is_ok_and(|mut clipboard| previous_text(&mut clipboard).is_ok())
}

/// Older text fields only show a line break if it is written the Windows way.
fn windows_lines(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

fn restore_clipboard(
    clipboard: &mut arboard::Clipboard,
    revision: u32,
    previous: Option<&str>,
) -> Result<(), String> {
    // Check the sequence *under* the clipboard lock, including after any wait
    // for the receiving app. A newer copy always belongs to the user.
    for _ in 0..8 {
        let restored = if let Some(text) = previous {
            let writer = clipboard.set();
            if clipboard_revision() != revision {
                return Ok(());
            }
            writer.text(text)
        } else {
            let clear = clipboard.clear_with();
            if clipboard_revision() != revision {
                return Ok(());
            }
            clear.default()
        };
        match restored {
            Ok(()) => return Ok(()),
            Err(arboard::Error::ClipboardOccupied) => thread::sleep(Duration::from_millis(25)),
            Err(_) => break,
        }
    }
    Err("Check the pasted text. The clipboard could not be restored.".into())
}

/// With `keep` the text stays in the clipboard. Otherwise the old content comes back.
fn paste(target: isize, text: &str, keep: bool) -> Result<(), String> {
    use arboard::SetExtWindows;
    let text = windows_lines(text);
    if text.contains('\0') {
        return Err("The text contains a character the clipboard cannot store.".into());
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let (before, previous) = if keep {
        (clipboard_revision(), None)
    } else {
        previous_text(&mut clipboard)?
    };
    let writer = clipboard.set();
    check_target(target)?;
    if clipboard_revision() != before {
        return Err("The clipboard changed. Copy the text instead.".into());
    }
    let writer = if keep {
        writer
    } else {
        writer.exclude_from_monitoring()
    };
    let written = writer.text(text.as_str());
    let revision = clipboard_revision();
    // The writer releases its lock before returning. Confirm that the
    // revision observed above still refers to our temporary content.
    let mut current = clipboard.get_text();
    for _ in 0..8 {
        if !matches!(current, Err(arboard::Error::ClipboardOccupied))
            || clipboard_revision() != revision
        {
            break;
        }
        thread::sleep(Duration::from_millis(25));
        current = clipboard.get_text();
    }
    if clipboard_revision() != revision || current.as_deref().ok() != Some(text.as_str()) {
        return Err("The clipboard changed or is busy. Copy the text instead.".into());
    }
    let result = written
        .map_err(|e| e.to_string())
        .and_then(|_| check_target(target))
        .and_then(|_| send_events(&key_chord(0x56)));
    if keep {
        return result;
    }
    if result.is_ok() {
        // The app reads the clipboard when it gets to it. Too early, and it pastes the old content.
        thread::sleep(Duration::from_millis(350));
    }
    restore_clipboard(&mut clipboard, revision, previous.as_deref())?;
    result
}

// Ctrl+C can copy an entire line with no selection in some editors.
// Ask only for a single explicit range. Never read a clipboard fallback.
fn read_selection(target: isize) -> ::windows::core::Result<Option<String>> {
    use ::windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
        },
    };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(target as HWND, &mut pid);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let element = automation.GetFocusedElement()?;
        if pid == 0
            || pid == std::process::id()
            || element.CurrentProcessId()? as u32 != pid
            || element.CurrentIsPassword()?.as_bool()
            || foreground_window() != target
        {
            return Ok(None);
        }
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        if ranges.Length()? != 1 {
            return Ok(None);
        }
        // One extra UTF-16 unit past the maximum 4,000 Unicode characters.
        let text = ranges.GetElement(0)?.GetText(8001)?;
        if !automation
            .CompareElements(&element, &automation.GetFocusedElement()?)?
            .as_bool()
        {
            return Ok(None);
        }
        Ok(String::from_utf16(&text).ok())
    }
}

pub fn selected_text(target: isize) -> Result<String, String> {
    focus_target(target)?;
    let _com = audio::ComScope::new()?;
    let text = read_selection(target).ok().flatten().ok_or(
        "This app does not expose a single text selection. Select text in a supported app.",
    )?;
    check_target(target)?;
    if text.trim().is_empty() || text.chars().count() > 4000 {
        return Err("Select between 1 and 4,000 characters.".into());
    }
    Ok(text)
}

fn validate_edit(original: &str, selected: &str, replacement: &str) -> Result<(), String> {
    if selected != original || original.trim().is_empty() {
        return Err(
            "The selection changed. Nothing was replaced. Copy the result instead.".into(),
        );
    }
    if replacement.trim().is_empty() {
        return Err("The edit is empty. Nothing was replaced.".into());
    }
    Ok(())
}

pub fn replace_selection(
    target: isize,
    original: &str,
    replacement: &str,
    method: &str,
) -> Result<(), String> {
    let selected = selected_text(target)?;
    validate_edit(original, &selected, replacement)?;
    insert_focused(target, replacement, method)
}

pub fn copy(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_acceptance_requires_the_exact_nonempty_selection() {
        assert!(validate_edit("a\nb", "a\nb", "shorter").is_ok());
        assert!(validate_edit("a\nb", "a b", "shorter").is_err());
        assert!(validate_edit("", "", "addition").is_err());
        assert!(validate_edit("a", "a", "  ").is_err());
    }

    #[test]
    fn refuse_to_overwrite_non_text_clipboard_formats() {
        use windows_sys::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
        assert!(plain_format(CF_UNICODETEXT.into()));
        assert!(!plain_format(CF_DIB.into()));
        assert!(!plain_format(CF_HDROP.into()));
        assert!(!plain_format(0xc000)); // registered format, e.g. HTML
    }

    #[test]
    fn text_insertion_encodes_unicode_and_line_breaks() {
        let events = text_events("ä\r\n\t😀");
        assert_eq!(events.len(), 12);
        unsafe {
            assert_eq!(events[0].Anonymous.ki.wScan, 'ä' as u16);
            // Shift is down before Enter and up again after it.
            for (event, key, flags) in [
                (2, VK_SHIFT, 0),
                (3, VK_RETURN, 0),
                (4, VK_RETURN, KEYEVENTF_KEYUP),
                (5, VK_SHIFT, KEYEVENTF_KEYUP),
            ] {
                assert_eq!(events[event].Anonymous.ki.wVk, key);
                assert_eq!(events[event].Anonymous.ki.dwFlags, flags);
            }
            assert_eq!(events[6].Anonymous.ki.wVk, VK_TAB);
            assert_eq!(events[8].Anonymous.ki.wScan, 0xD83D);
            assert_eq!(events[10].Anonymous.ki.wScan, 0xDE00);
        }
    }

    #[test]
    fn only_short_single_lines_are_typed() {
        assert!(!better_pasted("Das passt so."));
        assert!(!better_pasted(&"ä".repeat(TYPED_LENGTH)));
        assert!(better_pasted(&"ä".repeat(TYPED_LENGTH + 1)));
        assert!(better_pasted("a\nb"));
    }

    #[test]
    fn pasted_lines_end_the_windows_way() {
        assert_eq!(windows_lines("a\nb\r\nc\rd"), "a\r\nb\r\nc\r\nd");
    }

}

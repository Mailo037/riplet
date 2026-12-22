#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod implementation {
    use super::{audio, desktop};
    pub use audio::DuckGuard;
    pub use desktop::{
        background_launch, install_tray, pick_audio, process_name, set_autostart, single_instance,
        translate_tray, tray_status,
    };
    /// Limits a window to one rectangle of what it draws. Clicks outside it reach the window behind.
    pub fn set_window_area(window: isize, left: i32, top: i32, right: i32, bottom: i32) {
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
    pub fn disable_browser_shortcuts(webview: tauri::webview::PlatformWebview) {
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
    pub fn set_theme_icon(window: isize, dark: bool) {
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
                load(include_bytes!("../icons/light-32.png"), 32),
                load(include_bytes!("../icons/light-64.png"), 64),
                load(include_bytes!("../icons/dark-32.png"), 32),
                load(include_bytes!("../icons/dark-64.png"), 64),
            ]
        });
        let first = if dark { 2 } else { 0 };
        for (kind, icon) in [(ICON_SMALL, icons[first]), (ICON_BIG, icons[first + 1])] {
            if icon != 0 {
                unsafe { SendMessageW(window as HWND, WM_SETICON, kind as usize, icon) };
            }
        }
    }

    use std::sync::{mpsc::Sender, Mutex, OnceLock};
    use std::thread;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
        VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IsWindow,
        SetForegroundWindow, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG,
        WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    #[derive(Debug, Clone, Copy)]
    pub enum Action {
        Toggle(isize),
        Start(isize),
        Stop,
        Cancel,
        PasteLast(isize),
        Translate(isize),
        Edit(isize),
    }
    use std::time::{Duration, Instant};

    const HOLD: Duration = Duration::from_millis(250);
    const DOUBLE_TAP: Duration = Duration::from_millis(400);

    #[derive(Clone, Copy)]
    enum Press {
        Toggle(isize),
        Pending(isize, Instant),
        Holding,
        Consumed,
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
        timer: usize,
        blocked: bool,
        consumed: Option<u32>,
        shortcut: String,
        mode: String,
        translate: bool,
        edit: bool,
    }

    static KEYS: OnceLock<Mutex<Keys>> = OnceLock::new();
    static EVENTS: OnceLock<Sender<Action>> = OnceLock::new();

    fn key(code: u32, generic: u16, left: u16, right: u16) -> bool {
        code == generic as u32 || code == left as u32 || code == right as u32
    }

    fn physically_down(vk: u16) -> bool {
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Low-level hooks can occasionally miss a key-up while Windows is busy
    /// switching desktops, locking the session, or waking from sleep. Clear
    /// stale modifier state before handling the next event so one missed
    /// release cannot disable the shortcut until the app is restarted.
    fn resync_stale_keys(keys: &mut Keys) -> Option<Action> {
        let current = (
            physically_down(VK_LCONTROL) || physically_down(VK_RCONTROL),
            physically_down(VK_LWIN) || physically_down(VK_RWIN),
            physically_down(VK_LMENU) || physically_down(VK_RMENU),
            physically_down(VK_LSHIFT) || physically_down(VK_RSHIFT),
            physically_down(VK_SPACE),
        );
        let win_relevant = keys.shortcut == "Ctrl+Win";
        let alt_relevant = keys.shortcut == "Ctrl+Alt+Space";
        let shift_relevant = keys.shortcut == "Ctrl+Shift+Space";
        let mut changed = false;
        let mut relevant_released = false;
        for (held, down, relevant) in [
            (&mut keys.ctrl, current.0, true),
            (&mut keys.win, current.1, win_relevant),
            (&mut keys.alt, current.2, alt_relevant),
            (&mut keys.shift, current.3, shift_relevant),
            (&mut keys.space, current.4, !win_relevant),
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

    fn advance(keys: &mut Keys, code: u32, down: bool) -> Option<Action> {
        let ctrl = key(code, VK_CONTROL, VK_LCONTROL, VK_RCONTROL);
        let win = code == VK_LWIN as u32 || code == VK_RWIN as u32;
        let alt = key(code, VK_MENU, VK_LMENU, VK_RMENU);
        let shift = key(code, VK_SHIFT, VK_LSHIFT, VK_RSHIFT);
        let space = code == VK_SPACE as u32;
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
        if code == VK_ESCAPE as u32 && down {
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
                0x56 => Some(Action::PasteLast(foreground_window())), // V
                0x54 if keys.translate => Some(Action::Translate(foreground_window())), // T
                0x45 if keys.edit => Some(Action::Edit(foreground_window())), // E
                _ => None,
            };
            if action.is_some() {
                keys.consumed = Some(code);
                return action;
            }
        }

        let modifiers_only = keys.shortcut == "Ctrl+Win";
        if modifiers_only && down && !ctrl && !win && (keys.ctrl || keys.win) {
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
            (ctrl || win) && keys.ctrl && keys.win && !keys.alt && !keys.shift && !keys.blocked
        } else {
            new_space
                && keys.ctrl
                && !keys.win
                && ((keys.shortcut == "Ctrl+Alt+Space" && keys.alt && !keys.shift)
                    || (keys.shortcut == "Ctrl+Shift+Space" && keys.shift && !keys.alt))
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

    unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let down = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
            let up = wparam as u32 == WM_KEYUP || wparam as u32 == WM_SYSKEYUP;
            if down || up {
                let event = &*(lparam as *const KBDLLHOOKSTRUCT);
                if event.flags & windows_sys::Win32::UI::WindowsAndMessaging::LLKHF_INJECTED == 0 {
                    if let Some(lock) = KEYS.get() {
                        if let Ok(mut keys) = lock.lock() {
                            if let Some(action) = resync_stale_keys(&mut keys) {
                                if let Some(sender) = EVENTS.get() {
                                    let _ = sender.send(action);
                                }
                            }
                            if let Some(action) = advance(&mut keys, event.vkCode, down) {
                                if let Some(sender) = EVENTS.get() {
                                    let _ = sender.send(action);
                                }
                            }
                            // The timer runs on this hook's message loop, in order with key-up.
                            use windows_sys::Win32::UI::WindowsAndMessaging::{
                                KillTimer, SetTimer,
                            };
                            let pending = matches!(keys.pressed, Some(Press::Pending(..)));
                            if pending && keys.timer == 0 {
                                keys.timer = SetTimer(
                                    std::ptr::null_mut(),
                                    0,
                                    HOLD.as_millis() as u32,
                                    None,
                                );
                            } else if !pending && keys.timer != 0 {
                                KillTimer(std::ptr::null_mut(), keys.timer);
                                keys.timer = 0;
                            }
                            if keys.consumed == Some(event.vkCode) {
                                if up {
                                    keys.consumed = None;
                                }
                                return 1;
                            }
                        }
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn set_shortcut(
        shortcut: &str,
        mode: &str,
        translate: bool,
        edit: bool,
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
        Ok(())
    }

    pub fn start_hook(sender: Sender<Action>) -> Result<(), String> {
        EVENTS
            .set(sender)
            .map_err(|_| "Keyboard listener is already running".to_owned())?;
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        thread::spawn(move || unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), std::ptr::null_mut(), 0);
            let _ = ready_tx.send(!hook.is_null());
            if hook.is_null() {
                return;
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, WM_TIMER};
                if message.message == WM_TIMER {
                    if let Some(mut keys) = KEYS.get().and_then(|lock| lock.lock().ok()) {
                        if keys.timer != 0 && message.wParam == keys.timer {
                            KillTimer(std::ptr::null_mut(), keys.timer);
                            keys.timer = 0;
                            if let Some(action) = begin_hold(&mut keys) {
                                let _ = EVENTS.get().unwrap().send(action);
                            }
                        }
                    }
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
            for up in [false, true] {
                let mut event = unicode_event(unit, up);
                if let Some(key) = key {
                    event.Anonymous.ki.wVk = key;
                    event.Anonymous.ki.wScan = 0;
                    event.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
                }
                events.push(event);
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
            Err("Windows could not insert the text. Copy it from Riplet instead.".into())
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

    fn insert_focused(target: isize, text: &str, method: &str) -> Result<(), String> {
        if method == "clipboard" {
            return paste(target, text);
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
        Err("Check the pasted text. Windows could not restore the clipboard.".into())
    }

    fn paste(target: isize, text: &str) -> Result<(), String> {
        use arboard::SetExtWindows;
        if text.contains('\0') {
            return Err("The text contains a character the clipboard cannot store.".into());
        }
        let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        let (before, previous) = previous_text(&mut clipboard)?;
        let writer = clipboard.set();
        check_target(target)?;
        if clipboard_revision() != before {
            return Err("The clipboard changed. Copy the text instead.".into());
        }
        let written = writer.exclude_from_monitoring().text(text);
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
        if clipboard_revision() != revision || current.as_deref().ok() != Some(text) {
            return Err("The clipboard changed or is busy. Copy the text instead.".into());
        }
        let result = written
            .map_err(|e| e.to_string())
            .and_then(|_| check_target(target))
            .and_then(|_| send_events(&key_chord(0x56)));
        if result.is_ok() {
            thread::sleep(Duration::from_millis(180));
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
        fn extra_shortcuts_require_all_modifiers_and_respect_opt_in() {
            for key in [b'V', b'T', b'E'] {
                let mut keys = Keys::default();
                for modifier in [VK_LCONTROL, VK_LMENU, VK_LSHIFT] {
                    assert!(advance(&mut keys, key.into(), true).is_none());
                    advance(&mut keys, modifier.into(), true);
                }
                if key != b'V' {
                    assert!(advance(&mut keys, key.into(), true).is_none());
                    keys.translate = true;
                    keys.edit = true;
                }
                let event = advance(&mut keys, key.into(), true);
                assert!(matches!(
                    (key, event),
                    (b'V', Some(Action::PasteLast(_)))
                        | (b'T', Some(Action::Translate(_)))
                        | (b'E', Some(Action::Edit(_)))
                ));
                assert!(advance(&mut keys, key.into(), true).is_none());
            }
        }

        #[test]
        fn hybrid_double_tap_latches_hold_stops_and_escape_cancels() {
            for (modifier, shortcut) in [
                (VK_LMENU, "Ctrl+Alt+Space"),
                (VK_LSHIFT, "Ctrl+Shift+Space"),
            ] {
                let mut keys = Keys {
                    mode: "hybrid".into(),
                    shortcut: shortcut.into(),
                    ..Keys::default()
                };
                advance(&mut keys, VK_LCONTROL.into(), true);
                advance(&mut keys, modifier.into(), true);
                let space = VK_SPACE.into();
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
                    advance(&mut keys, modifier.into(), false),
                    Some(Action::Stop)
                ));
                assert!(advance(&mut keys, space, false).is_none());
                advance(&mut keys, modifier.into(), true);
                advance(&mut keys, space, true);
                assert!(matches!(
                    advance(&mut keys, VK_ESCAPE.into(), true),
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
            let ctrl = VK_LCONTROL.into();
            let win = VK_LWIN.into();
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
            assert!(advance(&mut keys, VK_LCONTROL as u32, true).is_none());
            assert!(advance(&mut keys, VK_LWIN as u32, true).is_none());
            assert!(matches!(
                advance(&mut keys, VK_LWIN as u32, false),
                Some(Action::Toggle(_))
            ));
            assert!(advance(&mut keys, VK_LCONTROL as u32, false).is_none());
            advance(&mut keys, VK_LCONTROL as u32, true);
            advance(&mut keys, VK_LWIN as u32, true);
            advance(&mut keys, b'E' as u32, true);
            assert!(advance(&mut keys, VK_LWIN as u32, false).is_none());
            assert!(matches!(
                advance(&mut keys, VK_ESCAPE as u32, true),
                Some(Action::Cancel)
            ));
        }
        #[test]
        fn text_insertion_encodes_unicode_and_line_breaks() {
            let events = text_events("ä\r\n\t😀");
            assert_eq!(events.len(), 10);
            unsafe {
                assert_eq!(events[0].Anonymous.ki.wScan, 'ä' as u16);
                assert_eq!(events[2].Anonymous.ki.wVk, VK_RETURN);
                assert_eq!(events[4].Anonymous.ki.wVk, VK_TAB);
                assert_eq!(events[6].Anonymous.ki.wScan, 0xD83D);
                assert_eq!(events[8].Anonymous.ki.wScan, 0xDE00);
            }
        }

        #[test]
        fn hold_mode_waits_for_both_ctrl_win_keys() {
            let mut keys = Keys {
                shortcut: "Ctrl+Win".into(),
                mode: "hold".into(),
                ..Keys::default()
            };
            assert!(advance(&mut keys, VK_LCONTROL as u32, true).is_none());
            assert!(matches!(
                advance(&mut keys, VK_LWIN as u32, true),
                Some(Action::Start(_))
            ));
            assert!(advance(&mut keys, VK_LCONTROL as u32, false).is_none());
            assert!(matches!(
                advance(&mut keys, VK_LWIN as u32, false),
                Some(Action::Stop)
            ));
        }
    }
}

#[cfg(windows)]
pub use implementation::*;

#[cfg(not(windows))]
mod implementation {
    use std::sync::mpsc::Sender;
    #[derive(Clone, Copy)]
    pub enum Action {
        Toggle(isize),
        Start(isize),
        Stop,
        Cancel,
        PasteLast(isize),
        Translate(isize),
        Edit(isize),
    }
    pub fn start_hook(_: Sender<Action>) -> Result<(), String> {
        Err("Global dictation is supported on Windows only.".into())
    }
    pub fn set_shortcut(_: &str, _: &str, _: bool, _: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn insertion_target(target: isize) -> isize {
        target
    }
    pub fn set_recording(_: bool) {}
    pub fn foreground_window() -> isize {
        0
    }
    pub fn foreground_is_fullscreen(_: Option<(i32, i32, i32, i32)>) -> bool {
        false
    }
    pub fn cursor_work_area() -> Option<(i32, i32, i32, i32)> {
        None
    }
    pub fn window_handle(_: &tauri::WebviewWindow) -> Option<isize> {
        None
    }
    pub fn cursor_position() -> Option<(i32, i32)> {
        None
    }
    pub fn primary_button_down() -> bool {
        false
    }
    pub fn move_window(_: isize, _: i32, _: i32) {}
    pub fn insert(_: isize, _: &str, _: &str) -> Result<(), String> {
        Err("Text insertion is supported on Windows only.".into())
    }
    pub fn selected_text(_: isize) -> Result<String, String> {
        Err("Selected text is supported on Windows only.".into())
    }
    pub fn replace_selection(_: isize, _: &str, _: &str, _: &str) -> Result<(), String> {
        Err("Selected text is supported on Windows only.".into())
    }
    pub fn process_name(_: isize) -> Option<String> {
        None
    }
    pub fn pick_audio() -> Result<Option<std::path::PathBuf>, String> {
        Err("The file picker is supported on Windows only.".into())
    }
    pub fn copy(_: &str) -> Result<(), String> {
        Err("Clipboard access is supported on Windows only.".into())
    }
    pub fn set_autostart(_: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn background_launch() -> bool {
        false
    }
    pub fn install_tray(_: &tauri::AppHandle) -> tauri::Result<()> {
        Ok(())
    }
    pub fn tray_status(_: &tauri::AppHandle, _: &str) {}
    pub fn translate_tray(_: &tauri::AppHandle) {}
    pub fn set_webview_suspended(_: &tauri::WebviewWindow, _: bool) {}
    pub fn set_window_webview_suspended(_: &tauri::Window, _: bool) {}
    pub fn single_instance() -> tauri::plugin::TauriPlugin<tauri::Wry> {
        tauri_plugin_single_instance::init(|_, _, _| {})
    }
    pub struct DuckGuard;
    impl DuckGuard {
        pub fn start() -> Result<Self, String> {
            Ok(Self)
        }
    }
}
#[cfg(not(windows))]
pub use implementation::*;

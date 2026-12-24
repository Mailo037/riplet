//! The connection to the X server, what it knows about windows, and the global shortcut.
use super::super::keys::{self, Key};
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::res::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, GrabMode, Keycode, Keysym, ModMask, Window,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WORKAREA,
    }
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
}

/// Riplet's own key presses must not count as a shortcut.
pub static TYPING: AtomicBool = AtomicBool::new(false);

impl X {
    fn open() -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(Self { conn, root, atoms })
    }

    /// One connection for all questions. `None` without an X server.
    pub fn get() -> Option<&'static Self> {
        static SHARED: OnceLock<Option<X>> = OnceLock::new();
        SHARED.get_or_init(Self::open).as_ref()
    }

    pub fn numbers(&self, window: Window, property: u32) -> Vec<u32> {
        self.conn
            .get_property(false, window, property, AtomEnum::ANY, 0, 64)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| Some(reply.value32()?.collect()))
            .unwrap_or_default()
    }

    pub fn active(&self) -> Window {
        self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW)
            .first()
            .copied()
            .unwrap_or(0)
    }

    pub fn pid(&self, window: Window) -> Option<u32> {
        let spec = res::ClientIdSpec {
            client: window,
            mask: res::ClientIdMask::LOCAL_CLIENT_PID,
        };
        self.conn
            .res_query_client_ids(&[spec])
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.ids.first()?.value.first().copied())
            .or_else(|| self.numbers(window, self.atoms._NET_WM_PID).first().copied())
    }

    /// Every keycode with its keysyms, `per` of them each.
    pub fn keyboard(&self) -> Option<Keyboard> {
        let setup = self.conn.setup();
        let first = setup.min_keycode;
        let reply = self
            .conn
            .get_keyboard_mapping(first, setup.max_keycode - first + 1)
            .ok()?
            .reply()
            .ok()?;
        Some(Keyboard {
            first,
            per: reply.keysyms_per_keycode.max(1) as usize,
            symbols: reply.keysyms,
        })
    }
}

pub struct Keyboard {
    first: Keycode,
    pub per: usize,
    symbols: Vec<Keysym>,
}

impl Keyboard {
    pub fn keys(&self) -> impl Iterator<Item = (Keycode, &[Keysym])> {
        self.symbols
            .chunks(self.per)
            .enumerate()
            .map(|(index, symbols)| (self.first + index as Keycode, symbols))
    }

    pub fn find(&self, symbol: Keysym) -> Option<Keycode> {
        self.keys()
            .find(|(_, symbols)| symbols[0] == symbol)
            .map(|(code, _)| code)
    }
}

fn meaning(symbol: Keysym) -> Key {
    match symbol {
        0xffe3 | 0xffe4 => Key::Ctrl,
        0xffeb | 0xffec => Key::Win,
        0xffe9 | 0xffea => Key::Alt,
        0xffe1 | 0xffe2 => Key::Shift,
        0x20 => Key::Space,
        0xff1b => Key::Escape,
        0x76 => Key::V,
        0x74 => Key::T,
        0x65 => Key::E,
        _ => Key::Other,
    }
}

/// Listens on a thread of its own until Riplet ends.
pub fn listen() -> Result<(), String> {
    let failed = || "Could not register the global keyboard listener.".to_owned();
    let x = X::open().ok_or_else(failed)?;
    // From version 2.1 on, keys arrive here even while another app holds the keyboard.
    x.conn
        .xinput_xi_query_version(2, 2)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .ok_or_else(failed)?;
    let mask = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![xinput::XIEventMask::RAW_KEY_PRESS | xinput::XIEventMask::RAW_KEY_RELEASE],
    };
    x.conn
        .xinput_xi_select_events(x.root, &[mask])
        .ok()
        .and_then(|cookie| cookie.check().ok())
        .ok_or_else(failed)?;
    std::thread::spawn(move || {
        if let Err(error) = run(&x) {
            eprintln!("Global shortcut stopped: {error}");
        }
    });
    Ok(())
}

fn run(x: &X) -> Result<(), Box<dyn std::error::Error>> {
    let mut codes = names(x);
    let mut grabbed = None;
    let mut hold: Option<Instant> = None;
    loop {
        // Settings can change the shortcut, and typing can change the keyboard.
        let wanted = keys::wanted();
        if wanted != grabbed {
            grab(x, &codes, wanted.as_ref())?;
            grabbed = wanted;
        }
        while let Some(event) = x.conn.poll_for_event()? {
            let (code, down) = match event {
                Event::XinputRawKeyPress(event) => (event.detail, true),
                Event::XinputRawKeyRelease(event) => (event.detail, false),
                Event::MappingNotify(_) => {
                    codes = names(x);
                    continue;
                }
                _ => continue,
            };
            if TYPING.load(Ordering::Acquire) {
                continue;
            }
            let held = x.conn.query_keymap()?.reply()?.keys;
            let is_down = |key: Key| {
                codes.iter().any(|(code, name)| {
                    *name == key && held[usize::from(code / 8)] & (1 << (code % 8)) != 0
                })
            };
            let key = codes.get(&(code as Keycode)).copied().unwrap_or(Key::Other);
            let reply = keys::handle(key, down, is_down);
            hold = match (reply.waiting, hold) {
                (true, None) => Some(Instant::now() + keys::HOLD),
                (true, hold) => hold,
                (false, _) => None,
            };
        }
        let left = hold.map(|end| end.saturating_duration_since(Instant::now()));
        if left == Some(Duration::ZERO) {
            hold = None;
            keys::hold_elapsed();
            continue;
        }
        let wait = left.unwrap_or(Duration::from_millis(500));
        let mut poll = libc::pollfd {
            fd: x.conn.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid entry that outlives the call.
        unsafe { libc::poll(&mut poll, 1, wait.as_millis() as i32 + 1) };
    }
}

fn names(x: &X) -> HashMap<Keycode, Key> {
    let Some(keyboard) = x.keyboard() else {
        return HashMap::new();
    };
    keyboard
        .keys()
        .map(|(code, symbols)| (code, meaning(symbols[0])))
        .filter(|(_, key)| *key != Key::Other)
        .collect()
}

/// Keeps the shortcut away from the app in front. Another program may already have it, which
/// does no harm, because Riplet hears the keys anyway.
fn grab(
    x: &X,
    codes: &HashMap<Keycode, Key>,
    wanted: Option<&keys::Wanted>,
) -> Result<(), Box<dyn std::error::Error>> {
    x.conn.ungrab_key(0u8, x.root, ModMask::ANY)?.ignore_error();
    let Some(wanted) = wanted else {
        return Ok(());
    };
    let all = ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT;
    let list = [
        (
            Key::Space,
            ModMask::CONTROL | ModMask::M1,
            wanted.shortcut == "Ctrl+Alt+Space",
        ),
        (
            Key::Space,
            ModMask::CONTROL | ModMask::SHIFT,
            wanted.shortcut == "Ctrl+Shift+Space",
        ),
        (
            Key::Space,
            all,
            wanted.prompt && wanted.shortcut.ends_with("Space"),
        ),
        (Key::V, all, true),
        (Key::T, all, wanted.translate),
        (Key::E, all, wanted.edit),
    ];
    for (key, modifiers, on) in list {
        for (code, _) in codes.iter().filter(|(_, name)| on && **name == key) {
            // Caps Lock and Num Lock count as modifiers too.
            for lock in [
                ModMask::default(),
                ModMask::LOCK,
                ModMask::M2,
                ModMask::LOCK | ModMask::M2,
            ] {
                x.conn
                    .grab_key(
                        false,
                        x.root,
                        modifiers | lock,
                        *code,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )?
                    .ignore_error();
            }
        }
    }
    x.conn.flush()?;
    Ok(())
}

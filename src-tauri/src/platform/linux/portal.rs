//! Wayland. The desktop asks the person once, then listens for the shortcut and presses the
//! paste keys for Riplet.
use super::super::keys::{self, Key};
use super::desktop::{ensure_menu_entry, APP_ID};
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions};
use ashpd::desktop::{PersistMode, Session};
use async_io::{block_on, Timer};
use futures_lite::{future, StreamExt};
use std::path::PathBuf;
use std::sync::{mpsc, Mutex, Once};
use std::time::{Duration, Instant};

/// Has to run before the first question to a portal.
fn introduce() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        ensure_menu_entry();
        if let Ok(id) = ashpd::AppID::try_from(APP_ID) {
            // Older desktops do not know this call and do not need it.
            let _ = block_on(ashpd::register_host_app(id));
        }
    });
}

/// Returns when the desktop has answered whether it offers shortcuts at all.
pub fn listen() -> Result<(), String> {
    introduce();
    let (ready, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let portal = match block_on(GlobalShortcuts::new()) {
            Ok(portal) if portal.version() > 0 => portal,
            other => {
                let reason = other.err().map(|e| e.to_string()).unwrap_or_default();
                let _ = ready.send(Err(format!("This desktop has no global shortcuts. {reason}")));
                return;
            }
        };
        let _ = ready.send(Ok(()));
        // Another shortcut in Settings needs a new agreement with the desktop.
        while let Some(wanted) = keys::wanted() {
            if let Err(error) = block_on(serve(&portal, &wanted)) {
                eprintln!("Global shortcut: {error}");
                super::set_shortcut_works(false);
                while keys::wanted().as_ref() == Some(&wanted) {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    });
    answer
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| Err("The desktop did not answer.".into()))
}

enum Next {
    Key(String, bool),
    Tick,
    End,
}

/// The keys behind a shortcut. The desktop reports only the whole shortcut.
fn combination(id: &str, shortcut: &str) -> Vec<Key> {
    match (id, shortcut) {
        ("dictate", "Ctrl+Shift+Space") => vec![Key::Ctrl, Key::Shift, Key::Space],
        ("dictate", _) => vec![Key::Ctrl, Key::Alt, Key::Space],
        ("prompt", _) => vec![Key::Ctrl, Key::Alt, Key::Shift, Key::Space],
        ("paste", _) => vec![Key::Ctrl, Key::Alt, Key::Shift, Key::V],
        ("translate", _) => vec![Key::Ctrl, Key::Alt, Key::Shift, Key::T],
        ("edit", _) => vec![Key::Ctrl, Key::Alt, Key::Shift, Key::E],
        _ => vec![],
    }
}

/// Runs until the wanted shortcut changes.
async fn serve(portal: &GlobalShortcuts, wanted: &keys::Wanted) -> ashpd::Result<()> {
    let session = portal.create_session(Default::default()).await?;
    let dictate = if wanted.shortcut == "Ctrl+Shift+Space" {
        "CTRL+SHIFT+space"
    } else {
        "CTRL+ALT+space"
    };
    let mut list = vec![
        NewShortcut::new("dictate", "Dictate").preferred_trigger(dictate),
        NewShortcut::new("paste", "Paste the last dictation")
            .preferred_trigger("CTRL+ALT+SHIFT+v"),
    ];
    if wanted.prompt {
        list.push(
            NewShortcut::new("prompt", "Dictate an AI prompt")
                .preferred_trigger("CTRL+ALT+SHIFT+space"),
        );
    }
    if wanted.translate {
        list.push(NewShortcut::new("translate", "Translate").preferred_trigger("CTRL+ALT+SHIFT+t"));
    }
    if wanted.edit {
        list.push(
            NewShortcut::new("edit", "Edit the selection").preferred_trigger("CTRL+ALT+SHIFT+e"),
        );
    }
    let mut pressed = Box::pin(portal.receive_activated().await?);
    let mut released = Box::pin(portal.receive_deactivated().await?);
    let bound = portal
        .bind_shortcuts(&session, &list, None, Default::default())
        .await?
        .response()?;
    // KDE Plasma 5 agrees, but registers none.
    if !bound.shortcuts().iter().any(|one| one.id() == "dictate") {
        return Err(ashpd::Error::NoResponse);
    }
    super::set_shortcut_works(true);
    let mut hold: Option<Instant> = None;
    loop {
        let wait = hold.map_or(Duration::from_secs(1), |end| {
            end.saturating_duration_since(Instant::now())
        });
        let next = future::or(
            async {
                match pressed.next().await {
                    Some(event) => Next::Key(event.shortcut_id().into(), true),
                    None => Next::End,
                }
            },
            future::or(
                async {
                    match released.next().await {
                        Some(event) => Next::Key(event.shortcut_id().into(), false),
                        None => Next::End,
                    }
                },
                async {
                    Timer::after(wait).await;
                    Next::Tick
                },
            ),
        )
        .await;
        match next {
            Next::Key(id, down) => {
                let mut keys = combination(&id, &wanted.shortcut);
                if !down {
                    keys.reverse();
                }
                let mut waiting = false;
                for key in keys {
                    waiting = keys::handle(key, down, |_| true).waiting;
                }
                hold = waiting.then(|| hold.unwrap_or_else(|| Instant::now() + keys::HOLD));
            }
            Next::Tick => {
                if hold.is_some_and(|end| Instant::now() >= end) {
                    hold = None;
                    keys::hold_elapsed();
                }
                if keys::wanted().as_ref() != Some(wanted) {
                    let _ = session.close().await;
                    return Ok(());
                }
            }
            Next::End => return Err(ashpd::Error::NoResponse),
        }
    }
}

struct Keyboard {
    portal: RemoteDesktop,
    session: Session<RemoteDesktop>,
}

static KEYBOARD: Mutex<Option<Keyboard>> = Mutex::new(None);

/// With this the desktop does not ask again after a restart.
fn token_file() -> Option<PathBuf> {
    crate::model_config::data_directory().map(|data| data.join("keyboard-permission"))
}

async fn keyboard() -> ashpd::Result<Keyboard> {
    let portal = RemoteDesktop::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let known = token_file().and_then(|file| std::fs::read_to_string(file).ok());
    portal
        .select_devices(
            &session,
            SelectDevicesOptions::default()
                .set_devices(Some(DeviceType::Keyboard.into()))
                .set_persist_mode(PersistMode::ExplicitlyRevoked)
                .set_restore_token(known.as_deref()),
        )
        .await?
        .response()?;
    let agreed = portal
        .start(&session, None, Default::default())
        .await?
        .response()?;
    if let (Some(file), Some(token)) = (token_file(), agreed.restore_token()) {
        let _ = std::fs::write(file, token);
    }
    // The question had the focus. Give it back to the app first.
    Timer::after(Duration::from_millis(if known.is_some() { 50 } else { 500 })).await;
    Ok(Keyboard { portal, session })
}

/// Shift+Insert pastes in text fields and in terminals, where Ctrl+V does something else.
pub fn press_paste() -> Result<(), String> {
    // Numbers of the Linux input system, the same on every keyboard.
    const SHIFT: i32 = 42;
    const INSERT: i32 = 110;
    introduce();
    let mut shared = KEYBOARD.lock().map_err(|e| e.to_string())?;
    let result: ashpd::Result<()> = block_on(async {
        if shared.is_none() {
            *shared = Some(keyboard().await?);
        }
        let Some(Keyboard { portal, session }) = shared.as_ref() else {
            return Err(ashpd::Error::NoResponse);
        };
        use KeyState::{Pressed, Released};
        for (key, state) in [
            (SHIFT, Pressed),
            (INSERT, Pressed),
            (INSERT, Released),
            (SHIFT, Released),
        ] {
            portal
                .notify_keyboard_keycode(session, key, state, Default::default())
                .await?;
        }
        Ok(())
    });
    result.map_err(|error| {
        eprintln!("Keyboard portal: {error}");
        // The desktop ends a session, for example when the screen was locked.
        *shared = None;
        "Your desktop did not let Riplet type. Copy the text from History instead.".into()
    })
}

//! Start at login, the file window and the permissions of macOS.
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2::{class, msg_send, MainThreadMarker};
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSWorkspace};
use objc2_foundation::{NSArray, NSLocale, NSString, NSURL};

use super::access;
use crate::platform::{Permission, Permissions};
use crate::words::word;

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

fn launch_agent() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("Could not find your home folder.")?;
    Ok(PathBuf::from(home).join("Library/LaunchAgents/app.riplet.desktop.plist"))
}

fn agent_file(program: &str) -> String {
    let program = program
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>app.riplet.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>--background</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    )
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("Could not change what opens at sign-in: {error}");
    let file = launch_agent()?;
    if !enabled {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        };
    }
    let program = std::env::current_exe().map_err(failed)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    std::fs::write(&file, agent_file(&program.to_string_lossy())).map_err(failed)
}

/// Call from a worker thread: the window runs on the main one.
pub fn pick_audio() -> Result<Option<PathBuf>, String> {
    let title = word("Open audio").to_string();
    Ok(dispatch2::run_on_main(move |main| {
        let panel = NSOpenPanel::openPanel(main);
        panel.setMessage(Some(&NSString::from_str(&title)));
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        let kinds = ["wav", "mp3", "flac", "m4a", "ogg"].map(NSString::from_str);
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&kinds)));
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        Some(PathBuf::from(panel.URL()?.path()?.to_string()))
    }))
}

/// The first language in System Settings that Riplet speaks.
pub fn system_language() -> &'static str {
    const KNOWN: [&str; 10] = ["en", "de", "es", "fr", "it", "ja", "pl", "pt", "ru", "zh"];
    NSLocale::preferredLanguages()
        .iter()
        .find_map(|language| {
            // For example `de-DE`.
            let language = language.to_string();
            KNOWN
                .into_iter()
                .find(|code| language.split('-').next() == Some(code))
        })
        .unwrap_or("en")
}

fn sound() -> objc2::rc::Retained<NSString> {
    // The value of `AVMediaTypeAudio`.
    NSString::from_str("soun")
}

fn microphone() -> Permission {
    // SAFETY: takes a string and returns an NSInteger.
    let status: isize =
        unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: &*sound()] };
    match status {
        3 => Permission::Granted,
        0 => Permission::Open,
        _ => Permission::Denied,
    }
}

/// Without permission macOS records silence. So this asks first and waits for the answer.
pub fn microphone_ready() -> Result<(), String> {
    const REFUSED: &str =
        "Riplet may not use the microphone. Allow it in System Settings → Privacy & Security.";
    match microphone() {
        Permission::Granted => return Ok(()),
        Permission::Denied => return Err(REFUSED.into()),
        Permission::Open => {}
    }
    let (answer, wait) = mpsc::channel();
    let done = RcBlock::new(move |granted: Bool| {
        let _ = answer.send(granted.as_bool());
    });
    // SAFETY: the block takes one BOOL. macOS copies it, so it outlives this call.
    let _: () = unsafe {
        msg_send![class!(AVCaptureDevice), requestAccessForMediaType: &*sound(), completionHandler: &*done]
    };
    // The answer arrives on another thread, but the question needs the main one.
    if MainThreadMarker::new().is_some() {
        return Err("Allow the microphone and try again.".into());
    }
    match wait.recv_timeout(Duration::from_secs(120)) {
        Ok(true) => Ok(()),
        _ => Err(REFUSED.into()),
    }
}

pub fn permissions() -> Permissions {
    Permissions {
        typing: if access::trusted() {
            Permission::Granted
        } else {
            Permission::Open
        },
        microphone: microphone(),
    }
}

fn open_settings(page: &str) {
    let address = format!("x-apple.systempreferences:com.apple.preference.security?{page}");
    if let Some(address) = NSURL::URLWithString(&NSString::from_str(&address)) {
        NSWorkspace::sharedWorkspace().openURL(&address);
    }
}

/// Shows the question of macOS, or the right page of System Settings if it was answered before.
pub fn ask_for(permission: &str) -> Result<(), String> {
    match permission {
        "typing" => {
            if !access::ask_for_trust() {
                open_settings("Privacy_Accessibility");
            }
            Ok(())
        }
        "microphone" => {
            if microphone() == Permission::Denied {
                open_settings("Privacy_Microphone");
                return Ok(());
            }
            microphone_ready()
        }
        _ => Err("Unknown permission.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_file_survives_unusual_folder_names() {
        let file = agent_file("/Users/a&b/<Apps>/Riplet");
        assert!(file.contains("<string>/Users/a&amp;b/&lt;Apps&gt;/Riplet</string>"));
        assert!(file.contains("<string>--background</string>"));
    }
}

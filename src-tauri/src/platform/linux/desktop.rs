//! Sign-in start, file picker and language.
use crate::words::word;
use std::path::{Path, PathBuf};

/// Portals know Riplet by this name, so the menu entry has it too.
pub const APP_ID: &str = "app.riplet.Riplet";

/// The file that starts Riplet. An AppImage runs from a temporary folder, so the image counts.
fn program() -> Result<PathBuf, String> {
    match std::env::var_os("APPIMAGE") {
        Some(image) => Ok(image.into()),
        None => std::env::current_exe().map_err(|e| e.to_string()),
    }
}

fn entry(program: &Path, extra: &str) -> String {
    // Quoted as the desktop entry standard asks for.
    let mut path = String::new();
    for letter in program.to_string_lossy().chars() {
        match letter {
            '"' | '`' | '$' => path.extend(['\\', '\\', letter]),
            '\\' => path.push_str("\\\\\\\\"),
            '%' => path.push_str("%%"),
            _ => path.push(letter),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=Riplet\nComment=Offline voice typing\nExec=\"{path}\"{extra}\nIcon=riplet\nTerminal=false\nCategories=Utility;\nStartupWMClass=riplet\n"
    )
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let failed =
        |error: std::io::Error| format!("Could not change what starts at sign-in: {error}");
    let folder = super::folder("XDG_CONFIG_HOME", ".config")
        .ok_or("Cannot locate the data folder.")?
        .join("autostart");
    let file = folder.join("riplet.desktop");
    if enabled {
        std::fs::create_dir_all(&folder).map_err(failed)?;
        return std::fs::write(file, entry(&program()?, " --background")).map_err(failed);
    }
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    }
}

/// A portal only answers apps with a menu entry. A package brings one, an AppImage does not.
pub fn ensure_menu_entry() {
    let Some(data) = super::data_home() else {
        return;
    };
    let folder = data.join("applications");
    let file = folder.join(format!("{APP_ID}.desktop"));
    let system = Path::new("/usr/share/applications").join(format!("{APP_ID}.desktop"));
    if system.exists() {
        // Left from an AppImage. It would hide the entry of the package.
        let _ = std::fs::remove_file(file);
        return;
    }
    let Ok(program) = program() else {
        return;
    };
    let text = entry(&program, "");
    if std::fs::read_to_string(&file).ok().as_ref() != Some(&text) {
        let icons = data.join("icons/hicolor/128x128/apps");
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::create_dir_all(&icons);
        let _ = std::fs::write(
            icons.join("riplet.png"),
            include_bytes!("../../../icons/128x128.png"),
        );
        let _ = std::fs::write(file, text);
    }
}

pub fn system_language() -> &'static str {
    let setting = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    let code = setting.split(['_', '.', '@', '-']).next().unwrap_or("");
    crate::words::CODES
        .iter()
        .find(|known| **known == code)
        .copied()
        .unwrap_or("en")
}

/// The file picker follows the language of the desktop.
pub fn set_dialog_language(_: &str) {}

pub fn pick_audio() -> Result<Option<PathBuf>, String> {
    use gtk::prelude::*;
    let (sender, receiver) = std::sync::mpsc::channel();
    gtk::glib::MainContext::default().invoke(move || {
        let dialog = gtk::FileChooserNative::new(
            Some(word("Open audio")),
            None::<&gtk::Window>,
            gtk::FileChooserAction::Open,
            None,
            None,
        );
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(word("Audio files")));
        for end in ["wav", "mp3", "flac", "m4a", "ogg"] {
            filter.add_pattern(&format!("*.{end}"));
            filter.add_pattern(&format!("*.{}", end.to_uppercase()));
        }
        dialog.add_filter(filter);
        let chosen = (dialog.run() == gtk::ResponseType::Accept)
            .then(|| dialog.filename())
            .flatten();
        let _ = sender.send(chosen);
    });
    receiver
        .recv()
        .map_err(|_| "The file picker did not open.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_entries_quote_unusual_folders() {
        let text = entry(Path::new("/opt/My $Apps/50%/riplet"), " --background");
        assert!(text.contains("Exec=\"/opt/My \\\\$Apps/50%%/riplet\" --background\n"));
    }
}

use crate::words::word;

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
    };
    let key = windows_sys::w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = windows_sys::w!("Riplet");
    let status = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = std::iter::once(b'"' as u16)
            .chain(exe.as_os_str().encode_wide())
            .chain("\" --background\0".encode_utf16())
            .collect::<Vec<_>>();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) }
    };
    if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(format!(
            "Could not update Windows startup settings: {}",
            std::io::Error::from_raw_os_error(status as i32)
        ))
    }
}

pub fn pick_audio() -> Result<Option<std::path::PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let wide = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let title = wide(&format!("{}\0", word("Open audio")));
    let filter = wide(&format!(
        "{}\0*.wav;*.mp3;*.flac;*.m4a;*.ogg\0\0",
        word("Audio files")
    ));
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | OFN_EXPLORER,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            _ => Err("Windows could not open the file picker.".into()),
        };
    }
    let end = path.iter().position(|v| *v == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..end]).into()))
}

pub fn process_name(target: isize) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    };
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(target as HWND, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
    }
    let exe = String::from_utf16_lossy(&path[..size as usize]);
    Some(
        std::path::Path::new(&exe)
            .file_name()?
            .to_str()?
            .to_lowercase(),
    )
}

/// The language of the person who is signed in.
pub fn system_language() -> &'static str {
    // Riplet sets a language for its own process, so only the one of the user counts here.
    let language = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    match language & 0x3ff {
        0x04 => "zh",
        0x07 => "de",
        0x0a => "es",
        0x0c => "fr",
        0x10 => "it",
        0x11 => "ja",
        0x15 => "pl",
        0x16 => "pt",
        0x19 => "ru",
        _ => "en",
    }
}

/// The file picker belongs to Windows and takes its buttons from here, if Windows has the language.
pub fn set_dialog_language(code: &str) {
    use windows_sys::Win32::Globalization::{SetProcessPreferredUILanguages, MUI_LANGUAGE_NAME};
    // Windows wants a region too.
    let region = match code {
        "de" => "de-DE",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "it" => "it-IT",
        "pl" => "pl-PL",
        "pt" => "pt-BR",
        "ru" => "ru-RU",
        "ja" => "ja-JP",
        "zh" => "zh-CN",
        _ => "en-US",
    };
    // Windows expects a double-null-terminated list.
    let list: Vec<u16> = region.encode_utf16().chain([0, 0]).collect();
    let mut count = 0;
    unsafe { SetProcessPreferredUILanguages(MUI_LANGUAGE_NAME, list.as_ptr(), &mut count) };
}

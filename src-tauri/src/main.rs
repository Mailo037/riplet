#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn prefer_english_ui() {
    use windows_sys::Win32::Globalization::{SetProcessPreferredUILanguages, MUI_LANGUAGE_NAME};

    // Windows expects a double-null-terminated list. This only affects Riplet.
    let languages = windows_sys::core::w!("en-US\0");
    let mut count = 0;
    unsafe {
        SetProcessPreferredUILanguages(MUI_LANGUAGE_NAME, languages, &mut count);
    }

    // Keep WebView2's own controls in English across all three windows.
    let key = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    let mut args = std::env::var_os(key).unwrap_or_default();
    args.push(" --lang=en-US");
    std::env::set_var(key, args);
}

fn main() {
    #[cfg(windows)]
    prefer_english_ui();

    if std::env::args().any(|argument| argument == "--diagnostics") {
        match riplet_lib::diagnostics() {
            Ok(result) => println!("{}", serde_json::to_string_pretty(&result).unwrap()),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    riplet_lib::run();
}

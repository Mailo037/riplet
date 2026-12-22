//! Riplet on macOS.
mod access;
mod clipboard;
mod desktop;
mod insert;
mod keychain;
mod pill;
mod process;
mod sound;

const NO_ACCESS: &str =
    "Riplet may not type yet. Allow it in System Settings → Privacy & Security → Accessibility.";

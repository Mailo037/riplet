//! What works the same on every system except macOS and Android.
use super::{Permission, Permissions};

/// Only Macs and phones ask before an app may type or listen.
pub fn permissions() -> Permissions {
    Permissions {
        typing: Permission::Granted,
        microphone: Permission::Granted,
    }
}
pub fn ask_for(_permission: &str) -> Result<(), String> {
    Ok(())
}
pub fn microphone_ready() -> Result<(), String> {
    Ok(())
}

/// The last changes to a window before it opens.
pub fn adapt_window(_: &mut tauri::utils::config::WindowConfig) {}

/// How many real pixels one point has. Positions on the screen are real pixels here.
pub fn window_scale(window: &tauri::WebviewWindow) -> f64 {
    window.scale_factor().unwrap_or(1.0)
}
/// The same for the screen that holds this point.
pub fn screen_scale(window: &tauri::WebviewWindow, (x, y): (i32, i32)) -> f64 {
    window
        .available_monitors()
        .ok()
        .and_then(|screens| {
            screens.into_iter().find_map(|screen| {
                let (place, size) = (screen.position(), screen.size());
                let inside = (place.x..place.x + size.width as i32).contains(&x)
                    && (place.y..place.y + size.height as i32).contains(&y);
                inside.then(|| screen.scale_factor())
            })
        })
        .unwrap_or_else(|| window_scale(window))
}
pub fn window_position(window: &tauri::WebviewWindow) -> Option<(i32, i32)> {
    window.outer_position().ok().map(|place| (place.x, place.y))
}
pub fn place_window(window: &tauri::WebviewWindow, x: i32, y: i32) {
    let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
}

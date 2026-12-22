//! New versions. The other systems update Riplet in place. Android installs an app only when the
//! person opens its file, so Riplet looks for a newer one and opens the download.
use super::host;

const RELEASES: &str = "https://github.com/Mailo037/riplet/releases";

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Version {
    version: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// The same file that the desktop apps read.
fn latest() -> Option<Version> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .ok()?;
    let url = format!("{RELEASES}/latest/download/latest.json");
    let answer = client.get(url).send().ok()?;
    answer.error_for_status().ok()?.json().ok()
}

#[tauri::command]
pub async fn newer_version() -> Result<Option<Version>, String> {
    let latest = tauri::async_runtime::spawn_blocking(latest)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Could not check for updates.")?;
    let newer = numbers(&latest.version) > numbers(env!("CARGO_PKG_VERSION"));
    Ok(newer.then_some(latest))
}

#[tauri::command]
pub fn download_version(version: String) -> Result<(), String> {
    numbers(&version).ok_or("Could not check for updates.")?;
    let page = format!("{RELEASES}/download/v{version}/Riplet_{version}_android.apk");
    host::call("open", &[&page]);
    Ok(())
}

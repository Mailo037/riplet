//! New versions. Riplet downloads the app itself and hands it to the installer of Android, see
//! `Updates.kt`. Android only takes a file that is signed with the same key as this app.
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use tauri::Emitter;

use super::host;

const FAILED: &str = "Could not install the update.";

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

/// Tells the page how much is there, in percent. A finished file is used again, for example when
/// the person first had to allow Riplet to install apps.
fn download(app: &tauri::AppHandle, version: &str) -> Result<PathBuf, String> {
    // `Updates.kt` deletes this folder after the update.
    let folder = std::env::temp_dir().join("update");
    let file = folder.join(format!("{version}.apk"));
    if file.is_file() {
        return Ok(file);
    }
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut answer = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(30))
        // For every single read, so a dead connection does not wait for ever.
        .timeout(Duration::from_secs(30))
        .build()
        .and_then(|client| {
            let name = format!("Riplet_{version}_android.apk");
            client.get(format!("{RELEASES}/download/v{version}/{name}")).send()
        })
        .and_then(|answer| answer.error_for_status())
        .map_err(|e| e.to_string())?;
    let size = answer.content_length().filter(|size| *size > 0).ok_or(FAILED)?;
    let part = folder.join("part");
    let mut target = File::create(&part).map_err(|e| e.to_string())?;
    let mut buffer = vec![0; 128 * 1024];
    let (mut done, mut shown) = (0, None);
    loop {
        let count = answer.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        target.write_all(&buffer[..count]).map_err(|e| e.to_string())?;
        done += count as u64;
        let percent = (done * 100 / size).min(100);
        if shown != Some(percent) {
            shown = Some(percent);
            let _ = app.emit("update-progress", percent);
        }
    }
    if done != size {
        return Err(FAILED.into());
    }
    target.sync_all().map_err(|e| e.to_string())?;
    fs::rename(&part, &file).map_err(|e| e.to_string())?;
    Ok(file)
}

/// If it works, Android ends Riplet before this returns.
#[tauri::command]
pub async fn install_version(app: tauri::AppHandle, version: String) -> Result<(), String> {
    numbers(&version).ok_or(FAILED)?;
    tauri::async_runtime::spawn_blocking(move || {
        let working = super::KeepWorking::start();
        let file = download(&app, &version)?;
        drop(working);
        let _ = app.emit("update-progress", 100);
        match host::call("installUpdate", &[&file.to_string_lossy()]).as_deref() {
            Some("installed") => Ok(()),
            Some("cancelled") => Err("Cancelled".into()),
            reason => {
                eprintln!("Update: {}", reason.unwrap_or("no answer"));
                // The file may be the reason, so the next try downloads it again.
                let _ = fs::remove_file(&file);
                Err(FAILED.into())
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

use super::{recording_path, Settings, Storage};
use std::{
    fs, io,
    path::Path,
    time::{Duration, SystemTime},
};
use tauri::{Emitter, Manager};

fn remove(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn expire_recovery(dir: &Path, days: u32, now: SystemTime) -> Result<bool, String> {
    if days == 0 {
        return Ok(false);
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    let mut changed = false;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_suffix(".wav"))
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        {
            continue;
        }
        let info = entry.metadata().map_err(|e| e.to_string())?;
        if info.is_file()
            && now
                .duration_since(info.modified().map_err(|e| e.to_string())?)
                .unwrap_or_default()
                >= Duration::from_secs(u64::from(days) * 86400)
        {
            remove(&entry.path())?;
            changed = true;
        }
    }
    Ok(changed)
}

pub(super) fn clean(
    app: &tauri::AppHandle,
    storage: &Storage,
    settings: &Settings,
) -> Result<(), String> {
    settings.preferences.validate()?;
    let history = storage.expire(settings, |name| remove(&recording_path(app, name)?));
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("failed-recordings");
    let recovery = expire_recovery(&dir, settings.audio_days, SystemTime::now());
    if !matches!((&history, &recovery), (Ok(false), Ok(false))) {
        let _ = app.emit("history-changed", ());
    }
    history?;
    recovery?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_obeys_only_audio_limit_and_leaves_other_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join(format!("{}.wav", uuid::Uuid::new_v4()));
        let other = dir.path().join("notes.wav");
        fs::write(&wav, b"test").unwrap();
        fs::write(&other, b"test").unwrap();
        let later = SystemTime::now() + Duration::from_secs(2 * 86400);
        assert!(!expire_recovery(dir.path(), 0, later).unwrap());
        assert!(!expire_recovery(dir.path(), 7, later).unwrap());
        assert!(expire_recovery(dir.path(), 1, later).unwrap());
        assert!(!wav.exists());
        assert!(other.exists());
    }
}

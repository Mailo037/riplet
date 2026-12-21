use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, RANGE};
use reqwest::{redirect, StatusCode};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{Emitter, Manager};

use crate::model_config::catalog_model;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Speech,
    Text,
    Whisper,
}

impl TryFrom<&str> for ModelKind {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "speech" => Ok(Self::Speech),
            "text" => Ok(Self::Text),
            "whisper" => Ok(Self::Whisper),
            _ => Err("Unknown model kind; expected 'speech', 'text' or 'whisper'".into()),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct ModelDownloadProgress {
    pub kind: ModelKind,
    pub downloaded: u64,
    pub total: u64,
    pub stage: &'static str,
}

pub struct ModelSpec {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

impl ModelKind {
    fn name(self) -> &'static str {
        match self {
            Self::Speech => "speech",
            Self::Text => "text",
            Self::Whisper => "whisper",
        }
    }

    /// The catalog model `id` (or the kind's default); a model of another kind is rejected.
    fn spec(self, id: Option<&str>) -> Result<ModelSpec, String> {
        let model = catalog_model(self.name(), id)?;
        Ok(ModelSpec {
            name: model.file,
            url: model.url,
            size: model.size,
            sha256: model.sha256,
        })
    }
}

fn model_paths(directory: &Path, spec: &ModelSpec) -> (PathBuf, PathBuf) {
    (
        directory.join(spec.name),
        directory.join(format!("{}.part", spec.name)),
    )
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        Err("Model download cancelled".into())
    } else {
        Ok(())
    }
}

fn emit_progress(
    app: &tauri::AppHandle,
    kind: ModelKind,
    downloaded: u64,
    total: u64,
    stage: &'static str,
) {
    let _ = app.emit(
        "model-download-progress",
        ModelDownloadProgress {
            kind,
            downloaded,
            total,
            stage,
        },
    );
}

fn ensure_local_directory(directory: &Path, app: &tauri::AppHandle) -> Result<(), String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Cannot locate app-local data: {error}"))?;
    let relative = directory
        .strip_prefix(&root)
        .map_err(|_| "Model directory must be inside app-local data")?;
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("Model directory must be inside app-local data".into());
    }
    fs::create_dir_all(&root)
        .map_err(|error| format!("Cannot create app-local data directory: {error}"))?;
    let canonical_root = fs::canonicalize(&root)
        .map_err(|error| format!("Cannot inspect app-local data directory: {error}"))?;
    let mut current = root;
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => return Err("Model directory contains a link or non-directory".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)
                    .map_err(|error| format!("Cannot create model directory: {error}"))?;
            }
            Err(error) => return Err(format!("Cannot inspect model directory: {error}")),
        }
        let resolved = fs::canonicalize(&current)
            .map_err(|error| format!("Cannot inspect model directory: {error}"))?;
        if !resolved.starts_with(&canonical_root) {
            return Err("Model directory must be inside app-local data".into());
        }
    }
    Ok(())
}

// Do not follow a preexisting symlink (or write to a device) at either controlled filename.
fn regular_file_size(path: &Path) -> Result<Option<u64>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(Some(metadata.len())),
        Ok(_) => Err(format!(
            "Model path is not a regular file: {}",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot inspect model file: {error}")),
    }
}

fn verify_file(path: &Path, spec: &ModelSpec, cancelled: &AtomicBool) -> Result<bool, String> {
    check_cancelled(cancelled)?;
    if regular_file_size(path)? != Some(spec.size) {
        return Ok(false);
    }
    let mut file = File::open(path).map_err(|error| format!("Cannot read model file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 128 * 1024];
    let mut size = 0u64;
    loop {
        check_cancelled(cancelled)?;
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("Cannot read model file: {error}"))?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > spec.size {
            return Ok(false);
        }
        hasher.update(&buffer[..count]);
    }
    check_cancelled(cancelled)?;
    Ok(size == spec.size && format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(spec.sha256))
}

fn content_range_matches(response: &Response, start: u64, total: u64) -> bool {
    let Some(value) = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some((bounds, length)) = value
        .strip_prefix("bytes ")
        .and_then(|value| value.split_once('/'))
    else {
        return false;
    };
    let Some((first, last)) = bounds.split_once('-') else {
        return false;
    };
    first.parse::<u64>().ok() == Some(start)
        && last.parse::<u64>().ok() == Some(total - 1)
        && length.parse::<u64>().ok() == Some(total)
        && response
            .content_length()
            .is_none_or(|length| length == total - start)
}

fn request(client: &Client, spec: &ModelSpec, start: u64) -> Result<Response, String> {
    let mut builder = client.get(spec.url).header(ACCEPT_ENCODING, "identity");
    if start > 0 {
        builder = builder.header(RANGE, format!("bytes={start}-"));
    }
    builder
        .send()
        .map_err(|error| format!("Cannot download model: {error}"))
}

fn download_to_part(
    client: &Client,
    part: &Path,
    spec: &ModelSpec,
    kind: ModelKind,
    cancelled: &AtomicBool,
    app: &tauri::AppHandle,
    mut offset: u64,
) -> Result<(), String> {
    check_cancelled(cancelled)?;
    let mut response = request(client, spec, offset)?;
    if offset > 0 {
        match response.status() {
            StatusCode::PARTIAL_CONTENT if content_range_matches(&response, offset, spec.size) => {}
            StatusCode::OK => offset = 0, // Server ignored Range: use its full response, never append it.
            StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
                drop(response);
                offset = 0;
                response = request(client, spec, 0)?;
            }
            _ => {
                return Err(format!(
                    "Model download returned HTTP {}",
                    response.status()
                ))
            }
        }
    }
    if offset == 0 {
        if response.status() != StatusCode::OK {
            return Err(format!(
                "Model download returned HTTP {}",
                response.status()
            ));
        }
        if response.headers().contains_key(CONTENT_RANGE) {
            return Err("Model server sent an unexpected Content-Range".into());
        }
    }
    if response
        .content_length()
        .is_some_and(|length| length != spec.size - offset)
    {
        return Err("Model server returned an unexpected download size".into());
    }
    check_cancelled(cancelled)?;
    let mut file = if offset > 0 {
        OpenOptions::new().append(true).open(part)
    } else {
        if regular_file_size(part)?.is_some() {
            fs::remove_file(part)
                .map_err(|error| format!("Cannot restart model download: {error}"))?;
        }
        OpenOptions::new().write(true).create_new(true).open(part)
    }
    .map_err(|error| format!("Cannot open partial model file: {error}"))?;

    let mut downloaded = offset;
    let mut reported = offset;
    emit_progress(app, kind, downloaded, spec.size, "downloading");
    let mut buffer = [0u8; 128 * 1024];
    loop {
        check_cancelled(cancelled)?;
        let count = response
            .read(&mut buffer)
            .map_err(|error| format!("Cannot read model download: {error}"))?;
        if count == 0 {
            break;
        }
        if count as u64 > spec.size - downloaded {
            return Err("Model server sent more data than expected".into());
        }
        file.write_all(&buffer[..count])
            .map_err(|error| format!("Cannot write partial model file: {error}"))?;
        downloaded += count as u64;
        if downloaded - reported >= 1024 * 1024 || downloaded == spec.size {
            emit_progress(app, kind, downloaded, spec.size, "downloading");
            reported = downloaded;
        }
    }
    file.sync_all()
        .map_err(|error| format!("Cannot save partial model file: {error}"))?;
    check_cancelled(cancelled)?;
    if downloaded != spec.size {
        return Err(format!(
            "Model download is incomplete ({downloaded} of {} bytes)",
            spec.size
        ));
    }
    Ok(())
}

fn promote_verified(
    part: &Path,
    destination: &Path,
    spec: &ModelSpec,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    check_cancelled(cancelled)?;
    if regular_file_size(destination)?.is_some() {
        if verify_file(destination, spec, cancelled)? {
            fs::remove_file(part)
                .map_err(|error| format!("Cannot remove redundant partial model file: {error}"))?;
            return Ok(());
        }
        fs::remove_file(destination)
            .map_err(|error| format!("Cannot replace invalid model file: {error}"))?;
    }
    check_cancelled(cancelled)?;
    fs::rename(part, destination).map_err(|error| format!("Cannot install verified model: {error}"))
}

/// Call only in response to a user's explicit download request, from a blocking worker thread.
/// `directory` must be the app-local model directory (or a subdirectory of app-local data).
pub fn download(
    kind: &str,
    model: Option<&str>,
    directory: &Path,
    cancelled: &AtomicBool,
    app: &tauri::AppHandle,
) -> Result<PathBuf, String> {
    let kind = ModelKind::try_from(kind)?;
    download_file(kind, &kind.spec(model)?, directory, cancelled, app)
}

/// Downloads one pinned file and gives it its final name only after its checksum matched.
pub fn download_file(
    kind: ModelKind,
    spec: &ModelSpec,
    directory: &Path,
    cancelled: &AtomicBool,
    app: &tauri::AppHandle,
) -> Result<PathBuf, String> {
    check_cancelled(cancelled)?;
    ensure_local_directory(directory, app)?;
    let (destination, part) = model_paths(directory, spec);

    if regular_file_size(&destination)?.is_some() {
        emit_progress(app, kind, 0, spec.size, "verifying");
        if verify_file(&destination, spec, cancelled)? {
            emit_progress(app, kind, spec.size, spec.size, "complete");
            return Ok(destination);
        }
        fs::remove_file(&destination)
            .map_err(|error| format!("Cannot remove invalid model file: {error}"))?;
    }

    let mut offset = regular_file_size(&part)?.unwrap_or(0);
    if offset > spec.size {
        fs::remove_file(&part)
            .map_err(|error| format!("Cannot remove oversized partial model file: {error}"))?;
        offset = 0;
    } else if offset == spec.size {
        emit_progress(app, kind, spec.size, spec.size, "verifying");
        if verify_file(&part, spec, cancelled)? {
            promote_verified(&part, &destination, spec, cancelled)?;
            emit_progress(app, kind, spec.size, spec.size, "complete");
            return Ok(destination);
        }
        fs::remove_file(&part)
            .map_err(|error| format!("Cannot remove invalid partial model file: {error}"))?;
        offset = 0;
    }

    let client = Client::builder()
        .https_only(true)
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() != "https" {
                attempt.error("Model download redirected to a non-HTTPS URL")
            } else if attempt.previous().len() >= 10 {
                attempt.error("Too many model download redirects")
            } else {
                attempt.follow()
            }
        }))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(3600))
        .build()
        .map_err(|error| format!("Cannot initialize secure model download: {error}"))?;
    download_to_part(&client, &part, spec, kind, cancelled, app, offset)?;
    emit_progress(app, kind, spec.size, spec.size, "verifying");
    if !verify_file(&part, spec, cancelled)? {
        fs::remove_file(&part)
            .map_err(|error| format!("Cannot remove corrupted model download: {error}"))?;
        return Err("Model download failed SHA-256 verification".into());
    }
    promote_verified(&part, &destination, spec, cancelled)?;
    emit_progress(app, kind, spec.size, spec.size, "complete");
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_model_kinds_are_accepted() {
        assert_eq!(ModelKind::try_from("speech"), Ok(ModelKind::Speech));
        assert_eq!(ModelKind::try_from("text"), Ok(ModelKind::Text));
        for invalid in ["", "Speech", "../speech", "https://example.com/model"] {
            assert!(ModelKind::try_from(invalid).is_err());
        }
    }

    #[test]
    fn paths_use_only_controlled_model_names() {
        let directory = Path::new("models");
        for kind in [ModelKind::Speech, ModelKind::Text, ModelKind::Whisper] {
            let spec = kind.spec(None).unwrap();
            let (destination, partial) = model_paths(directory, &spec);
            assert_eq!(
                destination.file_name().and_then(|name| name.to_str()),
                Some(spec.name)
            );
            assert_eq!(destination.parent(), Some(directory));
            assert_eq!(partial, directory.join(format!("{}.part", spec.name)));
        }
    }

    #[test]
    fn incomplete_or_corrupted_files_are_not_verified() {
        let directory = tempfile::tempdir().unwrap();
        assert!(ModelKind::Speech.spec(Some("qwen3.5-4b")).is_err());
        let spec = ModelKind::Speech.spec(None).unwrap();
        let path = directory.path().join(spec.name);
        let cancelled = AtomicBool::new(false);
        fs::write(&path, b"not a model").unwrap();
        assert!(!verify_file(&path, &spec, &cancelled).unwrap());
    }
}

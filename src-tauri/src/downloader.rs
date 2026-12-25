use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
    /// Part of the first setup. A window that opens in the middle of it shows the right thing.
    pub pair: bool,
}

static PAIR: AtomicBool = AtomicBool::new(false);

/// The first setup, for as long as this exists. At its end every window hears how it went.
pub struct PairSetup<'a> {
    app: &'a tauri::AppHandle,
    pub result: &'static str,
}
impl<'a> PairSetup<'a> {
    pub fn start(app: &'a tauri::AppHandle) -> Self {
        PAIR.store(true, Ordering::Release);
        Self {
            app,
            result: "failed",
        }
    }
}
impl Drop for PairSetup<'_> {
    fn drop(&mut self) {
        PAIR.store(false, Ordering::Release);
        emit_progress(self.app, ModelKind::Text, 0, 0, self.result);
    }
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
            pair: PAIR.load(Ordering::Acquire),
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

fn content_range_matches(response: &Response, start: u64, end: u64, total: u64) -> bool {
    let Some(value) = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    value == format!("bytes {start}-{}/{total}", end - 1)
        && response
            .content_length()
            .is_none_or(|length| length == end - start)
}

/// A file arrives in pieces over several connections. On a weak network one lost connection then
/// only slows down its own piece, and a stopped download keeps every finished piece.
const PIECE: u64 = 4 * 1024 * 1024;
const CONNECTIONS: usize = 4;
/// Silence for this long means that the connection is dead, for example after a change of network.
const SILENCE: Duration = Duration::from_secs(15);
/// Without a single new byte for this long the download stops with an error.
const GIVE_UP: Duration = Duration::from_secs(180);

/// Lists the finished pieces of a partial file, one number per line.
fn marks_path(part: &Path) -> PathBuf {
    let mut name = part.as_os_str().to_owned();
    name.push(".pieces");
    name.into()
}

fn remove_if_there(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Cannot restart model download: {error}"))
        }
        _ => Ok(()),
    }
}

/// The pieces that are still missing, the first one last. Partial files of older versions have no
/// list, but they are complete up to their end.
fn missing_pieces(part: &Path, size: u64) -> Result<Vec<u64>, String> {
    let marks = marks_path(part);
    let length = regular_file_size(part)?;
    let listed = regular_file_size(&marks)?.is_some();
    let done: std::collections::HashSet<u64> = match length {
        Some(_) if listed => fs::read_to_string(&marks)
            .map_err(|error| format!("Cannot read partial model file: {error}"))?
            .split_inclusive('\n')
            // A line without its end was cut off.
            .filter_map(|line| line.strip_suffix('\n')?.parse().ok())
            .collect(),
        length => {
            let done = 0..length.unwrap_or(0) / PIECE;
            let text: String = done.clone().map(|piece| format!("{piece}\n")).collect();
            fs::write(&marks, text)
                .map_err(|error| format!("Cannot write partial model file: {error}"))?;
            done.collect()
        }
    };
    Ok((0..size.div_ceil(PIECE))
        .rev()
        .filter(|piece| !done.contains(piece))
        .collect())
}

/// The connection can be tried again, everything else ends the download.
enum Trouble {
    Lost(String),
    Fatal(String),
}

struct Transfer<'a> {
    client: &'a Client,
    url: &'a str,
    /// Where the server sent us, so not every piece has to ask again.
    address: Mutex<String>,
    part: &'a Path,
    size: u64,
    missing: Mutex<Vec<u64>>,
    marks: Mutex<File>,
    done: AtomicU64,
    last_byte: Mutex<Instant>,
    failed: Mutex<Option<String>>,
    cancelled: &'a AtomicBool,
    report: &'a (dyn Fn(u64) + Sync),
}

impl Transfer<'_> {
    fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::Acquire) || self.failed.lock().map_or(true, |f| f.is_some())
    }

    /// Fetches one piece after the other until none is left.
    fn work(&self) {
        if let Err(error) = self.pieces() {
            if let Ok(mut failed) = self.failed.lock() {
                failed.get_or_insert(error);
            }
        }
    }

    fn pieces(&self) -> Result<(), String> {
        let mut file = OpenOptions::new()
            .write(true)
            .open(self.part)
            .map_err(|error| format!("Cannot open partial model file: {error}"))?;
        loop {
            let next = self.missing.lock().map_err(|e| e.to_string())?.pop();
            let Some(piece) = next else { return Ok(()) };
            let mut at = piece * PIECE;
            let end = (at + PIECE).min(self.size);
            let mut pause = Duration::from_millis(500);
            while at < end {
                if self.stopped() {
                    return Ok(());
                }
                let before = at;
                match self.fetch(&mut file, &mut at, end) {
                    Ok(()) => {}
                    Err(Trouble::Fatal(error)) => return Err(error),
                    Err(Trouble::Lost(error)) => {
                        let silent = self.last_byte.lock().map_err(|e| e.to_string())?.elapsed();
                        if silent >= GIVE_UP {
                            return Err(error);
                        }
                        // The address may have expired.
                        *self.address.lock().map_err(|e| e.to_string())? = self.url.to_owned();
                        if at > before {
                            pause = Duration::from_millis(500);
                        }
                        let until = Instant::now() + pause;
                        while Instant::now() < until && !self.stopped() {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        pause = (pause * 2).min(Duration::from_secs(8));
                    }
                }
            }
            let mut marks = self.marks.lock().map_err(|e| e.to_string())?;
            marks
                .write_all(format!("{piece}\n").as_bytes())
                .map_err(|error| format!("Cannot write partial model file: {error}"))?;
        }
    }

    fn fetch(&self, file: &mut File, at: &mut u64, end: u64) -> Result<(), Trouble> {
        let fatal = |error: std::io::Error| {
            Trouble::Fatal(format!("Cannot write partial model file: {error}"))
        };
        let address = match self.address.lock() {
            Ok(address) => address.clone(),
            Err(error) => return Err(Trouble::Fatal(error.to_string())),
        };
        let mut response = request(self.client, &address, *at, end).map_err(Trouble::Lost)?;
        if response.status() != StatusCode::PARTIAL_CONTENT
            || !content_range_matches(&response, *at, end, self.size)
        {
            return Err(Trouble::Lost(format!(
                "Model download returned HTTP {}",
                response.status()
            )));
        }
        if let Ok(mut address) = self.address.lock() {
            *address = response.url().to_string();
        }
        file.seek(SeekFrom::Start(*at)).map_err(fatal)?;
        let mut buffer = [0u8; 64 * 1024];
        while *at < end {
            if self.stopped() {
                return Ok(());
            }
            let count = response
                .read(&mut buffer)
                .map_err(|error| Trouble::Lost(format!("Cannot read model download: {error}")))?;
            if count == 0 {
                return Err(Trouble::Lost("The model download ended early".into()));
            }
            if count as u64 > end - *at {
                return Err(Trouble::Lost("Model server sent more data than expected".into()));
            }
            file.write_all(&buffer[..count]).map_err(fatal)?;
            *at += count as u64;
            if let Ok(mut last) = self.last_byte.lock() {
                *last = Instant::now();
            }
            let done = self.done.fetch_add(count as u64, Ordering::AcqRel) + count as u64;
            (self.report)(done);
        }
        Ok(())
    }
}

fn request(client: &Client, url: &str, start: u64, end: u64) -> Result<Response, String> {
    client
        .get(url)
        .header(ACCEPT_ENCODING, "identity")
        .header(RANGE, format!("bytes={start}-{}", end - 1))
        .send()
        .map_err(|error| format!("Cannot download model: {error}"))
}

/// `client` needs a time limit of `SILENCE`: it counts for every single read.
fn download_to_part(
    client: &Client,
    part: &Path,
    url: &str,
    size: u64,
    cancelled: &AtomicBool,
    report: &(dyn Fn(u64) + Sync),
) -> Result<(), String> {
    check_cancelled(cancelled)?;
    // Tells at once if there is no network, and whether the server knows pieces.
    let first = request(client, url, 0, 1)?;
    match first.status() {
        StatusCode::PARTIAL_CONTENT if content_range_matches(&first, 0, 1, size) => {}
        StatusCode::PARTIAL_CONTENT => {
            return Err("Model server returned an unexpected download size".into())
        }
        StatusCode::OK => return download_whole(first, part, size, cancelled, report),
        status => return Err(format!("Model download returned HTTP {status}")),
    }
    let missing = missing_pieces(part, size)?;
    let open = |options: &mut OpenOptions, path: &Path| {
        options
            .create(true)
            .open(path)
            .map_err(|error| format!("Cannot open partial model file: {error}"))
    };
    let file = open(OpenOptions::new().write(true).truncate(false), part)?;
    let left: u64 = missing
        .iter()
        .map(|piece| PIECE.min(size - piece * PIECE))
        .sum();
    let transfer = Transfer {
        client,
        url,
        address: Mutex::new(first.url().to_string()),
        part,
        size,
        missing: Mutex::new(missing),
        marks: Mutex::new(open(OpenOptions::new().append(true), &marks_path(part))?),
        done: AtomicU64::new(size - left),
        last_byte: Mutex::new(Instant::now()),
        failed: Mutex::new(None),
        cancelled,
        report,
    };
    drop(first);
    report(size - left);
    std::thread::scope(|scope| {
        for _ in 0..CONNECTIONS {
            scope.spawn(|| transfer.work());
        }
    });
    check_cancelled(cancelled)?;
    if let Some(error) = transfer.failed.into_inner().map_err(|e| e.to_string())? {
        return Err(error);
    }
    file.sync_all()
        .map_err(|error| format!("Cannot save partial model file: {error}"))?;
    remove_if_there(&marks_path(part))
}

/// For servers and proxies that only send the whole file.
fn download_whole(
    mut response: Response,
    part: &Path,
    size: u64,
    cancelled: &AtomicBool,
    report: &(dyn Fn(u64) + Sync),
) -> Result<(), String> {
    if response.content_length().is_some_and(|length| length != size) {
        return Err("Model server returned an unexpected download size".into());
    }
    regular_file_size(part)?;
    remove_if_there(part)?;
    remove_if_there(&marks_path(part))?;
    let mut file = File::create(part)
        .map_err(|error| format!("Cannot open partial model file: {error}"))?;
    let mut buffer = [0u8; 64 * 1024];
    let mut done = 0;
    while done < size {
        check_cancelled(cancelled)?;
        let count = response
            .read(&mut buffer)
            .map_err(|error| format!("Cannot read model download: {error}"))?;
        if count == 0 {
            return Err(format!("Model download is incomplete ({done} of {size} bytes)"));
        }
        file.write_all(&buffer[..count])
            .map_err(|error| format!("Cannot write partial model file: {error}"))?;
        done += count as u64;
        report(done);
    }
    file.sync_all()
        .map_err(|error| format!("Cannot save partial model file: {error}"))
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

    let length = regular_file_size(&part)?.unwrap_or(0);
    // With a list of its pieces a file can have its full length and still have gaps.
    let whole = regular_file_size(&marks_path(&part))?.is_none();
    if length > spec.size {
        fs::remove_file(&part)
            .map_err(|error| format!("Cannot remove oversized partial model file: {error}"))?;
        remove_if_there(&marks_path(&part))?;
    } else if length == spec.size && whole {
        emit_progress(app, kind, spec.size, spec.size, "verifying");
        if verify_file(&part, spec, cancelled)? {
            promote_verified(&part, &destination, spec, cancelled)?;
            emit_progress(app, kind, spec.size, spec.size, "complete");
            return Ok(destination);
        }
        fs::remove_file(&part)
            .map_err(|error| format!("Cannot remove invalid partial model file: {error}"))?;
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
        .connect_timeout(SILENCE)
        .timeout(SILENCE)
        .build()
        .map_err(|error| format!("Cannot initialize secure model download: {error}"))?;
    let reported = Mutex::new(None::<u64>);
    download_to_part(&client, &part, spec.url, spec.size, cancelled, &|done| {
        let Ok(mut reported) = reported.lock() else { return };
        // The connections finish out of order, but the number only goes up.
        if reported.is_none_or(|last| done >= last + 1024 * 1024 || (done == spec.size && last < done)) {
            *reported = Some(done);
            emit_progress(app, kind, done, spec.size, "downloading");
        }
    })?;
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

    /// Serves `data`. Every third connection breaks in the middle, like a phone that loses its network.
    fn shaky_server(data: std::sync::Arc<Vec<u8>>, pieces: bool) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/model", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (count, stream) in listener.incoming().enumerate() {
                let (mut stream, data) = (stream.unwrap(), data.clone());
                std::thread::spawn(move || {
                    let mut head = Vec::new();
                    let mut byte = [0];
                    while !head.ends_with(b"\r\n\r\n") {
                        if stream.read(&mut byte).unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
                    let range = head.split("bytes=").nth(1).unwrap().lines().next().unwrap();
                    let (from, to) = range.split_once('-').unwrap();
                    let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
                    let (status, body) = if pieces {
                        let range = format!("Content-Range: bytes {from}-{to}/{}\r\n", data.len());
                        (format!("206 Partial Content\r\n{range}"), &data[from..=to])
                    } else {
                        ("200 OK\r\n".into(), &data[..])
                    };
                    let length = body.len();
                    let head = format!("HTTP/1.1 {status}Content-Length: {length}\r\nConnection: close\r\n\r\n");
                    let sent = if pieces && count % 3 == 2 { length / 2 } else { length };
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body[..sent]);
                });
            }
        });
        address
    }

    #[test]
    fn downloads_survive_lost_connections_and_continue() {
        let data: Vec<u8> = (0..PIECE * 5 + 1234).map(|n| (n * 31 % 251) as u8).collect();
        let size = data.len() as u64;
        let data = std::sync::Arc::new(data);
        let client = Client::builder().no_proxy().timeout(SILENCE).build().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let cancelled = AtomicBool::new(false);
        for pieces in [true, false] {
            let url = shaky_server(data.clone(), pieces);
            let part = directory.path().join(format!("{pieces}.part"));
            // An older version left the first piece and a bit more.
            fs::write(&part, &data[..PIECE as usize + 99]).unwrap();
            let first = Mutex::new(None);
            let last = AtomicU64::new(0);
            download_to_part(&client, &part, &url, size, &cancelled, &|done| {
                first.lock().unwrap().get_or_insert(done);
                last.fetch_max(done, Ordering::AcqRel);
            })
            .unwrap();
            assert!(fs::read(&part).unwrap() == *data);
            assert!(!marks_path(&part).exists());
            assert_eq!(last.load(Ordering::Acquire), size);
            if pieces {
                assert_eq!(first.into_inner().unwrap(), Some(PIECE));
            }
        }
    }

    #[test]
    fn finished_pieces_are_remembered() {
        let directory = tempfile::tempdir().unwrap();
        let part = directory.path().join("model.part");
        assert_eq!(missing_pieces(&part, PIECE * 2 + 1).unwrap(), [2, 1, 0]);
        // The last piece can be there before the first one. A cut off line does not count.
        fs::write(&part, vec![0; 10]).unwrap();
        fs::write(marks_path(&part), "2\n1").unwrap();
        assert_eq!(missing_pieces(&part, PIECE * 2 + 1).unwrap(), [1, 0]);
    }
}

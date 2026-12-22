//! Optional second speech engine for languages the main model does not know.
//! It runs once per dictation, after the recording has stopped.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::audio::{self, AudioFeed};
use crate::downloader::{self, ModelKind, ModelSpec};
use crate::{inference, languages, model_config};

const VERSION: &str = "1.9.2";
const BINARY: &str = "whisper-cli.exe";
/// The official Windows build, pinned like the other engines.
const ENGINE: ModelSpec = ModelSpec {
    name: "whisper-bin-x64.zip",
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip",
    size: 8_194_445,
    sha256: "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a",
};

struct Installed {
    binary: PathBuf,
    model: PathBuf,
}

fn engine_directory(data: &Path) -> PathBuf {
    data.join("runtimes").join("whisper").join(VERSION)
}

/// The marker is written last, so a stopped setup is never mistaken for a finished one.
fn engine_ready(directory: &Path) -> bool {
    fs::read_to_string(directory.join("installed.txt")).is_ok_and(|hash| hash == ENGINE.sha256)
        && directory.join(BINARY).is_file()
}

fn find(data: &Path) -> Option<Installed> {
    let directory = engine_directory(data);
    let model = model_config::catalog_model("whisper", None).ok()?;
    let path = data.join("models").join(model.file);
    let complete = fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() == model.size);
    (complete && engine_ready(&directory)).then(|| Installed {
        binary: directory.join(BINARY),
        model: path,
    })
}

pub fn installed(data: &Path) -> bool {
    find(data).is_some()
}

/// Keeps only the program and its libraries, and ignores folders in the archive.
fn unpack(archive: &Path, directory: &Path) -> Result<(), String> {
    let failed = |error: String| format!("Could not unpack the speech engine: {error}");
    let file = fs::File::open(archive).map_err(|e| failed(e.to_string()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| failed(e.to_string()))?;
    fs::create_dir_all(directory).map_err(|e| failed(e.to_string()))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| failed(e.to_string()))?;
        let name = entry
            .name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_owned();
        let library = name.ends_with(".dll")
            && ["ggml", "whisper.dll", "msvcp140", "vcruntime140"]
                .iter()
                .any(|start| name.starts_with(start));
        // Licences travel with the program.
        if name != BINARY && !library && !name.ends_with(".txt") {
            continue;
        }
        let mut target =
            fs::File::create(directory.join(&name)).map_err(|e| failed(e.to_string()))?;
        std::io::copy(&mut entry, &mut target).map_err(|e| failed(e.to_string()))?;
    }
    Ok(())
}

/// Call only after the person asked for this download, from a blocking worker thread.
pub fn install(app: &tauri::AppHandle, data: &Path, cancelled: &AtomicBool) -> Result<(), String> {
    let directory = engine_directory(data);
    if !engine_ready(&directory) {
        let folder = data.join("runtimes").join("whisper");
        let archive =
            downloader::download_file(ModelKind::Whisper, &ENGINE, &folder, cancelled, app)?;
        unpack(&archive, &directory)?;
        self_test(&directory, cancelled)?;
        fs::write(directory.join("installed.txt"), ENGINE.sha256).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(archive);
    }
    downloader::download("whisper", None, &data.join("models"), cancelled, app)?;
    Ok(())
}

fn self_test(directory: &Path, cancelled: &AtomicBool) -> Result<(), String> {
    let mut command = Command::new(directory.join(BINARY));
    command.arg("--help").current_dir(directory);
    match inference::execute(&mut command, cancelled) {
        // The help can go to the error stream, which leaves the output empty.
        Err(error) if error == inference::FAILED || error.starts_with("Could not start") => Err(
            "The extra speech engine did not start. Install the Microsoft Visual C++ Redistributable (x64) and try again.".into(),
        ),
        Err(error) if error == "Cancelled" => Err(error),
        _ => Ok(()),
    }
}

/// Transcribes with the optional engine. `code` is a Riplet language such as `af-ZA`.
pub fn transcribe(wav: &Path, code: &str, cancelled: &AtomicBool) -> Result<String, String> {
    let installed = require(code)?;
    run(&installed, wav, code, cancelled)
}

fn require(code: &str) -> Result<Installed, String> {
    model_config::data_directory()
        .and_then(|data| find(&data))
        .ok_or_else(|| {
            let name = languages::find(code).map_or("This language", |language| language.name);
            format!("{name} needs an extra download. Open Settings → Recording.")
        })
}

fn run(
    installed: &Installed,
    wav: &Path,
    code: &str,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    let folder = installed.model.parent().ok_or("Speech model not found.")?;
    // The program reads its arguments in the old Windows code page. Working next to
    // the model with plain file names keeps user names such as "Jürgen" out of them.
    let recording = tempfile::Builder::new()
        .prefix("dictation-")
        .suffix(".wav")
        .tempfile_in(folder)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    fs::copy(wav, &recording).map_err(|e| e.to_string())?;
    let threads = thread::available_parallelism().map_or(4, |count| (count.get() / 2).clamp(2, 8));
    let mut command = Command::new(&installed.binary);
    command
        .current_dir(folder)
        .arg("-m")
        .arg(installed.model.file_name().unwrap_or_default())
        .arg("-f")
        .arg(recording.file_name().unwrap_or_default())
        .args(["-l", code.split('-').next().unwrap_or(code)])
        .args(["-t", &threads.to_string()])
        // One reading instead of five. The accuracy in the pull request was measured like this.
        .args(["--beam-size", "1", "--best-of", "1"])
        .args(["--no-timestamps", "--no-prints"]);
    let output = inference::execute(&mut command, cancelled).or_else(|error| {
        if error != inference::FAILED {
            return Err(error);
        }
        // A full or unsupported graphics card should only cost time, not the dictation.
        inference::execute(command.arg("--no-gpu"), cancelled)
    })?;
    Ok(joined(&output))
}

/// Whisper prints one line per segment, also in the middle of a sentence.
fn joined(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Waits for the end of the recording and then transcribes all of it.
pub fn dictate(
    code: &str,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    let installed = require(code)?;
    while !stop.load(Ordering::Acquire) {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        thread::sleep(Duration::from_millis(30));
    }
    let samples = feed.samples()?;
    if samples.is_empty() {
        return Ok(String::new());
    }
    let wav = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile()
        .map_err(|e| e.to_string())?
        .into_temp_path();
    audio::write_wav(&wav, &samples, feed.sample_rate)?;
    drop(samples);
    run(&installed, &wav, code, cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn segments_become_one_text() {
        assert_eq!(
            joined("\n Goeie môre,\r\n hoe gaan dit?\n\n"),
            "Goeie môre, hoe gaan dit?"
        );
    }

    #[test]
    fn only_the_program_and_its_libraries_are_unpacked() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("engine.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for name in [
            "Release/whisper-cli.exe",
            "Release/whisper.dll",
            "Release/ggml-cpu-x64.dll",
            "Release/SDL2.dll",
            "Release/vcruntime140.dll",
            "Release/LICENSE.txt",
            "Release/whisper-server.exe",
            "../../whisper.dll",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        let target = temp.path().join("a").join("b");
        unpack(&archive, &target).unwrap();
        let mut names: Vec<_> = fs::read_dir(&target)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "LICENSE.txt",
                "ggml-cpu-x64.dll",
                "vcruntime140.dll",
                "whisper-cli.exe",
                "whisper.dll"
            ]
        );
        assert!(!temp.path().join("whisper.dll").exists());
    }

    #[test]
    fn an_unfinished_setup_does_not_count_as_installed() {
        let temp = tempfile::tempdir().unwrap();
        let directory = engine_directory(temp.path());
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(BINARY), b"x").unwrap();
        let model = model_config::catalog_model("whisper", None).unwrap();
        fs::create_dir_all(temp.path().join("models")).unwrap();
        fs::File::create(temp.path().join("models").join(model.file))
            .unwrap()
            .set_len(model.size)
            .unwrap();
        assert!(!installed(temp.path()));
        fs::write(directory.join("installed.txt"), ENGINE.sha256).unwrap();
        assert!(installed(temp.path()));
    }

    /// RIPLET_TEST_WHISPER is a folder with the archive, the model and an Afrikaans speech.wav.
    #[test]
    #[ignore = "requires Windows, the engine archive, the model and a sample WAV in RIPLET_TEST_WHISPER"]
    fn afrikaans_with_the_real_engine() {
        let source = PathBuf::from(std::env::var_os("RIPLET_TEST_WHISPER").unwrap());
        let cancelled = AtomicBool::new(false);
        // A user name outside the Windows code page must not break the paths.
        let temp = tempfile::Builder::new()
            .prefix("Jürgen Ż ")
            .tempdir()
            .unwrap();
        let directory = engine_directory(temp.path());
        unpack(&source.join(ENGINE.name), &directory).unwrap();
        self_test(&directory, &cancelled).unwrap();
        fs::write(directory.join("installed.txt"), ENGINE.sha256).unwrap();
        let model = model_config::catalog_model("whisper", None).unwrap();
        fs::create_dir_all(temp.path().join("models")).unwrap();
        fs::copy(
            source.join(model.file),
            temp.path().join("models").join(model.file),
        )
        .unwrap();
        let ready = find(temp.path()).unwrap();
        let start = std::time::Instant::now();
        let text = run(&ready, &source.join("speech.wav"), "af-ZA", &cancelled).unwrap();
        println!("{:?} {text}", start.elapsed());
        assert!(text.split_whitespace().count() > 5);
        assert_eq!(fs::read_dir(temp.path().join("models")).unwrap().count(), 1);
    }
}

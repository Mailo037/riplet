//! Downloads the pinned engines for Linux and macOS. Windows does the same in
//! `scripts/setup-runtimes.ps1`. Both write `runtimes.json`, which `model_config.rs` reads.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::{inference, model_config};

pub struct Package {
    /// Below `runtimes`, with the version, so an update never mixes files.
    pub folder: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub binary: &'static str,
}

/// How a graphics card is called by both engines.
pub struct Graphics {
    /// In `nemo-speech doctor` and `llama-server --list-devices`, before the number.
    pub name: &'static str,
    /// For `nemo-speech --device`, before the number.
    pub speech_device: &'static str,
    /// Smaller cards are slower than the processor or run out of memory.
    pub min_memory: u64,
}

/// Both engines for one kind of hardware. List the fastest first and the processor last.
pub struct Pair {
    pub graphics: Option<Graphics>,
    pub speech: Package,
    pub text: Package,
}

fn check(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    Ok(())
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Installs the first pair that works on this computer.
pub fn install(pairs: &[Pair], cpu_only: bool, cancelled: &AtomicBool) -> Result<(), String> {
    let root = model_config::data_directory()
        .ok_or("Cannot locate the data folder.")?
        .join("runtimes");
    fs::create_dir_all(&root).map_err(text)?;
    let mut failure = "Riplet has no engines for this system yet.".to_owned();
    for pair in pairs {
        if cpu_only && pair.graphics.is_some() {
            continue;
        }
        match install_pair(&root, pair, pairs, cancelled) {
            Ok(manifest) => return save(&root, &manifest),
            Err(error) if error == "Cancelled" => return Err(error),
            Err(error) => {
                eprintln!("Engine setup: {error}");
                failure = error;
            }
        }
    }
    Err(failure)
}

fn save(root: &Path, manifest: &serde_json::Value) -> Result<(), String> {
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(text)?;
    file.write_all(&serde_json::to_vec_pretty(manifest).map_err(text)?)
        .map_err(text)?;
    file.persist(root.join("runtimes.json")).map_err(text)?;
    Ok(())
}

fn install_pair(
    root: &Path,
    pair: &Pair,
    all: &[Pair],
    cancelled: &AtomicBool,
) -> Result<serde_json::Value, String> {
    let (speech, cleanup) = std::thread::scope(|scope| {
        let cleanup = scope.spawn(|| install_package(root, &pair.text, cancelled));
        let speech = install_package(root, &pair.speech, cancelled);
        (speech, cleanup.join().expect("engine download panicked"))
    });
    let (speech, mut cleanup) = (speech?, cleanup?);
    let mut doctor = Command::new(&speech);
    let report: serde_json::Value =
        serde_json::from_str(&inference::execute(doctor.args(["--json", "doctor"]), cancelled)?)
            .map_err(|_| "Speech engine failed its self-test.")?;
    if report["features"]["realtime_websocket"] != true {
        return Err("Speech engine failed its self-test.".into());
    }
    let mut manifest = serde_json::json!({ "speech": &speech, "backend": "cpu" });
    if let Some(graphics) = &pair.graphics {
        let (index, name) = card(&report, graphics).ok_or("No suitable graphics card.")?;
        manifest["speech_device"] = format!("{}{index}", graphics.speech_device).into();
        manifest["backend"] = graphics.name.to_lowercase().into();
        manifest["gpu"] = name.clone().into();
        let list = inference::execute(Command::new(&cleanup).arg("--list-devices"), cancelled);
        match list.map(|list| text_device(&list, graphics.name, &name)) {
            Ok(Some(device)) => manifest["text_device"] = device.into(),
            Err(error) if error == "Cancelled" => return Err(error),
            _ => {
                // Speech on the graphics card is still worth it.
                let spare = all.iter().find(|other| other.graphics.is_none());
                let spare = spare.ok_or("No text engine for this graphics card.")?;
                cleanup = install_package(root, &spare.text, cancelled)?;
            }
        }
    }
    if manifest["text_device"].is_null() && !runs(&cleanup) {
        return Err("Text engine failed its self-test.".into());
    }
    manifest["text"] = serde_json::json!(&cleanup);
    Ok(manifest)
}

/// The version goes to the error stream, so only the result counts.
fn runs(binary: &Path) -> bool {
    Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// The number and the name of the card with the most memory.
fn card(report: &serde_json::Value, graphics: &Graphics) -> Option<(u32, String)> {
    if report["driver_runtime_compatible"] != true {
        return None;
    }
    let memory = |device: &serde_json::Value| device["memory_total"].as_u64().unwrap_or(0);
    let device = report["devices"]
        .as_array()?
        .iter()
        .filter(|device| device["type"] == "gpu" && memory(device) >= graphics.min_memory)
        .filter(|device| number(device, graphics.name).is_some())
        .max_by_key(|device| memory(device))?;
    Some((
        number(device, graphics.name)?,
        device["description"].as_str()?.to_owned(),
    ))
}

fn number(device: &serde_json::Value, name: &str) -> Option<u32> {
    device["name"].as_str()?.strip_prefix(name)?.parse().ok()
}

/// `  Vulkan0: NVIDIA GeForce RTX 3060 Ti (8192 MiB, 7900 MiB free)`
fn text_device(list: &str, name: &str, card: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (device, description) = line.trim().split_once(':')?;
        device.strip_prefix(name)?.parse::<u32>().ok()?;
        description
            .trim()
            .starts_with(card)
            .then(|| device.to_owned())
    })
}

/// Returns the program. A finished download is not loaded twice.
fn install_package(
    root: &Path,
    package: &Package,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    let directory = root.join(package.folder);
    let binary = directory.join(package.binary);
    // The marker is written last, so a stopped setup is never mistaken for a finished one.
    let marker = directory.join("installed.txt");
    if binary.is_file() && fs::read_to_string(&marker).is_ok_and(|hash| hash == package.sha256) {
        return Ok(binary);
    }
    let archive = download(root, package, cancelled)?;
    if directory.exists() {
        fs::remove_dir_all(&directory).map_err(text)?;
    }
    let program = Path::new(package.binary)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid engine name.")?;
    unpack(&archive, &directory, program)?;
    if !binary.is_file() {
        return Err("The engine archive has no program.".into());
    }
    fs::write(marker, package.sha256).map_err(text)?;
    Ok(binary)
}

/// Never runs or unpacks a file that does not match its checksum.
fn download(
    root: &Path,
    package: &Package,
    cancelled: &AtomicBool,
) -> Result<tempfile::TempPath, String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(None)
        .build()
        .map_err(text)?;
    let mut response = client
        .get(package.url)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(text)?;
    let mut file = tempfile::Builder::new()
        .suffix(".tar.gz")
        .tempfile_in(root)
        .map_err(text)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    loop {
        check(cancelled)?;
        let count = response.read(&mut buffer).map_err(text)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count]).map_err(text)?;
    }
    if format!("{:x}", hash.finalize()) != package.sha256 {
        return Err("An engine download failed verification.".into());
    }
    Ok(file.into_temp_path())
}

/// Leaves out the top folder of the archive and everything except the program, its libraries
/// and the licences.
pub fn unpack(archive: &Path, directory: &Path, program: &str) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("Could not unpack the speech engine: {error}");
    let file = fs::File::open(archive).map_err(failed)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    fs::create_dir_all(directory).map_err(failed)?;
    for entry in tar.entries().map_err(failed)? {
        let mut entry = entry.map_err(failed)?;
        let path = entry.path().map_err(failed)?.into_owned();
        let inside: PathBuf = path.components().skip(1).collect();
        let Some(name) = inside.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let plain = inside
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
        let library = name.contains(".so") || name.ends_with(".dylib");
        let licence = ["LICENSE", "NOTICE"].iter().any(|word| name.starts_with(word));
        if !plain || !(name == program || library || licence) {
            continue;
        }
        let kind = entry.header().entry_type();
        // Libraries link to their full version next to them, never to another place.
        let sibling = kind.is_symlink()
            && entry
                .link_name()
                .map_err(failed)?
                .is_some_and(|link| link.components().count() == 1 && link.file_name().is_some());
        if !kind.is_file() && !sibling {
            continue;
        }
        let target = directory.join(&inside);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        entry.unpack(&target).map_err(failed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VULKAN: Graphics = Graphics {
        name: "Vulkan",
        speech_device: "vulkan:",
        min_memory: 4 << 30,
    };

    #[test]
    fn the_card_with_the_most_memory_is_used() {
        let device = |name: &str, kind: &str, memory: u64| {
            serde_json::json!({"name": name, "type": kind, "memory_total": memory << 30, "description": format!("Card {name}")})
        };
        let mut report = serde_json::json!({"driver_runtime_compatible": true, "devices": [
            device("CPU", "cpu", 64), device("Vulkan0", "igpu", 32),
            device("Vulkan1", "gpu", 6), device("Vulkan2", "gpu", 8),
        ]});
        assert_eq!(card(&report, &VULKAN), Some((2, "Card Vulkan2".into())));
        report["driver_runtime_compatible"] = false.into();
        assert_eq!(card(&report, &VULKAN), None);
        let list = "Available devices:\n  Vulkan0: Intel (1 MiB)\n  Vulkan1: Card Vulkan2 (8192 MiB)";
        assert_eq!(
            text_device(list, "Vulkan", "Card Vulkan2").as_deref(),
            Some("Vulkan1")
        );
        assert_eq!(text_device("  (none)", "Vulkan", "Card"), None);
    }

    #[test]
    fn only_the_program_and_its_libraries_are_unpacked() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("engine.tar.gz");
        let gzip = flate2::write::GzEncoder::new(
            fs::File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(gzip);
        for name in ["bin/run", "bin/other", "lib/liba.so.1", "LICENSE", "include/a.h"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(1);
            header.set_mode(0o755);
            tar.append_data(&mut header, format!("engine/{name}"), &b"x"[..])
                .unwrap();
        }
        for (name, link) in [("lib/liba.so", "liba.so.1"), ("lib/libb.so", "/etc/passwd")] {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            tar.append_link(&mut header, format!("engine/{name}"), link)
                .unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        let target = temp.path().join("out");
        unpack(&archive, &target, "run").unwrap();
        for (name, there) in [
            ("bin/run", true),
            ("lib/liba.so", true),
            ("LICENSE", true),
            ("bin/other", false),
            ("include/a.h", false),
        ] {
            assert_eq!(target.join(name).exists(), there, "{name}");
        }
        assert!(fs::symlink_metadata(target.join("lib/libb.so")).is_err());
    }

    #[test]
    #[ignore = "downloads both engines into the data folder"]
    fn the_real_engines_install_and_start() {
        crate::platform::install_engines(false, &AtomicBool::new(false)).unwrap();
        let status = crate::runtime::status(&crate::storage::Settings::default());
        println!("{} / {}", status.speech.path, status.text.path);
        assert!(status.speech.available && status.text.available);
        assert!(status.speech.backend.is_some() && status.text.backend.is_some());
    }
}

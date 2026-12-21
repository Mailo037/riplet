use crate::storage::Settings;
use serde::Serialize;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize)]
pub struct EngineStatus {
    pub available: bool,
    pub path: String,
    pub backend: Option<String>,
}
#[derive(Serialize)]
pub struct RuntimeStatus {
    pub speech: EngineStatus,
    pub text: EngineStatus,
}

fn engine(configured: &str, kind: &str) -> EngineStatus {
    let engine = crate::model_config::engine(configured, kind);
    let path = engine.path;
    let mut command = Command::new(&path);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let available = match command.spawn() {
        Ok(mut child) => {
            let _tree = crate::process::ProcessTree::attach(&child);
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(30))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break false;
                    }
                }
            }
        }
        Err(_) => false,
    };
    EngineStatus {
        available,
        backend: engine.backend,
        path: path.to_string_lossy().into_owned(),
    }
}

pub fn text_binary(settings: &Settings) -> std::path::PathBuf {
    let text = std::path::Path::new(&settings.llama_binary);
    match text.file_name().and_then(|name| name.to_str()) {
        Some("llama-cli.exe") => text.with_file_name("llama-server.exe"),
        Some("llama-cli") => text.with_file_name("llama-server"),
        _ => text.to_owned(),
    }
}

pub fn status(settings: &Settings) -> RuntimeStatus {
    let text = text_binary(settings);
    // Starting an engine for the first time can take seconds. Check both together.
    std::thread::scope(|scope| {
        let speech = scope.spawn(|| engine(&settings.asr_binary, "speech"));
        let text = engine(&text.to_string_lossy(), "text");
        RuntimeStatus {
            speech: speech.join().expect("engine check panicked"),
            text,
        }
    })
}

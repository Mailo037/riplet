use serde::{Deserialize, Serialize};

use crate::storage::Settings;

pub const DEFAULT_SPEECH_MODEL_NAME: &str = "nemotron-3.5-asr-streaming-0.6b.q8_0.gguf";
pub const DEFAULT_SPEECH_MODEL_URL: &str = "https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/main/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf";
pub const DEFAULT_SPEECH_MODEL_SIZE: u64 = 742_090_464;
pub const DEFAULT_SPEECH_MODEL_SHA256: &str =
    "3fc991d3badad7277c11030a7519832cddaf2057aafed6d4b25147e953a070b1";
pub const DEFAULT_TEXT_MODEL_NAME: &str = "Qwen3.5-0.8B-Q4_K_M.gguf";
pub const DEFAULT_TEXT_MODEL_URL: &str =
    "https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/main/Qwen3.5-0.8B-Q4_K_M.gguf";
pub const DEFAULT_TEXT_MODEL_SIZE: u64 = 532_517_120;
pub const DEFAULT_TEXT_MODEL_SHA256: &str =
    "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517";

/// A downloadable model with its pinned size and checksum.
pub struct CatalogModel {
    pub id: &'static str,
    pub kind: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const DEFAULT_SPEECH_MODEL_ID: &str = "nemotron-3.5-asr-0.6b";
pub const DEFAULT_TEXT_MODEL_ID: &str = "qwen3.5-0.8b";
pub const WHISPER_MODEL_ID: &str = "fluister-turbo";

/// How a speech model gets its audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechKind {
    /// Hears the microphone directly.
    Live,
    /// Reads finished pieces, see `pieces.rs`.
    Pieces,
    /// Reads the whole recording with another engine, see `whisper.rs`.
    Whisper,
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
}

/// Goes by the file name, so it also works for own files.
pub fn speech_engine(path: &str) -> SpeechKind {
    let name = file_name(path);
    if name.ends_with(".bin") {
        SpeechKind::Whisper
    } else if name.contains("parakeet-tdt") {
        SpeechKind::Pieces
    } else {
        SpeechKind::Live
    }
}

/// The languages a speech model knows, or `None` if it knows everything Riplet offers.
pub fn speech_languages(path: &str) -> Option<&'static [&'static str]> {
    let name = file_name(path);
    if name.contains("parakeet-tdt") && name.contains("v3") {
        // The model also knows Greek, Latvian, Lithuanian, Maltese and Slovenian.
        return Some(&[
            "bg-BG", "hr-HR", "cs-CZ", "da-DK", "nl-NL", "en-US", "et-EE", "fi-FI", "fr-FR",
            "de-DE", "hu-HU", "it-IT", "pl-PL", "pt-BR", "pt-PT", "ro-RO", "ru-RU", "sk-SK",
            "es-ES", "sv-SE", "uk-UA",
        ]);
    }
    ["parakeet", "streaming-en", ".en"]
        .iter()
        .any(|part| name.contains(part))
        .then_some(&["en-US"])
}

pub const CATALOG: &[CatalogModel] = &[
    CatalogModel {
        id: DEFAULT_SPEECH_MODEL_ID,
        kind: "speech",
        label: "Nemotron 3.5 ASR 0.6B",
        detail: "Shows words as you speak",
        file: DEFAULT_SPEECH_MODEL_NAME,
        url: DEFAULT_SPEECH_MODEL_URL,
        size: DEFAULT_SPEECH_MODEL_SIZE,
        sha256: DEFAULT_SPEECH_MODEL_SHA256,
    },
    CatalogModel {
        id: "parakeet-tdt-0.6b-v3",
        kind: "speech",
        label: "Parakeet TDT 0.6B v3",
        detail: "25 European languages, with punctuation",
        file: "parakeet-tdt-0.6b-v3.q8_0.gguf",
        url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3/resolve/main/parakeet-tdt-0.6b-v3.q8_0.gguf",
        size: 713_975_456,
        sha256: "e3880d0aaaaf2c308ea2c35016b2b895c423eb3fda924c1b463d1c19b7f4d32e",
    },
    CatalogModel {
        id: "nemotron-asr-en-0.6b",
        kind: "speech",
        label: "Nemotron English 0.6B",
        detail: "English only, shows words as you speak",
        file: "nemotron-speech-streaming-en-0.6b.q8_0.gguf",
        url: "https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b/resolve/main/nemotron-speech-streaming-en-0.6b.q8_0.gguf",
        size: 699_872_960,
        sha256: "d9a01898d2a611c8764e23a1c2f45e70bbd5a425dc4de93692ac951dd603812d",
    },
    CatalogModel {
        id: "whisper-small",
        kind: "speech",
        label: "Whisper small",
        detail: "All languages, small file, text after you stop",
        file: "ggml-small-q8_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q8_0.bin",
        size: 264_464_607,
        sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
    },
    CatalogModel {
        id: "whisper-large-v3-turbo",
        kind: "speech",
        label: "Whisper large v3 turbo",
        detail: "All languages, slow, text after you stop",
        file: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
    CatalogModel {
        id: DEFAULT_TEXT_MODEL_ID,
        kind: "text",
        label: "Qwen3.5 0.8B",
        detail: "Quick dictation cleanup",
        file: DEFAULT_TEXT_MODEL_NAME,
        url: DEFAULT_TEXT_MODEL_URL,
        size: DEFAULT_TEXT_MODEL_SIZE,
        sha256: DEFAULT_TEXT_MODEL_SHA256,
    },
    CatalogModel {
        id: "qwen3.5-2b",
        kind: "text",
        label: "Qwen3.5 2B",
        detail: "For translation and voice editing",
        file: "Qwen3.5-2B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf",
        size: 1_280_835_840,
        sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
    },
    CatalogModel {
        id: "qwen3.5-4b",
        kind: "text",
        label: "Qwen3.5 4B",
        detail: "More detailed edits",
        file: "Qwen3.5-4B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
        size: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
    CatalogModel {
        id: "qwen3.5-9b",
        kind: "text",
        label: "Qwen3.5 9B",
        detail: "Best quality, needs a strong GPU",
        file: "Qwen3.5-9B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf",
        size: 5_680_522_464,
        sha256: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
    },
    // Extra speech model for languages in `languages::needs_whisper`, run by `whisper.rs`.
    CatalogModel {
        id: WHISPER_MODEL_ID,
        kind: "whisper",
        label: "Fluister turbo",
        detail: "Afrikaans speech recognition",
        file: "ggml-fluister-turbo-q5_0.bin",
        url: "https://github.com/Mailo037/riplet/releases/download/afrikaans-1/ggml-fluister-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "caebedd02f739bb334cfb40f19b5a2cbd5435782ac6e8075bf7114416437d7e3",
    },
];

/// The folder that holds Riplet's models and engines.
pub fn data_directory() -> Option<std::path::PathBuf> {
    let base = crate::platform::data_home()?;
    // On Android every app has a folder of its own.
    Some(if crate::platform::PHONE { base } else { base.join("app.riplet.desktop") })
}

/// Look up a catalog model; `None` selects the default model for `kind`.
pub fn catalog_model(kind: &str, id: Option<&str>) -> Result<&'static CatalogModel, String> {
    let id = match (kind, id) {
        (_, Some(id)) => id,
        ("speech", None) => DEFAULT_SPEECH_MODEL_ID,
        ("text", None) => DEFAULT_TEXT_MODEL_ID,
        ("whisper", None) => WHISPER_MODEL_ID,
        _ => return Err("Unknown model kind; expected 'speech' or 'text'".into()),
    };
    CATALOG
        .iter()
        .find(|model| model.id == id && model.kind == kind)
        .ok_or_else(|| format!("Unknown {kind} model: {id}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelStatus {
    pub speech: bool,
    pub text: bool,
}

// Check the GGUF signature; downloaded models additionally require a full checksum.
pub fn path_status(path: Option<&str>) -> bool {
    use std::io::Read;
    path.filter(|value| !value.trim().is_empty())
        .is_some_and(|value| {
            let mut header = [0u8; 4];
            std::fs::File::open(value)
                .is_ok_and(|mut file| file.read_exact(&mut header).is_ok() && &header == b"GGUF")
        })
}

/// Whisper models have a file format of their own.
fn whisper_status(path: &str) -> bool {
    use std::io::Read;
    let mut header = [0u8; 4];
    std::fs::File::open(path)
        .is_ok_and(|mut file| file.read_exact(&mut header).is_ok() && &header == b"lmgg")
}

pub fn model_status(settings: &Settings) -> ModelStatus {
    ModelStatus {
        speech: settings.speech_server.on
            || match settings.speech_model_path.as_deref() {
                Some(path) if speech_engine(path) == SpeechKind::Whisper => whisper_status(path),
                path => path_status(path),
            },
        text: settings.text_server.on || path_status(settings.text_model_path.as_deref()),
    }
}

/// Whether the text model can turn spoken lists into written ones. In tests Qwen3.5 0.8B and 2B
/// got worse with these instructions, and 4B followed them. Servers usually run larger models.
pub fn writes_lists(settings: &Settings) -> bool {
    settings.text_server.on
        || settings
            .text_model_path
            .as_deref()
            .and_then(|path| std::fs::metadata(path).ok())
            .is_some_and(|file| file.len() >= 2_000_000_000)
}

/// Prefer the first installed larger local model for translation. The small
/// 0.8B model is intentionally kept for quick cleanup and is weak at this task.
pub fn preferred_translation_model(settings: &Settings) -> Option<String> {
    let current = settings.text_model_path.as_deref()?;
    let current_name = std::path::Path::new(current)
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase();
    if !current_name.contains("0.8b") {
        return None;
    }
    let directory = std::path::Path::new(current).parent()?;
    ["qwen3.5-2b", "qwen3.5-4b", "qwen3.5-9b"]
        .into_iter()
        .filter_map(|id| {
            catalog_model("text", Some(id))
                .ok()
                .map(|model| (directory.join(model.file), model.size))
        })
        .find(|(path, size)| {
            std::fs::metadata(path).is_ok_and(|meta| {
                meta.is_file()
                    && meta.len() == *size
                    && path_status(path.to_str())
            })
        })
        .map(|(path, _)| path.to_string_lossy().into_owned())
}

/// The settings for writing prompts. A model of their own also wins over a server, because the
/// person picked it only for this. If its file is gone, the text cleanup does the work.
pub fn for_prompts(settings: &Settings) -> Settings {
    let mut selected = settings.clone();
    if let Some(path) = settings
        .prompt_model_path
        .as_deref()
        .filter(|path| path_status(Some(path)))
    {
        selected.text_model_path = Some(path.to_owned());
        selected.text_server.on = false;
    }
    selected
}

#[derive(Debug)]
pub struct Engine {
    pub path: std::path::PathBuf,
    pub device: Option<String>,
    pub backend: Option<String>,
}

impl Engine {
    pub fn command(&self) -> std::process::Command {
        std::process::Command::new(&self.path)
    }
    pub fn select_device(&self, command: &mut std::process::Command) {
        if let Some(device) = &self.device {
            command.arg("--device").arg(device);
        }
    }
    /// Lets Nemotron hear half a second more before it settles on a word. The engine's own
    /// 0.16 seconds confuse similar words, and 1.12 seconds were slower but no better.
    /// Own engines can be too old for this option, and own models may not support the value.
    pub fn listen_ahead(&self, command: &mut std::process::Command, model: &str) {
        if self.backend.is_some() && file_name(model).contains("nemotron") {
            command.args(["--asr.streaming.rnnt_right_context", "6"]);
        }
    }
}

pub fn engine(configured: &str, kind: &str) -> Engine {
    if let Some(engine) = crate::platform::bundled_engine(kind) {
        return engine;
    }
    let custom = Engine {
        path: configured.into(),
        device: None,
        backend: None,
    };
    if !matches!(
        (kind, configured),
        ("speech", "nemo-speech" | "nemo-speech.exe")
            | ("text", "llama-server" | "llama-server.exe")
    ) {
        return custom;
    }
    let Some(root) = data_directory().map(|data| data.join("runtimes")) else {
        return custom;
    };
    let Some(manifest) = std::fs::read(root.join("runtimes.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    else {
        return custom;
    };
    let Some(path) = manifest[kind].as_str().map(std::path::PathBuf::from) else {
        return custom;
    };
    let (Ok(root), Ok(path)) = (root.canonicalize(), path.canonicalize()) else {
        return custom;
    };
    if !path.starts_with(root) || !path.is_file() {
        return custom;
    }
    let device = manifest[format!("{kind}_device")]
        .as_str()
        .filter(|value| {
            let prefixes: &[&str] = if kind == "speech" {
                &["vulkan:", "metal:"]
            } else {
                &["CUDA", "Vulkan", "MTL"]
            };
            prefixes
                .iter()
                .find_map(|prefix| value.strip_prefix(prefix))
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .map(str::to_owned);
    let backend = if let Some(device) = &device {
        let api = if device.starts_with("CUDA") {
            "CUDA"
        } else if device.starts_with("metal") || device.starts_with("MTL") {
            "Metal"
        } else {
            "Vulkan"
        };
        manifest["gpu"]
            .as_str()
            .map(|name| format!("{api} \u{b7} {name}"))
    } else {
        Some("CPU".to_string())
    };
    Engine {
        path,
        device,
        backend,
    }
}

pub fn bundled_models(dir: &std::path::Path) -> Option<(String, String)> {
    let installed = |kind, id| {
        let model = catalog_model(kind, id).ok()?;
        let path = dir.join(model.file);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() != model.size || !path_status(path.to_str()) {
            return None;
        }
        Some(path.to_string_lossy().into_owned())
    };
    // Keep an earlier preinstalled pair usable even before the first settings save.
    Some((
        installed("speech", None)?,
        installed("text", None).or_else(|| installed("text", Some("qwen3.5-2b")))?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lookups_respect_kind_and_defaults() {
        assert_eq!(
            catalog_model("text", None).unwrap().id,
            DEFAULT_TEXT_MODEL_ID
        );
        assert_eq!(
            catalog_model("speech", None).unwrap().id,
            DEFAULT_SPEECH_MODEL_ID
        );
        assert_eq!(
            catalog_model("text", Some("qwen3.5-2b")).unwrap().size,
            1_280_835_840
        );
        assert_eq!(catalog_model("text", None).unwrap().size, 532_517_120);
        assert!(catalog_model("speech", Some("qwen3.5-2b")).is_err());
        assert!(catalog_model("text", Some("../evil")).is_err());
        for model in CATALOG {
            let source = if model.kind == "whisper" {
                "https://github.com/Mailo037/riplet/releases/download/"
            } else {
                "https://huggingface.co/"
            };
            assert!(model.url.starts_with(source) && model.url.ends_with(model.file));
            assert_eq!(model.sha256.len(), 64);
        }
    }

    #[test]
    fn preinstalled_pair_requires_both_files_and_respects_saved_choices() {
        use std::{fs::File, io::Write};
        let temp = tempfile::tempdir().unwrap();
        let models = temp.path().join("models");
        std::fs::create_dir(&models).unwrap();
        for kind in ["speech", "text"] {
            assert!(bundled_models(&models).is_none());
            let model = catalog_model(kind, None).unwrap();
            let mut f = File::create(models.join(model.file)).unwrap();
            f.write_all(b"GGUF").unwrap();
            f.set_len(model.size).unwrap();
        }
        let db = crate::storage::Storage::open(&temp.path().join("riplet.sqlite")).unwrap();
        let initial = db.get_settings().unwrap();
        assert_eq!(
            initial.text_model_path.unwrap(),
            models.join(DEFAULT_TEXT_MODEL_NAME).to_string_lossy()
        );
        // An older installation may have only the former 2B default.
        let previous = catalog_model("text", Some("qwen3.5-2b")).unwrap();
        let old_path = models.join(previous.file);
        std::fs::rename(models.join(DEFAULT_TEXT_MODEL_NAME), &old_path).unwrap();
        File::options()
            .write(true)
            .open(&old_path)
            .unwrap()
            .set_len(previous.size)
            .unwrap();
        assert_eq!(
            db.get_settings().unwrap().text_model_path.unwrap(),
            old_path.to_string_lossy()
        );
        let mut custom = Settings::default();
        custom.speech_model_path = Some("custom.gguf".into());
        db.save_settings(custom.clone()).unwrap();
        assert_eq!(db.get_settings().unwrap(), custom);
    }

    #[test]
    fn prompts_use_their_own_model_only_if_it_is_there() {
        let temp = tempfile::tempdir().unwrap();
        let own = temp.path().join("own.gguf");
        let path = own.to_string_lossy().into_owned();
        let mut settings = Settings::default();
        settings.text_model_path = Some("cleanup.gguf".into());
        settings.text_server.on = true;
        assert_eq!(for_prompts(&settings), settings);
        settings.prompt_model_path = Some(path.clone());
        assert_eq!(for_prompts(&settings), settings);
        std::fs::write(&own, b"GGUF").unwrap();
        let selected = for_prompts(&settings);
        assert_eq!(selected.text_model_path, Some(path));
        assert!(!selected.text_server.on && settings.text_server.on);
    }

    #[test]
    fn translation_prefers_an_installed_larger_model() {
        use std::fs::File;
        let temp = tempfile::tempdir().unwrap();
        let small = temp.path().join(DEFAULT_TEXT_MODEL_NAME);
        std::fs::write(&small, b"GGUF").unwrap();
        File::options().write(true).open(&small).unwrap().set_len(DEFAULT_TEXT_MODEL_SIZE).unwrap();
        let larger_model = catalog_model("text", Some("qwen3.5-2b")).unwrap();
        let larger = temp.path().join(larger_model.file);
        std::fs::write(&larger, b"GGUF").unwrap();
        File::options().write(true).open(&larger).unwrap().set_len(larger_model.size).unwrap();
        let mut settings = Settings::default();
        settings.text_model_path = Some(small.to_string_lossy().into_owned());
        assert_eq!(
            preferred_translation_model(&settings),
            Some(larger.to_string_lossy().into_owned())
        );
        settings.text_model_path = Some(larger.to_string_lossy().into_owned());
        assert_eq!(preferred_translation_model(&settings), None);
    }

    #[test]
    fn only_nemotron_in_the_managed_engine_listens_further_ahead() {
        let arguments = |backend: Option<&str>, model: &str| {
            let engine = Engine {
                path: "nemo-speech".into(),
                device: None,
                backend: backend.map(str::to_owned),
            };
            let mut command = engine.command();
            engine.listen_ahead(&mut command, model);
            command.get_args().count()
        };
        for model in CATALOG.iter().filter(|model| model.kind == "speech") {
            let live = speech_engine(model.file) == SpeechKind::Live;
            assert_eq!(arguments(Some("vulkan"), model.file), if live { 2 } else { 0 });
            assert_eq!(arguments(None, model.file), 0);
        }
        assert_eq!(arguments(Some("vulkan"), "C:/nemotron/own.gguf"), 0);
    }

    #[test]
    fn every_speech_model_has_its_engine_and_languages() {
        let of = |id| catalog_model("speech", Some(id)).unwrap().file;
        let nemotron = of(DEFAULT_SPEECH_MODEL_ID);
        assert_eq!(speech_engine(nemotron), SpeechKind::Live);
        assert_eq!(speech_languages(nemotron), None);
        let parakeet = format!("C:\\models\\{}", of("parakeet-tdt-0.6b-v3"));
        assert_eq!(speech_engine(&parakeet), SpeechKind::Pieces);
        let languages = speech_languages(&parakeet).unwrap();
        assert!(languages.contains(&"de-DE") && !languages.contains(&"ja-JP"));
        assert!(languages.iter().all(|code| crate::languages::supported(code)));
        assert_eq!(speech_engine(of("nemotron-asr-en-0.6b")), SpeechKind::Live);
        assert_eq!(speech_languages(of("nemotron-asr-en-0.6b")), Some(&["en-US"][..]));
        for id in ["whisper-small", "whisper-large-v3-turbo"] {
            assert_eq!(speech_engine(of(id)), SpeechKind::Whisper);
            assert_eq!(speech_languages(of(id)), None);
        }
    }

    #[test]
    fn missing_or_unset_models_are_unavailable() {
        assert!(!path_status(None));
        assert!(!path_status(Some("  ")));
        assert_eq!(
            model_status(&Settings::default()),
            ModelStatus {
                speech: false,
                text: false
            }
        );
    }
}

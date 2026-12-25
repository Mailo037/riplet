mod audio;
#[cfg_attr(mobile, allow(dead_code))]
mod dock;
mod downloader;
#[cfg_attr(any(windows, mobile), allow(dead_code))]
mod engines;
mod inference;
mod languages;
mod lists;
mod model_config;
mod numbers;
mod phase;
mod pieces;
mod platform;
mod prompt;
mod remote;
mod retention;
mod runtime;
#[cfg_attr(mobile, allow(dead_code))]
mod scratchpad;
mod secrets;
mod shell;
mod sounds;
mod spacing;
mod spelling;
mod storage;
mod streaming;
mod whisper;
#[cfg_attr(mobile, allow(dead_code))]
mod words;
mod workflow;

use audio::Capture;
use dock::Dock;
use inference::{LlamaServer, NemoSpeech, SpeechEngine, TextEngine};
use phase::Phase;
use serde::Serialize;
use shell::Shell;
use sounds::Sound;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use storage::{DictionaryEntry, HistoryEntry, Settings, Storage};
use tauri::{Emitter, Manager as TauriManager};

#[derive(Clone, Serialize)]
struct Snapshot {
    phase: Phase,
    raw_transcript: String,
    final_text: String,
    error: Option<String>,
    paused: bool,
    mode: String,
    /// This dictation becomes a prompt for an AI.
    prompt: bool,
    style: String,
    review: Option<workflow::Review>,
    words: streaming::Words,
    /// The Scratchpad window shows this dictation itself, so the pill stays at rest.
    in_scratchpad: bool,
    /// A shortcut dictation (or a retry from the bar), until its result is dismissed.
    #[serde(skip)]
    #[cfg_attr(mobile, allow(dead_code))]
    bar_session: bool,
    #[serde(skip)]
    task: workflow::Task,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            raw_transcript: String::new(),
            final_text: String::new(),
            error: None,
            paused: false,
            mode: "dictate".into(),
            prompt: false,
            style: String::new(),
            review: None,
            words: Default::default(),
            in_scratchpad: false,
            bar_session: false,
            task: workflow::Task::Dictate,
        }
    }
}

/// Stop both idle engines before their files or settings change.
fn release_engines() {
    streaming::release_warm_server();
    inference::release_warm_text();
}

#[cfg_attr(mobile, allow(dead_code))]
struct DictationManager {
    controls: Mutex<()>,
    settings_lock: Mutex<()>,
    generation: AtomicU64,
    storage: Storage,
    snapshot: Mutex<Snapshot>,
    capture: Mutex<Option<Capture>>,
    speech: Mutex<Option<streaming::SpeechStream>>,
    /// Text engine that loads while the user is speaking.
    text: Mutex<Option<inference::TextPreload>>,
    session_settings: Mutex<Option<Settings>>,
    target: Mutex<isize>,
    cancelled: Arc<AtomicBool>,
    worker_running: AtomicBool,
    download_cancelled: Arc<AtomicBool>,
    download_in_progress: Mutex<bool>,
    overlay_over_fullscreen: AtomicBool,
    overlay_shortcut_only: AtomicBool,
    /// Width and height of the pill as it is drawn now.
    overlay_area: Mutex<(f64, f64)>,
    overlay_dock: Mutex<Dock>,
    overlay_dragging: AtomicBool,
}
/// Set by the first caller. On a phone the keyboard can be there before the app.
static SHARED: Mutex<Option<Arc<DictationManager>>> = Mutex::new(None);

impl DictationManager {
    /// The one dictation of this program, with its history and settings.
    fn shared(data: &std::path::Path) -> Result<Arc<Self>, String> {
        let mut shared = SHARED.lock().map_err(|e| e.to_string())?;
        if let Some(manager) = shared.as_ref() {
            return Ok(manager.clone());
        }
        let manager = Arc::new(Self::open(data)?);
        let engines = manager.clone();
        std::thread::spawn(move || watch_engines(&engines));
        *shared = Some(manager.clone());
        Ok(manager)
    }
    fn open(data: &std::path::Path) -> Result<Self, String> {
        let storage = Storage::open(&data.join("riplet.sqlite"))?;
        storage.end_draft(true)?;
        #[cfg(debug_assertions)]
        storage.seed_demo_data()?;
        let settings = storage.get_settings()?;
        Ok(Self {
            controls: Mutex::new(()),
            settings_lock: Mutex::new(()),
            generation: AtomicU64::new(0),
            storage,
            snapshot: Mutex::new(Snapshot::default()),
            capture: Mutex::new(None),
            speech: Mutex::new(None),
            text: Mutex::new(None),
            session_settings: Mutex::new(None),
            target: Mutex::new(0),
            cancelled: Arc::new(AtomicBool::new(false)),
            worker_running: AtomicBool::new(false),
            download_cancelled: Arc::new(AtomicBool::new(false)),
            download_in_progress: Mutex::new(false),
            overlay_over_fullscreen: AtomicBool::new(settings.overlay_over_fullscreen),
            overlay_shortcut_only: AtomicBool::new(settings.overlay_shortcut_only),
            overlay_area: Mutex::new((64.0, 24.0)),
            overlay_dock: Mutex::new(settings.bar_dock()),
            overlay_dragging: AtomicBool::new(false),
        })
    }
    fn overlay_dock(&self) -> Dock {
        self.overlay_dock
            .lock()
            .map(|dock| *dock)
            .unwrap_or_default()
    }
    fn set_overlay_dock(&self, dock: Dock) -> Result<(), String> {
        *self.overlay_dock.lock().map_err(|e| e.to_string())? = dock;
        Ok(())
    }
    fn publish(&self, app: &impl Shell) {
        if let Ok(snapshot) = self.snapshot.lock().map(|s| s.clone()) {
            platform::set_recording(matches!(snapshot.phase, Phase::Starting | Phase::Recording));
            let status = match snapshot.phase {
                Phase::Idle => "Ready",
                Phase::Starting => "Starting",
                Phase::Recording if snapshot.paused => "Paused",
                Phase::Recording => "Recording",
                Phase::FinalizingAsr | Phase::Refining => "Processing",
                Phase::Inserting => "Inserting",
                Phase::Completed if snapshot.review.is_some() => "Review pending",
                Phase::Completed => "Ready",
                Phase::Cancelled => "Cancelled",
                Phase::Error => "Error",
            };
            app.show_status(status);
            app.send("dictation-state", snapshot);
        }
    }
    fn transition(&self, app: &impl Shell, next: Phase) -> Result<(), String> {
        self.snapshot
            .lock()
            .map_err(|e| e.to_string())?
            .phase
            .transition(next)?;
        self.publish(app);
        Ok(())
    }
    fn play(&self, sound: Sound) {
        if self.storage.get_settings().is_ok_and(|s| s.sounds) {
            sounds::play(sound);
        }
    }
    fn fail(&self, app: &impl Shell, message: String) {
        eprintln!("Riplet dictation: {message}");
        if let Ok(mut text) = self.text.lock() {
            text.take();
        }
        if let Ok(mut snapshot) = self.snapshot.lock() {
            if snapshot.phase.can_transition(Phase::Error) {
                let _ = snapshot.phase.transition(Phase::Error);
            }
            if snapshot.mode == "dictate" && !matches!(snapshot.phase, Phase::Cancelled) {
                if let Err(error) = self.storage.end_draft(true) {
                    eprintln!("Unfinished dictation: {error}");
                }
            }
            snapshot.error = Some(message);
            snapshot.task = workflow::Task::Dictate;
            snapshot.paused = false;
        }
        self.publish(app);
        self.play(Sound::Error);
    }
    fn start(
        self: &Arc<Self>,
        app: &impl Shell,
        target: isize,
        settings: Settings,
        bar_session: bool,
    ) -> Result<(), String> {
        if self.worker_running.load(Ordering::Acquire) {
            return Err("The previous dictation is stopping. Try again shortly.".into());
        }
        // Asks the main thread, so it must not hold the snapshot.
        let in_scratchpad = app.is_scratchpad(target);
        {
            let mut state = self.snapshot.lock().map_err(|e| e.to_string())?;
            if matches!(
                state.phase,
                Phase::Completed | Phase::Cancelled | Phase::Error
            ) {
                state.phase.transition(Phase::Idle)?;
            }
            state.phase.transition(Phase::Starting)?;
            state.raw_transcript.clear();
            state.final_text.clear();
            state.error = None;
            state.paused = false;
            state.review = None;
            state.words = Default::default();
            state.prompt = false;
            state.in_scratchpad = in_scratchpad;
            state.bar_session = bar_session;
        }
        self.cancelled.store(false, Ordering::Release);
        *self.target.lock().map_err(|e| e.to_string())? = target;
        if !self.overlay_shortcut_only.load(Ordering::Relaxed) {
            app.show_bar();
        }
        self.publish(app);
        *self.session_settings.lock().map_err(|e| e.to_string())? = Some(settings.clone());
        let capture =
            match Capture::start_with_duck(settings.microphone.as_deref(), settings.duck_audio) {
                Ok(capture) => capture,
                Err(error) => {
                    self.fail(app, error.clone());
                    return Err(error);
                }
            };
        if self.cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let feed = capture.feed();
        *self.capture.lock().map_err(|e| e.to_string())? = Some(capture);
        self.transition(app, Phase::Recording)?;
        self.play(Sound::Start);
        let preload = {
            let state = self.snapshot.lock().map_err(|e| e.to_string())?;
            workflow::preload_text(&settings, &state.task, &state.style)
        };
        *self.text.lock().map_err(|e| e.to_string())? = preload;
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let partial_manager = self.clone();
        let partial_app = app.clone();
        let words_manager = self.clone();
        let words_app = app.clone();
        let language = settings.language.clone();
        let mut saved = std::time::Instant::now();
        *self.speech.lock().map_err(|e| e.to_string())? = Some(streaming::SpeechStream::start(
            settings,
            feed,
            self.cancelled.clone(),
            move |words| {
                if words_manager.generation.load(Ordering::Acquire) != generation {
                    return;
                }
                if let Ok(mut state) = words_manager.snapshot.lock() {
                    if state.words == words {
                        return;
                    }
                    state.words = words;
                }
                words_manager.publish(&words_app);
            },
            move |text| {
                if partial_manager.generation.load(Ordering::Acquire) != generation {
                    return;
                }
                if let Ok(mut state) = partial_manager.snapshot.lock() {
                    if state.raw_transcript == text {
                        return;
                    }
                    if partial_manager.generation.load(Ordering::Acquire) != generation {
                        return;
                    }
                    if state.mode == "dictate"
                        && !text.trim().is_empty()
                        && saved.elapsed() >= Duration::from_secs(10)
                    {
                        if let Err(error) = partial_manager.storage.checkpoint(&language, &text) {
                            eprintln!("Could not save an unfinished dictation: {error}");
                        }
                        saved = std::time::Instant::now();
                    }
                    state.raw_transcript = text;
                }
                partial_manager.publish(&partial_app);
            },
        ));
        let manager = self.clone();
        let app = app.clone();
        std::thread::spawn(move || loop {
            // Short enough that the sound wave follows the voice.
            std::thread::sleep(Duration::from_millis(50));
            if manager.generation.load(Ordering::Acquire) != generation {
                break;
            }
            let reading = manager.capture.lock().ok().and_then(|capture| {
                capture.as_ref().map(|capture| {
                    (
                        capture.level(),
                        capture.reached_limit(),
                        capture.device_error(),
                    )
                })
            });
            if let Some((level, reached_limit, error)) = reading {
                let speech_finished = manager.speech.lock().is_ok_and(|speech| {
                    speech
                        .as_ref()
                        .is_some_and(streaming::SpeechStream::is_finished)
                });
                if speech_finished {
                    let _ = manager.stop_if_generation(&app, generation);
                    break;
                }
                if let Some(error) = error {
                    // Finish with everything that was heard until now.
                    eprintln!("Microphone lost: {error}");
                    let _ = manager.stop_if_generation(&app, generation);
                    break;
                }
                if reached_limit {
                    let _ = manager.stop_if_generation(&app, generation);
                    break;
                }
                // Meter ticks must not resend a growing transcript to every window.
                app.send("microphone-level", level);
            } else {
                break;
            }
        });
        Ok(())
    }
    fn stop(self: &Arc<Self>, app: &impl Shell) -> Result<(), String> {
        self.snapshot.lock().map_err(|e| e.to_string())?.paused = false;
        self.transition(app, Phase::FinalizingAsr)?;
        let capture = self
            .capture
            .lock()
            .map_err(|e| e.to_string())?
            .take()
            .ok_or("The microphone has stopped.")?;
        self.worker_running.store(true, Ordering::Release);
        let manager = self.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let result = manager.process_capture(&app, capture);
            if let Err(error) = result {
                if error != "Cancelled" {
                    manager.fail(&app, error);
                }
            }
            manager.worker_running.store(false, Ordering::Release);
        });
        Ok(())
    }
    fn stop_if_generation(
        self: &Arc<Self>,
        app: &impl Shell,
        generation: u64,
    ) -> Result<(), String> {
        let _controls = self.controls.lock().map_err(|e| e.to_string())?;
        if self.generation.load(Ordering::Acquire) == generation
            && self.snapshot.lock().map_err(|e| e.to_string())?.phase == Phase::Recording
        {
            self.stop(app)?;
        }
        Ok(())
    }
    fn process_capture(&self, app: &impl Shell, capture: Capture) -> Result<(), String> {
        let speech = self
            .speech
            .lock()
            .map_err(|e| e.to_string())?
            .take()
            .ok_or("The local speech worker is unavailable.")?;
        let (feed, lost) = capture.finish()?;
        if self.cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        // Only now, so the microphone does not hear it.
        self.play(if lost { Sound::Error } else { Sound::Stop });
        if lost {
            self.snapshot.lock().map_err(|e| e.to_string())?.error =
                Some("The microphone was disconnected. Everything before that is kept.".into());
        }
        // Commit immediately. The same PCM can be saved for playback or recovery.
        let result = speech.finish();
        let rate = feed.sample_rate;
        let samples = feed.into_samples()?;
        let settings = self
            .session_settings
            .lock()
            .map_err(|e| e.to_string())?
            .take()
            .ok_or("Dictation settings are unavailable.")?;
        let transcript = match result {
            Ok(transcript) => transcript,
            Err(mut error) => {
                if error != "Cancelled"
                    && !self.cancelled.load(Ordering::Acquire)
                    && self.snapshot.lock().map_err(|e| e.to_string())?.mode == "dictate"
                {
                    let directory = app.data_directory()?.join("failed-recordings");
                    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
                    let destination = directory.join(format!("{}.wav", uuid::Uuid::new_v4()));
                    let audio =
                        tempfile::NamedTempFile::new_in(&directory).map_err(|e| e.to_string())?;
                    audio::write_wav(audio.path(), &samples, rate)?;
                    audio.persist(&destination).map_err(|e| e.to_string())?;
                    eprintln!("Recording retained for recovery: {}", destination.display());
                    error.push_str(" Your recording is in History.");
                    let partial = self
                        .snapshot
                        .lock()
                        .map_err(|e| e.to_string())?
                        .raw_transcript
                        .clone();
                    if !partial.trim().is_empty() {
                        self.storage.commit_draft(
                            &settings.language,
                            &partial,
                            "transcription_failed",
                        )?;
                    }
                }
                return Err(error);
            }
        };
        self.process_text(app, transcript, settings, Some((samples, rate)))
    }
    fn cancel(&self, app: &impl Shell) -> Result<(), String> {
        let _controls = self.controls.lock().map_err(|e| e.to_string())?;
        let mut state = self.snapshot.lock().map_err(|e| e.to_string())?;
        if state.phase == Phase::Inserting {
            return Err("Text insertion has already started.".into());
        }
        if !state.phase.can_transition(Phase::Cancelled) {
            return Ok(());
        }
        self.cancelled.store(true, Ordering::Release);
        self.generation.fetch_add(1, Ordering::AcqRel);
        state.phase.transition(Phase::Cancelled)?;
        state.paused = false;
        state.task = workflow::Task::Dictate;
        state.raw_transcript.clear();
        drop(state);
        let capture = self.capture.lock().map_err(|e| e.to_string())?.take();
        if capture.is_some() {
            drop(capture);
            self.play(Sound::Stop);
        }
        self.speech.lock().map_err(|e| e.to_string())?.take();
        self.text.lock().map_err(|e| e.to_string())?.take();
        self.publish(app);
        self.storage.end_draft(false)?;
        Ok(())
    }
    fn toggle(self: &Arc<Self>, app: &impl Shell, target: isize) -> Result<(), String> {
        self.handle(app, platform::Action::Toggle(target))
    }
}

#[tauri::command]
async fn download_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    kind: String,
    model: Option<String>,
    for_prompts: Option<bool>,
) -> Result<String, String> {
    let manager = state.inner().clone();
    {
        let mut running = manager
            .download_in_progress
            .lock()
            .map_err(|e| e.to_string())?;
        if *running {
            return Err("A model download is already running.".into());
        }
        *running = true;
    }
    manager.download_cancelled.store(false, Ordering::Release);
    let worker = manager.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| {
            let data = app
                .path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())?;
            let model = model.as_deref();
            let file = model_config::catalog_model(&kind, model)?.file;
            let cancelled = &worker.download_cancelled;
            let _working = platform::KeepWorking::start();
            let path = if model_config::speech_engine(file) == model_config::SpeechKind::Whisper {
                whisper::install(&app, &data, &kind, model, cancelled)?
            } else {
                downloader::download(&kind, model, &data.join("models"), cancelled, &app)?
            };
            // This one is only for some languages and does not replace the selected model.
            if kind == "whisper" {
                return Ok(String::new());
            }
            let _guard = worker.settings_lock.lock().map_err(|e| e.to_string())?;
            let mut settings = worker.storage.get_settings()?;
            match kind.as_str() {
                "speech" => settings.speech_model_path = Some(path.to_string_lossy().into_owned()),
                "text" if for_prompts == Some(true) => {
                    settings.prompt_model_path = Some(path.to_string_lossy().into_owned())
                }
                "text" => settings.text_model_path = Some(path.to_string_lossy().into_owned()),
                _ => return Err("Unknown model kind.".into()),
            }
            worker.storage.save_settings(settings)?;
            if kind == "speech" {
                streaming::release_warm_server();
            } else {
                inference::release_warm_text();
            }
            let _ = app.emit("settings-changed", ());
            Ok::<_, String>(path.to_string_lossy().into_owned())
        })();
        if let Ok(mut running) = worker.download_in_progress.lock() {
            *running = false;
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn cancel_model_download(state: tauri::State<'_, Arc<DictationManager>>) {
    state.download_cancelled.store(true, Ordering::Release);
}

#[tauri::command]
async fn get_runtime_status(
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<runtime::RuntimeStatus, String> {
    let settings = state.storage.get_settings()?;
    tauri::async_runtime::spawn_blocking(move || runtime::status(&settings))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_local_runtimes(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    cpu_only: Option<bool>,
    pair: Option<bool>,
) -> Result<Option<[String; 2]>, String> {
    let manager = state.inner().clone();
    {
        let mut running = manager
            .download_in_progress
            .lock()
            .map_err(|e| e.to_string())?;
        if *running {
            return Err("Finish the current download before installing engines.".into());
        }
        manager.download_cancelled.store(false, Ordering::Release);
        *running = true;
    }
    let worker = manager.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let cancelled = &worker.download_cancelled;
        let settings = worker.storage.get_settings()?;
        let current = runtime::status(&settings);
        let setup = pair.unwrap_or(false);
        if !setup || !current.speech.available || !current.text.available {
            release_engines();
            platform::install_engines(cpu_only.unwrap_or(false), cancelled).map_err(|error| {
                eprintln!("Engine setup: {error}");
                // On a phone there is no download that could fail.
                if error == "Cancelled" || platform::PHONE {
                    error
                } else {
                    "Engine setup failed. Check your connection or try CPU only.".into()
                }
            })?;
            let status = runtime::status(&settings);
            if !status.speech.available || !status.text.available {
                return Err(
                    "Check the engine paths under Own files. Riplet kept your custom paths.".into(),
                );
            }
        }
        if !setup {
            return Ok(None);
        }
        let dir = app
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("models");
        let _working = platform::KeepWorking::start();
        let download = |kind| {
            downloader::download(kind, None, &dir, cancelled, &app)
                .map(|p| p.to_string_lossy().into_owned())
        };
        // Saved here, because the window can be closed by now. Own models stay until the window says so.
        let use_model = |speech: bool, path: &str| {
            let _guard = worker.settings_lock.lock().map_err(|e| e.to_string())?;
            let mut settings = worker.storage.get_settings()?;
            let status = model_config::model_status(&settings);
            if speech && !status.speech {
                settings.speech_model_path = Some(path.to_owned());
            } else if !speech && !status.text {
                settings.text_model_path = Some(path.to_owned());
            } else {
                return Ok(());
            }
            worker.storage.save_settings(settings)?;
            let _ = app.emit("settings-changed", ());
            Ok::<_, String>(())
        };
        let mut setup = downloader::PairSetup::start(&app);
        // Dictating works as soon as this one is there, only without the cleanup.
        let paths = download("speech").and_then(|speech| {
            use_model(true, &speech)?;
            let text = download("text")?;
            use_model(false, &text)?;
            Ok([speech, text])
        });
        if cancelled.load(Ordering::Acquire) {
            setup.result = "cancelled";
            return Err("Cancelled".into());
        }
        let paths = paths?;
        setup.result = "complete";
        Ok(Some(paths))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    if let Ok(mut running) = manager.download_in_progress.lock() {
        *running = false;
    }
    result
}
#[tauri::command]
fn get_snapshot(state: tauri::State<'_, Arc<DictationManager>>) -> Result<Snapshot, String> {
    state
        .snapshot
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn toggle_dictation(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    // Frontend buttons focus Riplet, so they can only create a copyable preview.
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.handle(&app, platform::Action::Preview))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct MicrophoneTest {
    peak: f32,
    audio_detected: bool,
}

#[tauri::command]
async fn test_microphone(
    app: tauri::AppHandle,
    microphone: Option<String>,
) -> Result<MicrophoneTest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let capture = Capture::start(microphone.as_deref())?;
        let mut peak = 0.0f32;
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(error) = capture.device_error() {
                return Err(format!("Microphone stopped: {error}"));
            }
            let level = capture.level();
            peak = peak.max(level);
            // The introduction shows the voice while it listens.
            let _ = app.emit_to("main", "microphone-level", level);
        }
        Ok(MicrophoneTest {
            peak,
            audio_detected: peak > 0.012,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cancel_dictation(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.cancel(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct RecoverableRecording {
    name: String,
    bytes: u64,
}

#[tauri::command]
fn list_recoverable_recordings(app: tauri::AppHandle) -> Result<Vec<RecoverableRecording>, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("failed-recordings");
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut recordings = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().map_err(|e| e.to_string())?.is_file()
            && name
                .strip_suffix(".wav")
                .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        {
            recordings.push(RecoverableRecording {
                name,
                bytes: entry.metadata().map_err(|e| e.to_string())?.len(),
            });
        }
    }
    recordings.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(recordings)
}

fn recoverable_file(app: &tauri::AppHandle, name: &str) -> Result<std::path::PathBuf, String> {
    if !name
        .strip_suffix(".wav")
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
    {
        return Err("Choose a saved recording from the recovery list.".into());
    }
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("failed-recordings");
    let file = root.join(name);
    let metadata = std::fs::symlink_metadata(&file)
        .map_err(|_| "The saved recording is unavailable.".to_owned())?;
    if !metadata.file_type().is_file() {
        return Err("The saved recording is not a regular audio file.".into());
    }
    Ok(file)
}

#[tauri::command]
async fn discard_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    name: String,
) -> Result<(), String> {
    let file = recoverable_file(&app, &name)?;
    // A retry may still be reading this file. Waiting here must not block the main thread,
    // because a dictation that starts asks it for its windows.
    let _controls = state.controls.lock().map_err(|e| e.to_string())?;
    if state.worker_running.load(Ordering::Acquire) {
        return Err("Riplet is still busy. Try again shortly.".into());
    }
    std::fs::remove_file(file).map_err(|e| e.to_string())?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

#[tauri::command]
async fn retry_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    name: String,
) -> Result<(), String> {
    let file = recoverable_file(&app, &name)?;
    let manager = state.inner().clone();
    {
        let _controls = manager.controls.lock().map_err(|e| e.to_string())?;
        let mut snapshot = manager.snapshot.lock().map_err(|e| e.to_string())?;
        if manager.worker_running.load(Ordering::Acquire)
            || snapshot.review.is_some()
            || !matches!(
                snapshot.phase,
                Phase::Idle | Phase::Completed | Phase::Cancelled | Phase::Error
            )
        {
            return Err("Finish the current dictation before retrying a recording.".into());
        }
        *snapshot = Snapshot {
            phase: Phase::Starting,
            ..Snapshot::default()
        };
        manager.cancelled.store(false, Ordering::Release);
        manager.worker_running.store(true, Ordering::Release);
        *manager.target.lock().map_err(|e| e.to_string())? = 0;
    }
    manager.publish(&app);
    let worker = manager.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let result: Result<(), String> = (|| {
            worker.transition(&app, Phase::FinalizingAsr)?;
            release_engines();
            let settings = worker.storage.get_settings()?;
            let raw = NemoSpeech.transcribe(&file, &settings, &worker.cancelled)?;
            worker.process_text(&app, raw, settings, None)?;
            std::fs::remove_file(file).map_err(|e| {
                format!(
                    "The transcript is saved, but its recovery recording could not be removed: {e}"
                )
            })?;
            Ok(())
        })();
        if let Err(error) = &result {
            if error != "Cancelled" {
                worker.fail(&app, error.clone());
            }
        }
        result
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    manager.worker_running.store(false, Ordering::Release);
    result
}
#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    platform::copy(&text)
}
/// After an update. The Windows installer does this by itself.
#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    app.request_restart();
}
#[tauri::command]
fn get_permissions() -> platform::Permissions {
    platform::permissions()
}
#[tauri::command]
async fn ask_permission(permission: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || platform::ask_for(&permission))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn list_microphones() -> Result<Vec<String>, String> {
    audio::list_microphones()
}
#[tauri::command]
fn get_model_status(
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<model_config::ModelStatus, String> {
    state
        .storage
        .get_settings()
        .map(|s| model_config::model_status(&s))
}
#[tauri::command]
fn get_settings(state: tauri::State<'_, Arc<DictationManager>>) -> Result<Settings, String> {
    state.storage.get_settings()
}
/// The web view always reports English, so the interface asks here.
#[tauri::command]
fn get_app_language(state: tauri::State<'_, Arc<DictationManager>>) -> Result<String, String> {
    let settings = state.storage.get_settings()?;
    Ok(words::resolve(&settings.app_language).into())
}

#[tauri::command]
fn save_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    settings: Settings,
) -> Result<(), String> {
    if !languages::supported(&settings.language) {
        return Err("Choose a supported speech language.".into());
    }
    settings.preferences.validate()?;
    let _guard = state.settings_lock.lock().map_err(|e| e.to_string())?;
    let previous = state.storage.get_settings()?;
    let shortcuts = |s: &Settings| {
        platform::set_shortcut(
            &s.shortcut,
            &s.shortcut_mode,
            s.translation != "off",
            s.voice_edit,
            s.ai_prompt,
        )
    };
    shortcuts(&settings)?;
    let startup_changed = previous.autostart != settings.autostart;
    if startup_changed {
        if let Err(e) = platform::set_autostart(settings.autostart) {
            let _ = shortcuts(&previous);
            return Err(e);
        }
    }
    if let Err(e) = state.storage.save_settings(settings.clone()) {
        let _ = shortcuts(&previous);
        if startup_changed {
            let _ = platform::set_autostart(previous.autostart);
        }
        return Err(e);
    }
    state
        .overlay_over_fullscreen
        .store(settings.overlay_over_fullscreen, Ordering::Relaxed);
    state
        .overlay_shortcut_only
        .store(settings.overlay_shortcut_only, Ordering::Relaxed);
    let dock = settings.bar_dock();
    if dock != state.overlay_dock() {
        state.set_overlay_dock(dock)?;
        #[cfg(desktop)]
        if let Some(area) = platform::cursor_work_area() {
            place_overlay(&app, area, dock);
        }
    }
    if previous.speech_model_path != settings.speech_model_path
        || previous.text_model_path != settings.text_model_path
        || previous.asr_binary != settings.asr_binary
        || previous.llama_binary != settings.llama_binary
        || previous.speech_server != settings.speech_server
        || previous.text_server != settings.text_server
        || previous.fast_mode != settings.fast_mode
        || previous.warm_minutes != settings.warm_minutes
    {
        release_engines();
    }
    if previous.app_language != settings.app_language {
        words::set_language(&settings.app_language);
        platform::translate_tray(&app);
    }
    let _ = app.emit("settings-changed", ());
    if previous.history_days != settings.history_days || previous.audio_days != settings.audio_days
    {
        retention::clean(&app, &state.storage, &settings)
            .map_err(|e| format!("Settings saved. Could not remove all expired recordings. {e}"))?;
    }
    Ok(())
}
#[tauri::command]
fn home_history(
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<storage::HomeHistory, String> {
    state.storage.home_history()
}
#[tauri::command]
fn list_history(
    state: tauri::State<'_, Arc<DictationManager>>,
    query: String,
    offset: i64,
    limit: i64,
) -> Result<Vec<HistoryEntry>, String> {
    state.storage.list_history(&query, offset, limit)
}
#[tauri::command]
fn delete_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
) -> Result<(), String> {
    if let Some(name) = state.storage.delete_history(id)? {
        let file = recording_path(&app, &name)?;
        if let Err(error) = std::fs::remove_file(&file) {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(format!(
                    "The dictation was deleted, but its recording was not: {error}"
                ));
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn edit_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
    text: String,
) -> Result<(), String> {
    let text = text.trim().to_string();
    state.storage.update_history(id, &text, "edited")?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

#[tauri::command]
async fn get_history_audio(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
) -> Result<tauri::ipc::Response, String> {
    let name = state
        .storage
        .history_audio(id)?
        .ok_or("This dictation has no saved recording.")?;
    let file = recording_path(&app, &name)?;
    tauri::async_runtime::spawn_blocking(move || std::fs::read(file))
        .await
        .map_err(|e| e.to_string())?
        .map(tauri::ipc::Response::new)
        .map_err(|_| "The recording for this dictation is missing.".into())
}

#[derive(Serialize)]
struct ModelOption {
    id: &'static str,
    kind: &'static str,
    label: &'static str,
    detail: &'static str,
    size: u64,
    path: String,
    installed: bool,
    active: bool,
    recommended: bool,
    /// Dictation languages, or nothing if it knows all of them.
    languages: Option<&'static [&'static str]>,
}

#[tauri::command]
fn list_models(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<Vec<ModelOption>, String> {
    let settings = state.storage.get_settings()?;
    let data = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let directory = data.join("models");
    let whisper = platform::WHISPER.is_some();
    Ok(model_config::CATALOG
        .iter()
        .filter(|model| {
            whisper || model_config::speech_engine(model.file) != model_config::SpeechKind::Whisper
        })
        .map(|model| {
            let path = directory.join(model.file);
            let configured = match model.kind {
                "speech" => settings.speech_model_path.as_deref(),
                _ => settings.text_model_path.as_deref(),
            };
            let path_text = path.to_string_lossy().into_owned();
            ModelOption {
                id: model.id,
                kind: model.kind,
                label: model.label,
                detail: model.detail,
                size: model.size,
                // Downloads are checksum-verified before they get their final name.
                installed: if model_config::speech_engine(model.file)
                    == model_config::SpeechKind::Whisper
                {
                    whisper::installed(&data, model)
                } else {
                    std::fs::metadata(&path)
                        .is_ok_and(|meta| meta.is_file() && meta.len() == model.size)
                },
                active: configured == Some(path_text.as_str()),
                languages: model_config::speech_languages(model.file),
                recommended: matches!(
                    model.id,
                    model_config::DEFAULT_SPEECH_MODEL_ID | model_config::DEFAULT_TEXT_MODEL_ID
                ),
                path: path_text,
            }
        })
        .collect())
}

/// Keep the pill on the pointer's display independently of the insertion target.
#[cfg(desktop)]
fn place_overlay(app: &tauri::AppHandle, area: (i32, i32, i32, i32), dock: Dock) {
    let Some(window) = app.get_webview_window("overlay") else {
        return;
    };
    let _ = window.set_focusable(false);
    let (left, top, area_width, area_height) = area;
    let target = |window: &tauri::WebviewWindow| {
        dock.window_position(area, platform::window_scale(window))
    };
    // After dragging it is already there. Moving it again would show.
    if platform::window_position(&window) != Some(target(&window)) {
        // Another scale only applies once most of the window is on that screen, so it goes
        // through the middle. Show only an empty corner until then, or the pill flashes there.
        // With the same scale it goes straight to its place.
        if platform::screen_scale(&window, (left, top)) != platform::window_scale(&window) {
            platform::set_click_area(&window, (0, 0, 8, 8));
            platform::place_window(
                &window,
                left + (area_width - (dock::WINDOW.0 as i32)) / 2,
                top + (area_height - (dock::WINDOW.1 as i32)) / 2,
            );
        }
        let _ = window.set_size(tauri::LogicalSize::new(dock::WINDOW.0, dock::WINDOW.1));
        let (x, y) = target(&window);
        platform::place_window(&window, x, y);
    }
    apply_overlay_area(app);
}

/// Only the pill itself takes clicks. Everything around it belongs to the app behind.
#[cfg(desktop)]
fn apply_overlay_area(app: &tauri::AppHandle) {
    if let (Some(window), Some(manager)) = (
        app.get_webview_window("overlay"),
        app.try_state::<Arc<DictationManager>>(),
    ) {
        // While it is dragged the pill turns inside its window, so nothing may cut it off.
        let (left, top, right, bottom) = if manager.overlay_dragging.load(Ordering::Acquire) {
            (0.0, 0.0, dock::WINDOW.0, dock::WINDOW.1)
        } else {
            let size = manager
                .overlay_area
                .lock()
                .map(|area| *area)
                .unwrap_or((64.0, 24.0));
            manager.overlay_dock().click_area(size)
        };
        let scale = platform::window_scale(&window);
        let px = |value: f64| (value * scale).round() as i32;
        platform::set_click_area(&window, (px(left), px(top), px(right), px(bottom)));
    }
}

#[cfg(desktop)]
#[tauri::command]
fn set_overlay_area(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if !(width.is_finite() && height.is_finite()) {
        return Err("The pill size is not a number.".into());
    }
    *state.overlay_area.lock().map_err(|e| e.to_string())? = (
        width.clamp(0.0, dock::WINDOW.0),
        height.clamp(0.0, dock::WINDOW.1),
    );
    apply_overlay_area(&app);
    Ok(())
}

/// Moves the pill with the pointer until the mouse button is released, then lets it glide to
/// the closest edge or corner. Returns that place. The page draws the pill for its new place
/// and then calls `settle_overlay`.
#[cfg(desktop)]
#[tauri::command]
async fn drag_overlay(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<String, String> {
    let manager = state.inner().clone();
    if manager.overlay_dragging.swap(true, Ordering::AcqRel) {
        return Err("The pill is already moving.".into());
    }
    let result = tauri::async_runtime::spawn_blocking(move || follow_pointer(&app, &manager))
        .await
        .map_err(|e| e.to_string())
        .and_then(|result| result);
    if result.is_err() {
        state.overlay_dragging.store(false, Ordering::Release);
    }
    result.map(|dock| dock.name().to_string())
}

#[cfg(desktop)]
fn follow_pointer(app: &tauri::AppHandle, manager: &DictationManager) -> Result<Dock, String> {
    const STEP: Duration = Duration::from_millis(8);
    const GLIDE: f64 = 0.22;
    let window = app
        .get_webview_window("overlay")
        .ok_or("The pill is not open.")?;
    let handle = platform::window_handle(&window).ok_or("The pill is not open.")?;
    apply_overlay_area(app);
    let start = platform::window_position(&window).ok_or("The pill is not open.")?;
    let mut place = (f64::from(start.0), f64::from(start.1));
    // The pill first glides under the pointer, wherever it was grabbed.
    let mut offset: Option<(f64, f64)> = None;
    let mut near = manager.overlay_dock();
    while platform::primary_button_down() {
        let (Some(pointer), Some(area)) = (platform::cursor_position(), platform::cursor_work_area())
        else {
            break;
        };
        let scale = platform::window_scale(&window);
        let target = (
            f64::from(pointer.0) - dock::WINDOW.0 / 2.0 * scale,
            f64::from(pointer.1) - dock::WINDOW.1 / 2.0 * scale,
        );
        let gap = offset.get_or_insert((place.0 - target.0, place.1 - target.1));
        *gap = (gap.0 * 0.82, gap.1 * 0.82);
        place = (target.0 + gap.0, target.1 + gap.1);
        platform::move_window(handle, place.0.round() as i32, place.1.round() as i32);
        let closest = Dock::nearest(area, pointer);
        if closest != near {
            near = closest;
            let _ = app.emit("overlay-near", near.name());
        }
        std::thread::sleep(STEP);
    }
    if let Some(area) = platform::cursor_work_area() {
        let end = near.window_position(area, platform::window_scale(&window));
        let begin = std::time::Instant::now();
        loop {
            let time = (begin.elapsed().as_secs_f64() / GLIDE).min(1.0);
            let eased = 1.0 - (1.0 - time).powi(3);
            platform::move_window(
                handle,
                (place.0 + (f64::from(end.0) - place.0) * eased).round() as i32,
                (place.1 + (f64::from(end.1) - place.1) * eased).round() as i32,
            );
            if time >= 1.0 {
                break;
            }
            std::thread::sleep(STEP);
        }
    }
    let _guard = manager.settings_lock.lock().map_err(|e| e.to_string())?;
    let mut settings = manager.storage.get_settings()?;
    if settings.overlay_shortcut_only {
        return Ok(Dock::Bottom);
    }
    settings.overlay_dock = near.name().into();
    manager.storage.save_settings(settings)?;
    Ok(near)
}

/// The page draws the pill for the place it was dropped on. Only the pill takes clicks again.
#[cfg(desktop)]
#[tauri::command]
fn settle_overlay(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    state.overlay_dragging.store(false, Ordering::Release);
    let dock = state.storage.get_settings()?.bar_dock();
    state.set_overlay_dock(dock)?;
    if let Some(area) = platform::cursor_work_area() {
        place_overlay(&app, area, dock);
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

#[cfg(desktop)]
impl Snapshot {
    fn wants_bar(&self) -> bool {
        self.bar_session
            && !self.in_scratchpad
            && self.review.is_none()
            && !matches!(self.phase, Phase::Idle | Phase::Cancelled)
    }

    fn dismiss_bar(&mut self) {
        // A late dismissal must never hide a new recording.
        if matches!(self.phase, Phase::Completed | Phase::Error) {
            self.bar_session = false;
        }
    }
}

/// The page owns the time for reading a result or error, including closing it early.
#[cfg(desktop)]
#[tauri::command]
fn dismiss_overlay(state: tauri::State<'_, Arc<DictationManager>>) -> Result<(), String> {
    state
        .snapshot
        .lock()
        .map_err(|e| e.to_string())?
        .dismiss_bar();
    Ok(())
}

#[cfg(desktop)]
fn watch_overlay(app: tauri::AppHandle, manager: Arc<DictationManager>) {
    let mut previous_area = None;
    let mut visible = None;
    loop {
        let (phase, in_scratchpad, mut wants_bar) = manager
            .snapshot
            .lock()
            .map(|s| (s.phase, s.in_scratchpad, s.wants_bar()))
            .unwrap_or_default();
        let busy = !matches!(
            phase,
            Phase::Idle | Phase::Completed | Phase::Cancelled | Phase::Error
        );
        // Without its window nothing would show that the microphone is on, so the pill takes over.
        if busy && in_scratchpad {
            let target = manager.target.lock().map(|target| *target).unwrap_or(0);
            if !scratchpad::is_shown(&app, target) {
                if let Ok(mut snapshot) = manager.snapshot.lock() {
                    snapshot.in_scratchpad = false;
                    wants_bar = snapshot.wants_bar();
                }
                manager.publish(&app);
            }
        }
        if let Some(area) = platform::cursor_work_area() {
            if previous_area != Some(area) && !manager.overlay_dragging.load(Ordering::Acquire) {
                place_overlay(&app, area, manager.overlay_dock());
                previous_area = Some(area);
            }
        }
        let shortcut_only = manager.overlay_shortcut_only.load(Ordering::Relaxed);
        let show = if shortcut_only {
            wants_bar
        } else {
            busy || manager.overlay_over_fullscreen.load(Ordering::Relaxed)
                || !platform::foreground_is_fullscreen(previous_area)
        };
        if visible != Some(show) {
            if let Some(window) = app.get_webview_window("overlay") {
                if show {
                    platform::set_webview_suspended(&window, false);
                    let _ = window.show();
                    // A suspended page may have missed the shortcut or an immediate error.
                    if shortcut_only {
                        if let Ok(snapshot) = manager.snapshot.lock().map(|s| s.clone()) {
                            let _ = window.emit_to("overlay", "dictation-state", snapshot);
                        }
                    }
                } else {
                    let _ = window.hide();
                    platform::set_webview_suspended(&window, true);
                }
            }
            visible = Some(show);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

/// Ends engines that nobody used for a while. For **Keep models loaded → Always** the engines wait
/// for the first dictation, not the other way round.
fn watch_engines(manager: &DictationManager) {
    loop {
        streaming::expire_warm_server();
        inference::expire_warm_text();
        let idle = manager.snapshot.lock().is_ok_and(|snapshot| {
            matches!(
                snapshot.phase,
                Phase::Idle | Phase::Completed | Phase::Cancelled | Phase::Error
            )
        });
        let downloading = manager.download_in_progress.lock().is_ok_and(|on| *on);
        if idle && !downloading && !manager.worker_running.load(Ordering::Acquire) {
            if let Ok(settings) = manager.storage.get_settings() {
                if settings.warm_minutes == storage::WARM_ALWAYS {
                    streaming::keep_ready(&settings);
                    if !settings.fast_mode {
                        inference::keep_ready(&settings, None);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[tauri::command]
async fn toggle_dictation_here(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    // The pill never takes focus, so the window in front is where the user is writing.
    let target = platform::foreground_window();
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.toggle(&app, target))
        .await
        .map_err(|e| e.to_string())?
}

/// `riplet --toggle`, while Riplet is already running.
#[cfg(desktop)]
fn toggle_from_outside(app: &tauri::AppHandle) {
    let Some(manager) = app.try_state::<Arc<DictationManager>>() else {
        return;
    };
    let (manager, app) = (manager.inner().clone(), app.clone());
    let target = platform::foreground_window();
    std::thread::spawn(move || {
        if let Err(error) = manager.toggle(&app, target) {
            manager.fail(&app, error);
        }
    });
}

#[derive(Serialize)]
struct Shortcuts {
    choices: &'static [&'static str],
    works: bool,
}

#[tauri::command]
fn get_shortcuts() -> Shortcuts {
    Shortcuts {
        choices: platform::shortcuts(),
        works: platform::shortcut_works(),
    }
}

#[tauri::command]
async fn translate_dictation_here(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    // Keep the app in front as the insertion target, while starting the translation task directly.
    let target = platform::foreground_window();
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        manager.handle(&app, platform::Action::Translate(target))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pause_dictation(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<(), String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || workflow::pause_dictation(&app, &manager))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn finish_review(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: String,
    accept: bool,
) -> Result<(), String> {
    workflow::finish_review(app, state, id, accept).await
}

#[tauri::command]
async fn import_audio(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    path: Option<std::path::PathBuf>,
) -> Result<(), String> {
    workflow::import_audio(app, state, path).await
}

#[tauri::command]
async fn retranscribe(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
    language: String,
) -> Result<(), String> {
    workflow::retranscribe(app, state, id, language).await
}

#[tauri::command]
fn list_snippets(
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<Vec<DictionaryEntry>, String> {
    state.storage.list_snippets()
}

#[tauri::command]
fn upsert_snippet(
    state: tauri::State<'_, Arc<DictationManager>>,
    phrase: String,
    replacement: String,
) -> Result<(), String> {
    state.storage.upsert_snippet(&phrase, &replacement)
}

#[tauri::command]
fn delete_snippet(state: tauri::State<'_, Arc<DictationManager>>, id: i64) -> Result<(), String> {
    state.storage.delete_snippet(id)
}

#[tauri::command]
fn list_notes(
    state: tauri::State<'_, Arc<DictationManager>>,
    query: String,
) -> Result<Vec<storage::Note>, String> {
    state.storage.list_notes(&query)
}

#[tauri::command]
fn get_note(state: tauri::State<'_, Arc<DictationManager>>, id: i64) -> Result<String, String> {
    state.storage.get_note(id)
}

#[tauri::command]
fn save_note(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: Option<i64>,
    content: String,
) -> Result<i64, String> {
    let id = state.storage.save_note(id, &content)?;
    scratchpad::changed(&window, None);
    Ok(id)
}

#[tauri::command]
fn pin_note(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
    pinned: bool,
) -> Result<(), String> {
    state.storage.pin_note(id, pinned)?;
    scratchpad::changed(&window, None);
    Ok(())
}

#[tauri::command]
fn delete_note(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
) -> Result<(), String> {
    state.storage.delete_note(id)?;
    scratchpad::changed(&window, Some(id));
    Ok(())
}

#[tauri::command]
async fn rewrite_text(
    state: tauri::State<'_, Arc<DictationManager>>,
    text: String,
    language: Option<String>,
) -> Result<String, String> {
    workflow::rewrite_text(state, text, language).await
}

#[tauri::command]
fn cancel_rewrite() {
    workflow::cancel_rewrite();
}

fn create_window(
    app: &tauri::AppHandle,
    config: &tauri::utils::config::WindowConfig,
) -> tauri::Result<tauri::WebviewWindow> {
    let mut config = config.clone();
    platform::adapt_window(&mut config);
    let window = tauri::WebviewWindowBuilder::from_config(app, &config)?.build()?;
    if window.theme()? == tauri::Theme::Dark && window.label() != "overlay" {
        window.set_background_color(Some(tauri::window::Color(13, 13, 14, 255)))?;
    }
    platform::prepare_window(&window)?;
    Ok(window)
}

/// The bar may not control windows itself, so it asks for these two like the tray does.
#[tauri::command]
fn open_main(app: tauri::AppHandle) {
    app.show_main();
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
async fn open_scratchpad(app: tauri::AppHandle) -> Result<(), String> {
    // WebView2 creation must run outside the Windows event handler.
    tauri::async_runtime::spawn_blocking(move || scratchpad::open_first(&app))
        .await
        .map_err(|error| error.to_string())?
}

/// One more Scratchpad window, with a note or a blank sheet.
#[tauri::command]
async fn open_note_window(window: tauri::WebviewWindow, note: Option<i64>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || scratchpad::open_another(&window, note))
        .await
        .map_err(|error| error.to_string())?
}

/// The note this window was opened for.
#[tauri::command]
fn window_note(window: tauri::WebviewWindow) -> Option<i64> {
    scratchpad::claimed(window.label())
}

#[tauri::command]
async fn claim_note(window: tauri::WebviewWindow, id: Option<i64>, focus: bool) -> bool {
    scratchpad::claim(&window, id, focus)
}

fn recordings_dir(app: &impl Shell) -> Result<std::path::PathBuf, String> {
    Ok(app.data_directory()?.join("recordings"))
}

/// Only names this app generated (`<uuid>.wav`) resolve, so a stored value cannot escape the folder.
fn recording_path(app: &impl Shell, name: &str) -> Result<std::path::PathBuf, String> {
    if !name
        .strip_suffix(".wav")
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
    {
        return Err("The saved recording name is invalid.".into());
    }
    Ok(recordings_dir(app)?.join(name))
}

fn keep_recording(app: &impl Shell, samples: &[i16], rate: u32) -> Result<String, String> {
    let directory = recordings_dir(app)?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let name = format!("{}.wav", uuid::Uuid::new_v4());
    audio::write_wav(&directory.join(&name), samples, rate)?;
    Ok(name)
}
#[tauri::command]
async fn reprocess_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
) -> Result<(), String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let record = manager.storage.get_history(id)?;
        if record.raw_transcript.is_empty() {
            return Err("This dictation has no raw transcript to reprocess.".into());
        }
        let settings = manager.storage.get_settings()?;
        let entries = manager.storage.list_dictionary()?;
        streaming::release_warm_server();
        let cancelled = AtomicBool::new(false);
        let mut model = TextEngine::acquire(&settings, &cancelled)?;
        let lists = model_config::writes_lists(&settings);
        let result = model.refine_long(&record.raw_transcript, &cancelled, |chunk| {
            prompt::build_prompt(chunk, &entries, &record.language, lists)
        })?;
        model.release(settings.warm_minutes);
        let result = spelling::apply(&result, &entries);
        let result = lists::numbered(&numbers::as_digits(&result, &record.language));
        manager.storage.update_history(id, &result, "refined")?;
        let _ = app.emit("history-changed", ());
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}
#[tauri::command]
fn list_dictionary(
    state: tauri::State<'_, Arc<DictationManager>>,
) -> Result<Vec<DictionaryEntry>, String> {
    state.storage.list_dictionary()
}
#[tauri::command]
fn upsert_dictionary(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    phrase: String,
    replacement: String,
) -> Result<(), String> {
    state.storage.upsert_dictionary(&phrase, &replacement)?;
    let _ = app.emit("dictionary-changed", ());
    Ok(())
}
#[tauri::command]
fn delete_dictionary(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
) -> Result<(), String> {
    state.storage.delete_dictionary(id)?;
    let _ = app.emit("dictionary-changed", ());
    Ok(())
}

/// The settings of the app and its pages. Building this in more than once would double its size.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    platform::prepare_app();
    // Tauri listens for raw key presses while a Riplet window is in front. Windows then stops calling
    // the keyboard hook of the same app, so the shortcut would be dead in the introduction.
    let builder =
        tauri::Builder::default().device_event_filter(tauri::DeviceEventFilter::Always);
    // A phone has one window, and Android updates apps itself.
    #[cfg(desktop)]
    let builder = builder
        .plugin(platform::single_instance())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Focused(true))
                && (window.label() == "main" || scratchpad::is_scratchpad(window.label()))
            {
                if let Some(webview) = window.app_handle().get_webview_window(window.label()) {
                    platform::set_webview_suspended(&webview, false);
                }
            } else if matches!(event, tauri::WindowEvent::Focused(false))
                && (window.label() == "main" || scratchpad::is_scratchpad(window.label()))
                && window.is_minimized().unwrap_or(false)
            {
                platform::set_window_webview_suspended(window, true);
            }
            if matches!(event, tauri::WindowEvent::Resized(_))
                && (window.label() == "main" || scratchpad::is_scratchpad(window.label()))
                && window.is_minimized().unwrap_or(false)
            {
                platform::set_window_webview_suspended(window, true);
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                scratchpad::forget(window.label());
            }
            // The first Scratchpad keeps its contents: closing only hides it until it is reopened.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if scratchpad::is_first(window.label()) || window.label() == "main" {
                    // Riplet stays available from the tray so the global shortcut keeps working.
                    api.prevent_close();
                    let _ = window.hide();
                    platform::set_window_webview_suspended(window, true);
                } else if scratchpad::is_scratchpad(window.label()) {
                    // It may be minimized and asleep, but it has to save before it ends.
                    platform::set_window_webview_suspended(window, false);
                }
            }
        });
    builder
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            let manager = DictationManager::shared(&data).map_err(std::io::Error::other)?;
            let storage = &manager.storage;
            let mut settings = storage.get_settings().map_err(std::io::Error::other)?;
            let choices = platform::shortcuts();
            if !choices.contains(&settings.shortcut.as_str()) {
                settings.shortcut = choices[0].into();
                storage
                    .save_settings(settings.clone())
                    .map_err(std::io::Error::other)?;
            }
            if let Err(error) = retention::clean(app.handle(), storage, &settings) {
                eprintln!("History cleanup: {error}");
            }
            platform::set_shortcut(
                &settings.shortcut,
                &settings.shortcut_mode,
                settings.translation != "off",
                settings.voice_edit,
                settings.ai_prompt,
            )
            .map_err(std::io::Error::other)?;
            words::set_language(&settings.app_language);
            platform::install_tray(app.handle())?;
            app.manage(manager.clone());
            // The windows ask for data as soon as they load, so they open only now.
            for config in &app.config().app.windows {
                if config.label != "scratchpad" {
                    let mut config = config.clone();
                    if config.label == "main" && platform::background_launch() {
                        config.visible = false;
                        config.focus = false;
                    }
                    let window = create_window(app.handle(), &config)?;
                    if !config.visible {
                        platform::set_webview_suspended(&window, true);
                    }
                }
            }
            let cleanup_app = app.handle().clone();
            let cleanup = manager.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(3600));
                if let Ok(_lock) = cleanup.settings_lock.lock() {
                    if let Err(e) = cleanup.storage.get_settings().and_then(|settings| {
                        retention::clean(&cleanup_app, &cleanup.storage, &settings)
                    }) {
                        eprintln!("History cleanup: {e}");
                    }
                }
            });
            #[cfg(desktop)]
            {
                let app = app.handle().clone();
                let manager = manager.clone();
                std::thread::spawn(move || watch_overlay(app, manager));
            }
            let (sender, receiver) = std::sync::mpsc::channel();
            if let Err(error) = platform::start_hook(sender) {
                eprintln!("Global shortcut unavailable: {error}");
            }
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                while let Ok(action) = receiver.recv() {
                    // A quick key release must never overtake the matching press.
                    if let Err(e) = manager.handle(&app_handle, action) {
                        if let Ok(mut snapshot) = manager.snapshot.lock() {
                            if snapshot.review.is_none()
                                && matches!(
                                    snapshot.phase,
                                    Phase::Idle
                                        | Phase::Completed
                                        | Phase::Cancelled
                                        | Phase::Error
                                )
                            {
                                *snapshot = Snapshot {
                                    phase: Phase::Error,
                                    bar_session: true,
                                    error: Some(e),
                                    ..Default::default()
                                };
                            }
                        }
                        manager.publish(&app_handle);
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            toggle_dictation,
            toggle_dictation_here,
            translate_dictation_here,
            pause_dictation,
            finish_review,
            import_audio,
            retranscribe,
            cancel_dictation,
            #[cfg(desktop)]
            set_overlay_area,
            #[cfg(desktop)]
            dismiss_overlay,
            #[cfg(desktop)]
            drag_overlay,
            #[cfg(desktop)]
            settle_overlay,
            list_recoverable_recordings,
            retry_recording,
            discard_recording,
            copy_text,
            #[cfg(target_os = "android")]
            platform::update::newer_version,
            #[cfg(target_os = "android")]
            platform::update::install_version,
            restart_app,
            get_permissions,
            ask_permission,
            list_microphones,
            test_microphone,
            get_model_status,
            get_app_language,
            get_shortcuts,
            remote::connect_server,
            remote::has_server_key,
            remote::forget_server_key,
            get_runtime_status,
            install_local_runtimes,
            download_model,
            cancel_model_download,
            get_settings,
            save_settings,
            home_history,
            list_history,
            delete_history,
            edit_history,
            get_history_audio,
            list_models,
            list_notes,
            get_note,
            save_note,
            pin_note,
            delete_note,
            rewrite_text,
            cancel_rewrite,
            open_main,
            quit,
            open_scratchpad,
            open_note_window,
            window_note,
            claim_note,
            reprocess_history,
            list_dictionary,
            upsert_dictionary,
            delete_dictionary,
            list_snippets,
            upsert_snippet,
            delete_snippet
        ])
        .build(context())
        .expect("Could not start Riplet")
        .run(|app, event| {
            // The keyboard and a download go on without the window. `platform::reopen` brings it back.
            #[cfg(target_os = "android")]
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = &event {
                api.prevent_exit();
            }
            // A click on the icon in the Dock.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                platform::show_main(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(manager) = app.try_state::<Arc<DictationManager>>() {
                    manager.cancelled.store(true, Ordering::Release);
                    if let Ok(mut capture) = manager.capture.lock() {
                        capture.take();
                    }
                }
                release_engines();
            }
        });
}

/// Developer diagnostics do not capture audio, download models or open a window.
pub fn diagnostics() -> Result<serde_json::Value, String> {
    let database = model_config::data_directory()
        .map(|data| data.join("riplet.sqlite"))
        .filter(|path| path.is_file());
    let settings = match database {
        Some(path) => Storage::open(&path)?.get_settings()?,
        None => Settings::default(),
    };
    Ok(
        serde_json::json!({"microphones":audio::list_microphones()?, "models":model_config::model_status(&settings), "runtimes":runtime::status(&settings)}),
    )
}

#[cfg(all(test, desktop))]
#[test]
fn shortcut_bar_follows_the_session_until_dismissed() {
    let mut s = Snapshot::default();
    assert!(!s.wants_bar());
    s.phase = Phase::Recording;
    assert!(!s.wants_bar()); // Main window preview.
    s.bar_session = true;
    for phase in [
        Phase::Starting,
        Phase::Recording,
        Phase::FinalizingAsr,
        Phase::Refining,
        Phase::Inserting,
    ] {
        s.phase = phase;
        s.dismiss_bar();
        assert!(s.wants_bar());
    }
    s.in_scratchpad = true;
    assert!(!s.wants_bar());
    s.in_scratchpad = false;
    assert!(s.wants_bar());
    s.phase = Phase::Cancelled;
    assert!(!s.wants_bar());
    for phase in [Phase::Completed, Phase::Error] {
        s.phase = phase;
        s.bar_session = true;
        assert!(s.wants_bar());
        s.dismiss_bar();
        assert!(!s.wants_bar());
    }
}

#[cfg(test)]
mod local_model_tests {
    use super::*;
    #[test]
    #[ignore = "requires installed engines, model pair and a sample WAV in RIPLET_TEST_AUDIO"]
    fn german_dictation_with_real_engines() {
        let root = model_config::data_directory().unwrap();
        let (speech, text) = model_config::bundled_models(&root.join("models")).unwrap();
        let settings = Settings {
            speech_model_path: Some(std::env::var("RIPLET_TEST_SPEECH_MODEL").unwrap_or(speech)),
            text_model_path: Some(text),
            ..Settings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let path = std::path::PathBuf::from(std::env::var_os("RIPLET_TEST_AUDIO").unwrap());
        let (samples, rate) = audio::decode_file(&path, &stop).unwrap();
        let preload = workflow::preload_text(&settings, &workflow::Task::Dictate, "");
        let start = std::time::Instant::now();
        let realtime = std::env::var_os("RIPLET_TEST_LIVE").is_some();
        let feed =
            audio::AudioFeed::for_test(if realtime { vec![] } else { samples.clone() }, rate);
        let mut first = true;
        let stream = streaming::SpeechStream::start(
            settings.clone(),
            feed.clone(),
            stop.clone(),
            move |words| println!("{words:?} {:?}", start.elapsed()),
            move |t| {
                if first && !t.is_empty() {
                    println!("First words {:?}", start.elapsed());
                    first = false;
                }
            },
        );
        if realtime {
            let mut count = 0;
            for chunk in samples.chunks(rate as usize / 50) {
                count += chunk.len();
                std::thread::sleep(
                    Duration::from_secs_f64(count as f64 / rate as f64)
                        .saturating_sub(start.elapsed()),
                );
                feed.push_test_audio(chunk);
            }
        }
        let stopped = std::time::Instant::now();
        let raw = stream.finish().unwrap();
        println!("After stop ASR {:?}", stopped.elapsed());
        println!("Speech {:?} {:?}", start.elapsed(), raw);
        let start = std::time::Instant::now();
        let cleaned = preload
            .map_or_else(
                || LlamaServer::acquire(&settings, &stop),
                |preload| preload.take(&stop),
            )
            .unwrap()
            .refine(&prompt::build_prompt(&raw, &[], &settings.language, false), &stop)
            .unwrap();
        println!("Text {:?} {:?}", start.elapsed(), cleaned);
        println!("After stop overall {:?}", stopped.elapsed());
        for term in ["Anna", "Donnerstag"] {
            assert!(raw.to_lowercase().contains(&term.to_lowercase()) && cleaned.contains(term));
        }
    }

    #[test]
    #[ignore = "requires an installed engine and speech model"]
    fn an_engine_that_is_kept_ready_listens_at_once() {
        let root = model_config::data_directory().unwrap();
        let (speech, _) = model_config::bundled_models(&root.join("models")).unwrap();
        let mut settings = Settings {
            speech_model_path: Some(std::env::var("RIPLET_TEST_SPEECH_MODEL").unwrap_or(speech)),
            ..Settings::default()
        };
        settings.preferences.warm_minutes = storage::WARM_ALWAYS;
        streaming::keep_ready(&settings);
        let (sender, receiver) = std::sync::mpsc::channel();
        let start = std::time::Instant::now();
        let stream = streaming::SpeechStream::start(
            settings,
            audio::AudioFeed::for_test(vec![0; 16_000], 16_000),
            Arc::new(AtomicBool::new(false)),
            move |_| {
                let _ = sender.send(start.elapsed());
            },
            |_| {},
        );
        let live = receiver.recv().unwrap();
        println!("Listening after {live:?}");
        assert_eq!(stream.finish().unwrap(), "");
        assert!(live < Duration::from_millis(300));
    }
}

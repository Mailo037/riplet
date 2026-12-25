use super::*;
use crate::platform::{self, Action};
use std::path::PathBuf;

#[derive(Default, Clone)]
pub(super) enum Task {
    #[default]
    Dictate,
    Translate,
    Edit(String),
    Import,
    Retry(String),
}

#[derive(Clone, Serialize)]
pub(super) struct Review {
    id: String,
    kind: &'static str,
    original: String,
    result: String,
    inserts: bool,
    #[serde(skip)]
    language: String,
    #[serde(skip)]
    method: String,
    #[serde(skip)]
    target: isize,
}

impl Task {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Dictate => "dictate",
            Self::Translate => "translate",
            Self::Edit(_) => "edit",
            Self::Import => "import",
            Self::Retry(_) => "retry",
        }
    }
}

fn trigger(s: &str) -> String {
    s.trim()
        .trim_end_matches(['.', ',', '?', '!', ' '])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn configure_mode(settings: &mut Settings, task: &Task, style: &str) {
    if matches!(task, Task::Translate | Task::Edit(_))
        || matches!(style, "formal" | "chat" | "default")
    {
        settings.fast_mode = false;
    } else if style == "verbatim" {
        settings.fast_mode = true;
    }
}

/// Translation prefers an installed larger model over the quick cleanup model.
fn text_settings(settings: &Settings, task: &Task) -> Settings {
    let mut selected = settings.clone();
    if matches!(task, Task::Translate) {
        if let Some(path) = model_config::preferred_translation_model(settings) {
            selected.text_model_path = Some(path);
        }
    }
    selected
}

fn task_prompt(
    task: &Task,
    raw: &str,
    dictionary: &[DictionaryEntry],
    style: &str,
    settings: &Settings,
) -> String {
    match task {
        Task::Edit(original) => prompt::edit(original, raw),
        Task::Translate => prompt::translate(raw, &settings.translation),
        _ => prompt::styled(
            raw,
            dictionary,
            style,
            &settings.language,
            model_config::writes_lists(settings),
        ),
    }
}

/// Start loading the text model together with the recording.
pub(super) fn preload_text(
    settings: &Settings,
    task: &Task,
    style: &str,
) -> Option<inference::TextPreload> {
    if settings.fast_mode {
        return None;
    }
    let prompt = task_prompt(task, "hello", &[], style, settings);
    inference::TextPreload::start(&text_settings(settings, task), prompt)
}

/// Loads the text model before a plain dictation starts.
#[cfg(target_os = "android")]
pub(crate) fn prepare_text(settings: &Settings) {
    if !settings.fast_mode {
        let prompt = task_prompt(&Task::Dictate, "hello", &[], "", settings);
        inference::keep_ready(settings, Some(&prompt));
    }
}

/// Better a clear answer than a text full of wrong words.
fn check_language(settings: &Settings) -> Result<(), String> {
    let code = settings.language.as_str();
    let known = settings
        .speech_model_path
        .as_deref()
        .and_then(model_config::speech_languages);
    // Languages with an engine of their own do not use the selected model.
    if settings.speech_server.on
        || code == "auto"
        || crate::languages::needs_whisper(code)
        || known.is_none_or(|codes| codes.contains(&code))
    {
        return Ok(());
    }
    let name = crate::languages::find(code).map_or("this language", |language| language.name);
    Err(format!(
        "Your speech model does not know {name}. Choose another one in Settings → Models."
    ))
}

impl DictationManager {
    pub(super) fn start_task(
        self: &Arc<Self>,
        app: &impl Shell,
        target: isize,
        task: Task,
        bar_session: bool,
    ) -> Result<(), String> {
        if self.worker_running.load(Ordering::Acquire) {
            return Err("The previous dictation is stopping. Try again shortly.".into());
        }
        let target = if app.is_scratchpad(target) {
            target
        } else {
            platform::insertion_target(target)
        };
        let settings = self.configure(app, target, task)?;
        self.start(app, target, settings, bar_session)
    }

    pub(super) fn configure(
        &self,
        app: &impl Shell,
        target: isize,
        mut task: Task,
    ) -> Result<Settings, String> {
        let mut settings = self.storage.get_settings()?;
        let style = if matches!(task, Task::Dictate) {
            platform::process_name(target)
                .and_then(|name| settings.app_styles.get(&name.to_lowercase()).cloned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        configure_mode(&mut settings, &task, &style);
        let models = model_config::model_status(&settings);
        if !models.speech {
            return Err("Download a speech model in Settings.".into());
        }
        check_language(&settings)?;
        // The first setup is still loading the text model. Until then there is no cleanup.
        if matches!(task, Task::Dictate)
            && !models.text
            && self.download_in_progress.lock().is_ok_and(|on| *on)
        {
            settings.fast_mode = true;
        }
        if !settings.fast_mode && !models.text {
            return Err("Download a text model or turn on Fast mode for plain dictation.".into());
        }
        if matches!(task, Task::Edit(_)) {
            if target == 0 || app.is_scratchpad(target) || !settings.voice_edit {
                return Err("Select text in another app and enable Voice edit first.".into());
            }
            let selected = platform::selected_text(target)?;
            if selected.trim().is_empty() || selected.chars().count() > 4000 {
                return Err("Select between 1 and 4,000 characters.".into());
            }
            task = Task::Edit(selected);
        }
        if matches!(task, Task::Translate) && settings.translation == "off" {
            return Err("Choose a translation language first.".into());
        }
        let mut state = self.snapshot.lock().map_err(|e| e.to_string())?;
        state.mode = task.name().to_string();
        state.task = task;
        state.style = style;
        Ok(settings)
    }

    pub(super) fn process_text(
        &self,
        app: &impl Shell,
        raw: String,
        mut settings: Settings,
        audio: Option<(Vec<i16>, u32)>,
    ) -> Result<(), String> {
        if raw.trim().is_empty() {
            return Err("No speech was recognized. Try again.".into());
        }
        let (task, style, as_prompt) = {
            let mut s = self.snapshot.lock().map_err(|e| e.to_string())?;
            if self.cancelled.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            s.raw_transcript = raw.clone();
            (std::mem::take(&mut s.task), s.style.clone(), s.prompt)
        };
        let normal = matches!(task, Task::Dictate);
        let as_prompt = as_prompt && normal;
        // The extra key asks for more than Fast mode or the style of the app.
        let style = if as_prompt { String::new() } else { style };
        settings.fast_mode &= !as_prompt;
        let target = *self.target.lock().map_err(|e| e.to_string())?;
        // Keep a recoverable draft before formatting. Reviews stay in memory until accepted.
        let id = if normal {
            Some(self.storage.commit_draft(&settings.language, &raw, "raw")?)
        } else {
            None
        };
        let snippet = if normal && !as_prompt && raw.len() < 1024 {
            let key = trigger(&raw);
            self.storage
                .list_snippets()?
                .into_iter()
                .find(|e| !key.is_empty() && trigger(&e.phrase) == key)
                .map(|e| e.replacement)
        } else {
            None
        };
        // Dropping an unused preload keeps its server warm or stops it.
        let preload = self.text.lock().map_err(|e| e.to_string())?.take();
        let refine = snippet.is_none() && !settings.fast_mode;
        // Snippets and edited text are not spoken numbers, and Verbatim keeps the wording.
        let digits = match &task {
            Task::Edit(_) => None,
            _ if snippet.is_some() || style == "verbatim" => None,
            Task::Translate => Some(settings.translation.clone()),
            _ => Some(settings.language.clone()),
        };
        // The text models get the dictionary too, but Fast mode has none and small ones forget it.
        let counted = digits.is_some() && !as_prompt && !matches!(task, Task::Translate);
        let spelled = snippet.is_none() && !matches!(task, Task::Edit(_) | Task::Translate);
        if refine {
            self.transition(app, Phase::Refining)?;
        }
        // Release the PCM before loading the text model, even when audio saving is off.
        if let Some((samples, rate)) = audio {
            if let Some(id) = id.filter(|_| settings.keep_audio) {
                if let Err(e) = keep_recording(app, &samples, rate)
                    .and_then(|name| self.storage.set_history_audio(id, &name))
                {
                    eprintln!("Could not keep recording: {e}");
                }
            }
        }
        let result = if refine {
            let dict = self.storage.list_dictionary()?;
            let model_settings = if as_prompt {
                model_config::for_prompts(&settings)
            } else {
                text_settings(&settings, &task)
            };
            let preload = match preload {
                // Loaded before the extra key asked for another model. Both may not fit, so stop it first.
                Some(other)
                    if as_prompt && model_settings.text_model_path != settings.text_model_path =>
                {
                    drop(other.take(&self.cancelled));
                    None
                }
                preload => preload,
            };
            let server = match preload {
                Some(preload) => preload.take(&self.cancelled).or_else(|error| {
                    // Loading next to the speech model can fail on a full GPU. Try once more alone.
                    eprintln!("Text engine preload: {error}");
                    if !self.cancelled.load(Ordering::Acquire) {
                        streaming::release_warm_server();
                    }
                    LlamaServer::start(&model_settings, &self.cancelled)
                })
                .map(TextEngine::Local),
                None => TextEngine::acquire(&model_settings, &self.cancelled),
            };
            server.and_then(|mut model| {
                let text = match &task {
                    Task::Edit(_) => model.refine(
                        &task_prompt(&task, &raw, &dict, &style, &settings),
                        &self.cancelled,
                    ),
                    _ if as_prompt => {
                        let structure = model_config::writes_lists(&model_settings);
                        model.refine_long(&raw, &self.cancelled, |chunk| {
                            prompt::for_ai(chunk, &dict, &settings.language, structure)
                        })
                    }
                    _ => model.refine_long(&raw, &self.cancelled, |chunk| {
                        task_prompt(&task, chunk, &dict, &style, &settings)
                    }),
                }?;
                model.release(model_settings.warm_minutes);
                Ok(text)
            })
        } else {
            Ok(snippet.unwrap_or_else(|| raw.clone()))
        };
        let result = result.or_else(|error| {
            // The words are worth more than their punctuation. History can clean them up later.
            if !normal || error == "Cancelled" || self.cancelled.load(Ordering::Acquire) {
                return Err(error);
            }
            eprintln!("Text cleanup: {error}");
            self.snapshot.lock().map_err(|e| e.to_string())?.error =
                Some(format!("Not cleaned up: {error}"));
            Ok(raw.clone())
        });
        let text = match result {
            Ok(text) => {
                let text = if spelled {
                    spelling::apply(&text, &self.storage.list_dictionary()?)
                } else {
                    text
                };
                let text = match digits {
                    Some(language) => numbers::as_digits(&text, &language),
                    None => text,
                };
                if counted {
                    lists::numbered(&text)
                } else {
                    text
                }
            }
            Err(e) => {
                if let Some(id) = id {
                    self.storage.update_history(
                        id,
                        "",
                        if e == "Cancelled" {
                            "cancelled"
                        } else {
                            "refinement_failed"
                        },
                    )?;
                }
                return Err(e);
            }
        };
        let mut s = self.snapshot.lock().map_err(|e| e.to_string())?;
        if self.cancelled.load(Ordering::Acquire) {
            if let Some(id) = id {
                self.storage.update_history(id, "", "cancelled")?;
            }
            return Err("Cancelled".into());
        }
        s.final_text = text.clone();
        if let Some(id) = id {
            self.storage.update_history(id, &text, "refined")?;
            if target == 0 {
                s.phase.transition(Phase::Completed)?;
                drop(s);
                self.storage.update_history(id, &text, "preview")?;
                self.publish(app);
            } else {
                s.phase.transition(Phase::Inserting)?;
                drop(s);
                self.publish(app);
                if let Err(e) = app.insert(target, &text, &settings.paste_method) {
                    self.storage.update_history(id, &text, "insertion_failed")?;
                    return Err(e);
                }
                self.storage.update_history(id, &text, "completed")?;
                self.transition(app, Phase::Completed)?;
            }
        } else {
            let kind = task.name();
            let original = match task {
                Task::Edit(input) | Task::Retry(input) => input,
                _ => raw,
            };
            s.review = Some(Review {
                id: uuid::Uuid::new_v4().to_string(),
                kind,
                original,
                result: text,
                inserts: target != 0,
                language: settings.language.clone(),
                target,
                method: settings.paste_method.clone(),
            });
            s.phase.transition(Phase::Completed)?;
            drop(s);
            self.publish(app);
            app.show_main();
        }
        Ok(())
    }

    pub(super) fn handle(
        self: &Arc<Self>,
        app: &impl Shell,
        action: platform::Action,
    ) -> Result<(), String> {
        let result = self.run(app, action);
        if result.as_ref().is_err_and(|error| error != "Cancelled") {
            self.play(Sound::Error);
        }
        result
    }

    /// Works until the text model gets the words, so the extra key may also come with the stop.
    fn make_prompt(&self, app: &impl Shell) -> Result<(), String> {
        let mut s = self.snapshot.lock().map_err(|e| e.to_string())?;
        if s.mode != "dictate"
            || s.prompt
            || !matches!(s.phase, Phase::Starting | Phase::Recording | Phase::FinalizingAsr)
        {
            return Ok(());
        }
        s.prompt = true;
        drop(s);
        self.publish(app);
        Ok(())
    }

    fn run(self: &Arc<Self>, app: &impl Shell, action: platform::Action) -> Result<(), String> {
        if matches!(action, Action::Cancel) {
            return self.cancel(app);
        }
        let _lock = self.controls.lock().map_err(|e| e.to_string())?;
        let (phase, review) = {
            let s = self.snapshot.lock().map_err(|e| e.to_string())?;
            (s.phase, s.review.is_some())
        };
        if matches!(action, Action::Prompt) {
            return self.make_prompt(app);
        }
        if review {
            app.show_main();
            return Ok(());
        }
        if phase == Phase::Recording {
            return if matches!(
                action,
                Action::Stop
                    | Action::Preview
                    | Action::Toggle(_)
                    | Action::Translate(_)
                    | Action::Edit(_)
            ) {
                self.stop(app)
            } else {
                Ok(())
            };
        }
        if !matches!(
            phase,
            Phase::Idle | Phase::Completed | Phase::Cancelled | Phase::Error
        ) {
            return Ok(());
        }
        // An error before the start belongs in the pill, wherever the last dictation was.
        if let Ok(mut snapshot) = self.snapshot.lock() {
            snapshot.in_scratchpad = false;
        }
        match action {
            Action::PasteLast(target) => {
                let text = self.storage.last_dictation()?;
                let method = self.storage.get_settings()?.paste_method.clone();
                let target = if app.is_scratchpad(target) {
                    target
                } else {
                    platform::insertion_target(target)
                };
                app.insert(target, &text, &method)
            }
            Action::Preview => self.start_task(app, 0, Task::Dictate, false),
            Action::Start(t) | Action::Toggle(t) => self.start_task(app, t, Task::Dictate, true),
            Action::Edit(t) => self.start_task(app, t, Task::Edit(String::new()), true),
            Action::Translate(t) => self.start_task(app, t, Task::Translate, true),
            Action::Cancel | Action::Stop | Action::Prompt => Ok(()),
        }
    }
}

pub(super) fn pause_dictation(
    app: &impl Shell,
    state: &DictationManager,
) -> Result<(), String> {
    let _lock = state.controls.lock().map_err(|e| e.to_string())?;
    let mut s = state.snapshot.lock().map_err(|e| e.to_string())?;
    if s.phase != Phase::Recording {
        return Err("Start a recording first.".into());
    }
    let paused = !s.paused;
    state
        .capture
        .lock()
        .map_err(|e| e.to_string())?
        .as_mut()
        .ok_or("Recording stopped.")?
        .set_paused(paused)?;
    s.paused = paused;
    drop(s);
    state.publish(app);
    Ok(())
}

pub(super) async fn finish_review(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: String,
    accept: bool,
) -> Result<(), String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = manager.controls.lock().map_err(|e| e.to_string())?;
        let r = manager
            .snapshot
            .lock()
            .map_err(|e| e.to_string())?
            .review
            .clone()
            .filter(|r| r.id == id)
            .ok_or("This preview is no longer available.")?;
        if accept {
            match r.kind {
                "edit" => platform::replace_selection(r.target, &r.original, &r.result, &r.method)?,
                "translate" if r.target != 0 => app.insert(r.target, &r.result, &r.method)?,
                _ => (),
            }
            // Never store another app's selected text or the voice instruction.
            let (raw, status) = match r.kind {
                "edit" => ("", "edited"),
                "translate" => (r.original.as_str(), "translated"),
                "retry" => ("", "retranscribed"),
                _ => ("", "imported"),
            };
            let mut snapshot = manager.snapshot.lock().map_err(|e| e.to_string())?;
            let saved = manager.storage.add_history(
                &r.language,
                if matches!(status, "imported" | "retranscribed") {
                    &snapshot.raw_transcript
                } else {
                    raw
                },
                &r.result,
                status,
            );
            // Keep a failed save available for retry unless text was already inserted.
            if let Err(e) = &saved {
                if !r.inserts {
                    return Err(e.clone());
                }
            }
            *snapshot = Snapshot::default();
            drop(snapshot);
            manager.publish(&app);
            let _ = app.emit("history-changed", ());
            saved.map_err(|e| format!("Text inserted. Could not save it in History. {e}"))?;
        } else {
            *manager.snapshot.lock().map_err(|e| e.to_string())? = Snapshot::default();
            manager.publish(&app);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn process_file(
    app: &tauri::AppHandle,
    manager: &Arc<DictationManager>,
    path: PathBuf,
    task: Task,
    language: Option<String>,
) -> Result<(), String> {
    {
        let _lock = manager.controls.lock().map_err(|e| e.to_string())?;
        let mut s = manager.snapshot.lock().map_err(|e| e.to_string())?;
        if manager.worker_running.load(Ordering::Acquire)
            || s.review.is_some()
            || !matches!(
                s.phase,
                Phase::Idle | Phase::Completed | Phase::Error | Phase::Cancelled
            )
        {
            return Err("Finish the current dictation first.".into());
        }
        manager.worker_running.store(true, Ordering::Release);
        manager.cancelled.store(false, Ordering::Release);
        *manager.target.lock().map_err(|e| e.to_string())? = 0;
        *s = Snapshot {
            phase: Phase::Starting,
            ..Default::default()
        };
    }
    let result = (|| {
        let mut settings = manager.configure(app, 0, task)?;
        release_engines();
        if let Some(language) = language {
            settings.language = language;
            check_language(&settings)?;
        }
        manager.transition(app, Phase::FinalizingAsr)?;
        let (samples, rate) = audio::decode_file(&path, &manager.cancelled)?;
        let raw = NemoSpeech.transcribe_samples(&samples, rate, &settings, &manager.cancelled)?;
        drop(samples);
        manager.process_text(app, raw, settings, None)
    })();
    if let Err(e) = &result {
        if !manager.cancelled.load(Ordering::Acquire) {
            manager.fail(app, e.clone())
        }
    }
    manager.worker_running.store(false, Ordering::Release);
    result
}

static REWRITE_CANCELLED: AtomicBool = AtomicBool::new(false);

pub(super) fn cancel_rewrite() {
    REWRITE_CANCELLED.store(true, Ordering::Release);
}

/// Improves text that is selected in Scratchpad, or translates it when there is a `language`,
/// for example "Spanish". Nothing is saved here.
pub(super) async fn rewrite_text(
    state: tauri::State<'_, Arc<DictationManager>>,
    text: String,
    language: Option<String>,
) -> Result<String, String> {
    if text.trim().is_empty() || text.chars().count() > 4000 {
        return Err("Select up to 4,000 characters.".into());
    }
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut settings = manager.storage.get_settings()?;
        if language.is_some() {
            if let Some(path) = crate::model_config::preferred_translation_model(&settings) {
                settings.text_model_path = Some(path);
            }
        }
        {
            // A dictation and this share the graphics card, so only one runs at a time.
            let _lock = manager.controls.lock().map_err(|e| e.to_string())?;
            let phase = manager.snapshot.lock().map_err(|e| e.to_string())?.phase;
            if !matches!(
                phase,
                Phase::Idle | Phase::Completed | Phase::Error | Phase::Cancelled
            ) || manager.worker_running.swap(true, Ordering::AcqRel)
            {
                return Err("Riplet is still busy. Try again shortly.".into());
            }
        }
        REWRITE_CANCELLED.store(false, Ordering::Release);
        streaming::release_warm_server();
        let result = (|| {
            let mut server = TextEngine::acquire(&settings, &REWRITE_CANCELLED)?;
            let result = server.rewrite(&text, &REWRITE_CANCELLED, |chunk| match &language {
                Some(language) => prompt::translate_into(chunk, language),
                None => prompt::edit(chunk, prompt::IMPROVE),
            })?;
            server.release(settings.warm_minutes);
            Ok(result)
        })();
        manager.worker_running.store(false, Ordering::Release);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(super) async fn import_audio(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    path: Option<PathBuf>,
) -> Result<(), String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let file = match path {
            Some(p) => p,
            None => match platform::pick_audio()? {
                Some(p) => p,
                None => return Ok(()),
            },
        };
        process_file(&app, &manager, file, Task::Import, None)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(super) async fn retranscribe(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<DictationManager>>,
    id: i64,
    language: String,
) -> Result<(), String> {
    if !crate::languages::supported(&language) {
        return Err("Choose a supported language.".into());
    }
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entry = manager.storage.get_history(id)?;
        let path = recording_path(
            &app,
            &manager
                .storage
                .history_audio(id)?
                .ok_or("This entry has no audio.")?,
        )?;
        let previous = if entry.final_text.is_empty() {
            entry.raw_transcript
        } else {
            entry.final_text
        };
        process_file(&app, &manager, path, Task::Retry(previous), Some(language))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_tasks_override_fast_mode_and_keep_warm_setting() {
        for task in [Task::Translate, Task::Edit(String::new()), Task::Dictate] {
            let mut s = Settings::default();
            s.fast_mode = true;
            s.warm_minutes = 5;
            let style = if matches!(task, Task::Dictate) {
                "formal"
            } else {
                ""
            };
            configure_mode(&mut s, &task, style);
            assert!(!s.fast_mode);
            assert_eq!(s.warm_minutes, 5);
        }
        let mut s = Settings::default();
        configure_mode(&mut s, &Task::Dictate, "verbatim");
        assert!(s.fast_mode);
    }

    #[test]
    fn a_model_is_not_used_for_a_language_it_does_not_know() {
        let mut settings = Settings {
            speech_model_path: Some("parakeet-tdt-0.6b-v3.q8_0.gguf".into()),
            ..Settings::default()
        };
        for (language, known) in [("auto", true), ("de-DE", true), ("af-ZA", true), ("ja-JP", false)] {
            settings.language = language.into();
            assert_eq!(check_language(&settings).is_ok(), known, "{language}");
        }
        settings.speech_server.on = true;
        assert!(check_language(&settings).is_ok());
        settings.speech_server.on = false;
        settings.speech_model_path = Some("ggml-small-q8_0.bin".into());
        assert!(check_language(&settings).is_ok());
    }

    #[test]
    fn snippet_is_a_whole_utterance() {
        assert_eq!(trigger(" Meine   SIGNATUR! "), trigger("meine Signatur"));
        assert_ne!(trigger("Bitte meine Signatur"), trigger("meine Signatur"));
    }
}

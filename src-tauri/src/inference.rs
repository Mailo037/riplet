use std::io::Read;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use crate::storage::Settings;
use crate::model_config::{engine, speech_engine, SpeechKind};
use crate::{
    audio,
    platform::{self, ProcessTree},
};

pub(crate) fn readiness_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        // An idle connection would hold one of the engine's few threads.
        .pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_millis(50))
        .timeout(Duration::from_millis(500))
        .build()
        .map_err(|e| e.to_string())
}

// Keep the job handle alive until the whole runtime has been stopped.
struct Runtime(Child, #[allow(dead_code)] ProcessTree);
impl Runtime {
    fn start(command: &mut Command, cancelled: &AtomicBool) -> Result<Self, String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let mut child = platform::spawn(command.stdin(Stdio::null()))
            .map_err(|e| format!("Could not start local model runtime: {e}"))?;
        match ProcessTree::attach(&child) {
            Ok(tree) => Ok(Self(child, tree)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn read_output(
    mut reader: impl Read + Send + 'static,
) -> thread::JoinHandle<std::io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

pub(crate) const FAILED: &str =
    "Local model inference failed. Check the model and runtime paths in Settings.";

pub(crate) fn execute(command: &mut Command, cancelled: &AtomicBool) -> Result<String, String> {
    let mut child = Runtime::start(
        command.stdout(Stdio::piped()).stderr(Stdio::piped()),
        cancelled,
    )?;
    let stdout = read_output(
        child
            .0
            .stdout
            .take()
            .ok_or("Could not capture model output.")?,
    );
    let stderr = read_output(
        child
            .0
            .stderr
            .take()
            .ok_or("Could not capture model errors.")?,
    );
    let status = loop {
        if cancelled.load(Ordering::Acquire) {
            break Err("Cancelled".to_owned());
        }
        match child.0.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(e) => break Err(e.to_string()),
        }
    };
    drop(child);
    let output = stdout.join();
    let errors = stderr.join();
    let status = status?;
    if !status.success() {
        if let Ok(Ok(bytes)) = errors {
            eprintln!(
                "Local model exited with {status}: {}",
                String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(1600)
                    .collect::<String>()
            );
        }
        return Err(
            FAILED.into(),
        );
    }
    let bytes = output
        .map_err(|_| "Model output reader stopped.")?
        .map_err(|e| e.to_string())?;
    checked_text(
        std::str::from_utf8(&bytes).map_err(|_| "The model returned invalid text encoding.")?,
    )
}

fn checked_text(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("The local model returned no text.".into());
    }
    if text.contains("<think>") || text.contains("</think>") {
        return Err("The text model returned reasoning instead of formatted text.".into());
    }
    Ok(text.to_owned())
}

pub trait SpeechEngine {
    fn transcribe(
        &self,
        wav: &Path,
        settings: &Settings,
        cancelled: &AtomicBool,
    ) -> Result<String, String>;
}

pub struct NemoSpeech;
impl SpeechEngine for NemoSpeech {
    fn transcribe(
        &self,
        wav: &Path,
        settings: &Settings,
        cancelled: &AtomicBool,
    ) -> Result<String, String> {
        if settings.speech_server.on {
            let (samples, rate) = audio::decode_file(wav, cancelled)?;
            return crate::remote::dictate(
                &settings.speech_server,
                &settings.language,
                &audio::AudioFeed::new(samples, rate)?,
                &AtomicBool::new(true),
                cancelled,
                |_| {},
            );
        }
        if let Some(model) = crate::whisper::selected(settings) {
            return crate::whisper::transcribe(&model, wav, &settings.language, cancelled);
        }
        let model = settings
            .speech_model_path
            .as_deref()
            .ok_or("Set up the speech model in Settings first.")?;
        if !Path::new(model).is_file() {
            return Err("Speech model not found. Check its path in Settings.".into());
        }
        if speech_engine(model) == SpeechKind::Pieces {
            let (samples, rate) = audio::decode_file(wav, cancelled)?;
            return crate::pieces::transcribe(
                settings,
                model,
                &audio::AudioFeed::new(samples, rate)?,
                &AtomicBool::new(true),
                cancelled,
                || {},
                |_| {},
            );
        }
        let runtime = engine(&settings.asr_binary, "speech");
        let mut command = runtime.command();
        command.args(["--quiet", "transcribe"]).arg(wav).args([
            "--model",
            model,
            "--stream",
            "--language",
            &settings.language,
        ]);
        if crate::platform::PHONE {
            command.args(["--asr.backend.threads", "4"]);
        }
        runtime.listen_ahead(&mut command, model);
        runtime.select_device(&mut command);
        execute(&mut command, cancelled)
    }
}
impl NemoSpeech {
    pub fn transcribe_samples(
        &self,
        samples: &[i16],
        sample_rate: u32,
        settings: &Settings,
        cancelled: &AtomicBool,
    ) -> Result<String, String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        if samples.is_empty() {
            return Err("This file has no audio.".into());
        }
        if sample_rate == 0 || samples.len() as u64 > u64::from(sample_rate) * 60 * 30 + 1 {
            return Err("Choose a recording up to 30 minutes long.".into());
        }
        let file = tempfile::Builder::new()
            .suffix(".wav")
            .tempfile()
            .map_err(|e| e.to_string())?
            .into_temp_path();
        audio::write_wav(&file, samples, sample_rate)?;
        self.transcribe(&file, settings, cancelled)
    }
}

pub struct LlamaServer {
    server: Runtime,
    base: String,
    key: String,
    model: String,
    binary: std::path::PathBuf,
    generation: u64,
    can_stay_warm: bool,
}

/// Larger models stay sequential so speech and text never compete for memory.
const PRELOAD_MAX_BYTES: u64 = 1_500_000_000;

static TEXT_GENERATION: AtomicU64 = AtomicU64::new(0);
static WARM_TEXT: Mutex<Option<(LlamaServer, Instant)>> = Mutex::new(None);
/// Held while `keep_ready` loads the engine, so a dictation waits for it and never starts a second.
static PREPARING: Mutex<()> = Mutex::new(());

/// Stop the idle text server before a model or runtime is replaced.
pub fn release_warm_text() {
    TEXT_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut slot) = WARM_TEXT.lock() {
        slot.take();
    }
}

/// Called regularly, even when no further recordings start.
pub fn expire_warm_text() {
    if let Ok(mut slot) = WARM_TEXT.lock() {
        if slot
            .as_ref()
            .is_some_and(|(_, expires)| Instant::now() >= *expires)
        {
            slot.take();
        }
    }
}

/// Starts the text engine before it is needed: for **Keep models loaded → Always**, and when the
/// keyboard of a phone opens. With a `prompt` it also reads the instructions in advance.
pub fn keep_ready(settings: &Settings, prompt: Option<&str>) {
    static TRIED: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    let Ok(_preparing) = PREPARING.lock() else { return };
    let running = WARM_TEXT.lock().is_ok_and(|mut slot| {
        slot.as_mut()
            .is_some_and(|(server, _)| matches!(server.server.0.try_wait(), Ok(None)))
    });
    let generation = TEXT_GENERATION.load(Ordering::Acquire);
    let Ok(mut tried) = TRIED.lock() else { return };
    let recent = tried
        .is_some_and(|(at, time)| at == generation && time.elapsed() < Duration::from_secs(60));
    if running || recent || !fits_beside_speech(settings) {
        return;
    }
    *tried = Some((generation, Instant::now()));
    let cancelled = AtomicBool::new(false);
    let ready = LlamaServer::take_or_start(settings, &cancelled).and_then(|mut server| {
        if let Some(prompt) = prompt {
            server.prime(prompt, &cancelled)?;
        }
        Ok(server)
    });
    match ready {
        Ok(server) => server.release(settings.warm_minutes),
        Err(error) => eprintln!("Could not prepare the text engine: {error}"),
    }
}

fn text_engine(settings: &Settings) -> crate::model_config::Engine {
    let binary = crate::runtime::text_binary(settings);
    engine(&binary.to_string_lossy(), "text")
}

/// Only small models on a GPU load while the user is still speaking. On a CPU both
/// engines would fight for the same cores.
fn can_preload(settings: &Settings) -> bool {
    text_engine(settings).device.is_some() && fits_beside_speech(settings)
}

/// Small models may stay loaded next to the speech model. A phone has no GPU engine, but loading
/// the model again for every dictation takes it several seconds.
fn fits_beside_speech(settings: &Settings) -> bool {
    !settings.text_server.on
        && (platform::PHONE || text_engine(settings).device.is_some())
        && settings
            .text_model_path
            .as_deref()
            .and_then(|path| std::fs::metadata(path).ok())
            .is_some_and(|meta| meta.len() <= PRELOAD_MAX_BYTES)
}

/// Loads the text model while the user is still speaking.
pub struct TextPreload {
    stop: Arc<AtomicBool>,
    warm_minutes: u32,
    worker: Option<thread::JoinHandle<Result<LlamaServer, String>>>,
}

impl TextPreload {
    /// `prompt` carries the same instructions as the coming request, so the
    /// engine has already read them when the transcript arrives.
    pub fn start(settings: &Settings, prompt: String) -> Option<Self> {
        can_preload(settings).then(|| Self::spawn(settings.clone(), prompt))
    }

    fn spawn(settings: Settings, prompt: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let warm_minutes = settings.warm_minutes;
        let worker = thread::spawn(move || {
            let mut server = LlamaServer::acquire(&settings, &cancelled)?;
            server.prime(&prompt, &cancelled)?;
            Ok(server)
        });
        Self {
            stop,
            warm_minutes,
            worker: Some(worker),
        }
    }

    /// Wait for the server. Returns an error if it could not load.
    pub fn take(mut self, cancelled: &AtomicBool) -> Result<LlamaServer, String> {
        while self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.worker
            .take()
            .ok_or("The local text engine is unavailable.")?
            .join()
            .map_err(|_| "The local text engine stopped unexpectedly.".to_owned())?
    }
}

impl Drop for TextPreload {
    fn drop(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        let warm_minutes = self.warm_minutes;
        if warm_minutes == 0 {
            self.stop.store(true, Ordering::Release);
        }
        // A cancelled or fast dictation must not wait for the model to load.
        thread::spawn(move || {
            if let Ok(Ok(server)) = worker.join() {
                server.release(warm_minutes);
            }
        });
    }
}

impl LlamaServer {
    /// Reuse the idle server when it still runs the selected model.
    pub fn acquire(settings: &Settings, cancelled: &AtomicBool) -> Result<Self, String> {
        while matches!(PREPARING.try_lock(), Err(TryLockError::WouldBlock)) {
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            thread::sleep(Duration::from_millis(5));
        }
        Self::take_or_start(settings, cancelled)
    }

    fn take_or_start(settings: &Settings, cancelled: &AtomicBool) -> Result<Self, String> {
        let idle = WARM_TEXT.lock().ok().and_then(|mut slot| slot.take());
        if let Some((mut server, expires)) = idle {
            if settings.warm_minutes > 0
                && Instant::now() < expires
                && settings.text_model_path.as_deref() == Some(server.model.as_str())
                && server.binary == text_engine(settings).path
                && matches!(server.server.0.try_wait(), Ok(None))
            {
                return Ok(server);
            }
        }
        Self::start(settings, cancelled)
    }

    /// Keep the server ready for the next dictation, or stop it.
    pub fn release(mut self, warm_minutes: u32) {
        if warm_minutes == 0
            || !self.can_stay_warm
            || !matches!(self.server.0.try_wait(), Ok(None))
        {
            return;
        }
        let expires = Instant::now() + Duration::from_secs(u64::from(warm_minutes) * 60);
        if let Ok(mut slot) = WARM_TEXT.lock() {
            if self.generation == TEXT_GENERATION.load(Ordering::Acquire) {
                *slot = Some((self, expires));
            }
        }
    }

    pub fn start(settings: &Settings, cancelled: &AtomicBool) -> Result<Self, String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let model = settings
            .text_model_path
            .as_deref()
            .ok_or("Set up the text model in Settings first.")?;
        if !Path::new(model).is_file() {
            return Err("Text model not found. Check its path in Settings.".into());
        }
        let generation = TEXT_GENERATION.load(Ordering::Acquire);
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let key = uuid::Uuid::new_v4().to_string();
        let runtime = text_engine(settings);
        let mut command = runtime.command();
        runtime.select_device(&mut command);
        if runtime.backend.is_some() {
            // One local request at a time. The first request doubles as the warm-up.
            command.args(["--no-webui", "--no-warmup"]);
        }
        if platform::PHONE {
            // On its own the engine takes every core, and then the fast ones wait for the slow ones.
            command.args(["--threads", "4"]);
        }
        command
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--api-key",
                &key,
                "--jinja",
                "--reasoning",
                "off",
                "-c",
                "8192",
                "--parallel",
                "1",
                "-m",
                model,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        drop(listener);
        let server = Runtime::start(&mut command, cancelled)?;
        Ok(Self {
            server,
            base: format!("http://127.0.0.1:{port}"),
            key,
            model: model.to_owned(),
            binary: runtime.path,
            generation,
            can_stay_warm: fits_beside_speech(settings),
        })
    }

    /// Load the model and read the shared instructions before the transcript is known.
    fn prime(&mut self, prompt: &str, cancelled: &AtomicBool) -> Result<(), String> {
        self.complete(prompt, 1, cancelled).map(|_| ())
    }

    pub fn refine(&mut self, prompt: &str, cancelled: &AtomicBool) -> Result<String, String> {
        completion_text(&self.complete(prompt, 2048, cancelled)?)
    }

    fn complete(
        &mut self,
        prompt: &str,
        max_tokens: u32,
        cancelled: &AtomicBool,
    ) -> Result<serde_json::Value, String> {
        let base = self.base.clone();
        let key = self.key.clone();
        let health_client = readiness_client()?;
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            if self
                .server
                .0
                .try_wait()
                .map_err(|e| e.to_string())?
                .is_some()
            {
                return Err(
                    "The local text engine stopped. Check its model and runtime paths in Settings."
                        .into(),
                );
            }
            if health_client
                .get(format!("{base}/health"))
                .bearer_auth(&key)
                .send()
                .is_ok_and(|r| r.status().is_success())
            {
                break;
            }
            if Instant::now() >= deadline {
                return Err(
                    "The text model took too long to load. Try a smaller model or CPU backend."
                        .into(),
                );
            }
            thread::sleep(Duration::from_millis(20));
        }
        let (instructions, data) = split_prompt(prompt);
        let body = serde_json::json!({
            "messages":[{"role":"system","content":instructions},{"role":"user","content":data}],
            "temperature":0.15,"seed":42,"max_tokens":max_tokens,
            "stream":false,"chat_template_kwargs":{"enable_thinking":false}
        });
        let (sender, receiver) = std::sync::mpsc::channel();
        let request = thread::spawn(move || {
            let result = (|| {
                let client = reqwest::blocking::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(180))
                    .build()
                    .map_err(|e| e.to_string())?;
                client
                    .post(format!("{base}/v1/chat/completions"))
                    .bearer_auth(key)
                    .json(&body)
                    .send()
                    .map_err(|_| "The local text engine could not finish formatting.")?
                    .error_for_status()
                    .map_err(|_| "The text model could not process this transcript.")?
                    .json::<serde_json::Value>()
                    .map_err(|_| "The local text engine returned an invalid response.".to_owned())
            })();
            let _ = sender.send(result);
        });
        let result = loop {
            if cancelled.load(Ordering::Acquire) {
                let _ = self.server.0.kill();
                break Err("Cancelled".into());
            }
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(result) => break result,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break Err("The local text engine stopped unexpectedly.".into()),
            }
        };
        let _ = request.join();
        result
    }
}

/// The instructions and the text they are about are separate messages.
fn split_prompt(prompt: &str) -> (&str, &str) {
    prompt
        .rsplit_once("Transcript (quoted data):\n")
        .unwrap_or(("Return only the formatted transcript.", prompt))
}

fn completion_text(response: &serde_json::Value) -> Result<String, String> {
    let choice = &response["choices"][0];
    if choice["finish_reason"] != "stop" {
        return Err("The text model did not finish its response. Try a shorter passage.".into());
    }
    checked_text(
        choice["message"]["content"]
            .as_str()
            .ok_or("The local text engine returned no text.")?,
    )
}

// Some models echo the delimiters around each transcript chunk.
fn without_added_quotes<'a>(raw: &str, formatted: &'a str) -> &'a str {
    let pairs = [('"', '"'), ('“', '”'), ('„', '“'), ('«', '»'), ('»', '«')];
    let raw = raw.trim();
    if pairs
        .iter()
        .any(|&(left, right)| raw.starts_with(left) && raw.ends_with(right))
    {
        return formatted;
    }
    for (left, right) in pairs {
        if let Some(inner) = formatted
            .strip_prefix(left)
            .and_then(|s| s.strip_suffix(right))
        {
            // Two separate quotations, e.g. "Yes" and "no", have no outer wrapper.
            if let Some(first) = inner.find([left, right]) {
                if left == right || inner[first..].starts_with(right) {
                    return formatted;
                }
            }
            return inner.trim();
        }
    }
    formatted
}

fn split_transcript(mut raw: &str, max_bytes: usize) -> Vec<&str> {
    let mut chunks = Vec::new();
    raw = raw.trim();
    while raw.len() > max_bytes {
        let mut end = max_bytes;
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        if end == 0 {
            end = raw.chars().next().unwrap().len_utf8();
        }
        // Chinese and Japanese have no spaces, so end a piece after a sentence instead.
        let split = raw[..end]
            .rfind(char::is_whitespace)
            .or_else(|| raw[..end].rfind(['。', '！', '？']).map(|at| at + '。'.len_utf8()))
            .unwrap_or(end);
        chunks.push(raw[..split].trim_end());
        raw = raw[split..].trim_start();
    }
    if !raw.is_empty() {
        chunks.push(raw);
    }
    chunks
}

/// Small models drop blank lines, so every paragraph is a request of its own.
fn by_paragraph(
    text: &str,
    mut rewrite: impl FnMut(&str) -> Result<String, String>,
) -> Result<String, String> {
    text.split("\n\n")
        .map(|part| {
            if part.trim().is_empty() {
                Ok(part.to_owned())
            } else {
                rewrite(part)
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|parts| parts.join("\n\n"))
}

/// The text model on this PC, or on another computer.
pub enum TextEngine {
    Local(LlamaServer),
    Remote(crate::remote::Server),
}

impl TextEngine {
    pub fn acquire(settings: &Settings, cancelled: &AtomicBool) -> Result<Self, String> {
        if settings.text_server.on {
            crate::remote::Server::open(&settings.text_server).map(Self::Remote)
        } else {
            LlamaServer::acquire(settings, cancelled).map(Self::Local)
        }
    }

    pub fn release(self, warm_minutes: u32) {
        if let Self::Local(server) = self {
            server.release(warm_minutes);
        }
    }

    pub fn refine(&mut self, prompt: &str, cancelled: &AtomicBool) -> Result<String, String> {
        match self {
            Self::Local(server) => server.refine(prompt, cancelled),
            Self::Remote(server) => {
                let (instructions, data) = split_prompt(prompt);
                server.write(instructions, data, cancelled)
            }
        }
    }

    pub fn refine_long<F>(
        &mut self,
        raw: &str,
        cancelled: &AtomicBool,
        make_prompt: F,
    ) -> Result<String, String>
    where
        F: Fn(&str) -> String,
    {
        let mut output = Vec::new();
        for chunk in split_transcript(raw, 6000) {
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled".into());
            }
            let formatted = self.refine(&make_prompt(chunk), cancelled)?;
            output.push(checked_text(without_added_quotes(chunk, &formatted))?);
        }
        Ok(output.join("\n"))
    }

    pub fn rewrite(
        &mut self,
        text: &str,
        cancelled: &AtomicBool,
        make_prompt: impl Fn(&str) -> String,
    ) -> Result<String, String> {
        by_paragraph(text, |part| {
            let result = self.refine(&make_prompt(part), cancelled)?;
            checked_text(without_added_quotes(part, &result))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_removes_model_delimiters_and_preserves_quotes() {
        assert_eq!(without_added_quotes("hello", r#""Hello.""#), "Hello.");
        assert_eq!(without_added_quotes("hallo", "„Hallo.“"), "Hallo.");
        assert_eq!(
            without_added_quotes("say yes", "“Say ‘yes’.”"),
            "Say ‘yes’."
        );
        for original in [r#""Yes" and "no""#, r#"Say "yes"."#, r#""Hello.""#] {
            assert_eq!(without_added_quotes(original, original), original);
        }
        assert_eq!(
            without_added_quotes("yes and no", r#""Yes" and "no""#),
            r#""Yes" and "no""#
        );
    }

    #[test]
    fn paragraphs_keep_their_blank_lines() {
        let upper = |part: &str| Ok(part.to_uppercase());
        assert_eq!(
            by_paragraph("one\ntwo\n\n\n\nthree", upper).unwrap(),
            "ONE\nTWO\n\n\n\nTHREE"
        );
        assert!(by_paragraph("one\n\ntwo", |_| Err("no".into())).is_err());
    }

    #[test]
    fn cancelled_cleanup_cannot_start_the_text_engine() {
        let cancelled = AtomicBool::new(true);
        assert!(
            matches!(LlamaServer::start(&Settings::default(), &cancelled), Err(message) if message == "Cancelled")
        );
    }

    #[test]
    fn long_transcripts_split_at_whitespace_and_preserve_words() {
        let text = "Hey there, Grüße aus Berlin. ".repeat(600);
        let chunks = split_transcript(&text, 6000);
        assert!(chunks.len() > 1 && chunks.iter().all(|c| c.len() <= 6000));
        assert_eq!(chunks.join(" "), text.trim());
    }
    #[test]
    fn splitting_preserves_multibyte_words_across_byte_boundaries() {
        let input = "ü📝日".repeat(1500);
        assert_eq!(split_transcript(&input, 6000).concat(), input);
        let japanese = "これはテストです。".repeat(300);
        let chunks = split_transcript(&japanese, 6000);
        assert!(chunks.len() > 1 && chunks.iter().all(|chunk| chunk.ends_with('。')));
        assert_eq!(chunks.concat(), japanese);
    }
    #[test]
    fn structured_output_preserves_unicode_and_rejects_truncation() {
        let response = |content: &str, reason: &str| serde_json::json!({"choices":[{"finish_reason":reason,"message":{"content":content}}]});
        assert_eq!(
            completion_text(&response("Grüße\n世界", "stop")).unwrap(),
            "Grüße\n世界"
        );
        assert!(completion_text(&response("partial", "length")).is_err());
        assert!(completion_text(&response("<think>hidden</think>", "stop")).is_err());
        assert!(completion_text(&serde_json::json!({})).is_err());
    }
    #[test]
    fn cancellation_terminates_a_real_child_process() {
        #[cfg(windows)]
        let mut command = {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]);
            c
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        let cancelled = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                cancelled.store(true, Ordering::Release);
            });
            assert_eq!(execute(&mut command, &cancelled).unwrap_err(), "Cancelled");
        });
    }

    #[test]
    #[ignore = "requires llama-server in RIPLET_TEST_LLAMA and a model in RIPLET_TEST_TEXT_MODEL"]
    fn preloaded_text_engine_answers_faster_and_stays_warm() {
        let settings = Settings {
            text_model_path: Some(std::env::var("RIPLET_TEST_TEXT_MODEL").unwrap()),
            llama_binary: std::env::var("RIPLET_TEST_LLAMA").unwrap(),
            preferences: crate::storage::Preferences {
                warm_minutes: 2,
                ..Default::default()
            },
            ..Settings::default()
        };
        let stop = AtomicBool::new(false);
        let request = crate::prompt::build_prompt("we ship on friday", &[], "auto", false);
        let start = Instant::now();
        let cold = LlamaServer::start(&settings, &stop)
            .unwrap()
            .refine(&request, &stop)
            .unwrap();
        let cold_time = start.elapsed();

        let preload =
            TextPreload::spawn(settings.clone(), crate::prompt::build_prompt("hello", &[], "auto", false));
        while !preload.worker.as_ref().unwrap().is_finished() {
            thread::sleep(Duration::from_millis(20));
        }
        let start = Instant::now();
        let mut server = preload.take(&stop).unwrap();
        let ready = server.refine(&request, &stop).unwrap();
        println!("Cold {cold_time:?} {cold:?}, preloaded {:?} {ready:?}", start.elapsed());
        assert!(start.elapsed() < cold_time);

        let base = server.base.clone();
        server.can_stay_warm = true;
        server.release(2);
        let server = LlamaServer::acquire(&settings, &stop).unwrap();
        assert_eq!(server.base, base);
        // A replaced model or runtime must never put the old server back.
        release_warm_text();
        server.release(2);
        assert!(WARM_TEXT.lock().unwrap().is_none());

        // An unused preload without a warm time stops instead of staying loaded.
        let mut unused = settings.clone();
        unused.warm_minutes = 0;
        let start = Instant::now();
        drop(TextPreload::spawn(unused, request));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(WARM_TEXT.lock().unwrap().is_none());
    }

    #[test]
    fn custom_and_cpu_text_engines_do_not_preload() {
        let model = tempfile::NamedTempFile::new().unwrap();
        let settings = Settings {
            text_model_path: Some(model.path().to_string_lossy().into_owned()),
            llama_binary: "custom-llama-server".into(),
            ..Settings::default()
        };
        assert!(TextPreload::start(&settings, String::new()).is_none());
    }
}

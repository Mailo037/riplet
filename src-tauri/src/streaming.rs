use crate::audio::AudioFeed;
use crate::model_config::SpeechKind;
use crate::storage::Settings;
use serde_json::{json, Value};
use std::net::{TcpListener, TcpStream};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tungstenite::{client as websocket_client, Message};

/// Tells the person why no words are on the screen yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Words {
    /// The engine is still loading. Everything said meanwhile is kept.
    #[default]
    Loading,
    Live,
    /// This engine reads the whole recording at its end.
    After,
}

pub struct SpeechStream {
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<String, String>>>,
}

impl SpeechStream {
    pub fn start(
        settings: Settings,
        feed: AudioFeed,
        cancelled: Arc<AtomicBool>,
        words: impl FnMut(Words) + Send + 'static,
        partial: impl FnMut(String) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = stop.clone();
        let cancelled_worker = cancelled.clone();
        let worker = thread::spawn(move || {
            run(settings, feed, &stop_worker, &cancelled_worker, words, partial)
        });
        Self {
            stop,
            cancelled,
            worker: Some(worker),
        }
    }

    pub fn finish(mut self) -> Result<String, String> {
        self.stop.store(true, Ordering::Release);
        self.worker
            .take()
            .ok_or("Speech worker is unavailable.")?
            .join()
            .map_err(|_| "The local speech worker stopped unexpectedly.".to_owned())?
    }

    pub fn is_finished(&self) -> bool {
        self.worker
            .as_ref()
            .is_none_or(|worker| worker.is_finished())
    }
}

impl Drop for SpeechStream {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.cancelled.store(true, Ordering::Release);
            let _ = worker.join();
        }
    }
}

struct Server {
    child: std::process::Child,
    _tree: crate::platform::ProcessTree,
    port: u16,
    key: String,
    model: String,
    binary: String,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static CACHE_GENERATION: AtomicU64 = AtomicU64::new(0);
static WARM_SERVER: OnceLock<Mutex<Option<(Server, Instant)>>> = OnceLock::new();

/// Stop the idle speech server before a model/runtime is replaced.
pub fn release_warm_server() {
    CACHE_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Some(cache) = WARM_SERVER.get() {
        if let Ok(mut slot) = cache.lock() {
            let _ = slot.take();
        }
    }
}

/// Called regularly, even when no further recordings start.
pub fn expire_warm_server() {
    if let Some(cache) = WARM_SERVER.get() {
        if let Ok(mut slot) = cache.lock() {
            if slot
                .as_ref()
                .is_some_and(|(_, expires)| Instant::now() >= *expires)
            {
                slot.take();
            }
        }
    }
}

/// Starts the speech engine before it is needed, for **Keep models loaded → Always**.
pub fn keep_ready(settings: &Settings) {
    // An engine that cannot start is not tried again every moment.
    static TRIED: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    if settings.speech_server.on {
        return;
    }
    let Some(model) = settings.speech_model_path.as_deref() else {
        return;
    };
    let kind = crate::model_config::speech_engine(model);
    if kind == SpeechKind::Whisper || !std::path::Path::new(model).is_file() {
        return;
    }
    let running = WARM_SERVER.get().is_some_and(|cache| {
        cache.lock().is_ok_and(|mut slot| {
            slot.as_mut()
                .is_some_and(|(server, _)| matches!(server.child.try_wait(), Ok(None)))
        })
    });
    let generation = CACHE_GENERATION.load(Ordering::Acquire);
    let Ok(mut tried) = TRIED.lock() else { return };
    let recent = tried
        .is_some_and(|(at, time)| at == generation && time.elapsed() < Duration::from_secs(60));
    if running || recent {
        return;
    }
    *tried = Some((generation, Instant::now()));
    drop(tried);
    let result = acquire_server(settings, model, &AtomicBool::new(false))
        .map_err(Failure::Fatal)
        .and_then(|mut lease| {
            let (port, key) = lease.address()?;
            // A dictation may take the engine from here on, even while it is still loading.
            lease.keep(settings.warm_minutes);
            drop(lease);
            wait_ready(port, || Ok(()))?;
            // The very first request can take seconds, for example after a driver update.
            if kind == SpeechKind::Pieces {
                return crate::pieces::warm_up(port, &key);
            }
            let feed = AudioFeed::new(vec![0; 16_000], 16_000)?;
            stream(
                &mut connect_socket(port, &key)?,
                settings,
                &feed,
                &AtomicBool::new(true),
                &AtomicBool::new(false),
                &mut 0,
                |_| {},
            )
            .map(|_| ())
        });
    if let Err(error) = result {
        eprintln!("Could not prepare the speech engine: {error:?}");
    }
}

pub(crate) struct ServerLease {
    server: Option<Server>,
    warm_minutes: u32,
    generation: u64,
}

impl ServerLease {
    pub(crate) fn address(&self) -> Result<(u16, String), Failure> {
        let server = self
            .server
            .as_ref()
            .ok_or("The local speech engine is unavailable.")?;
        Ok((server.port, server.key.clone()))
    }
    /// Without this the engine ends together with the lease.
    pub(crate) fn keep(&mut self, minutes: u32) {
        self.warm_minutes = minutes;
    }
}

impl Drop for ServerLease {
    fn drop(&mut self) {
        let Some(mut server) = self.server.take() else {
            return;
        };
        if self.warm_minutes == 0 || server.child.try_wait().ok().flatten().is_some() {
            return;
        }
        let expires = Instant::now() + Duration::from_secs(u64::from(self.warm_minutes) * 60);
        if let Ok(mut slot) = WARM_SERVER.get_or_init(|| Mutex::new(None)).lock() {
            if self.generation == CACHE_GENERATION.load(Ordering::Acquire) {
                *slot = Some((server, expires));
            }
        }
    }
}

#[derive(Default)]
struct Transcript {
    completed: Vec<String>,
    partial: String,
}
impl Transcript {
    fn text(&self) -> String {
        self.completed
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(self.partial.as_str()))
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn apply(&mut self, event: &Value) -> Result<bool, String> {
        match event.get("type").and_then(Value::as_str).unwrap_or("") {
            "conversation.item.input_audio_transcription.delta" => {
                self.partial.push_str(event.get("delta").and_then(Value::as_str).unwrap_or(""));
            },
            "conversation.item.input_audio_transcription.completed" => {
                if let Some(text) = event.get("transcript").and_then(Value::as_str) {
                    if !text.trim().is_empty() { self.completed.push(text.to_owned()); }
                }
                self.partial.clear();
            },
            "input_audio_buffer.committed" => return Ok(true),
            "error" => return Err("The local speech engine could not transcribe this recording. Check the runtime version and language in Settings.".into()),
            _ => {},
        }
        Ok(false)
    }
}

/// Losing the engine is not the end of a recording: every sample is still in the feed.
#[derive(Debug)]
pub(crate) enum Failure {
    Lost(&'static str),
    Fatal(String),
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Fatal(message)
    }
}
impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Fatal(message.to_owned())
    }
}

type Socket = tungstenite::WebSocket<TcpStream>;

pub(crate) const RESTARTS: u32 = 2;

fn run(
    settings: Settings,
    feed: AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    mut words: impl FnMut(Words),
    mut partial: impl FnMut(String),
) -> Result<String, String> {
    if settings.speech_server.on {
        words(Words::After);
        let server = &settings.speech_server;
        return crate::remote::dictate(server, &settings.language, &feed, stop, cancelled, partial);
    }
    if let Some(model) = crate::whisper::selected(&settings) {
        words(Words::After);
        return crate::whisper::dictate(&model, &settings.language, &feed, stop, cancelled);
    }
    let model = settings
        .speech_model_path
        .as_deref()
        .ok_or("Set up the speech model in Settings first.")?;
    if crate::model_config::speech_engine(model) == SpeechKind::Pieces {
        return crate::pieces::transcribe(
            &settings,
            model,
            &feed,
            stop,
            cancelled,
            || words(Words::Live),
            partial,
        );
    }
    let (text, mut lease) = transcribe(
        || {
            let lease = ready_server(&settings, model, cancelled)?;
            let (port, key) = lease.address()?;
            let socket = connect_socket(port, &key)?;
            words(Words::Live);
            Ok((socket, lease))
        },
        &settings,
        &feed,
        stop,
        cancelled,
        // Cancelling is not the engine's fault. The next try can start right away.
        |mut lease| lease.keep(settings.warm_minutes),
        |text| partial(text),
    )?;
    // Only an engine that did its work is worth keeping.
    lease.keep(settings.warm_minutes);
    Ok(text)
}

/// Sends the recording from its start again when the engine dies, stalls or hangs up.
/// The microphone keeps running meanwhile, so nothing that was said is lost.
fn transcribe<L>(
    mut open: impl FnMut() -> Result<(Socket, L), Failure>,
    settings: &Settings,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    mut unfinished: impl FnMut(L),
    mut partial: impl FnMut(String),
) -> Result<(String, L), String> {
    let mut restarts = 0;
    // Words on screen stay until the repeated recording has caught up with them.
    let mut shown = 0;
    loop {
        let mut cursor = 0;
        let mut connected = None;
        let result = open().and_then(|(mut socket, lease)| {
            connected = Some(Instant::now());
            let mut length = 0;
            let result = stream(
                &mut socket,
                settings,
                feed,
                stop,
                cancelled,
                &mut cursor,
                |text| {
                    length = text.len();
                    if length >= shown {
                        shown = 0;
                        partial(text);
                    }
                },
            );
            shown = shown.max(length);
            match result {
                Ok(text) => Ok((text, lease)),
                Err(error) => {
                    if matches!(&error, Failure::Fatal(message) if message == "Cancelled") {
                        unfinished(lease);
                    }
                    Err(error)
                }
            }
        });
        let reason = match result {
            Ok(done) => return Ok(done),
            Err(Failure::Fatal(message)) => return Err(message),
            Err(Failure::Lost(reason)) => reason,
        };
        if connected.is_some_and(|since| since.elapsed() >= Duration::from_secs(60)) {
            restarts = 0;
        }
        if restarts == RESTARTS {
            return Err("Riplet lost the speech engine. Try again.".into());
        }
        restarts += 1;
        eprintln!("Restarting live transcription: {reason}");
        // A long pause also ends the connection. Reconnect once there is something to say.
        while cursor > 0
            && !stop.load(Ordering::Acquire)
            && !cancelled.load(Ordering::Acquire)
            && feed.read(&mut cursor.clone())?.is_empty()
        {
            thread::sleep(Duration::from_millis(40));
        }
    }
}

/// An engine that has loaded its model.
pub(crate) fn ready_server(
    settings: &Settings,
    model: &str,
    cancelled: &AtomicBool,
) -> Result<ServerLease, Failure> {
    let mut lease = acquire_server(settings, model, cancelled)?;
    let (port, _) = lease.address()?;
    wait_ready(port, || {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let running = lease
            .server
            .as_mut()
            .is_some_and(|server| matches!(server.child.try_wait(), Ok(None)));
        if running {
            return Ok(());
        }
        Err("The speech engine stopped. Install a NeMo-Speech.cpp runtime with HTTP server support.".into())
    })?;
    Ok(lease)
}

fn wait_ready(port: u16, mut check: impl FnMut() -> Result<(), Failure>) -> Result<(), Failure> {
    let client = crate::inference::readiness_client()?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        check()?;
        if client
            .get(format!("http://127.0.0.1:{port}/ready"))
            .send()
            .is_ok_and(|r| r.status().is_success())
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("The speech model took too long to load.".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn stream(
    socket: &mut Socket,
    settings: &Settings,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    cursor: &mut usize,
    mut partial: impl FnMut(String),
) -> Result<String, Failure> {
    socket
        .get_mut()
        .set_read_timeout(Some(Duration::from_millis(40)))
        .map_err(|e| e.to_string())?;
    // Boosting dictionary words can overwhelm the audio. Match them after ASR.
    socket
        .send(Message::Text(
            json!({"type":"session.update", "session": {
                "sample_rate":feed.sample_rate, "language": settings.language,
                "automatic_punctuation":settings.fast_mode, "verbatim":!settings.fast_mode
            }})
            .to_string()
            .into(),
        ))
        .map_err(|_| Failure::Lost("could not configure the session"))?;
    let mut committed = false;
    let mut finish_deadline = None;
    let mut transcript = Transcript::default();
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        if !committed {
            // Once stop is observed, all captured samples are in the feed. A stop
            // racing an earlier empty read must not drop the last microphone frames.
            let stopped = stop.load(Ordering::Acquire);
            let audio = feed.read(cursor)?;
            if !audio.is_empty() {
                socket
                    .send(Message::Binary(audio.into()))
                    .map_err(|_| Failure::Lost("the engine stopped taking audio"))?;
            } else if stopped {
                socket
                    .send(Message::Text(
                        json!({"type":"input_audio_buffer.commit"})
                            .to_string()
                            .into(),
                    ))
                    .map_err(|_| Failure::Lost("the engine did not take the end"))?;
                committed = true;
                finish_deadline = Some(Instant::now() + Duration::from_secs(90));
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let event: Value = serde_json::from_str(&text)
                    .map_err(|_| "Invalid speech engine response.".to_owned())?;
                let done = transcript.apply(&event)?;
                partial(transcript.text());
                if done {
                    let _ = socket.close(None);
                    return Ok(transcript.text());
                }
            }
            Ok(Message::Close(_)) => return Err(Failure::Lost("the engine closed the connection")),
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(_) => return Err(Failure::Lost("the connection broke")),
        }
        if finish_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err("The speech engine took too long to finish transcription.".into());
        }
        // The socket timeout already paces the loop when no events arrive.
        // Drain queued deltas immediately, especially after commit.
    }
}

fn acquire_server(
    settings: &Settings,
    model: &str,
    cancelled: &AtomicBool,
) -> Result<ServerLease, String> {
    let runtime = crate::model_config::engine(&settings.asr_binary, "speech");
    let binary = &runtime.path;
    let binary_text = binary.to_string_lossy().into_owned();
    let now = Instant::now();
    let generation = CACHE_GENERATION.load(Ordering::Acquire);
    if let Some((mut server, expires)) = WARM_SERVER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
    {
        let reusable = settings.warm_minutes > 0
            && now < expires
            && server.model == model
            && server.binary == binary_text
            && server.child.try_wait().ok().flatten().is_none();
        if reusable {
            return Ok(ServerLease {
                server: Some(server),
                warm_minutes: 0,
                generation,
            });
        }
        drop(server);
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let key = uuid::Uuid::new_v4().to_string();
    let mut command = runtime.command();
    command
        .args([
            "--quiet",
            "serve",
            "--asr-model",
            model,
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--no-ui",
            "--read-timeout",
            "360",
        ])
        .env("NEMO_SPEECH_HTTP_API_KEY", &key)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Riplet sends a single microphone stream. The managed server defaults
    // to batching concurrent clients and warming up with synthetic audio.
    // An idle connection holds an HTTP thread for 5 seconds. With only 2 of
    // them a new dictation could wait that long for its first word.
    if runtime.backend.is_some() {
        command.args([
            "--no-warmup",
            "--threads",
            "4",
            "--asr.backend.threads",
            // A phone needs more of its slower cores to keep up with the voice.
            if crate::platform::PHONE { "4" } else { "2" },
        ]);
    }
    runtime.listen_ahead(&mut command, model);
    runtime.select_device(&mut command);
    drop(listener);
    let child = crate::platform::spawn(&mut command)
        .map_err(|e| format!("Could not start the local speech engine: {e}"))?;
    let tree = match crate::platform::ProcessTree::attach(&child) {
        Ok(tree) => tree,
        Err(error) => {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    Ok(ServerLease {
        server: Some(Server {
            child,
            _tree: tree,
            port,
            key,
            model: model.to_owned(),
            binary: binary_text,
        }),
        warm_minutes: 0,
        generation,
    })
}

fn connect_socket(port: u16, key: &str) -> Result<Socket, Failure> {
    // The v0.1.0 Windows release exposes /v1/realtime; newer versions use the
    // explicit ASR endpoint. Only fall back when the route itself is absent.
    for path in ["/v1/audio/transcriptions/realtime", "/v1/realtime"] {
        let connection = TcpStream::connect(("127.0.0.1", port))
            .map_err(|_| Failure::Lost("the engine is not reachable"))?;
        connection
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        connection
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        connection.set_nodelay(true).map_err(|e| e.to_string())?;
        match websocket_client(
            format!("ws://127.0.0.1:{port}{path}?api_key={key}").as_str(),
            connection,
        ) {
            Ok((socket, _)) => return Ok(socket),
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)))
                if response.status().as_u16() == 404 =>
            {
                continue
            }
            Err(_) => return Err(Failure::Lost("the engine did not answer")),
        }
    }
    Err("This speech engine has no live transcription endpoint. Update NeMo-Speech.cpp.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streaming_deltas_and_endpoint_results_do_not_duplicate_text() {
        let mut text = Transcript::default();
        text.apply(
            &json!({"type":"conversation.item.input_audio_transcription.delta","delta":"Hallo "}),
        )
        .unwrap();
        text.apply(
            &json!({"type":"conversation.item.input_audio_transcription.delta","delta":"CatWeb"}),
        )
        .unwrap();
        assert_eq!(text.text(), "Hallo CatWeb");
        text.apply(&json!({"type":"conversation.item.input_audio_transcription.completed","transcript":"Hallo CatWeb."})).unwrap();
        text.apply(
            &json!({"type":"conversation.item.input_audio_transcription.delta","delta":"Grüße"}),
        )
        .unwrap();
        assert_eq!(text.text(), "Hallo CatWeb.\nGrüße");
        assert!(text
            .apply(&json!({"type":"input_audio_buffer.committed"}))
            .unwrap());
        assert!(text.apply(&json!({"type":"error"})).is_err());
    }

    #[test]
    fn websocket_falls_back_only_when_the_new_endpoint_is_missing() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (first, _) = listener.accept().unwrap();
            let result = tungstenite::accept_hdr(
                first,
                |request: &tungstenite::handshake::server::Request, _response| {
                    assert!(request
                        .uri()
                        .path()
                        .ends_with("/audio/transcriptions/realtime"));
                    Err(tungstenite::http::Response::builder()
                        .status(404)
                        .body(None)
                        .unwrap())
                },
            );
            assert!(result.is_err());
            let (second, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept_hdr(
                second,
                |request: &tungstenite::handshake::server::Request, response| {
                    assert_eq!(request.uri().path(), "/v1/realtime");
                    assert_eq!(request.uri().query(), Some("api_key=test-key"));
                    Ok(response)
                },
            )
            .unwrap();
            socket
                .send(Message::Text(
                    json!({"type":"session.created"}).to_string().into(),
                ))
                .unwrap();
        });
        let mut socket = connect_socket(port, "test-key").unwrap();
        let event = socket.read().unwrap();
        assert!(event.into_text().unwrap().contains("session.created"));
        server.join().unwrap();
    }

    /// Plays the speech engine. Returns the audio it got, or hangs up after `limit` bytes.
    fn fake_engine(connection: TcpStream, limit: usize) -> Vec<u8> {
        let mut socket = tungstenite::accept(connection).unwrap();
        let mut audio = Vec::new();
        loop {
            match socket.read().unwrap() {
                Message::Binary(bytes) => audio.extend_from_slice(&bytes),
                Message::Text(text) if text.contains("commit") => break,
                _ => {}
            }
            if audio.len() >= limit {
                return audio;
            }
        }
        for event in [
            json!({"type":"conversation.item.input_audio_transcription.completed","transcript":"All of it."}),
            json!({"type":"input_audio_buffer.committed"}),
        ] {
            socket
                .send(Message::Text(event.to_string().into()))
                .unwrap();
        }
        audio
    }

    #[test]
    fn a_lost_engine_gets_the_whole_recording_again() {
        let samples: Vec<i16> = (0..32_000).map(|n| (n % 3000) as i16).collect();
        let expected: Vec<u8> = samples.iter().flat_map(|n| n.to_le_bytes()).collect();
        let feed = AudioFeed::for_test(samples, 16_000);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let engine = thread::spawn(move || {
            let first = fake_engine(listener.accept().unwrap().0, 20_000);
            let second = fake_engine(listener.accept().unwrap().0, usize::MAX);
            (first.len(), second)
        });
        let (stop, cancelled) = (AtomicBool::new(true), AtomicBool::new(false));
        let (text, opened) = {
            let mut opened = 0;
            transcribe(
                || {
                    opened += 1;
                    Ok((connect_socket(port, "test-key")?, opened))
                },
                &Settings::default(),
                &feed,
                &stop,
                &cancelled,
                |_| {},
                |_| {},
            )
            .unwrap()
        };
        assert_eq!((text.as_str(), opened), ("All of it.", 2));
        let (first, second) = engine.join().unwrap();
        assert!(first < expected.len());
        assert_eq!(second, expected);
    }

    #[test]
    fn restarting_ends_after_a_few_attempts() {
        let feed = AudioFeed::for_test(vec![0; 1600], 16_000);
        let (stop, cancelled) = (AtomicBool::new(true), AtomicBool::new(false));
        let mut opened = 0;
        let result = transcribe::<()>(
            || {
                opened += 1;
                Err(Failure::Lost("test"))
            },
            &Settings::default(),
            &feed,
            &stop,
            &cancelled,
            |_| {},
            |_| {},
        );
        assert!(result.is_err());
        assert_eq!(opened, RESTARTS + 1);
    }
}

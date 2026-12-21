use crate::audio::AudioFeed;
use crate::storage::Settings;
use serde_json::{json, Value};
use std::net::{TcpListener, TcpStream};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tungstenite::{client as websocket_client, Message};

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
        partial: impl FnMut(String) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = stop.clone();
        let cancelled_worker = cancelled.clone();
        let worker =
            thread::spawn(move || run(settings, feed, &stop_worker, &cancelled_worker, partial));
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
    _tree: crate::process::ProcessTree,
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

/// Called by the desktop watcher even when no further recordings start.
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

struct ServerLease {
    server: Option<Server>,
    warm_minutes: u32,
    generation: u64,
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

fn run(
    settings: Settings,
    feed: AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    mut partial: impl FnMut(String),
) -> Result<String, String> {
    if crate::languages::needs_whisper(&settings.language) {
        return crate::whisper::dictate(&settings.language, &feed, stop, cancelled);
    }
    let model = settings
        .speech_model_path
        .as_deref()
        .ok_or("Set up the speech model in Settings first.")?;
    let mut lease = acquire_server(&settings, model, cancelled)?;
    let server = lease
        .server
        .as_mut()
        .ok_or("The local speech engine is unavailable.")?;
    let port = server.port;
    let key = server.key.clone();
    let client = crate::inference::readiness_client()?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        if server
            .child
            .try_wait()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err("The speech engine stopped. Install a NeMo-Speech.cpp runtime with HTTP server support.".into());
        }
        if client
            .get(format!("http://127.0.0.1:{port}/ready"))
            .send()
            .is_ok_and(|r| r.status().is_success())
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err("The speech model took too long to load.".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let mut socket = connect_socket(port, &key)?;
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
        .map_err(|_| "Could not configure live transcription.".to_owned())?;
    let mut cursor = 0;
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
            let audio = feed.read(&mut cursor)?;
            if !audio.is_empty() {
                socket
                    .send(Message::Binary(audio.into()))
                    .map_err(|_| "Live transcription stopped receiving audio.".to_owned())?;
            } else if stopped {
                socket
                    .send(Message::Text(
                        json!({"type":"input_audio_buffer.commit"})
                            .to_string()
                            .into(),
                    ))
                    .map_err(|_| "Could not finish live transcription.".to_owned())?;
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
                    lease.warm_minutes = settings.warm_minutes;
                    return Ok(transcript.text());
                }
            }
            Ok(Message::Close(_)) => {
                return Err("Live transcription closed before the recording was finalized.".into())
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(_) => return Err("The connection to the local speech engine stopped.".into()),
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    // Riplet sends a single microphone stream. The managed server defaults
    // to batching concurrent clients and warming up with synthetic audio.
    if runtime.backend.is_some() {
        command.args([
            "--no-warmup",
            "--threads",
            "2",
            "--asr.backend.threads",
            "2",
        ]);
    }
    runtime.select_device(&mut command);
    drop(listener);
    let child = command
        .spawn()
        .map_err(|e| format!("Could not start the local speech engine: {e}"))?;
    let tree = match crate::process::ProcessTree::attach(&child) {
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

fn connect_socket(port: u16, key: &str) -> Result<tungstenite::WebSocket<TcpStream>, String> {
    // The v0.1.0 Windows release exposes /v1/realtime; newer versions use the
    // explicit ASR endpoint. Only fall back when the route itself is absent.
    for path in ["/v1/audio/transcriptions/realtime", "/v1/realtime"] {
        let connection = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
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
            Err(_) => return Err("Could not connect to the local streaming speech engine.".into()),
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
}

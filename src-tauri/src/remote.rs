//! Models on another computer: an online service or an own server. Both understand the
//! OpenAI format, so one client is enough. Nothing here runs until the person turns it on.

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, RequestBuilder};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audio::AudioFeed;
use crate::{pieces, secrets, whisper};

const RETRIES: u32 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub on: bool,
    /// As `address` writes it, for example `https://api.openai.com/v1`.
    pub url: String,
    pub model: String,
}

impl Connection {
    pub fn validate(&self) -> Result<(), String> {
        if self.model.len() > 256 || self.model.chars().any(char::is_control) {
            return Err("Choose another model name.".into());
        }
        if !self.url.is_empty() && address(&self.url)? != self.url {
            return Err(INVALID_ADDRESS.into());
        }
        if self.on && (self.url.is_empty() || self.model.trim().is_empty()) {
            return Err("Connect to a server and choose a model first.".into());
        }
        Ok(())
    }
}

const INVALID_ADDRESS: &str = "Enter a server address such as http://192.168.1.20:8080.";

/// Turns what the person typed into the base address of the server.
pub fn address(input: &str) -> Result<String, String> {
    let text = input.trim();
    let parse = |text: &str| Url::parse(text).map_err(|_| INVALID_ADDRESS.to_owned());
    let mut url = if text.contains("://") {
        parse(text)?
    } else {
        let plain = parse(&format!("http://{text}"))?;
        if own_network(&plain) {
            plain
        } else {
            parse(&format!("https://{text}"))?
        }
    };
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || text.len() > 2048
    {
        return Err(INVALID_ADDRESS.into());
    }
    // Without encryption anyone on the way could listen to the dictation and read the key.
    if url.scheme() == "http" && !own_network(&url) {
        return Err("Use https:// for a server outside your own network.".into());
    }
    let mut path = url.path().trim_end_matches('/').to_owned();
    for end in ["/chat/completions", "/audio/transcriptions", "/models"] {
        if let Some(start) = path.strip_suffix(end) {
            path = start.to_owned();
            break;
        }
    }
    url.set_path(if path.is_empty() { "/v1" } else { &path });
    Ok(url.to_string())
}

/// This PC, the home network, or a private network such as Tailscale.
fn own_network(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || (a == 100 && b & 0xc0 == 64)
        }
        Ok(IpAddr::V6(ip)) => {
            let first = ip.segments()[0];
            ip.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
        }
        Err(_) => {
            !host.contains('.')
                || [
                    ".local",
                    ".lan",
                    ".localhost",
                    ".internal",
                    ".home.arpa",
                    ".fritz.box",
                    ".ts.net",
                ]
                .iter()
                .any(|end| host.ends_with(end))
        }
    }
}

fn origin(address: &str) -> Result<String, String> {
    Url::parse(address)
        .map(|url| url.origin().ascii_serialization())
        .map_err(|_| INVALID_ADDRESS.into())
}

#[derive(Debug, PartialEq)]
enum Problem {
    Cancelled,
    Lost,
    Slow,
    Unreadable,
    Status(u16),
}

impl Problem {
    /// Worth another try after a moment.
    fn passes(&self) -> bool {
        matches!(self, Self::Lost | Self::Status(429 | 500..=599))
    }
}

impl From<Problem> for String {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Cancelled => "Cancelled",
            Problem::Lost => "Could not reach the server. Check the connection and the address in Settings → Models.",
            Problem::Slow => "The server took too long to answer.",
            Problem::Unreadable => "The server sent an answer Riplet does not understand.",
            Problem::Status(401 | 403) => "The server did not accept the API key. Check it in Settings → Models.",
            Problem::Status(404 | 405) => "The server does not know this address or model. Check both in Settings → Models.",
            Problem::Status(429) => "The server got too many requests, or your credit is used up.",
            Problem::Status(code) => return format!("The server reported an error: {code}"),
        }
        .into()
    }
}

pub struct Server {
    client: Client,
    base: String,
    model: String,
    key: Option<String>,
}

impl Server {
    pub fn open(connection: &Connection) -> Result<Self, String> {
        let key = secrets::load(&origin(&connection.url)?);
        Self::new(&connection.url, &connection.model, key)
    }

    fn new(base: &str, model: &str, key: Option<String>) -> Result<Self, String> {
        let base = address(base)?;
        let mut client = Client::builder()
            // A redirect could carry the recording to a server nobody chose.
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180));
        if Url::parse(&base).is_ok_and(|url| own_network(&url)) {
            client = client.no_proxy();
        }
        Ok(Self {
            client: client.build().map_err(|e| e.to_string())?,
            base,
            model: model.to_owned(),
            key,
        })
    }

    fn signed(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    /// Waits on another thread, so cancelling does not have to wait for the server.
    fn ask(
        &self,
        retries: u32,
        cancelled: &AtomicBool,
        build: impl Fn(&Client) -> RequestBuilder,
    ) -> Result<Value, Problem> {
        let mut tries = 0;
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err(Problem::Cancelled);
            }
            let request = self.signed(build(&self.client));
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(answer(request));
            });
            let result = loop {
                if cancelled.load(Ordering::Acquire) {
                    return Err(Problem::Cancelled);
                }
                match receiver.recv_timeout(Duration::from_millis(20)) {
                    Ok(result) => break result,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break Err(Problem::Lost),
                }
            };
            match result {
                Err(problem) if problem.passes() && tries < retries => {
                    tries += 1;
                    let next = Instant::now() + Duration::from_secs(u64::from(tries));
                    while Instant::now() < next && !cancelled.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                result => return result,
            }
        }
    }

    /// The names of the models, or nothing if the server has no list.
    fn models(&self) -> Result<Vec<String>, Problem> {
        let list = match self.ask(0, &AtomicBool::new(false), |client| {
            client
                .get(format!("{}/models", self.base))
                .timeout(Duration::from_secs(20))
        }) {
            Err(Problem::Status(404 | 405)) => return Ok(Vec::new()),
            list => list?,
        };
        let names: BTreeSet<String> = list["data"]
            .as_array()
            .ok_or(Problem::Unreadable)?
            .iter()
            .filter_map(|model| model["id"].as_str().map(str::to_owned))
            .collect();
        Ok(names.into_iter().collect())
    }

    fn hear(
        &self,
        samples: &[i16],
        sample_rate: u32,
        language: &str,
        cancelled: &AtomicBool,
    ) -> Result<String, String> {
        // Speech models invent words for silence, and some servers refuse very short audio.
        if samples.len() < sample_rate as usize / 10
            || samples.iter().all(|value| value.unsigned_abs() < 150)
        {
            return Ok(String::new());
        }
        let mut fields = vec![("model", self.model.as_str()), ("response_format", "json")];
        if language != "auto" {
            fields.push(("language", whisper::whisper_language(language)));
        }
        let (content_type, body) = pieces::form(&fields, samples, sample_rate)?;
        let answer = self.ask(RETRIES, cancelled, |client| {
            client
                .post(format!("{}/audio/transcriptions", self.base))
                .header(reqwest::header::CONTENT_TYPE, &content_type)
                .body(body.clone())
        })?;
        answer["text"]
            .as_str()
            .map(|text| text.trim().to_owned())
            .ok_or_else(|| Problem::Unreadable.into())
    }

    pub fn write(
        &self,
        instructions: &str,
        data: &str,
        cancelled: &AtomicBool,
    ) -> Result<String, String> {
        // Some models only accept their own temperature. Ask them the short way next time.
        static PLAIN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        let name = format!("{} {}", self.base, self.model);
        let mut plain = PLAIN.lock().is_ok_and(|names| names.contains(&name));
        loop {
            let mut body = json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": instructions},
                    {"role": "user", "content": data}
                ],
                "stream": false
            });
            if !plain {
                body["temperature"] = json!(0.15);
            }
            let answer = self.ask(RETRIES, cancelled, |client| {
                client
                    .post(format!("{}/chat/completions", self.base))
                    .json(&body)
            });
            if !plain && matches!(answer, Err(Problem::Status(400 | 422))) {
                plain = true;
                continue;
            }
            let answer = answer?;
            if plain {
                if let Ok(mut names) = PLAIN.lock() {
                    names.insert(name);
                }
            }
            return written(&answer);
        }
    }
}

fn answer(request: RequestBuilder) -> Result<Value, Problem> {
    let response = request.send().map_err(|error| {
        if error.is_timeout() {
            Problem::Slow
        } else {
            Problem::Lost
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(Problem::Status(status.as_u16()));
    }
    response.json().map_err(|_| Problem::Unreadable)
}

fn written(answer: &Value) -> Result<String, String> {
    let choice = &answer["choices"][0];
    if choice["finish_reason"] == "length" {
        return Err("The text model did not finish its response. Try a shorter passage.".into());
    }
    let text = choice["message"]["content"]
        .as_str()
        .ok_or(Problem::Unreadable)?
        .trim();
    // Some servers leave the thoughts of a model in front of its answer.
    let text = match text.strip_prefix("<think>") {
        Some(rest) => rest
            .split_once("</think>")
            .map_or("", |(_, text)| text)
            .trim(),
        None => text,
    };
    if text.is_empty() {
        return Err("The server returned no text.".into());
    }
    Ok(text.to_owned())
}

/// Sends a recording in pieces that end in a pause, so little is left to do when it stops.
pub fn dictate(
    connection: &Connection,
    language: &str,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    partial: impl FnMut(String),
) -> Result<String, String> {
    let server = Server::open(connection)?;
    pieces::read_once(
        feed,
        stop,
        cancelled,
        |samples| server.hear(samples, feed.sample_rate, language, cancelled),
        partial,
    )
}

#[derive(Serialize)]
pub struct Connected {
    url: String,
    models: Vec<String>,
}

/// Checks the address and the key. A new key is saved only after the server took it.
#[tauri::command]
pub async fn connect_server(url: String, key: Option<String>) -> Result<Connected, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let url = address(&url)?;
        let origin = origin(&url)?;
        let new = key
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty());
        if new
            .as_ref()
            .is_some_and(|key| key.len() > 2048 || !key.chars().all(|c| c.is_ascii_graphic()))
        {
            return Err("This API key has characters that do not belong there.".into());
        }
        let used = new.clone().or_else(|| secrets::load(&origin));
        let models = Server::new(&url, "", used)?.models()?;
        if let Some(key) = new {
            secrets::save(&origin, &key)?;
        }
        Ok(Connected { url, models })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn has_server_key(url: String) -> bool {
    address(&url)
        .and_then(|url| origin(&url))
        .is_ok_and(|origin| secrets::load(&origin).is_some())
}

#[tauri::command]
pub fn forget_server_key(url: String) -> Result<(), String> {
    secrets::forget(&origin(&address(&url)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Answers one request after the other and returns what it was asked.
    fn serve(answers: Vec<(u16, Value)>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            answers
                .into_iter()
                .map(|(status, body)| {
                    let (mut socket, _) = listener.accept().unwrap();
                    let mut request = Vec::new();
                    let mut buffer = [0; 65_536];
                    loop {
                        let size = socket.read(&mut buffer).unwrap();
                        assert!(size > 0, "the request ended early");
                        request.extend_from_slice(&buffer[..size]);
                        let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n")
                        else {
                            continue;
                        };
                        let head = String::from_utf8_lossy(&request[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .map_or(0, |size| size.parse().unwrap());
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                    let body = body.to_string();
                    write!(
                        socket,
                        "HTTP/1.1 {status} X\r\nLocation: http://127.0.0.1:1/\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                    String::from_utf8_lossy(&request).into_owned()
                })
                .collect()
        });
        (base, worker)
    }

    fn reply(text: &str) -> Value {
        json!({"choices": [{"finish_reason": "stop", "message": {"content": text}}]})
    }

    #[test]
    fn typed_addresses_become_one_form() {
        for (typed, expected) in [
            ("https://api.openai.com/v1/", "https://api.openai.com/v1"),
            ("api.groq.com/openai/v1", "https://api.groq.com/openai/v1"),
            ("192.168.1.20:8080", "http://192.168.1.20:8080/v1"),
            ("http://nas:11434/v1/chat/completions", "http://nas:11434/v1"),
            ("http://[fd00::1]:80", "http://[fd00::1]/v1"),
            ("http://100.100.1.2:9000", "http://100.100.1.2:9000/v1"),
        ] {
            assert_eq!(address(typed).unwrap(), expected);
            assert_eq!(address(expected).unwrap(), expected);
        }
        for wrong in [
            "",
            "ftp://nas",
            "http://example.com",
            "http://8.8.8.8",
            "http://172.32.0.1",
            "http://me:secret@nas",
            "https://example.com/?key=1",
        ] {
            assert!(address(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_connection_needs_a_server_and_a_model_to_be_on() {
        let mut connection = Connection::default();
        assert!(connection.validate().is_ok());
        connection.on = true;
        assert!(connection.validate().is_err());
        connection.url = "http://nas:8080/v1".into();
        assert!(connection.validate().is_err());
        connection.model = "whisper".into();
        assert!(connection.validate().is_ok());
        connection.model = "a\r\nb".into();
        assert!(connection.validate().is_err());
    }

    #[test]
    fn a_recording_is_sent_with_its_language_and_key() {
        let (base, worker) = serve(vec![
            (503, json!({})),
            (200, json!({"text": " Hallo Anna. "})),
        ]);
        let server = Server::new(&base, "whisper-1", Some("example-key".into())).unwrap();
        let stop = AtomicBool::new(false);
        let voice: Vec<i16> = (0..16_000)
            .map(|n| if n % 80 < 40 { 4000 } else { -4000 })
            .collect();
        let text = server.hear(&voice, 16_000, "de-DE", &stop).unwrap();
        assert_eq!(text, "Hallo Anna.");
        let requests = worker.join().unwrap();
        let request = &requests[1];
        assert!(request.starts_with("POST /v1/audio/transcriptions "));
        assert!(request
            .to_lowercase()
            .contains("authorization: bearer example-key"));
        assert!(request.contains("name=\"model\"\r\n\r\nwhisper-1\r\n"));
        assert!(request.contains("name=\"language\"\r\n\r\nde\r\n"));
        // Silence is not worth a request. The server is gone, so one would fail.
        let silence = server.hear(&[0; 16_000], 16_000, "auto", &stop);
        assert_eq!(silence.unwrap(), "");
    }

    #[test]
    fn a_model_with_a_fixed_temperature_still_answers() {
        let (base, worker) = serve(vec![
            (400, json!({})),
            (200, reply("<think>hm</think>\nHello.")),
            (200, reply("Again.")),
        ]);
        let server = Server::new(&base, "strict", None).unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(server.write("Clean up.", "hello", &stop).unwrap(), "Hello.");
        assert_eq!(server.write("Clean up.", "again", &stop).unwrap(), "Again.");
        let requests = worker.join().unwrap();
        assert!(requests[0].contains("temperature"));
        assert!(!requests[1].contains("temperature") && !requests[2].contains("temperature"));
        assert!(!requests[0].to_lowercase().contains("authorization"));
    }

    #[test]
    fn problems_are_told_apart() {
        for (status, word) in [(401, "API key"), (404, "model"), (307, "307")] {
            let (base, worker) = serve(vec![(status, json!({}))]);
            let server = Server::new(&base, "m", None).unwrap();
            let error = server.write("a", "b", &AtomicBool::new(false)).unwrap_err();
            assert!(error.contains(word), "{error}");
            // A redirect is not followed.
            assert_eq!(worker.join().unwrap().len(), 1);
        }
        let cut = json!({"choices": [{"finish_reason": "length", "message": {"content": "x"}}]});
        assert!(written(&cut).is_err());
        assert!(written(&reply("<think>only thoughts")).is_err());
        assert!(written(&json!({})).is_err());
    }

    #[test]
    fn a_server_without_a_list_can_still_be_used() {
        let (base, worker) = serve(vec![
            (200, json!({"data": [{"id": "b"}, {"id": "a"}]})),
            (404, json!({})),
        ]);
        let server = Server::new(&base, "", None).unwrap();
        assert_eq!(server.models().unwrap(), ["a", "b"]);
        assert!(server.models().unwrap().is_empty());
        worker.join().unwrap();
    }

    /// Works with every server that has the OpenAI format, for example `llama-server`.
    #[test]
    #[ignore = "requires a running server in RIPLET_TEST_SERVER"]
    fn a_real_server_answers() {
        let base = std::env::var("RIPLET_TEST_SERVER").unwrap();
        let key = std::env::var("RIPLET_TEST_SERVER_KEY").ok();
        let models = Server::new(&base, "", key.clone()).unwrap().models().unwrap();
        println!("{models:?}");
        let model = std::env::var("RIPLET_TEST_SERVER_MODEL").unwrap_or_else(|_| models[0].clone());
        let server = Server::new(&base, &model, key).unwrap();
        let go = AtomicBool::new(false);
        let start = Instant::now();
        let text = match std::env::var_os("RIPLET_TEST_AUDIO") {
            Some(path) => {
                let (samples, rate) = crate::audio::decode_file(path.as_ref(), &go).unwrap();
                server.hear(&samples, rate, "auto", &go).unwrap()
            }
            None => server
                .write("Correct the spelling. Return only the text.", "we meat on friday", &go)
                .unwrap(),
        };
        println!("{:?} {text}", start.elapsed());
        assert!(!text.is_empty());
    }

    #[test]
    fn cancelling_does_not_wait_for_the_server() {
        // Takes the connection but never answers.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = Server::new(&base, "m", None).unwrap();
        let cancelled = AtomicBool::new(false);
        let start = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(200));
                cancelled.store(true, Ordering::Release);
            });
            assert_eq!(server.write("a", "b", &cancelled).unwrap_err(), "Cancelled");
        });
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}

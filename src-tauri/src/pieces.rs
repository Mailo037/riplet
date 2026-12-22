//! Speech models that read finished audio only, such as Parakeet. They get the recording in
//! pieces that end in a pause. On a fast graphics card the open piece is read again and again,
//! so the words still appear while the person is speaking.

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::audio::AudioFeed;
use crate::storage::Settings;
use crate::streaming::{self, Failure, RESTARTS};

/// A piece ends at the first pause after this. Longer ones need far more memory and time.
const PIECE_SECONDS: usize = 20;
const LIMIT_SECONDS: usize = 40;
const FRAMES_PER_SECOND: usize = 50;
/// Reading the open piece may take this long, or the end of the dictation would have to wait.
const PREVIEW_BUDGET: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Progress {
    done: Vec<String>,
    /// First sample that is not part of `done`.
    start: usize,
}

impl Progress {
    fn with(&self, open: &str) -> String {
        self.done
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(open))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Follows a recording until `stop` is set. An engine that dies is started again, and
/// the pieces it has already read are kept.
pub fn transcribe(
    settings: &Settings,
    model: &str,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    mut ready: impl FnMut(),
    mut partial: impl FnMut(String),
) -> Result<String, String> {
    let mut progress = Progress::default();
    let mut restarts = 0;
    loop {
        let result = streaming::ready_server(settings, model, cancelled).and_then(|mut lease| {
            ready();
            let (port, key) = lease.address()?;
            let result = follow(
                &mut progress,
                feed,
                stop,
                cancelled,
                true,
                |samples| request(port, &key, samples, feed.sample_rate, cancelled),
                &mut partial,
            );
            if result.is_ok() {
                lease.keep(settings.warm_minutes);
            }
            result
        });
        match result {
            Ok(text) => return Ok(text),
            Err(Failure::Fatal(message)) => return Err(message),
            Err(Failure::Lost(reason)) if restarts < RESTARTS => {
                restarts += 1;
                eprintln!("Restarting transcription: {reason}");
            }
            Err(Failure::Lost(_)) => return Err("Riplet lost the speech engine. Try again.".into()),
        }
    }
}

/// For models on another computer. Every piece is sent once, without a look at the open one.
pub fn read_once(
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    mut read: impl FnMut(&[i16]) -> Result<String, String>,
    mut partial: impl FnMut(String),
) -> Result<String, String> {
    follow(
        &mut Progress::default(),
        feed,
        stop,
        cancelled,
        false,
        |samples| read(samples).map_err(Failure::Fatal),
        &mut partial,
    )
    .map_err(|failure| match failure {
        Failure::Fatal(message) => message,
        Failure::Lost(reason) => reason.to_owned(),
    })
}

fn follow(
    progress: &mut Progress,
    feed: &AudioFeed,
    stop: &AtomicBool,
    cancelled: &AtomicBool,
    previews: bool,
    mut read: impl FnMut(&[i16]) -> Result<String, Failure>,
    partial: &mut impl FnMut(String),
) -> Result<String, Failure> {
    let second = feed.sample_rate as usize;
    // Time the engine needs for one second of audio.
    let mut pace = None;
    if previews && !stop.load(Ordering::Acquire) {
        // The first request prepares the graphics card, so only the second one is measured.
        let silence = vec![0; second * 2];
        read(&silence)?;
        let begin = Instant::now();
        read(&silence)?;
        pace = Some(begin.elapsed() / 2);
    }
    let mut seen = progress.start;
    let mut rest_until = Instant::now();
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        // Once stop is observed, all captured samples are in the feed.
        let stopped = stop.load(Ordering::Acquire);
        let length = feed.len()?;
        if !stopped && length < seen + second / 4 {
            thread::sleep(Duration::from_millis(30));
            continue;
        }
        seen = length;
        let open = feed.samples_from(progress.start)?;
        if let Some(end) = pause(&open, second) {
            let text = read(&open[..end])?;
            progress.done.push(text);
            progress.start += end;
            partial(progress.with(""));
            // More of a long recording can already be waiting.
            seen = progress.start;
            continue;
        }
        if stopped {
            let text = if open.is_empty() {
                String::new()
            } else {
                read(&open)?
            };
            return Ok(progress.with(&text));
        }
        let seconds = open.len() as f64 / second as f64;
        let quick = pace.is_some_and(|pace| pace.mul_f64(seconds) < PREVIEW_BUDGET);
        if quick && seconds >= 0.5 && Instant::now() >= rest_until {
            let begin = Instant::now();
            let text = read(&open)?;
            let cost = begin.elapsed();
            pace = Some(cost.div_f64(seconds));
            rest_until = Instant::now() + cost * 2;
            partial(progress.with(&text));
        }
    }
}

/// Where the first piece ends, or `None` while it should keep growing.
fn pause(samples: &[i16], second: usize) -> Option<usize> {
    if samples.len() < PIECE_SECONDS * second {
        return None;
    }
    let frame = (second / FRAMES_PER_SECOND).max(1);
    let loudness: Vec<f32> = samples
        .chunks_exact(frame)
        .take(LIMIT_SECONDS * FRAMES_PER_SECOND)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|value| f32::from(*value).powi(2)).sum();
            (sum / frame.len() as f32).sqrt()
        })
        .collect();
    let mut sorted = loudness.clone();
    sorted.sort_by(f32::total_cmp);
    // Compared with the voice, so it works with loud and quiet microphones.
    let quiet = sorted[sorted.len() * 9 / 10] * 0.15;
    let mut run = 0;
    let mut found = None;
    for (index, level) in loudness.iter().enumerate().skip(loudness.len() / 4) {
        run = if *level <= quiet { run + 1 } else { 0 };
        if run >= FRAMES_PER_SECOND * 2 / 5 {
            found = Some(index + 1 - run / 2);
        }
    }
    if found.is_none() && loudness.len() >= LIMIT_SECONDS * FRAMES_PER_SECOND {
        // Nobody pauses on command: take the quietest moment, or a word would be cut in half.
        let width = FRAMES_PER_SECOND / 5;
        let half = loudness.len() / 2;
        found = loudness[half..]
            .windows(width)
            .map(|window| window.iter().sum::<f32>())
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| half + index + width / 2);
    }
    found.map(|index| index * frame)
}

/// A form with the recording as its file. Returns the content type and the body.
pub(crate) fn form(
    fields: &[(&str, &str)],
    samples: &[i16],
    sample_rate: u32,
) -> Result<(String, Vec<u8>), String> {
    let boundary = uuid::Uuid::new_v4().simple().to_string();
    let mut wav = Cursor::new(Vec::with_capacity(samples.len() * 2 + 44));
    crate::audio::write_wav_to(&mut wav, samples, sample_rate)?;
    let mut body = String::new();
    for (name, value) in fields {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    body.push_str(&format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dictation.wav\"\r\n\
         Content-Type: audio/wav\r\n\r\n"
    ));
    let mut body = body.into_bytes();
    body.extend(wav.into_inner());
    body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    Ok((format!("multipart/form-data; boundary={boundary}"), body))
}

/// Sends one piece. Waits on another thread, so cancelling does not have to wait for the engine.
fn request(
    port: u16,
    key: &str,
    samples: &[i16],
    sample_rate: u32,
    cancelled: &AtomicBool,
) -> Result<String, Failure> {
    const LOST: Failure = Failure::Lost("the engine did not answer");
    let (content_type, body) = form(&[("response_format", "json")], samples, sample_rate)?;
    let key = key.to_owned();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(120))
            .build()
            .and_then(|client| {
                client
                    .post(format!("http://127.0.0.1:{port}/v1/audio/transcriptions"))
                    .bearer_auth(key)
                    .header(reqwest::header::CONTENT_TYPE, content_type)
                    .body(body)
                    .send()
            })
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(|response| response.json::<serde_json::Value>());
        let _ = sender.send(result);
    });
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        match receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(Ok(answer)) => {
                return answer["text"]
                    .as_str()
                    .map(|text| text.trim().to_owned())
                    .ok_or(LOST)
            }
            Ok(Err(error)) if error.is_status() => {
                eprintln!("Speech engine: {error}");
                return Err("The local speech engine could not transcribe this recording.".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Ok(Err(_)) | Err(_) => return Err(LOST),
        }
    }
}

/// Runs one short silent request, so the first real one is fast.
pub(crate) fn warm_up(port: u16, key: &str) -> Result<(), Failure> {
    request(port, key, &[0; 16_000], 16_000, &AtomicBool::new(false)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 16_000;

    fn voice(seconds: f64) -> Vec<i16> {
        (0..(seconds * RATE as f64) as usize)
            .map(|n| ((n as f64 * 0.2).sin() * 9000.0) as i16)
            .collect()
    }

    #[test]
    fn pieces_end_in_the_middle_of_a_pause() {
        assert_eq!(pause(&voice(19.0), RATE), None);
        assert_eq!(pause(&voice(30.0), RATE), None);
        let mut speech = voice(18.0);
        speech.extend(vec![20; RATE]);
        speech.extend(voice(4.0));
        let end = pause(&speech, RATE).unwrap() as f64 / RATE as f64;
        assert!((18.2..18.8).contains(&end), "{end}");
    }

    #[test]
    fn speech_without_a_pause_still_ends() {
        let mut speech = voice(33.0);
        speech.extend(voice(0.2).iter().map(|value| value / 3));
        speech.extend(voice(40.0));
        let end = pause(&speech, RATE).unwrap() as f64 / RATE as f64;
        assert!((32.9..33.3).contains(&end), "{end}");
        assert!(pause(&vec![0; RATE * 90], RATE).unwrap() <= LIMIT_SECONDS * RATE);
    }

    #[test]
    fn every_sample_is_read_once_even_if_the_engine_dies() {
        let mut speech = Vec::new();
        for _ in 0..5 {
            speech.extend(voice(17.0));
            speech.extend(vec![0; RATE / 2]);
        }
        let feed = AudioFeed::for_test(speech.clone(), RATE as u32);
        let mut progress = Progress::default();
        let mut heard = Vec::new();
        let mut requests = 0;
        let mut shown = Vec::new();
        let mut attempt = || {
            follow(
                &mut progress,
                &feed,
                &AtomicBool::new(true),
                &AtomicBool::new(false),
                true,
                |samples| {
                    requests += 1;
                    if requests == 2 {
                        return Err(Failure::Lost("test"));
                    }
                    assert!(samples.len() <= LIMIT_SECONDS * RATE);
                    heard.extend_from_slice(samples);
                    Ok(requests.to_string())
                },
                &mut |text| shown.push(text),
            )
        };
        assert!(attempt().is_err());
        assert!(attempt().unwrap().starts_with("1 3"));
        assert!(heard == speech);
        assert_eq!(shown[0], "1");
        // Another computer gets every piece once, even while the person is still speaking.
        let stop = AtomicBool::new(false);
        let mut sent = Vec::new();
        read_once(
            &feed,
            &stop,
            &AtomicBool::new(false),
            |samples| {
                sent.extend_from_slice(samples);
                stop.store(true, Ordering::Release);
                Ok(String::new())
            },
            |_| {},
        )
        .unwrap();
        assert!(sent == speech);
    }
}

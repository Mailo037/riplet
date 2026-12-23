use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

mod import;
pub use import::decode_file;

const RECORDING_SAMPLE_RATE: u32 = 16_000;
const LIMIT_SECONDS: usize = 30 * 60;

/// Keep mono PCM in the format shared by the speech server and the WAV file.
/// At 16 kHz a 30-minute recording holds at most 57.6 MB of samples.
struct AudioBuffer {
    samples: Vec<i16>,
    paused: bool,
    level: f32,
    input_rate: u32,
    output_rate: u32,
    phase: u32,
    sum: f32,
    count: u32,
}

impl AudioBuffer {
    fn new(rate: u32) -> Result<Self, String> {
        if !(8_000..=384_000).contains(&rate) {
            return Err("Choose an audio source between 8 and 384 kHz.".into());
        }
        let output_rate = rate.min(RECORDING_SAMPLE_RATE);
        Ok(Self {
            samples: Vec::with_capacity(output_rate as usize * 5),
            paused: false,
            level: 0.0,
            input_rate: rate,
            output_rate,
            phase: 0,
            sum: 0.0,
            count: 0,
        })
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.level = 0.0;
            // Do not carry a fractional resampling window across a pause.
            // Otherwise the first sample after resuming would contain audio
            // from before the pause.
            self.phase = 0;
            self.sum = 0.0;
            self.count = 0;
        }
    }

    fn limit(&self) -> usize {
        self.output_rate as usize * LIMIT_SECONDS
    }

    // Carry the averaging window across callbacks so fractional rates such
    // as 44.1 kHz stay synchronized. Pauses never generate silent PCM.
    fn append<T: Copy>(&mut self, data: &[T], channels: usize, convert: impl Fn(T) -> f32) -> bool {
        if self.paused {
            return true;
        }
        let mut peak = 0.0f32;
        for frame in data.chunks_exact(channels) {
            let mono = frame.iter().map(|sample| convert(*sample)).sum::<f32>() / channels as f32;
            let mono = if mono.is_finite() {
                mono.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            peak = peak.max(mono.abs());
            self.sum += mono;
            self.count += 1;
            self.phase += self.output_rate;
            if self.phase >= self.input_rate {
                if self.samples.len() >= self.limit() {
                    return false;
                }
                if self.samples.len() == self.samples.capacity() {
                    self.samples.reserve_exact(
                        (self.limit() - self.samples.len()).min(self.output_rate as usize * 60),
                    );
                }
                let average = self.sum / self.count as f32;
                self.samples
                    .push((average.clamp(-1.0, 1.0) * 32767.0) as i16);
                self.phase -= self.input_rate;
                self.count = 0;
                self.sum = 0.0;
            }
        }
        self.level = peak;
        true
    }
}

/// macOS keeps a callback in here that is not marked for use on several threads. Riplet only
/// moves the stream and drops it once, always behind the lock of the recording.
struct Microphone(#[allow(dead_code)] Stream);
#[cfg(target_os = "macos")]
unsafe impl Send for Microphone {}

pub struct Capture {
    stream: Microphone,
    feed: AudioFeed,
    error: Arc<Mutex<Option<String>>>,
    // Keep playback ducking alive for exactly the lifetime of a recording.
    duck: Option<crate::platform::DuckGuard>,
    duck_enabled: bool,
}

#[derive(Clone)]
pub struct AudioFeed {
    buffer: Arc<Mutex<AudioBuffer>>,
    pub sample_rate: u32,
}

impl AudioFeed {
    /// A recording that is already complete.
    pub fn new(samples: Vec<i16>, sample_rate: u32) -> Result<Self, String> {
        let mut buffer = AudioBuffer::new(sample_rate)?;
        buffer.samples = samples;
        Ok(Self {
            buffer: Arc::new(Mutex::new(buffer)),
            sample_rate,
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(samples: Vec<i16>, sample_rate: u32) -> Self {
        Self::new(samples, sample_rate).unwrap()
    }

    #[cfg(test)]
    pub(crate) fn push_test_audio(&self, samples: &[i16]) {
        self.buffer
            .lock()
            .unwrap()
            .samples
            .extend_from_slice(samples);
    }

    // Called after the device has stopped and the streaming worker has joined.
    pub fn into_samples(self) -> Result<Vec<i16>, String> {
        let mut buffer = self.buffer.lock().map_err(|e| e.to_string())?;
        Ok(std::mem::take(&mut buffer.samples))
    }

    pub fn samples(&self) -> Result<Vec<i16>, String> {
        Ok(self.buffer.lock().map_err(|e| e.to_string())?.samples.clone())
    }

    pub fn len(&self) -> Result<usize, String> {
        Ok(self.buffer.lock().map_err(|e| e.to_string())?.samples.len())
    }

    pub fn samples_from(&self, start: usize) -> Result<Vec<i16>, String> {
        let buffer = self.buffer.lock().map_err(|e| e.to_string())?;
        Ok(buffer.samples.get(start..).unwrap_or_default().to_vec())
    }

    pub fn read(&self, cursor: &mut usize) -> Result<Vec<u8>, String> {
        let buffer = self.buffer.lock().map_err(|e| e.to_string())?;
        let samples = &buffer.samples;
        let end = (*cursor + self.sample_rate as usize * 160 / 1000).min(samples.len());
        let mut bytes = Vec::with_capacity((end - *cursor) * 2);
        for value in &samples[*cursor..end] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        *cursor = end;
        Ok(bytes)
    }
}

pub fn list_microphones() -> Result<Vec<String>, String> {
    cpal::default_host()
        .input_devices()
        .map_err(|e| e.to_string())?
        .map(|device| device.name().map_err(|e| e.to_string()))
        .collect()
}

impl Capture {
    pub fn start(selected: Option<&str>) -> Result<Self, String> {
        Self::start_with_duck(selected, false)
    }

    pub fn start_with_duck(selected: Option<&str>, duck_audio: bool) -> Result<Self, String> {
        crate::platform::microphone_ready()?;
        let host = cpal::default_host();
        let device = if let Some(name) = selected {
            host.input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().is_ok_and(|found| found == name))
                .ok_or_else(|| {
                    "Selected microphone is unavailable. Select another microphone in Settings."
                        .to_owned()
                })?
        } else {
            host.default_input_device()
                .ok_or("No microphone is available.")?
        };
        let supported = device
            .default_input_config()
            .map_err(|e| format!("Could not configure the microphone: {e}"))?;
        let channels = supported.channels() as usize;
        let sample_rate = supported.sample_rate().0;
        let format = supported.sample_format();
        let config = supported.config();
        let buffer = AudioBuffer::new(sample_rate)?;
        let duck = if duck_audio {
            Some(crate::platform::DuckGuard::start()?)
        } else {
            None
        };
        let feed = AudioFeed {
            sample_rate: buffer.output_rate,
            buffer: Arc::new(Mutex::new(buffer)),
        };
        let samples = feed.buffer.clone();
        let error = Arc::new(Mutex::new(None));
        let on_error = {
            let error = error.clone();
            move |reason: cpal::StreamError| {
                if let Ok(mut slot) = error.lock() {
                    *slot = Some(reason.to_string());
                }
            }
        };
        let stream = match format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    if let Ok(mut buffer) = samples.lock() {
                        buffer.append(data, channels, |v| v);
                    }
                },
                on_error,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    if let Ok(mut buffer) = samples.lock() {
                        buffer.append(data, channels, |v| v as f32 / 32768.0);
                    }
                },
                on_error,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    if let Ok(mut buffer) = samples.lock() {
                        buffer.append(data, channels, |v| (v as f32 - 32768.0) / 32768.0);
                    }
                },
                on_error,
                None,
            ),
            _ => return Err("This microphone uses an unsupported sample format.".into()),
        }
        .map_err(|e| format!("Could not start the microphone: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("Could not start the microphone: {e}"))?;
        Ok(Self {
            stream: Microphone(stream),
            feed,
            error,
            duck,
            duck_enabled: duck_audio,
        })
    }

    pub fn level(&self) -> f32 {
        self.feed.buffer.lock().map_or(0.0, |buffer| buffer.level)
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        if self.duck_enabled && !paused && self.duck.is_none() {
            self.duck = Some(crate::platform::DuckGuard::start()?);
        }
        self.feed
            .buffer
            .lock()
            .map_err(|e| e.to_string())?
            .set_paused(paused);
        if paused {
            self.duck.take();
        }
        Ok(())
    }

    pub fn feed(&self) -> AudioFeed {
        self.feed.clone()
    }

    pub fn reached_limit(&self) -> bool {
        self.feed
            .buffer
            .lock()
            .is_ok_and(|buffer| buffer.samples.len() >= buffer.limit())
    }

    pub fn device_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|error| error.clone())
    }

    /// Also returns whether the microphone was lost. What it heard until then is kept.
    pub fn finish(self) -> Result<(AudioFeed, bool), String> {
        drop(self.stream);
        let error = self.error.lock().map_err(|e| e.to_string())?.take();
        heard(self.feed, error)
    }
}

fn heard(feed: AudioFeed, error: Option<String>) -> Result<(AudioFeed, bool), String> {
    // Keep one buffer while the speech worker drains the last frames.
    {
        let buffer = feed.buffer.lock().map_err(|e| e.to_string())?;
        let samples = &buffer.samples;
        let required = feed.sample_rate as usize / 100;
        if samples.len() < feed.sample_rate as usize / 3
            || samples
                .iter()
                .filter(|s| s.unsigned_abs() > (0.012 * 32767.0) as u16)
                .take(required)
                .count()
                < required
        {
            return Err(match error {
                Some(error) => format!("Microphone stopped: {error}"),
                None => "No audio detected. Check whether your microphone is muted.".into(),
            });
        }
    }
    Ok((feed, error.is_some()))
}

pub fn write_wav(path: &std::path::Path, samples: &[i16], sample_rate: u32) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    write_wav_to(std::io::BufWriter::new(file), samples, sample_rate)
}

pub fn write_wav_to(
    target: impl std::io::Write + std::io::Seek,
    samples: &[i16],
    sample_rate: u32,
) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::new(target, spec).map_err(|e| e.to_string())?;
    for sample in samples {
        writer.write_sample(*sample).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finished_recording_reuses_the_streamed_buffer() {
        let samples = vec![3276, -16383, 8191];
        let original = samples.as_ptr();
        let mut buffer = AudioBuffer::new(16_000).unwrap();
        buffer.samples = samples;
        let feed = AudioFeed {
            buffer: Arc::new(Mutex::new(buffer)),
            sample_rate: 16_000,
        };
        let mut cursor = 0;
        let bytes = feed.read(&mut cursor).unwrap();
        assert_eq!(bytes, [0xcc, 0x0c, 1, 0xc0, 0xff, 0x1f]);
        assert!(feed.read(&mut cursor).unwrap().is_empty());
        let retained = feed.into_samples().unwrap();
        assert_eq!(retained.as_ptr(), original);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.wav");
        write_wav(&path, &retained, 16_000).unwrap();
        let mut reader = hound::WavReader::open(path).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(
            reader
                .samples::<i16>()
                .collect::<Result<Vec<_>, _>>()
                .unwrap(),
            retained
        );
    }

    #[test]
    fn a_lost_microphone_keeps_what_it_heard() {
        let spoken = AudioFeed::for_test(vec![6000; 16_000], 16_000);
        let (feed, lost) = heard(spoken.clone(), Some("unplugged".into())).unwrap();
        assert!(lost);
        assert_eq!(feed.into_samples().unwrap().len(), 16_000);
        let spoken = AudioFeed::for_test(vec![6000; 16_000], 16_000);
        assert!(!heard(spoken, None).unwrap().1);
        let silent = || AudioFeed::for_test(vec![0; 16_000], 16_000);
        assert!(heard(silent(), Some("unplugged".into())).is_err_and(|e| e.contains("unplugged")));
        assert!(heard(silent(), None).is_err_and(|e| e.contains("muted")));
    }

    #[test]
    fn pauses_skip_frames_without_advancing_audio_or_leaking_sound() {
        let mut buffer = AudioBuffer::new(48_000).unwrap();
        assert!(buffer.append(&[0.3; 6], 2, |v| v));
        buffer.set_paused(true);
        assert!(buffer.append(&[0.7; 4800], 2, |v| v));
        assert_eq!(buffer.level, 0.0);
        buffer.set_paused(false);
        assert!(buffer.append(&[0.1; 6], 2, |v| v));
        assert_eq!(buffer.samples, [9830, 3276]);
    }

    #[test]
    fn fractional_rates_survive_uneven_chunks_and_bound_retained_memory() {
        let mut buffer = AudioBuffer::new(44_100).unwrap();
        for part in vec![0.5; 44_100].chunks(733) {
            assert!(buffer.append(part, 1, |v| v));
        }
        assert_eq!(buffer.samples.len(), 16_000);
        assert_eq!(buffer.limit(), 28_800_000);
        assert!(buffer.samples.iter().all(|v| *v == 16383));
        assert_eq!(buffer.limit() * size_of::<i16>(), 57_600_000);
        assert!(AudioBuffer::new(0).is_err());
    }

    #[test]
    fn pcm_conversion_averages_before_quantizing_and_preserves_low_rates() {
        let mut buffer = AudioBuffer::new(48_000).unwrap();
        assert!(buffer.append(&[-1.0, 0.5, 0.5, 1.0, 0.0, 0.5], 1, |v| v));
        assert_eq!(buffer.samples, [0, 16383]);
        let mut low = AudioBuffer::new(8_000).unwrap();
        assert!(low.append(&[-2.0, f32::NAN, 1.0], 1, |v| v));
        assert_eq!(low.output_rate, 8_000);
        assert_eq!(low.samples, [-32767, 0, 32767]);
    }
}

//! Short, quiet sounds, so nobody has to look at the bar. They are calculated, not files.
use std::f32::consts::TAU;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// The microphone is on.
    Start,
    /// The microphone is off.
    Stop,
    Error,
}

/// One problem can be reported from two places.
const SAME_PROBLEM: Duration = Duration::from_millis(500);

/// How a note comes and goes, in seconds.
struct Touch {
    attack: f32,
    decay: f32,
    ring: f32,
    volume: f32,
    /// An overtone, because small speakers cannot play the deep part alone.
    warmth: f32,
}

/// Swells softly.
const WARM: Touch = Touch {
    attack: 0.035,
    decay: 0.13,
    ring: 0.4,
    volume: 0.15,
    warmth: 0.15,
};
/// A short, muffled tap.
const TAP: Touch = Touch {
    attack: 0.004,
    decay: 0.028,
    ring: 0.14,
    volume: 0.25,
    warmth: 0.35,
};

impl Sound {
    /// Two notes, how they are played, and the seconds between them. The microphone has one warm
    /// chord, higher for on and lower for off. A problem taps twice.
    fn notes(self) -> ([f32; 2], Touch, f32) {
        match self {
            Self::Start => ([220.0, 329.63], WARM, 0.0),
            Self::Stop => ([164.81, 246.94], WARM, 0.0),
            Self::Error => ([155.0, 155.0], TAP, 0.12),
        }
    }

    fn samples(self, rate: u32) -> Vec<f32> {
        let ([first, second], touch, step) = self.notes();
        (0..((step + touch.ring) * rate as f32) as usize)
            .map(|index| {
                let time = index as f32 / rate as f32;
                touch.note(first, time) + touch.note(second, time - step)
            })
            .collect()
    }
}

impl Touch {
    fn note(&self, pitch: f32, time: f32) -> f32 {
        if !(0.0..self.ring).contains(&time) {
            return 0.0;
        }
        // It fades in and out completely, or the speaker clicks.
        let fade = (time / self.attack).min(1.0) * ((self.ring - time) / 0.05).min(1.0);
        let fall = (-time / self.decay).exp();
        let wave = TAU * pitch * time;
        (wave.sin() + (wave * 2.0).sin() * fall * self.warmth) * fall * fade * self.volume
    }
}

/// Returns at once. A dictation never waits for a sound and never fails because of one.
pub fn play(sound: Sound) {
    static LAST_ERROR: Mutex<Option<Instant>> = Mutex::new(None);
    if sound == Sound::Error {
        let Ok(mut last) = LAST_ERROR.lock() else {
            return;
        };
        if last.is_some_and(|last| last.elapsed() < SAME_PROBLEM) {
            return;
        }
        *last = Some(Instant::now());
    }
    std::thread::spawn(move || {
        if let Err(error) = play_now(sound) {
            eprintln!("Could not play a sound: {error}");
        }
    });
}

fn play_now(sound: Sound) -> Result<(), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("There is no output device.")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    match supported.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, &config, sound),
        SampleFormat::I16 => stream::<i16>(&device, &config, sound),
        SampleFormat::I32 => stream::<i32>(&device, &config, sound),
        SampleFormat::U16 => stream::<u16>(&device, &config, sound),
        SampleFormat::U8 => stream::<u8>(&device, &config, sound),
        format => Err(format!("The output uses {format}.")),
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sound: Sound,
) -> Result<(), String> {
    let mut samples = sound.samples(config.sample_rate.0).into_iter();
    let channels = config.channels.max(1) as usize;
    let (sender, done) = mpsc::channel();
    let failed = sender.clone();
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                for frame in data.chunks_mut(channels) {
                    frame.fill(T::from_sample(samples.next().unwrap_or(0.0)));
                }
                if samples.len() == 0 {
                    let _ = sender.send(Ok(()));
                }
            },
            move |error| {
                let _ = failed.send(Err(error.to_string()));
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    done.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "The output did not respond.".to_owned())??;
    // The device still plays what it has already taken.
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_short_quiet_and_do_not_click() {
        for sound in [Sound::Start, Sound::Stop, Sound::Error] {
            for rate in [16_000, 44_100, 48_000, 192_000] {
                let samples = sound.samples(rate);
                assert!(samples.len() < rate as usize / 2);
                let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
                assert!((0.05..0.3).contains(&peak), "{sound:?} {rate}: {peak}");
                assert!(samples[0].abs() < 0.001);
                assert!(samples.last().unwrap().abs() < 0.001);
            }
        }
    }

    #[test]
    #[ignore = "plays all sounds, or saves them in the folder RIPLET_TEST_SOUNDS"]
    fn sounds_can_be_heard() {
        let folder = std::env::var_os("RIPLET_TEST_SOUNDS").map(std::path::PathBuf::from);
        for sound in [Sound::Start, Sound::Stop, Sound::Error] {
            if let Some(folder) = &folder {
                let samples: Vec<i16> = sound
                    .samples(48_000)
                    .iter()
                    .map(|sample| (sample * 32767.0) as i16)
                    .chain([0; 12_000])
                    .collect();
                let file = folder.join(format!("{sound:?}.wav").to_lowercase());
                crate::audio::write_wav(&file, &samples, 48_000).unwrap();
            } else {
                play_now(sound).unwrap();
                std::thread::sleep(Duration::from_millis(400));
            }
        }
    }
}

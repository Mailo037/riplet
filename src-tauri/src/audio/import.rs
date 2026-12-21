use super::AudioBuffer;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use symphonia::core::{audio::SampleBuffer, errors::Error, io::MediaSourceStream, probe::Hint};

const FILE_LIMIT: u64 = 250 * 1024 * 1024;
const FORMATS: &str = "Choose a WAV, MP3, FLAC, M4A (AAC) or OGG (Vorbis) audio file.";

/// Read one local audio track, never a URL, shell command or media playlist.
/// Decode packet by packet into the same bounded mono format as the microphone.
pub fn decode_file(path: &Path, cancelled: &AtomicBool) -> Result<(Vec<i16>, u32), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "wav" | "mp3" | "flac" | "m4a" | "ogg") {
        return Err(FORMATS.into());
    }
    let info = std::fs::symlink_metadata(path).map_err(|_| "Could not find this audio file.")?;
    if !info.is_file() || info.len() == 0 || info.len() > FILE_LIMIT {
        return Err("Choose a non-empty audio file up to 250 MB.".into());
    }
    let file = std::fs::File::open(path).map_err(|_| "Could not open this audio file.")?;
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&extension);
    let mut format = symphonia::default::get_probe()
        .format(&hint, source, &Default::default(), &Default::default())
        .map_err(|_| FORMATS)?
        .format;
    let track = format.default_track().ok_or(FORMATS)?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|_| FORMATS)?;
    let mut output: Option<AudioBuffer> = None;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err("Could not read the entire audio file.".into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = decoder
            .decode(&packet)
            .map_err(|_| "Could not decode this audio file.")?;
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        if !(1..=32).contains(&channels) || decoded.frames() > 2_000_000 / channels {
            return Err("This audio format is not supported.".into());
        }
        if output.is_none() {
            output = Some(AudioBuffer::new(spec.rate)?);
        }
        let buffer = output.as_mut().ok_or(FORMATS)?;
        if spec.rate != buffer.input_rate {
            return Err("The sample rate changed during the recording.".into());
        }
        let mut interleaved = SampleBuffer::<f32>::new(decoded.frames() as u64, spec);
        interleaved.copy_interleaved_ref(decoded);
        if !buffer.append(interleaved.samples(), channels, |sample| sample) {
            return Err("Choose a recording up to 30 minutes long.".into());
        }
    }
    let buffer = output.ok_or("This file has no audio.")?;
    if buffer.samples.is_empty() {
        return Err("This file has no audio.".into());
    }
    Ok((buffer.samples, buffer.output_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_stereo_wav_to_speech_rate_without_changing_original() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Stimme Ü.WAV");
        let mut writer = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 2,
                sample_rate: 44_100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..44_100 {
            writer.write_sample(16384_i16).unwrap();
            writer.write_sample(0_i16).unwrap();
        }
        writer.finalize().unwrap();
        let (samples, rate) = decode_file(&file, &AtomicBool::new(false)).unwrap();
        assert_eq!((samples.len(), rate), (16_000, 16_000));
        assert!(samples.iter().all(|sample| *sample == 8191));
        assert_eq!(hound::WavReader::open(file).unwrap().duration(), 44_100);
    }

    #[test]
    fn rejects_bad_files_and_honors_cancel_before_open() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.wav");
        assert_eq!(
            decode_file(&file, &AtomicBool::new(true)).unwrap_err(),
            "Cancelled"
        );
        std::fs::write(&file, b"not audio").unwrap();
        assert!(decode_file(&file, &AtomicBool::new(false)).is_err());
        assert!(decode_file(Path::new("not-a-recording.txt"), &AtomicBool::new(false)).is_err());
    }
}

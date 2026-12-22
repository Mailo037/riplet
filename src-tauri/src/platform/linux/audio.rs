//! Lowers other apps while Riplet listens. PulseAudio and PipeWire both answer `pactl`.
use std::process::Command;

struct Level {
    stream: String,
    original: Vec<u32>,
    lowered: Vec<u32>,
}

pub struct DuckGuard(Vec<Level>);

impl DuckGuard {
    pub fn start() -> Result<Self, String> {
        let streams = streams().ok_or("Could not lower other audio. Is pactl installed?")?;
        Ok(Self(
            streams
                .into_iter()
                .map(|(stream, original)| {
                    let lowered: Vec<u32> = original.iter().map(|level| level / 4).collect();
                    set(&stream, &lowered);
                    Level {
                        stream,
                        original,
                        lowered,
                    }
                })
                .collect(),
        ))
    }
}

impl Drop for DuckGuard {
    fn drop(&mut self) {
        if self.0.is_empty() {
            return;
        }
        let now = streams().unwrap_or_default();
        for level in &self.0 {
            // Leave volume adjustments made by the user during recording alone.
            let untouched = now.iter().any(|(stream, volume)| {
                *stream == level.stream
                    && volume.len() == level.lowered.len()
                    && volume
                        .iter()
                        .zip(&level.lowered)
                        .all(|(now, set)| now.abs_diff(*set) <= 2)
            });
            if untouched {
                set(&level.stream, &level.original);
            }
        }
    }
}

fn pactl() -> Command {
    let mut command = Command::new("pactl");
    if std::env::var_os("APPDIR").is_some() {
        command.env_remove("LD_LIBRARY_PATH");
    }
    command
}

fn set(stream: &str, levels: &[u32]) {
    let _ = pactl()
        .args(["set-sink-input-volume", stream])
        .args(levels.iter().map(u32::to_string))
        .status();
}

/// What other apps play right now, with the volume of every channel.
fn streams() -> Option<Vec<(String, Vec<u32>)>> {
    let output = pactl()
        .args(["-f", "json", "list", "sink-inputs"])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    parse(&output.stdout)
}

fn parse(json: &[u8]) -> Option<Vec<(String, Vec<u32>)>> {
    let list: serde_json::Value = serde_json::from_slice(json).ok()?;
    let own = std::process::id().to_string();
    Some(
        list.as_array()?
            .iter()
            .filter(|input| {
                input["corked"] != true
                    && input["mute"] != true
                    && input["properties"]["application.process.id"] != own.as_str()
            })
            .filter_map(|input| {
                let volume: Vec<u32> = input["volume"]
                    .as_object()?
                    .values()
                    .filter_map(|channel| channel["value"].as_u64()?.try_into().ok())
                    .collect();
                (volume.iter().any(|level| *level > 0))
                    .then(|| Some((input["index"].as_u64()?.to_string(), volume)))?
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_audible_streams_are_lowered() {
        let json = br#"[
            {"index": 7, "corked": false, "mute": false, "volume": {"front-left": {"value": 65536}, "front-right": {"value": 32768}}, "properties": {}},
            {"index": 8, "corked": true, "mute": false, "volume": {"mono": {"value": 65536}}, "properties": {}},
            {"index": 9, "corked": false, "mute": true, "volume": {"mono": {"value": 65536}}, "properties": {}}
        ]"#;
        assert_eq!(parse(json).unwrap(), [("7".into(), vec![65536, 32768])]);
        assert!(parse(b"not json").is_none());
    }
}

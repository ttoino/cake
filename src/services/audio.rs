//! Audio state and control via native PipeWire (`pw-dump` + `wpctl`).
//!
//! Keeps the same public shape (`AudioState`, `AudioHandle`, `start`) so the
//! rest of the app is unchanged.

use std::collections::HashMap;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use tokio::io::AsyncBufReadExt as _;
use tokio::process::Command;
use tokio_stream::wrappers::ReceiverStream;

/// Live state of available audio devices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioState {
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
}

/// A single sink or source.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioDevice {
    /// PipeWire node id (used for volume/mute/default commands).
    pub id: u32,
    /// Stable node name (e.g. `alsa_output.usb-...`).
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Perceived volume in the range `0.0` – `1.0`.
    pub volume: f64,
    /// Whether the device is currently muted.
    pub muted: bool,
    /// Whether this device is the current default sink/source.
    pub is_default: bool,
}

/// Handle for issuing audio commands.
#[derive(Clone)]
pub struct AudioHandle {
    handle: tokio::runtime::Handle,
}

/// Start monitoring PipeWire audio state.
///
/// Returns a stream of state updates and a handle for issuing actions.
pub fn start(handle: tokio::runtime::Handle) -> (ReceiverStream<AudioState>, AudioHandle) {
    let (tx, rx) = tokio::sync::mpsc::channel::<AudioState>(16);

    handle.spawn(async move {
        monitor(tx).await;
    });

    (ReceiverStream::new(rx), AudioHandle { handle })
}

async fn monitor(tx: tokio::sync::mpsc::Sender<AudioState>) {
    loop {
        match run_pw_dump().await {
            Ok((_child, mut lines)) => {
                tracing::debug!("pw-dump started");
                let mut buf = String::new();
                let mut parser = ArrayParser::default();
                while let Ok(Some(line)) = lines.next_line().await {
                    for c in line.chars() {
                        parser.feed(c);
                    }
                    buf.push_str(&line);
                    if parser.depth != 0 || parser.in_string || buf.trim().is_empty() {
                        continue;
                    }
                    tracing::debug!(buf_len = buf.len(), "pw-dump dump complete");
                    let dump: Vec<Value> = match serde_json::from_str(&buf) {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::warn!("failed to parse pw-dump dump: {e}");
                            buf.clear();
                            parser.reset();
                            continue;
                        }
                    };
                    buf.clear();
                    parser.reset();
                    // pw-dump occasionally emits an empty `[]` keep-alive; ignore it
                    // so we don't wipe the current device list.
                    if dump.is_empty() {
                        continue;
                    }
                    let state = parse_state(&dump);
                    tracing::debug!(
                        sinks = state.sinks.len(),
                        sources = state.sources.len(),
                        "audio state update"
                    );
                    if tx.send(state).await.is_err() {
                        return;
                    }
                }
                tracing::warn!("pw-dump exited; restarting in 2s");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => {
                tracing::warn!("failed to start pw-dump: {e}; retrying in 5s");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

/// Incremental parser that tracks whether we are inside a JSON string and the
/// current array nesting depth. Used to detect when a full `pw-dump` JSON array
/// has been read without re-scanning the whole buffer on every line.
#[derive(Default)]
struct ArrayParser {
    depth: i32,
    in_string: bool,
    escape: bool,
}

impl ArrayParser {
    fn feed(&mut self, c: char) {
        if self.escape {
            self.escape = false;
            return;
        }
        if self.in_string {
            if c == '\\' {
                self.escape = true;
            } else if c == '"' {
                self.in_string = false;
            }
            return;
        }
        match c {
            '"' => self.in_string = true,
            '[' => self.depth += 1,
            ']' => self.depth -= 1,
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

async fn run_pw_dump() -> std::io::Result<(
    tokio::process::Child,
    tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
)> {
    let mut child = Command::new("pw-dump")
        .args(["-m", "-N"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no stdout"))?;
    Ok((child, tokio::io::BufReader::new(stdout).lines()))
}

fn parse_state(dump: &[Value]) -> AudioState {
    let mut defaults = HashMap::<&str, String>::new();
    let mut sinks = Vec::new();
    let mut sources = Vec::new();

    for obj in dump {
        let Some(type_) = obj.get("type").and_then(|v| v.as_str()) else {
            continue;
        };

        if type_ == "PipeWire:Interface:Metadata"
            && let Some(name) = obj
                .get("props")
                .and_then(|p| p.get("metadata.name"))
                .and_then(|v| v.as_str())
            && name == "default"
            && let Some(items) = obj.get("metadata").and_then(|v| v.as_array())
        {
            for item in items {
                let key = item.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let value = item
                    .get("value")
                    .and_then(|v| v.get("name"))
                    .and_then(|v| v.as_str());
                if let Some(value) = value {
                    match key {
                        "default.audio.sink" => {
                            defaults.insert("sink", value.to_string());
                        }
                        "default.audio.source" => {
                            defaults.insert("source", value.to_string());
                        }
                        _ => {}
                    }
                }
            }
            continue;
        }

        if type_ != "PipeWire:Interface:Node" {
            continue;
        }

        let Some(info) = obj.get("info") else {
            tracing::debug!("audio node missing info");
            continue;
        };
        let Some(props) = info.get("props") else {
            tracing::debug!("audio node missing props");
            continue;
        };
        let Some(class) = props.get("media.class").and_then(|v| v.as_str()) else {
            continue;
        };

        let id = obj.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let name = props
            .get("node.name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            continue;
        }
        let description = props
            .get("node.description")
            .and_then(|v| v.as_str())
            .unwrap_or(&name)
            .to_string();

        let (volume, muted) = node_volume(info);
        let is_sink = class == "Audio/Sink";
        let is_source = class == "Audio/Source";
        if !is_sink && !is_source {
            continue;
        }

        let is_default = if is_sink {
            defaults.get("sink").map(|s| s == &name).unwrap_or(false)
        } else {
            defaults.get("source").map(|s| s == &name).unwrap_or(false)
        };

        let dev = AudioDevice {
            id,
            name,
            description,
            volume,
            muted,
            is_default,
        };

        if is_sink {
            sinks.push(dev);
        } else {
            sources.push(dev);
        }
    }

    sinks.sort_by(|a, b| a.description.cmp(&b.description));
    sources.sort_by(|a, b| a.description.cmp(&b.description));

    AudioState { sinks, sources }
}

fn node_volume(info: &Value) -> (f64, bool) {
    let Some(params) = info.get("params") else {
        return (0.0, false);
    };
    let Some(props) = params.get("Props").and_then(|v| v.as_array()) else {
        return (0.0, false);
    };
    let Some(first) = props.first() else {
        return (0.0, false);
    };

    let muted = first.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
    let volumes = first
        .get("channelVolumes")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>())
        .unwrap_or_default();

    let avg = if volumes.is_empty() {
        first.get("volume").and_then(|v| v.as_f64()).unwrap_or(0.0)
    } else {
        volumes.iter().sum::<f64>() / volumes.len() as f64
    };

    (avg.cbrt().clamp(0.0, 1.0), muted)
}

impl AudioHandle {
    pub fn set_default_sink(&self, id: u32) {
        self.wpctl("set-default", &[&id.to_string()]);
    }

    pub fn set_default_source(&self, id: u32) {
        self.wpctl("set-default", &[&id.to_string()]);
    }

    pub fn set_volume(&self, id: u32, volume: f64) {
        let linear = volume.clamp(0.0, 1.0).powi(3);
        let pct = (linear * 100.0).round() as i32;
        self.wpctl("set-volume", &[&id.to_string(), &format!("{pct}%")]);
    }

    pub fn set_mute(&self, id: u32, muted: bool) {
        let flag = if muted { "1" } else { "0" };
        self.wpctl("set-mute", &[&id.to_string(), flag]);
    }

    fn wpctl(&self, subcmd: &str, args: &[&str]) {
        let subcmd = subcmd.to_string();
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.handle.spawn(async move {
            let mut cmd = Command::new("wpctl");
            cmd.arg(&subcmd);
            cmd.args(&args);
            if let Err(e) = cmd.output().await {
                tracing::warn!("wpctl {subcmd} failed: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_volume_converts_linear_channel_volumes_to_perceived() {
        let info = serde_json::json!({
            "params": {
                "Props": [
                    {
                        "mute": false,
                        "channelVolumes": [0.125, 0.125]
                    }
                ]
            }
        });
        let (volume, muted) = node_volume(&info);
        assert!(!muted);
        // cube root of 0.125 == 0.5
        assert!((volume - 0.5).abs() < 0.001, "volume was {volume}");
    }

    #[test]
    fn node_volume_falls_back_to_volume_field() {
        let info = serde_json::json!({
            "params": {
                "Props": [
                    {
                        "mute": true,
                        "volume": 1.0
                    }
                ]
            }
        });
        let (volume, muted) = node_volume(&info);
        assert!(muted);
        assert!((volume - 1.0).abs() < 0.001);
    }

    #[test]
    fn set_volume_converts_perceived_to_linear_percent() {
        // We can't observe the spawned wpctl command, but we can verify the
        // conversion logic directly: 50% perceived -> 12.5% linear.
        let perceived: f64 = 0.5;
        let linear = perceived.clamp(0.0, 1.0).powi(3);
        assert!((linear - 0.125).abs() < 0.001);
        assert_eq!((linear * 100.0).round() as i32, 13);
    }

    #[test]
    fn parse_state_finds_sinks_and_sources() {
        let dump = serde_json::json!([
            {
                "id": 1,
                "type": "PipeWire:Interface:Metadata",
                "props": { "metadata.name": "default" },
                "metadata": [
                    { "key": "default.audio.sink", "value": { "name": "sink_name" } },
                    { "key": "default.audio.source", "value": { "name": "source_name" } }
                ]
            },
            {
                "id": 10,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Sink",
                        "node.name": "sink_name",
                        "node.description": "My Sink"
                    },
                    "params": {
                        "Props": [
                            { "mute": false, "channelVolumes": [0.125, 0.125] }
                        ]
                    }
                }
            },
            {
                "id": 11,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Source",
                        "node.name": "source_name",
                        "node.description": "My Source"
                    },
                    "params": {
                        "Props": [
                            { "mute": true, "channelVolumes": [0.5] }
                        ]
                    }
                }
            }
        ]);
        let state = parse_state(dump.as_array().unwrap());
        assert_eq!(state.sinks.len(), 1);
        assert_eq!(state.sources.len(), 1);
        assert_eq!(state.sinks[0].description, "My Sink");
        assert!((state.sinks[0].volume - 0.5).abs() < 0.001);
        assert!(state.sinks[0].is_default);
        assert!(!state.sinks[0].muted);
        assert_eq!(state.sources[0].description, "My Source");
        assert!(state.sources[0].is_default);
        assert!(state.sources[0].muted);
    }
}

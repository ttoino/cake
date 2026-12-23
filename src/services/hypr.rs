//! Hyprland workspace + active-window state via a small custom IPC client.
//!
//! Talks directly to the Hyprland UNIX sockets instead of using a third-party
//! wrapper:
//!
//! - `$XDG_RUNTIME_DIR/hypr/$HIS/.socket.sock` for commands and JSON queries.
//! - `$XDG_RUNTIME_DIR/hypr/$HIS/.socket2.sock` for the event stream.
//!
//! Only the fields the bar renders are deserialized, and unknown fields are
//! ignored, so new Hyprland versions do not break the monitor.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

/// Always show exactly this many numbered workspaces.
pub const WORKSPACE_COUNT: usize = 10;

/// A single workspace as the bar renders it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: i32,
    pub name: String,
    pub windows: u32,
}

/// State of the focused window (for the active-window row).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowInfo {
    pub title: String,
    pub class: String,
    pub floating: bool,
    /// True when the fullscreen mode is Fullscreen or MaximizedFullscreen.
    pub fullscreen: bool,
    /// True when the fullscreen mode is Maximized or MaximizedFullscreen.
    pub maximized: bool,
    pub pinned: bool,
    pub xwayland: bool,
}

/// Full snapshot the UI renders from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyprState {
    /// Exactly `WORKSPACE_COUNT` entries, ids 1..=10, always present.
    pub workspaces: Vec<Workspace>,
    pub active_workspace: Option<i32>,
    pub active_window: Option<WindowInfo>,
}

impl Default for HyprState {
    fn default() -> Self {
        Self {
            workspaces: (1..=WORKSPACE_COUNT as i32)
                .map(|id| Workspace {
                    id,
                    name: id.to_string(),
                    windows: 0,
                })
                .collect(),
            active_workspace: None,
            active_window: None,
        }
    }
}

/// Handle for sending commands to Hyprland from the UI.
#[derive(Clone)]
pub struct HyprHandle {
    handle: tokio::runtime::Handle,
}

impl HyprHandle {
    /// Switch to the given numbered workspace.
    pub fn switch_workspace(&self, id: i32) {
        self.handle.spawn(async move {
            if let Err(e) = switch_workspace(id).await {
                tracing::error!("failed to switch to workspace {id}: {e}");
            }
        });
    }
}

/// Start the Hyprland monitor and return the state stream + command handle.
pub fn start(handle: tokio::runtime::Handle) -> (ReceiverStream<HyprState>, HyprHandle) {
    let (tx, rx) = mpsc::channel(16);
    let worker = handle.clone();
    worker.spawn(async move { run(tx).await });
    (ReceiverStream::new(rx), HyprHandle { handle })
}

// ---------------------------------------------------------------------------
// Event loop
// ---------------------------------------------------------------------------

async fn run(tx: mpsc::Sender<HyprState>) {
    let mut last: Option<HyprState> = None;
    while !tx.is_closed() {
        if let Err(e) = event_loop(&tx, &mut last).await {
            tracing::warn!("hypr event stream disconnected: {e}");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn event_loop(tx: &mpsc::Sender<HyprState>, last: &mut Option<HyprState>) -> Result<()> {
    let dir = socket_dir()?;

    // Populate the bar immediately, even before the first event arrives.
    emit_snapshot(&dir, tx, last).await;

    let stream = UnixStream::connect(dir.join(".socket2.sock"))
        .await
        .with_context(|| format!("connect to {}", dir.join(".socket2.sock").display()))?;
    let mut lines = BufReader::new(stream).lines();

    while let Some(_line) = lines.next_line().await? {
        // Coalesce bursts (workspace switches emit several events at once).
        tokio::time::sleep(Duration::from_millis(40)).await;
        if tx.is_closed() {
            return Ok(());
        }
        emit_snapshot(&dir, tx, last).await;
    }

    Ok(())
}

async fn emit_snapshot(dir: &Path, tx: &mpsc::Sender<HyprState>, last: &mut Option<HyprState>) {
    match snapshot(dir).await {
        Ok(state) => {
            if last.as_ref() != Some(&state) {
                tracing::debug!(?state, "hypr state changed");
                *last = Some(state.clone());
                let _ = tx.send(state).await;
            }
        }
        Err(e) => tracing::warn!("hypr snapshot failed: {e}"),
    }
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

async fn snapshot(dir: &Path) -> Result<HyprState> {
    let active_workspace = request(dir, "j/activeworkspace").await?;
    let workspaces = request(dir, "j/workspaces").await?;
    let active_window = request(dir, "j/activewindow").await?;
    state_from_json(&active_workspace, &workspaces, &active_window)
}

/// Send one request on the command socket.
///
/// The Hyprland IPC docs warn that unclosed connections block the compositor
/// for up to five seconds, so every request is bounded by a timeout and the
/// stream is dropped at the end of the call.
async fn request(dir: &Path, command: &str) -> Result<String> {
    tokio::time::timeout(Duration::from_secs(3), request_inner(dir, command))
        .await
        .with_context(|| format!("Hyprland request `{command}` timed out"))?
}

async fn request_inner(dir: &Path, command: &str) -> Result<String> {
    let mut stream = UnixStream::connect(dir.join(".socket.sock"))
        .await
        .with_context(|| format!("connect to {}", dir.join(".socket.sock").display()))?;
    stream.write_all(command.as_bytes()).await?;
    stream.shutdown().await?;

    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    Ok(response)
}

async fn switch_workspace(id: i32) -> Result<()> {
    let dir = socket_dir()?;

    // Hyprland 0.57+ with a Lua config wraps `dispatch` arguments as Lua and
    // rejects the classic syntax, so try the Lua dispatcher first.
    let lua = format!(r#"eval hl.dispatch(hl.dsp.focus({{ workspace = "{id}" }}))"#);
    if let Ok(response) = request(&dir, &lua).await
        && response.trim() == "ok"
    {
        return Ok(());
    }

    // Classic configs still accept the plain dispatcher syntax.
    let classic = format!("dispatch workspace {id}");
    let response = request(&dir, &classic).await?;
    let response = response.trim();
    if !response.is_empty() && response != "ok" {
        anyhow::bail!("Hyprland returned: {response}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawActiveWorkspace {
    id: i32,
}

#[derive(Deserialize)]
struct RawWorkspace {
    id: i32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    windows: u32,
}

#[derive(Deserialize)]
struct RawWindow {
    #[serde(default)]
    title: String,
    #[serde(default)]
    class: String,
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    fullscreen: u8,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    xwayland: bool,
}

/// Build a [`HyprState`] from the three raw JSON responses.
fn state_from_json(
    active_workspace: &str,
    workspaces: &str,
    active_window: &str,
) -> Result<HyprState> {
    let active_workspace = serde_json::from_str::<RawActiveWorkspace>(active_workspace)
        .ok()
        .map(|w| w.id);

    let raw_workspaces: Vec<RawWorkspace> =
        serde_json::from_str(workspaces).context("parse workspaces")?;
    let live: HashMap<i32, RawWorkspace> = raw_workspaces.into_iter().map(|w| (w.id, w)).collect();

    let workspaces = (1..=WORKSPACE_COUNT as i32)
        .map(|id| match live.get(&id) {
            Some(w) => Workspace {
                id,
                name: if w.name.is_empty() {
                    id.to_string()
                } else {
                    w.name.clone()
                },
                windows: w.windows,
            },
            None => Workspace {
                id,
                name: id.to_string(),
                windows: 0,
            },
        })
        .collect();

    Ok(HyprState {
        workspaces,
        active_workspace,
        active_window: parse_active_window(active_window),
    })
}

fn parse_active_window(json: &str) -> Option<WindowInfo> {
    let json = json.trim();
    if json.is_empty() || json == "{}" || json == "null" {
        return None;
    }
    let raw = serde_json::from_str::<RawWindow>(json).ok()?;
    let mode = raw.fullscreen;
    Some(WindowInfo {
        title: raw.title,
        class: raw.class,
        floating: raw.floating,
        fullscreen: matches!(mode, 2 | 3),
        maximized: matches!(mode, 1 | 3),
        pinned: raw.pinned,
        xwayland: raw.xwayland,
    })
}

// ---------------------------------------------------------------------------
// Socket discovery
// ---------------------------------------------------------------------------

fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    use std::os::unix::fs::MetadataExt as _;
    let uid = std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(0);
    PathBuf::from(format!("/run/user/{uid}"))
}

/// Resolve the socket directory for the running Hyprland instance.
///
/// Prefers `HYPRLAND_INSTANCE_SIGNATURE`; falls back to the newest instance
/// directory with a live command socket so the bar also works when launched
/// without the environment variable.
fn socket_dir() -> Result<PathBuf> {
    let hypr = runtime_dir().join("hypr");

    if let Ok(signature) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let dir = hypr.join(signature);
        if dir.join(".socket.sock").exists() {
            return Ok(dir);
        }
    }

    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&hypr)
        .with_context(|| format!("read {}", hypr.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.join(".socket.sock").exists())
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();

    candidates.sort_by_key(|(modified, _)| *modified);
    candidates
        .pop()
        .map(|(_, path)| path)
        .context("no Hyprland instance socket found")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: &str = r#"{
        "address": "1",
        "id": 3,
        "type": "normal",
        "name": "3",
        "monitor": "DP-14",
        "monitorID": 1,
        "windows": 2,
        "hasfullscreen": false,
        "lastwindow": "0x6192b24d5000",
        "lastwindowtitle": "Editor",
        "ispersistent": false,
        "tiledLayout": "dwindle"
    }"#;

    const WORKSPACES: &str = r#"[
        {
            "address": "3",
            "id": 3,
            "type": "normal",
            "name": "dev",
            "monitor": "DP-14",
            "monitorID": 1,
            "windows": 2,
            "hasfullscreen": false,
            "lastwindow": "0x6192b24d5000",
            "lastwindowtitle": "Editor",
            "ispersistent": false,
            "tiledLayout": "dwindle"
        }
    ]"#;

    const WINDOW: &str = r#"{
        "address": "0x6192b24d5000",
        "mapped": true,
        "at": [-3424, 112],
        "size": [3408, 1312],
        "workspace": {"address": "3", "id": 3, "type": "normal", "name": "dev"},
        "floating": false,
        "monitor": 1,
        "class": "firefox",
        "title": "Mozilla Firefox",
        "initialClass": "firefox",
        "initialTitle": "Mozilla Firefox",
        "pid": 3524,
        "xwayland": false,
        "pinned": false,
        "fullscreen": 0,
        "fullscreenClient": 0,
        "fullscreenHandler": "default",
        "grouped": [],
        "tags": [],
        "swallowing": "0x0",
        "focusHistoryID": 0,
        "stableId": "18000004"
    }"#;

    #[test]
    fn pads_workspaces_to_ten_and_preserves_names() {
        let state = state_from_json(ACTIVE, WORKSPACES, "{}").expect("parse state");
        assert_eq!(state.workspaces.len(), WORKSPACE_COUNT);
        assert_eq!(state.active_workspace, Some(3));
        assert_eq!(state.active_window, None);

        let ws3 = &state.workspaces[2];
        assert_eq!(ws3.id, 3);
        assert_eq!(ws3.name, "dev");
        assert_eq!(ws3.windows, 2);

        let empty = &state.workspaces[0];
        assert_eq!(empty.id, 1);
        assert_eq!(empty.windows, 0);
    }

    #[test]
    fn parses_active_window_and_ignores_unknown_fields() {
        let state = state_from_json(ACTIVE, WORKSPACES, WINDOW).expect("parse state");
        let window = state.active_window.expect("active window");
        assert_eq!(window.title, "Mozilla Firefox");
        assert_eq!(window.class, "firefox");
        assert!(!window.floating);
        assert!(!window.fullscreen);
        assert!(!window.maximized);
        assert!(!window.pinned);
        assert!(!window.xwayland);
    }

    #[test]
    fn maps_fullscreen_modes() {
        let cases = [
            (0, false, false),
            (1, false, true),
            (2, true, false),
            (3, true, true),
        ];

        for (mode, fullscreen, maximized) in cases {
            let json = format!(r#"{{"title": "t", "class": "c", "fullscreen": {mode}}}"#);
            let window = parse_active_window(&json).expect("window");
            assert_eq!(window.fullscreen, fullscreen, "mode {mode}");
            assert_eq!(window.maximized, maximized, "mode {mode}");
        }
    }

    #[test]
    fn treats_empty_active_window_as_none() {
        assert!(parse_active_window("").is_none());
        assert!(parse_active_window("{}").is_none());
        assert!(parse_active_window("null").is_none());
        assert!(parse_active_window("  \n ").is_none());
    }
}

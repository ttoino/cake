//! Brightness via sysfs (`/sys/class/backlight/*/brightness`).
//!
//! Reading is event-driven through `udevadm monitor --subsystem-match=backlight`;
//! if that is unavailable we fall back to polling. Writing brightness values is
//! done directly through the sysfs `brightness` file.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::io::AsyncBufReadExt as _;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tracing;

// ---------------------------------------------------------------------------
// Public state
// ---------------------------------------------------------------------------

/// Current backlight brightness state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrightnessState {
    /// Perceived brightness in the range `0.0` – `1.0`.
    pub percentage: f64,
    /// Backlight device name (e.g. `intel_backlight`).
    pub device: String,
    /// Whether any backlight device was found.
    pub available: bool,
}

// ---------------------------------------------------------------------------
// Handle
// ---------------------------------------------------------------------------

/// Handle for changing the backlight brightness.
#[derive(Clone)]
pub struct BrightnessHandle {
    device: String,
    handle: tokio::runtime::Handle,
}

impl BrightnessHandle {
    /// Set brightness to `pct` in the range `0.0` – `1.0`.
    pub fn set_percentage(&self, pct: f64) {
        if self.device.is_empty() {
            return;
        }
        let device = self.device.clone();
        let pct = pct.clamp(0.0, 1.0);
        self.handle.spawn_blocking(move || {
            if let Err(e) = set_device_percentage(&device, pct) {
                tracing::warn!("failed to set brightness for {device}: {e}");
            }
        });
    }
}

fn set_device_percentage(device: &str, pct: f64) -> anyhow::Result<()> {
    let base = PathBuf::from("/sys/class/backlight").join(device);
    let max: f64 = fs::read_to_string(base.join("max_brightness"))?
        .trim()
        .parse()
        .unwrap_or(1.0);
    let val = (pct * max).round() as u32;
    fs::write(base.join("brightness"), val.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Inner state
// ---------------------------------------------------------------------------

struct Inner {
    tx: mpsc::Sender<BrightnessState>,
    state: RwLock<BrightnessState>,
}

impl Inner {
    async fn send_if_changed(&self, state: BrightnessState) {
        let current = self.state.read().unwrap_or_else(|e| e.into_inner()).clone();
        if state == current {
            return;
        }
        *self.state.write().unwrap_or_else(|e| e.into_inner()) = state.clone();
        let _ = self.tx.send(state).await;
    }
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

/// Start monitoring the backlight brightness.
///
/// Returns a stream of state updates and a handle for issuing brightness
/// changes.
pub fn start(
    handle: tokio::runtime::Handle,
) -> (ReceiverStream<BrightnessState>, BrightnessHandle) {
    let (tx, rx) = mpsc::channel::<BrightnessState>(16);
    let initial = read_brightness();
    let device = initial.device.clone();

    let inner = Arc::new(Inner {
        tx,
        state: RwLock::new(initial.clone()),
    });

    let inner_task = inner.clone();
    handle.spawn(async move {
        inner_task.send_if_changed(initial).await;
        monitor_task(inner_task).await;
    });

    (ReceiverStream::new(rx), BrightnessHandle { device, handle })
}

async fn monitor_task(inner: Arc<Inner>) {
    loop {
        match run_udevadm_monitor().await {
            Ok(mut lines) => {
                while let Ok(Some(_line)) = lines.next_line().await {
                    if let Ok(state) = tokio::task::spawn_blocking(read_brightness).await {
                        inner.send_if_changed(state).await;
                    }
                }
                tracing::warn!("udevadm monitor (backlight) exited; restarting in 5s");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            Err(e) => {
                tracing::warn!(
                    "failed to start udevadm monitor for backlight: {e}; falling back to polling"
                );
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if let Ok(state) = tokio::task::spawn_blocking(read_brightness).await {
                        inner.send_if_changed(state).await;
                    }
                }
            }
        }
    }
}

async fn run_udevadm_monitor()
-> anyhow::Result<tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>> {
    let mut child = tokio::process::Command::new("udevadm")
        .args(["monitor", "--subsystem-match=backlight", "--property"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("no stdout"))?;
    Ok(tokio::io::BufReader::new(stdout).lines())
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

fn read_brightness() -> BrightnessState {
    let Ok(entries) = fs::read_dir("/sys/class/backlight") else {
        return BrightnessState::default();
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let base = entry.path();
        let Ok(max) = fs::read_to_string(base.join("max_brightness")) else {
            continue;
        };
        let Ok(cur) = fs::read_to_string(base.join("brightness")) else {
            continue;
        };
        let max: f64 = max.trim().parse().unwrap_or(1.0);
        let cur: f64 = cur.trim().parse().unwrap_or(0.0);
        return BrightnessState {
            percentage: if max > 0.0 {
                (cur / max).clamp(0.0, 1.0)
            } else {
                0.0
            },
            device: name,
            available: true,
        };
    }

    BrightnessState::default()
}

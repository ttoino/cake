//! System info: battery, CPU, RAM, disk, GPU, fans, temperatures, uptime.
//!
//! Battery is event-driven via `udevadm monitor`; everything else is polled only
//! while the system panel is open.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncBufReadExt as _;
use tokio::sync::{Notify, RwLock, mpsc};
use tokio_stream::wrappers::ReceiverStream;

// ---------------------------------------------------------------------------
// Public state
// ---------------------------------------------------------------------------

/// Full system state streamed to the UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemState {
    pub battery: BatteryInfo,
    pub cpu_usage: f32,
    pub ram_usage: f32,
    pub ram_total_gb: f32,
    pub disks: Vec<DiskInfo>,
    pub gpus: Vec<GpuInfo>,
    pub fans: Vec<FanInfo>,
    pub temperatures: Vec<(String, f32)>,
    pub hostname: String,
    pub uptime_seconds: f64,
}

/// Battery status.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatteryInfo {
    pub percentage: f64,
    pub charging: bool,
    pub present: bool,
    pub charge_end_threshold: Option<u8>,
    pub charge_start_threshold: Option<u8>,
}

/// A single mounted filesystem.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskInfo {
    pub mount: String,
    pub total_gb: f32,
    pub used_gb: f32,
}

/// A single GPU.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuInfo {
    pub name: String,
    pub usage: Option<f32>,
    pub temp_c: Option<f32>,
}

/// A single fan.
#[derive(Clone, Debug, PartialEq)]
pub struct FanInfo {
    pub name: String,
    pub rpm: u32,
}

// ---------------------------------------------------------------------------
// Handle
// ---------------------------------------------------------------------------

/// Handle for controlling the system monitor.
#[derive(Clone)]
pub struct SystemHandle {
    inner: Arc<Inner>,
}

impl SystemHandle {
    /// Tell the service whether the system panel is currently open.
    pub fn set_panel_open(&self, open: bool) {
        if self.inner.panel_open.swap(open, Ordering::Relaxed) != open {
            self.inner.notify.notify_one();
        }
    }
}

// ---------------------------------------------------------------------------
// Inner state
// ---------------------------------------------------------------------------

struct Inner {
    #[allow(dead_code)]
    handle: tokio::runtime::Handle,
    state: RwLock<SystemState>,
    panel_open: AtomicBool,
    notify: Arc<Notify>,
    tx: mpsc::Sender<SystemState>,
    prev_cpu: Mutex<Option<CpuSample>>,
}

#[derive(Clone, Copy, Debug)]
struct CpuSample {
    idle: u64,
    total: u64,
}

impl Inner {
    async fn read_and_send(&self) {
        let current = self.state.read().await.clone();
        let fallback = current.clone();
        let prev = self.prev_cpu.lock().ok().and_then(|g| *g);

        let (state, new_sample) = tokio::task::spawn_blocking(move || {
            let mut state = current;

            let (cpu_usage, new_sample) = read_cpu(prev);
            state.cpu_usage = cpu_usage;

            let (ram_usage, ram_total_gb) = read_ram();
            state.ram_usage = ram_usage;
            state.ram_total_gb = ram_total_gb;

            state.disks = read_disks();
            state.gpus = read_gpus();
            state.fans = read_fans();
            state.temperatures = read_temperatures();
            state.hostname = read_hostname();
            state.uptime_seconds = read_uptime();

            (state, new_sample)
        })
        .await
        .unwrap_or((fallback, None));

        if let Some(sample) = new_sample
            && let Ok(mut guard) = self.prev_cpu.lock()
        {
            *guard = Some(sample);
        }

        self.send_if_changed(state).await;
    }

    async fn update_battery(&self) {
        let mut state = self.state.read().await.clone();
        state.battery = read_battery();
        self.send_if_changed(state).await;
    }

    async fn send_if_changed(&self, state: SystemState) {
        if state == *self.state.read().await {
            return;
        }
        *self.state.write().await = state.clone();
        let _ = self.tx.send(state).await;
    }
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

/// Start the system monitor.
///
/// Returns a stream of state updates and a handle for toggling detailed
/// polling based on UI visibility.
pub fn start(handle: tokio::runtime::Handle) -> (ReceiverStream<SystemState>, SystemHandle) {
    let (tx, rx) = mpsc::channel::<SystemState>(16);
    let inner = Arc::new(Inner {
        handle: handle.clone(),
        state: RwLock::new(SystemState::default()),
        panel_open: AtomicBool::new(false),
        notify: Arc::new(Notify::new()),
        tx,
        prev_cpu: Mutex::new(None),
    });

    let battery_inner = inner.clone();
    handle.spawn(async move {
        battery_task(battery_inner).await;
    });

    let poll_inner = inner.clone();
    handle.spawn(async move {
        poll_task(poll_inner).await;
    });

    (ReceiverStream::new(rx), SystemHandle { inner })
}

async fn battery_task(inner: Arc<Inner>) {
    loop {
        inner.update_battery().await;

        match run_udevadm_monitor().await {
            Ok(mut lines) => {
                while let Ok(Some(_line)) = lines.next_line().await {
                    inner.update_battery().await;
                }
                tracing::warn!("udevadm monitor exited; restarting in 5s");
            }
            Err(e) => {
                tracing::warn!("failed to start udevadm monitor: {e}; falling back to polling");
                // Poll battery every 5 s when udevadm is unavailable.
                for _ in 0..6 {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    inner.update_battery().await;
                }
            }
        }
    }
}

async fn run_udevadm_monitor()
-> anyhow::Result<tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>> {
    let mut child = tokio::process::Command::new("udevadm")
        .args(["monitor", "--subsystem-match=power_supply", "--property"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("no stdout"))?;
    Ok(tokio::io::BufReader::new(stdout).lines())
}

async fn poll_task(inner: Arc<Inner>) {
    loop {
        inner.notify.notified().await;

        while inner.panel_open.load(Ordering::Relaxed) {
            inner.read_and_send().await;

            tokio::select! {
                _ = inner.notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Battery
// ---------------------------------------------------------------------------

fn read_battery() -> BatteryInfo {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return BatteryInfo::default();
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("BAT") {
            continue;
        }
        let base = entry.path();

        let status = read_string(&base.join("status")).unwrap_or_default();
        let charging = status.trim() == "Charging";

        let percentage = read_energy_or_charge_percentage(&base);

        let charge_end_threshold = read_threshold(&base, "charge_control_end_threshold");
        let charge_start_threshold = read_threshold(&base, "charge_control_start_threshold");

        return BatteryInfo {
            percentage,
            charging,
            present: true,
            charge_end_threshold,
            charge_start_threshold,
        };
    }

    BatteryInfo::default()
}

fn read_energy_or_charge_percentage(base: &Path) -> f64 {
    if let (Some(full), Some(now)) = (
        read_f64(&base.join("energy_full")),
        read_f64(&base.join("energy_now")),
    ) && full > 0.0
    {
        return (now / full).clamp(0.0, 1.0);
    }
    if let (Some(full), Some(now)) = (
        read_f64(&base.join("charge_full")),
        read_f64(&base.join("charge_now")),
    ) && full > 0.0
    {
        return (now / full).clamp(0.0, 1.0);
    }
    0.0
}

fn read_threshold(base: &Path, file: &str) -> Option<u8> {
    read_string(&base.join(file))?
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|&v| v > 0 && v <= 100)
}

// ---------------------------------------------------------------------------
// CPU
// ---------------------------------------------------------------------------

fn read_cpu(prev: Option<CpuSample>) -> (f32, Option<CpuSample>) {
    let Ok(s) = fs::read_to_string("/proc/stat") else {
        return (0.0, prev);
    };
    let Some(first) = s.lines().next() else {
        return (0.0, prev);
    };
    let parts: Vec<u64> = first
        .split_whitespace()
        .skip(1)
        .filter_map(|p| p.parse().ok())
        .collect();
    if parts.len() < 4 {
        return (0.0, prev);
    }

    let idle = parts[3];
    let total = parts.iter().sum();
    let sample = CpuSample { idle, total };

    let usage = if let Some(prev) = prev {
        let delta_idle = idle.saturating_sub(prev.idle);
        let delta_total = total.saturating_sub(prev.total);
        if delta_total > 0 {
            (1.0 - (delta_idle as f32 / delta_total as f32)) * 100.0
        } else {
            0.0
        }
    } else {
        0.0
    };

    (usage.clamp(0.0, 100.0), Some(sample))
}

// ---------------------------------------------------------------------------
// RAM
// ---------------------------------------------------------------------------

fn read_ram() -> (f32, f32) {
    let Ok(s) = fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0);
    };

    let mut total_kb = 0u64;
    let mut available_kb = 0u64;
    for line in s.lines() {
        if line.starts_with("MemTotal:") {
            total_kb = line
                .split_whitespace()
                .nth(1)
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if line.starts_with("MemAvailable:") {
            available_kb = line
                .split_whitespace()
                .nth(1)
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        }
    }

    if total_kb == 0 {
        return (0.0, 0.0);
    }

    let used = total_kb.saturating_sub(available_kb);
    let usage = (used as f32 / total_kb as f32) * 100.0;
    let total_gb = total_kb as f32 / 1_048_576.0;
    (usage, total_gb)
}

// ---------------------------------------------------------------------------
// Disks
// ---------------------------------------------------------------------------

const PSEUDO_FILESYSTEMS: &[&str] = &[
    "proc",
    "sysfs",
    "devtmpfs",
    "tmpfs",
    "devpts",
    "cgroup",
    "cgroup2",
    "debugfs",
    "tracefs",
    "configfs",
    "fusectl",
    "pstore",
    "bpf",
    "hugetlbfs",
    "mqueue",
    "rpc_pipefs",
    "nfsd",
    "autofs",
    "overlay",
    "squashfs",
    "securityfs",
    "efivarfs",
];

fn read_disks() -> Vec<DiskInfo> {
    let Ok(s) = fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut disks = Vec::new();

    for line in s.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let fs = parts[2];
        if PSEUDO_FILESYSTEMS.contains(&fs) {
            continue;
        }
        let mount = parts[1].to_string();
        // Deduplicate by mount point.
        if !seen.insert(mount.clone()) {
            continue;
        }
        if let Some((total_bytes, used_bytes)) = statvfs_usage(&mount) {
            let total_gb = bytes_to_gb(total_bytes);
            let used_gb = bytes_to_gb(used_bytes);
            disks.push(DiskInfo {
                mount,
                total_gb,
                used_gb,
            });
        }
    }

    disks.sort_by(|a, b| a.mount.cmp(&b.mount));
    disks
}

fn statvfs_usage(path: &str) -> Option<(u64, u64)> {
    let stat = rustix::fs::statvfs(path).ok()?;
    let frsize = stat.f_frsize;
    let total = stat.f_blocks * frsize;
    let avail = stat.f_bavail * frsize;
    let used = total.saturating_sub(avail);
    Some((total, used))
}

fn bytes_to_gb(bytes: u64) -> f32 {
    bytes as f32 / (1024.0 * 1024.0 * 1024.0)
}

// ---------------------------------------------------------------------------
// GPUs
// ---------------------------------------------------------------------------

fn read_gpus() -> Vec<GpuInfo> {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };

    let mut gpus = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let base = entry.path();
        let Some(vendor_id) = read_hex(&base.join("device/vendor")) else {
            continue;
        };

        let vendor = match vendor_id {
            0x10de => "NVIDIA",
            0x1002 => "AMD",
            0x8086 => "Intel",
            _ => "GPU",
        };

        let usage = read_f32_percent(&base.join("device/gpu_busy_percent"));
        let temp_c = read_hwmon_temp(&base.join("device/hwmon"));

        gpus.push(GpuInfo {
            name: vendor.to_string(),
            usage,
            temp_c,
        });
    }

    gpus
}

fn read_hwmon_temp(hwmon_dir: &Path) -> Option<f32> {
    let Ok(entries) = fs::read_dir(hwmon_dir) else {
        return None;
    };
    for hwmon in entries.flatten() {
        for temp_name in ["temp1_input", "temp2_input", "temp3_input"] {
            let path = hwmon.path().join(temp_name);
            if let Some(mc) = read_u64(&path) {
                return Some((mc as f32 / 1000.0).clamp(0.0, 1000.0));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Fans
// ---------------------------------------------------------------------------

fn read_fans() -> Vec<FanInfo> {
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return Vec::new();
    };

    let mut fans = Vec::new();
    for entry in entries.flatten() {
        let base = entry.path();
        let name = read_string(&base.join("name")).unwrap_or_else(|| "fan".to_string());

        let Ok(files) = fs::read_dir(&base) else {
            continue;
        };
        for file in files.flatten() {
            let fname = file.file_name().to_string_lossy().to_string();
            if !(fname.starts_with("fan") && fname.ends_with("_input")) {
                continue;
            }
            let index = fname
                .trim_start_matches("fan")
                .trim_end_matches("_input")
                .to_string();
            let label = read_string(&base.join(format!("fan{index}_label")))
                .unwrap_or_else(|| format!("Fan {index}"));
            if let Some(rpm) = read_u32(&file.path()) {
                fans.push(FanInfo {
                    name: format!("{name} {label}"),
                    rpm,
                });
            }
        }
    }

    fans
}

// ---------------------------------------------------------------------------
// Temperatures
// ---------------------------------------------------------------------------

fn read_temperatures() -> Vec<(String, f32)> {
    let mut temps = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/thermal") else {
        return temps;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let base = entry.path();
        let Ok(temp) = fs::read_to_string(base.join("temp")) else {
            continue;
        };
        let temp_mc: f32 = temp.trim().parse().unwrap_or(0.0);
        if temp_mc > 0.0 {
            let label = read_string(&base.join("type")).unwrap_or(name.clone());
            temps.push((label, temp_mc / 1000.0));
        }
    }

    temps
}

// ---------------------------------------------------------------------------
// Hostname / uptime
// ---------------------------------------------------------------------------

fn read_hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn read_uptime() -> f64 {
    fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|n| n.parse().ok()))
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn read_string(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_f64(path: &Path) -> Option<f64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn read_u32(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn read_hex(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
}

fn read_f32_percent(path: &Path) -> Option<f32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .map(|v| v.clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_threshold_parses_valid_values() {
        let dir = std::env::temp_dir().join(format!("cake-battery-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(dir.join("charge_control_end_threshold"), "80\n").unwrap();
        std::fs::write(dir.join("charge_control_start_threshold"), "40\n").unwrap();

        assert_eq!(
            read_threshold(&dir, "charge_control_end_threshold"),
            Some(80)
        );
        assert_eq!(
            read_threshold(&dir, "charge_control_start_threshold"),
            Some(40)
        );

        std::fs::write(dir.join("charge_control_end_threshold"), "0\n").unwrap();
        assert_eq!(read_threshold(&dir, "charge_control_end_threshold"), None);

        std::fs::write(dir.join("charge_control_end_threshold"), "garbage\n").unwrap();
        assert_eq!(read_threshold(&dir, "charge_control_end_threshold"), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

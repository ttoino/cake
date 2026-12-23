//! Material Symbols Rounded codepoints used by the bar.
//! Reference: https://github.com/google/material-design-icons
//! Lifted from the prior reference cake `lib/chars.ts`.

pub const FONT_FAMILY: &str = "Material Symbols Rounded";

// Workspaces — M3 toggle icon button with radio-button glyph
pub const RADIO_BUTTON_CHECKED: &str = "\u{e837}";
pub const RADIO_BUTTON_UNCHECKED: &str = "\u{e836}";
pub const RADIO_BUTTON_PARTIAL: &str = "\u{f560}";

// Power menu
pub const POWER: &str = "\u{e6b6}";

// Run / launcher
pub const RUN: &str = "\u{e627}"; // rocket_launch

// Sidebar module toggles
pub const AUDIO: &str = "\u{e050}"; // volume_up
pub const MEDIA: &str = "\u{e405}"; // music_note
pub const BLUETOOTH: &str = "\u{e1a7}"; // bluetooth
pub const NETWORK: &str = "\u{e63e}"; // wifi
pub const SYSTEM: &str = "\u{e8b8}"; // settings
pub const BRIGHTNESS: &str = "\u{e1a1}"; // brightness_6
pub const NOTIFICATIONS: &str = "\u{e7f4}"; // notifications
pub const CALENDAR: &str = "\u{e935}"; // calendar_month

// Device type icons
pub const HEADPHONES: &str = "\u{f01f}"; // headphones
pub const HEADSET_MIC: &str = "\u{e311}"; // headset_mic
pub const MIC: &str = "\u{e029}"; // mic
pub const SPEAKER: &str = "\u{e32d}"; // speaker
pub const TV: &str = "\u{e63b}"; // tv
pub const COMPUTER: &str = "\u{e30a}"; // computer
pub const MOBILE: &str = "\u{e7ba}"; // mobile
pub const MOUSE: &str = "\u{e323}"; // mouse
pub const KEYBOARD: &str = "\u{e312}"; // keyboard
pub const SPORTS_ESPORTS: &str = "\u{ea28}"; // sports_esports
pub const CAMERA: &str = "\u{e3af}"; // camera
pub const VIDEOCAM: &str = "\u{e04b}"; // videocam
pub const PRINT: &str = "\u{e8ad}"; // print
pub const SCANNER: &str = "\u{e329}"; // scanner

// Bluetooth status icons
pub const BLUETOOTH_DISABLED: &str = "\u{e1a9}"; // bluetooth_disabled
pub const BLUETOOTH_CONNECTED: &str = "\u{e1a8}"; // bluetooth_connected

// Network icons
pub const NETWORK_OFF: &str = "\u{e1da}"; // signal_wifi_off
pub const NETWORK_WIFI: &str = "\u{FF002}"; // meterial-symbols network_wifi (variable)
pub const WIRED: &str = "\u{eb2f}"; // lan
pub const VPN: &str = "\u{e0da}"; // vpn_key

/// Meterial Symbols variable-font PGRS class for a Wi-Fi strength (0–100).
pub fn wifi_pgrs_class(strength: u8) -> String {
    let pgrs = (strength as i32).clamp(0, 100);
    format!("pgrs-{pgrs}")
}

// Volume icons
pub const VOLUME_MUTE: &str = "\u{e04e}"; // volume_mute
pub const VOLUME_OFF: &str = "\u{e04d}"; // volume_off
pub const VOLUME_UP: &str = "\u{e050}"; // volume_up

// Brightness icons
pub const BRIGHTNESS_LOW: &str = "\u{e1ad}"; // brightness_low
pub const BRIGHTNESS_MEDIUM: &str = "\u{e1ae}"; // brightness_medium
pub const BRIGHTNESS_HIGH: &str = "\u{e1ac}"; // brightness_high

// Media controls
pub const SKIP_PREVIOUS: &str = "\u{e045}"; // skip_previous
pub const PLAY: &str = "\u{e037}"; // play_arrow
pub const PAUSE: &str = "\u{e034}"; // pause
pub const SKIP_NEXT: &str = "\u{e044}"; // skip_next

// System icons
pub const CPU: &str = "\u{e30d}"; // developer_board
pub const RAM: &str = "\u{e322}"; // memory
pub const STORAGE: &str = "\u{e1db}"; // storage
pub const GPU: &str = "\u{e63b}"; // tv
pub const FAN: &str = "\u{f168}"; // mode_fan
pub const THERMOMETER: &str = "\u{e1ff}"; // device_thermostat

// Meterial Symbols variable battery icons
pub const BATTERY: &str = "\u{FF000}";
pub const BATTERY_CHARGING: &str = "\u{FF004}";

/// Map a BlueZ device `Icon` property to a Material Symbols codepoint.
pub fn device_icon_codepoint(icon: Option<&str>, fallback: &'static str) -> &'static str {
    match icon {
        Some("audio-headphones") => HEADPHONES,
        Some("audio-headset") => HEADSET_MIC,
        Some("audio-speakers") => SPEAKER,
        Some("camera-photo") => CAMERA,
        Some("camera-video") => VIDEOCAM,
        Some("computer") => COMPUTER,
        Some("input-gaming") => SPORTS_ESPORTS,
        Some("input-keyboard") => KEYBOARD,
        Some("input-mouse") => MOUSE,
        Some("phone") => MOBILE,
        Some("printer") => PRINT,
        Some("scanner") => SCANNER,
        Some("video-display") => VIDEOCAM,
        _ => fallback,
    }
}

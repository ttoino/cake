//! Register the bundled Material Symbols Rounded and Meterial Symbols TTFs
//! with fontconfig so the `"Material Symbols Rounded"` and `"Meterial Symbols"`
//! families resolve even on hosts that don't install the fonts system-wide.
//!
//! Strategy: write the bundled bytes to the per-user font directory
//! (`~/.local/share/fonts/`), which fontconfig scans automatically. This
//! installs the fonts for the current user without requiring a system-wide
//! install; GTK/Pango pick them up via fontconfig.

use std::io::Write;

/// Bundle definition.
struct FontAsset {
    name: &'static str,
    bytes: &'static [u8],
}

/// Install all bundled fonts into `~/.local/share/fonts/` and return the
/// directory path.
pub fn install_to_user_fonts() -> std::path::PathBuf {
    let assets = [
        FontAsset {
            name: "MaterialSymbolsRounded.ttf",
            bytes: include_bytes!("../assets/MaterialSymbolsRounded.ttf"),
        },
        FontAsset {
            name: "MeterialSymbols.ttf",
            bytes: include_bytes!("../assets/MeterialSymbols.ttf"),
        },
    ];

    let dir =
        dirs_compat::user_font_dir().unwrap_or_else(|| gtk::glib::user_data_dir().join("fonts"));
    let _ = std::fs::create_dir_all(&dir);

    for asset in assets {
        let path = dir.join(asset.name);
        let needs_write = match std::fs::metadata(&path) {
            Ok(m) => m.len() as usize != asset.bytes.len(),
            Err(_) => true,
        };
        if needs_write && let Ok(mut f) = std::fs::File::create(&path) {
            let _ = f.write_all(asset.bytes);
        }
    }

    dir
}

/// Minimal shim around the `dirs` crate so we don't have to add a new dep.
mod dirs_compat {
    use std::path::PathBuf;

    pub fn user_font_dir() -> Option<PathBuf> {
        // $XDG_DATA_HOME/fonts, falling back to $HOME/.local/share/fonts.
        if let Ok(p) = std::env::var("XDG_DATA_HOME") {
            return Some(PathBuf::from(p).join("fonts"));
        }
        if let Ok(home) = std::env::var("HOME") {
            return Some(PathBuf::from(home).join(".local/share/fonts"));
        }
        None
    }
}

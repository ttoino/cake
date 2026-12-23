//! Load the bundled Material Symbols Rounded and Meterial Symbols TTFs into
//! Pango's default font map.
//!
//! The fonts are embedded in the binary and backed by anonymous `memfd`
//! objects exposed through `/proc/self/fd`. Nothing is written to the user's
//! home directory or fontconfig caches, and the fonts are available on the
//! very first frame.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::sync::OnceLock;

use anyhow::{Context as _, Result, anyhow};
use gtk::pango::prelude::FontMapExt as _;
use gtk::prelude::WidgetExt as _;
use rustix::fs::{MemfdFlags, memfd_create};

struct FontAsset {
    name: &'static str,
    bytes: &'static [u8],
}

const FONTS: &[FontAsset] = &[
    FontAsset {
        name: "MaterialSymbolsRounded.ttf",
        bytes: include_bytes!("../assets/MaterialSymbolsRounded.ttf"),
    },
    FontAsset {
        name: "MeterialSymbols.ttf",
        bytes: include_bytes!("../assets/MeterialSymbols.ttf"),
    },
];

/// Keep the backing memfd files alive for as long as Pango may load them.
static FONT_FILES: OnceLock<Vec<File>> = OnceLock::new();

/// Register the embedded fonts on GTK's default Pango font map.
pub fn register_fonts() -> Result<()> {
    if FONT_FILES.get().is_some() {
        return Ok(());
    }

    let files = prepare_font_files()?;
    let probe = gtk::Label::new(None);
    let context = probe.pango_context();
    let font_map = context
        .font_map()
        .ok_or_else(|| anyhow!("Pango has no default font map"))?;

    for (asset, file) in FONTS.iter().zip(&files) {
        let path = format!("/proc/self/fd/{}", file.as_raw_fd());
        font_map
            .add_font_file(&path)
            .with_context(|| format!("register {} with Pango", asset.name))?;
    }
    font_map.changed();

    // A concurrent caller may have registered first; either way the font map
    // now has the fonts. Keep whichever backing files won the race alive.
    let _ = FONT_FILES.set(files);
    Ok(())
}

/// Write the embedded fonts into anonymous memfds and rewind them.
fn prepare_font_files() -> Result<Vec<File>> {
    let mut files = Vec::with_capacity(FONTS.len());
    for asset in FONTS {
        let fd = memfd_create(asset.name, MemfdFlags::CLOEXEC)
            .with_context(|| format!("create memfd for {}", asset.name))?;
        let mut file = File::from(fd);
        file.write_all(asset.bytes)
            .with_context(|| format!("write {}", asset.name))?;
        file.flush()
            .with_context(|| format!("flush {}", asset.name))?;
        file.seek(SeekFrom::Start(0))
            .with_context(|| format!("rewind {}", asset.name))?;
        files.push(file);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_embedded_fonts_in_memfds() {
        let files = prepare_font_files().expect("prepare embedded fonts");
        assert_eq!(files.len(), FONTS.len());
        for (asset, file) in FONTS.iter().zip(&files) {
            let metadata = file.metadata().expect("memfd metadata");
            assert_eq!(metadata.len(), asset.bytes.len() as u64);
            assert!(std::path::Path::new(&format!("/proc/self/fd/{}", file.as_raw_fd())).exists());
        }
    }
}

//! Material 3 theming for the cake bar, derived from the Catppuccin Mocha
//! palette. The [`apply`] entrypoint registers a GTK CSS provider that
//! defines every M3 color role as `@define-color` and loads the embedded
//! Material Symbols fonts into Pango in-process.

pub mod catppuccin;
pub mod css;
pub mod font;
pub mod icons;
pub mod tokens;

pub use catppuccin::mocha_scheme;
pub use icons::*;
pub use tokens::{Argb, Scheme};

use gtk::gdk;

/// Build the singleton M3 (Mocha) scheme and apply it as a CSS provider on
/// the default display. Also loads the bundled Material Symbols TTFs into
/// Pango's default font map without writing any files. Call once at startup,
/// after GTK has been initialized.
pub fn apply() {
    if let Err(e) = font::register_fonts() {
        tracing::warn!("failed to load embedded icon fonts: {e:#}");
    }

    let scheme = mocha_scheme();
    let css = css::generate(&scheme);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("default display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

//! Map the Catppuccin Mocha palette onto the M3 `Scheme` roles the bar uses.
//! Reference: https://catppuccin.com/palette

use catppuccin::PALETTE;

use super::tokens::{Argb, Scheme};

/// Borrow a Catppuccin color from the Mocha flavor and pack it as `Argb`.
fn c(name: catppuccin::ColorName) -> Argb {
    let color = &PALETTE.mocha.colors[name];
    let hex = color.hex.to_string();
    let h = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&h[0..2], 16).expect("hex r");
    let g = u8::from_str_radix(&h[2..4], 16).expect("hex g");
    let b = u8::from_str_radix(&h[4..6], 16).expect("hex b");
    Argb::from_rgb(r, g, b)
}

/// The cake Material 3 scheme, derived from Catppuccin Mocha.
///
/// Role → Catppuccin color mapping (chosen for legibility on a dark bar):
/// - `primary`        = `lavender`  (M3-ish purple-blue)
/// - `secondary`      = `sapphire`  (calmer blue)
/// - `tertiary`       = `pink`      (M3 tertiary-ish)
/// - `error`          = `red`
/// - surfaces         = `base` / `mantle` / `crust` / `surface0..2`
/// - text             = `text` / `subtext0` / `subtext1`
/// - outlines         = `overlay0` / `surface1`
pub fn mocha_scheme() -> Scheme {
    use catppuccin::ColorName::*;
    Scheme {
        primary: c(Lavender),
        on_primary: c(Base),
        primary_container: c(Surface1),
        on_primary_container: c(Text),

        secondary: c(Sapphire),
        on_secondary: c(Base),
        secondary_container: c(Surface0),
        on_secondary_container: c(Text),

        tertiary: c(Pink),
        on_tertiary: c(Base),
        tertiary_container: c(Surface2),
        on_tertiary_container: c(Text),

        error: c(Red),
        on_error: c(Base),
        error_container: c(Surface0),
        on_error_container: c(Text),

        background: c(Base),
        on_background: c(Text),
        surface: c(Base),
        on_surface: c(Text),
        surface_variant: c(Surface0),
        on_surface_variant: c(Subtext0),

        surface_container_low: c(Mantle),
        surface_container: c(Crust),
        surface_container_high: c(Surface0),

        outline: c(Overlay0),
        outline_variant: c(Surface1),
        shadow: c(Crust),
        inverse_surface: c(Text),
        inverse_on_surface: c(Base),
    }
}

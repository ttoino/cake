//! Material 3 design tokens: color roles, elevation, shape, typography.
//! Reference: https://m3.material.io/styles/color/roles

use serde::{Deserialize, Serialize};

/// sRGB color packed as ARGB (alpha in the high byte). The wire format used
/// by GTK/CSS, so conversion to `rgb(r,g,b)` is cheap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Argb(pub u32);

impl Argb {
    pub const fn rgb(self) -> (u8, u8, u8) {
        ((self.0 >> 16) as u8, (self.0 >> 8) as u8, self.0 as u8)
    }

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }

    pub fn hex(self) -> String {
        let (r, g, b) = self.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// A Material 3 color scheme: the subset of roles the bar uses. Field names
/// mirror the M3 spec.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Scheme {
    pub primary: Argb,
    pub on_primary: Argb,
    pub primary_container: Argb,
    pub on_primary_container: Argb,

    pub secondary: Argb,
    pub on_secondary: Argb,
    pub secondary_container: Argb,
    pub on_secondary_container: Argb,

    pub tertiary: Argb,
    pub on_tertiary: Argb,
    pub tertiary_container: Argb,
    pub on_tertiary_container: Argb,

    pub error: Argb,
    pub on_error: Argb,
    pub error_container: Argb,
    pub on_error_container: Argb,

    pub background: Argb,
    pub on_background: Argb,
    pub surface: Argb,
    pub on_surface: Argb,
    pub surface_variant: Argb,
    pub on_surface_variant: Argb,

    pub surface_container_low: Argb,
    pub surface_container: Argb,
    pub surface_container_high: Argb,

    pub outline: Argb,
    pub outline_variant: Argb,
    pub shadow: Argb,
    pub inverse_surface: Argb,
    pub inverse_on_surface: Argb,
}

/// Elevation tokens (dp): https://m3.material.io/styles/elevation/tokens
pub mod elevation {
    pub const LEVEL0: u32 = 0;
    pub const LEVEL1: u32 = 1;
    pub const LEVEL2: u32 = 3;
    pub const LEVEL3: u32 = 6;
    pub const LEVEL4: u32 = 8;
    pub const LEVEL5: u32 = 12;
}

/// Shape corner-radius scale (dp):
/// https://m3.material.io/styles/shape/corner-radius-scale
pub mod shape {
    pub const NONE: u32 = 0;
    pub const EXTRA_SMALL: u32 = 4;
    pub const SMALL: u32 = 8;
    pub const MEDIUM: u32 = 12;
    pub const LARGE: u32 = 16;
    pub const EXTRA_LARGE: u32 = 28;
    pub const FULL: u32 = 9999;
}

/// Material Symbols font axis defaults.
pub mod symbols_axis {
    pub const FILL_DEFAULT: f32 = 0.0;
    pub const FILL_FILLED: f32 = 1.0;
    pub const WEIGHT_DEFAULT: f32 = 400.0;
    pub const GRADE_DEFAULT: f32 = 0.0;
    pub const OPTICAL_SIZE_DEFAULT: f32 = 40.0;
}

/// Material Symbols Rounded TTF family name (matches the bundled font).
pub const SYMBOLS_FONT_FAMILY: &str = "Material Symbols Rounded";

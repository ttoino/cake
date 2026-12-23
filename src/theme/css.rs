//! Assemble the GTK CSS provider content.
//!
//! Static rules live in `resources/css/*.css`. Only the M3 color roles
//! (`@define-color`) and shape tokens (`:root` custom properties) are
//! generated from the `Scheme`.

use super::tokens::{Scheme, shape};

/// Build the full CSS string: dynamic M3 color definitions + shape variables,
/// followed by the embedded static stylesheets.
pub fn generate(scheme: &Scheme) -> String {
    let mut css = String::new();

    macro_rules! define_color {
        ($name:literal, $color:expr) => {
            css.push_str(&format!("@define-color {} {};\n", $name, $color.hex()));
        };
    }

    define_color!("primary", scheme.primary);
    define_color!("on_primary", scheme.on_primary);
    define_color!("primary_container", scheme.primary_container);
    define_color!("on_primary_container", scheme.on_primary_container);

    define_color!("secondary", scheme.secondary);
    define_color!("on_secondary", scheme.on_secondary);
    define_color!("secondary_container", scheme.secondary_container);
    define_color!("on_secondary_container", scheme.on_secondary_container);

    define_color!("tertiary", scheme.tertiary);
    define_color!("on_tertiary", scheme.on_tertiary);
    define_color!("tertiary_container", scheme.tertiary_container);
    define_color!("on_tertiary_container", scheme.on_tertiary_container);

    define_color!("error", scheme.error);
    define_color!("on_error", scheme.on_error);
    define_color!("error_container", scheme.error_container);
    define_color!("on_error_container", scheme.on_error_container);

    define_color!("background", scheme.background);
    define_color!("on_background", scheme.on_background);
    define_color!("surface", scheme.surface);
    define_color!("on_surface", scheme.on_surface);
    define_color!("surface_variant", scheme.surface_variant);
    define_color!("on_surface_variant", scheme.on_surface_variant);

    define_color!("surface_container_low", scheme.surface_container_low);
    define_color!("surface_container", scheme.surface_container);
    define_color!("surface_container_high", scheme.surface_container_high);

    define_color!("outline", scheme.outline);
    define_color!("outline_variant", scheme.outline_variant);
    define_color!("shadow", scheme.shadow);
    define_color!("inverse_surface", scheme.inverse_surface);
    define_color!("inverse_on_surface", scheme.inverse_on_surface);

    css.push_str("\n:root {\n");
    css.push_str(&format!("  --shape-none: {}px;\n", shape::NONE));
    css.push_str(&format!(
        "  --shape-extra-small: {}px;\n",
        shape::EXTRA_SMALL
    ));
    css.push_str(&format!("  --shape-small: {}px;\n", shape::SMALL));
    css.push_str(&format!("  --shape-medium: {}px;\n", shape::MEDIUM));
    css.push_str(&format!("  --shape-large: {}px;\n", shape::LARGE));
    css.push_str(&format!(
        "  --shape-extra-large: {}px;\n",
        shape::EXTRA_LARGE
    ));
    css.push_str(&format!("  --shape-full: {}px;\n", shape::FULL));
    css.push_str("}\n\n");

    css.push_str(include_str!("../../resources/css/base.css"));
    css.push_str(include_str!("../../resources/css/bar.css"));
    css.push_str(include_str!("../../resources/css/sidebar.css"));
    css.push_str(include_str!("../../resources/css/popups.css"));
    css.push_str(include_str!("../../resources/css/panels.css"));

    css
}

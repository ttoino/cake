//! Layer-shell window helpers: anchor, exclusive zone, layer setup for bars,
//! sidebars, scrim, and popup overlays.

use gtk::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// Configure a `gtk::ApplicationWindow` as a top-anchored bar layer surface
/// with the given exclusive zone (height in px).
///
/// If `monitor` is `Some`, the bar is placed on that specific monitor.
pub fn setup_bar(
    window: &gtk::ApplicationWindow,
    height: i32,
    monitor: Option<&gtk::gdk::Monitor>,
) {
    window.init_layer_shell();
    window.set_namespace(Some("cake-bar"));
    window.set_monitor(monitor);
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Bottom, false);
    window.set_exclusive_zone(height);
    window.set_default_height(height);
}

/// Configure a right-anchored sidebar layer surface. Width in px.
pub fn setup_sidebar(window: &gtk::ApplicationWindow, width: i32) {
    window.init_layer_shell();
    window.set_namespace(Some("cake-sidebar"));
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, false);
    window.set_exclusive_zone(0); // doesn't push other windows; overlays
    window.set_default_width(width);
    window.set_keyboard_mode(KeyboardMode::None);
}

/// Configure a fullscreen scrim layer surface (absorbs pointer clicks outside
/// the sidebar/popup). One per monitor.
pub fn setup_scrim(window: &gtk::ApplicationWindow) {
    window.init_layer_shell();
    window.set_namespace(Some("cake-scrim"));
    window.set_layer(Layer::Overlay);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(0);
    window.set_keyboard_mode(KeyboardMode::None);
}

/// Configure a fullscreen popup overlay with exclusive keyboard mode (for
/// the runner and power dialog).
pub fn setup_popup_overlay(window: &gtk::ApplicationWindow) {
    window.init_layer_shell();
    window.set_namespace(Some("cake-popup"));
    window.set_layer(Layer::Overlay);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(0);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
}

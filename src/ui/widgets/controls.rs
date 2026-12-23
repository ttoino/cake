//! Signal-safe wrappers for GTK controls whose model updates come from both
//! user interaction and shared state.
//!
//! Each wrapper owns its widget and connected handler ID, and blocks that
//! handler whenever state is pushed into the widget programmatically. This
//! avoids feedback loops between widget signal handlers and `SharedState`.

use gtk::prelude::*;
use gtk::{Orientation, glib};

/// A `gtk::Switch` with an owned handler ID and signal-blocked state updates.
pub struct BoundSwitch {
    widget: gtk::Switch,
    handler: glib::SignalHandlerId,
}

impl BoundSwitch {
    /// Create a switch starting at `active`; `on_change` runs only for user
    /// changes (programmatic `set_active` blocks the handler).
    pub fn new<F>(active: bool, on_change: F) -> Self
    where
        F: Fn(bool) + 'static,
    {
        let widget = gtk::Switch::builder()
            .active(active)
            .valign(gtk::Align::Center)
            .build();
        let handler = widget.connect_state_set(move |_, active| {
            on_change(active);
            glib::Propagation::Proceed
        });
        Self { widget, handler }
    }

    pub fn widget(&self) -> &gtk::Switch {
        &self.widget
    }

    /// Update the switch from app state without firing `on_change`.
    pub fn set_active(&self, active: bool) {
        self.widget.block_signal(&self.handler);
        self.widget.set_active(active);
        self.widget.unblock_signal(&self.handler);
    }
}

/// A `gtk::Scale` with an owned handler ID and signal-blocked value updates.
pub struct BoundScale {
    widget: gtk::Scale,
    handler: glib::SignalHandlerId,
}

impl BoundScale {
    /// Create a scale with the given range/step; `on_change` runs only for
    /// value changes that are not blocked by [`Self::set_value`].
    pub fn new<F>(orientation: Orientation, range: (f64, f64), step: f64, on_change: F) -> Self
    where
        F: Fn(f64) + 'static,
    {
        let widget = gtk::Scale::with_range(orientation, range.0, range.1, step);
        widget.set_draw_value(false);
        let handler = widget.connect_value_changed(move |scale| on_change(scale.value()));
        Self { widget, handler }
    }

    pub fn widget(&self) -> &gtk::Scale {
        &self.widget
    }

    /// Update the scale from app state without firing `on_change`.
    pub fn set_value(&self, value: f64) {
        self.widget.block_signal(&self.handler);
        self.widget.set_value(value);
        self.widget.unblock_signal(&self.handler);
    }

    pub fn set_range(&self, min: f64, max: f64) {
        self.widget.set_range(min, max);
    }
}

//! Bar UI: one per monitor. Left = workspaces + active window title; right =
//! clock and power button. Module buttons can be added to the right box as
//! more service backends are wired.

pub mod active_window;
pub mod component;

pub use component::{Bar, BarInit, BarInput, BarOutput};

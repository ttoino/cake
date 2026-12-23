//! UI layer: widgets, bar, sidebar, popups, scrim. All components are relm4
//! `Component`s or `FactoryComponent`s styled with Material 3 / Catppuccin
//! Mocha via the `theme` module.

pub mod bar;
pub mod bars;
pub mod popups;
pub mod scrim;
pub mod sidebar;
pub mod widgets;
pub mod windows;
pub mod worker;

pub use scrim::{Scrim, ScrimInput};
pub use worker::ServiceWorker;

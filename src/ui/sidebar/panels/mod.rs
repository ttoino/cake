//! Sidebar panel builders.
//!
//! Each module provides a `build` function that returns a placeholder widget
//! for one [`SidebarRoute`]. The [`build`] helper dispatches to the panel that
//! matches the active route.

use crate::services::popup::SidebarRoute;

pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod calendar;
pub mod media;
pub mod network;
pub mod notifications;
pub mod system;

/// Build the placeholder widget for the given sidebar route.
///
/// Panels that are real Relm4 components return empty placeholders here and
/// are added to the sidebar stack by the sidebar component itself.
pub fn build(route: SidebarRoute) -> gtk::Box {
    match route {
        SidebarRoute::Audio => gtk::Box::builder().build(),
        SidebarRoute::Media => gtk::Box::builder().build(),
        SidebarRoute::Bluetooth => gtk::Box::builder().build(),
        SidebarRoute::Network => gtk::Box::builder().build(),
        SidebarRoute::System => gtk::Box::builder().build(),
        SidebarRoute::Brightness => gtk::Box::builder().build(),
        SidebarRoute::Notifications => gtk::Box::builder().build(),
        SidebarRoute::Calendar => gtk::Box::builder().build(),
    }
}

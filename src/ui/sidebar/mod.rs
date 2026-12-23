//! Sidebar window: a right-anchored layer surface that shows expanded info
//! for a given route (audio, bluetooth, network, etc.).

pub mod component;
pub mod panels;

pub use component::{Sidebar, SidebarInit, SidebarInput};

//! Sidebar window: a right-anchored layer surface that shows expanded info
//! for a given route (audio, bluetooth, network, etc.). Content is a
//! placeholder for now; real route panels come after the service backends
//! are wired.

pub mod component;
pub mod panels;

pub use component::{Sidebar, SidebarInput, SidebarOutput};

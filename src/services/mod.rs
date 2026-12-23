//! Backend services that drive the bar. Each module exposes a `State` struct
//! and a `state_stream(period)` function returning a `Stream<Item = State>`.
//! The UI consumes these streams on the tokio runtime and forwards state into
//! relm4's typed message channel.

pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod calendar;
pub mod hypr;
pub mod ipc;
pub mod launcher;
pub mod mpris;
pub mod network;
pub mod notify;
pub mod popup;
pub mod power;
pub mod system;

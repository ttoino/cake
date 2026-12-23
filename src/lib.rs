//! cake: services + Material 3 theming for the cake desktop bar.
//!
//! The UI layer is built with Relm4 components. [`App`] is the top-level
//! orchestrator that owns the shared tokio runtime, the route state, and the
//! child window components (bar, sidebar, popups, scrim). Services live under
//! [`services`] and expose `Stream`s of state that the app consumes. Theming
//! lives under [`theme`] and is applied once at startup via [`theme::apply`].

pub mod app;
pub mod cli;
pub mod clock;
pub mod config;
pub mod error;
pub mod services;
pub mod state;
pub mod theme;
pub mod ui;

pub use app::App;
pub use theme::Scheme;

use anyhow::Result;

/// Initialise `tracing` from `RUST_LOG`. Safe to call once.
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

/// Convenience: load config, falling back to defaults silently.
pub fn load_config() -> Result<config::Config> {
    Ok(config::Config::load()?)
}

/// Build a multi-threaded tokio runtime for long-running background services.
///
/// The runtime is owned by the app component so it lives as long as the GUI.
pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("cake")
        .build()
        .expect("failed to build tokio runtime")
}

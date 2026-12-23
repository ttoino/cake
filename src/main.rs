//! cake — Hyprland desktop bar built on relm4 + gtk4-layer-shell.
//!
//! The bar is managed by a top-level Relm4 component (`cake::app::App`). See
//! `src/app.rs` for the architecture and child window wiring.

use relm4::RelmApp;

use cake::cli::{Cli, Command};
use clap::Parser;

const APP_ID: &str = "pt.toino.cake";

fn main() {
    cake::init_tracing();

    let cli = Cli::parse();

    // If a client command was given, run the IPC call and exit.
    if let Some(cmd) = cli.command.and_then(Command::into_ipc) {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        if let Err(e) = rt.block_on(cake::services::ipc::call(cmd)) {
            eprintln!("cake: IPC call failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let cfg = cake::load_config().unwrap_or_default();

    let app = gtk::Application::new(Some(APP_ID), gtk::gio::ApplicationFlags::NON_UNIQUE);

    gtk::init().expect("gtk init failed");
    cake::theme::apply();

    RelmApp::from_app(app).run::<cake::App>(cake::app::AppInit {
        calendar_profile: cfg.calendar_profile,
    });
}

//! Command-line interface for cake.
//!
//! Client commands are forwarded to the running bar via the IPC D-Bus service.

use clap::{Parser, Subcommand};

use crate::services::ipc::IpcCommand;

/// cake — Hyprland desktop bar built on relm4 + gtk4-layer-shell.
#[derive(Debug, Parser)]
#[command(name = "cake", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Available CLI commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Control a popup overlay.
    Popup {
        #[command(subcommand)]
        action: PopupAction,
    },
    /// Control the sidebar.
    Sidebar {
        #[command(subcommand)]
        action: SidebarAction,
    },
    /// Toggle do-not-disturb mode.
    Dnd,
}

/// Popup control actions.
#[derive(Debug, Subcommand)]
pub enum PopupAction {
    /// Toggle a popup open or closed.
    Toggle {
        /// Popup name: power or run.
        #[arg(default_value = "power")]
        name: String,
    },
    /// Show a popup.
    Show {
        /// Popup name: power or run.
        #[arg(default_value = "power")]
        name: String,
    },
    /// Dismiss the active popup.
    Dismiss,
}

/// Sidebar control actions.
#[derive(Debug, Subcommand)]
pub enum SidebarAction {
    /// Toggle a sidebar route open or closed.
    Toggle {
        /// Sidebar route name.
        #[arg(default_value = "audio")]
        route: String,
    },
    /// Close the sidebar.
    Close,
}

impl Command {
    /// Convert the parsed CLI command into an IPC command.
    ///
    /// Returns `None` if the command is meant to be handled locally (e.g. the
    /// bar itself when launched with no subcommand).
    pub fn into_ipc(self) -> Option<IpcCommand> {
        Some(match self {
            Command::Popup { action } => match action {
                PopupAction::Toggle { name } => IpcCommand::TogglePopup(name),
                PopupAction::Show { name } => IpcCommand::ShowPopup(name),
                PopupAction::Dismiss => IpcCommand::DismissPopup,
            },
            Command::Sidebar { action } => match action {
                SidebarAction::Toggle { route } => IpcCommand::ToggleSidebar(route),
                SidebarAction::Close => IpcCommand::CloseSidebar,
            },
            Command::Dnd => IpcCommand::ToggleDnd,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_popup_toggle() {
        let cli = Cli::parse_from(["cake", "popup", "toggle", "run"]);
        let cmd = cli.command.unwrap().into_ipc().unwrap();
        assert!(matches!(cmd, IpcCommand::TogglePopup(s) if s == "run"));
    }

    #[test]
    fn parse_sidebar_close() {
        let cli = Cli::parse_from(["cake", "sidebar", "close"]);
        let cmd = cli.command.unwrap().into_ipc().unwrap();
        assert!(matches!(cmd, IpcCommand::CloseSidebar));
    }

    #[test]
    fn parse_dnd() {
        let cli = Cli::parse_from(["cake", "dnd"]);
        let cmd = cli.command.unwrap().into_ipc().unwrap();
        assert!(matches!(cmd, IpcCommand::ToggleDnd));
    }
}

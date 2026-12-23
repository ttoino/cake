//! IPC: a zbus session service `pt.toino.cake.Ipc` that exposes methods for
//! Hyprland keybindings (and CLI dispatch) to control the bar.
//!
//! CLI parsing is handled by `crate::cli`; this module only exposes the
//! command enum and the D-Bus service/proxy.

use anyhow::Result;
use async_channel::Sender;
use zbus::{connection::Builder, fdo, interface, proxy};

#[derive(Debug, Clone)]
pub enum IpcCommand {
    TogglePopup(String),
    ShowPopup(String),
    DismissPopup,
    ToggleSidebar(String),
    CloseSidebar,
    ToggleDnd,
}

pub struct Ipc {
    pub rx: async_channel::Receiver<IpcCommand>,
}

struct IpcInterface {
    tx: Sender<IpcCommand>,
}

#[interface(name = "pt.toino.cake.Ipc")]
impl IpcInterface {
    fn toggle_popup(&self, name: &str) -> fdo::Result<()> {
        let _ = self.tx.try_send(IpcCommand::TogglePopup(name.to_string()));
        Ok(())
    }
    fn show_popup(&self, name: &str) -> fdo::Result<()> {
        let _ = self.tx.try_send(IpcCommand::ShowPopup(name.to_string()));
        Ok(())
    }
    fn dismiss_popup(&self) -> fdo::Result<()> {
        let _ = self.tx.try_send(IpcCommand::DismissPopup);
        Ok(())
    }
    fn toggle_sidebar(&self, route: &str) -> fdo::Result<()> {
        let _ = self
            .tx
            .try_send(IpcCommand::ToggleSidebar(route.to_string()));
        Ok(())
    }
    fn close_sidebar(&self) -> fdo::Result<()> {
        let _ = self.tx.try_send(IpcCommand::CloseSidebar);
        Ok(())
    }
    fn toggle_dnd(&self) -> fdo::Result<()> {
        let _ = self.tx.try_send(IpcCommand::ToggleDnd);
        Ok(())
    }
}

/// zbus proxy for CLI clients to call the running bar.
/// The generated struct is named `IpcProxy` (the macro appends `Proxy`
/// to the trait name).
#[proxy(
    interface = "pt.toino.cake.Ipc",
    default_service = "pt.toino.cake",
    default_path = "/pt/toino/cake"
)]
trait Ipc {
    fn toggle_popup(&self, name: &str) -> zbus::Result<()>;
    fn show_popup(&self, name: &str) -> zbus::Result<()>;
    fn dismiss_popup(&self) -> zbus::Result<()>;
    fn toggle_sidebar(&self, route: &str) -> zbus::Result<()>;
    fn close_sidebar(&self) -> zbus::Result<()>;
    fn toggle_dnd(&self) -> zbus::Result<()>;
}

pub fn start(handle: &tokio::runtime::Handle) -> Result<Ipc> {
    let (tx, rx) = async_channel::unbounded();
    handle.spawn(async move {
        let iface = IpcInterface { tx };
        let result = run_server(iface).await;
        if let Err(e) = result {
            tracing::error!("IPC server crashed: {e}");
        }
    });
    Ok(Ipc { rx })
}

async fn run_server(iface: IpcInterface) -> Result<()> {
    let _conn = Builder::session()?
        .name("pt.toino.cake")?
        .serve_at("/pt/toino/cake", iface)?
        .build()
        .await?;
    tracing::info!("IPC service started");
    std::future::pending::<()>().await;
    #[allow(unreachable_code)]
    Ok(())
}

pub async fn call(cmd: IpcCommand) -> Result<()> {
    let conn = zbus::Connection::session().await?;
    let proxy = IpcProxy::new(&conn).await?;
    match cmd {
        IpcCommand::TogglePopup(name) => proxy.toggle_popup(&name).await.map_err(Into::into),
        IpcCommand::ShowPopup(name) => proxy.show_popup(&name).await.map_err(Into::into),
        IpcCommand::DismissPopup => proxy.dismiss_popup().await.map_err(Into::into),
        IpcCommand::ToggleSidebar(route) => proxy.toggle_sidebar(&route).await.map_err(Into::into),
        IpcCommand::CloseSidebar => proxy.close_sidebar().await.map_err(Into::into),
        IpcCommand::ToggleDnd => proxy.toggle_dnd().await.map_err(Into::into),
    }
}

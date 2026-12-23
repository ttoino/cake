//! Power actions via `org.freedesktop.login1.Manager` over the session bus.

use anyhow::{Result, anyhow};
use zbus::{Connection, proxy};

/// A system power action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    PowerOff,
    Reboot,
    Suspend,
    Hibernate,
    Halt,
    Lock,
}

impl PowerAction {
    pub fn label(self) -> &'static str {
        match self {
            PowerAction::PowerOff => "Power off",
            PowerAction::Reboot => "Restart",
            PowerAction::Suspend => "Suspend",
            PowerAction::Hibernate => "Hibernate",
            PowerAction::Halt => "Halt",
            PowerAction::Lock => "Lock",
        }
    }

    /// D-Bus method name on `org.freedesktop.login1.Manager`.
    fn method(self) -> &'static str {
        match self {
            PowerAction::PowerOff => "PowerOff",
            PowerAction::Reboot => "Reboot",
            PowerAction::Suspend => "Suspend",
            PowerAction::Hibernate => "Hibernate",
            PowerAction::Halt => "Halt",
            PowerAction::Lock => "Lock",
        }
    }
}

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Login1 {
    fn power_off(&self, interactive: bool) -> zbus::Result<()>;
    fn reboot(&self, interactive: bool) -> zbus::Result<()>;
    fn suspend(&self, interactive: bool) -> zbus::Result<()>;
    fn hibernate(&self, interactive: bool) -> zbus::Result<()>;
    fn halt(&self, interactive: bool) -> zbus::Result<()>;
}

/// Ask systemd-logind to perform `action`. Must be called from a tokio
/// runtime (zbus async). The `interactive` flag enables polkit prompting.
pub async fn request(action: PowerAction) -> Result<()> {
    let conn = Connection::system().await?;
    let manager = Login1Proxy::new(&conn)
        .await
        .map_err(|e| anyhow!("login1 proxy: {e}"))?;
    let res = match action {
        PowerAction::PowerOff => manager.power_off(true).await,
        PowerAction::Reboot => manager.reboot(true).await,
        PowerAction::Suspend => manager.suspend(true).await,
        PowerAction::Hibernate => manager.hibernate(true).await,
        PowerAction::Halt => manager.halt(true).await,
        PowerAction::Lock => return Err(anyhow!("lock action must be handled by the caller")),
    };
    res.map_err(|e| anyhow!("{} failed: {e}", action.method()))
}

/// Cloneable action handle for power menu requests.
#[derive(Clone)]
pub struct PowerHandle {
    handle: tokio::runtime::Handle,
}

impl PowerHandle {
    pub fn new(handle: tokio::runtime::Handle) -> Self {
        Self { handle }
    }

    /// Spawn a power action (or session lock) without blocking the UI.
    pub fn request(&self, action: PowerAction) {
        let handle = self.handle.clone();
        handle.spawn(async move {
            if action == PowerAction::Lock {
                if let Err(e) = tokio::process::Command::new("loginctl")
                    .args(["lock-session"])
                    .output()
                    .await
                {
                    tracing::error!("lock session failed: {e}");
                }
                return;
            }
            if let Err(e) = request(action).await {
                tracing::error!("power action {action:?} failed: {e}");
            }
        });
    }
}

//! Notification daemon: own the `org.freedesktop.Notifications` well-known
//! name on the session bus and forward `Notify` calls to the UI as a stream.
//!
//! Only one process may own the name at a time; the bar must be the user's
//! notification daemon. We intentionally implement a tiny subset of the spec
//! (close `GetServerInformation`, `GetCapabilities`, `Notify`) good enough to
//! pass simple desktop notifications through.

use anyhow::Result;
use futures::Stream;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_stream::wrappers::UnboundedReceiverStream;
use zbus::{connection::Builder, fdo, interface};

/// A notification the UI should show as a toast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
}

struct Notify {
    next_id: std::sync::atomic::AtomicU32,
    out: UnboundedSender<Notification>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl Notify {
    fn get_capabilities(&self) -> fdo::Result<Vec<String>> {
        Ok(vec!["body".to_string(), "icon-static".to_string()])
    }

    fn get_server_information(&self) -> fdo::Result<(String, String, String, String)> {
        Ok((
            "cake".into(),
            "cake".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        _replaces_id: u32,
        _app_icon: &str,
        summary: &str,
        body: &str,
        _actions: Vec<String>,
        _hints: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        _expire_timeout: i32,
    ) -> fdo::Result<u32> {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .max(1);
        let _ = self.out.send(Notification {
            id,
            app_name: app_name.to_string(),
            summary: summary.to_string(),
            body: body.to_string(),
        });
        Ok(id)
    }

    fn close_notification(&self, _id: u32) -> fdo::Result<()> {
        Ok(())
    }
}

/// Start the notification daemon and return a stream of incoming
/// notifications.
pub fn stream() -> impl Stream<Item = Notification> {
    let (tx, rx) = unbounded_channel();
    tokio::spawn(async move {
        if let Err(e) = run_server(tx).await {
            tracing::error!("notification daemon crashed: {e}");
        }
    });
    UnboundedReceiverStream::new(rx)
}

async fn run_server(out: UnboundedSender<Notification>) -> Result<()> {
    let notify = Notify {
        next_id: std::sync::atomic::AtomicU32::new(1),
        out,
    };
    let _conn = Builder::session()?
        .name("org.freedesktop.Notifications")?
        .serve_at("/org/freedesktop/Notifications", notify)?
        .build()
        .await?;
    std::future::pending::<()>().await;
    Ok(())
}

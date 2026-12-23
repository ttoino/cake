//! Bluetooth state via the BlueZ D-Bus API.
//!
//! Talks to `org.bluez` over the system D-Bus bus, monitors adapters and
//! devices, and exposes actions for power, discovery, pairing, and connection.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, RwLock, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use tracing;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};
use zbus::{Connection, Result as ZbusResult};

/// A single Bluetooth device as seen by BlueZ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BluetoothDevice {
    pub path: String,
    pub address: String,
    pub name: String,
    pub icon: Option<String>,
    pub connected: bool,
    pub paired: bool,
    pub trusted: bool,
    pub blocked: bool,
    pub rssi: Option<i16>,
    pub battery_percentage: Option<u8>,
}

/// Current Bluetooth adapter + device state streamed to the UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BluetoothState {
    pub available: bool,
    pub enabled: bool,
    pub discovering: bool,
    pub adapter_name: Option<String>,
    pub paired_devices: Vec<BluetoothDevice>,
    pub nearby_devices: Vec<BluetoothDevice>,
}

impl BluetoothState {
    /// Connected devices, useful for the bar icon.
    pub fn connected_devices(&self) -> Vec<&BluetoothDevice> {
        self.paired_devices.iter().filter(|d| d.connected).collect()
    }
}

/// A request emitted by the BlueZ pairing agent when user interaction is
/// required. The UI must respond through the supplied one-shot channel.
#[derive(Debug)]
pub enum AgentRequest {
    RequestPinCode {
        device_path: String,
        device_name: String,
        response: tokio::sync::oneshot::Sender<ZbusResult<String>>,
    },
    DisplayPinCode {
        device_path: String,
        device_name: String,
        pincode: String,
    },
    RequestPasskey {
        device_path: String,
        device_name: String,
        response: tokio::sync::oneshot::Sender<ZbusResult<u32>>,
    },
    DisplayPasskey {
        device_path: String,
        device_name: String,
        passkey: String,
        entered: u16,
    },
    RequestConfirmation {
        device_path: String,
        device_name: String,
        passkey: u32,
        response: tokio::sync::oneshot::Sender<ZbusResult<()>>,
    },
    RequestAuthorization {
        device_path: String,
        device_name: String,
        response: tokio::sync::oneshot::Sender<ZbusResult<()>>,
    },
    Cancel,
}

// ---------------------------------------------------------------------------
// zbus proxies
// ---------------------------------------------------------------------------

#[zbus::proxy(
    interface = "org.freedesktop.DBus.ObjectManager",
    default_service = "org.bluez",
    default_path = "/"
)]
trait ObjectManager {
    fn get_managed_objects(
        &self,
    ) -> ZbusResult<HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>>;

    #[zbus(signal)]
    fn interfaces_added(
        &self,
        object_path: OwnedObjectPath,
        interfaces: HashMap<String, HashMap<String, OwnedValue>>,
    ) -> ZbusResult<()>;

    #[zbus(signal)]
    fn interfaces_removed(
        &self,
        object_path: OwnedObjectPath,
        interfaces: Vec<String>,
    ) -> ZbusResult<()>;
}

#[zbus::proxy(
    interface = "org.bluez.Adapter1",
    default_service = "org.bluez",
    assume_defaults = false
)]
trait Adapter1 {
    fn start_discovery(&self) -> ZbusResult<()>;
    fn stop_discovery(&self) -> ZbusResult<()>;
    fn remove_device(&self, device: ObjectPath<'_>) -> ZbusResult<()>;

    #[zbus(property, name = "Address")]
    fn address(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Name")]
    fn name(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Alias")]
    fn alias(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Powered")]
    fn powered(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "Powered")]
    fn set_powered(&self, powered: bool) -> ZbusResult<()>;

    #[zbus(property, name = "Discovering")]
    fn discovering(&self) -> ZbusResult<bool>;
}

#[zbus::proxy(
    interface = "org.bluez.Device1",
    default_service = "org.bluez",
    assume_defaults = false
)]
trait Device1 {
    fn connect(&self) -> ZbusResult<()>;
    fn disconnect(&self) -> ZbusResult<()>;
    fn pair(&self) -> ZbusResult<()>;

    #[zbus(property, name = "Address")]
    fn address(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Name")]
    fn name(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Alias")]
    fn alias(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Icon")]
    fn icon(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Connected")]
    fn connected(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "Paired")]
    fn paired(&self) -> ZbusResult<bool>;
}

#[zbus::proxy(
    interface = "org.bluez.AgentManager1",
    default_service = "org.bluez",
    default_path = "/org/bluez"
)]
trait AgentManager1 {
    fn register_agent(&self, agent: ObjectPath<'_>, capability: &str) -> ZbusResult<()>;
    fn request_default_agent(&self, agent: ObjectPath<'_>) -> ZbusResult<()>;
    fn unregister_agent(&self, agent: ObjectPath<'_>) -> ZbusResult<()>;
}

// ---------------------------------------------------------------------------
// Pairing agent
// ---------------------------------------------------------------------------

const AGENT_PATH: &str = "/pt/toino/cake/BluetoothAgent";
const AGENT_CAPABILITY: &str = "KeyboardDisplay";

struct Agent {
    inner: Arc<Inner>,
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    #[zbus(name = "RequestPinCode")]
    async fn request_pin_code(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let req = AgentRequest::RequestPinCode {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            response: tx,
        };
        self.send(req)?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("pin code request cancelled".into()))?
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "DisplayPinCode")]
    async fn display_pin_code(
        &self,
        device: ObjectPath<'_>,
        pincode: String,
    ) -> zbus::fdo::Result<()> {
        self.send(AgentRequest::DisplayPinCode {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            pincode,
        })
    }

    #[zbus(name = "RequestPasskey")]
    async fn request_passkey(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<u32> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let req = AgentRequest::RequestPasskey {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            response: tx,
        };
        self.send(req)?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("passkey request cancelled".into()))?
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "DisplayPasskey")]
    async fn display_passkey(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        entered: u16,
    ) -> zbus::fdo::Result<()> {
        self.send(AgentRequest::DisplayPasskey {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            passkey: format!("{:06}", passkey),
            entered,
        })
    }

    #[zbus(name = "RequestConfirmation")]
    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
    ) -> zbus::fdo::Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let req = AgentRequest::RequestConfirmation {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            passkey,
            response: tx,
        };
        self.send(req)?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("confirmation request cancelled".into()))?
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "RequestAuthorization")]
    async fn request_authorization(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<()> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let req = AgentRequest::RequestAuthorization {
            device_path: device.to_string(),
            device_name: self.device_name(&device).await,
            response: tx,
        };
        self.send(req)?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("authorization request cancelled".into()))?
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "AuthorizeService")]
    async fn authorize_service(
        &self,
        _device: ObjectPath<'_>,
        _uuid: String,
    ) -> zbus::fdo::Result<()> {
        Ok(())
    }

    #[zbus(name = "Cancel")]
    async fn cancel(&self) -> zbus::fdo::Result<()> {
        let _ = self
            .inner
            .agent_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|tx| tx.send(AgentRequest::Cancel));
        Ok(())
    }

    #[zbus(name = "Release")]
    async fn release(&self) -> zbus::fdo::Result<()> {
        Ok(())
    }
}

impl Agent {
    fn send(&self, req: AgentRequest) -> zbus::fdo::Result<()> {
        let tx = self
            .inner
            .agent_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match tx {
            Some(tx) => tx.send(req).map_err(|e| {
                zbus::fdo::Error::Failed(format!("failed to forward agent request: {e}"))
            }),
            None => Err(zbus::fdo::Error::Failed("no agent request handler".into())),
        }
    }

    async fn device_name(&self, device: &ObjectPath<'_>) -> String {
        let state = self.inner.state.read().await;
        state
            .paired_devices
            .iter()
            .chain(state.nearby_devices.iter())
            .find(|d| d.path == device.to_string())
            .map(|d| d.name.clone())
            .unwrap_or_else(|| device.to_string())
    }
}

// ---------------------------------------------------------------------------
// Service internals
// ---------------------------------------------------------------------------

struct Inner {
    handle: tokio::runtime::Handle,
    adapter: RwLock<Option<String>>,
    state: RwLock<BluetoothState>,
    state_tx: mpsc::Sender<BluetoothState>,
    agent_tx: Mutex<Option<mpsc::UnboundedSender<AgentRequest>>>,
    notify: Arc<Notify>,
}

/// Handle for issuing Bluetooth actions from the UI.
#[derive(Clone)]
pub struct BluetoothHandle {
    inner: Arc<Inner>,
}

impl BluetoothHandle {
    pub fn set_enabled(&self, enabled: bool) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            if let Some(adapter) = inner.adapter.read().await.clone() {
                match adapter_proxy(&adapter).await {
                    Ok(proxy) => {
                        if let Err(e) = proxy.set_powered(enabled).await {
                            tracing::error!("failed to set bluetooth powered: {e}");
                        }
                    }
                    Err(e) => tracing::error!("failed to build adapter proxy: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn start_discovery(&self) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            if let Some(adapter) = inner.adapter.read().await.clone() {
                match adapter_proxy(&adapter).await {
                    Ok(proxy) => {
                        if let Err(e) = proxy.start_discovery().await {
                            tracing::error!("failed to start bluetooth discovery: {e}");
                        }
                    }
                    Err(e) => tracing::error!("failed to build adapter proxy: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn stop_discovery(&self) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            if let Some(adapter) = inner.adapter.read().await.clone() {
                match adapter_proxy(&adapter).await {
                    Ok(proxy) => {
                        if let Err(e) = proxy.stop_discovery().await {
                            tracing::error!("failed to stop bluetooth discovery: {e}");
                        }
                    }
                    Err(e) => tracing::error!("failed to build adapter proxy: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn connect(&self, path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            match device_proxy(&path).await {
                Ok(proxy) => {
                    if let Err(e) = proxy.connect().await {
                        tracing::error!("failed to connect bluetooth device: {e}");
                    }
                }
                Err(e) => tracing::error!("failed to build device proxy: {e}"),
            }
            inner.notify.notify_one();
        });
    }

    pub fn disconnect(&self, path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            match device_proxy(&path).await {
                Ok(proxy) => {
                    if let Err(e) = proxy.disconnect().await {
                        tracing::error!("failed to disconnect bluetooth device: {e}");
                    }
                }
                Err(e) => tracing::error!("failed to build device proxy: {e}"),
            }
            inner.notify.notify_one();
        });
    }

    pub fn pair(&self, path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            match device_proxy(&path).await {
                Ok(proxy) => {
                    if let Err(e) = proxy.pair().await {
                        tracing::error!("failed to pair bluetooth device: {e}");
                    }
                }
                Err(e) => tracing::error!("failed to build device proxy: {e}"),
            }
            inner.notify.notify_one();
        });
    }

    pub fn forget(&self, path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            let adapter_opt = inner.adapter.read().await.clone();
            if let Some(adapter) = adapter_opt {
                match adapter_proxy(&adapter).await {
                    Ok(proxy) => match OwnedObjectPath::try_from(path.as_str()) {
                        Ok(obj) => {
                            if let Err(e) = proxy.remove_device(obj.as_ref()).await {
                                tracing::error!("failed to remove bluetooth device: {e}");
                            }
                        }
                        Err(e) => tracing::error!("invalid device path: {e}"),
                    },
                    Err(e) => tracing::error!("failed to build adapter proxy: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }
}

/// Start the Bluetooth monitor and return the state stream + action handle.
pub fn start(
    handle: tokio::runtime::Handle,
    agent_tx: mpsc::UnboundedSender<AgentRequest>,
) -> (ReceiverStream<BluetoothState>, BluetoothHandle) {
    let (state_tx, state_rx) = mpsc::channel::<BluetoothState>(16);
    let inner = Arc::new(Inner {
        handle: handle.clone(),
        adapter: RwLock::new(None),
        state: RwLock::new(BluetoothState::default()),
        state_tx,
        agent_tx: Mutex::new(Some(agent_tx)),
        notify: Arc::new(Notify::new()),
    });

    let inner_task = inner.clone();
    handle.spawn(async move {
        run(inner_task).await;
    });

    (ReceiverStream::new(state_rx), BluetoothHandle { inner })
}

async fn run(inner: Arc<Inner>) {
    let conn = match Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("failed to connect to system D-Bus for bluetooth: {e}");
            return;
        }
    };

    let agent = Agent {
        inner: inner.clone(),
    };
    if let Err(e) = conn.object_server().at(AGENT_PATH, agent).await {
        tracing::error!("failed to expose bluetooth agent object: {e}");
    }
    match AgentManager1Proxy::new(&conn).await {
        Ok(mgr) => {
            let path = ObjectPath::from_static_str(AGENT_PATH).unwrap();
            if let Err(e) = mgr.register_agent(path.clone(), AGENT_CAPABILITY).await {
                tracing::warn!("failed to register bluetooth agent: {e}");
            } else if let Err(e) = mgr.request_default_agent(path).await {
                tracing::warn!("failed to request default bluetooth agent: {e}");
            }
        }
        Err(e) => tracing::error!("failed to create AgentManager proxy: {e}"),
    }

    loop {
        if let Err(e) = update(&conn, &inner).await {
            tracing::error!("bluetooth state update failed: {e}");
        }

        tokio::select! {
            _ = inner.notify.notified() => {}
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
        }
    }
}

async fn update(conn: &Connection, inner: &Inner) -> ZbusResult<()> {
    let om = ObjectManagerProxy::new(conn).await?;
    let managed = om.get_managed_objects().await?;

    let mut adapter_path: Option<String> = None;
    let mut adapter_props: Option<HashMap<String, OwnedValue>> = None;
    let mut devices: Vec<BluetoothDevice> = Vec::new();

    for (path, interfaces) in managed {
        if let Some(props) = interfaces.get("org.bluez.Adapter1") {
            adapter_path = Some(path.to_string());
            adapter_props = Some(props.clone());
        }

        if let Some(props) = interfaces.get("org.bluez.Device1") {
            let battery = interfaces.get("org.bluez.Battery1");
            devices.push(parse_device(&path, props, battery));
        }
    }

    let available = adapter_path.is_some();
    let enabled = adapter_props
        .as_ref()
        .map(|p| prop_bool(p, "Powered"))
        .unwrap_or(false);
    let discovering = adapter_props
        .as_ref()
        .map(|p| prop_bool(p, "Discovering"))
        .unwrap_or(false);
    let adapter_name = adapter_props
        .as_ref()
        .map(|p| {
            let name = prop_string(p, "Name");
            if name.is_empty() {
                prop_string(p, "Alias")
            } else {
                name
            }
        })
        .filter(|s| !s.is_empty());

    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let paired_devices: Vec<_> = devices.iter().filter(|d| d.paired).cloned().collect();
    let mut nearby_devices: Vec<_> = devices.iter().filter(|d| !d.paired).cloned().collect();
    nearby_devices.sort_by(|a, b| {
        b.rssi
            .unwrap_or(i16::MIN)
            .cmp(&a.rssi.unwrap_or(i16::MIN))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let state = BluetoothState {
        available,
        enabled,
        discovering,
        adapter_name,
        paired_devices,
        nearby_devices,
    };

    if let Some(path) = &adapter_path {
        *inner.adapter.write().await = Some(path.clone());
    }
    *inner.state.write().await = state.clone();

    // If the channel is closed, the app has gone away; keep monitoring.
    let _ = inner.state_tx.send(state).await;

    Ok(())
}

fn parse_device(
    path: &OwnedObjectPath,
    props: &HashMap<String, OwnedValue>,
    battery: Option<&HashMap<String, OwnedValue>>,
) -> BluetoothDevice {
    let address = prop_string(props, "Address");
    let name = {
        let n = prop_string(props, "Name");
        if n.is_empty() {
            let a = prop_string(props, "Alias");
            if a.is_empty() { address.clone() } else { a }
        } else {
            n
        }
    };

    BluetoothDevice {
        path: path.to_string(),
        address,
        name,
        icon: prop_opt_string(props, "Icon"),
        connected: prop_bool(props, "Connected"),
        paired: prop_bool(props, "Paired"),
        trusted: prop_bool(props, "Trusted"),
        blocked: prop_bool(props, "Blocked"),
        rssi: prop_i16(props, "RSSI"),
        battery_percentage: battery.and_then(|p| prop_u8(p, "Percentage")),
    }
}

async fn adapter_proxy(path: &str) -> ZbusResult<Adapter1Proxy<'static>> {
    let conn = Connection::system().await?;
    let obj = OwnedObjectPath::try_from(path).map_err(|e| zbus::Error::Failure(e.to_string()))?;
    Adapter1Proxy::builder(&conn)
        .destination("org.bluez")?
        .path(obj)?
        .build()
        .await
}

async fn device_proxy(path: &str) -> ZbusResult<Device1Proxy<'static>> {
    let conn = Connection::system().await?;
    let obj = OwnedObjectPath::try_from(path).map_err(|e| zbus::Error::Failure(e.to_string()))?;
    Device1Proxy::builder(&conn)
        .destination("org.bluez")?
        .path(obj)?
        .build()
        .await
}

fn prop_bool(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn prop_string(props: &HashMap<String, OwnedValue>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<String>().ok())
        .unwrap_or_default()
}

fn prop_opt_string(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<String>().ok())
        .filter(|s| !s.is_empty())
}

fn prop_i16(props: &HashMap<String, OwnedValue>, key: &str) -> Option<i16> {
    props.get(key).and_then(|v| v.downcast_ref::<i16>().ok())
}

fn prop_u8(props: &HashMap<String, OwnedValue>, key: &str) -> Option<u8> {
    props.get(key).and_then(|v| v.downcast_ref::<u8>().ok())
}

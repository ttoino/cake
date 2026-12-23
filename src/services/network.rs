//! Network state via the NetworkManager D-Bus API.
//!
//! Monitors wired, Wi-Fi and VPN connections and exposes actions for toggling
//! them, connecting to Wi-Fi networks, and handling Wi-Fi passwords through a
//! NetworkManager secret agent.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{Notify, RwLock, mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;
use tracing;
use zbus::fdo;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Result as ZbusResult};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

mod nm {
    pub const _SERVICE: &str = "org.freedesktop.NetworkManager";
    pub const _PATH: &str = "/org/freedesktop/NetworkManager";
    pub const _SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
    pub const _AGENT_MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
    pub const AGENT_PATH: &str = "/pt/toino/cake/NetworkSecretAgent";
}

mod device_type {
    pub const ETHERNET: u32 = 1;
    pub const WIFI: u32 = 2;
}

mod device_state {
    pub const ACTIVATED: u32 = 100;
}

mod ap_flags {
    pub const PRIVACY: u32 = 0x1;
}

fn root_path() -> ObjectPath<'static> {
    ObjectPath::from_static_str("/").expect("root object path is valid")
}

// ---------------------------------------------------------------------------
// Public state
// ---------------------------------------------------------------------------

/// A single active connection as shown on the bar.
#[derive(Clone, Debug, PartialEq)]
pub enum ActiveConnection {
    Wifi { ssid: String, strength: u8 },
    Wired { name: String },
    Vpn { name: String },
}

/// A saved wired connection profile.
#[derive(Clone, Debug, PartialEq)]
pub struct WiredConnection {
    pub path: String,
    pub name: String,
    pub device_path: String,
    pub connected: bool,
    pub active_connection_path: String,
}

/// The kind of VPN-like connection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VpnKind {
    Vpn,
    Wireguard,
}

/// A saved VPN connection profile.
#[derive(Clone, Debug, PartialEq)]
pub struct VpnConnection {
    pub path: String,
    pub name: String,
    pub connected: bool,
    pub active_connection_path: String,
    pub kind: VpnKind,
}

/// A nearby Wi-Fi access point.
#[derive(Clone, Debug, PartialEq)]
pub struct WifiNetwork {
    pub ap_path: String,
    pub ssid: String,
    pub strength: u8,
    pub connected: bool,
    pub known: bool,
    pub secured: bool,
    pub device_path: String,
    pub connection_path: Option<String>,
    pub active_connection_path: Option<String>,
}

/// Current network state streamed to the UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkState {
    pub available: bool,
    pub networking_enabled: bool,
    pub wireless_enabled: bool,
    pub active: Vec<ActiveConnection>,
    pub wired: Vec<WiredConnection>,
    pub wifi: Vec<WifiNetwork>,
    pub vpn: Vec<VpnConnection>,
}

/// A request from the NetworkManager secret agent for user input.
#[derive(Debug)]
pub enum SecretRequest {
    WifiPassword {
        ssid: String,
        response: oneshot::Sender<SecretResponse>,
    },
}

/// User response to a secret request.
#[derive(Debug)]
pub enum SecretResponse {
    Password(String),
    Cancel,
}

// ---------------------------------------------------------------------------
// zbus proxies
// ---------------------------------------------------------------------------

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager"
)]
trait NetworkManager {
    #[zbus(property, name = "NetworkingEnabled")]
    fn networking_enabled(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "WirelessEnabled")]
    fn wireless_enabled(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "WirelessEnabled")]
    fn set_wireless_enabled(&self, enabled: bool) -> ZbusResult<()>;

    #[zbus(property, name = "ActiveConnections")]
    fn active_connections(&self) -> ZbusResult<Vec<OwnedObjectPath>>;

    fn get_devices(&self) -> ZbusResult<Vec<OwnedObjectPath>>;

    fn activate_connection(
        &self,
        connection: ObjectPath<'_>,
        device: ObjectPath<'_>,
        specific_object: ObjectPath<'_>,
    ) -> ZbusResult<OwnedObjectPath>;

    fn add_and_activate_connection(
        &self,
        connection: HashMap<String, HashMap<String, Value<'_>>>,
        device: ObjectPath<'_>,
        specific_object: ObjectPath<'_>,
    ) -> ZbusResult<(OwnedObjectPath, OwnedObjectPath)>;

    fn deactivate_connection(&self, active_connection: ObjectPath<'_>) -> ZbusResult<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Device",
    default_service = "org.freedesktop.NetworkManager",
    assume_defaults = false
)]
trait Device {
    #[zbus(property, name = "DeviceType")]
    fn device_type(&self) -> ZbusResult<u32>;

    #[zbus(property, name = "State")]
    fn state(&self) -> ZbusResult<u32>;

    #[zbus(property, name = "Interface")]
    fn interface(&self) -> ZbusResult<String>;

    #[zbus(property, name = "ActiveConnection")]
    fn active_connection(&self) -> ZbusResult<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Device.Wireless",
    default_service = "org.freedesktop.NetworkManager",
    assume_defaults = false
)]
trait Wireless {
    fn request_scan(&self, options: HashMap<String, HashMap<String, Value<'_>>>) -> ZbusResult<()>;

    #[zbus(property, name = "AccessPoints")]
    fn access_points(&self) -> ZbusResult<Vec<OwnedObjectPath>>;

    #[zbus(property, name = "ActiveAccessPoint")]
    fn active_access_point(&self) -> ZbusResult<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.AccessPoint",
    default_service = "org.freedesktop.NetworkManager",
    assume_defaults = false
)]
trait AccessPoint {
    #[zbus(property, name = "Ssid")]
    fn ssid(&self) -> ZbusResult<Vec<u8>>;

    #[zbus(property, name = "Strength")]
    fn strength(&self) -> ZbusResult<u8>;

    #[zbus(property, name = "Flags")]
    fn flags(&self) -> ZbusResult<u32>;

    #[zbus(property, name = "WpaFlags")]
    fn wpa_flags(&self) -> ZbusResult<u32>;

    #[zbus(property, name = "RsnFlags")]
    fn rsn_flags(&self) -> ZbusResult<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Settings",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager/Settings"
)]
trait Settings {
    fn list_connections(&self) -> ZbusResult<Vec<OwnedObjectPath>>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Settings.Connection",
    default_service = "org.freedesktop.NetworkManager",
    assume_defaults = false
)]
trait ConnectionSettings {
    fn get_settings(&self) -> ZbusResult<HashMap<String, HashMap<String, OwnedValue>>>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Connection.Active",
    default_service = "org.freedesktop.NetworkManager",
    assume_defaults = false
)]
trait ActiveConnection {
    #[zbus(property, name = "Connection")]
    fn connection(&self) -> ZbusResult<OwnedObjectPath>;

    #[zbus(property, name = "Vpn")]
    fn vpn(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "Devices")]
    fn devices(&self) -> ZbusResult<Vec<OwnedObjectPath>>;

    #[zbus(property, name = "State")]
    fn state(&self) -> ZbusResult<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.AgentManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager/AgentManager"
)]
trait AgentManager {
    fn register(&self, name: &str) -> ZbusResult<()>;
    fn unregister(&self, name: &str) -> ZbusResult<()>;
}

// ---------------------------------------------------------------------------
// Secret agent
// ---------------------------------------------------------------------------

struct SecretAgent {
    tx: mpsc::UnboundedSender<SecretRequest>,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl SecretAgent {
    async fn get_secrets(
        &self,
        connection: ObjectPath<'_>,
        setting_name: String,
        _hints: Vec<String>,
        _flags: u32,
    ) -> fdo::Result<HashMap<String, HashMap<String, Value<'_>>>> {
        let ssid = ssid_from_connection_path(&connection)
            .await
            .unwrap_or_default();
        let (tx, rx) = oneshot::channel();
        if self
            .tx
            .send(SecretRequest::WifiPassword { ssid, response: tx })
            .is_err()
        {
            return Err(fdo::Error::Failed("secret request channel closed".into()));
        }

        match rx.await {
            Ok(SecretResponse::Password(password)) => {
                let mut inner = HashMap::new();
                inner.insert("psk".to_string(), Value::from(password));
                let mut secrets = HashMap::new();
                secrets.insert(setting_name, inner);
                Ok(secrets)
            }
            Ok(SecretResponse::Cancel) | Err(_) => Err(fdo::Error::Failed("cancelled".into())),
        }
    }

    async fn cancel_get_secrets(&self, _connection: ObjectPath<'_>, _setting_name: String) {}

    async fn save_secrets(
        &self,
        _connection: ObjectPath<'_>,
        _settings: HashMap<String, HashMap<String, Value<'_>>>,
    ) {
    }

    async fn delete_secrets(
        &self,
        _connection: ObjectPath<'_>,
        _settings: HashMap<String, HashMap<String, Value<'_>>>,
    ) {
    }
}

fn value_to_string(value: &OwnedValue) -> Option<String> {
    value.downcast_ref::<String>().ok()
}

fn value_to_bytes(value: &OwnedValue) -> Option<Vec<u8>> {
    let array = value.downcast_ref::<zbus::zvariant::Array>().ok()?;
    Some(
        array
            .iter()
            .filter_map(|v| v.downcast_ref::<u8>().ok())
            .collect(),
    )
}

async fn ssid_from_connection_path(path: &ObjectPath<'_>) -> Option<String> {
    let conn = Connection::system().await.ok()?;
    let proxy = ConnectionSettingsProxy::new(&conn, path.clone())
        .await
        .ok()?;
    let settings = proxy.get_settings().await.ok()?;
    let ssid = value_to_bytes(settings.get("802-11-wireless")?.get("ssid")?)?;
    String::from_utf8(ssid).ok()
}

// ---------------------------------------------------------------------------
// Handle
// ---------------------------------------------------------------------------

struct Inner {
    handle: tokio::runtime::Handle,
    nm: RwLock<Option<NetworkManagerProxy<'static>>>,
    state: RwLock<NetworkState>,
    state_tx: mpsc::Sender<NetworkState>,
    notify: Arc<Notify>,
}

/// Handle for issuing network commands from the UI.
#[derive(Clone)]
pub struct NetworkHandle {
    inner: Arc<Inner>,
}

impl NetworkHandle {
    pub fn set_wireless_enabled(&self, enabled: bool) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            if let Some(proxy) = inner.nm.read().await.clone()
                && let Err(e) = proxy.set_wireless_enabled(enabled).await
            {
                tracing::error!("failed to set wireless enabled: {e}");
            }
            inner.notify.notify_one();
        });
    }

    pub fn toggle_wired(&self, path: String, device_path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            let state = inner.state.read().await.clone();
            if let Some(conn) = state.wired.iter().find(|c| c.path == path && c.connected) {
                if let Err(e) = deactivate(&inner, conn.active_connection_path.clone()).await {
                    tracing::error!("failed to disconnect wired connection: {e}");
                }
            } else if let Some(proxy) = inner.nm.read().await.clone() {
                let conn = ObjectPath::try_from(path.as_str());
                let dev = ObjectPath::try_from(device_path.as_str());
                match (conn, dev) {
                    (Ok(conn), Ok(dev)) => {
                        if let Err(e) = proxy.activate_connection(conn, dev, root_path()).await {
                            tracing::error!("failed to activate wired connection: {e}");
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => tracing::error!("invalid object path: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn toggle_vpn(&self, path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            let state = inner.state.read().await.clone();
            if let Some(conn) = state.vpn.iter().find(|c| c.path == path && c.connected) {
                if let Err(e) = deactivate(&inner, conn.active_connection_path.clone()).await {
                    tracing::error!("failed to disconnect vpn: {e}");
                }
            } else if let Some(proxy) = inner.nm.read().await.clone() {
                let conn = match ObjectPath::try_from(path.as_str()) {
                    Ok(p) => p,
                    Err(e) => {
                        tracing::error!("invalid connection path: {e}");
                        return;
                    }
                };
                let dev = ObjectPath::from_static_str("/").unwrap();
                if let Err(e) = proxy.activate_connection(conn, dev.clone(), dev).await {
                    tracing::error!("failed to activate vpn: {e}");
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn connect_wifi(
        &self,
        ap_path: String,
        device_path: String,
        connection_path: Option<String>,
    ) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            let Some(proxy) = inner.nm.read().await.clone() else {
                return;
            };

            let dev = match ObjectPath::try_from(device_path.as_str()) {
                Ok(p) => p,
                Err(e) => {
                    tracing::error!("invalid device path: {e}");
                    return;
                }
            };

            if let Some(path) = connection_path {
                let conn = match ObjectPath::try_from(path.as_str()) {
                    Ok(p) => p,
                    Err(e) => {
                        tracing::error!("invalid connection path: {e}");
                        return;
                    }
                };
                if let Err(e) = proxy
                    .activate_connection(conn, dev, ObjectPath::from_static_str("/").unwrap())
                    .await
                {
                    tracing::error!("failed to activate wifi connection: {e}");
                }
                inner.notify.notify_one();
                return;
            }

            let (ssid, secured) = match ap_details(&inner, &ap_path).await {
                Some(s) => s,
                None => {
                    tracing::warn!("could not read AP details for {ap_path}");
                    return;
                }
            };

            if !secured {
                // Open network: add and activate without a secret agent.
                let settings = open_wifi_settings(&ssid);
                if let Err(e) = proxy
                    .add_and_activate_connection(settings, dev, root_path())
                    .await
                {
                    tracing::error!("failed to connect to open wifi: {e}");
                }
                inner.notify.notify_one();
                return;
            }

            // Secured network: NM will call our secret agent for the password.
            let settings = secured_wifi_settings(&ssid);
            if let Err(e) = proxy
                .add_and_activate_connection(settings, dev, root_path())
                .await
            {
                tracing::error!("failed to add/activate wifi connection: {e}");
            }
            inner.notify.notify_one();
        });
    }

    pub fn disconnect(&self, active_path: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            if let Some(proxy) = inner.nm.read().await.clone() {
                match ObjectPath::try_from(active_path.as_str()) {
                    Ok(p) => {
                        if let Err(e) = proxy.deactivate_connection(p).await {
                            tracing::error!("failed to deactivate connection: {e}");
                        }
                    }
                    Err(e) => tracing::error!("invalid active connection path: {e}"),
                }
            }
            inner.notify.notify_one();
        });
    }

    pub fn scan_wifi(&self, device_path: String) {
        self.inner.handle.spawn(async move {
            let conn = match Connection::system().await {
                Ok(c) => c,
                Err(e) => {
                    tracing::error!("failed to connect to system bus for scan: {e}");
                    return;
                }
            };
            let dev = match ObjectPath::try_from(device_path.as_str()) {
                Ok(p) => p,
                Err(e) => {
                    tracing::error!("invalid device path for scan: {e}");
                    return;
                }
            };
            match WirelessProxy::new(&conn, dev).await {
                Ok(proxy) => {
                    if let Err(e) = proxy.request_scan(HashMap::new()).await {
                        tracing::warn!("failed to request wifi scan: {e}");
                    }
                }
                Err(e) => tracing::error!("failed to create wireless proxy for scan: {e}"),
            }
        });
    }
}

async fn deactivate(inner: &Arc<Inner>, active_path: String) -> ZbusResult<()> {
    if active_path.is_empty() {
        return Ok(());
    }
    let Some(proxy) = inner.nm.read().await.clone() else {
        return Ok(());
    };
    let path = ObjectPath::try_from(active_path.as_str())
        .map_err(|e| zbus::Error::Failure(format!("invalid active connection path: {e}")))?;
    proxy.deactivate_connection(path).await
}

// ---------------------------------------------------------------------------
// Start / run loop
// ---------------------------------------------------------------------------

/// Start the network monitor and return the state stream + action handle.
pub fn start(
    handle: tokio::runtime::Handle,
    secret_tx: mpsc::UnboundedSender<SecretRequest>,
) -> (ReceiverStream<NetworkState>, NetworkHandle) {
    let (state_tx, state_rx) = mpsc::channel::<NetworkState>(16);
    let inner = Arc::new(Inner {
        handle: handle.clone(),
        nm: RwLock::new(None),
        state: RwLock::new(NetworkState::default()),
        state_tx,
        notify: Arc::new(Notify::new()),
    });

    let inner_task = inner.clone();
    handle.spawn(async move {
        run(inner_task, secret_tx).await;
    });

    (ReceiverStream::new(state_rx), NetworkHandle { inner })
}

async fn run(inner: Arc<Inner>, secret_tx: mpsc::UnboundedSender<SecretRequest>) {
    let conn = match Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("failed to connect to system D-Bus for network: {e}");
            return;
        }
    };

    let agent = SecretAgent { tx: secret_tx };
    if let Err(e) = conn.object_server().at(nm::AGENT_PATH, agent).await {
        tracing::error!("failed to expose network secret agent: {e}");
    }
    match AgentManagerProxy::new(&conn).await {
        Ok(mgr) => {
            if let Err(e) = mgr.register(nm::AGENT_PATH).await {
                tracing::warn!("failed to register network secret agent: {e}");
            }
        }
        Err(e) => tracing::error!("failed to create AgentManager proxy: {e}"),
    }

    let nm_proxy = match NetworkManagerProxy::new(&conn).await {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("failed to create NetworkManager proxy: {e}");
            return;
        }
    };
    *inner.nm.write().await = Some(nm_proxy);

    loop {
        if let Err(e) = update(&conn, &inner).await {
            tracing::error!("network state update failed: {e}");
        }

        tokio::select! {
            _ = inner.notify.notified() => {}
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
        }
    }
}

async fn update(conn: &Connection, inner: &Inner) -> ZbusResult<()> {
    let Some(nm_proxy) = inner.nm.read().await.clone() else {
        tracing::warn!("network monitor: NetworkManager proxy not initialized yet");
        return Ok(());
    };

    let networking_enabled = nm_proxy.networking_enabled().await.unwrap_or(false);
    let wireless_enabled = nm_proxy.wireless_enabled().await.unwrap_or(false);
    let active_paths = nm_proxy.active_connections().await.unwrap_or_default();

    // Active connection details keyed by connection profile path.
    let mut active_by_conn: HashMap<String, ActiveInfo> = HashMap::new();
    let mut active_by_ap: HashMap<String, ActiveInfo> = HashMap::new();
    for path in active_paths {
        let proxy = ActiveConnectionProxy::new(conn, path.clone()).await?;
        let conn_path = proxy.connection().await?;
        let vpn = proxy.vpn().await.unwrap_or(false);
        let devices = proxy.devices().await.unwrap_or_default();
        let state = proxy.state().await.unwrap_or(0);
        let info = ActiveInfo {
            active_path: path.to_string(),
            vpn,
            state,
        };
        active_by_conn.insert(conn_path.to_string(), info.clone());
        for dev in &devices {
            active_by_ap.insert(dev.to_string(), info.clone());
        }
    }

    // Read saved connection profiles.
    let profiles = read_profiles(conn).await.unwrap_or_default();

    // Per-device state.
    let device_paths = nm_proxy.get_devices().await.unwrap_or_default();
    let mut active = Vec::new();
    let mut wired = Vec::new();
    let mut wifi = Vec::new();

    for dev_path in device_paths {
        let device = match DeviceProxy::new(conn, dev_path.clone()).await {
            Ok(p) => p,
            Err(_) => continue,
        };
        let dev_type = device.device_type().await.unwrap_or(0);
        let dev_path_str = dev_path.to_string();

        if dev_type == device_type::ETHERNET {
            let active_conn = active_by_ap.get(&dev_path_str);
            for profile in profiles.ethernet.iter() {
                if profile.device_path.is_empty() || profile.device_path == dev_path_str {
                    let mut conn = WiredConnection {
                        path: profile.path.clone(),
                        name: profile.name.clone(),
                        device_path: dev_path_str.clone(),
                        connected: false,
                        active_connection_path: String::new(),
                    };
                    if let Some(info) = active_conn
                        .or_else(|| active_by_conn.get(&profile.path))
                        .filter(|i| i.state == device_state::ACTIVATED)
                    {
                        conn.connected = true;
                        conn.active_connection_path = info.active_path.clone();
                        active.push(ActiveConnection::Wired {
                            name: conn.name.clone(),
                        });
                    }
                    wired.push(conn);
                }
            }
        } else if dev_type == device_type::WIFI {
            let wireless = match WirelessProxy::new(conn, dev_path.clone()).await {
                Ok(p) => p,
                Err(_) => continue,
            };
            let active_ap_path = wireless.active_access_point().await.unwrap_or_default();
            let ap_paths = wireless.access_points().await.unwrap_or_default();

            // Map SSID -> saved connection profile path for this device.
            let mut known_by_ssid: HashMap<String, String> = HashMap::new();
            for profile in profiles.wireless.iter() {
                if profile.device_path == dev_path_str {
                    known_by_ssid.insert(profile.ssid.clone(), profile.path.clone());
                }
            }

            // Deduplicate APs by SSID, keeping the strongest.
            let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();
            for ap_path in ap_paths {
                let ap = match AccessPointProxy::new(conn, ap_path.clone()).await {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                let ssid_bytes = ap.ssid().await.unwrap_or_default();
                let ssid = String::from_utf8_lossy(&ssid_bytes).to_string();
                if ssid.is_empty() {
                    continue;
                }
                let strength = ap.strength().await.unwrap_or(0);
                let flags = ap.flags().await.unwrap_or(0);
                let wpa = ap.wpa_flags().await.unwrap_or(0);
                let rsn = ap.rsn_flags().await.unwrap_or(0);
                let secured = (flags & ap_flags::PRIVACY) != 0 || wpa != 0 || rsn != 0;
                let connected = ap_path == active_ap_path;

                let network = WifiNetwork {
                    ap_path: ap_path.to_string(),
                    ssid: ssid.clone(),
                    strength,
                    connected,
                    known: known_by_ssid.contains_key(&ssid),
                    secured,
                    device_path: dev_path_str.clone(),
                    connection_path: known_by_ssid.get(&ssid).cloned(),
                    active_connection_path: None,
                };
                by_ssid
                    .entry(ssid)
                    .and_modify(|n| {
                        if strength > n.strength {
                            *n = network.clone();
                        }
                    })
                    .or_insert(network);
            }

            // Mark the active AP and attach its active connection path.
            let mut wifi_list: Vec<WifiNetwork> = by_ssid.into_values().collect();
            for network in &mut wifi_list {
                if network.connected {
                    if let Some(info) = active_by_ap.get(&dev_path_str) {
                        network.active_connection_path = Some(info.active_path.clone());
                    }
                    active.push(ActiveConnection::Wifi {
                        ssid: network.ssid.clone(),
                        strength: network.strength,
                    });
                }
            }

            wifi_list.sort_by(|a, b| {
                b.connected
                    .cmp(&a.connected)
                    .then_with(|| b.strength.cmp(&a.strength))
                    .then_with(|| a.ssid.cmp(&b.ssid))
            });
            wifi.extend(wifi_list);
        }
    }

    // VPN / WireGuard profiles.
    let mut vpn = Vec::new();
    for profile in profiles.vpn {
        let kind = match profile.kind {
            ProfileKind::Wireguard => VpnKind::Wireguard,
            _ => VpnKind::Vpn,
        };
        let mut conn = VpnConnection {
            path: profile.path.clone(),
            name: profile.name,
            connected: false,
            active_connection_path: String::new(),
            kind,
        };
        let active_info = active_by_conn.get(&profile.path);
        let is_active = match kind {
            VpnKind::Vpn => active_info
                .map(|i| i.vpn && i.state == device_state::ACTIVATED)
                .unwrap_or(false),
            VpnKind::Wireguard => active_info
                .map(|i| i.state == device_state::ACTIVATED)
                .unwrap_or(false),
        };
        if is_active && let Some(info) = active_info {
            conn.connected = true;
            conn.active_connection_path = info.active_path.clone();
            active.push(ActiveConnection::Vpn {
                name: conn.name.clone(),
            });
        }
        vpn.push(conn);
    }

    let state = NetworkState {
        available: true,
        networking_enabled,
        wireless_enabled,
        active,
        wired,
        wifi,
        vpn,
    };

    *inner.state.write().await = state.clone();
    if inner.state_tx.send(state).await.is_err() {
        // Receiver dropped; nothing more to do.
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Profile {
    path: String,
    name: String,
    kind: ProfileKind,
    device_path: String,
    ssid: String,
}

#[derive(Clone, Debug)]
enum ProfileKind {
    Ethernet,
    Wireless,
    Vpn,
    Wireguard,
}

#[derive(Clone, Debug, Default)]
struct Profiles {
    ethernet: Vec<Profile>,
    wireless: Vec<Profile>,
    vpn: Vec<Profile>,
}

async fn read_profiles(conn: &Connection) -> ZbusResult<Profiles> {
    let settings = SettingsProxy::new(conn).await?;
    let paths = settings.list_connections().await?;

    let mut profiles = Profiles::default();
    for path in paths {
        let proxy = ConnectionSettingsProxy::new(conn, path.clone()).await?;
        let settings = match proxy.get_settings().await {
            Ok(s) => s,
            Err(_) => continue,
        };
        let connection = match settings.get("connection") {
            Some(c) => c,
            None => continue,
        };
        let name = connection
            .get("id")
            .and_then(value_to_string)
            .unwrap_or_default();
        let kind = connection
            .get("type")
            .and_then(value_to_string)
            .unwrap_or_default();
        let device_path = connection
            .get("interface-name")
            .and_then(value_to_string)
            .unwrap_or_default();

        let profile = Profile {
            path: path.to_string(),
            name,
            kind: match kind.as_str() {
                "802-3-ethernet" => ProfileKind::Ethernet,
                "802-11-wireless" => ProfileKind::Wireless,
                "vpn" => ProfileKind::Vpn,
                "wireguard" => ProfileKind::Wireguard,
                _ => continue,
            },
            device_path,
            ssid: settings
                .get("802-11-wireless")
                .and_then(|s| s.get("ssid"))
                .and_then(value_to_bytes)
                .map(|b| String::from_utf8_lossy(&b).to_string())
                .unwrap_or_default(),
        };
        match profile.kind {
            ProfileKind::Ethernet => profiles.ethernet.push(profile),
            ProfileKind::Wireless => profiles.wireless.push(profile),
            ProfileKind::Vpn | ProfileKind::Wireguard => profiles.vpn.push(profile),
        }
    }
    Ok(profiles)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ActiveInfo {
    active_path: String,
    vpn: bool,
    state: u32,
}

async fn ap_details(inner: &Arc<Inner>, ap_path: &str) -> Option<(String, bool)> {
    let state = inner.state.read().await;
    state
        .wifi
        .iter()
        .find(|n| n.ap_path == ap_path)
        .map(|n| (n.ssid.clone(), n.secured))
}

fn open_wifi_settings(ssid: &str) -> HashMap<String, HashMap<String, Value<'static>>> {
    let mut settings: HashMap<String, HashMap<String, Value<'static>>> = HashMap::new();

    let mut connection = HashMap::new();
    connection.insert("id".to_string(), Value::from(ssid.to_string()));
    connection.insert(
        "type".to_string(),
        Value::from("802-11-wireless".to_string()),
    );
    connection.insert("uuid".to_string(), Value::from(new_uuid()));
    settings.insert("connection".to_string(), connection);

    let mut wireless = HashMap::new();
    wireless.insert("ssid".to_string(), Value::from(ssid.as_bytes().to_vec()));
    wireless.insert(
        "mode".to_string(),
        Value::from("infrastructure".to_string()),
    );
    settings.insert("802-11-wireless".to_string(), wireless);

    settings
}

fn secured_wifi_settings(ssid: &str) -> HashMap<String, HashMap<String, Value<'static>>> {
    let mut settings = open_wifi_settings(ssid);

    let mut security = HashMap::new();
    security.insert("key-mgmt".to_string(), Value::from("wpa-psk".to_string()));
    settings.insert("802-11-wireless-security".to_string(), security);

    settings
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

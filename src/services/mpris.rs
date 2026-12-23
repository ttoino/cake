//! MPRIS2 media player state and control.
//!
//! Discovers players on the session bus (`org.mpris.MediaPlayer2.*`), tracks
//! their metadata/playback status/position, and exposes transport controls.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use tokio::sync::{RwLock, mpsc};
use tokio::task::AbortHandle;
use tokio_stream::wrappers::ReceiverStream;
use tracing;
use zbus::fdo::DBusProxy;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};
use zbus::{Connection, Result as ZbusResult};

// ---------------------------------------------------------------------------
// Public state
// ---------------------------------------------------------------------------

/// Current MPRIS state streamed to the UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MprisState {
    pub players: Vec<PlayerState>,
    pub active_bus: Option<String>,
}

/// A single discovered media player.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerState {
    pub bus_name: String,
    pub identity: String,
    pub playing: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_go_next: bool,
    pub can_go_previous: bool,
    pub can_seek: bool,
    pub track: Option<TrackInfo>,
    pub position_us: i64,
}

/// Information about the currently playing track.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackInfo {
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub art_url: Option<String>,
    pub length_us: i64,
    pub track_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Playback status
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlaybackStatus {
    fn parse(s: &str) -> Self {
        match s {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

// ---------------------------------------------------------------------------
// zbus proxies
// ---------------------------------------------------------------------------

#[zbus::proxy(interface = "org.mpris.MediaPlayer2.Player", assume_defaults = false)]
trait Player {
    #[zbus(property, name = "PlaybackStatus")]
    fn playback_status(&self) -> ZbusResult<String>;

    #[zbus(property, name = "Metadata")]
    fn metadata(&self) -> ZbusResult<HashMap<String, OwnedValue>>;

    #[zbus(property, name = "Position")]
    fn position(&self) -> ZbusResult<i64>;

    #[zbus(property, name = "CanGoNext")]
    fn can_go_next(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "CanGoPrevious")]
    fn can_go_previous(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "CanPlay")]
    fn can_play(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "CanPause")]
    fn can_pause(&self) -> ZbusResult<bool>;

    #[zbus(property, name = "CanSeek")]
    fn can_seek(&self) -> ZbusResult<bool>;

    fn next(&self) -> ZbusResult<()>;
    fn previous(&self) -> ZbusResult<()>;
    fn play_pause(&self) -> ZbusResult<()>;
    fn play(&self) -> ZbusResult<()>;
    fn pause(&self) -> ZbusResult<()>;
    fn seek(&self, offset: i64) -> ZbusResult<()>;
    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) -> ZbusResult<()>;

    #[zbus(signal, name = "Seeked")]
    fn seeked(&self, position: i64) -> ZbusResult<()>;
}

#[zbus::proxy(interface = "org.mpris.MediaPlayer2", assume_defaults = false)]
trait MediaPlayer2 {
    #[zbus(property, name = "Identity")]
    fn identity(&self) -> ZbusResult<String>;
}

// ---------------------------------------------------------------------------
// Handle
// ---------------------------------------------------------------------------

/// Handle for issuing MPRIS commands.
#[derive(Clone)]
pub struct MprisHandle {
    inner: Arc<Inner>,
}

impl MprisHandle {
    pub fn set_active_player(&self, bus_name: String) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            inner.set_active(Some(bus_name)).await;
        });
    }

    pub fn play_pause(&self, bus_name: String) {
        self.inner.handle.spawn(async move {
            let Ok(conn) = Connection::session().await else {
                return;
            };
            let Ok(player) = player_proxy(&conn, &bus_name).await else {
                return;
            };
            let _ = player.play_pause().await;
        });
    }

    pub fn next(&self, bus_name: String) {
        self.inner.handle.spawn(async move {
            let Ok(conn) = Connection::session().await else {
                return;
            };
            let Ok(player) = player_proxy(&conn, &bus_name).await else {
                return;
            };
            let _ = player.next().await;
        });
    }

    pub fn previous(&self, bus_name: String) {
        self.inner.handle.spawn(async move {
            let Ok(conn) = Connection::session().await else {
                return;
            };
            let Ok(player) = player_proxy(&conn, &bus_name).await else {
                return;
            };
            let _ = player.previous().await;
        });
    }

    /// Seek to an absolute position (microseconds) on the current track.
    pub fn seek(&self, bus_name: String, position: i64) {
        let inner = self.inner.clone();
        self.inner.handle.spawn(async move {
            let track_id = inner
                .players
                .read()
                .await
                .get(&bus_name)
                .and_then(|p| p.track.as_ref())
                .and_then(|t| t.track_id.clone());

            let Some(track_id) = track_id else {
                return;
            };

            let Ok(conn) = Connection::session().await else {
                return;
            };
            let Ok(player) = player_proxy(&conn, &bus_name).await else {
                return;
            };
            let Ok(path) = ObjectPath::try_from(track_id.as_str()) else {
                return;
            };
            let _ = player.set_position(path, position).await;
        });
    }
}

async fn player_proxy<'a>(conn: &'a Connection, bus_name: &'a str) -> ZbusResult<PlayerProxy<'a>> {
    PlayerProxy::builder(conn)
        .destination(bus_name)?
        .path("/org/mpris/MediaPlayer2")?
        .build()
        .await
}

// ---------------------------------------------------------------------------
// Inner state
// ---------------------------------------------------------------------------

struct Inner {
    handle: tokio::runtime::Handle,
    players: RwLock<HashMap<String, PlayerState>>,
    active: RwLock<Option<String>>,
    state_tx: mpsc::Sender<MprisState>,
    last_state: RwLock<MprisState>,
    tasks: RwLock<HashMap<String, AbortHandle>>,
}

impl Inner {
    async fn set_active(&self, bus: Option<String>) {
        *self.active.write().await = bus;
        self.send_state().await;
    }

    async fn update_player(&self, state: PlayerState) {
        self.players
            .write()
            .await
            .insert(state.bus_name.clone(), state);
        self.send_state().await;
    }

    async fn remove_player(&self, bus: &str) {
        if let Some(handle) = self.tasks.write().await.remove(bus) {
            handle.abort();
        }
        self.players.write().await.remove(bus);
        let mut active = self.active.write().await;
        if active.as_deref() == Some(bus) {
            *active = None;
        }
        drop(active);
        self.send_state().await;
    }

    async fn send_state(&self) {
        let players_map = self.players.read().await.clone();
        let active = self.active.read().await.clone();

        let active = active.or_else(|| choose_active(&players_map));

        let mut players: Vec<PlayerState> = players_map.into_values().collect();
        players.sort_by(|a, b| a.identity.cmp(&b.identity));

        let state = MprisState {
            players,
            active_bus: active,
        };

        if state == *self.last_state.read().await {
            return;
        }
        *self.last_state.write().await = state.clone();
        let _ = self.state_tx.send(state).await;
    }
}

fn choose_active(players: &HashMap<String, PlayerState>) -> Option<String> {
    let mut list: Vec<_> = players.values().collect();
    list.sort_by(|a, b| a.identity.cmp(&b.identity));
    list.iter()
        .find(|p| p.playing)
        .or_else(|| list.first())
        .map(|p| p.bus_name.clone())
}

// ---------------------------------------------------------------------------
// Startup / discovery
// ---------------------------------------------------------------------------

/// Start monitoring MPRIS players.
///
/// Returns a stream of state updates and a handle for issuing actions.
pub fn start(handle: tokio::runtime::Handle) -> (ReceiverStream<MprisState>, MprisHandle) {
    let (state_tx, state_rx) = mpsc::channel::<MprisState>(16);
    let inner = Arc::new(Inner {
        handle: handle.clone(),
        players: RwLock::new(HashMap::new()),
        active: RwLock::new(None),
        state_tx,
        last_state: RwLock::new(MprisState::default()),
        tasks: RwLock::new(HashMap::new()),
    });

    let inner_run = inner.clone();
    handle.spawn(async move {
        if let Err(e) = run(inner_run).await {
            tracing::error!("mpris service failed: {e}");
        }
    });

    (ReceiverStream::new(state_rx), MprisHandle { inner })
}

async fn run(inner: Arc<Inner>) -> ZbusResult<()> {
    let conn = match Connection::session().await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("mpris: failed to connect to session bus: {e}");
            return Ok(());
        }
    };

    discover_and_watch(&conn, &inner).await
}

async fn discover_and_watch(conn: &Connection, inner: &Arc<Inner>) -> ZbusResult<()> {
    let dbus = DBusProxy::new(conn).await?;

    let names = dbus.list_names().await?;
    for name in names {
        let name = name.to_string();
        if name.starts_with("org.mpris.MediaPlayer2.") {
            spawn_player_task(conn, &name, inner).await;
        }
    }

    let mut stream = dbus.receive_name_owner_changed().await?;
    while let Some(signal) = stream.next().await {
        let args = signal.args()?;
        let name = args.name().to_string();
        if !name.starts_with("org.mpris.MediaPlayer2.") {
            continue;
        }
        if args.new_owner().is_some() {
            spawn_player_task(conn, &name, inner).await;
        } else {
            inner.remove_player(&name).await;
        }
    }

    Ok(())
}

async fn spawn_player_task(conn: &Connection, bus_name: &str, inner: &Arc<Inner>) {
    let conn = conn.clone();
    let bus = bus_name.to_string();
    let inner_task = inner.clone();

    let handle = inner.handle.spawn(async move {
        let result = player_loop(&conn, &bus, &inner_task).await;
        if let Err(ref e) = result {
            tracing::debug!("mpris player {bus} exited: {e}");
        }
        inner_task.remove_player(&bus).await;
    });

    inner
        .tasks
        .write()
        .await
        .insert(bus_name.to_string(), handle.abort_handle());
}

// ---------------------------------------------------------------------------
// Per-player loop
// ---------------------------------------------------------------------------

async fn player_loop(conn: &Connection, bus_name: &str, inner: &Arc<Inner>) -> ZbusResult<()> {
    let player = PlayerProxy::builder(conn)
        .destination(bus_name)?
        .path("/org/mpris/MediaPlayer2")?
        .build()
        .await?;

    let mp2 = MediaPlayer2Proxy::builder(conn)
        .destination(bus_name)?
        .path("/org/mpris/MediaPlayer2")?
        .build()
        .await?;

    let identity = mp2
        .identity()
        .await
        .unwrap_or_else(|_| bus_name.to_string());

    update_from_player(bus_name, &identity, &player, inner).await?;

    let mut seeked = player.receive_seeked().await?;

    loop {
        tokio::select! {
            Some(signal) = seeked.next() => {
                let position = *signal.args()?.position();
                if let Some(mut state) = inner.players.read().await.get(bus_name).cloned() {
                    state.position_us = position;
                    inner.update_player(state).await;
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {
                update_from_player(bus_name, &identity, &player, inner).await?;
            }
        }
    }
}

async fn update_from_player(
    bus_name: &str,
    identity: &str,
    player: &PlayerProxy<'_>,
    inner: &Arc<Inner>,
) -> ZbusResult<()> {
    let status = PlaybackStatus::parse(&player.playback_status().await?);
    let metadata = player.metadata().await.unwrap_or_default();
    let position = player.position().await.unwrap_or(0);
    let track = parse_metadata(metadata);

    let state = PlayerState {
        bus_name: bus_name.to_string(),
        identity: identity.to_string(),
        playing: status == PlaybackStatus::Playing,
        can_play: player.can_play().await.unwrap_or(false),
        can_pause: player.can_pause().await.unwrap_or(false),
        can_go_next: player.can_go_next().await.unwrap_or(false),
        can_go_previous: player.can_go_previous().await.unwrap_or(false),
        can_seek: player.can_seek().await.unwrap_or(false),
        track,
        position_us: position,
    };

    inner.update_player(state).await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Metadata parsing
// ---------------------------------------------------------------------------

fn parse_metadata(map: HashMap<String, OwnedValue>) -> Option<TrackInfo> {
    let title: String = get_str(&map, "xesam:title")?;
    if title.is_empty() {
        return None;
    }

    Some(TrackInfo {
        title,
        artists: get_strs(&map, "xesam:artist"),
        album: get_str(&map, "xesam:album").unwrap_or_default(),
        art_url: get_str(&map, "mpris:artUrl"),
        length_us: get_i64(&map, "mpris:length").unwrap_or(0),
        track_id: get_track_id(&map, "mpris:trackid"),
    })
}

fn get_str(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    map.get(key).and_then(|v| v.clone().try_into().ok())
}

fn get_strs(map: &HashMap<String, OwnedValue>, key: &str) -> Vec<String> {
    match map.get(key) {
        Some(v) => v.clone().try_into().unwrap_or_default(),
        None => Vec::new(),
    }
}

fn get_i64(map: &HashMap<String, OwnedValue>, key: &str) -> Option<i64> {
    map.get(key).and_then(|v| v.clone().try_into().ok())
}

fn get_track_id(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    map.get(key).and_then(|v| {
        TryInto::<OwnedObjectPath>::try_into(v.clone())
            .ok()
            .map(|p| p.to_string())
            .or_else(|| v.clone().try_into().ok())
    })
}

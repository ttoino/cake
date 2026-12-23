//! App-wide reactive state shared across Relm4 components.
//!
//! One [`SharedState`] static per domain. [`StateHub`] pumps all pure service
//! state streams into these statics via [`set`], which only wakes subscribers
//! when the snapshot actually changes.

use std::pin::Pin;

use futures::stream::{self, Stream, StreamExt as _};
use relm4::{ComponentSender, SharedState, Worker};

use crate::services::{
    audio::AudioState, bluetooth::BluetoothState, brightness::BrightnessState,
    calendar::CalendarState, hypr::HyprState, mpris::MprisState, network::NetworkState,
    notify::Notification, system::SystemState,
};

pub static HYPR: SharedState<HyprState> = SharedState::new();
pub static CLOCK: SharedState<String> = SharedState::new();
pub static AUDIO: SharedState<AudioState> = SharedState::new();
pub static MEDIA: SharedState<MprisState> = SharedState::new();
pub static SYSTEM: SharedState<SystemState> = SharedState::new();
pub static BRIGHTNESS: SharedState<BrightnessState> = SharedState::new();
pub static BLUETOOTH: SharedState<BluetoothState> = SharedState::new();
pub static NETWORK: SharedState<NetworkState> = SharedState::new();
pub static CALENDAR: SharedState<CalendarState> = SharedState::new();
pub static NOTIFICATIONS: SharedState<NotificationState> = SharedState::new();

/// Notification history plus app-level DND state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotificationState {
    pub history: Vec<Notification>,
    pub dnd: bool,
}

/// Replace a shared snapshot only when it changed.
pub fn set<T: Default + PartialEq>(state: &SharedState<T>, value: T) {
    let changed = {
        let current = state.read();
        *current != value
    };
    if changed {
        *state.write() = value;
    }
}

pub fn add_notification(notification: Notification) {
    let mut state = NOTIFICATIONS.read().clone();
    state.history.push(notification);
    set(&NOTIFICATIONS, state);
}

pub fn clear_notifications() {
    let mut state = NOTIFICATIONS.read().clone();
    if state.history.is_empty() {
        return;
    }
    state.history.clear();
    set(&NOTIFICATIONS, state);
}

pub fn dismiss_notification(id: u32) {
    let mut state = NOTIFICATIONS.read().clone();
    let before = state.history.len();
    state.history.retain(|notification| notification.id != id);
    if state.history.len() != before {
        set(&NOTIFICATIONS, state);
    }
}

pub fn set_dnd(dnd: bool) {
    let mut state = NOTIFICATIONS.read().clone();
    if state.dnd != dnd {
        state.dnd = dnd;
        set(&NOTIFICATIONS, state);
    }
}

/// One update from a service state stream.
#[derive(Debug)]
pub enum StateUpdate {
    Hypr(HyprState),
    Clock(String),
    Audio(AudioState),
    Media(MprisState),
    System(SystemState),
    Brightness(BrightnessState),
    Bluetooth(BluetoothState),
    Network(NetworkState),
    Calendar(CalendarState),
}

impl StateUpdate {
    fn apply(self) {
        match self {
            StateUpdate::Hypr(value) => set(&HYPR, value),
            StateUpdate::Clock(value) => set(&CLOCK, value),
            StateUpdate::Audio(value) => set(&AUDIO, value),
            StateUpdate::Media(value) => set(&MEDIA, value),
            StateUpdate::System(value) => set(&SYSTEM, value),
            StateUpdate::Brightness(value) => set(&BRIGHTNESS, value),
            StateUpdate::Bluetooth(value) => set(&BLUETOOTH, value),
            StateUpdate::Network(value) => set(&NETWORK, value),
            StateUpdate::Calendar(value) => set(&CALENDAR, value),
        }
    }
}

/// Input streams pumped into shared state by [`StateHub`].
pub struct StateHubInit {
    pub streams: Vec<Pin<Box<dyn Stream<Item = StateUpdate> + Send>>>,
}

/// Background worker that selects over all service state streams and writes
/// the latest snapshots into the shared-state statics.
pub struct StateHub;

impl Worker for StateHub {
    type Init = StateHubInit;
    type Input = ();
    type Output = ();

    fn init(init: Self::Init, sender: ComponentSender<Self>) -> Self {
        let stream = stream::select_all(init.streams);
        sender.command(|_, _| async move {
            let mut stream = stream;
            while let Some(update) = stream.next().await {
                update.apply();
            }
        });
        StateHub
    }

    fn update(&mut self, _: Self::Input, _sender: ComponentSender<Self>) {}
}

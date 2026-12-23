//! Centralized popup + sidebar route state. Tracks which popup or sidebar is
//! currently visible. The bar's main component reads this state and shows/
//! hides the corresponding windows.
//!
//! This mirrors the reference cake's `services/popups.tsx` and
//! `services/sidebar.tsx`.

use std::str::FromStr;

use tokio::sync::watch;

use crate::error::ParseRouteError;

/// Available sidebar routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SidebarRoute {
    Audio,
    Media,
    Bluetooth,
    Network,
    System,
    Brightness,
    Notifications,
    Calendar,
}

impl SidebarRoute {
    pub fn name(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Media => "media",
            Self::Bluetooth => "bluetooth",
            Self::Network => "network",
            Self::System => "system",
            Self::Brightness => "brightness",
            Self::Notifications => "notifications",
            Self::Calendar => "calendar",
        }
    }
}

impl FromStr for SidebarRoute {
    type Err = ParseRouteError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "audio" => Ok(Self::Audio),
            "media" => Ok(Self::Media),
            "bluetooth" => Ok(Self::Bluetooth),
            "network" => Ok(Self::Network),
            "system" => Ok(Self::System),
            "brightness" => Ok(Self::Brightness),
            "notifications" => Ok(Self::Notifications),
            "calendar" => Ok(Self::Calendar),
            _ => Err(ParseRouteError(s.to_string())),
        }
    }
}

/// Available popup names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PopupName {
    Power,
    Run,
    BluetoothPairing,
    WifiPassword,
}

impl PopupName {
    pub fn name(self) -> &'static str {
        match self {
            Self::Power => "power",
            Self::Run => "run",
            Self::BluetoothPairing => "bluetooth-pairing",
            Self::WifiPassword => "wifi-password",
        }
    }
}

impl FromStr for PopupName {
    type Err = ParseRouteError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "power" => Ok(Self::Power),
            "run" => Ok(Self::Run),
            "bluetooth-pairing" => Ok(Self::BluetoothPairing),
            "wifi-password" => Ok(Self::WifiPassword),
            _ => Err(ParseRouteError(s.to_string())),
        }
    }
}

/// The full UI route state: which sidebar route is open (if any) and which
/// popup is open (if any). Only one popup and one sidebar can be open at
/// a time; opening a new popup closes the old one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiRoute {
    pub sidebar: Option<SidebarRoute>,
    pub popup: Option<PopupName>,
    pub dnd: bool,
}

impl UiRoute {
    pub fn popup_visible(&self) -> bool {
        self.popup.is_some()
    }

    pub fn sidebar_visible(&self) -> bool {
        self.sidebar.is_some()
    }
}

/// A shared, cloned-able handle to the UI route state. Uses `tokio::watch`
/// so multiple subscribers (bar, sidebar, scrim, popups) can observe changes.
#[derive(Clone)]
pub struct RouteHandle {
    tx: watch::Sender<UiRoute>,
    rx: watch::Receiver<UiRoute>,
}

impl RouteHandle {
    pub fn new() -> Self {
        let (tx, rx) = watch::channel(UiRoute::default());
        Self { tx, rx }
    }
}

impl Default for RouteHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl RouteHandle {
    pub fn subscribe(&self) -> watch::Receiver<UiRoute> {
        self.rx.clone()
    }

    pub fn dnd(&self) -> bool {
        self.tx.borrow().dnd
    }

    pub fn state(&self) -> UiRoute {
        self.tx.borrow().clone()
    }

    pub fn toggle_popup(&self, name: PopupName) {
        let mut state = self.tx.borrow().clone();
        let new_popup = if state.popup == Some(name) {
            None
        } else {
            Some(name)
        };
        if new_popup != state.popup {
            state.popup = new_popup;
            if state.popup.is_some() {
                state.sidebar = None;
            }
            tracing::debug!(?name, popup = ?state.popup, "RouteHandle::toggle_popup");
            let _ = self.tx.send(state);
        }
    }

    pub fn show_popup(&self, name: PopupName) {
        let mut state = self.tx.borrow().clone();
        if state.popup != Some(name) {
            state.popup = Some(name);
            state.sidebar = None;
            tracing::debug!(?name, "RouteHandle::show_popup");
            let _ = self.tx.send(state);
        }
    }

    pub fn dismiss_popup(&self) {
        let mut state = self.tx.borrow().clone();
        if state.popup.is_some() {
            state.popup = None;
            tracing::debug!("RouteHandle::dismiss_popup");
            let _ = self.tx.send(state);
        }
    }

    pub fn toggle_sidebar(&self, route: SidebarRoute) {
        let mut state = self.tx.borrow().clone();
        let new_sidebar = if state.sidebar == Some(route) {
            None
        } else {
            Some(route)
        };
        if new_sidebar != state.sidebar {
            let old = state.sidebar;
            state.sidebar = new_sidebar;
            if state.sidebar.is_some() {
                state.popup = None;
            }
            tracing::debug!(?route, ?old, new_sidebar = ?state.sidebar, "RouteHandle::toggle_sidebar");
            let _ = self.tx.send(state);
        }
    }

    pub fn close_sidebar(&self) {
        let mut state = self.tx.borrow().clone();
        if state.sidebar.is_some() {
            state.sidebar = None;
            tracing::debug!("RouteHandle::close_sidebar");
            let _ = self.tx.send(state);
        }
    }

    pub fn toggle_dnd(&self) {
        let mut state = self.tx.borrow().clone();
        let new_dnd = !state.dnd;
        if new_dnd != state.dnd {
            state.dnd = new_dnd;
            tracing::debug!(dnd = state.dnd, "RouteHandle::toggle_dnd");
            let _ = self.tx.send(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_replaces_sidebar() {
        let route = RouteHandle::new();
        route.toggle_sidebar(SidebarRoute::Audio);
        route.show_popup(PopupName::Run);

        let state = route.state();
        assert_eq!(state.popup, Some(PopupName::Run));
        assert_eq!(state.sidebar, None);
    }

    #[test]
    fn sidebar_replaces_popup() {
        let route = RouteHandle::new();
        route.show_popup(PopupName::Power);
        route.toggle_sidebar(SidebarRoute::System);

        let state = route.state();
        assert_eq!(state.popup, None);
        assert_eq!(state.sidebar, Some(SidebarRoute::System));
    }

    #[test]
    fn toggling_popup_closed_keeps_sidebar_closed() {
        let route = RouteHandle::new();
        route.toggle_sidebar(SidebarRoute::Network);
        route.toggle_popup(PopupName::Run);
        route.toggle_popup(PopupName::Run);

        let state = route.state();
        assert_eq!(state.popup, None);
        assert_eq!(state.sidebar, None);
    }
}

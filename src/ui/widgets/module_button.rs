//! A right-bar module button: Material/Meterial Symbols icon + tooltip.
//! Clicking it toggles its sidebar route through the injected `RouteHandle`.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::network::ActiveConnection;
use crate::services::popup::{RouteHandle, SidebarRoute};
use crate::services::{
    audio::AudioState, bluetooth::BluetoothState, brightness::BrightnessState, mpris::MprisState,
    network::NetworkState, system::SystemState,
};
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::icon;

/// Variable-font volume icon codepoint from Meterial Symbols.
const VOLUME_CODEPOINT: &str = "\u{FF003}";

/// Initialization parameters for a module button.
pub struct ModuleButtonInit {
    pub route: SidebarRoute,
    pub route_handle: RouteHandle,
}

/// Input of a module button.
#[derive(Debug)]
pub enum ModuleButtonInput {
    Audio(AudioState),
    Media(MprisState),
    System(SystemState),
    Brightness(BrightnessState),
    Bluetooth(BluetoothState),
    Network(NetworkState),
}

/// A single module button.
pub struct ModuleButton {
    route: SidebarRoute,
    route_handle: RouteHandle,
    icon: gtk::Label,
    tooltip_text: String,
    visible: bool,
}

#[relm4::component(pub)]
impl SimpleComponent for ModuleButton {
    type Init = ModuleButtonInit;
    type Input = ModuleButtonInput;
    type Output = ();

    view! {
        root = gtk::Button {
            set_css_classes: &["module"],
            #[watch]
            set_tooltip_text: Some(model.tooltip_text.as_str()),
            #[watch]
            set_visible: model.visible,

            connect_clicked[route = model.route, route_handle = model.route_handle.clone()] => move |_| {
                route_handle.toggle_sidebar(route);
            }
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let initial = match init.route {
            SidebarRoute::Audio => {
                state::AUDIO.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::Audio(state.clone()))
                });
                let snapshot = state::AUDIO.read().clone();
                Some(ModuleButtonInput::Audio(snapshot))
            }
            SidebarRoute::Media => {
                state::MEDIA.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::Media(state.clone()))
                });
                let snapshot = state::MEDIA.read().clone();
                Some(ModuleButtonInput::Media(snapshot))
            }
            SidebarRoute::System => {
                state::SYSTEM.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::System(state.clone()))
                });
                let snapshot = state::SYSTEM.read().clone();
                Some(ModuleButtonInput::System(snapshot))
            }
            SidebarRoute::Brightness => {
                state::BRIGHTNESS.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::Brightness(state.clone()))
                });
                let snapshot = state::BRIGHTNESS.read().clone();
                Some(ModuleButtonInput::Brightness(snapshot))
            }
            SidebarRoute::Bluetooth => {
                state::BLUETOOTH.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::Bluetooth(state.clone()))
                });
                let snapshot = state::BLUETOOTH.read().clone();
                Some(ModuleButtonInput::Bluetooth(snapshot))
            }
            SidebarRoute::Network => {
                state::NETWORK.subscribe_optional(sender.input_sender(), |state| {
                    Some(ModuleButtonInput::Network(state.clone()))
                });
                let snapshot = state::NETWORK.read().clone();
                Some(ModuleButtonInput::Network(snapshot))
            }
            SidebarRoute::Notifications | SidebarRoute::Calendar => None,
        };

        let icon = Self::default_icon_label_for(init.route);
        icon.set_can_target(false);
        root.set_child(Some(&icon));

        let mut model = Self {
            route: init.route,
            route_handle: init.route_handle,
            icon,
            tooltip_text: Self::default_tooltip_for(init.route).to_string(),
            visible: true,
        };
        if let Some(input) = initial {
            model.apply_input(input);
        }

        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        self.apply_input(msg);
    }
}

impl ModuleButton {
    fn apply_input(&mut self, msg: ModuleButtonInput) {
        match msg {
            ModuleButtonInput::Audio(state) if self.route == SidebarRoute::Audio => {
                if let Some(device) = state.sinks.iter().find(|d| d.is_default) {
                    let pgrs = (device.volume * 100.0).round() as i32;
                    self.set_icon(
                        VOLUME_CODEPOINT,
                        &["meterial-icon".to_string(), format!("pgrs-{pgrs}")],
                    );
                    self.tooltip_text = format!(
                        "Audio\n{}\nVolume: {}%{}",
                        device.description,
                        pgrs,
                        if device.muted { " · muted" } else { "" }
                    );
                } else if let Some(device) = state.sinks.first() {
                    // Fallback when no device is marked default yet.
                    let pgrs = (device.volume * 100.0).round() as i32;
                    self.set_icon(
                        VOLUME_CODEPOINT,
                        &["meterial-icon".to_string(), format!("pgrs-{pgrs}")],
                    );
                    self.tooltip_text = format!(
                        "Audio\n{}\nVolume: {}%{}",
                        device.description,
                        pgrs,
                        if device.muted { " · muted" } else { "" }
                    );
                }
            }
            ModuleButtonInput::Audio(_) => {}
            ModuleButtonInput::Media(state) if self.route == SidebarRoute::Media => {
                if let Some(player) = state
                    .active_bus
                    .as_ref()
                    .and_then(|bus| state.players.iter().find(|p| &p.bus_name == bus))
                {
                    if let Some(track) = &player.track {
                        let artist = if track.artists.is_empty() {
                            "Unknown artist".to_string()
                        } else {
                            track.artists.join(", ")
                        };
                        self.tooltip_text = format!("Media\n{}\n{}", track.title, artist);
                    } else {
                        self.tooltip_text = format!("Media\n{}", player.identity);
                    }
                } else {
                    self.tooltip_text = "Media\nNo media players".to_string();
                }
            }
            ModuleButtonInput::Media(_) => {}
            ModuleButtonInput::System(state) if self.route == SidebarRoute::System => {
                if state.battery.present {
                    let percentage = (state.battery.percentage * 100.0).round() as i32;
                    let pgrs = percentage.clamp(0, 100);
                    let icon = if state.battery.charging {
                        icons::BATTERY_CHARGING
                    } else {
                        icons::BATTERY
                    };
                    self.set_icon(icon, &["meterial-icon".to_string(), format!("pgrs-{pgrs}")]);
                    self.tooltip_text = format!(
                        "Battery {}%\n{}",
                        percentage,
                        if state.battery.charging {
                            "Charging"
                        } else {
                            "Discharging"
                        }
                    );
                } else {
                    self.set_icon(icons::CPU, &["icon".to_string()]);
                    self.tooltip_text = String::new();
                }
            }
            ModuleButtonInput::System(_) => {}
            ModuleButtonInput::Brightness(state) if self.route == SidebarRoute::Brightness => {
                if state.available {
                    let percentage = (state.percentage * 100.0).round() as i32;
                    self.set_icon(brightness_icon_for(state.percentage), &["icon".to_string()]);
                    self.tooltip_text = format!("Brightness  {percentage}%");
                } else {
                    self.set_icon(icons::BRIGHTNESS, &["icon".to_string()]);
                    self.tooltip_text = "Brightness".to_string();
                }
            }
            ModuleButtonInput::Brightness(_) => {}
            ModuleButtonInput::Bluetooth(state) if self.route == SidebarRoute::Bluetooth => {
                self.visible = state.available;
                if !state.available {
                    return;
                }
                if !state.enabled {
                    self.set_icon(icons::BLUETOOTH_DISABLED, &["icon".to_string()]);
                    self.tooltip_text = "Bluetooth off".to_string();
                } else {
                    let connected = state.connected_devices();
                    if connected.is_empty() {
                        self.set_icon(icons::BLUETOOTH, &["icon".to_string()]);
                        self.tooltip_text = "Bluetooth".to_string();
                    } else {
                        let icon_label = connected
                            .iter()
                            .map(|d| {
                                icons::device_icon_codepoint(
                                    d.icon.as_deref(),
                                    icons::BLUETOOTH_CONNECTED,
                                )
                            })
                            .collect::<String>();
                        self.set_icon(&icon_label, &["icon".to_string()]);
                        self.tooltip_text = connected
                            .iter()
                            .map(|d| {
                                let mut line = d.name.clone();
                                if let Some(b) = d.battery_percentage {
                                    line.push_str(&format!(" · {b}%"));
                                }
                                line
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                    }
                }
            }
            ModuleButtonInput::Bluetooth(_) => {}
            ModuleButtonInput::Network(state) if self.route == SidebarRoute::Network => {
                self.visible = state.available;
                if !state.available {
                    return;
                }

                if state.active.is_empty() {
                    self.set_icon(icons::NETWORK_OFF, &["icon".to_string()]);
                    self.tooltip_text = "No network".to_string();
                    return;
                }

                let icon_label = state
                    .active
                    .iter()
                    .map(|c| match c {
                        ActiveConnection::Wifi { .. } => icons::NETWORK_WIFI,
                        ActiveConnection::Wired { .. } => icons::WIRED,
                        ActiveConnection::Vpn { .. } => icons::VPN,
                    })
                    .collect::<String>();

                let wifi_strength = state
                    .active
                    .iter()
                    .find_map(|c| match c {
                        ActiveConnection::Wifi { strength, .. } => Some(*strength),
                        _ => None,
                    })
                    .unwrap_or(0);
                let classes = vec![
                    "network-icon".to_string(),
                    icons::wifi_pgrs_class(wifi_strength),
                ];
                self.set_icon(&icon_label, &classes);

                self.tooltip_text = state
                    .active
                    .iter()
                    .map(|c| match c {
                        ActiveConnection::Wifi { ssid, strength } => {
                            format!("{ssid} · {strength}%")
                        }
                        ActiveConnection::Wired { name } => name.clone(),
                        ActiveConnection::Vpn { name } => name.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            ModuleButtonInput::Network(_) => {}
        }
    }

    fn default_icon_label_for(route: SidebarRoute) -> gtk::Label {
        if route == SidebarRoute::Audio {
            icon::default_label(
                VOLUME_CODEPOINT,
                &["meterial-icon".to_string(), "pgrs-0".to_string()],
            )
        } else {
            icon::default_label(Self::default_icon_for(route), &["icon".to_string()])
        }
    }

    fn default_icon_for(route: SidebarRoute) -> &'static str {
        match route {
            SidebarRoute::Audio => icons::AUDIO,
            SidebarRoute::Media => icons::MEDIA,
            SidebarRoute::Bluetooth => icons::BLUETOOTH,
            SidebarRoute::Network => icons::NETWORK,
            SidebarRoute::System => icons::SYSTEM,
            SidebarRoute::Brightness => icons::BRIGHTNESS,
            SidebarRoute::Notifications => icons::NOTIFICATIONS,
            SidebarRoute::Calendar => icons::CALENDAR,
        }
    }

    fn default_tooltip_for(route: SidebarRoute) -> &'static str {
        match route {
            SidebarRoute::Audio => "Audio",
            SidebarRoute::Media => "Media",
            SidebarRoute::Bluetooth => "Bluetooth",
            SidebarRoute::Network => "Network",
            SidebarRoute::System => "System",
            SidebarRoute::Brightness => "Brightness",
            SidebarRoute::Notifications => "Notifications",
            SidebarRoute::Calendar => "Calendar",
        }
    }

    fn set_icon(&self, label: &str, classes: &[String]) {
        self.icon.set_label(label);
        self.icon
            .set_css_classes(&classes.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    }
}

fn brightness_icon_for(percentage: f64) -> &'static str {
    if percentage < 0.33 {
        icons::BRIGHTNESS_LOW
    } else if percentage < 0.67 {
        icons::BRIGHTNESS_MEDIUM
    } else {
        icons::BRIGHTNESS_HIGH
    }
}

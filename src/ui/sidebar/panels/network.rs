//! Network sidebar panel.
//!
//! Shows wired connections, a Wi-Fi master switch + access point list, and VPN
//! profiles. Clicking a connected Wi-Fi network disconnects; clicking another
//! network connects (with a password popup for secured networks).

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::network::{
    NetworkHandle, NetworkState, VpnConnection, VpnKind, WifiNetwork, WiredConnection,
};
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::controls::BoundSwitch;
use crate::ui::widgets::device_row::device_row;
use crate::ui::widgets::list_section::ListSection;

/// Messages the network panel accepts.
#[derive(Debug)]
pub enum NetworkPanelInput {
    Update(NetworkState),
    ScanWifi,
}

/// Network panel state.
pub struct NetworkPanel {
    network: NetworkHandle,
    state: NetworkState,
    wifi_switch: BoundSwitch,
    wired_section: ListSection,
    wifi_section: ListSection,
    vpn_section: ListSection,
}

#[relm4::component(pub)]
impl SimpleComponent for NetworkPanel {
    type Init = NetworkHandle;
    type Input = NetworkPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["network-panel"],

            #[local_ref]
            wired_section_view -> gtk::Box {},

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 8,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 16,

                    gtk::Label {
                        set_css_classes: &["section-header"],
                        set_halign: gtk::Align::Start,
                        set_hexpand: true,
                        set_label: "Wi-Fi",
                    },

                    #[local_ref]
                    wifi_switch_view -> gtk::Switch {
                        set_valign: gtk::Align::Center,
                    }
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,

                    gtk::Button {
                        set_label: "Scan",
                        connect_clicked[sender] => move |_| {
                            sender.input(NetworkPanelInput::ScanWifi);
                        },
                    },
                },

                #[local_ref]
                wifi_section_view -> gtk::Box {},
            },

            #[local_ref]
            vpn_section_view -> gtk::Box {},
        }
    }

    fn init(
        network: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::NETWORK.subscribe_optional(sender.input_sender(), |state| {
            Some(NetworkPanelInput::Update(state.clone()))
        });
        let initial = state::NETWORK.read().clone();

        let switch_handle = network.clone();
        let wifi_switch = BoundSwitch::new(initial.wireless_enabled, move |active| {
            switch_handle.set_wireless_enabled(active);
        });

        let wired_section =
            ListSection::new(Some("Wired"), "No wired connections", &["device-list"]);
        let wifi_section = ListSection::new(None, "No Wi-Fi networks", &["device-list"]);
        let vpn_section =
            ListSection::new(Some("VPN"), "No VPN profiles configured", &["device-list"]);

        let model = NetworkPanel {
            network,
            state: initial,
            wifi_switch,
            wired_section,
            wifi_section,
            vpn_section,
        };
        model.apply_state();
        let wired_section_view = model.wired_section.widget().clone();
        let wifi_switch_view = model.wifi_switch.widget().clone();
        let wifi_section_view = model.wifi_section.widget().clone();
        let vpn_section_view = model.vpn_section.widget().clone();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            NetworkPanelInput::Update(state) => {
                self.state = state;
                self.apply_state();
            }
            NetworkPanelInput::ScanWifi => {
                if let Some(dev) = self.state.wifi.first() {
                    self.network.scan_wifi(dev.device_path.clone());
                }
            }
        }
    }
}

impl NetworkPanel {
    fn apply_state(&self) {
        self.wifi_switch.set_active(self.state.wireless_enabled);

        rebuild_wired_list(&self.wired_section.list(), &self.state.wired, &self.network);
        self.wired_section.set_empty(self.state.wired.is_empty());

        rebuild_wifi_list(&self.wifi_section.list(), &self.state.wifi, &self.network);
        self.wifi_section.set_empty(self.state.wifi.is_empty());

        rebuild_vpn_list(&self.vpn_section.list(), &self.state.vpn, &self.network);
        self.vpn_section.set_empty(self.state.vpn.is_empty());
    }
}

fn rebuild_wired_list(list: &gtk::ListBox, items: &[WiredConnection], network: &NetworkHandle) {
    clear_list(list);

    for item in items {
        let row = device_row(icons::WIRED, &["icon"], &item.name, None);

        let path = item.path.clone();
        let device_path = item.device_path.clone();
        let handle = network.clone();
        let switch = BoundSwitch::new(item.connected, move |_| {
            handle.toggle_wired(path.clone(), device_path.clone());
        });
        row.append(switch.widget());

        list.append(&row);
    }
}

fn rebuild_wifi_list(list: &gtk::ListBox, items: &[WifiNetwork], network: &NetworkHandle) {
    clear_list(list);

    for item in items {
        let status = if item.connected {
            "Connected"
        } else if item.known {
            "Saved"
        } else if item.secured {
            "Secured"
        } else {
            "Open"
        };
        let pgrs = icons::wifi_pgrs_class(item.strength);
        let row = device_row(
            icons::NETWORK_WIFI,
            &["meterial-icon", &pgrs],
            &item.ssid,
            Some(status),
        );

        let click = gtk::GestureClick::new();
        let ap_path = item.ap_path.clone();
        let device_path = item.device_path.clone();
        let connection_path = item.connection_path.clone();
        let active_path = item.active_connection_path.clone();
        let connected = item.connected;
        let handle = network.clone();
        click.connect_pressed(move |_, _, _, _| {
            if connected {
                if let Some(path) = active_path.clone() {
                    handle.disconnect(path);
                }
            } else {
                handle.connect_wifi(
                    ap_path.clone(),
                    device_path.clone(),
                    connection_path.clone(),
                );
            }
        });
        row.add_controller(click);

        list.append(&row);
    }
}

fn rebuild_vpn_list(list: &gtk::ListBox, items: &[VpnConnection], network: &NetworkHandle) {
    clear_list(list);

    for item in items {
        let kind_label = match item.kind {
            VpnKind::Wireguard => "WireGuard",
            VpnKind::Vpn => "VPN",
        };
        let row = device_row(icons::VPN, &["icon"], &item.name, Some(kind_label));

        let path = item.path.clone();
        let handle = network.clone();
        let switch = BoundSwitch::new(item.connected, move |_| {
            handle.toggle_vpn(path.clone());
        });
        row.append(switch.widget());

        list.append(&row);
    }
}

fn clear_list(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

//! Network sidebar panel.
//!
//! Shows wired connections, a Wi-Fi master switch + access point list, and VPN
//! profiles. Clicking a connected Wi-Fi network disconnects; clicking another
//! network connects (with a password popup for secured networks).

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::network::{
    NetworkState, VpnConnection, VpnKind, WifiNetwork, WiredConnection,
};
use crate::theme::icons;

/// Messages the network panel accepts.
#[derive(Debug)]
pub enum NetworkPanelInput {
    Update(NetworkState),
}

/// Messages the network panel emits.
#[derive(Debug)]
pub enum NetworkPanelOutput {
    SetWirelessEnabled(bool),
    ToggleWired {
        path: String,
        device_path: String,
    },
    ToggleVpn {
        path: String,
    },
    ConnectWifi {
        ap_path: String,
        device_path: String,
        connection_path: Option<String>,
    },
    Disconnect(String),
    ScanWifi {
        device_path: String,
    },
}

/// Network panel state.
pub struct NetworkPanel {
    state: NetworkState,
    wifi_switch: gtk::Switch,
    wifi_handler: gtk::glib::SignalHandlerId,
    wired_list: gtk::ListBox,
    wifi_list: gtk::ListBox,
    vpn_list: gtk::ListBox,
}

#[relm4::component(pub)]
impl SimpleComponent for NetworkPanel {
    type Init = ();
    type Input = NetworkPanelInput;
    type Output = NetworkPanelOutput;

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["network-panel"],

            #[local_ref]
            wired_list_ref -> gtk::ListBox {
                set_selection_mode: gtk::SelectionMode::None,
                set_css_classes: &["device-list"],
                set_vexpand: false,
            },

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
                    wifi_switch_ref -> gtk::Switch {
                        set_valign: gtk::Align::Center,
                    }
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,

                    gtk::Button {
                        set_label: "Scan",
                        connect_clicked[sender, state = model.state.clone()] => move |_| {
                            if let Some(dev) = state.wifi.first().map(|n| n.device_path.clone()) {
                                let _ = sender.output(NetworkPanelOutput::ScanWifi { device_path: dev });
                            }
                        },
                    },
                },

                #[local_ref]
                wifi_list_ref -> gtk::ListBox {
                    set_selection_mode: gtk::SelectionMode::None,
                    set_css_classes: &["device-list"],
                    set_vexpand: false,
                }
            },

            #[local_ref]
            vpn_list_ref -> gtk::ListBox {
                set_selection_mode: gtk::SelectionMode::None,
                set_css_classes: &["device-list"],
                set_vexpand: false,
            },
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let wifi_switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let s = sender.clone();
        let wifi_handler = wifi_switch.connect_state_set(move |_, active| {
            let _ = s.output(NetworkPanelOutput::SetWirelessEnabled(active));
            gtk::glib::Propagation::Proceed
        });

        let wired_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["device-list"])
            .build();
        let wifi_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["device-list"])
            .build();
        let vpn_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["device-list"])
            .build();

        let model = NetworkPanel {
            state: NetworkState::default(),
            wifi_switch,
            wifi_handler,
            wired_list,
            wifi_list,
            vpn_list,
        };
        let wired_list_ref = model.wired_list.clone();
        let wifi_switch_ref = model.wifi_switch.clone();
        let wifi_list_ref = model.wifi_list.clone();
        let vpn_list_ref = model.vpn_list.clone();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            NetworkPanelInput::Update(state) => {
                self.state = state;
                self.wifi_switch.block_signal(&self.wifi_handler);
                self.wifi_switch.set_active(self.state.wireless_enabled);
                self.wifi_switch.unblock_signal(&self.wifi_handler);

                rebuild_wired_list(&self.wired_list, &self.state.wired, &sender);
                rebuild_wifi_list(&self.wifi_list, &self.state.wifi, &sender);
                rebuild_vpn_list(&self.vpn_list, &self.state.vpn, &sender);
            }
        }
    }
}

fn rebuild_wired_list(
    list: &gtk::ListBox,
    items: &[WiredConnection],
    sender: &ComponentSender<NetworkPanel>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    if items.is_empty() {
        return;
    }

    let header = gtk::Label::builder()
        .css_classes(["section-header"])
        .halign(gtk::Align::Start)
        .label("Wired")
        .build();
    list.append(&header);

    for item in items {
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["device-row"])
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(8)
            .margin_end(8)
            .build();

        let icon = gtk::Label::builder()
            .css_classes(["icon"])
            .label(icons::WIRED)
            .valign(gtk::Align::Center)
            .build();
        row.append(&icon);

        let name = gtk::Label::builder()
            .css_classes(["device-name"])
            .label(&item.name)
            .halign(gtk::Align::Start)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        row.append(&name);

        let switch = gtk::Switch::builder()
            .active(item.connected)
            .valign(gtk::Align::Center)
            .build();
        let path = item.path.clone();
        let device_path = item.device_path.clone();
        let s = sender.clone();
        switch.connect_state_set(move |_, _active| {
            let _ = s.output(NetworkPanelOutput::ToggleWired {
                path: path.clone(),
                device_path: device_path.clone(),
            });
            gtk::glib::Propagation::Proceed
        });
        row.append(&switch);

        list.append(&row);
    }
}

fn rebuild_wifi_list(
    list: &gtk::ListBox,
    items: &[WifiNetwork],
    sender: &ComponentSender<NetworkPanel>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    if items.is_empty() {
        return;
    }

    for item in items {
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["device-row"])
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(8)
            .margin_end(8)
            .build();

        let icon = gtk::Label::builder()
            .css_classes(["meterial-icon", &icons::wifi_pgrs_class(item.strength)])
            .label(icons::NETWORK_WIFI)
            .valign(gtk::Align::Center)
            .build();
        row.append(&icon);

        let text_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();

        let name = gtk::Label::builder()
            .css_classes(["device-name"])
            .label(&item.ssid)
            .halign(gtk::Align::Start)
            .build();
        text_box.append(&name);

        let status = gtk::Label::builder()
            .css_classes(["device-status", "dim-label"])
            .label(if item.connected {
                "Connected"
            } else if item.known {
                "Saved"
            } else if item.secured {
                "Secured"
            } else {
                "Open"
            })
            .halign(gtk::Align::Start)
            .build();
        text_box.append(&status);
        row.append(&text_box);

        let click = gtk::GestureClick::new();
        let ap_path = item.ap_path.clone();
        let device_path = item.device_path.clone();
        let connection_path = item.connection_path.clone();
        let active_path = item.active_connection_path.clone();
        let connected = item.connected;
        let s = sender.clone();
        click.connect_pressed(move |_, _, _, _| {
            if connected {
                if let Some(path) = active_path.clone() {
                    let _ = s.output(NetworkPanelOutput::Disconnect(path));
                }
            } else {
                let _ = s.output(NetworkPanelOutput::ConnectWifi {
                    ap_path: ap_path.clone(),
                    device_path: device_path.clone(),
                    connection_path: connection_path.clone(),
                });
            }
        });
        row.add_controller(click);

        list.append(&row);
    }
}

fn rebuild_vpn_list(
    list: &gtk::ListBox,
    items: &[VpnConnection],
    sender: &ComponentSender<NetworkPanel>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let header = gtk::Label::builder()
        .css_classes(["section-header"])
        .halign(gtk::Align::Start)
        .label("VPN")
        .build();
    list.append(&header);

    if items.is_empty() {
        let empty = gtk::Label::builder()
            .css_classes(["device-status", "dim-label"])
            .halign(gtk::Align::Start)
            .label("No VPN profiles configured")
            .build();
        list.append(&empty);
        return;
    }

    for item in items {
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["device-row"])
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(8)
            .margin_end(8)
            .build();

        let icon = gtk::Label::builder()
            .css_classes(["icon"])
            .label(icons::VPN)
            .valign(gtk::Align::Center)
            .build();
        row.append(&icon);

        let text_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();

        let name = gtk::Label::builder()
            .css_classes(["device-name"])
            .label(&item.name)
            .halign(gtk::Align::Start)
            .build();
        text_box.append(&name);

        let kind_label = match item.kind {
            VpnKind::Wireguard => "WireGuard",
            VpnKind::Vpn => "VPN",
        };
        let status = gtk::Label::builder()
            .css_classes(["device-status", "dim-label"])
            .label(kind_label)
            .halign(gtk::Align::Start)
            .build();
        text_box.append(&status);
        row.append(&text_box);

        let switch = gtk::Switch::builder()
            .active(item.connected)
            .valign(gtk::Align::Center)
            .build();
        let path = item.path.clone();
        let s = sender.clone();
        switch.connect_state_set(move |_, _active| {
            let _ = s.output(NetworkPanelOutput::ToggleVpn { path: path.clone() });
            gtk::glib::Propagation::Proceed
        });
        row.append(&switch);

        list.append(&row);
    }
}

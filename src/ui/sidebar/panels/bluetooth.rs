//! Bluetooth sidebar panel.
//!
//! Shows a power switch, a list of paired devices, and a discovery page for
//! pairing new devices. Each paired-device row can be clicked to connect/
//! disconnect and right-clicked for a context menu.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::bluetooth::{BluetoothDevice, BluetoothHandle, BluetoothState};
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::controls::BoundSwitch;
use crate::ui::widgets::device_row::device_row;
use crate::ui::widgets::list_section::ListSection;

/// Messages the Bluetooth panel accepts.
#[derive(Debug)]
pub enum BluetoothPanelInput {
    Update(BluetoothState),
    ShowDiscovery,
    ShowMain,
}

/// Bluetooth panel state.
pub struct BluetoothPanel {
    bluetooth: BluetoothHandle,
    state: BluetoothState,
    stack: gtk::Stack,
    power_switch: BoundSwitch,
    paired_section: ListSection,
    nearby_section: ListSection,
    discovering_label: gtk::Label,
}

#[relm4::component(pub)]
impl SimpleComponent for BluetoothPanel {
    type Init = BluetoothHandle;
    type Input = BluetoothPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["bluetooth-panel"],

            #[local_ref]
            stack_view -> gtk::Stack {
                set_vexpand: true,
            },
        }
    }

    fn init(
        bluetooth: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::BLUETOOTH.subscribe_optional(sender.input_sender(), |state| {
            Some(BluetoothPanelInput::Update(state.clone()))
        });
        let initial = state::BLUETOOTH.read().clone();

        let stack = gtk::Stack::builder().vexpand(true).build();
        let stack_view = stack.clone();

        // ---------------- Main page ----------------
        let main_page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();

        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(16)
            .build();
        let title = gtk::Label::builder()
            .label("Bluetooth")
            .css_classes(["section-header"])
            .halign(gtk::Align::Start)
            .hexpand(true)
            .build();
        header.append(&title);

        let power_handle = bluetooth.clone();
        let power_switch = BoundSwitch::new(initial.enabled, move |active| {
            power_handle.set_enabled(active);
        });
        header.append(power_switch.widget());
        main_page.append(&header);

        let paired_section = ListSection::new(None, "No paired devices", &["device-list"]);
        main_page.append(paired_section.widget());

        let pair_button = gtk::Button::builder()
            .label("Pair new device")
            .css_classes(["pill"])
            .halign(gtk::Align::Center)
            .build();
        let s = sender.clone();
        pair_button.connect_clicked(move |_| {
            s.input(BluetoothPanelInput::ShowDiscovery);
        });
        main_page.append(&pair_button);

        // ---------------- Discovery page ----------------
        let discovery_page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();

        let discovery_header = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(16)
            .build();
        let back_button = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .build();
        let s = sender.clone();
        back_button.connect_clicked(move |_| {
            s.input(BluetoothPanelInput::ShowMain);
        });
        discovery_header.append(&back_button);
        let discovery_title = gtk::Label::builder()
            .label("Pair new device")
            .css_classes(["section-header"])
            .halign(gtk::Align::Start)
            .hexpand(true)
            .build();
        discovery_header.append(&discovery_title);
        discovery_page.append(&discovery_header);

        let discovering_label = gtk::Label::builder()
            .label("Scanning…")
            .css_classes(["dim-label"])
            .halign(gtk::Align::Start)
            .build();
        discovery_page.append(&discovering_label);

        let nearby_section = ListSection::new(None, "No nearby devices", &["device-list"]);
        discovery_page.append(nearby_section.widget());

        stack.add_named(&main_page, Some("main"));
        stack.add_named(&discovery_page, Some("discovery"));
        stack.set_visible_child_name("main");

        let mut model = BluetoothPanel {
            bluetooth,
            state: initial,
            stack,
            power_switch,
            paired_section,
            nearby_section,
            discovering_label,
        };
        model.apply_state();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            BluetoothPanelInput::Update(state) => {
                self.state = state;
                self.apply_state();
            }
            BluetoothPanelInput::ShowDiscovery => {
                self.stack.set_visible_child_name("discovery");
                self.bluetooth.start_discovery();
            }
            BluetoothPanelInput::ShowMain => {
                self.stack.set_visible_child_name("main");
                self.bluetooth.stop_discovery();
            }
        }
    }
}

impl BluetoothPanel {
    fn apply_state(&mut self) {
        tracing::debug!(
            "bluetooth panel update: available={} enabled={} paired={} nearby={}",
            self.state.available,
            self.state.enabled,
            self.state.paired_devices.len(),
            self.state.nearby_devices.len()
        );
        self.power_switch.set_active(self.state.enabled);

        self.rebuild_paired_list();
        self.rebuild_nearby_list();

        self.discovering_label.set_visible(self.state.discovering);
        self.discovering_label.set_text(if self.state.discovering {
            "Scanning…"
        } else {
            "Not scanning"
        });
    }

    fn rebuild_paired_list(&self) {
        let list = self.paired_section.list();
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }

        for device in &self.state.paired_devices {
            let row = build_device_row(device, true, &self.bluetooth);
            list.append(&row);
        }
        self.paired_section
            .set_empty(self.state.paired_devices.is_empty());
    }

    fn rebuild_nearby_list(&self) {
        let list = self.nearby_section.list();
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }

        for device in &self.state.nearby_devices {
            let row = build_device_row(device, false, &self.bluetooth);
            list.append(&row);
        }
        self.nearby_section
            .set_empty(self.state.nearby_devices.is_empty());
    }
}

fn build_device_row(
    device: &BluetoothDevice,
    is_paired: bool,
    bluetooth: &BluetoothHandle,
) -> gtk::Box {
    let fallback = if device.connected {
        icons::BLUETOOTH_CONNECTED
    } else {
        icons::BLUETOOTH
    };
    let status = status_text(device);
    let row = device_row(
        icons::device_icon_codepoint(device.icon.as_deref(), fallback),
        &["icon"],
        &device.name,
        Some(&status),
    );

    // Left click toggles connection for paired devices or pairs new ones.
    let left_click = gtk::GestureClick::new();
    let path = device.path.clone();
    let handle = bluetooth.clone();
    let connected = device.connected;
    let paired = is_paired;
    left_click.connect_pressed(move |_, _, _, _| {
        if paired {
            if connected {
                handle.disconnect(path.clone());
            } else {
                handle.connect(path.clone());
            }
        } else {
            handle.pair(path.clone());
        }
    });
    row.add_controller(left_click);

    // Right click context menu.
    let right_click = gtk::GestureClick::new();
    right_click.set_button(gtk::gdk::BUTTON_SECONDARY);
    let path = device.path.clone();
    let connected = device.connected;
    let handle = bluetooth.clone();
    right_click.connect_pressed(move |gesture, _, x, y| {
        let popover = gtk::Popover::new();
        let vbox = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let toggle_label = if connected { "Disconnect" } else { "Connect" };
        let toggle_btn = gtk::Button::builder().label(toggle_label).build();
        let p = path.clone();
        let conn = connected;
        let toggle_handle = handle.clone();
        toggle_btn.connect_clicked(move |_| {
            if conn {
                toggle_handle.disconnect(p.clone());
            } else {
                toggle_handle.connect(p.clone());
            }
        });
        vbox.append(&toggle_btn);

        if paired {
            let forget_btn = gtk::Button::builder()
                .label("Forget")
                .css_classes(["destructive-action"])
                .build();
            let p = path.clone();
            let forget_handle = handle.clone();
            forget_btn.connect_clicked(move |_| {
                forget_handle.forget(p.clone());
            });
            vbox.append(&forget_btn);
        }

        popover.set_child(Some(&vbox));
        if let Some(parent) = gesture.widget() {
            popover.set_parent(&parent);
        }
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        popover.set_pointing_to(Some(&rect));
        popover.popup();
    });
    row.add_controller(right_click);

    row
}

fn status_text(device: &BluetoothDevice) -> String {
    let mut parts = Vec::new();
    if device.connected {
        parts.push("Connected".to_string());
    } else if device.paired {
        parts.push("Paired".to_string());
    }
    if let Some(battery) = device.battery_percentage {
        parts.push(format!("{battery}%"));
    }
    if let Some(rssi) = device.rssi {
        parts.push(format!("signal {rssi} dBm"));
    }
    if parts.is_empty() {
        device.address.clone()
    } else {
        parts.join(" · ")
    }
}

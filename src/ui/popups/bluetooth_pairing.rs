//! Bluetooth pairing dialog popup.
//!
//! Shown by the pairing agent when a device needs a PIN, passkey, or
//! confirmation. The user enters a value or accepts/rejects the request.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::ui::windows;

/// Data needed to render a pairing request.
#[derive(Debug, Clone)]
pub enum AgentRequestData {
    RequestPinCode {
        device: String,
    },
    DisplayPinCode {
        device: String,
        pincode: String,
    },
    RequestPasskey {
        device: String,
    },
    DisplayPasskey {
        device: String,
        passkey: String,
        entered: u16,
    },
    RequestConfirmation {
        device: String,
        passkey: String,
    },
}

/// User response to a pairing request.
#[derive(Debug)]
pub enum AgentResponse {
    PinCode(String),
    Passkey(u32),
    Confirm,
    Cancel,
}

/// Messages the pairing popup accepts.
#[derive(Debug)]
pub enum BluetoothPairingPopupInput {
    Show(AgentRequestData),
    Hide,
}

/// Messages the pairing popup emits.
#[derive(Debug)]
pub enum BluetoothPairingPopupOutput {
    Response(AgentResponse),
    Dismissed,
}

/// Pairing popup state.
pub struct BluetoothPairingPopup {
    visible: bool,
    title_label: gtk::Label,
    desc_label: gtk::Label,
    entry: gtk::Entry,
    action_box: gtk::Box,
}

#[relm4::component(pub)]
impl SimpleComponent for BluetoothPairingPopup {
    type Init = ();
    type Input = BluetoothPairingPopupInput;
    type Output = BluetoothPairingPopupOutput;

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["popup-overlay"],
            #[watch]
            set_visible: model.visible,

            #[local_ref]
            root_box -> gtk::Box {},

            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, _| {
                    if key == gtk::gdk::Key::Escape {
                        let _ = sender.output(BluetoothPairingPopupOutput::Dismissed);
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
                    }
                },
            },
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_popup_overlay(&root);

        let root_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .spacing(16)
            .css_classes(["bluetooth-pairing-popup"])
            .build();

        let title_label = gtk::Label::builder()
            .css_classes(["bluetooth-pairing-title"])
            .halign(gtk::Align::Start)
            .build();
        root_box.append(&title_label);

        let desc_label = gtk::Label::builder()
            .css_classes(["bluetooth-pairing-desc"])
            .halign(gtk::Align::Start)
            .wrap(true)
            .max_width_chars(40)
            .build();
        root_box.append(&desc_label);

        let entry = gtk::Entry::builder()
            .css_classes(["bluetooth-pairing-entry"])
            .hexpand(true)
            .build();
        root_box.append(&entry);

        let action_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .halign(gtk::Align::End)
            .spacing(8)
            .build();
        root_box.append(&action_box);

        let model = BluetoothPairingPopup {
            visible: false,
            title_label,
            desc_label,
            entry,
            action_box,
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            BluetoothPairingPopupInput::Show(data) => {
                self.visible = true;
                self.entry.set_text("");
                self.configure(&data, &sender);
                self.entry.grab_focus();
            }
            BluetoothPairingPopupInput::Hide => {
                self.visible = false;
            }
        }
    }
}

impl BluetoothPairingPopup {
    fn configure(&self, data: &AgentRequestData, sender: &ComponentSender<Self>) {
        // Clear old buttons.
        while let Some(child) = self.action_box.first_child() {
            self.action_box.remove(&child);
        }

        let (title, desc, needs_entry, confirm_label) = match data {
            AgentRequestData::RequestPinCode { device } => (
                "Pairing PIN",
                format!("Enter the PIN code for {device}."),
                true,
                "Confirm",
            ),
            AgentRequestData::DisplayPinCode { device, pincode } => (
                "Pairing PIN",
                format!("PIN code for {device}: {pincode}"),
                false,
                "OK",
            ),
            AgentRequestData::RequestPasskey { device } => (
                "Pairing Passkey",
                format!("Enter the passkey for {device}."),
                true,
                "Confirm",
            ),
            AgentRequestData::DisplayPasskey {
                device,
                passkey,
                entered,
            } => (
                "Pairing Passkey",
                format!("Passkey for {device}: {passkey}\nDigits entered: {entered}"),
                false,
                "OK",
            ),
            AgentRequestData::RequestConfirmation { device, passkey } => (
                "Confirm Pairing",
                format!("Does the passkey on {device} match {passkey}?"),
                false,
                "Confirm",
            ),
        };

        self.title_label.set_text(title);
        self.desc_label.set_text(&desc);
        self.entry.set_visible(needs_entry);

        let is_confirm = matches!(
            data,
            AgentRequestData::RequestPinCode { .. }
                | AgentRequestData::RequestPasskey { .. }
                | AgentRequestData::RequestConfirmation { .. }
        );

        let confirm = gtk::Button::builder()
            .label(confirm_label)
            .css_classes(["suggested-action"])
            .build();
        let data = data.clone();
        let entry = self.entry.clone();
        let s = sender.clone();
        confirm.connect_clicked(move |_| {
            let response = match &data {
                AgentRequestData::RequestPinCode { .. } => {
                    AgentResponse::PinCode(entry.text().to_string())
                }
                AgentRequestData::RequestPasskey { .. } => match entry.text().parse::<u32>() {
                    Ok(n) => AgentResponse::Passkey(n),
                    Err(_) => {
                        // Invalid input; keep dialog open.
                        return;
                    }
                },
                AgentRequestData::RequestConfirmation { .. } => AgentResponse::Confirm,
                _ => {
                    let _ = s.output(BluetoothPairingPopupOutput::Dismissed);
                    return;
                }
            };
            let _ = s.output(BluetoothPairingPopupOutput::Response(response));
            let _ = s.output(BluetoothPairingPopupOutput::Dismissed);
        });
        self.action_box.append(&confirm);

        if is_confirm {
            let cancel = gtk::Button::builder().label("Cancel").build();
            let s = sender.clone();
            cancel.connect_clicked(move |_| {
                let _ = s.output(BluetoothPairingPopupOutput::Response(AgentResponse::Cancel));
                let _ = s.output(BluetoothPairingPopupOutput::Dismissed);
            });
            self.action_box.append(&cancel);
        }
    }
}

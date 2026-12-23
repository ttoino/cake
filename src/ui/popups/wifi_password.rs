//! Wi-Fi password dialog popup.
//!
//! Shown when the NetworkManager secret agent needs a PSK to connect to a
//! secured Wi-Fi network.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::ui::windows;

/// Messages the Wi-Fi password popup accepts.
#[derive(Debug)]
pub enum WifiPasswordPopupInput {
    Show { ssid: String },
    Hide,
}

/// Messages the Wi-Fi password popup emits.
#[derive(Debug)]
pub enum WifiPasswordPopupOutput {
    Password(String),
    Dismissed,
}

/// Wi-Fi password popup state.
pub struct WifiPasswordPopup {
    visible: bool,
    ssid: String,
}

#[relm4::component(pub)]
impl SimpleComponent for WifiPasswordPopup {
    type Init = ();
    type Input = WifiPasswordPopupInput;
    type Output = WifiPasswordPopupOutput;

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["popup-overlay"],
            #[watch]
            set_visible: model.visible,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Center,
                set_spacing: 16,
                set_css_classes: &["wifi-password-popup"],

                gtk::Label {
                    set_css_classes: &["wifi-password-title"],
                    set_halign: gtk::Align::Start,
                    #[watch]
                    set_label: &format!("Connect to {}", model.ssid),
                },

                #[name = "entry"]
                gtk::PasswordEntry {
                    set_css_classes: &["wifi-password-entry"],
                    set_hexpand: true,
                    set_show_peek_icon: true,
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_halign: gtk::Align::End,
                    set_spacing: 8,

                    gtk::Button {
                        set_label: "Cancel",
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(WifiPasswordPopupOutput::Dismissed);
                        },
                    },

                    gtk::Button {
                        set_label: "Connect",
                        set_css_classes: &["suggested-action"],
                        connect_clicked[sender, entry] => move |_| {
                            let _ = sender.output(WifiPasswordPopupOutput::Password(entry.text().to_string()));
                            let _ = sender.output(WifiPasswordPopupOutput::Dismissed);
                        },
                    },
                },
            },

            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, _| {
                    if key == gtk::gdk::Key::Escape {
                        let _ = sender.output(WifiPasswordPopupOutput::Dismissed);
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
        let model = WifiPasswordPopup {
            visible: false,
            ssid: String::new(),
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            WifiPasswordPopupInput::Show { ssid } => {
                self.visible = true;
                self.ssid = ssid;
            }
            WifiPasswordPopupInput::Hide => {
                self.visible = false;
            }
        }
    }
}

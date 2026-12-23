//! Power popup component: a centered full-screen overlay with power actions.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::power::PowerAction;
use crate::ui::windows;

/// Messages the power popup accepts.
#[derive(Debug)]
pub enum PowerPopupInput {
    Show,
    Hide,
}

/// Messages the power popup emits.
#[derive(Debug)]
pub enum PowerPopupOutput {
    PowerAction(PowerAction),
    Dismissed,
}

/// Power popup state.
pub struct PowerPopup {
    visible: bool,
}

#[relm4::component(pub)]
impl SimpleComponent for PowerPopup {
    type Init = ();
    type Input = PowerPopupInput;
    type Output = PowerPopupOutput;

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["popup-overlay"],
            #[watch]
            set_visible: model.visible,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Center,
                set_spacing: 8,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 4,
                    set_css_classes: &["power-popup"],

                    gtk::Label {
                        set_label: "Power",
                        set_css_classes: &["power-popup-title"],
                        set_halign: gtk::Align::Start,
                    },

                    gtk::Button {
                        set_label: "Power off",
                        set_hexpand: true,
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(PowerPopupOutput::PowerAction(PowerAction::PowerOff));
                            let _ = sender.output(PowerPopupOutput::Dismissed);
                        },
                    },

                    gtk::Button {
                        set_label: "Restart",
                        set_hexpand: true,
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(PowerPopupOutput::PowerAction(PowerAction::Reboot));
                            let _ = sender.output(PowerPopupOutput::Dismissed);
                        },
                    },

                    gtk::Button {
                        set_label: "Suspend",
                        set_hexpand: true,
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(PowerPopupOutput::PowerAction(PowerAction::Suspend));
                            let _ = sender.output(PowerPopupOutput::Dismissed);
                        },
                    },

                    gtk::Button {
                        set_label: "Hibernate",
                        set_hexpand: true,
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(PowerPopupOutput::PowerAction(PowerAction::Hibernate));
                            let _ = sender.output(PowerPopupOutput::Dismissed);
                        },
                    },

                    gtk::Button {
                        set_label: "Lock",
                        set_hexpand: true,
                        connect_clicked[sender] => move |_| {
                            let _ = sender.output(PowerPopupOutput::PowerAction(PowerAction::Lock));
                            let _ = sender.output(PowerPopupOutput::Dismissed);
                        },
                    },
                },
            },

            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, _| {
                    if key == gtk::gdk::Key::Escape {
                        let _ = sender.output(PowerPopupOutput::Dismissed);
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
        let model = PowerPopup { visible: false };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            PowerPopupInput::Show => self.visible = true,
            PowerPopupInput::Hide => self.visible = false,
        }
    }
}

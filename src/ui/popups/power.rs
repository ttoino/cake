//! Power popup component: a centered full-screen overlay with power actions.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::popup::RouteHandle;
use crate::services::power::{PowerAction, PowerHandle};
use crate::ui::windows;

/// Initialization dependencies for the power popup.
pub struct PowerPopupInit {
    pub route: RouteHandle,
    pub power: PowerHandle,
}

/// Messages the power popup accepts.
#[derive(Debug)]
pub enum PowerPopupInput {
    Show,
    Hide,
}

/// Power popup state.
pub struct PowerPopup {
    visible: bool,
    route: RouteHandle,
    power: PowerHandle,
}

#[relm4::component(pub)]
impl SimpleComponent for PowerPopup {
    type Init = PowerPopupInit;
    type Input = PowerPopupInput;
    type Output = ();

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
                        connect_clicked[route = model.route.clone(), power = model.power.clone()] => move |_| {
                            power.request(PowerAction::PowerOff);
                            route.dismiss_popup();
                        },
                    },

                    gtk::Button {
                        set_label: "Restart",
                        set_hexpand: true,
                        connect_clicked[route = model.route.clone(), power = model.power.clone()] => move |_| {
                            power.request(PowerAction::Reboot);
                            route.dismiss_popup();
                        },
                    },

                    gtk::Button {
                        set_label: "Suspend",
                        set_hexpand: true,
                        connect_clicked[route = model.route.clone(), power = model.power.clone()] => move |_| {
                            power.request(PowerAction::Suspend);
                            route.dismiss_popup();
                        },
                    },

                    gtk::Button {
                        set_label: "Hibernate",
                        set_hexpand: true,
                        connect_clicked[route = model.route.clone(), power = model.power.clone()] => move |_| {
                            power.request(PowerAction::Hibernate);
                            route.dismiss_popup();
                        },
                    },

                    gtk::Button {
                        set_label: "Lock",
                        set_hexpand: true,
                        connect_clicked[route = model.route.clone(), power = model.power.clone()] => move |_| {
                            power.request(PowerAction::Lock);
                            route.dismiss_popup();
                        },
                    },
                },
            },

            add_controller = gtk::EventControllerKey {
                connect_key_pressed[route = model.route.clone()] => move |_, key, _, _| {
                    if key == gtk::gdk::Key::Escape {
                        route.dismiss_popup();
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
                    }
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_popup_overlay(&root);
        let model = PowerPopup {
            visible: false,
            route: init.route,
            power: init.power,
        };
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

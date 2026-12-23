//! Bar component: a top-anchored layer surface per monitor.
//!
//! Left = workspaces + active window title; right = module buttons, clock,
//! and power button.

use std::time::Duration;

use gtk::prelude::*;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
    factory::{DynamicIndex, FactoryComponent, FactorySender, FactoryVecDeque},
};

use crate::clock;
use crate::services::{
    audio::AudioState,
    bluetooth::BluetoothState,
    brightness::BrightnessState,
    hypr::{HyprState, WORKSPACE_COUNT},
    mpris::MprisState,
    network::NetworkState,
    notify::Notification,
    popup::{PopupName, SidebarRoute},
    system::SystemState,
};
use crate::ui::bar::active_window;
use crate::ui::widgets::{
    module_button::{ModuleButton, ModuleButtonInput, ModuleButtonOutput},
    toggle_icon_button::{Occupancy, WorkspaceOutput},
};
use crate::ui::windows;

const BAR_HEIGHT: i32 = 48;

/// Messages the bar accepts.
#[derive(Debug)]
pub enum BarInput {
    Hypr(HyprState),
    Clock(String),
    Notify(Notification),
    Audio(AudioState),
    Media(MprisState),
    System(SystemState),
    Brightness(BrightnessState),
    Bluetooth(BluetoothState),
    Network(NetworkState),
    HideToast,
    WorkspaceClick(i32),
    ModuleButtonClick(SidebarRoute),
}

/// Messages the bar emits.
#[derive(Debug)]
pub enum BarOutput {
    TogglePopup(PopupName),
    ToggleSidebar(SidebarRoute),
    SwitchWorkspace(i32),
}

/// A single workspace item in the workspace factory.
struct WorkspaceItem {
    id: i32,
    occupancy: Occupancy,
}

#[relm4::factory]
impl FactoryComponent for WorkspaceItem {
    type Init = (i32, Occupancy);
    type Input = ();
    type Output = WorkspaceOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::Box;

    view! {
        root = gtk::Button {
            #[watch]
            set_css_classes: self.occupancy.classes(),
            #[watch]
            set_label: self.occupancy.icon_codepoint(),
            connect_clicked[sender, id = self.id] => move |_| {
                let _ = sender.output(WorkspaceOutput::Click(id));
            },
        }
    }

    fn init_model(
        (id, occupancy): Self::Init,
        _index: &DynamicIndex,
        _sender: FactorySender<Self>,
    ) -> Self {
        Self { id, occupancy }
    }

    fn update(&mut self, _msg: Self::Input, _sender: FactorySender<Self>) {}
}

/// Initialization parameters for a bar.
pub struct BarInit {
    /// The tokio runtime handle for background tasks.
    pub handle: tokio::runtime::Handle,
    /// The monitor this bar should be placed on.
    pub monitor: gtk::gdk::Monitor,
}

/// Bar state.
pub struct Bar {
    hypr: HyprState,
    clock: String,
    toast: Option<Notification>,
    workspaces: FactoryVecDeque<WorkspaceItem>,
    active_window: Controller<active_window::ActiveWindow>,
    module_buttons: Vec<(SidebarRoute, Controller<ModuleButton>)>,
    handle: tokio::runtime::Handle,
}

#[relm4::component(pub)]
impl SimpleComponent for Bar {
    type Init = BarInit;
    type Input = BarInput;
    type Output = BarOutput;

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["bar"],
            set_visible: true,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_hexpand: true,
                    set_spacing: 8,

                    #[local_ref]
                    ws_box -> gtk::Box {
                        set_spacing: 4,
                    },

                    #[local_ref]
                    aw_box -> gtk::Box {
                        set_spacing: 4,
                        set_hexpand: true,
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,
                        set_halign: gtk::Align::End,

                        #[local_ref]
                        module_box -> gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,
                        },

                        gtk::Label {
                            set_css_classes: &["clock"],
                            #[watch]
                            set_label: &model.clock,

                            add_controller = gtk::GestureClick {
                                connect_pressed[sender] => move |_, _, _, _| {
                                    let _ = sender.output(BarOutput::ToggleSidebar(SidebarRoute::Calendar));
                                }
                            },
                        },

                    },
                },

                // toast row
                gtk::Revealer {
                    set_transition_type: gtk::RevealerTransitionType::SlideDown,
                    #[watch]
                    set_reveal_child: model.toast.is_some(),
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 2,
                        set_css_classes: &["toast"],
                        set_margin_top: 8,
                        set_margin_bottom: 8,
                        set_margin_start: 8,
                        set_margin_end: 8,
                        gtk::Label {
                            set_css_classes: &["toast-summary"],
                            set_halign: gtk::Align::Start,
                            set_xalign: 0.0,
                            #[watch]
                            set_label: model.toast.as_ref().map(|n| n.summary.as_str()).unwrap_or(""),
                        },
                        gtk::Label {
                            set_css_classes: &["toast-body"],
                            set_halign: gtk::Align::Start,
                            set_xalign: 0.0,
                            set_wrap: true,
                            set_max_width_chars: 60,
                            #[watch]
                            set_label: model.toast.as_ref().map(|n| n.body.as_str()).unwrap_or(""),
                        }
                    }
                }
            }
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_bar(&root, BAR_HEIGHT, Some(&init.monitor));

        let mut workspaces =
            FactoryVecDeque::builder()
                .launch_default()
                .forward(sender.input_sender(), |out| match out {
                    WorkspaceOutput::Click(id) => BarInput::WorkspaceClick(id),
                });
        {
            let mut guard = workspaces.guard();
            for id in 1..=WORKSPACE_COUNT as i32 {
                guard.push_back((id, Occupancy::Empty));
            }
        }

        let active_window = active_window::ActiveWindow::builder().launch(()).detach();
        let aw_box = active_window.widget().clone();

        let mut module_buttons = Vec::new();
        for route in [
            SidebarRoute::Audio,
            SidebarRoute::Media,
            SidebarRoute::Bluetooth,
            SidebarRoute::Network,
            SidebarRoute::System,
            SidebarRoute::Brightness,
            SidebarRoute::Notifications,
        ] {
            let button = ModuleButton::builder().launch(route).forward(
                sender.input_sender(),
                |out| match out {
                    ModuleButtonOutput::Click(r) => BarInput::ModuleButtonClick(r),
                },
            );
            module_buttons.push((route, button));
        }

        let module_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .build();

        let model = Bar {
            hypr: HyprState::default(),
            clock: clock::bar_label(&clock::now()),
            toast: None,
            workspaces,
            active_window,
            module_buttons,
            handle: init.handle,
        };

        let ws_box = model.workspaces.widget();
        let widgets = view_output!();

        // Append module button widgets to the bar in route order.
        for (_, button) in &model.module_buttons {
            module_box.append(button.widget());
        }

        model
            .active_window
            .sender()
            .send(active_window::ActiveWindowInput::Update(model.hypr.clone()))
            .ok();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            BarInput::Hypr(state) => {
                self.active_window
                    .sender()
                    .send(active_window::ActiveWindowInput::Update(state.clone()))
                    .ok();

                let mut guard = self.workspaces.guard();
                for (i, ws) in state.workspaces.iter().enumerate() {
                    let occ = if state.active_workspace == Some(ws.id) {
                        Occupancy::Active
                    } else if ws.windows > 0 {
                        Occupancy::Occupied
                    } else {
                        Occupancy::Empty
                    };
                    if i < guard.len() && guard[i].occupancy != occ {
                        guard[i].occupancy = occ;
                    }
                }
                drop(guard);
                self.hypr = state;
            }
            BarInput::Clock(s) => {
                self.clock = s;
            }
            BarInput::Notify(n) => {
                self.toast = Some(n);
                let handle = self.handle.clone();
                let s = sender.clone();
                handle.spawn(async move {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    s.input(BarInput::HideToast);
                });
            }
            BarInput::HideToast => self.toast = None,
            BarInput::WorkspaceClick(id) => {
                let _ = sender.output(BarOutput::SwitchWorkspace(id));
            }
            BarInput::ModuleButtonClick(route) => {
                let _ = sender.output(BarOutput::ToggleSidebar(route));
            }
            BarInput::Audio(state) => {
                self.send_to_module_button(SidebarRoute::Audio, ModuleButtonInput::Audio(state));
            }
            BarInput::Media(state) => {
                self.send_to_module_button(SidebarRoute::Media, ModuleButtonInput::Media(state));
            }
            BarInput::System(state) => {
                self.send_to_module_button(SidebarRoute::System, ModuleButtonInput::System(state));
            }
            BarInput::Brightness(state) => {
                self.send_to_module_button(
                    SidebarRoute::Brightness,
                    ModuleButtonInput::Brightness(state),
                );
            }
            BarInput::Bluetooth(state) => {
                self.send_to_module_button(
                    SidebarRoute::Bluetooth,
                    ModuleButtonInput::Bluetooth(state),
                );
            }
            BarInput::Network(state) => {
                self.send_to_module_button(
                    SidebarRoute::Network,
                    ModuleButtonInput::Network(state),
                );
            }
        }
    }
}

impl Bar {
    fn send_to_module_button(&self, route: SidebarRoute, msg: ModuleButtonInput) {
        if let Some((_, button)) = self.module_buttons.iter().find(|(r, _)| *r == route) {
            let _ = button.sender().send(msg);
        }
    }
}

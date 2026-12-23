//! Sidebar component: a right-anchored layer surface that shows expanded info
//! for the active sidebar route.

use gtk::prelude::*;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, RelmWidgetExt,
    SimpleComponent,
};

use crate::services::{
    audio::AudioHandle,
    bluetooth::BluetoothHandle,
    brightness::BrightnessHandle,
    mpris::MprisHandle,
    network::NetworkHandle,
    popup::{RouteHandle, SidebarRoute},
};
use crate::ui::{
    sidebar::panels::audio::AudioPanel, sidebar::panels::bluetooth::BluetoothPanel,
    sidebar::panels::brightness::BrightnessPanel, sidebar::panels::calendar::CalendarPanel,
    sidebar::panels::media::MediaPanel, sidebar::panels::network::NetworkPanel,
    sidebar::panels::notifications::NotificationsPanel, sidebar::panels::system::SystemPanel,
    windows,
};

const SIDEBAR_WIDTH: i32 = 380;

/// Initialization dependencies for the sidebar and its panels.
pub struct SidebarInit {
    pub audio: AudioHandle,
    pub mpris: MprisHandle,
    pub brightness: BrightnessHandle,
    pub bluetooth: BluetoothHandle,
    pub network: NetworkHandle,
    pub route: RouteHandle,
}

/// Messages the sidebar accepts.
#[derive(Debug)]
pub enum SidebarInput {
    Show(SidebarRoute),
    Hide,
}

/// Sidebar state.
#[allow(dead_code)]
pub struct Sidebar {
    route: Option<SidebarRoute>,
    stack: gtk::Stack,
    audio_panel: Controller<AudioPanel>,
    media_panel: Controller<MediaPanel>,
    system_panel: Controller<SystemPanel>,
    brightness_panel: Controller<BrightnessPanel>,
    bluetooth_panel: Controller<BluetoothPanel>,
    network_panel: Controller<NetworkPanel>,
    notifications_panel: Controller<NotificationsPanel>,
    calendar_panel: Controller<CalendarPanel>,
}

#[relm4::component(pub)]
impl SimpleComponent for Sidebar {
    type Init = SidebarInit;
    type Input = SidebarInput;
    type Output = ();

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["sidebar-window"],
            #[watch]
            set_visible: model.route.is_some(),

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 8,
                set_margin_all: 16,
                set_css_classes: &["sidebar"],

                gtk::Label {
                    set_css_classes: &["sidebar-title"],
                    set_halign: gtk::Align::Start,
                    #[watch]
                    set_label: model.route.as_ref().map(|r| r.name()).unwrap_or(""),
                },

                gtk::ScrolledWindow {
                    set_vexpand: true,
                    set_hscrollbar_policy: gtk::PolicyType::Never,
                    set_vscrollbar_policy: gtk::PolicyType::Automatic,
                    set_propagate_natural_width: false,
                    set_overlay_scrolling: false,

                    #[local_ref]
                    stack -> gtk::Stack {
                        set_vexpand: true,
                    }
                }
            }
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_sidebar(&root, SIDEBAR_WIDTH);

        let SidebarInit {
            audio,
            mpris,
            brightness,
            bluetooth,
            network,
            route,
        } = init;

        let audio_panel = AudioPanel::builder().launch(audio).detach();
        let audio_panel_widget = audio_panel.widget().clone();

        let media_panel = MediaPanel::builder().launch(mpris).detach();
        let media_panel_widget = media_panel.widget().clone();

        let system_panel = SystemPanel::builder().launch(route.clone()).detach();
        let system_panel_widget = system_panel.widget().clone();

        let brightness_panel = BrightnessPanel::builder().launch(brightness).detach();
        let brightness_panel_widget = brightness_panel.widget().clone();

        let bluetooth_panel = BluetoothPanel::builder().launch(bluetooth).detach();
        let bluetooth_panel_widget = bluetooth_panel.widget().clone();

        let network_panel = NetworkPanel::builder().launch(network).detach();
        let network_panel_widget = network_panel.widget().clone();

        let notifications_panel = NotificationsPanel::builder().launch(route).detach();
        let notifications_panel_widget = notifications_panel.widget().clone();

        let calendar_panel = CalendarPanel::builder().launch(()).detach();
        let calendar_panel_widget = calendar_panel.widget().clone();

        let stack = gtk::Stack::builder().vexpand(true).build();
        stack.add_named(&audio_panel_widget, Some("audio"));
        stack.add_named(&media_panel_widget, Some("media"));
        stack.add_named(&system_panel_widget, Some("system"));
        stack.add_named(&brightness_panel_widget, Some("brightness"));
        stack.add_named(&bluetooth_panel_widget, Some("bluetooth"));
        stack.add_named(&network_panel_widget, Some("network"));
        stack.add_named(&notifications_panel_widget, Some("notifications"));
        stack.add_named(&calendar_panel_widget, Some("calendar"));

        let model = Sidebar {
            route: None,
            stack: stack.clone(),
            audio_panel,
            media_panel,
            system_panel,
            brightness_panel,
            bluetooth_panel,
            network_panel,
            notifications_panel,
            calendar_panel,
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            SidebarInput::Show(route) => {
                self.route = Some(route);
                self.stack.set_visible_child_name(route.name());
            }
            SidebarInput::Hide => {
                self.route = None;
            }
        }
    }
}

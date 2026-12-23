//! Sidebar component: a right-anchored layer surface that shows expanded info
//! for the active sidebar route.

use gtk::prelude::*;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, RelmWidgetExt,
    SimpleComponent,
};

use crate::services::{
    audio::AudioState,
    bluetooth::BluetoothState,
    brightness::BrightnessState,
    calendar::CalendarState,
    mpris::MprisState,
    network::NetworkState,
    notify::Notification,
    popup::{PopupName, SidebarRoute},
    system::SystemState,
};
use crate::ui::{
    sidebar::panels::audio::AudioPanel, sidebar::panels::bluetooth::BluetoothPanel,
    sidebar::panels::brightness::BrightnessPanel, sidebar::panels::calendar::CalendarPanel,
    sidebar::panels::media::MediaPanel, sidebar::panels::network::NetworkPanel,
    sidebar::panels::notifications::NotificationsPanel, sidebar::panels::system::SystemPanel,
    windows,
};

const SIDEBAR_WIDTH: i32 = 380;

/// Messages the sidebar accepts.
#[derive(Debug)]
pub enum SidebarInput {
    Show(SidebarRoute),
    Hide,
    Audio(AudioState),
    Media(MprisState),
    System(SystemState),
    Brightness(BrightnessState),
    Bluetooth(BluetoothState),
    Network(NetworkState),
    Notifications(Vec<Notification>, bool),
    Calendar(CalendarState),
    AudioPanelAction(audio::AudioPanelOutput),
    MediaPanelAction(media::MediaPanelOutput),
    BrightnessPanelAction(brightness::BrightnessPanelOutput),
    BluetoothPanelAction(bluetooth::BluetoothPanelOutput),
    NetworkPanelAction(network::NetworkPanelOutput),
    NotificationsPanelAction(notifications::NotificationsPanelOutput),
    SystemPanelAction(system::SystemPanelOutput),
}

/// Messages the sidebar emits.
#[derive(Debug)]
pub enum SidebarOutput {
    Dismissed,
    Audio(audio::AudioPanelOutput),
    Media(media::MediaPanelOutput),
    Brightness(f64),
    Bluetooth(bluetooth::BluetoothPanelOutput),
    Network(network::NetworkPanelOutput),
    Notifications(notifications::NotificationsPanelOutput),
    OpenPopup(PopupName),
}

/// Sidebar state.
pub struct Sidebar {
    route: Option<SidebarRoute>,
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
    type Init = ();
    type Input = SidebarInput;
    type Output = SidebarOutput;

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

                #[name = "stack"]
                gtk::Stack {
                    set_vexpand: true,
                    #[watch]
                    set_visible_child_name: model.route.as_ref().map(|r| r.name()).unwrap_or("audio"),
                }
            }
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_sidebar(&root, SIDEBAR_WIDTH);

        let audio_panel = AudioPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::AudioPanelAction);
        let audio_panel_widget = audio_panel.widget().clone();

        let media_panel = MediaPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::MediaPanelAction);
        let media_panel_widget = media_panel.widget().clone();

        let system_panel = SystemPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::SystemPanelAction);
        let system_panel_widget = system_panel.widget().clone();

        let brightness_panel = BrightnessPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::BrightnessPanelAction);
        let brightness_panel_widget = brightness_panel.widget().clone();

        let bluetooth_panel = BluetoothPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::BluetoothPanelAction);
        let bluetooth_panel_widget = bluetooth_panel.widget().clone();

        let network_panel = NetworkPanel::builder()
            .launch(())
            .forward(sender.input_sender(), SidebarInput::NetworkPanelAction);
        let network_panel_widget = network_panel.widget().clone();

        let notifications_panel = NotificationsPanel::builder().launch(()).forward(
            sender.input_sender(),
            SidebarInput::NotificationsPanelAction,
        );
        let notifications_panel_widget = notifications_panel.widget().clone();

        let calendar_panel = CalendarPanel::builder().launch(()).detach();
        let calendar_panel_widget = calendar_panel.widget().clone();

        let model = Sidebar {
            route: None,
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
        widgets.stack.add_named(&audio_panel_widget, Some("audio"));
        widgets.stack.add_named(&media_panel_widget, Some("media"));
        widgets
            .stack
            .add_named(&system_panel_widget, Some("system"));
        widgets
            .stack
            .add_named(&brightness_panel_widget, Some("brightness"));
        widgets
            .stack
            .add_named(&bluetooth_panel_widget, Some("bluetooth"));
        widgets
            .stack
            .add_named(&network_panel_widget, Some("network"));
        widgets
            .stack
            .add_named(&notifications_panel_widget, Some("notifications"));
        widgets
            .stack
            .add_named(&calendar_panel_widget, Some("calendar"));

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SidebarInput::Show(route) => {
                self.route = Some(route);
            }
            SidebarInput::Hide => {
                if self.route.is_some() {
                    self.route = None;
                    let _ = sender.output(SidebarOutput::Dismissed);
                }
            }
            SidebarInput::Audio(state) => {
                tracing::debug!(
                    sinks = state.sinks.len(),
                    sources = state.sources.len(),
                    "Sidebar forwarding audio state"
                );
                self.audio_panel
                    .sender()
                    .send(audio::AudioPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::Media(state) => {
                self.media_panel
                    .sender()
                    .send(media::MediaPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::System(state) => {
                self.system_panel
                    .sender()
                    .send(system::SystemPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::Brightness(state) => {
                self.brightness_panel
                    .sender()
                    .send(brightness::BrightnessPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::Bluetooth(state) => {
                self.bluetooth_panel
                    .sender()
                    .send(bluetooth::BluetoothPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::Network(state) => {
                self.network_panel
                    .sender()
                    .send(network::NetworkPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::Notifications(history, dnd) => {
                self.notifications_panel
                    .sender()
                    .send(notifications::NotificationsPanelInput::Update(history, dnd))
                    .ok();
            }
            SidebarInput::Calendar(state) => {
                self.calendar_panel
                    .sender()
                    .send(calendar::CalendarPanelInput::Update(state))
                    .ok();
            }
            SidebarInput::AudioPanelAction(action) => {
                let _ = sender.output(SidebarOutput::Audio(action));
            }
            SidebarInput::MediaPanelAction(action) => {
                let _ = sender.output(SidebarOutput::Media(action));
            }
            SidebarInput::BrightnessPanelAction(action) => match action {
                brightness::BrightnessPanelOutput::SetPercentage(pct) => {
                    let _ = sender.output(SidebarOutput::Brightness(pct));
                }
            },
            SidebarInput::BluetoothPanelAction(action) => {
                let _ = sender.output(SidebarOutput::Bluetooth(action));
            }
            SidebarInput::NetworkPanelAction(action) => {
                let _ = sender.output(SidebarOutput::Network(action));
            }
            SidebarInput::NotificationsPanelAction(action) => {
                let _ = sender.output(SidebarOutput::Notifications(action));
            }
            SidebarInput::SystemPanelAction(action) => {
                let popup = match action {
                    system::SystemPanelOutput::OpenPower => PopupName::Power,
                    system::SystemPanelOutput::OpenRun => PopupName::Run,
                };
                let _ = sender.output(SidebarOutput::OpenPopup(popup));
            }
        }
    }
}

mod audio {
    pub use crate::ui::sidebar::panels::audio::{AudioPanelInput, AudioPanelOutput};
}

mod media {
    pub use crate::ui::sidebar::panels::media::{MediaPanelInput, MediaPanelOutput};
}

mod system {
    pub use crate::ui::sidebar::panels::system::{SystemPanelInput, SystemPanelOutput};
}

mod brightness {
    pub use crate::ui::sidebar::panels::brightness::{BrightnessPanelInput, BrightnessPanelOutput};
}

mod bluetooth {
    pub use crate::ui::sidebar::panels::bluetooth::{BluetoothPanelInput, BluetoothPanelOutput};
}

mod network {
    pub use crate::ui::sidebar::panels::network::{NetworkPanelInput, NetworkPanelOutput};
}

mod notifications {
    pub use crate::ui::sidebar::panels::notifications::{
        NotificationsPanelInput, NotificationsPanelOutput,
    };
}

mod calendar {
    pub use crate::ui::sidebar::panels::calendar::CalendarPanelInput;
}

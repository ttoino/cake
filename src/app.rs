//! Top-level application component.
//!
//! `App` owns the shared tokio runtime, the route state, and the child window
//! controllers (bar, sidebar, popups, scrim). It subscribes to backend service
//! streams and IPC commands, then forwards route changes to the children.

use std::time::Duration;

use futures::StreamExt as _;
use gtk::gdk::prelude::DisplayExt;
use gtk::prelude::*;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
};
use tokio::sync::mpsc;

use crate::clock;
use crate::services::{
    audio::{self, AudioState},
    bluetooth::{self, AgentRequest, BluetoothState},
    brightness::{self, BrightnessState},
    calendar::{self, CalendarState},
    hypr,
    ipc::{self, IpcCommand},
    mpris::{self, MprisState},
    network::{self, NetworkState, SecretRequest},
    notify,
    popup::{PopupName, RouteHandle, SidebarRoute, UiRoute},
    power,
    system::{self, SystemState},
};
use crate::ui::{bar, popups, scrim, sidebar, worker};

/// Initial data passed to [`App`].
#[derive(Debug)]
pub struct AppInit {
    pub calendar_profile: String,
}

/// Messages the app accepts.
#[derive(Debug)]
pub enum AppMsg {
    Hypr(hypr::HyprState),
    Clock(String),
    Notify(notify::Notification),
    Audio(AudioState),
    Media(MprisState),
    System(SystemState),
    Brightness(BrightnessState),
    Bluetooth(BluetoothState),
    Network(NetworkState),
    Calendar(CalendarState),
    BluetoothAgentRequest(AgentRequest),
    NetworkSecretRequest(SecretRequest),
    Ipc(IpcCommand),
    RouteChanged(UiRoute),
    Bar(bar::BarOutput),
    PowerPopup(popups::PowerPopupOutput),
    RunPopup(popups::RunPopupOutput),
    BluetoothPairingPopup(popups::BluetoothPairingPopupOutput),
    WifiPasswordPopup(popups::WifiPasswordPopupOutput),
    Sidebar(sidebar::SidebarOutput),
    Scrim(scrim::ScrimOutput),
}

/// Pending pairing-agent request waiting for user input.
enum PendingAgentRequest {
    PinCode(tokio::sync::oneshot::Sender<zbus::Result<String>>),
    Passkey(tokio::sync::oneshot::Sender<zbus::Result<u32>>),
    Confirmation(tokio::sync::oneshot::Sender<zbus::Result<()>>),
    Authorization(tokio::sync::oneshot::Sender<zbus::Result<()>>),
}

/// Top-level app state.
pub struct App {
    runtime: tokio::runtime::Runtime,
    route: RouteHandle,
    hypr: hypr::HyprHandle,
    audio: audio::AudioHandle,
    mpris: mpris::MprisHandle,
    system: system::SystemHandle,
    brightness: brightness::BrightnessHandle,
    bluetooth: bluetooth::BluetoothHandle,
    network: network::NetworkHandle,
    notifications: Vec<notify::Notification>,
    dnd: bool,
    #[allow(dead_code)]
    hypr_worker: Controller<worker::ServiceWorker<hypr::HyprState>>,
    #[allow(dead_code)]
    clock_worker: Controller<worker::ServiceWorker<String>>,
    #[allow(dead_code)]
    notify_worker: Controller<worker::ServiceWorker<notify::Notification>>,
    #[allow(dead_code)]
    audio_worker: Controller<worker::ServiceWorker<audio::AudioState>>,
    #[allow(dead_code)]
    mpris_worker: Controller<worker::ServiceWorker<mpris::MprisState>>,
    #[allow(dead_code)]
    system_worker: Controller<worker::ServiceWorker<system::SystemState>>,
    #[allow(dead_code)]
    brightness_worker: Controller<worker::ServiceWorker<brightness::BrightnessState>>,
    #[allow(dead_code)]
    bluetooth_worker: Controller<worker::ServiceWorker<bluetooth::BluetoothState>>,
    #[allow(dead_code)]
    network_worker: Controller<worker::ServiceWorker<network::NetworkState>>,
    #[allow(dead_code)]
    calendar_worker: Controller<worker::ServiceWorker<calendar::CalendarState>>,
    pending_bluetooth_request: Option<PendingAgentRequest>,
    pending_network_request: Option<tokio::sync::oneshot::Sender<network::SecretResponse>>,
    bars: Vec<Controller<bar::Bar>>,
    sidebar: Controller<sidebar::Sidebar>,
    power_popup: Controller<popups::PowerPopup>,
    run_popup: Controller<popups::RunPopup>,
    bluetooth_pairing_popup: Controller<popups::BluetoothPairingPopup>,
    wifi_password_popup: Controller<popups::WifiPasswordPopup>,
    scrim: Controller<scrim::Scrim>,
}

#[relm4::component(pub)]
impl SimpleComponent for App {
    type Init = AppInit;
    type Input = AppMsg;
    type Output = ();

    view! {
        // The app root window is never shown; the visible windows are owned by
        // child components.
        root = gtk::ApplicationWindow {
            set_visible: false,
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        // The root window is a hidden placeholder; visible windows are owned by
        // child components.
        root.set_visible(false);

        let runtime = crate::runtime();
        let handle = runtime.handle().clone();
        let route = RouteHandle::new();

        // Start service monitors. Each stream is wrapped in a Relm4 Worker so
        // its lifetime is tied to the App component instead of an orphaned
        // tokio task.
        let (audio_stream, audio) = audio::start(handle.clone());
        let audio_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(audio_stream))
            .forward(sender.input_sender(), AppMsg::Audio);

        let (mpris_stream, mpris) = mpris::start(handle.clone());
        let mpris_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(mpris_stream))
            .forward(sender.input_sender(), AppMsg::Media);

        let (system_stream, system) = system::start(handle.clone());
        let system_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(system_stream))
            .forward(sender.input_sender(), AppMsg::System);

        let (brightness_stream, brightness) = brightness::start(handle.clone());
        let brightness_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(brightness_stream))
            .forward(sender.input_sender(), AppMsg::Brightness);

        // Start the Bluetooth monitor and forward agent requests to the app.
        let (agent_tx, mut agent_rx) = mpsc::unbounded_channel::<AgentRequest>();
        let (bt_stream, bluetooth) = bluetooth::start(handle.clone(), agent_tx);
        let bluetooth_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(bt_stream))
            .forward(sender.input_sender(), AppMsg::Bluetooth);
        let s = sender.clone();
        handle.spawn(async move {
            while let Some(req) = agent_rx.recv().await {
                s.input(AppMsg::BluetoothAgentRequest(req));
            }
        });

        // Start the network monitor and forward state + secret requests.
        let (secret_tx, mut secret_rx) = mpsc::unbounded_channel::<SecretRequest>();
        let (net_stream, network) = network::start(handle.clone(), secret_tx);
        let network_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(net_stream))
            .forward(sender.input_sender(), AppMsg::Network);
        let s = sender.clone();
        handle.spawn(async move {
            while let Some(req) = secret_rx.recv().await {
                s.input(AppMsg::NetworkSecretRequest(req));
            }
        });

        // Start the IPC server and forward commands into the app.
        let ipc = ipc::start(&handle).expect("IPC service");
        let s = sender.clone();
        handle.spawn(async move {
            while let Ok(cmd) = ipc.rx.recv().await {
                s.input(AppMsg::Ipc(cmd));
            }
        });

        // Hyprland event-driven state stream.
        let (hypr_stream, hypr) = hypr::start(handle.clone());
        let hypr_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(hypr_stream))
            .forward(sender.input_sender(), AppMsg::Hypr);

        // Notification stream.
        let notify_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(notify::stream()))
            .forward(sender.input_sender(), AppMsg::Notify);

        // Calendar stream.
        let calendar_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(calendar::start(
                init.calendar_profile,
                handle.clone(),
            )))
            .forward(sender.input_sender(), AppMsg::Calendar);

        // Clock stream.
        let clock_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(
                clock::tick_stream(Duration::from_secs(1)).map(|dt| clock::bar_label(&dt)),
            ))
            .forward(sender.input_sender(), AppMsg::Clock);

        // Route changes.
        let s = sender.clone();
        let route_sub = route.clone();
        handle.spawn(async move {
            let mut rx = route_sub.subscribe();
            while rx.changed().await.is_ok() {
                let state = rx.borrow().clone();
                s.input(AppMsg::RouteChanged(state));
            }
        });

        // Child windows: one bar per monitor.
        let bars: Vec<Controller<bar::Bar>> = {
            let mut bars = Vec::new();
            if let Some(display) = gtk::gdk::Display::default() {
                let model = display
                    .monitors()
                    .iter::<gtk::gdk::Monitor>()
                    .filter_map(|m| m.ok())
                    .map(|monitor| {
                        bar::Bar::builder()
                            .launch(bar::BarInit {
                                handle: handle.clone(),
                                monitor,
                            })
                            .forward(sender.input_sender(), AppMsg::Bar)
                    })
                    .collect::<Vec<_>>();
                bars = model;
            }
            if bars.is_empty() {
                tracing::warn!("no monitors detected; creating a single fallback bar");
                bars.push(
                    bar::Bar::builder()
                        .launch(bar::BarInit {
                            handle: handle.clone(),
                            monitor: gtk::gdk::Display::default()
                                .and_then(|d| {
                                    d.monitors()
                                        .item(0)
                                        .and_then(|obj| obj.downcast::<gtk::gdk::Monitor>().ok())
                                })
                                .expect("no primary monitor"),
                        })
                        .forward(sender.input_sender(), AppMsg::Bar),
                );
            }
            bars
        };

        let sidebar = sidebar::Sidebar::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::Sidebar);

        let power_popup = popups::PowerPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::PowerPopup);

        let run_popup = popups::RunPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::RunPopup);

        let bluetooth_pairing_popup = popups::BluetoothPairingPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::BluetoothPairingPopup);

        let wifi_password_popup = popups::WifiPasswordPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::WifiPasswordPopup);

        let scrim = scrim::Scrim::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::Scrim);

        let dnd = route.dnd();
        let model = App {
            runtime,
            route,
            hypr,
            audio,
            mpris,
            system,
            brightness,
            bluetooth,
            network,
            notifications: Vec::new(),
            dnd,
            hypr_worker,
            clock_worker,
            notify_worker,
            audio_worker,
            mpris_worker,
            system_worker,
            brightness_worker,
            bluetooth_worker,
            network_worker,
            calendar_worker,
            pending_bluetooth_request: None,
            pending_network_request: None,
            bars,
            sidebar,
            power_popup,
            run_popup,
            bluetooth_pairing_popup,
            wifi_password_popup,
            scrim,
        };

        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Hypr(state) => {
                for bar in &self.bars {
                    bar.sender().send(bar::BarInput::Hypr(state.clone())).ok();
                }
            }
            AppMsg::Clock(s) => {
                for bar in &self.bars {
                    bar.sender().send(bar::BarInput::Clock(s.clone())).ok();
                }
            }
            AppMsg::Notify(n) => {
                self.notifications.push(n.clone());
                if !self.dnd {
                    for bar in &self.bars {
                        bar.sender().send(bar::BarInput::Notify(n.clone())).ok();
                    }
                }
                self.send_notifications_update();
            }
            AppMsg::Audio(state) => {
                tracing::debug!(
                    sinks = state.sinks.len(),
                    sources = state.sources.len(),
                    "App forwarding audio state"
                );
                for bar in &self.bars {
                    bar.sender().send(bar::BarInput::Audio(state.clone())).ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Audio(state))
                    .ok();
            }
            AppMsg::Media(state) => {
                for bar in &self.bars {
                    bar.sender().send(bar::BarInput::Media(state.clone())).ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Media(state))
                    .ok();
            }
            AppMsg::System(state) => {
                for bar in &self.bars {
                    bar.sender().send(bar::BarInput::System(state.clone())).ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::System(state))
                    .ok();
            }
            AppMsg::Brightness(state) => {
                for bar in &self.bars {
                    bar.sender()
                        .send(bar::BarInput::Brightness(state.clone()))
                        .ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Brightness(state))
                    .ok();
            }
            AppMsg::Bluetooth(state) => {
                for bar in &self.bars {
                    bar.sender()
                        .send(bar::BarInput::Bluetooth(state.clone()))
                        .ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Bluetooth(state))
                    .ok();
            }
            AppMsg::Network(state) => {
                for bar in &self.bars {
                    bar.sender()
                        .send(bar::BarInput::Network(state.clone()))
                        .ok();
                }
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Network(state))
                    .ok();
            }
            AppMsg::Calendar(state) => {
                self.sidebar
                    .sender()
                    .send(sidebar::SidebarInput::Calendar(state))
                    .ok();
            }
            AppMsg::BluetoothAgentRequest(req) => self.handle_bluetooth_agent_request(req),
            AppMsg::NetworkSecretRequest(req) => self.handle_network_secret_request(req),
            AppMsg::Ipc(cmd) => self.handle_ipc(cmd),
            AppMsg::RouteChanged(route) => self.apply_route(route),
            AppMsg::Bar(output) => self.handle_bar_output(output),
            AppMsg::PowerPopup(output) => self.handle_power_popup_output(output),
            AppMsg::RunPopup(output) => self.handle_run_popup_output(output),
            AppMsg::BluetoothPairingPopup(output) => {
                self.handle_bluetooth_pairing_popup_output(output)
            }
            AppMsg::WifiPasswordPopup(output) => self.handle_wifi_password_popup_output(output),
            AppMsg::Sidebar(output) => self.handle_sidebar_output(output),
            AppMsg::Scrim(output) => self.handle_scrim_output(output),
        }
    }
}

impl App {
    fn handle_ipc(&self, cmd: IpcCommand) {
        match cmd {
            IpcCommand::TogglePopup(name) => {
                if let Ok(name) = name.parse::<PopupName>() {
                    self.route.toggle_popup(name);
                } else {
                    tracing::warn!("unknown popup: {name}");
                }
            }
            IpcCommand::ShowPopup(name) => {
                if let Ok(name) = name.parse::<PopupName>() {
                    self.route.show_popup(name);
                } else {
                    tracing::warn!("unknown popup: {name}");
                }
            }
            IpcCommand::DismissPopup => self.route.dismiss_popup(),
            IpcCommand::ToggleSidebar(route) => {
                if let Ok(route) = route.parse::<SidebarRoute>() {
                    self.route.toggle_sidebar(route);
                } else {
                    tracing::warn!("unknown sidebar route: {route}");
                }
            }
            IpcCommand::CloseSidebar => self.route.close_sidebar(),
            IpcCommand::ToggleDnd => self.route.toggle_dnd(),
        }
    }

    fn apply_route(&mut self, route: UiRoute) {
        if route.dnd != self.dnd {
            self.dnd = route.dnd;
            self.send_notifications_update();
        }

        let need_scrim = route.popup_visible();

        let system_panel_open = route.sidebar == Some(SidebarRoute::System);
        self.system.set_panel_open(system_panel_open);

        if let Some(route) = route.sidebar {
            self.sidebar
                .sender()
                .send(sidebar::SidebarInput::Show(route))
                .ok();
        } else {
            self.sidebar.sender().send(sidebar::SidebarInput::Hide).ok();
        }

        if let Some(popup) = route.popup {
            match popup {
                PopupName::Power => {
                    self.cancel_pending_bluetooth_request();
                    self.cancel_pending_network_request();
                    self.bluetooth_pairing_popup
                        .sender()
                        .send(popups::BluetoothPairingPopupInput::Hide)
                        .ok();
                    self.wifi_password_popup
                        .sender()
                        .send(popups::WifiPasswordPopupInput::Hide)
                        .ok();
                    self.power_popup
                        .sender()
                        .send(popups::PowerPopupInput::Show)
                        .ok();
                    self.run_popup
                        .sender()
                        .send(popups::RunPopupInput::Hide)
                        .ok();
                }
                PopupName::Run => {
                    self.cancel_pending_bluetooth_request();
                    self.cancel_pending_network_request();
                    self.bluetooth_pairing_popup
                        .sender()
                        .send(popups::BluetoothPairingPopupInput::Hide)
                        .ok();
                    self.wifi_password_popup
                        .sender()
                        .send(popups::WifiPasswordPopupInput::Hide)
                        .ok();
                    self.run_popup
                        .sender()
                        .send(popups::RunPopupInput::Show)
                        .ok();
                    self.power_popup
                        .sender()
                        .send(popups::PowerPopupInput::Hide)
                        .ok();
                }
                PopupName::BluetoothPairing => {
                    // The popup content is set when the agent request arrives;
                    // here we just make sure other popups are hidden.
                    self.cancel_pending_network_request();
                    self.wifi_password_popup
                        .sender()
                        .send(popups::WifiPasswordPopupInput::Hide)
                        .ok();
                    self.power_popup
                        .sender()
                        .send(popups::PowerPopupInput::Hide)
                        .ok();
                    self.run_popup
                        .sender()
                        .send(popups::RunPopupInput::Hide)
                        .ok();
                }
                PopupName::WifiPassword => {
                    // The popup content is set when the secret request arrives.
                    self.cancel_pending_bluetooth_request();
                    self.bluetooth_pairing_popup
                        .sender()
                        .send(popups::BluetoothPairingPopupInput::Hide)
                        .ok();
                    self.power_popup
                        .sender()
                        .send(popups::PowerPopupInput::Hide)
                        .ok();
                    self.run_popup
                        .sender()
                        .send(popups::RunPopupInput::Hide)
                        .ok();
                }
            }
        } else {
            self.cancel_pending_bluetooth_request();
            self.cancel_pending_network_request();
            self.power_popup
                .sender()
                .send(popups::PowerPopupInput::Hide)
                .ok();
            self.run_popup
                .sender()
                .send(popups::RunPopupInput::Hide)
                .ok();
            self.bluetooth_pairing_popup
                .sender()
                .send(popups::BluetoothPairingPopupInput::Hide)
                .ok();
            self.wifi_password_popup
                .sender()
                .send(popups::WifiPasswordPopupInput::Hide)
                .ok();
        }

        if need_scrim {
            self.scrim.sender().send(scrim::ScrimInput::Show).ok();
        } else {
            self.scrim.sender().send(scrim::ScrimInput::Hide).ok();
        }
    }

    fn handle_bar_output(&self, output: bar::BarOutput) {
        match output {
            bar::BarOutput::TogglePopup(name) => self.route.toggle_popup(name),
            bar::BarOutput::ToggleSidebar(route) => self.route.toggle_sidebar(route),
            bar::BarOutput::SwitchWorkspace(id) => {
                self.hypr.switch_workspace(id);
            }
        }
    }

    fn handle_power_popup_output(&self, output: popups::PowerPopupOutput) {
        match output {
            popups::PowerPopupOutput::PowerAction(action) => {
                self.request_power_action(action);
            }
            popups::PowerPopupOutput::Dismissed => {
                self.route.dismiss_popup();
            }
        }
    }

    fn handle_run_popup_output(&self, output: popups::RunPopupOutput) {
        match output {
            popups::RunPopupOutput::Dismissed => {
                self.route.dismiss_popup();
            }
        }
    }

    fn handle_bluetooth_agent_request(&mut self, req: AgentRequest) {
        match req {
            AgentRequest::RequestPinCode {
                device_name,
                response,
                ..
            } => {
                self.pending_bluetooth_request = Some(PendingAgentRequest::PinCode(response));
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::RequestPinCode {
                    device: device_name,
                });
            }
            AgentRequest::DisplayPinCode {
                device_name,
                pincode,
                ..
            } => {
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::DisplayPinCode {
                    device: device_name,
                    pincode,
                });
            }
            AgentRequest::RequestPasskey {
                device_name,
                response,
                ..
            } => {
                self.pending_bluetooth_request = Some(PendingAgentRequest::Passkey(response));
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::RequestPasskey {
                    device: device_name,
                });
            }
            AgentRequest::DisplayPasskey {
                device_name,
                passkey,
                entered,
                ..
            } => {
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::DisplayPasskey {
                    device: device_name,
                    passkey,
                    entered,
                });
            }
            AgentRequest::RequestConfirmation {
                device_name,
                passkey,
                response,
                ..
            } => {
                self.pending_bluetooth_request = Some(PendingAgentRequest::Confirmation(response));
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::RequestConfirmation {
                    device: device_name,
                    passkey: format!("{:06}", passkey),
                });
            }
            AgentRequest::RequestAuthorization {
                device_name,
                response,
                ..
            } => {
                self.pending_bluetooth_request = Some(PendingAgentRequest::Authorization(response));
                self.show_bluetooth_pairing_popup(popups::AgentRequestData::RequestConfirmation {
                    device: device_name,
                    passkey: "authorize service".to_string(),
                });
            }
            AgentRequest::Cancel => {
                self.cancel_pending_bluetooth_request();
                self.bluetooth_pairing_popup
                    .sender()
                    .send(popups::BluetoothPairingPopupInput::Hide)
                    .ok();
                self.route.dismiss_popup();
            }
        }
    }

    fn show_bluetooth_pairing_popup(&self, data: popups::AgentRequestData) {
        self.bluetooth_pairing_popup
            .sender()
            .send(popups::BluetoothPairingPopupInput::Show(data))
            .ok();
        self.route.show_popup(PopupName::BluetoothPairing);
    }

    fn handle_network_secret_request(&mut self, req: SecretRequest) {
        match req {
            SecretRequest::WifiPassword { ssid, response } => {
                self.pending_network_request = Some(response);
                self.wifi_password_popup
                    .sender()
                    .send(popups::WifiPasswordPopupInput::Show { ssid })
                    .ok();
                self.route.show_popup(PopupName::WifiPassword);
            }
        }
    }

    fn handle_wifi_password_popup_output(&mut self, output: popups::WifiPasswordPopupOutput) {
        match output {
            popups::WifiPasswordPopupOutput::Password(password) => {
                if let Some(tx) = self.pending_network_request.take() {
                    let _ = tx.send(network::SecretResponse::Password(password));
                }
                self.route.dismiss_popup();
            }
            popups::WifiPasswordPopupOutput::Dismissed => {
                if let Some(tx) = self.pending_network_request.take() {
                    let _ = tx.send(network::SecretResponse::Cancel);
                }
                self.route.dismiss_popup();
            }
        }
    }

    fn handle_bluetooth_pairing_popup_output(
        &mut self,
        output: popups::BluetoothPairingPopupOutput,
    ) {
        match output {
            popups::BluetoothPairingPopupOutput::Response(resp) => {
                if let Some(pending) = self.pending_bluetooth_request.take() {
                    match (pending, resp) {
                        (PendingAgentRequest::PinCode(tx), popups::AgentResponse::PinCode(pin)) => {
                            let _ = tx.send(Ok(pin));
                        }
                        (PendingAgentRequest::Passkey(tx), popups::AgentResponse::Passkey(key)) => {
                            let _ = tx.send(Ok(key));
                        }
                        (PendingAgentRequest::Confirmation(tx), popups::AgentResponse::Confirm)
                        | (
                            PendingAgentRequest::Authorization(tx),
                            popups::AgentResponse::Confirm,
                        ) => {
                            let _ = tx.send(Ok(()));
                        }
                        (pending, _) => resolve_cancel(pending),
                    }
                }
            }
            popups::BluetoothPairingPopupOutput::Dismissed => {
                if let Some(pending) = self.pending_bluetooth_request.take() {
                    resolve_cancel(pending);
                }
                self.route.dismiss_popup();
            }
        }
    }

    fn handle_sidebar_output(&mut self, output: sidebar::SidebarOutput) {
        match output {
            sidebar::SidebarOutput::Dismissed => {
                if self.route.state().sidebar.is_some() {
                    self.route.close_sidebar();
                }
            }
            sidebar::SidebarOutput::Audio(action) => match action {
                sidebar::panels::audio::AudioPanelOutput::SetDefaultSink(id) => {
                    self.audio.set_default_sink(id);
                }
                sidebar::panels::audio::AudioPanelOutput::SetDefaultSource(id) => {
                    self.audio.set_default_source(id);
                }
                sidebar::panels::audio::AudioPanelOutput::SetVolume(id, volume) => {
                    self.audio.set_volume(id, volume);
                }
                sidebar::panels::audio::AudioPanelOutput::SetMute(id, muted) => {
                    self.audio.set_mute(id, muted);
                }
            },
            sidebar::SidebarOutput::Media(action) => match action {
                sidebar::panels::media::MediaPanelOutput::SetActivePlayer(bus) => {
                    self.mpris.set_active_player(bus);
                }
                sidebar::panels::media::MediaPanelOutput::PlayPause(bus) => {
                    self.mpris.play_pause(bus);
                }
                sidebar::panels::media::MediaPanelOutput::Previous(bus) => {
                    self.mpris.previous(bus);
                }
                sidebar::panels::media::MediaPanelOutput::Next(bus) => {
                    self.mpris.next(bus);
                }
                sidebar::panels::media::MediaPanelOutput::Seek(bus, pos) => {
                    self.mpris.seek(bus, pos);
                }
            },
            sidebar::SidebarOutput::Brightness(pct) => {
                self.brightness.set_percentage(pct);
            }
            sidebar::SidebarOutput::Bluetooth(action) => match action {
                sidebar::panels::bluetooth::BluetoothPanelOutput::SetEnabled(enabled) => {
                    self.bluetooth.set_enabled(enabled);
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::StartDiscovery => {
                    self.bluetooth.start_discovery();
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::StopDiscovery => {
                    self.bluetooth.stop_discovery();
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::Connect(path) => {
                    self.bluetooth.connect(path);
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::Disconnect(path) => {
                    self.bluetooth.disconnect(path);
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::Pair(path) => {
                    self.bluetooth.pair(path);
                }
                sidebar::panels::bluetooth::BluetoothPanelOutput::Forget(path) => {
                    self.bluetooth.forget(path);
                }
            },
            sidebar::SidebarOutput::Network(action) => match action {
                sidebar::panels::network::NetworkPanelOutput::SetWirelessEnabled(enabled) => {
                    self.network.set_wireless_enabled(enabled);
                }
                sidebar::panels::network::NetworkPanelOutput::ToggleWired { path, device_path } => {
                    self.network.toggle_wired(path, device_path);
                }
                sidebar::panels::network::NetworkPanelOutput::ToggleVpn { path } => {
                    self.network.toggle_vpn(path);
                }
                sidebar::panels::network::NetworkPanelOutput::ConnectWifi {
                    ap_path,
                    device_path,
                    connection_path,
                } => {
                    self.network
                        .connect_wifi(ap_path, device_path, connection_path);
                }
                sidebar::panels::network::NetworkPanelOutput::Disconnect(active_path) => {
                    self.network.disconnect(active_path);
                }
                sidebar::panels::network::NetworkPanelOutput::ScanWifi { device_path } => {
                    self.network.scan_wifi(device_path);
                }
            },
            sidebar::SidebarOutput::Notifications(action) => match action {
                sidebar::panels::notifications::NotificationsPanelOutput::Close(id) => {
                    self.notifications.retain(|n| n.id != id);
                    self.send_notifications_update();
                }
                sidebar::panels::notifications::NotificationsPanelOutput::Clear => {
                    self.notifications.clear();
                    self.send_notifications_update();
                }
                sidebar::panels::notifications::NotificationsPanelOutput::ToggleDnd => {
                    self.route.toggle_dnd();
                }
            },
            sidebar::SidebarOutput::OpenPopup(name) => {
                self.route.show_popup(name);
            }
        }
    }

    fn send_notifications_update(&self) {
        self.sidebar
            .sender()
            .send(sidebar::SidebarInput::Notifications(
                self.notifications.clone(),
                self.dnd,
            ))
            .ok();
    }

    fn handle_scrim_output(&self, output: scrim::ScrimOutput) {
        match output {
            scrim::ScrimOutput::Dismissed => {
                self.route.dismiss_popup();
                self.route.close_sidebar();
            }
        }
    }

    fn request_power_action(&self, action: power::PowerAction) {
        let handle = self.runtime.handle().clone();
        handle.spawn(async move {
            if action == power::PowerAction::Lock {
                if let Err(e) = tokio::process::Command::new("loginctl")
                    .args(["lock-session"])
                    .output()
                    .await
                {
                    tracing::error!("lock session failed: {e}");
                }
                return;
            }
            if let Err(e) = power::request(action).await {
                tracing::error!("power action {action:?} failed: {e}");
            }
        });
    }

    fn cancel_pending_bluetooth_request(&mut self) {
        if let Some(pending) = self.pending_bluetooth_request.take() {
            resolve_cancel(pending);
        }
    }

    fn cancel_pending_network_request(&mut self) {
        if let Some(tx) = self.pending_network_request.take() {
            let _ = tx.send(network::SecretResponse::Cancel);
        }
    }
}

fn resolve_cancel(pending: PendingAgentRequest) {
    match pending {
        PendingAgentRequest::PinCode(tx) => {
            let _ = tx.send(Err(zbus::Error::Failure("user cancelled".into())));
        }
        PendingAgentRequest::Passkey(tx) => {
            let _ = tx.send(Err(zbus::Error::Failure("user cancelled".into())));
        }
        PendingAgentRequest::Confirmation(tx) | PendingAgentRequest::Authorization(tx) => {
            let _ = tx.send(Err(zbus::Error::Failure("user cancelled".into())));
        }
    }
}

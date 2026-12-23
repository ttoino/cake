//! Top-level application component.
//!
//! `App` owns the shared tokio runtime, services, `RouteHandle`, IPC, agent /
//! secret requests, notification side effects, and the top-level window
//! controllers. Service state is pumped into `SharedState` by `StateHub`;
//! components subscribe directly and call injected handles.

use std::pin::Pin;
use std::time::Duration;

use futures::{Stream, StreamExt as _};
use gtk::prelude::*;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::clock;
use crate::services::{
    audio, bluetooth,
    bluetooth::AgentRequest,
    brightness, calendar, hypr,
    ipc::{self, IpcCommand},
    mpris,
    network::{self, SecretRequest},
    notify,
    popup::{PopupName, RouteHandle, SidebarRoute, UiRoute},
    power, system,
};
use crate::state::{self, StateHub, StateHubInit, StateUpdate};
use crate::ui::{bars, popups, scrim, sidebar, worker};

/// Initial data passed to [`App`].
#[derive(Debug)]
pub struct AppInit {
    pub calendar_profile: String,
}

/// Messages the app accepts.
#[derive(Debug)]
pub enum AppMsg {
    Notify(notify::Notification),
    BluetoothAgentRequest(AgentRequest),
    NetworkSecretRequest(SecretRequest),
    Ipc(IpcCommand),
    RouteChanged(UiRoute),
    BluetoothPairingPopup(popups::BluetoothPairingPopupOutput),
    WifiPasswordPopup(popups::WifiPasswordPopupOutput),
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
    #[allow(dead_code)]
    runtime: tokio::runtime::Runtime,
    route: RouteHandle,
    system: system::SystemHandle,
    #[allow(dead_code)]
    state_hub: Controller<StateHub>,
    #[allow(dead_code)]
    notify_worker: Controller<worker::ServiceWorker<notify::Notification>>,
    #[allow(dead_code)]
    bluetooth_agent_worker: Controller<worker::ServiceWorker<AgentRequest>>,
    #[allow(dead_code)]
    network_secret_worker: Controller<worker::ServiceWorker<SecretRequest>>,
    pending_bluetooth_request: Option<PendingAgentRequest>,
    pending_network_request: Option<tokio::sync::oneshot::Sender<network::SecretResponse>>,
    bars: Controller<bars::Bars>,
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

        // Start service monitors. Pure state streams go into StateHub; notify
        // and request streams stay in App for side effects / pending replies.
        let (audio_stream, audio) = audio::start(handle.clone());
        let (mpris_stream, mpris) = mpris::start(handle.clone());
        let (system_stream, system) = system::start(handle.clone());
        let (brightness_stream, brightness) = brightness::start(handle.clone());

        let (agent_tx, agent_rx) = mpsc::unbounded_channel::<AgentRequest>();
        let (bt_stream, bluetooth) = bluetooth::start(handle.clone(), agent_tx);
        let bluetooth_agent_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(UnboundedReceiverStream::new(agent_rx)))
            .forward(sender.input_sender(), AppMsg::BluetoothAgentRequest);

        let (secret_tx, secret_rx) = mpsc::unbounded_channel::<SecretRequest>();
        let (net_stream, network) = network::start(handle.clone(), secret_tx);
        let network_secret_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(UnboundedReceiverStream::new(secret_rx)))
            .forward(sender.input_sender(), AppMsg::NetworkSecretRequest);

        let (hypr_stream, hypr_handle) = hypr::start(handle.clone());

        // Seed the clock immediately so bars created during startup have a
        // value before the first tick is pumped through StateHub.
        state::set(&state::CLOCK, clock::bar_label(&clock::now()));

        let state_streams: Vec<Pin<Box<dyn Stream<Item = StateUpdate> + Send>>> = vec![
            Box::pin(audio_stream.map(StateUpdate::Audio)),
            Box::pin(mpris_stream.map(StateUpdate::Media)),
            Box::pin(system_stream.map(StateUpdate::System)),
            Box::pin(brightness_stream.map(StateUpdate::Brightness)),
            Box::pin(bt_stream.map(StateUpdate::Bluetooth)),
            Box::pin(net_stream.map(StateUpdate::Network)),
            Box::pin(hypr_stream.map(StateUpdate::Hypr)),
            Box::pin(
                calendar::start(init.calendar_profile, handle.clone()).map(StateUpdate::Calendar),
            ),
            Box::pin(
                clock::tick_stream(Duration::from_secs(1))
                    .map(|dt| StateUpdate::Clock(clock::bar_label(&dt))),
            ),
        ];
        let state_hub = StateHub::builder()
            .launch(StateHubInit {
                streams: state_streams,
            })
            .detach();

        // Notification side effects stay in App.
        let notify_worker = worker::ServiceWorker::builder()
            .launch(Box::pin(notify::stream()))
            .forward(sender.input_sender(), AppMsg::Notify);

        // Start the IPC server and forward commands into the app.
        let ipc = ipc::start(&handle).expect("IPC service");
        let s = sender.clone();
        handle.spawn(async move {
            while let Ok(cmd) = ipc.rx.recv().await {
                s.input(AppMsg::Ipc(cmd));
            }
        });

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

        // Child windows: bars manager owns one bar per monitor and handles
        // monitor hotplug; bars read shared state directly.
        let bars = bars::Bars::builder()
            .launch(bars::BarsInit {
                handle: handle.clone(),
                route: route.clone(),
                hypr: hypr_handle,
            })
            .detach();

        let sidebar = sidebar::Sidebar::builder()
            .launch(sidebar::SidebarInit {
                audio,
                mpris,
                brightness,
                bluetooth,
                network,
                route: route.clone(),
            })
            .detach();

        let power_handle = power::PowerHandle::new(handle);
        let power_popup = popups::PowerPopup::builder()
            .launch(popups::PowerPopupInit {
                route: route.clone(),
                power: power_handle,
            })
            .detach();

        let run_popup = popups::RunPopup::builder().launch(route.clone()).detach();

        let bluetooth_pairing_popup = popups::BluetoothPairingPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::BluetoothPairingPopup);

        let wifi_password_popup = popups::WifiPasswordPopup::builder()
            .launch(())
            .forward(sender.input_sender(), AppMsg::WifiPasswordPopup);

        let scrim = scrim::Scrim::builder().launch(route.clone()).detach();

        let model = App {
            runtime,
            route,
            system,
            state_hub,
            notify_worker,
            bluetooth_agent_worker,
            network_secret_worker,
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
            AppMsg::Notify(n) => {
                state::add_notification(n.clone());
                if !self.route.dnd() {
                    self.bars.sender().send(bars::BarsInput::Notify(n)).ok();
                }
            }
            AppMsg::BluetoothAgentRequest(req) => self.handle_bluetooth_agent_request(req),
            AppMsg::NetworkSecretRequest(req) => self.handle_network_secret_request(req),
            AppMsg::Ipc(cmd) => self.handle_ipc(cmd),
            AppMsg::RouteChanged(route) => self.apply_route(route),
            AppMsg::BluetoothPairingPopup(output) => {
                self.handle_bluetooth_pairing_popup_output(output)
            }
            AppMsg::WifiPasswordPopup(output) => self.handle_wifi_password_popup_output(output),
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
        state::set_dnd(route.dnd);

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

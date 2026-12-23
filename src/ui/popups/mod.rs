//! Popup windows: power menu dialog, program runner, bluetooth pairing
//! dialog, and Wi-Fi password dialog. Each is a fullscreen overlay layer
//! surface with exclusive keyboard mode. A centralized route state (from
//! `services::popup::RouteHandle`) controls which popup is visible.

pub mod bluetooth_pairing;
pub mod power;
pub mod run;
pub mod wifi_password;

pub use bluetooth_pairing::{
    AgentRequestData, AgentResponse, BluetoothPairingPopup, BluetoothPairingPopupInput,
    BluetoothPairingPopupOutput,
};
pub use power::{PowerPopup, PowerPopupInput, PowerPopupOutput};
pub use run::{RunPopup, RunPopupInput, RunPopupOutput};
pub use wifi_password::{WifiPasswordPopup, WifiPasswordPopupInput, WifiPasswordPopupOutput};

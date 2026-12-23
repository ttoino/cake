//! Audio sidebar panel.
//!
//! Shows two sections: output sinks and input sources. Each device row has a
//! volume slider, a mute toggle, and can be clicked to set as default.

use std::collections::{HashMap, HashSet};

use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender, FactoryVecDeque};
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::audio::{AudioDevice, AudioState};
use crate::theme::icons;

/// Messages the audio panel accepts.
#[derive(Debug)]
pub enum AudioPanelInput {
    Update(AudioState),
    DeviceAction {
        is_sink: bool,
        output: DeviceRowOutput,
    },
}

/// Messages the audio panel emits.
#[derive(Debug)]
pub enum AudioPanelOutput {
    SetDefaultSink(u32),
    SetDefaultSource(u32),
    SetVolume(u32, f64),
    SetMute(u32, bool),
}

/// Device row component messages.
#[derive(Debug)]
pub enum DeviceRowInput {
    Update(AudioDevice),
}

/// Device row component outputs.
#[derive(Debug)]
pub enum DeviceRowOutput {
    SetDefault(u32),
    SetVolume(u32, f64),
    SetMute(u32, bool),
}

/// A single sink/source row.
pub struct DeviceRow {
    device: AudioDevice,
    is_sink: bool,
}

impl DeviceRow {
    fn icon_codepoint(&self) -> &'static str {
        let name = self.device.name.to_lowercase();
        let desc = self.device.description.to_lowercase();
        if name.contains("hdmi") || desc.contains("hdmi") {
            icons::TV
        } else if name.contains("bluetooth") || desc.contains("bluetooth") {
            icons::BLUETOOTH
        } else if name.contains("headset")
            || desc.contains("headset")
            || name.contains("headphone")
            || desc.contains("headphone")
        {
            icons::HEADPHONES
        } else if self.is_sink {
            icons::VOLUME_UP
        } else {
            icons::MIC
        }
    }

    fn css_classes(&self) -> &'static [&'static str] {
        if self.device.is_default {
            &["device-row", "default"]
        } else {
            &["device-row"]
        }
    }
}

#[relm4::factory(pub)]
impl FactoryComponent for DeviceRow {
    type Init = (AudioDevice, bool);
    type Input = DeviceRowInput;
    type Output = DeviceRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        root = gtk::Box {
            #[watch]
            set_css_classes: self.css_classes(),
            set_spacing: 12,
            set_margin_top: 6,
            set_margin_bottom: 6,
            set_margin_start: 8,
            set_margin_end: 8,

            gtk::Label {
                set_css_classes: &["icon"],
                set_label: self.icon_codepoint(),
                set_valign: gtk::Align::Center,
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                set_hexpand: true,
                set_valign: gtk::Align::Center,

                gtk::Label {
                    set_css_classes: &["device-name"],
                    set_halign: gtk::Align::Start,
                    #[watch]
                    set_label: &self.device.description,
                },

                gtk::Scale {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_draw_value: false,
                    set_has_origin: true,
                    set_hexpand: true,
                    set_range: (0.0, 1.0),
                    set_round_digits: 2,
                    #[block_signal(volume_handler)]
                    set_value: self.device.volume,
                    connect_value_changed[sender, id = self.device.id] => move |scale| {
                        let _ = sender.output(DeviceRowOutput::SetVolume(id, scale.value()));
                    } @volume_handler,
                },
            },

            gtk::ToggleButton {
                set_valign: gtk::Align::Center,
                #[watch]
                set_active: self.device.muted,
                #[watch]
                set_label: if self.device.muted { icons::VOLUME_OFF } else { icons::VOLUME_UP },
                connect_toggled[sender, id = self.device.id] => move |btn| {
                    let _ = sender.output(DeviceRowOutput::SetMute(id, btn.is_active()));
                }
            },

            add_controller = gtk::GestureClick {
                connect_pressed[sender, id = self.device.id] => move |_, _, _, _| {
                    let _ = sender.output(DeviceRowOutput::SetDefault(id));
                }
            },
        }
    }

    fn init_model(
        (device, is_sink): Self::Init,
        _index: &DynamicIndex,
        _sender: FactorySender<Self>,
    ) -> Self {
        tracing::debug!(id = device.id, desc = %device.description, "DeviceRow init");
        Self { device, is_sink }
    }

    fn update(&mut self, msg: Self::Input, _sender: FactorySender<Self>) {
        match msg {
            DeviceRowInput::Update(device) => self.device = device,
        }
    }
}

/// Audio panel state.
pub struct AudioPanel {
    sinks: FactoryVecDeque<DeviceRow>,
    sources: FactoryVecDeque<DeviceRow>,
}

#[relm4::component(pub)]
impl SimpleComponent for AudioPanel {
    type Init = ();
    type Input = AudioPanelInput;
    type Output = AudioPanelOutput;

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["audio-panel"],

            gtk::Label {
                set_css_classes: &["section-header"],
                set_halign: gtk::Align::Start,
                set_label: "Output",
            },

            #[local_ref]
            sinks_list -> gtk::ListBox {
                set_selection_mode: gtk::SelectionMode::None,
                set_css_classes: &["device-list"],
                set_vexpand: false,
            },

            gtk::Label {
                set_css_classes: &["section-header"],
                set_halign: gtk::Align::Start,
                set_label: "Input",
            },

            #[local_ref]
            sources_list -> gtk::ListBox {
                set_selection_mode: gtk::SelectionMode::None,
                set_css_classes: &["device-list"],
                set_vexpand: false,
            },
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let sinks = FactoryVecDeque::builder()
            .launch(gtk::ListBox::default())
            .forward(sender.input_sender(), |output| {
                AudioPanelInput::DeviceAction {
                    is_sink: true,
                    output,
                }
            });

        let sources = FactoryVecDeque::builder()
            .launch(gtk::ListBox::default())
            .forward(sender.input_sender(), |output| {
                AudioPanelInput::DeviceAction {
                    is_sink: false,
                    output,
                }
            });

        let model = AudioPanel { sinks, sources };
        let sinks_list = model.sinks.widget().clone();
        let sources_list = model.sources.widget().clone();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            AudioPanelInput::Update(state) => {
                tracing::debug!(
                    sinks = state.sinks.len(),
                    sources = state.sources.len(),
                    "AudioPanel update"
                );
                sync_devices(&mut self.sinks, true, state.sinks);
                sync_devices(&mut self.sources, false, state.sources);
            }
            AudioPanelInput::DeviceAction { is_sink, output } => {
                let out = match (is_sink, output) {
                    (true, DeviceRowOutput::SetDefault(id)) => AudioPanelOutput::SetDefaultSink(id),
                    (false, DeviceRowOutput::SetDefault(id)) => {
                        AudioPanelOutput::SetDefaultSource(id)
                    }
                    (_, DeviceRowOutput::SetVolume(id, volume)) => {
                        AudioPanelOutput::SetVolume(id, volume)
                    }
                    (_, DeviceRowOutput::SetMute(id, muted)) => {
                        AudioPanelOutput::SetMute(id, muted)
                    }
                };
                let _ = sender.output(out);
            }
        }
    }
}

fn sync_devices(
    factory: &mut FactoryVecDeque<DeviceRow>,
    is_sink: bool,
    devices: Vec<AudioDevice>,
) {
    let label = if is_sink { "sinks" } else { "sources" };
    let mut guard = factory.guard();
    tracing::debug!(
        %label,
        existing = guard.len(),
        incoming = devices.len(),
        "sync_devices"
    );

    let mut existing = HashMap::<u32, usize>::new();
    for i in 0..guard.len() {
        if let Some(row) = guard.get(i) {
            existing.insert(row.device.id, i);
        }
    }

    let mut seen = HashSet::new();
    for device in devices {
        seen.insert(device.id);
        if let Some(&idx) = existing.get(&device.id) {
            guard.send(idx, DeviceRowInput::Update(device));
        } else {
            guard.push_back((device, is_sink));
        }
    }

    let mut to_remove: Vec<usize> = existing
        .iter()
        .filter(|(id, _)| !seen.contains(id))
        .map(|(_, &idx)| idx)
        .collect();
    to_remove.sort_unstable_by(|a, b| b.cmp(a));
    for idx in to_remove {
        guard.remove(idx);
    }
}

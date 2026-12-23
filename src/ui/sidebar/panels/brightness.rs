//! Brightness sidebar panel.
//!
//! Shows the current backlight brightness as an interactive slider.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::brightness::{BrightnessHandle, BrightnessState};
use crate::state;
use crate::theme::icons;

/// Messages the brightness panel accepts.
#[derive(Debug)]
pub enum BrightnessPanelInput {
    Update(BrightnessState),
}

/// Brightness panel state.
pub struct BrightnessPanel {
    state: BrightnessState,
    scale: gtk::Scale,
    scale_handler: gtk::glib::SignalHandlerId,
    label: gtk::Label,
}

#[relm4::component(pub)]
impl SimpleComponent for BrightnessPanel {
    type Init = BrightnessHandle;
    type Input = BrightnessPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 16,
            set_css_classes: &["brightness-panel"],

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,
                set_css_classes: &["brightness-header"],

                gtk::Label {
                    set_css_classes: &["icon"],
                    set_label: icons::BRIGHTNESS,
                },

                #[local_ref]
                label_view -> gtk::Label {
                    set_halign: gtk::Align::Start,
                    set_hexpand: true,
                },
            },

            #[local_ref]
            scale_view -> gtk::Scale {
                set_orientation: gtk::Orientation::Horizontal,
                set_draw_value: false,
            },
        }
    }

    fn init(
        brightness: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::BRIGHTNESS.subscribe_optional(sender.input_sender(), |state| {
            Some(BrightnessPanelInput::Update(state.clone()))
        });
        let initial = state::BRIGHTNESS.read().clone();

        let label = gtk::Label::builder().build();
        let label_view = label.clone();

        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        let scale_view = scale.clone();

        let scale_handler = scale.connect_value_changed(move |scale| {
            let pct = scale.value() / 100.0;
            brightness.set_percentage(pct);
        });

        let model = BrightnessPanel {
            state: initial,
            scale,
            scale_handler,
            label,
        };
        model.refresh_ui();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            BrightnessPanelInput::Update(state) => {
                self.state = state;
                self.refresh_ui();
            }
        }
    }
}

impl BrightnessPanel {
    fn refresh_ui(&self) {
        if !self.state.available {
            self.label.set_text("No backlight");
            self.scale.set_sensitive(false);
            return;
        }

        let percentage = (self.state.percentage * 100.0).round() as i32;
        self.label.set_text(&format!("Brightness  {percentage}%"));
        self.scale.set_sensitive(true);

        self.scale.block_signal(&self.scale_handler);
        self.scale.set_value(percentage as f64);
        self.scale.unblock_signal(&self.scale_handler);
    }
}

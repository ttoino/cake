//! Brightness sidebar panel.
//!
//! Shows the current backlight brightness as an interactive slider.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::brightness::{BrightnessHandle, BrightnessState};
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::controls::BoundScale;

/// Messages the brightness panel accepts.
#[derive(Debug)]
pub enum BrightnessPanelInput {
    Update(BrightnessState),
}

/// Brightness panel state.
pub struct BrightnessPanel {
    state: BrightnessState,
    scale: BoundScale,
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

        let scale = BoundScale::new(
            gtk::Orientation::Horizontal,
            (0.0, 100.0),
            1.0,
            move |value| {
                brightness.set_percentage(value / 100.0);
            },
        );
        let scale_view = scale.widget().clone();

        let model = BrightnessPanel {
            state: initial,
            scale,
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
        let scale = self.scale.widget();
        if !self.state.available {
            self.label.set_text("No backlight");
            scale.set_sensitive(false);
            return;
        }

        let percentage = (self.state.percentage * 100.0).round() as i32;
        self.label.set_text(&format!("Brightness  {percentage}%"));
        scale.set_sensitive(true);
        self.scale.set_value(percentage as f64);
    }
}

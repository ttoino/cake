//! Active window row: shows the focused window title followed by state-icon
//! indicators (floating, fullscreen, maximized, pinned, xwayland).

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::hypr::HyprState;
use crate::state;
use crate::ui::widgets::icon;

/// Material Symbols codepoints for window state flags.
mod state_icons {
    pub const FLOATING: &str = "\u{e6fa}"; // select_window
    pub const FULLSCREEN: &str = "\u{e5d0}"; // fullscreen
    pub const MAXIMIZED: &str = "\u{e5d1}"; // fullscreen_exit
    pub const PINNED: &str = "\u{e6aa}"; // keep
    pub const XWAYLAND: &str = "\u{f06c2}"; // alpha_x_circle
}

/// Messages the active-window widget accepts.
#[derive(Debug)]
pub enum ActiveWindowInput {
    Update(HyprState),
}

/// State of the active-window row.
pub struct ActiveWindow {
    title: String,
    has_client: bool,
    floating: bool,
    fullscreen: bool,
    maximized: bool,
    pinned: bool,
    xwayland: bool,
}

#[relm4::component(pub)]
impl SimpleComponent for ActiveWindow {
    type Init = ();
    type Input = ActiveWindowInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_css_classes: &["active-window"],
            set_spacing: 4,
            set_hexpand: true,

            gtk::Label {
                set_css_classes: &["title"],
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 40,
                set_hexpand: true,
                set_halign: gtk::Align::Start,
                #[watch]
                set_label: &model.title,
                #[watch]
                set_visible: model.has_client,
            },

            append = &icon::default(state_icons::FLOATING) -> gtk::Label {
                add_css_class: "state-icon",
                #[watch]
                set_visible: model.floating,
            },

            append = &icon::default(state_icons::FULLSCREEN) -> gtk::Label {
                add_css_class: "state-icon",
                #[watch]
                set_visible: model.fullscreen,
            },

            append = &icon::default(state_icons::MAXIMIZED) -> gtk::Label {
                add_css_class: "state-icon",
                #[watch]
                set_visible: model.maximized && !model.fullscreen,
            },

            append = &icon::default(state_icons::PINNED) -> gtk::Label {
                add_css_class: "state-icon",
                #[watch]
                set_visible: model.pinned,
            },

            append = &icon::default(state_icons::XWAYLAND) -> gtk::Label {
                add_css_class: "state-icon",
                #[watch]
                set_visible: model.xwayland,
            },
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::HYPR.subscribe_optional(sender.input_sender(), |state| {
            Some(ActiveWindowInput::Update(state.clone()))
        });
        let initial = state::HYPR.read().clone();

        let mut model = ActiveWindow {
            title: String::new(),
            has_client: false,
            floating: false,
            fullscreen: false,
            maximized: false,
            pinned: false,
            xwayland: false,
        };
        model.apply_state(&initial);

        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            ActiveWindowInput::Update(state) => self.apply_state(&state),
        }
    }
}

impl ActiveWindow {
    fn apply_state(&mut self, state: &HyprState) {
        if let Some(client) = &state.active_window {
            self.title = client.title.clone();
            self.has_client = true;
            self.floating = client.floating;
            self.fullscreen = client.fullscreen;
            self.maximized = client.maximized;
            self.pinned = client.pinned;
            self.xwayland = client.xwayland;
        } else {
            self.title = String::new();
            self.has_client = false;
            self.floating = false;
            self.fullscreen = false;
            self.maximized = false;
            self.pinned = false;
            self.xwayland = false;
        }
    }
}

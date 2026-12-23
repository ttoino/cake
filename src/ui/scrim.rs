//! Scrim overlay: an invisible full-screen layer surface that absorbs pointer
//! clicks outside the sidebar or popup and dismisses the active route.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::popup::RouteHandle;
use crate::ui::windows;

const SCRIM_CSS_CLASS: &str = "scrim";

/// Messages the scrim accepts.
#[derive(Debug)]
pub enum ScrimInput {
    Show,
    Hide,
}

/// Scrim state.
pub struct Scrim {
    visible: bool,
    route: RouteHandle,
}

#[relm4::component(pub)]
impl SimpleComponent for Scrim {
    type Init = RouteHandle;
    type Input = ScrimInput;
    type Output = ();

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &[SCRIM_CSS_CLASS],
            #[watch]
            set_visible: model.visible,

            add_controller = gtk::GestureClick {
                connect_pressed[route = model.route.clone()] => move |_, _, _, _| {
                    route.dismiss_popup();
                    route.close_sidebar();
                },
            },
        }
    }

    fn init(
        route: Self::Init,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_scrim(&root);
        let model = Scrim {
            visible: false,
            route,
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            ScrimInput::Show => self.visible = true,
            ScrimInput::Hide => self.visible = false,
        }
    }
}

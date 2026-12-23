//! Run popup component: a full-screen overlay with a search bar and a filtered
//! list of applications from `.desktop` files.

use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::launcher;
use crate::ui::windows;

/// Messages the run popup accepts.
#[derive(Debug)]
pub enum RunPopupInput {
    Show,
    Hide,
    QueryChanged(String),
    Launch(String),
}

/// Messages the run popup emits.
#[derive(Debug)]
pub enum RunPopupOutput {
    Dismissed,
}

/// Run popup state.
pub struct RunPopup {
    visible: bool,
    apps: Vec<launcher::AppEntry>,
    list: gtk::Box,
    entry: gtk::Entry,
}

#[relm4::component(pub)]
impl SimpleComponent for RunPopup {
    type Init = ();
    type Input = RunPopupInput;
    type Output = RunPopupOutput;

    view! {
        root = gtk::ApplicationWindow {
            set_css_classes: &["popup-overlay"],
            #[watch]
            set_visible: model.visible,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Start,
                set_spacing: 0,
                set_margin_top: 120,

                #[name(entry)]
                gtk::Entry {
                    set_placeholder_text: Some("Search apps…"),
                    set_css_classes: &["run-entry"],
                    connect_changed[sender] => move |e| {
                        sender.input(RunPopupInput::QueryChanged(e.text().to_string()));
                    },
                },

                gtk::Separator {
                    set_orientation: gtk::Orientation::Horizontal,
                },

                gtk::ScrolledWindow {
                    set_hscrollbar_policy: gtk::PolicyType::Never,
                    set_vscrollbar_policy: gtk::PolicyType::Automatic,
                    set_min_content_height: 400,
                    set_max_content_height: 600,

                    #[local_ref]
                    list_box -> gtk::Box,
                },
            },

            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, _| {
                    if key == gtk::gdk::Key::Escape {
                        let _ = sender.output(RunPopupOutput::Dismissed);
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
                    }
                },
            },
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        windows::setup_popup_overlay(&root);

        let apps = launcher::collect_apps();

        let list_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .css_classes(["run-list"])
            .build();

        let mut model = RunPopup {
            visible: false,
            apps,
            list: list_box.clone(),
            entry: gtk::Entry::new(),
        };

        // Render the initial list of all apps.
        model.render_list(&sender, "");

        let widgets = view_output!();
        model.entry = widgets.entry.clone();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            RunPopupInput::Show => {
                self.visible = true;
                self.entry.set_text("");
                self.entry.grab_focus();
                self.render_list(&sender, "");
            }
            RunPopupInput::Hide => {
                self.visible = false;
            }
            RunPopupInput::QueryChanged(query) => {
                self.render_list(&sender, &query);
            }
            RunPopupInput::Launch(path) => {
                if let Some(app) = self.apps.iter().find(|a| a.desktop_file_path == path) {
                    let _ = launcher::launch(app);
                }
                let _ = sender.output(RunPopupOutput::Dismissed);
            }
        }
    }
}

impl RunPopup {
    fn render_list(&self, sender: &ComponentSender<Self>, query: &str) {
        // Clear existing children.
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }

        let results = launcher::search(&self.apps, query);
        for app in results {
            let row = gtk::Box::builder()
                .orientation(gtk::Orientation::Horizontal)
                .spacing(8)
                .css_classes(["run-item"])
                .build();
            let name = gtk::Label::builder()
                .label(&app.name)
                .halign(gtk::Align::Start)
                .build();
            row.append(&name);
            row.set_can_focus(true);

            let path = app.desktop_file_path.clone();
            let s = sender.clone();
            let gesture = gtk::GestureClick::new();
            gesture.connect_released(move |_, _, _, _| {
                s.input(RunPopupInput::Launch(path.clone()));
            });
            row.add_controller(gesture);

            self.list.append(&row);
        }
    }
}

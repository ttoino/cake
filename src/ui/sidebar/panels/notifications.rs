//! Notifications sidebar panel.
//!
//! Displays a scrollable history of desktop notifications, a "Clear all"
//! button, and a "Do not disturb" toggle. Each row can be dismissed
//! individually.

use std::collections::{HashMap, HashSet};

use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender, FactoryVecDeque};
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::notify::Notification;
use crate::services::popup::RouteHandle;
use crate::state::{self, NotificationState};
use crate::ui::widgets::controls::BoundSwitch;
use crate::ui::widgets::list_section::ListSection;

/// Messages the notifications panel accepts.
#[derive(Debug)]
pub enum NotificationsPanelInput {
    /// Replace the displayed history and DND state.
    Update(NotificationState),
    /// A row requested to close a notification.
    CloseRow(u32),
    Clear,
}

/// Messages a notification row accepts.
#[derive(Debug)]
pub enum NotificationRowInput {
    Update(Notification),
}

/// Messages a notification row emits.
#[derive(Debug)]
pub enum NotificationRowOutput {
    Close(u32),
}

/// A single notification history row.
pub struct NotificationRow {
    notification: Notification,
}

#[relm4::factory(pub)]
impl FactoryComponent for NotificationRow {
    type Init = Notification;
    type Input = NotificationRowInput;
    type Output = NotificationRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Horizontal,
            set_spacing: 12,
            set_css_classes: &["notification-row"],
            set_margin_top: 8,
            set_margin_bottom: 8,
            set_margin_start: 8,
            set_margin_end: 8,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                set_hexpand: true,

                gtk::Label {
                    set_css_classes: &["notification-app"],
                    set_halign: gtk::Align::Start,
                    #[watch]
                    set_label: &self.notification.app_name,
                },

                gtk::Label {
                    set_css_classes: &["notification-summary"],
                    set_halign: gtk::Align::Start,
                    set_wrap: true,
                    #[watch]
                    set_label: &self.notification.summary,
                },

                gtk::Label {
                    set_css_classes: &["notification-body"],
                    set_halign: gtk::Align::Start,
                    set_wrap: true,
                    #[watch]
                    set_label: &self.notification.body,
                },
            },

            gtk::Button {
                set_valign: gtk::Align::Center,
                set_css_classes: &["icon-button"],
                set_icon_name: "window-close-symbolic",
                connect_clicked[sender, id = self.notification.id] => move |_| {
                    let _ = sender.output(NotificationRowOutput::Close(id));
                }
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self { notification: init }
    }

    fn update(&mut self, msg: Self::Input, _sender: FactorySender<Self>) {
        match msg {
            NotificationRowInput::Update(notification) => self.notification = notification,
        }
    }
}

/// Notifications panel state.
pub struct NotificationsPanel {
    notifications: FactoryVecDeque<NotificationRow>,
    notifications_section: ListSection,
    dnd_switch: BoundSwitch,
}

#[relm4::component(pub)]
impl SimpleComponent for NotificationsPanel {
    type Init = RouteHandle;
    type Input = NotificationsPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_css_classes: &["notifications-panel"],

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,
                set_css_classes: &["notifications-header"],

                #[local_ref]
                dnd_switch_view -> gtk::Switch {
                    set_valign: gtk::Align::Center,
                },

                gtk::Label {
                    set_halign: gtk::Align::Start,
                    set_hexpand: true,
                    set_label: "Do not disturb",
                },

                gtk::Button {
                    set_label: "Clear all",
                    connect_clicked[sender] => move |_| {
                        sender.input(NotificationsPanelInput::Clear);
                    }
                },
            },

            #[local_ref]
            notifications_section_view -> gtk::Box {},
        }
    }

    fn init(
        route: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::NOTIFICATIONS.subscribe_optional(sender.input_sender(), |state| {
            Some(NotificationsPanelInput::Update(state.clone()))
        });
        let initial = state::NOTIFICATIONS.read().clone();

        let notifications_section =
            ListSection::new(None, "No notifications", &["notification-list"]);
        let notifications = FactoryVecDeque::builder()
            .launch(notifications_section.list())
            .forward(sender.input_sender(), |output| match output {
                NotificationRowOutput::Close(id) => NotificationsPanelInput::CloseRow(id),
            });
        let dnd_switch = BoundSwitch::new(initial.dnd, move |_| {
            route.toggle_dnd();
        });
        let history_empty = initial.history.is_empty();
        let mut model = NotificationsPanel {
            notifications,
            notifications_section,
            dnd_switch,
        };
        sync_notifications(&mut model.notifications, initial.history);
        model.notifications_section.set_empty(history_empty);
        let notifications_section_view = model.notifications_section.widget().clone();
        let dnd_switch_view = model.dnd_switch.widget().clone();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            NotificationsPanelInput::Update(state) => {
                self.dnd_switch.set_active(state.dnd);
                let history_empty = state.history.is_empty();
                sync_notifications(&mut self.notifications, state.history);
                self.notifications_section.set_empty(history_empty);
            }
            NotificationsPanelInput::CloseRow(id) => state::dismiss_notification(id),
            NotificationsPanelInput::Clear => state::clear_notifications(),
        }
    }
}

fn sync_notifications(
    factory: &mut FactoryVecDeque<NotificationRow>,
    notifications: Vec<Notification>,
) {
    let mut guard = factory.guard();

    let mut existing = HashMap::<u32, usize>::new();
    for i in 0..guard.len() {
        if let Some(row) = guard.get(i) {
            existing.insert(row.notification.id, i);
        }
    }

    let mut seen = HashSet::new();
    for notification in notifications {
        seen.insert(notification.id);
        if let Some(&idx) = existing.get(&notification.id) {
            guard.send(idx, NotificationRowInput::Update(notification));
        } else {
            guard.push_back(notification);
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

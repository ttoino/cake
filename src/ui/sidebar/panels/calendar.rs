//! Calendar sidebar panel.
//!
//! Shows a month grid (`gtk::Calendar`) with event days marked, plus a list of
//! events for the selected day.

use std::collections::HashSet;

use chrono::{Datelike, Local, NaiveDate, Timelike};
use gtk::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::calendar::{CalendarEvent, CalendarState};
use crate::state;
use crate::ui::widgets::list_section::ListSection;

/// Messages the calendar panel accepts.
#[derive(Debug)]
pub enum CalendarPanelInput {
    Update(CalendarState),
    Select(NaiveDate),
    Refresh,
}

/// Calendar panel state.
pub struct CalendarPanel {
    events: Vec<CalendarEvent>,
    selected: NaiveDate,
    calendar: gtk::Calendar,
    event_list: ListSection,
}

#[relm4::component(pub)]
impl SimpleComponent for CalendarPanel {
    type Init = ();
    type Input = CalendarPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_css_classes: &["calendar-panel"],

            #[name = "calendar_widget"]
            gtk::Calendar {
                set_vexpand: false,
            },

            #[local_ref]
            event_list_view -> gtk::Box {},
        }
    }

    fn init(
        _: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::CALENDAR.subscribe_optional(sender.input_sender(), |state| {
            Some(CalendarPanelInput::Update(state.clone()))
        });
        let initial = state::CALENDAR.read().clone();

        let event_list = ListSection::new(None, "No events", &["event-list"]);

        let selected = Local::now().date_naive();
        let mut model = CalendarPanel {
            events: initial.events,
            selected,
            calendar: gtk::Calendar::new(),
            event_list,
        };
        let event_list_view = model.event_list.widget().clone();
        let widgets = view_output!();
        model.calendar = widgets.calendar_widget.clone();

        let s = sender.clone();
        widgets.calendar_widget.connect_day_selected(move |cal| {
            if let Some(date) = calendar_date(cal) {
                s.input(CalendarPanelInput::Select(date));
            }
        });

        let s = sender.clone();
        widgets.calendar_widget.connect_next_month(move |_| {
            s.input(CalendarPanelInput::Refresh);
        });

        let s = sender;
        widgets.calendar_widget.connect_prev_month(move |_| {
            s.input(CalendarPanelInput::Refresh);
        });

        refresh(&model);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            CalendarPanelInput::Update(state) => {
                self.events = state.events;
                refresh(self);
            }
            CalendarPanelInput::Select(date) => {
                self.selected = date;
                refresh(self);
            }
            CalendarPanelInput::Refresh => refresh(self),
        }
    }
}

fn calendar_date(cal: &gtk::Calendar) -> Option<NaiveDate> {
    // `gtk::Calendar::month()` is zero-based.
    let year = cal.year();
    let month = (cal.month() as u32).saturating_add(1);
    let day = cal.day() as u32;
    NaiveDate::from_ymd_opt(year, month, day)
}

fn refresh(model: &CalendarPanel) {
    let cal = &model.calendar;
    let list = model.event_list.list();

    cal.clear_marks();
    let displayed_year = cal.year();
    let displayed_month = (cal.month() as u32).saturating_add(1);

    let mut marked_days = HashSet::new();
    for event in &model.events {
        if event.date.year() == displayed_year && event.date.month() == displayed_month {
            marked_days.insert(event.date.day());
        }
    }
    for day in marked_days {
        cal.mark_day(day);
    }

    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let mut selected: Vec<&CalendarEvent> = model
        .events
        .iter()
        .filter(|e| e.date == model.selected)
        .collect();
    selected.sort_by(|a, b| {
        a.start_time
            .cmp(&b.start_time)
            .then_with(|| a.summary.cmp(&b.summary))
    });

    if selected.is_empty() {
        model.event_list.set_empty(true);
        return;
    }
    model.event_list.set_empty(false);

    for event in selected {
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(8)
            .margin_end(8)
            .build();

        let time_text = if event.all_day {
            "All day".to_string()
        } else if let Some(time) = event.start_time {
            format!("{:02}:{:02}", time.hour(), time.minute())
        } else {
            String::new()
        };

        let time_label = gtk::Label::builder()
            .label(&time_text)
            .css_classes(["event-time"])
            .width_chars(7)
            .xalign(0.0)
            .build();

        let summary_label = gtk::Label::builder()
            .label(&event.summary)
            .css_classes(["event-summary"])
            .halign(gtk::Align::Start)
            .hexpand(true)
            .wrap(true)
            .build();

        row.append(&time_label);
        row.append(&summary_label);
        list.append(&row);
    }
}

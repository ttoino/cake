//! Reusable list section with a standard header and built-in empty state.
//!
//! `ListSection` is a plain widget helper, not a Relm4 component: panels keep
//! owning their row factories or manual `ListBox` content, while headers and
//! empty states render consistently across the app.

use gtk::prelude::*;

/// Build a consistently styled empty-state label.
pub fn empty_state_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .css_classes(["empty-state"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .label(text)
        .build()
}

/// A titled list with an automatic empty state when the list has no rows.
pub struct ListSection {
    root: gtk::Box,
    list: gtk::ListBox,
    empty: gtk::Label,
}

impl ListSection {
    /// Create a section with an optional header, list CSS classes, and empty
    /// message. The list starts hidden and the empty state starts visible.
    pub fn new(title: Option<&str>, empty_text: &str, list_classes: &[&str]) -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .build();

        if let Some(title) = title {
            let header = gtk::Label::builder()
                .css_classes(["section-header"])
                .halign(gtk::Align::Start)
                .label(title)
                .build();
            root.append(&header);
        }

        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(list_classes)
            .build();
        let empty = empty_state_label(empty_text);

        root.append(&list);
        root.append(&empty);

        let section = Self { root, list, empty };
        section.set_empty(true);
        section
    }

    /// The widget to insert into a parent view.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The list widget to use as a factory parent or append rows into.
    pub fn list(&self) -> gtk::ListBox {
        self.list.clone()
    }

    /// Switch between list content and the empty state.
    pub fn set_empty(&self, empty: bool) {
        self.list.set_visible(!empty);
        self.empty.set_visible(empty);
    }

    /// Update the empty-state text, e.g. for search queries.
    pub fn set_empty_text(&self, text: &str) {
        self.empty.set_label(text);
    }
}

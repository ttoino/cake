//! Shared horizontal device row layout used by Bluetooth and Network lists.

use gtk::prelude::*;

/// Build a standard device row with an icon, name, optional status line, and
/// space for a trailing control appended by the caller.
pub fn device_row(icon: &str, icon_classes: &[&str], name: &str, status: Option<&str>) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .css_classes(["device-row"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .build();

    let icon_label = gtk::Label::builder()
        .label(icon)
        .valign(gtk::Align::Center)
        .build();
    for class in icon_classes {
        icon_label.add_css_class(class);
    }
    row.append(&icon_label);

    let text_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();

    let name = gtk::Label::builder()
        .css_classes(["device-name"])
        .label(name)
        .halign(gtk::Align::Start)
        .build();
    text_box.append(&name);

    if let Some(status) = status {
        let status = gtk::Label::builder()
            .css_classes(["device-status", "dim-label"])
            .label(status)
            .halign(gtk::Align::Start)
            .build();
        text_box.append(&status);
    }

    row.append(&text_box);
    row
}

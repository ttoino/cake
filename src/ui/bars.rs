//! Bars manager: owns one `Bar` controller per active `GdkMonitor`.
//!
//! Reacts to monitor hotplug through `Gio::ListModel` `items-changed` and each
//! `GdkMonitor`'s `invalidate` signal, closing stale bars and launching new
//! ones. Each `Bar` subscribes directly to shared state and reads its initial
//! snapshots, so no state needs to be seeded here.

use gtk::gdk;
use gtk::gdk::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
};

use crate::services::hypr;
use crate::services::notify::Notification;
use crate::services::popup::RouteHandle;
use crate::ui::bar::{self, BarInit};

/// Initialization parameters for the bars manager.
pub struct BarsInit {
    pub handle: tokio::runtime::Handle,
    pub route: RouteHandle,
    pub hypr: hypr::HyprHandle,
}

/// Messages the bars manager accepts.
#[derive(Debug)]
pub enum BarsInput {
    /// Reconcile active bars with the current GDK monitor list.
    SyncMonitors,
    /// Show a toast on every bar.
    Notify(Notification),
}

/// One bar controller and the monitor it belongs to.
struct MonitorBar {
    monitor: gdk::Monitor,
    invalidate_handler: Option<glib::SignalHandlerId>,
    controller: Controller<bar::Bar>,
}

impl MonitorBar {
    fn close(&mut self) {
        if let Some(handler) = self.invalidate_handler.take() {
            self.monitor.disconnect(handler);
        }
        self.controller.widget().close();
    }
}

/// Manages all per-monitor bar windows.
pub struct Bars {
    handle: tokio::runtime::Handle,
    route: RouteHandle,
    hypr: hypr::HyprHandle,
    monitor_list: Option<gio::ListModel>,
    monitors_handler: Option<glib::SignalHandlerId>,
    bars: Vec<MonitorBar>,
}

#[relm4::component(pub)]
impl SimpleComponent for Bars {
    type Init = BarsInit;
    type Input = BarsInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_visible: false,
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let mut model = Bars {
            handle: init.handle,
            route: init.route,
            hypr: init.hypr,
            monitor_list: None,
            monitors_handler: None,
            bars: Vec::new(),
        };

        if let Some(display) = gdk::Display::default() {
            let monitor_list = display.monitors();
            let input = sender.input_sender().clone();
            let handler = monitor_list.connect_items_changed(move |_, _, _, _| {
                let _ = input.send(BarsInput::SyncMonitors);
            });
            model.monitor_list = Some(monitor_list);
            model.monitors_handler = Some(handler);
            model.sync_monitors(&sender);
        } else {
            tracing::warn!("no GDK display; no bars created");
        }

        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            BarsInput::SyncMonitors => self.sync_monitors(&sender),
            BarsInput::Notify(notification) => {
                for bar in &self.bars {
                    let _ = bar
                        .controller
                        .sender()
                        .send(bar::BarInput::Notify(notification.clone()));
                }
            }
        }
    }
}

impl Bars {
    fn sync_monitors(&mut self, sender: &ComponentSender<Self>) {
        let current: Vec<gdk::Monitor> = match &self.monitor_list {
            Some(list) => list
                .iter::<gdk::Monitor>()
                .filter_map(|m| m.ok())
                .filter(|m| m.is_valid())
                .collect(),
            None => Vec::new(),
        };
        let existing: Vec<gdk::Monitor> = self.bars.iter().map(|bar| bar.monitor.clone()).collect();
        let (keep, added) = split_monitors(&current, &existing);

        let old_bars = std::mem::take(&mut self.bars);
        for (mut bar, keep_bar) in old_bars.into_iter().zip(keep) {
            if keep_bar {
                self.bars.push(bar);
            } else {
                tracing::debug!("closed bar for removed monitor");
                bar.close();
            }
        }

        for monitor in added {
            self.add_bar(monitor, sender);
        }
    }

    fn add_bar(&mut self, monitor: gdk::Monitor, sender: &ComponentSender<Self>) {
        let controller = bar::Bar::builder()
            .launch(BarInit {
                handle: self.handle.clone(),
                monitor: monitor.clone(),
                route: self.route.clone(),
                hypr: self.hypr.clone(),
            })
            .detach();

        let mut bar = MonitorBar {
            monitor,
            invalidate_handler: None,
            controller,
        };
        let input = sender.input_sender().clone();
        let handler = bar.monitor.connect_invalidate(move |_| {
            let _ = input.send(BarsInput::SyncMonitors);
        });
        bar.invalidate_handler = Some(handler);
        tracing::debug!("created bar for monitor");
        self.bars.push(bar);
    }
}

impl Drop for Bars {
    fn drop(&mut self) {
        if let Some(handler) = self.monitors_handler.take()
            && let Some(list) = &self.monitor_list
        {
            list.disconnect(handler);
        }
        for bar in &mut self.bars {
            bar.close();
        }
    }
}

/// Split current monitors into keep/remove flags for existing bars and new
/// monitors to launch. Kept pure so hotplug reconciliation is unit-testable.
fn split_monitors<M: PartialEq + Clone>(current: &[M], existing: &[M]) -> (Vec<bool>, Vec<M>) {
    let keep = existing.iter().map(|m| current.contains(m)).collect();
    let added = current
        .iter()
        .filter(|m| !existing.contains(m))
        .cloned()
        .collect();
    (keep, added)
}

#[cfg(test)]
mod tests {
    use super::split_monitors;

    #[test]
    fn keeps_existing_bars_and_adds_new_monitors() {
        let (keep, added) = split_monitors(&[1, 2], &[1]);
        assert_eq!(keep, vec![true]);
        assert_eq!(added, vec![2]);
    }

    #[test]
    fn removes_bars_for_missing_monitors() {
        let (keep, added) = split_monitors(&[2], &[1, 2]);
        assert_eq!(keep, vec![false, true]);
        assert!(added.is_empty());
    }

    #[test]
    fn removes_all_bars_when_no_monitors_remain() {
        let (keep, added): (Vec<bool>, Vec<i32>) = split_monitors(&[], &[1, 2]);
        assert_eq!(keep, vec![false, false]);
        assert!(added.is_empty());
    }
}

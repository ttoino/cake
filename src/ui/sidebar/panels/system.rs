//! System sidebar panel.
//!
//! Displays battery, CPU, RAM, disk, GPU, fan, temperature, hostname and uptime
//! information from the unified system service. Rows are kept in a factory and
//! updated in place instead of rebuilding the whole panel every second.

use std::collections::{HashMap, HashSet};

use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender, FactoryVecDeque};
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::services::popup::{PopupName, RouteHandle};
use crate::services::system::SystemState;
use crate::state;
use crate::theme::icons;
use crate::ui::widgets::list_section::ListSection;

/// Messages the system panel accepts.
#[derive(Debug)]
pub enum SystemPanelInput {
    Update(SystemState),
}

/// A single system panel row.
#[derive(Clone, Debug)]
pub enum SystemRowData {
    Battery {
        percentage: i32,
        charging: bool,
        detail: String,
    },
    Progress {
        key: String,
        icon: &'static str,
        title: String,
        fraction: f64,
    },
    Info {
        key: String,
        icon: &'static str,
        title: String,
    },
}

impl SystemRowData {
    fn id(&self) -> String {
        match self {
            SystemRowData::Battery { .. } => "battery".to_string(),
            SystemRowData::Progress { key, .. } => key.clone(),
            SystemRowData::Info { key, .. } => key.clone(),
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            SystemRowData::Battery { charging, .. } => {
                if *charging {
                    icons::BATTERY_CHARGING
                } else {
                    icons::BATTERY
                }
            }
            SystemRowData::Progress { icon, .. } => icon,
            SystemRowData::Info { icon, .. } => icon,
        }
    }

    fn icon_classes(&self) -> &'static [&'static str] {
        match self {
            SystemRowData::Battery { percentage, .. } => battery_icon_classes(*percentage),
            _ => &["icon"],
        }
    }

    fn title(&self) -> &str {
        match self {
            SystemRowData::Battery { detail, .. } => detail,
            SystemRowData::Progress { title, .. } => title,
            SystemRowData::Info { title, .. } => title,
        }
    }

    fn fraction(&self) -> f64 {
        match self {
            SystemRowData::Progress { fraction, .. } => fraction.clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    fn has_fraction(&self) -> bool {
        matches!(self, SystemRowData::Progress { .. })
    }
}

fn battery_icon_classes(percentage: i32) -> &'static [&'static str] {
    match (percentage.clamp(0, 100) / 10) * 10 {
        0 => &["meterial-icon", "pgrs-0"],
        10 => &["meterial-icon", "pgrs-10"],
        20 => &["meterial-icon", "pgrs-20"],
        30 => &["meterial-icon", "pgrs-30"],
        40 => &["meterial-icon", "pgrs-40"],
        50 => &["meterial-icon", "pgrs-50"],
        60 => &["meterial-icon", "pgrs-60"],
        70 => &["meterial-icon", "pgrs-70"],
        80 => &["meterial-icon", "pgrs-80"],
        90 => &["meterial-icon", "pgrs-90"],
        _ => &["meterial-icon", "pgrs-100"],
    }
}

/// Messages a system row accepts.
#[derive(Debug)]
pub enum SystemRowInput {
    Update(SystemRowData),
}

pub struct SystemRow {
    data: SystemRowData,
}

#[relm4::factory(pub)]
impl FactoryComponent for SystemRow {
    type Init = SystemRowData;
    type Input = SystemRowInput;
    type Output = ();
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Horizontal,
            set_spacing: 12,
            set_css_classes: &["system-row"],

            gtk::Label {
                set_css_classes: &self.data.icon_classes(),
                set_label: self.data.icon(),
                set_valign: gtk::Align::Center,
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 4,
                set_hexpand: true,
                set_valign: gtk::Align::Center,

                gtk::Label {
                    set_css_classes: &["system-row-title"],
                    set_halign: gtk::Align::Start,
                    set_hexpand: true,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                    #[watch]
                    set_label: self.data.title(),
                    #[watch]
                    set_tooltip_text: Some(self.data.title()),
                },

                gtk::ProgressBar {
                    set_css_classes: &["system-progress"],
                    #[watch]
                    set_fraction: self.data.fraction(),
                    #[watch]
                    set_visible: self.data.has_fraction(),
                },
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self { data: init }
    }

    fn update(&mut self, msg: Self::Input, _sender: FactorySender<Self>) {
        match msg {
            SystemRowInput::Update(data) => self.data = data,
        }
    }
}

/// System panel state.
pub struct SystemPanel {
    route: RouteHandle,
    rows: FactoryVecDeque<SystemRow>,
    rows_section: ListSection,
}

#[relm4::component(pub)]
impl SimpleComponent for SystemPanel {
    type Init = RouteHandle;
    type Input = SystemPanelInput;
    type Output = ();

    view! {
        root = gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 12,
            set_css_classes: &["system-panel"],

            #[local_ref]
            rows_section_view -> gtk::Box {},

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,
                set_css_classes: &["system-actions"],

                gtk::Button {
                    set_hexpand: true,
                    connect_clicked[route = model.route.clone()] => move |_| {
                        route.show_popup(PopupName::Power);
                    },
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_spacing: 8,
                        gtk::Label {
                            set_css_classes: &["icon"],
                            set_label: icons::POWER,
                        },
                        gtk::Label {
                            set_label: "Power",
                        },
                    }
                },

                gtk::Button {
                    set_hexpand: true,
                    connect_clicked[route = model.route.clone()] => move |_| {
                        route.show_popup(PopupName::Run);
                    },
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_spacing: 8,
                        gtk::Label {
                            set_css_classes: &["icon"],
                            set_label: icons::RUN,
                        },
                        gtk::Label {
                            set_label: "Run",
                        },
                    }
                },
            },
        }
    }

    fn init(
        route: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        state::SYSTEM.subscribe_optional(sender.input_sender(), |state| {
            Some(SystemPanelInput::Update(state.clone()))
        });
        let initial = state::SYSTEM.read().clone();

        let rows_section = ListSection::new(None, "No system data", &["system-rows"]);
        let rows = FactoryVecDeque::builder()
            .launch(rows_section.list())
            .detach();
        let mut model = SystemPanel {
            route,
            rows,
            rows_section,
        };
        let initial_rows = build_rows(&initial);
        let rows_empty = initial_rows.is_empty();
        sync_rows(&mut model.rows, initial_rows);
        model.rows_section.set_empty(rows_empty);
        let rows_section_view = model.rows_section.widget().clone();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            SystemPanelInput::Update(state) => {
                let rows = build_rows(&state);
                let rows_empty = rows.is_empty();
                sync_rows(&mut self.rows, rows);
                self.rows_section.set_empty(rows_empty);
            }
        }
    }
}

fn build_rows(state: &SystemState) -> Vec<SystemRowData> {
    let mut rows = Vec::new();

    if state.battery.present {
        let percentage = (state.battery.percentage * 100.0).round() as i32;
        let status = if state.battery.charging {
            "Charging"
        } else {
            "Discharging"
        };
        let mut detail = format!("Battery  {percentage}%  {status}");
        if let Some(end) = state.battery.charge_end_threshold {
            detail.push_str(&format!("  ·  Limit {end}%"));
        }
        if let Some(start) = state.battery.charge_start_threshold {
            detail.push_str(&format!("  ·  Start {start}%"));
        }
        rows.push(SystemRowData::Battery {
            percentage,
            charging: state.battery.charging,
            detail,
        });
    }

    rows.push(SystemRowData::Progress {
        key: "cpu".to_string(),
        icon: icons::CPU,
        title: format!("CPU  {:.0}%", state.cpu_usage),
        fraction: f64::from(state.cpu_usage) / 100.0,
    });

    let ram_fraction = f64::from(state.ram_usage) / 100.0;
    rows.push(SystemRowData::Progress {
        key: "ram".to_string(),
        icon: icons::RAM,
        title: format!(
            "RAM  {:.1} / {:.1} GB  ({:.0}%)",
            state.ram_total_gb as f64 * ram_fraction,
            state.ram_total_gb,
            state.ram_usage
        ),
        fraction: ram_fraction,
    });

    for disk in &state.disks {
        let fraction = if disk.total_gb > 0.0 {
            (f64::from(disk.used_gb) / f64::from(disk.total_gb)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        rows.push(SystemRowData::Progress {
            key: format!("disk:{}", disk.mount),
            icon: icons::STORAGE,
            title: format!(
                "{}  {:.1} / {:.1} GB",
                disk.mount, disk.used_gb, disk.total_gb
            ),
            fraction,
        });
    }

    for (i, gpu) in state.gpus.iter().enumerate() {
        let mut parts = vec![gpu.name.clone()];
        if let Some(usage) = gpu.usage {
            parts.push(format!("{usage:.0}%"));
        }
        if let Some(temp) = gpu.temp_c {
            parts.push(format!("{temp:.0}°C"));
        }
        let title = parts.join("  ");
        let fraction = f64::from(gpu.usage.unwrap_or(0.0)) / 100.0;
        rows.push(SystemRowData::Progress {
            key: format!("gpu:{i}"),
            icon: icons::GPU,
            title,
            fraction,
        });
    }

    for fan in &state.fans {
        rows.push(SystemRowData::Info {
            key: format!("fan:{}", fan.name),
            icon: icons::FAN,
            title: format!("{}  {} RPM", fan.name, fan.rpm),
        });
    }

    for (name, temp) in &state.temperatures {
        rows.push(SystemRowData::Info {
            key: format!("temp:{name}"),
            icon: icons::THERMOMETER,
            title: format!("{}  {:.0}°C", name, temp),
        });
    }

    if !state.hostname.is_empty() || state.uptime_seconds > 0.0 {
        let uptime = format_uptime(state.uptime_seconds);
        let title = if state.hostname.is_empty() {
            uptime
        } else if uptime.is_empty() {
            state.hostname.clone()
        } else {
            format!("{} · {}", state.hostname, uptime)
        };
        rows.push(SystemRowData::Info {
            key: "host".to_string(),
            icon: icons::COMPUTER,
            title,
        });
    }

    rows
}

fn sync_rows(factory: &mut FactoryVecDeque<SystemRow>, rows: Vec<SystemRowData>) {
    let mut guard = factory.guard();

    let mut existing = HashMap::<String, usize>::new();
    for i in 0..guard.len() {
        if let Some(row) = guard.get(i) {
            existing.insert(row.data.id(), i);
        }
    }

    let mut seen = HashSet::new();
    for data in rows {
        seen.insert(data.id());
        if let Some(&idx) = existing.get(&data.id()) {
            guard.send(idx, SystemRowInput::Update(data));
        } else {
            guard.push_back(data);
        }
    }

    let mut to_remove: Vec<usize> = existing
        .iter()
        .filter(|(id, _)| !seen.contains(*id))
        .map(|(_, &idx)| idx)
        .collect();
    to_remove.sort_unstable_by(|a, b| b.cmp(a));
    for idx in to_remove {
        guard.remove(idx);
    }
}

fn format_uptime(seconds: f64) -> String {
    let secs = seconds as u64;
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;

    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

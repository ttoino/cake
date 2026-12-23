//! M3 toggle icon button data: workspace occupancy state + output message
//! type. The `FactoryComponent` impl lives in the binary (`main.rs`) because
//! the relm4 macro generates a private `Widgets` associated type that can't
//! leak through a public trait impl in a library.

/// What the workspace row shows for occupancy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occupancy {
    /// No clients.
    Empty,
    /// Has clients but not focused.
    Occupied,
    /// Currently focused workspace.
    Active,
}

impl Occupancy {
    /// Pick the Material Symbols radio-button glyph for this state.
    pub fn icon_codepoint(self) -> &'static str {
        match self {
            Occupancy::Empty => crate::theme::icons::RADIO_BUTTON_UNCHECKED,
            Occupancy::Occupied => crate::theme::icons::RADIO_BUTTON_PARTIAL,
            Occupancy::Active => crate::theme::icons::RADIO_BUTTON_CHECKED,
        }
    }

    /// CSS classes for the button.
    pub fn classes(self) -> &'static [&'static str] {
        match self {
            Occupancy::Empty => &["ws"],
            Occupancy::Occupied => &["ws", "occupied"],
            Occupancy::Active => &["ws", "active"],
        }
    }
}

#[derive(Debug)]
pub enum WorkspaceOutput {
    Click(i32),
}

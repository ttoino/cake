//! Material/Meterial Symbols icon label. Renders a font codepoint with the
//! given CSS classes. The font family and axis rules are defined globally by
//! [`theme::css`] so the icon label only needs CSS classes.

/// Build a `gtk::Label` configured as an icon with explicit CSS classes.
pub fn default_label(label: &str, classes: &[String]) -> gtk::Label {
    gtk::Label::builder()
        .css_classes(classes.to_vec())
        .label(label)
        .build()
}

/// Build a `gtk::Label` configured as a Material Symbols icon.
///
/// `codepoint` is a single-glyph string (e.g. [`theme::icons::POWER`]).
/// The remaining args control the variable-font axes via CSS classes.
pub fn new(
    codepoint: &str,
    fill: Option<f32>,
    weight: Option<f32>,
    grade: Option<f32>,
    optical_size: Option<f32>,
) -> gtk::Label {
    let fill = fill.unwrap_or(0.0);
    let weight = weight.unwrap_or(400.0);
    let grade = grade.unwrap_or(0.0);
    let opsz = optical_size.unwrap_or(40.0);

    let classes = [
        "icon".to_string(),
        format!("icon-fill-{}", fill as i32),
        format!("icon-weight-{}", weight as i32),
        format!("icon-grade-{}", grade as i32),
        format!("icon-opsz-{}", opsz as i32),
    ];

    default_label(codepoint, &classes)
}

/// Convenience: default axes (fill=0, weight=400, grade=0, opsz=40).
pub fn default(codepoint: &str) -> gtk::Label {
    new(codepoint, None, None, None, None)
}

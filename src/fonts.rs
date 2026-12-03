//! Font families per OS: Segoe UI Variable on Windows, the system UI font elsewhere.

pub struct Fonts {
    /// body text family; empty means the platform default
    pub body: &'static str,
    /// battery figure family
    pub display: &'static str,
    /// battery figure weight. Slint's software renderer picks a named instance of the variable
    /// Segoe UI Variable font without applying 600 on the weight axis, so asking for the heaviest
    /// instance is what comes out closest to the semibold figures in DESIGN.md.
    pub figure_weight: i32,
}

pub fn get() -> Fonts {
    if cfg!(windows) {
        Fonts { body: "Segoe UI Variable Text", display: "Segoe UI Variable Display", figure_weight: 900 }
    } else {
        Fonts { body: "", display: "", figure_weight: 600 }
    }
}

pub fn apply(theme: &crate::Theme) {
    let f = get();
    theme.set_font(f.body.into());
    theme.set_display_font(f.display.into());
    theme.set_figure_weight(f.figure_weight);
}

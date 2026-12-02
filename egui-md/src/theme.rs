use egui::{Color32, FontId, Ui};

/// Couleurs et tailles dérivées de `egui::Style` (une fois par frame).
#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub base: f32,
    pub text: Color32,
    pub strong: Color32,
    pub weak: Color32,
    pub link: Color32,
    pub code_bg: Color32,
    pub accent: Color32,
    pub sel_fill: Color32,
    pub mono: FontId,
}

impl Theme {
    pub fn from_ui(ui: &Ui) -> Self {
        let v = ui.visuals();
        let base = ui.style().text_styles[&egui::TextStyle::Body].size;
        Theme {
            dark: v.dark_mode,
            base,
            text: v.text_color(),
            strong: v.strong_text_color(),
            weak: v.weak_text_color(),
            link: v.hyperlink_color,
            code_bg: v.extreme_bg_color,
            accent: v.selection.bg_fill,
            sel_fill: v.selection.bg_fill.gamma_multiply(0.45),
            mono: FontId::monospace(base * 0.95),
        }
    }

    pub fn heading_size(&self, level: usize) -> f32 {
        self.base * [1.9, 1.6, 1.35, 1.2, 1.1, 1.0][level.clamp(1, 6) - 1]
    }
}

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
    /// fond des blocs encadrés (code, diagrammes) : un peu plus sombre que la page en thème sombre
    pub block_bg: Color32,
    /// bordure fine des blocs encadrés et des séparateurs
    pub border: Color32,
}

/// Taille par défaut du texte normal de l'éditeur (celle de Claude, voir `MarkdownEditor::set_text_size`) ; titres et
/// code en sont des multiples.
pub const TEXT_SIZE: f32 = 15.0;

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
            // en clair, un voile noir léger : l'`extreme_bg_color` d'un hôte peut être translucide ou foncé (finder-rs)
            code_bg: if v.dark_mode { v.extreme_bg_color } else { Color32::from_black_alpha(14) },
            accent: v.selection.bg_fill,
            sel_fill: v.selection.bg_fill.gamma_multiply(0.45),
            mono: FontId::monospace(base * 0.87),
            block_bg: if v.dark_mode { lerp(v.panel_fill, v.extreme_bg_color, 0.35) } else { Color32::from_black_alpha(8) },
            border: v.weak_text_color().gamma_multiply(0.3),
        }
    }

    pub fn heading_size(&self, level: usize) -> f32 {
        self.base * [1.8, 1.43, 1.15, 1.05, 1.0, 1.0][level.clamp(1, 6) - 1]
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

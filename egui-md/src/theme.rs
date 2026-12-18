use std::rc::Rc;

use egui::{Color32, FontFamily, FontId, Ui};

use crate::fonts::Families;
use crate::stylesheet::{StyleSheet, TextFonts, Weight};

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
    pub sheet: Rc<StyleSheet>,
    /// empreinte de la feuille (clé des caches)
    pub sheet_key: u64,
    /// familles du vrai gras / italique (feuille `Bundled` et familles déclarées), sinon police de l'hôte
    pub fonts: Option<Rc<Families>>,
    /// contexte (mesure du texte hors d'un `Ui`)
    pub ctx: egui::Context,
}

/// Taille par défaut du texte normal de l'éditeur (celle de Claude, voir `MarkdownEditor::set_text_size`) ; titres et
/// code en sont des multiples.
pub const TEXT_SIZE: f32 = 15.0;

impl Theme {
    pub fn from_ui(ui: &Ui) -> Self {
        thread_local!(static DEFAULT: Rc<StyleSheet> = Rc::new(StyleSheet::default()));
        Self::with_sheet(ui, DEFAULT.with(Rc::clone))
    }

    pub fn with_sheet(ui: &Ui, sheet: Rc<StyleSheet>) -> Self {
        let v = ui.visuals();
        let base = ui.style().text_styles[&egui::TextStyle::Body].size;
        let mut th = Theme {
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
            mono: FontId::monospace(base * sheet.code_block_scale),
            block_bg: if v.dark_mode { lerp(v.panel_fill, v.extreme_bg_color, 0.35) } else { Color32::from_black_alpha(8) },
            border: v.weak_text_color().gamma_multiply(0.3),
            fonts: match sheet.fonts {
                TextFonts::Bundled => Families::of(ui.ctx()).map(Rc::new),
                TextFonts::Host => None,
            },
            sheet_key: 0,
            ctx: ui.ctx().clone(),
            sheet,
        };
        // les polices arrivent une frame après leur déclaration : leur présence change aussi la mise en page
        th.sheet_key = th.sheet.key() ^ th.fonts.as_ref().map_or(0, |f| f.key | 1);
        th
    }

    /// Police d'un texte proportionnel de taille `size`, d'une graisse donnée, en italique ou non. Renvoie aussi
    /// s'il faut encore incliner les glyphes (italique simulé : police de l'hôte, ou gras italique).
    pub fn text_font(&self, size: f32, weight: Weight, italic: bool) -> (FontId, bool) {
        let Some(f) = &self.fonts else {
            return (FontId::proportional(size), italic);
        };
        let family: &FontFamily = match (weight, italic) {
            (Weight::Bold, _) => &f.bold,
            (Weight::SemiBold, _) => &f.semibold,
            (Weight::Regular, true) => &f.italic,
            (Weight::Regular, false) => &f.regular,
        };
        (FontId::new(size, family.clone()), italic && weight != Weight::Regular)
    }

    /// Vrai si le gras a sa propre police (sinon il n'est qu'une couleur plus contrastée).
    pub fn real_bold(&self) -> bool {
        self.fonts.is_some()
    }

    pub fn heading_size(&self, level: usize) -> f32 {
        self.base * self.sheet.heading_scale(level)
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

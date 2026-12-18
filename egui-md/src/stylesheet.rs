//! Feuille de style de l'éditeur : tailles et graisses du texte, rendu des citations, des admonitions, du
//! frontmatter et des chevrons de repli.
//!
//! Deux feuilles toutes faites : [`StyleSheet::egui_md`] (par défaut) et [`StyleSheet::rustidian`] (d'après
//! l'éditeur Rustidian, proche d'Obsidian). Chaque réglage est un champ public : on part d'une feuille et on en
//! change une partie, par exemple les admonitions en carte de Rustidian dans la feuille egui-md :
//!
//! ```
//! use egui_md::{CalloutLook, StyleSheet};
//! let mut sheet = StyleSheet::egui_md();
//! sheet.callout.look = CalloutLook::Card;
//! # let mut editor = egui_md::MarkdownEditor::new("");
//! editor.set_style_sheet(sheet);
//! ```

use egui::Color32;

/// Polices du texte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextFonts {
    /// Les familles de [`crate::fonts`] (Inter avec la feature `fonts`) : vrai gras, vrai italique.
    /// Sans elles, comme [`TextFonts::Host`].
    Bundled,
    /// La police proportionnelle de l'hôte : le gras est une couleur plus contrastée, l'italique est simulé.
    Host,
}

/// Graisse d'un texte (avec [`TextFonts::Bundled`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

/// Couleur de la barre des citations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuoteBar {
    /// grise, discrète (egui-md)
    Muted,
    /// couleur d'accent de l'hôte (liens), comme Rustidian
    Accent,
}

/// Citations `> …`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuoteStyle {
    /// retrait du texte par niveau de citation
    pub indent: f32,
    /// épaisseur de la barre
    pub bar_width: f32,
    pub bar: QuoteBar,
}

/// Rendu des admonitions `> [!type] titre`. Dans les deux rendus, une admonition contient des blocs (code
/// coloré, listes, citations…) et se replie au chevron.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalloutLook {
    /// fond teinté et barre de couleur à gauche (egui-md)
    Bar,
    /// carte arrondie teintée, icône et titre colorés, sans barre (Rustidian / Obsidian)
    Card,
}

/// Couleurs des types d'admonitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalloutPalette {
    /// couleurs Material (egui-md)
    Material,
    /// couleurs d'Obsidian, différentes en thème clair et sombre (Rustidian)
    Obsidian,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalloutStyle {
    pub look: CalloutLook,
    pub palette: CalloutPalette,
    /// opacité du fond (0 à 1)
    pub fill: f32,
    /// rayon des coins de la carte ([`CalloutLook::Card`])
    pub radius: f32,
}

/// Rendu du panneau « Propriétés » du frontmatter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropertiesLook {
    /// lignes « nom | valeur » sans titre, trait fin dessous, pastilles grises à chasse fixe (egui-md)
    Lines,
    /// titre « Propriétés » qui replie le panneau, icône du type devant chaque nom, étiquettes teintées de
    /// l'accent (Rustidian / Obsidian)
    Grid,
}

/// Côté des chevrons de repli des titres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FoldSide {
    /// dans la marge de gauche, devant le titre (Rustidian / Obsidian)
    Left,
    /// à droite de la colonne (egui-md : la marge de gauche reste au sommaire flottant)
    Right,
}

/// Feuille de style de l'éditeur (voir le module).
#[derive(Clone, Debug, PartialEq)]
pub struct StyleSheet {
    pub fonts: TextFonts,
    /// taille des titres H1 à H6, en multiple de la taille du texte
    pub heading_scale: [f32; 6],
    /// graisse des titres H1 à H6
    pub heading_weight: [Weight; 6],
    /// graisse de `**gras**`
    pub bold_weight: Weight,
    /// taille des blocs de code, en multiple de la taille du texte
    pub code_block_scale: f32,
    /// taille du `code` dans le texte, en multiple de la taille de la ligne
    pub inline_code_scale: f32,
    pub quote: QuoteStyle,
    pub callout: CalloutStyle,
    pub properties: PropertiesLook,
    pub fold_side: FoldSide,
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self::egui_md()
    }
}

impl StyleSheet {
    /// Le rendu d'egui-md : titres modérés, citations grises, admonitions à barre, propriétés en lignes.
    pub fn egui_md() -> Self {
        StyleSheet {
            fonts: TextFonts::Bundled,
            heading_scale: [1.8, 1.43, 1.15, 1.05, 1.0, 1.0],
            heading_weight: [Weight::Bold, Weight::Bold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold],
            bold_weight: Weight::Bold,
            code_block_scale: 0.87,
            inline_code_scale: 0.92,
            quote: QuoteStyle { indent: 18.0, bar_width: 3.0, bar: QuoteBar::Muted },
            callout: CalloutStyle { look: CalloutLook::Bar, palette: CalloutPalette::Material, fill: 0.12, radius: 0.0 },
            properties: PropertiesLook::Lines,
            fold_side: FoldSide::Right,
        }
    }

    /// Le rendu de Rustidian (proche d'Obsidian) : titres plus grands (H1 gras, les autres demi-gras), citations à
    /// fine barre d'accent, admonitions en carte, panneau « Propriétés » à icônes, chevrons de repli à gauche.
    pub fn rustidian() -> Self {
        // tailles de Rustidian pour un texte de 18 px : 32,436 / 28,836 / 25,632 / 22,788 ; code 16 et 15,75
        StyleSheet {
            fonts: TextFonts::Bundled,
            heading_scale: [1.802, 1.602, 1.424, 1.266, 1.266, 1.266],
            heading_weight: [Weight::Bold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold],
            bold_weight: Weight::SemiBold,
            code_block_scale: 0.875,
            inline_code_scale: 0.889,
            quote: QuoteStyle { indent: 17.0, bar_width: 2.0, bar: QuoteBar::Accent },
            callout: CalloutStyle { look: CalloutLook::Card, palette: CalloutPalette::Obsidian, fill: 0.102, radius: 7.0 },
            properties: PropertiesLook::Grid,
            fold_side: FoldSide::Left,
        }
    }

    /// Les feuilles toutes faites, avec leur nom (pour un menu de l'hôte).
    pub fn presets() -> [(&'static str, StyleSheet); 2] {
        [("egui-md", Self::egui_md()), ("Rustidian", Self::rustidian())]
    }

    /// Empreinte de la feuille (clé des caches de mise en page).
    pub(crate) fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{self:?}").hash(&mut h);
        h.finish()
    }

    pub(crate) fn heading_scale(&self, level: usize) -> f32 {
        self.heading_scale[level.clamp(1, 6) - 1]
    }

    pub(crate) fn heading_weight(&self, level: usize) -> Weight {
        self.heading_weight[level.clamp(1, 6) - 1]
    }

    /// Couleur d'un type d'admonition.
    pub(crate) fn callout_color(&self, ty: &str, dark: bool) -> Color32 {
        match self.callout.palette {
            CalloutPalette::Material => crate::style::callout_style(ty).0,
            CalloutPalette::Obsidian => obsidian_color(ty, dark),
        }
    }
}

/// Couleurs des admonitions d'Obsidian (mesurées par Rustidian, `callout_ui.rs`).
fn obsidian_color(ty: &str, dark: bool) -> Color32 {
    let (r, g, b) = match (callout_kind(ty), dark) {
        (Kind::Note, true) => (2, 122, 255),
        (Kind::Note, false) => (8, 109, 221),
        (Kind::Tip, true) => (83, 223, 221),
        (Kind::Tip, false) => (0, 191, 188),
        (Kind::Success, true) => (68, 207, 110),
        (Kind::Success, false) => (8, 185, 78),
        (Kind::Warning, true) => (233, 151, 63),
        (Kind::Warning, false) => (236, 117, 0),
        (Kind::Danger, true) => (251, 70, 76),
        (Kind::Danger, false) => (233, 49, 71),
        (Kind::Example, true) => (168, 130, 255),
        (Kind::Example, false) => (120, 82, 238),
        (Kind::Quote, _) => (158, 158, 158),
    };
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Note,
    Tip,
    Success,
    Warning,
    Danger,
    Example,
    Quote,
}

/// Familles de couleurs d'Obsidian (note, info et à faire partagent le bleu, etc.).
fn callout_kind(ty: &str) -> Kind {
    match ty.to_lowercase().as_str() {
        "abstract" | "summary" | "tldr" | "tip" | "hint" | "important" => Kind::Tip,
        "success" | "check" | "done" => Kind::Success,
        "question" | "help" | "faq" | "warning" | "caution" | "attention" => Kind::Warning,
        "failure" | "fail" | "missing" | "danger" | "error" | "bug" => Kind::Danger,
        "example" => Kind::Example,
        "quote" | "cite" => Kind::Quote,
        _ => Kind::Note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_differ_and_have_distinct_keys() {
        let (a, b) = (StyleSheet::egui_md(), StyleSheet::rustidian());
        assert_ne!(a, b);
        assert_ne!(a.key(), b.key());
        assert_eq!(StyleSheet::default(), a);
        let mut c = a.clone();
        c.callout.look = CalloutLook::Card;
        assert_ne!(c.key(), a.key());
    }

    #[test]
    fn obsidian_palette_depends_on_the_theme() {
        let s = StyleSheet::rustidian();
        assert_ne!(s.callout_color("warning", true), s.callout_color("warning", false));
        assert_eq!(s.callout_color("info", true), s.callout_color("note", true));
    }
}

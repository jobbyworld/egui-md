//! Feuille de style de l'éditeur : tailles et graisses du texte, rendu des citations
//! et des chevrons de repli.
//!
//! Deux feuilles toutes faites : [`StyleSheet::egui_md`] (par défaut) et [`StyleSheet::rustidian`] (d'après
//! l'éditeur Rustidian, proche d'Obsidian). Chaque réglage est un champ public : on part d'une feuille et on en
//! change une partie, par exemple les titres de Rustidian dans la feuille egui-md :
//!
//! ```
//! use egui_md::StyleSheet;
//! let mut sheet = StyleSheet::egui_md();
//! sheet.heading_scale = StyleSheet::rustidian().heading_scale;
//! # let mut editor = egui_md::MarkdownEditor::new("");
//! editor.set_style_sheet(sheet);
//! ```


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
    pub fold_side: FoldSide,
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self::egui_md()
    }
}

impl StyleSheet {
    /// Le rendu d'egui-md : titres modérés, citations grises.
    pub fn egui_md() -> Self {
        StyleSheet {
            fonts: TextFonts::Bundled,
            heading_scale: [1.8, 1.43, 1.15, 1.05, 1.0, 1.0],
            heading_weight: [Weight::Bold, Weight::Bold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold, Weight::SemiBold],
            bold_weight: Weight::Bold,
            code_block_scale: 0.87,
            inline_code_scale: 0.92,
            quote: QuoteStyle { indent: 18.0, bar_width: 3.0, bar: QuoteBar::Muted },
            fold_side: FoldSide::Right,
        }
    }

    /// Le rendu de Rustidian (proche d'Obsidian) : titres plus grands (H1 gras, les autres demi-gras), citations à
    /// fine barre d'accent, chevrons de repli à gauche.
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
        c.quote.bar = QuoteBar::Accent;
        assert_ne!(c.key(), a.key());
    }
}

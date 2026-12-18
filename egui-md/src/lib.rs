#![allow(deprecated)]
//! egui-md : éditeur Markdown WYSIWYG pour egui, façon Typora / Obsidian : un seul flux de texte, la
//! syntaxe s'efface hors du caret, widgets pour les images, tables, schémas, inclusions…
//!
//! ```ignore
//! let mut editor = egui_md::MarkdownEditor::new("# Titre\n\nTexte\n");
//! // dans la boucle egui :
//! let out = editor.show(ui);
//! if out.changed { save(editor.to_markdown()); }
//! ```

mod a11y;
/// Les images et fichiers collés ou déposés : enregistrer, copier, écrire le lien.
#[cfg(not(target_arch = "wasm32"))]
pub mod attach;
mod code;
mod floating_toc;
/// Polices du vrai gras et du vrai italique (Inter avec la feature `fonts`).
pub mod fonts;
mod live;
mod media;
mod props;
mod style;
mod stylesheet;
#[cfg(feature = "svg-text")]
mod svgtext;
mod table;
mod theme;

pub use floating_toc::{FloatingToc, TocItem};
pub use live::{CALLOUTS, Command, MarkdownEditor, Output, plain_text};
pub use md_core::live::blocks::{BlockKind, ListBlock, ListBlockKind};
pub use md_core::live::syntax::MentionScope;
pub use md_core::live::taskdraft::{Repeat, RepeatUnit, TaskDraft};
pub use md_core::live::tasks::{Field as TaskField, Priority};
pub use live::model;
pub use md_core;
pub use md_core::NumberingState;
pub use props::{PropCtx, PropType, PropertyHost, TypeMap};
pub use stylesheet::{CalloutLook, CalloutPalette, CalloutStyle, FoldSide, PropertiesLook, QuoteBar, QuoteStyle, StyleSheet, TextFonts, Weight};
use std::collections::HashMap;
use std::sync::Arc;

use egui::Rect;

/// Titre positionné par [`MarkdownEditor::show_static`] (`y` relatif au début de l'`ui`).
#[derive(Debug, Clone)]
pub struct StaticHeading {
    pub level: u8,
    pub text: String,
    /// numéro affiché devant le titre (`1.2`), vide sans numérotation : `text` ne l'a pas, il reste la cible des
    /// liens `#Titre`
    pub number: String,
    pub y: f32,
    /// hauteur du texte du titre (toutes ses lignes), sans l'espace qui le suit
    pub height: f32,
}

/// Lien positionné par [`MarkdownEditor::show_static`].
#[derive(Debug, Clone)]
pub struct StaticLink {
    pub rect: Rect,
    pub url: String,
}

/// Géométrie d'un rendu statique : titres, liens, hauteur totale.
#[derive(Debug, Clone, Default)]
pub struct StaticLayout {
    pub headings: Vec<StaticHeading>,
    pub links: Vec<StaticLink>,
    pub height: f32,
}

/// Contexte donné à l'hôte pour dessiner une inclusion de format étendu (`![[vues.vues#Kanban]]`, `![[projets.base]]`…).
pub struct EmbedCtx<'a> {
    /// cible après substitution des variables, extension comprise (`dossier/taches.vues`)
    pub target: &'a str,
    /// extension en minuscules, sans le point (`vues`, `base`)
    pub ext: &'a str,
    /// partie après `#` (nom de vue, de section…)
    pub section: Option<&'a str>,
    /// fichier Markdown qui contient l'inclusion, s'il est connu (`set_document_path`)
    pub document_path: Option<&'a std::path::Path>,
    /// chemin de la cible, résolu à partir du dossier du document (ou du dossier de base)
    pub path: Option<std::path::PathBuf>,
    /// propriétés du frontmatter du document qui contient l'inclusion
    pub frontmatter: &'a [md_core::frontmatter::Entry],
    /// variables du contexte (hôte + frontmatter + héritage), utilisées pour `{nom}`
    pub vars: &'a HashMap<String, String>,
    /// l'éditeur est en lecture seule
    pub read_only: bool,
    /// largeur disponible
    pub width: f32,
    /// hauteur demandée par le lien (`![[x.vues|400]]`, `![[x.vues|auto]]`, `![[x.vues|800x400]]` : la hauteur est la
    /// seconde valeur, sinon la première)
    pub height: EmbedHeight,
    /// largeur et hauteur écrites dans le lien, en points : `|400` (largeur), `|400x300` (largeur x hauteur), `|x300`
    /// (hauteur) ; ce qui n'est pas un nombre est None
    pub size: (Option<f32>, Option<f32>),
    /// identifiant stable de cette inclusion (pour l'état propre au widget)
    pub id: egui::Id,
}

/// La hauteur que le lien d'une inclusion demande à l'hôte.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum EmbedHeight {
    /// le lien n'en dit rien : l'hôte décide
    #[default]
    Default,
    /// `|auto` : aussi haut que le contenu
    Auto,
    /// `|400` ou `|800x400` : en points
    Points(f32),
}

/// L'hôte fournit le widget des inclusions dont l'extension n'est pas Markdown (`.vues`, `.base`…).
/// L'état propre au widget (fichier ouvert, requête…) est à la charge de l'hôte (mutabilité intérieure, clé = `cx.id`).
pub trait EmbedHost {
    /// L'hôte gère-t-il cette extension (minuscules, sans point) ?
    fn handles(&self, ext: &str) -> bool;
    /// Dessine l'inclusion. Les effets (écrire un fichier, ouvrir un chemin…) sont faits par l'hôte lui-même.
    fn show(&self, ui: &mut egui::Ui, cx: &EmbedCtx<'_>);
}

/// Que faire d'un tableau, d'une image, d'un schéma ou d'un code plus large que la colonne ?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    /// réduire proportionnellement (colonnes de tableau resserrées, images et schémas mis à l'échelle, code à la ligne)
    #[default]
    Shrink,
    /// garder la taille naturelle et faire défiler horizontalement dans le bloc
    Scroll,
}

/// Blocs de premier niveau qui sortent de la colonne limitée par [`MarkdownEditor::set_max_width`]
/// et prennent toute la largeur disponible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WideBlocks {
    pub table: bool,
    pub code: bool,
    pub image: bool,
    pub mermaid: bool,
}

/// Hooks de l'application hôte pour les wikilinks `[[cible#section|alias]]`.
pub trait WikiHost {
    /// La note existe-t-elle ? `None` = inconnu (le lien reste neutre) ; `Some(false)` = lien orphelin (coloré).
    fn exists(&self, _target: &str) -> Option<bool> {
        None
    }
    /// Cibles proposées pendant la saisie de `[[requête` (déjà filtrées/triées par l'hôte).
    fn suggest(&self, _query: &str) -> Vec<String> {
        Vec::new()
    }
    /// Personnes proposées pendant la saisie de `@requête` (en plus de celles déjà mentionnées dans le texte).
    fn suggest_mentions(&self, _query: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Donne le Markdown d'une note à partir de son nom (`![[nom]]`).
pub type IncludeResolver = Arc<dyn Fn(&str) -> Option<String>>;

/// Id egui stable d'un élément partagé de l'éditeur.
pub(crate) fn gid(source: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::new(source)
}

/// Curseurs : une **main** sur ce qui se clique (boutons, cases, puces, chevrons, entrées de menu…), le **I** sur ce
/// qui se saisit (les champs le mettent eux-mêmes). À appeler en fin de frame, après les widgets ;
/// [`MarkdownEditor::show`] le fait. Ne change que le curseur par défaut (la flèche) : un curseur choisi par un widget
/// (texte, redimensionnement…) reste.
pub fn hand_over_clickables(ctx: &egui::Context) {
    if ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default || ctx.dragged_id().is_some() {
        return;
    }
    let hovered: Vec<egui::Id> = ctx.interaction_snapshot(|i| i.hovered.iter().copied().collect());
    let clickable = hovered
        .into_iter()
        .filter_map(|id| ctx.read_response(id))
        // un clic seul : les zones qui se glissent aussi (champs, texte sélectionnable, la page de l'éditeur) gardent le leur
        .any(|r| r.enabled() && r.sense.senses_click() && !r.sense.senses_drag() && r.contains_pointer());
    if clickable {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Compte des vidages de l'atlas des glyphes d'egui. Quand l'atlas est plein à plus de 80 %, egui l'efface au début
/// d'une passe (ou le remplace à un `set_fonts`) et jette ses propres galleys ; ceux qu'un éditeur garde d'une frame à
/// l'autre pointent alors dans l'ancien atlas (glyphes brouillés ou absents) et doivent être refaits. Le remplissage
/// ne fait que croître entre deux vidages : une baisse en signale un.
pub(crate) fn atlas_epoch(ctx: &egui::Context) -> u64 {
    let fill = ctx.fonts(|f| f.font_atlas_fill_ratio());
    let id = egui::Id::new("egui-md-atlas-epoch");
    ctx.data_mut(|d| {
        let (last, epoch) = d.get_temp::<(f32, u64)>(id).unwrap_or((fill, 0));
        let epoch = if fill < last { epoch + 1 } else { epoch };
        d.insert_temp(id, (fill, epoch));
        epoch
    })
}

#[cfg(test)]
mod atlas_tests {
    /// Un atlas rempli au-delà de 80 % est vidé à la passe suivante : le compte change, et seulement alors.
    #[test]
    fn a_cleared_atlas_changes_the_epoch() {
        let ctx = egui::Context::default();
        let run = |fill: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if fill {
                    // des glyphes nombreux et grands, jusqu'à passer le seuil
                    let text: String = (0x4E00u32..0x4E00 + 400).filter_map(char::from_u32).chain('A'..='z').collect();
                    for size in (20..400).step_by(7) {
                        if ui.ctx().fonts(|f| f.font_atlas_fill_ratio()) > 0.85 {
                            break;
                        }
                        let job = egui::text::LayoutJob::simple(text.clone(), egui::FontId::proportional(size as f32), egui::Color32::WHITE, f32::INFINITY);
                        let _ = ui.ctx().fonts_mut(|f| f.layout_job(job));
                    }
                }
                super::atlas_epoch(ui.ctx());
            });
            out.textures_delta.clear();
        };
        run(false);
        let e0 = super::atlas_epoch(&ctx);
        run(true);
        assert_eq!(super::atlas_epoch(&ctx), e0, "le remplissage seul ne change rien");
        run(false); // egui vide l'atlas au début de cette passe
        assert!(super::atlas_epoch(&ctx) > e0, "le vidage est vu");
    }
}

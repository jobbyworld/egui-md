#![allow(deprecated)]
//! egui-md : éditeur Markdown par blocs, édition directement dans le rendu.
//!
//! ```ignore
//! let mut editor = egui_md::MarkdownEditor::new("# Titre\n\nTexte\n");
//! // dans la boucle egui :
//! let out = editor.show(ui);
//! if out.changed { save(editor.to_markdown()); }
//! ```

mod a11y;
mod blocks;
mod code;
mod media;
mod props;
mod search;
mod floating_toc;
pub use floating_toc::{FloatingToc, TocItem};
mod sections;
#[cfg(feature = "svg-text")]
mod svgtext;
mod table;
mod text;
mod theme;
mod widgets;
pub mod live;

pub use md_core;
use md_core::{BlockKind, Document};
pub use md_core::{NumberingState, OutlineEntry};
pub use props::{PropCtx, PropType, PropertyHost, TypeMap};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
pub use text::WikiLink;

use egui::{Context, Key, Modifiers, Pos2, Rect};
use theme::Theme;
use widgets::widget_id;

/// Modification d'un bloc, à appliquer après le rendu. `path` : indices depuis `doc.blocks`.
pub(crate) enum Edit {
    Source {
        path: Vec<usize>,
        new_source: String,
        /// position du curseur (caractères) dans `new_source`
        caret: usize,
    },
    /// 1re ligne d'un callout
    Header { path: Vec<usize>, header: String },
}

/// Titre positionné par [`MarkdownEditor::show_static`] (`y` relatif au début de l'`ui`).
#[derive(Debug, Clone)]
pub struct StaticHeading {
    pub level: u8,
    pub text: String,
    pub y: f32,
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

impl State {
    /// position écran du titre `rank` du bloc `block` (indice), s'il a été dessiné à cette frame
    pub(crate) fn doc_heading_y(&self, block: usize, rank: usize) -> Option<f32> {
        let id = *self.block_ids.get(block)?;
        self.heading_ys.get(&(id, rank)).copied()
    }

    /// État neuf qui garde la configuration (hôtes, dossier, options), pas l'état d'affichage.
    fn fresh(self) -> State {
        State {
            base_dir: self.base_dir,
            resolver: self.resolver,
            read_only: self.read_only,
            props: self.props,
            wiki: self.wiki,
            embed: self.embed,
            doc_path: self.doc_path,
            no_emoji: self.no_emoji,
            no_slash: self.no_slash,
            max_width: self.max_width,
            overflow_scroll: self.overflow_scroll,
            table_scroll: self.table_scroll,
            align: self.align,
            wide: self.wide,
            mermaid_theme: self.mermaid_theme,
            max_image_width: self.max_image_width,
            default_width: self.default_width,
            plain_link_click: self.plain_link_click,
            heading_numbers: self.heading_numbers,
            fold_sections: self.fold_sections,
            numbering_start: self.numbering_start,
            search: self.search,
            inherited_vars: self.inherited_vars,
            is_sub: self.is_sub,
            export: self.export,
            ..State::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    /// identifiant propre à cet éditeur (0 : pas encore attribué) : les ids des widgets en dépendent, pour que deux
    /// éditeurs affichés ensemble n'aient pas les mêmes (le focus clavier est global à egui)
    pub uid: u64,
    /// bloc dont un widget a le focus clavier
    pub focus: Option<u64>,
    /// sélection de blocs entiers (ancre, tête), indices de premier niveau
    pub sel: Option<(usize, usize)>,
    /// (id de bloc, caractère dans son source) ; `usize::MAX` = fin
    pub pending_focus: Option<(u64, usize)>,
    pub heights: HashMap<u64, f32>,
    pub rects: Vec<Rect>,
    pub galleys: HashMap<u64, Arc<egui::Galley>>,
    /// position écran du galley de chaque bloc texte
    pub gpos: HashMap<u64, Pos2>,
    /// rendu statique pour l'export (pas de cadres bruts, frontmatter masqué)
    pub export: bool,
    pub caret_line: HashMap<u64, usize>,
    /// nombre de `\n` finaux cachés par bloc (le séparateur entre blocs)
    pub tails: HashMap<u64, usize>,
    pub scroll_to: Option<usize>,
    pub drag_from: Option<usize>,
    pub link_clicked: Option<String>,
    /// callouts repliés (par id de bloc)
    pub folded: HashMap<u64, bool>,
    pub read_only: bool,
    /// un widget atomique (table…) demande à passer au bloc voisin : (id de bloc, vers le bas)
    pub nav_req: Option<(u64, bool)>,
    /// cellule de table à focaliser à la prochaine frame
    pub cell_focus: Option<egui::Id>,
    /// dernière cellule (ligne, colonne) focalisée par table
    pub cell_pos: HashMap<u64, (usize, usize)>,
    /// rendus mermaid par contenu, dernier rendu valide par bloc, blocs mermaid en édition (frame d'entrée)
    pub mermaid: HashMap<u64, media::Rendered>,
    pub mermaid_ok: HashMap<u64, u64>,
    pub mermaid_pending: std::collections::HashSet<u64>,
    pub mermaid_chan: media::MermaidChan,
    pub mermaid_editing: HashMap<u64, u64>,
    pub base_dir: Option<std::path::PathBuf>,
    pub resolver: Option<IncludeResolver>,
    /// éditeurs en lecture seule des inclusions `![[…]]`
    pub subs: HashMap<String, Box<MarkdownEditor>>,
    pub include_stack: Vec<String>,
    pub props: Option<Rc<dyn PropertyHost>>,
    /// blocs frontmatter montrés en YAML brut
    pub fm_raw: std::collections::HashSet<u64>,
    pub fm_error: Option<String>,
    pub wiki: Option<Rc<dyn WikiHost>>,
    /// wikilink suivi par un clic (`cible#section`)
    pub wikilink_clicked: Option<String>,
    /// entrée sélectionnée dans la liste d'autocomplétion `[[`
    pub wiki_sel: usize,
    /// blocs dont un lien est survolé avec Cmd (rendus inertes pour que le clic n'édite pas)
    pub link_hover: std::collections::HashSet<u64>,
    /// bloc dont le dernier appui de souris était sur un lien : seul un clic commencé sur un lien le suit (quand le bloc
    /// prend le focus, ses marqueurs s'affichent et le texte se décale : un lien peut alors se trouver sous le pointeur)
    pub press_link: Option<u64>,
    /// titres du document : (indice de bloc de premier niveau, niveau, texte) — pour les blocs `[TOC]`
    pub outline: Vec<md_core::OutlineEntry>,
    /// action demandée par la barre de format : (bloc, opération)
    pub fmt_req: Option<(u64, &'static str)>,
    /// dernière barre de format affichée : (bloc, rectangle)
    pub bar: Option<(u64, Rect)>,
    /// complétion `:emoji` désactivée
    pub no_emoji: bool,
    /// menu `/` désactivé
    pub no_slash: bool,
    /// largeur maximale de la colonne de contenu (centrée)
    pub max_width: Option<f32>,
    /// débordement : défiler dans le bloc au lieu de réduire
    pub overflow_scroll: bool,
    /// débordement propre aux tableaux (`None` : celui de `overflow_scroll`)
    pub table_scroll: Option<bool>,
    /// place de la colonne limitée par `max_width` : 0 à gauche, 0,5 au centre (défaut), 1 à droite
    pub align: Option<f32>,
    /// blocs de premier niveau dessinés dans toute la largeur, hors de la colonne
    pub wide: WideBlocks,
    /// thème des diagrammes Mermaid (`None` : suit le thème clair/sombre de l'ui)
    pub mermaid_theme: Option<String>,
    /// largeur maximale d'une image, en points
    pub max_image_width: Option<f32>,
    /// largeur de la colonne quand `max_width` n'est pas donnée
    pub default_width: Option<f32>,
    /// en lecture seule, un clic simple (sans Cmd/Ctrl) suit un lien
    pub plain_link_click: bool,
    /// numéros de section (« 1.2 ») affichés dans la marge devant les titres
    pub heading_numbers: bool,
    /// sections de titres repliables (chevron dans la marge)
    pub fold_sections: bool,
    /// titres repliés : (id du bloc texte, rang du titre dans ce bloc)
    pub folded_heads: std::collections::HashSet<(u64, usize)>,
    /// la numérotation continue celle d'un document précédent (un texte découpé en morceaux), et où elle en est à la fin
    pub numbering_start: md_core::NumberingState,
    pub numbering_end: md_core::NumberingState,
    /// numéro de section de chaque titre, recalculé à chaque frame
    pub heading_nums: HashMap<(u64, usize), String>,
    /// position écran (y) de chaque titre dessiné à cette frame
    pub heading_ys: HashMap<(u64, usize), f32>,
    /// l'identité de chaque bloc de premier niveau, à cette frame
    pub block_ids: Vec<u64>,
    /// sommaire flottant : la pastille et sa fenêtre
    pub floating_toc: bool,
    /// l'état du sommaire flottant (la fenêtre, les sections repliées, le dernier défilement)
    pub toc: floating_toc::FloatingToc,
    /// après un clic dans le sommaire flottant : le rang (dans son bloc) du titre où défiler
    pub scroll_heading: Option<usize>,
    /// lignes cachées d'un bloc texte (section repliée), et le titre replié qui les cache
    pub line_hidden: HashMap<u64, Vec<Option<(u64, usize)>>>,
    pub embed: Option<Rc<dyn EmbedHost>>,
    /// fichier Markdown édité (pour les formats étendus et les chemins relatifs)
    pub doc_path: Option<std::path::PathBuf>,
    /// propriétés du frontmatter du document affiché (contexte donné aux widgets de l'hôte)
    pub fm_entries: Vec<md_core::frontmatter::Entry>,
    pub search: search::Search,
    /// variables effectives pour `{nom}` dans les inclusions (hôte + frontmatter + contexte hérité)
    pub vars: HashMap<String, String>,
    /// variables fournies par l'hôte (ou héritées de la note englobante pour une inclusion)
    pub inherited_vars: HashMap<String, String>,
    /// éditeur d'une note incluse : les variables héritées l'emportent sur son propre frontmatter
    pub is_sub: bool,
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
}

/// Donne le Markdown d'une note à partir de son nom (`![[nom]]`).
pub type IncludeResolver = Arc<dyn Fn(&str) -> Option<String>>;

#[derive(Default, Debug, Clone)]
pub struct Output {
    /// le document a changé pendant cette frame
    pub changed: bool,
    /// lien suivi par un clic
    pub link_clicked: Option<String>,
    /// wikilink suivi par un clic : `cible` ou `cible#section`
    pub wikilink_clicked: Option<String>,
}

thread_local! {
    /// l'éditeur dont les widgets sont dessinés (voir [`gid`])
    static SALT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

static NEXT_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Id egui d'un widget de l'éditeur dessiné : propre à cet éditeur. Les blocs sont numérotés par document, donc
/// sans cela deux éditeurs (deux onglets côte à côte) auraient les mêmes ids et le même focus.
pub(crate) fn gid(source: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::new((source, SALT.with(|s| s.get())))
}

impl MarkdownEditor {
    fn scoped<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.st.uid == 0 {
            self.st.uid = NEXT_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let previous = SALT.with(|s| s.replace(self.st.uid));
        let result = f(self);
        SALT.with(|s| s.set(previous));
        result
    }
}

pub struct MarkdownEditor {
    pub doc: Document,
    st: State,
    hl: Rc<code::Highlighter>,
    pending_edit: Option<Edit>,
    /// mode source brut : texte du document entier pendant l'édition
    source: Option<String>,
    source_changed: bool,
}

impl MarkdownEditor {
    pub fn new(markdown: &str) -> Self {
        Self::from_document(Document::parse(markdown))
    }

    pub fn from_document(doc: Document) -> Self {
        MarkdownEditor {
            doc,
            st: State::default(),
            hl: Rc::new(code::Highlighter::default()),
            pending_edit: None,
            source: None,
            source_changed: false,
        }
    }

    pub(crate) fn with_highlighter(markdown: &str, hl: Rc<code::Highlighter>) -> Self {
        MarkdownEditor {
            doc: Document::parse(markdown),
            st: State::default(),
            hl,
            pending_edit: None,
            source: None,
            source_changed: false,
        }
    }

    /// Dossier de référence pour les images à chemin relatif.
    pub fn set_base_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.st.base_dir = Some(dir.into());
    }

    /// Signale qu'un fichier a changé sur disque (événement d'un watcher de l'hôte) : les images
    /// qui le référencent sont rechargées et les inclusions relues à la prochaine frame.
    pub fn mark_dirty(&mut self, ctx: &Context, path: &std::path::Path) {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.st.base_dir.clone().unwrap_or_default().join(path)
        };
        ctx.forget_image(&media::file_uri(&abs));
        self.st.subs.clear();
        self.st.heights.clear();
        ctx.request_repaint();
    }

    /// Fournit le contenu des notes pour `![[nom]]` / `![[nom#section]]` (affichées en lecture seule).
    pub fn set_include_resolver(&mut self, f: impl Fn(&str) -> Option<String> + 'static) {
        self.st.resolver = Some(Arc::new(f));
    }

    /// L'hôte décrit les propriétés du frontmatter : types, widgets, formatter (voir [`PropertyHost`]).
    pub fn set_property_host(&mut self, host: impl PropertyHost + 'static) {
        self.st.props = Some(Rc::new(host));
    }

    /// L'hôte résout et propose les cibles des wikilinks `[[…]]` (voir [`WikiHost`]).
    pub fn set_wikilink_host(&mut self, host: impl WikiHost + 'static) {
        self.st.wiki = Some(Rc::new(host));
    }

    /// Raccourci : seulement une table `clé → type`.
    pub fn set_property_types(&mut self, types: std::collections::HashMap<String, PropType>) {
        self.set_property_host(TypeMap(types));
    }

    /// Crée un frontmatter vide en tête du document s'il n'y en a pas. Retourne `true` si créé.
    pub fn add_frontmatter(&mut self) -> bool {
        if matches!(
            self.doc.blocks.first().map(|b| &b.kind),
            Some(md_core::BlockKind::Frontmatter)
        ) {
            return false;
        }
        self.doc.insert_markdown(0, "---\n---\n\n", None);
        true
    }

    /// Fournit le widget des inclusions de format étendu (voir [`EmbedHost`]).
    pub fn set_embed_host(&mut self, host: impl EmbedHost + 'static) {
        self.st.embed = Some(Rc::new(host));
    }

    /// Fichier Markdown édité : sert de point de départ aux chemins relatifs des inclusions de format étendu.
    /// Définit aussi le dossier de base des images s'il n'a pas été donné.
    pub fn set_document_path(&mut self, path: impl Into<std::path::PathBuf>) {
        let p = path.into();
        if self.st.base_dir.is_none() {
            self.st.base_dir = p.parent().map(|d| d.to_path_buf());
        }
        self.st.doc_path = Some(p);
    }

    /// Variable de contexte pour les inclusions `![[note#{nom}]]` (valeur par défaut : le frontmatter du document la remplace).
    pub fn set_variable(&mut self, name: &str, value: &str) {
        self.st
            .inherited_vars
            .insert(name.to_string(), value.to_string());
    }

    /// Largeur maximale de la colonne de contenu (centrée dans l'espace disponible). `None` : toute la largeur.
    pub fn set_max_width(&mut self, width: Option<f32>) {
        self.st.max_width = width;
    }

    /// Place de la colonne limitée par `set_max_width` : 0 à gauche, 0,5 au centre (défaut), 1 à droite.
    pub fn set_align(&mut self, align: f32) {
        self.st.align = Some(align.clamp(0.0, 1.0));
    }

    /// Blocs de premier niveau dessinés dans toute la largeur disponible, hors de la colonne de `set_max_width`.
    pub fn set_wide_blocks(&mut self, wide: WideBlocks) {
        self.st.wide = wide;
    }

    /// Débordement des tableaux seuls ; `None` suit `set_overflow`.
    pub fn set_table_overflow(&mut self, mode: Option<Overflow>) {
        self.st.table_scroll = mode.map(|m| m == Overflow::Scroll);
    }

    /// Thème des diagrammes Mermaid : `default`, `dark`, `forest`, `neutral`, `base`. `None` : suit le thème de l'ui.
    pub fn set_mermaid_theme(&mut self, theme: Option<&str>) {
        self.st.mermaid_theme = theme.map(str::to_string);
    }

    /// En lecture seule, un clic simple suit un lien (sinon Cmd/Ctrl+clic). Dans l'éditeur un clic simple suit toujours un lien,
    /// et le lien montre son source quand le curseur y est.
    pub fn set_plain_link_click(&mut self, on: bool) {
        self.st.plain_link_click = on;
    }

    /// Numérote les titres (« 1 », « 1.1 », « 1.1.1 »…) dans la marge, d'après leur place dans le document : le texte du
    /// Markdown n'est pas modifié. Le niveau le plus haut du document est le niveau 1 de la numérotation.
    pub fn set_heading_numbers(&mut self, on: bool) {
        self.st.heading_numbers = on;
    }

    /// Rend les sections de titres repliables : un chevron dans la marge cache tout ce qui suit un titre jusqu'au titre
    /// suivant de même niveau ou de niveau supérieur. Le texte du Markdown n'est pas modifié.
    /// Les titres du texte avec leur position à l'écran (à la dernière frame) : le contenu du sommaire flottant, pour une
    /// application qui le dessine elle-même (`FloatingToc::show`).
    pub fn toc_items(&self) -> Vec<TocItem> {
        self.st
            .outline
            .iter()
            .map(|e| TocItem {
                index: e.index,
                depth: e.depth,
                number: e.number.clone(),
                text: e.text.clone(),
                y: self
                    .st
                    .doc_heading_y(e.block, e.rank)
                    .or_else(|| self.st.rects.get(e.block).map(|r| r.top()))
                    .unwrap_or(f32::MAX),
            })
            .collect()
    }

    pub fn set_floating_toc(&mut self, on: bool) {
        self.st.floating_toc = on;
        if !on {
            self.st.toc.close();
        }
    }

    pub fn set_fold_sections(&mut self, on: bool) {
        self.st.fold_sections = on;
        if !on {
            self.st.folded_heads.clear();
        }
    }

    /// Colle du Markdown **comme des blocs** : le texte est lu comme un document (titres, listes, tableaux, code…) et
    /// ses blocs sont insérés, au lieu d'être tapés dans le bloc qui a le focus. Il remplace les blocs sélectionnés ; sinon
    /// il se place après le bloc qui a le focus (et remplace ce bloc s'il est un paragraphe vide) ; sinon à la fin. Les blocs
    /// collés deviennent la sélection. Renvoie `false` (rien n'est fait) en lecture seule ou pour un texte vide.
    ///
    /// L'hôte lit lui-même le presse-papiers (par exemple l'événement `Event::Paste`) : `Output::changed` est levé à la
    /// prochaine `show`.
    pub fn paste_markdown(&mut self, markdown: &str) -> bool {
        if self.st.read_only || markdown.trim().is_empty() {
            return false;
        }
        let md = if markdown.ends_with('\n') { markdown.to_string() } else { format!("{markdown}\n\n") };
        let n = self.doc.blocks.len();
        let mut at = n;
        if let Some((a, h)) = self.st.sel.filter(|(a, h)| *a < n && *h < n) {
            let (lo, hi) = (a.min(h), a.max(h));
            self.doc.delete_blocks(lo..hi + 1);
            at = lo;
        } else if let Some(top) = self.st.focus.and_then(|f| self.leaves().into_iter().find(|(id, _)| *id == f)).map(|(_, t)| t) {
            let empty = self.doc.blocks.get(top).is_some_and(|b| b.kind == BlockKind::Text && b.source.trim().is_empty());
            if empty {
                self.doc.delete_blocks(top..top + 1);
                at = top;
            } else {
                at = top + 1;
            }
        }
        let k = self.doc.insert_markdown(at, &md, None);
        let last = self.doc.blocks.len().saturating_sub(1);
        self.st.sel = (!self.doc.blocks.is_empty()).then(|| (at.min(last), (at + k.max(1) - 1).min(last)));
        self.st.focus = None;
        self.source_changed = true;
        true
    }

    /// Le plan continue celui d'un document précédent : les numéros et les rangs de titres (`folded_headings`) reprennent
    /// où `start` en est. Pour un texte découpé en morceaux, un éditeur par morceau : `numbering_end` du précédent est le
    /// `start` du suivant.
    pub fn set_numbering_start(&mut self, start: NumberingState) {
        self.st.numbering_start = start;
    }

    /// Où en est la numérotation après le dernier titre de ce document (à jour après `show`).
    pub fn numbering_end(&self) -> NumberingState {
        self.doc.numbered_outline_from(&self.st.numbering_start).1
    }

    /// Nombre de titres du document.
    pub fn heading_count(&self) -> usize {
        self.doc.blocks.iter().map(|b| b.headings.len()).sum()
    }

    /// Les sections repliées, par rang de titre dans tout le plan (voir `OutlineEntry::index`) : la liste se garde, par
    /// exemple par note, et se redonne à `set_folded_headings`.
    pub fn folded_headings(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self
            .doc
            .numbered_outline_from(&self.st.numbering_start)
            .0
            .into_iter()
            .filter(|e| self.doc.blocks.get(e.block).is_some_and(|b| self.st.folded_heads.contains(&(b.id, e.rank))))
            .map(|e| e.index)
            .collect();
        v.sort_unstable();
        v
    }

    /// Replie exactement les sections de ces rangs de titre (ceux qui ne sont pas dans ce document sont ignorés). Sans
    /// effet si `set_fold_sections` n'est pas actif.
    pub fn set_folded_headings(&mut self, indices: &[usize]) {
        self.st.folded_heads.clear();
        if !self.st.fold_sections {
            return;
        }
        let (entries, _) = self.doc.numbered_outline_from(&self.st.numbering_start);
        for e in entries {
            if indices.contains(&e.index) {
                if let Some(b) = self.doc.blocks.get(e.block) {
                    self.st.folded_heads.insert((b.id, e.rank));
                }
            }
        }
    }

    /// Replie ou déplie la section du titre de rang `heading` (parmi ceux du bloc `block` de premier niveau). Sans effet si
    /// `set_fold_sections` n'est pas actif ou si ce titre n'existe pas.
    pub fn fold_section(&mut self, block: usize, heading: usize, fold: bool) {
        let Some(b) = self.doc.blocks.get(block).filter(|b| heading < b.headings.len()) else {
            return;
        };
        if !self.st.fold_sections {
            return;
        }
        if fold {
            self.st.folded_heads.insert((b.id, heading));
        } else {
            self.st.folded_heads.remove(&(b.id, heading));
        }
    }

    /// Replie (`true`) ou déplie (`false`) toutes les sections qui ont un titre. Sans effet si `set_fold_sections` n'est pas actif.
    pub fn fold_all(&mut self, fold: bool) {
        self.st.folded_heads.clear();
        if fold && self.st.fold_sections {
            for b in &self.doc.blocks {
                for i in 0..b.headings.len() {
                    self.st.folded_heads.insert((b.id, i));
                }
            }
        }
    }

    /// Largeur maximale d'une image, en points (`None` : la colonne).
    pub fn set_max_image_width(&mut self, width: Option<f32>) {
        self.st.max_image_width = width;
    }

    /// Largeur de la colonne quand `set_max_width` n'a pas de valeur (`None` : toute la largeur).
    pub fn set_default_width(&mut self, width: Option<f32>) {
        self.st.default_width = width;
    }

    /// Comportement des blocs plus larges que la colonne (voir [`Overflow`]).
    pub fn set_overflow(&mut self, mode: Overflow) {
        self.st.overflow_scroll = mode == Overflow::Scroll;
    }

    /// Active/désactive le menu `/` d'insertion de blocs (actif par défaut).
    pub fn set_slash_menu(&mut self, on: bool) {
        self.st.no_slash = !on;
    }

    /// Active/désactive la complétion `:nom` d'emojis (active par défaut).
    pub fn set_emoji_completion(&mut self, on: bool) {
        self.st.no_emoji = !on;
    }

    /// Ouvre la barre de recherche/remplacement (Cmd/Ctrl+F).
    pub fn open_search(&mut self) {
        self.st.search.open = true;
        self.st.search.focus_query = true;
    }

    pub fn close_search(&mut self) {
        self.st.search.open = false;
        self.st.search.matches.clear();
        self.st.search.force = None;
    }

    /// Définit le texte recherché (ouvre la barre).
    pub fn set_search_query(&mut self, q: &str) {
        self.open_search();
        self.st.search.query = q.to_string();
        self.st.search.current = 0;
        self.st.search.reveal = true;
    }

    fn refresh_matches(&mut self) {
        let s = &mut self.st.search;
        s.matches = if s.open {
            search::all(&self.doc, &s.query, s.case)
        } else {
            vec![]
        };
        if s.current >= s.matches.len() {
            s.current = 0;
        }
    }

    fn search_step(&mut self, forward: bool) {
        let s = &mut self.st.search;
        let n = s.matches.len();
        if n == 0 {
            return;
        }
        s.current = if forward {
            (s.current + 1) % n
        } else {
            (s.current + n - 1) % n
        };
        s.reveal = true;
        s.force = Some(s.matches[s.current].top);
    }

    /// Remplace l'occurrence courante ; retourne `true` si le document a changé.
    fn replace_current(&mut self) -> bool {
        let s = &self.st.search;
        let Some(m) = s.matches.get(s.current).cloned() else {
            return false;
        };
        let Some(b) = self.doc.block_at(&m.path) else {
            return false;
        };
        let new = search::replace_in_block(&b.source, &[&m], &s.replace);
        self.doc.set_source(&m.path, &new, None);
        self.st.search.reveal = true;
        true
    }

    fn replace_all(&mut self) -> bool {
        let matches = std::mem::take(&mut self.st.search.matches);
        if matches.is_empty() {
            return false;
        }
        let with = self.st.search.replace.clone();
        // du dernier bloc au premier : un re-découpage ne décale pas les chemins restants
        let mut i = matches.len();
        let group = Some(u64::MAX - self.doc.undo_len() as u64);
        while i > 0 {
            let path = matches[i - 1].path.clone();
            let first = matches[..i].iter().position(|m| m.path == path).unwrap();
            let group_ms: Vec<&search::Match> = matches[first..i].iter().collect();
            if let Some(b) = self.doc.block_at(&path) {
                let new = search::replace_in_block(&b.source, &group_ms, &with);
                self.doc.set_source(&path, &new, group);
            }
            i = first;
        }
        true
    }

    fn show_search_bar(&mut self, ui: &mut egui::Ui, out: &mut Output) {
        let ro = self.st.read_only;
        self.refresh_matches();
        let mut act = None;
        let mut changed = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let s = &mut self.st.search;
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut s.query)
                        .id(search::query_id())
                        .hint_text("Rechercher")
                        .desired_width(240.0),
                );
                a11y::label(ui.ctx(), r.id, "Rechercher dans le document");
                if s.focus_query {
                    r.request_focus();
                    s.focus_query = false;
                }
                if r.changed() {
                    changed = true;
                    s.current = 0;
                    s.reveal = true;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    act = Some(if ui.input(|i| i.modifiers.shift) {
                        'p'
                    } else {
                        'n'
                    });
                    r.request_focus();
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    act = Some('x');
                }
                let n = s.matches.len();
                let label = if s.query.is_empty() {
                    String::new()
                } else if n == 0 {
                    "aucun résultat".into()
                } else {
                    format!("{}/{n}", s.current + 1)
                };
                ui.label(egui::RichText::new(label).weak());
                if ui
                    .small_button("↑")
                    .on_hover_text("Précédent (Maj+Cmd+G)")
                    .clicked()
                {
                    act = Some('p');
                }
                if ui
                    .small_button("↓")
                    .on_hover_text("Suivant (Cmd+G)")
                    .clicked()
                {
                    act = Some('n');
                }
                if ui
                    .selectable_label(s.case, "Aa")
                    .on_hover_text("Respecter la casse")
                    .clicked()
                {
                    s.case = !s.case;
                    changed = true;
                }
                if ui
                    .small_button("×")
                    .on_hover_text("Fermer (Échap)")
                    .clicked()
                {
                    act = Some('x');
                }
            });
            if !ro {
                ui.horizontal(|ui| {
                    let rr = ui.add(
                        egui::TextEdit::singleline(&mut s.replace)
                            .hint_text("Remplacer par")
                            .desired_width(240.0),
                    );
                    a11y::label(ui.ctx(), rr.id, "Texte de remplacement");
                    if ui
                        .add_enabled(!s.matches.is_empty(), egui::Button::new("Remplacer"))
                        .clicked()
                    {
                        act = Some('r');
                    }
                    if ui
                        .add_enabled(!s.matches.is_empty(), egui::Button::new("Tout remplacer"))
                        .clicked()
                    {
                        act = Some('a');
                    }
                });
            }
        });
        match act {
            Some('n') => self.search_step(true),
            Some('p') => self.search_step(false),
            Some('x') => self.close_search(),
            Some('r') => out.changed |= self.replace_current(),
            Some('a') => out.changed |= self.replace_all(),
            _ => {}
        }
        if changed || matches!(act, Some('r' | 'a')) {
            self.refresh_matches();
            if changed {
                if let Some(m) = self.st.search.matches.first() {
                    self.st.search.force = Some(m.top);
                }
            }
        }
        if matches!(act, Some('r')) {
            if let Some(m) = self.st.search.matches.get(self.st.search.current) {
                self.st.search.force = Some(m.top);
            }
        }
    }

    pub fn set_read_only(&mut self, ro: bool) {
        self.st.read_only = ro;
    }

    pub fn to_markdown(&self) -> String {
        self.source
            .clone()
            .unwrap_or_else(|| self.doc.to_markdown())
    }

    /// Bascule entre l'édition dans le rendu et le texte Markdown brut du document entier.
    /// En quittant le mode source, le texte est ré-analysé en blocs (annulable d'un pas).
    pub fn set_source_mode(&mut self, on: bool) {
        match (on, self.source.take()) {
            (true, None) => self.source = Some(self.doc.to_markdown()),
            (true, Some(s)) => self.source = Some(s),
            (false, Some(s)) => {
                if s != self.doc.to_markdown() {
                    self.doc.replace_all(&s);
                    self.source_changed = true;
                }
                self.st = std::mem::take(&mut self.st).fresh();
            }
            (false, None) => {}
        }
    }

    pub fn is_source_mode(&self) -> bool {
        self.source.is_some()
    }

    /// Remplace tout le contenu (rechargement de fichier) : historique et sélection remis à zéro.
    pub fn set_markdown(&mut self, markdown: &str) {
        // les sections repliées restent repliées (même rang de titre) quand le texte est relu
        let folded = self.folded_headings();
        self.doc = Document::parse(markdown);
        self.st = std::mem::take(&mut self.st).fresh();
        self.set_folded_headings(&folded);
    }

    /// Fait défiler jusqu'au bloc de premier niveau `idx` à la prochaine frame.
    pub fn scroll_to_block(&mut self, idx: usize) {
        self.st.scroll_to = Some(idx);
    }

    /// Donne le focus clavier au bloc `idx`, curseur au début.
    pub fn focus_block(&mut self, idx: usize) {
        if let Some(b) = self.doc.blocks.get(idx) {
            self.st.pending_focus = Some((b.id, 0));
            self.st.scroll_to = Some(idx);
        }
    }

    /// Indice du bloc de premier niveau qui a le focus, ou `None`.
    pub fn focused_block(&self) -> Option<usize> {
        let id = self.st.focus?;
        self.doc.blocks.iter().position(|b| b.id == id)
    }

    /// Blocs sélectionnés en entier (indices inclus), s'il y en a.
    pub fn selected_blocks(&self) -> Option<std::ops::RangeInclusive<usize>> {
        self.st.sel.map(|(a, h)| a.min(h)..=a.max(h))
    }

    /// Rendu statique pour l'export (PDF…) : lecture seule, sans virtualisation, à la largeur
    /// de `ui`. Renvoie la position (relative au début de `ui`) des titres et des liens.
    pub fn show_static(&mut self, ui: &mut egui::Ui) -> StaticLayout {
        self.scoped(|e| e.show_static_scoped(ui))
    }

    fn show_static_scoped(&mut self, ui: &mut egui::Ui) -> StaticLayout {
        #[cfg(feature = "svg-text")]
        svgtext::install(ui.ctx());
        let was_ro = self.st.read_only;
        self.st.read_only = true;
        self.st.export = true;
        self.st.galleys.clear();
        self.st.gpos.clear();
        let wiki = self.st.wiki.clone();
        text::set_wiki_exists(
            wiki.map(|w| Rc::new(move |t: &str| w.exists(t)) as Rc<dyn Fn(&str) -> Option<bool>>),
        );
        let origin = ui.next_widget_position();
        self.render_blocks(ui, false);
        self.st.read_only = was_ro;
        self.st.export = false;
        let height = ui.min_rect().max.y - origin.y;
        let mut layout = StaticLayout {
            height,
            ..Default::default()
        };
        fn walk(
            blocks: &[md_core::Block],
            top: Option<usize>,
            ed: &MarkdownEditor,
            origin: Pos2,
            out: &mut StaticLayout,
        ) {
            for (i, b) in blocks.iter().enumerate() {
                let t = top.unwrap_or(i);
                if !b.children.is_empty() {
                    walk(&b.children, Some(t), ed, origin, out);
                }
                let galley = ed.st.galleys.get(&b.id);
                let gpos = ed.st.gpos.get(&b.id).copied();
                if let (Some(g), Some(p)) = (galley, gpos) {
                    let text = g.job.text.as_str();
                    let mut from = 0usize;
                    for h in &b.headings {
                        let ci = text[from..]
                            .find(h.text.as_str())
                            .map(|o| text[..from + o].chars().count());
                        let y = match ci {
                            Some(c) => {
                                from += text[from..].find(h.text.as_str()).unwrap_or(0);
                                p.y + g.pos_from_cursor(egui::text::CCursor::new(c)).min.y
                            }
                            None => ed.st.rects.get(t).map_or(p.y, |r| r.top()),
                        };
                        out.headings.push(StaticHeading {
                            level: h.level,
                            text: h.text.clone(),
                            y: y - origin.y,
                        });
                    }
                    for (a, z, url) in text::links(text) {
                        let ra = g.pos_from_cursor(egui::text::CCursor::new(a));
                        let rz = g.pos_from_cursor(egui::text::CCursor::new(z));
                        let rect = if (ra.min.y - rz.min.y).abs() < 1.0 {
                            Rect::from_min_max(ra.min, rz.max)
                        } else {
                            g.rect // lien sur plusieurs lignes : toute la largeur du bloc
                        };
                        out.links.push(StaticLink {
                            rect: rect.translate(p.to_vec2() - origin.to_vec2()),
                            url,
                        });
                    }
                }
            }
        }
        walk(&self.doc.blocks, None, self, origin, &mut layout);
        layout
    }

    /// Lecture seule « dans le flux » : sans zone de défilement ni virtualisation, à la largeur de `ui`,
    /// pour un viewer placé dans une page qui défile déjà. Renvoie les liens suivis.
    pub fn show_flow(&mut self, ui: &mut egui::Ui) -> Output {
        self.scoped(|e| e.show_flow_scoped(ui))
    }

    fn show_flow_scoped(&mut self, ui: &mut egui::Ui) -> Output {
        #[cfg(feature = "svg-text")]
        svgtext::install(ui.ctx());
        let was_ro = self.st.read_only;
        self.st.read_only = true;
        let wiki = self.st.wiki.clone();
        text::set_wiki_exists(
            wiki.map(|w| Rc::new(move |t: &str| w.exists(t)) as Rc<dyn Fn(&str) -> Option<bool>>),
        );
        self.render_blocks(ui, false);
        self.st.read_only = was_ro;
        Output {
            changed: false,
            link_clicked: self.st.link_clicked.take(),
            wikilink_clicked: self.st.wikilink_clicked.take(),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Output {
        self.scoped(|e| e.show_scoped(ui))
    }

    fn show_scoped(&mut self, ui: &mut egui::Ui) -> Output {
        #[cfg(feature = "svg-text")]
        svgtext::install(ui.ctx());
        let ctx = ui.ctx().clone();
        let mut out = Output::default();
        out.changed = std::mem::take(&mut self.source_changed);

        if self.source.is_some() {
            self.show_source(ui, &mut out);
            return out;
        }

        self.ensure_block();
        self.global_keys(&ctx, &mut out);
        self.navigation(&ctx);
        self.selection_keys(&ctx, &mut out);
        self.drag_select(&ctx);

        let wiki = self.st.wiki.clone();
        text::set_wiki_exists(
            wiki.map(|w| Rc::new(move |t: &str| w.exists(t)) as Rc<dyn Fn(&str) -> Option<bool>>),
        );
        if self.st.search.open {
            self.show_search_bar(ui, &mut out);
        }
        let scrolled = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.render_blocks(ui, true));
        if self.st.floating_toc {
            let items = self.toc_items();
            let mut toc = std::mem::take(&mut self.st.toc);
            if let Some(k) = toc.show(ui, scrolled.inner_rect, scrolled.state.offset().y, &items) {
                if let Some(e) = self.st.outline.get(k) {
                    self.st.scroll_to = Some(e.block);
                    self.st.scroll_heading = Some(e.rank);
                }
            }
            self.st.toc = toc;
        }

        out.link_clicked = self.st.link_clicked.take();
        out.wikilink_clicked = self.st.wikilink_clicked.take();
        if let Some((from, down)) = self.st.nav_req.take() {
            let leaves = self.leaves();
            if let Some(pos) = leaves.iter().position(|(id, _)| *id == from) {
                let to = if down { pos + 1 } else { pos.wrapping_sub(1) };
                if to < leaves.len() {
                    self.goto(&ctx, from, to, !down);
                }
            }
        }
        if let Some(e) = self.pending_edit.take() {
            self.apply_edit(e, &mut out);
        }
        out
    }

    /// Un document vide n'a aucun bloc : rien où cliquer ni taper. L'éditeur lui donne une ligne vide, avec le focus (ce n'est
    /// pas une modification : `Output::changed` n'est pas levé, et le texte tapé donnera le texte du document).
    fn ensure_block(&mut self) {
        if self.st.read_only || !self.doc.blocks.is_empty() {
            return;
        }
        self.doc.insert_markdown(0, "\n", None);
        if let Some(b) = self.doc.blocks.first() {
            self.st.pending_focus = Some((b.id, 0));
        }
    }

    fn show_source(&mut self, ui: &mut egui::Ui, out: &mut Output) {
        let th = Theme::from_ui(ui);
        let hl = self.hl.clone();
        let ro = self.st.read_only;
        let buf = self.source.as_mut().unwrap();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut layouter = |ui: &egui::Ui, s: &dyn egui::TextBuffer, w: f32| {
                    let mut job = hl.job(s.as_str(), "markdown", &th, w);
                    job.wrap.max_width = w;
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                let r = egui::TextEdit::multiline(buf)
                    .id(crate::gid("mdsource"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(30)
                    .interactive(!ro)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui);
                a11y::label(ui.ctx(), r.response.id, "Source Markdown du document");
                if r.response.changed() {
                    out.changed = true;
                }
            });
    }

    /// Rendu sans défilement ni clavier global (inclusions `![[…]]`, lecture seule).
    pub(crate) fn render_embedded(&mut self, ui: &mut egui::Ui) {
        // ids of its own: the blocks of a note are numbered per document, so those of an included note would take the
        // ids (and the focus) of the blocks of the note that includes it
        self.scoped(|e| e.render_blocks(ui, false));
    }

    fn render_blocks(&mut self, ui: &mut egui::Ui, virtualize: bool) {
        let th = Theme::from_ui(ui);
        self.st.heading_ys.clear();
        let Self {
            doc,
            st,
            hl,
            pending_edit,
            ..
        } = self;
        // contexte de variables : frontmatter (+ hôte / héritage)
        st.fm_entries = match doc.blocks.first() {
            Some(b) if b.kind == md_core::BlockKind::Frontmatter => {
                md_core::frontmatter::read(&b.source).entries
            }
            _ => vec![],
        };
        let fm: Vec<(String, String)> = st
            .fm_entries
            .iter()
            .filter(|e| {
                !e.duplicate
                    && !matches!(
                        e.value,
                        md_core::frontmatter::Value::Raw(_) | md_core::frontmatter::Value::Empty
                    )
            })
            .map(|e| (e.key.clone(), e.value.to_text()))
            .collect();
        st.vars = if st.is_sub {
            fm.into_iter().chain(st.inherited_vars.clone()).collect()
        } else {
            st.inherited_vars.clone().into_iter().chain(fm).collect()
        };
        st.outline = doc.numbered_outline_from(&st.numbering_start).0;
        st.block_ids = doc.blocks.iter().map(|b| b.id).collect();
        let n = doc.blocks.len();
        let hidden_blocks = sections::prepare(doc, st);
        // marge à gauche des blocs : numéros de section et chevrons des titres
        let gutter = sections::gutter(st);
        st.rects.resize(n, Rect::NOTHING);
        let sel = st.sel.map(|(a, h)| a.min(h)..=a.max(h));
        if n == 0 {
            ui.label(egui::RichText::new("(document vide)").color(th.weak));
        }
        for idx in 0..n {
            let b = &doc.blocks[idx];
            if hidden_blocks.get(idx).copied().unwrap_or(false) {
                // section repliée : le bloc n'est pas dessiné, il garde une place vide dans `rects`
                let at = ui.next_widget_position();
                st.rects[idx] = Rect::from_min_max(at, at);
                continue;
            }
            let top = ui.next_widget_position().y;
            let clip = ui.clip_rect();
            let known = st.heights.get(&b.id).copied();
            let must = st.pending_focus.is_some_and(|(i, _)| i == b.id)
                || st.focus == Some(b.id)
                || st.scroll_to == Some(idx)
                || st.search.force == Some(idx);
            // hauteur inconnue (jamais dessiné) : estimation, pour ne pas dessiner tout le document à la 1re frame
            let h = known.or_else(|| {
                (virtualize && !must).then(|| estimate_height(b, &th, ui.available_width()))
            });
            let rect = match h {
                Some(h)
                    if virtualize
                        && !must
                        && (top + h < clip.top() - 400.0 || top > clip.bottom() + 400.0) =>
                {
                    ui.allocate_space(egui::vec2(ui.available_width(), h)).1
                }
                _ => {
                    // colonne limitée par `max_width` (ou `default_width`), sauf pour un bloc « large »
                    let wide = match b.kind {
                        BlockKind::Table => st.wide.table,
                        BlockKind::Code { .. } => st.wide.code,
                        BlockKind::Image => st.wide.image,
                        BlockKind::Mermaid => st.wide.mermaid,
                        _ => false,
                    };
                    let column = st
                        .max_width
                        .or(st.default_width)
                        .filter(|w| !wide && *w > 0.0 && ui.available_width() - gutter > *w + 1.0);
                    let align = st.align.unwrap_or(0.5);
                    let mut draw = |ui: &mut egui::Ui| {
                        let mut cx = blocks::Cx {
                            st,
                            th: &th,
                            hl,
                            ed: pending_edit,
                        };
                        blocks::show_block(ui, &mut cx, b, &mut vec![idx], false);
                    };
                    let r = match column {
                        Some(w) => {
                            let mut area = ui.available_rect_before_wrap();
                            area.min.x += gutter;
                            let left = area.min.x + (area.width() - w) * align;
                            let rect = Rect::from_min_max(
                                Pos2::new(left, area.min.y),
                                Pos2::new(left + w, area.max.y),
                            );
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                                ui.set_width(w);
                                draw(ui)
                            })
                            .response
                            .rect
                        }
                        None if gutter > 0.0 => {
                            let mut area = ui.available_rect_before_wrap();
                            area.min.x += gutter;
                            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| draw(ui))
                                .response
                                .rect
                        }
                        None => ui.scope(|ui| draw(ui)).response.rect,
                    };
                    st.heights.insert(b.id, r.height());
                    r
                }
            };
            st.rects[idx] = rect;
            if sel.as_ref().is_some_and(|s| s.contains(&idx)) {
                ui.painter().rect_filled(rect.expand(4.0), 4.0, th.sel_fill);
            }
            if st.scroll_to == Some(idx) {
                // un titre précis du bloc (sommaire flottant) : on défile jusqu'à lui plutôt qu'au haut du bloc
                let target = st
                    .scroll_heading
                    .take()
                    .and_then(|hi| st.heading_ys.get(&(b.id, hi)).copied())
                    .map_or(rect, |y| Rect::from_min_max(egui::pos2(rect.left(), y - 14.0), egui::pos2(rect.right(), y + 14.0)));
                ui.scroll_to_rect(target, Some(egui::Align::TOP));
                st.scroll_to = None;
            }
            ui.add_space(6.0);
        }
    }

    /// Blocs « feuilles » (focalisables) dans l'ordre du document : (id, indice de premier niveau).
    fn leaves(&self) -> Vec<(u64, usize)> {
        fn go(blocks: &[md_core::Block], top: Option<usize>, out: &mut Vec<(u64, usize)>) {
            for (i, b) in blocks.iter().enumerate() {
                let t = top.unwrap_or(i);
                if b.children.is_empty() {
                    if !matches!(
                        b.kind,
                        BlockKind::Callout { .. } | BlockKind::Container | BlockKind::ListItem
                    ) {
                        out.push((b.id, t));
                    }
                } else {
                    go(&b.children, Some(t), out);
                }
            }
        }
        let mut v = vec![];
        go(&self.doc.blocks, None, &mut v);
        v
    }

    fn siblings<'a>(doc: &'a Document, path: &[usize]) -> &'a [md_core::Block] {
        if path.len() <= 1 {
            &doc.blocks
        } else {
            &doc.block_at(&path[..path.len() - 1])
                .map(|b| b.children.as_slice())
                .unwrap_or(&[])
        }
    }

    fn apply_edit(&mut self, e: Edit, out: &mut Output) {
        let (path, new_source, caret) = match e {
            Edit::Header { path, header } => {
                let id = self.doc.block_at(&path).map(|b| b.id);
                self.doc.set_header(&path, &header, id);
                out.changed = true;
                return;
            }
            Edit::Source {
                path,
                new_source,
                caret,
            } => (path, new_source, caret),
        };
        let Some(old) = self.doc.block_at(&path) else {
            return;
        };
        let (old_id, old_kind) = (old.id, old.kind.clone());
        let last = *path.last().unwrap();
        let before: usize = Self::siblings(&self.doc, &path)[..last]
            .iter()
            .map(|b| b.source.chars().count())
            .sum();
        let count = Self::siblings(&self.doc, &path).len();
        // fence tapée mais pas encore fermée : on reste en `Text` (sinon elle avale la suite du bloc
        // dès les 3 backticks, et « rust » tombe dans le corps du code). Entrée la fermera.
        if old_kind == BlockKind::Text && text::has_unclosed_fence(&new_source) {
            self.doc
                .set_source_as_text(&path, &new_source, Some(old_id));
        } else {
            self.doc.set_source(&path, &new_source, Some(old_id));
        }
        out.changed = true;
        let sibs = Self::siblings(&self.doc, &path);
        let stable = sibs.len() == count && sibs.get(last).is_some_and(|b| b.id == old_id);
        if !stable {
            // le bloc s'est scindé / fusionné : on retrouve le bloc qui contient le curseur
            fn first_leaf(b: &md_core::Block) -> u64 {
                b.children.first().map_or(b.id, first_leaf)
            }
            let g = before + caret;
            let mut start = 0;
            let n = sibs.len();
            for (i, b) in sibs.iter().enumerate() {
                let len = b.source.chars().count();
                if g < start + len || i + 1 == n {
                    self.st.pending_focus = Some((first_leaf(b), g.saturating_sub(start)));
                    break;
                }
                start += len;
            }
            self.st.focus = None;
        }
    }

    fn global_keys(&mut self, ctx: &Context, out: &mut Output) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.open_search();
        }
        if self.st.search.open {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G)) {
                self.search_step(false);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::G)) {
                self.search_step(true);
            }
            // Cmd+Z dans le champ de recherche = annulation du champ, pas du document
            if ctx.memory(|m| m.has_focus(search::query_id())) {
                return;
            }
        }
        let redo = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z));
        let undo = !redo && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if redo || undo {
            let ok = if redo {
                self.doc.redo()
            } else {
                self.doc.undo()
            };
            if ok {
                out.changed = true;
                self.st.sel = None;
                if self
                    .st
                    .focus
                    .is_some_and(|f| !self.doc.blocks.iter().any(|b| b.id == f))
                {
                    self.st.focus = None;
                }
            }
        }
    }

    fn goto(&mut self, ctx: &Context, from: u64, to_leaf: usize, to_end: bool) {
        ctx.memory_mut(|m| m.surrender_focus(widget_id(from)));
        let leaves = self.leaves();
        let Some(&(id, top)) = leaves.get(to_leaf) else {
            return;
        };
        self.st.pending_focus = Some((id, if to_end { usize::MAX } else { 0 }));
        self.st.scroll_to = Some(top);
    }

    fn start_selection(&mut self, ctx: &Context, from: u64, anchor: usize, head: usize) {
        ctx.memory_mut(|m| m.surrender_focus(widget_id(from)));
        self.st.sel = Some((anchor, head));
        self.st.focus = None;
    }

    /// ↑/↓/←/→ au bord d'un bloc : passage au bloc voisin ; avec Maj : sélection de blocs entiers.
    fn navigation(&mut self, ctx: &Context) {
        let Some(fid) = self.st.focus else { return };
        let id = widget_id(fid);
        if !ctx.memory(|m| m.has_focus(id)) {
            return;
        }
        let leaves = self.leaves();
        let Some(pos) = leaves.iter().position(|(i, _)| *i == fid) else {
            return;
        };
        let top = leaves[pos].1;
        let Some(g) = self.st.galleys.get(&fid).cloned() else {
            return;
        };
        let Some((p, _)) = text::cursor(ctx, id) else {
            return;
        };
        let n = leaves.len();
        let ntop = self.doc.blocks.len();
        let row = g.layout_from_cursor(CCursor::new(p)).row;
        let last_row = g.rows.len().saturating_sub(1);
        let end = g.end().index.0;
        let (first_line, last_line) = (row == 0, row == last_row);
        let (at_start, at_end) = (p == 0, p >= end);

        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let has = |m: Modifiers, key: Key| ctx.input(|i| i.key_pressed(key) && i.modifiers == m);

        if top > 0
            && (first_line && has(Modifiers::SHIFT, Key::ArrowUp)
                || at_start && has(Modifiers::SHIFT, Key::ArrowLeft))
        {
            k(Modifiers::SHIFT, Key::ArrowUp);
            k(Modifiers::SHIFT, Key::ArrowLeft);
            return self.start_selection(ctx, fid, top, top - 1);
        }
        if top + 1 < ntop
            && (last_line && has(Modifiers::SHIFT, Key::ArrowDown)
                || at_end && has(Modifiers::SHIFT, Key::ArrowRight))
        {
            k(Modifiers::SHIFT, Key::ArrowDown);
            k(Modifiers::SHIFT, Key::ArrowRight);
            return self.start_selection(ctx, fid, top, top + 1);
        }
        if pos > 0
            && ((first_line && has(Modifiers::NONE, Key::ArrowUp))
                || (at_start && has(Modifiers::NONE, Key::ArrowLeft)))
        {
            k(Modifiers::NONE, Key::ArrowUp);
            k(Modifiers::NONE, Key::ArrowLeft);
            return self.goto(ctx, fid, pos - 1, true);
        }
        if pos + 1 < n
            && ((last_line && has(Modifiers::NONE, Key::ArrowDown))
                || (at_end && has(Modifiers::NONE, Key::ArrowRight)))
        {
            k(Modifiers::NONE, Key::ArrowDown);
            k(Modifiers::NONE, Key::ArrowRight);
            return self.goto(ctx, fid, pos + 1, false);
        }
        // Échap : sélectionne le bloc de premier niveau courant
        if k(Modifiers::NONE, Key::Escape) {
            self.start_selection(ctx, fid, top, top);
        }
    }

    /// Clavier en mode « sélection de blocs ».
    fn selection_keys(&mut self, ctx: &Context, out: &mut Output) {
        let Some((anchor, head)) = self.st.sel else {
            return;
        };
        if ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        let n = self.doc.blocks.len();
        if n == 0 {
            self.st.sel = None;
            return;
        }
        let (lo, hi) = (anchor.min(head), anchor.max(head).min(n - 1));
        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));

        if k(Modifiers::SHIFT, Key::ArrowUp) {
            self.st.sel = Some((anchor, head.saturating_sub(1)));
            self.st.scroll_to = Some(head.saturating_sub(1));
        } else if k(Modifiers::SHIFT, Key::ArrowDown) {
            self.st.sel = Some((anchor, (head + 1).min(n - 1)));
            self.st.scroll_to = Some((head + 1).min(n - 1));
        } else if k(Modifiers::NONE, Key::ArrowUp) {
            let h = lo.saturating_sub(1);
            self.st.sel = Some((h, h));
            self.st.scroll_to = Some(h);
        } else if k(Modifiers::NONE, Key::ArrowDown) {
            let h = (hi + 1).min(n - 1);
            self.st.sel = Some((h, h));
            self.st.scroll_to = Some(h);
        } else if k(Modifiers::COMMAND, Key::A) {
            self.st.sel = Some((0, n - 1));
        } else if k(Modifiers::NONE, Key::Escape) {
            self.st.sel = None;
        } else if k(Modifiers::NONE, Key::Enter) {
            self.st.sel = None;
            self.st.pending_focus = Some((self.doc.blocks[head.min(n - 1)].id, 0));
        } else if k(Modifiers::NONE, Key::Delete) || k(Modifiers::NONE, Key::Backspace) {
            self.delete_selection(lo, hi, out);
        }

        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Copy => ctx.copy_text(self.doc.blocks_markdown(lo..hi + 1)),
                egui::Event::Cut => {
                    ctx.copy_text(self.doc.blocks_markdown(lo..hi + 1));
                    self.delete_selection(lo, hi, out);
                }
                egui::Event::Paste(txt) => {
                    self.doc.delete_blocks(lo..hi + 1);
                    let md = if txt.ends_with('\n') {
                        txt
                    } else {
                        format!("{txt}\n\n")
                    };
                    let k = self.doc.insert_markdown(lo, &md, None);
                    out.changed = true;
                    self.st.sel = Some((
                        lo,
                        (lo + k.max(1) - 1).min(self.doc.blocks.len().saturating_sub(1)),
                    ));
                }
                _ => {}
            }
        }
    }

    fn delete_selection(&mut self, lo: usize, hi: usize, out: &mut Output) {
        self.doc.delete_blocks(lo..hi + 1);
        out.changed = true;
        self.st.sel = None;
        if self.doc.blocks.is_empty() {
            self.doc.insert_markdown(0, "\n", None);
        }
        let i = lo.min(self.doc.blocks.len() - 1);
        self.st.pending_focus = Some((self.doc.blocks[i].id, 0));
    }

    /// Glisser de la souris d'un bloc vers un autre : sélection de blocs entiers.
    fn drag_select(&mut self, ctx: &Context) {
        let (pressed, down, pos) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.latest_pos(),
            )
        });
        let block_at = |st: &State, p: egui::Pos2| {
            st.rects
                .iter()
                .position(|r| r.y_range().contains(p.y) && r.x_range().expand(40.0).contains(p.x))
        };
        if pressed {
            self.st.drag_from = pos.and_then(|p| block_at(&self.st, p));
            if self.st.sel.is_some() && ctx.memory(|m| m.focused()).is_none() {
                // un clic dans le vide ou sur un bloc quitte la sélection ; le widget cliqué reprend le focus
                self.st.sel = None;
            }
        }
        if !down {
            self.st.drag_from = None;
            return;
        }
        if let (Some(from), Some(p)) = (self.st.drag_from, pos) {
            if let Some(j) = block_at(&self.st, p) {
                if j != from {
                    if let Some(f) = self.st.focus {
                        ctx.memory_mut(|m| m.surrender_focus(widget_id(f)));
                    }
                    self.st.sel = Some((from, j));
                    self.st.focus = None;
                }
            }
        }
    }
}

use egui::text::CCursor;

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn replace_all_is_one_undo_step() {
        let src = "# Chat\n\nle chat dort\n\n```rust\nlet chat = 1;\n```\n\nfin du CHAT\n";
        let mut ed = MarkdownEditor::new(src);
        ed.set_search_query("chat");
        ed.st.search.replace = "chien".into();
        ed.refresh_matches();
        assert_eq!(ed.st.search.matches.len(), 4);
        assert!(ed.replace_all());
        assert_eq!(
            ed.to_markdown(),
            "# chien\n\nle chien dort\n\n```rust\nlet chien = 1;\n```\n\nfin du chien\n"
        );
        assert!(ed.doc.undo());
        assert_eq!(ed.to_markdown(), src, "un seul pas d'annulation");
    }

    #[test]
    fn replace_current_moves_on() {
        let mut ed = MarkdownEditor::new("a b a b a\n");
        ed.set_search_query("a");
        ed.st.search.replace = "x".into();
        ed.refresh_matches();
        assert!(ed.replace_current());
        ed.refresh_matches();
        assert_eq!(ed.st.search.matches.len(), 2);
        assert_eq!(ed.to_markdown(), "x b a b a\n");
    }
}

#[cfg(test)]
mod embed_tests {
    use super::*;
    use std::cell::RefCell;

    struct Rec(Rc<RefCell<Vec<String>>>);
    impl EmbedHost for Rec {
        fn handles(&self, ext: &str) -> bool {
            ext == "vues"
        }
        fn show(&self, ui: &mut egui::Ui, cx: &EmbedCtx<'_>) {
            ui.label("vue");
            let fm: Vec<&str> = cx.frontmatter.iter().map(|e| e.key.as_str()).collect();
            self.0.borrow_mut().push(format!(
                "{}|{}|{:?}|{:?}|{}|{:?}",
                cx.target,
                cx.ext,
                cx.section,
                cx.path.as_ref().map(|p| p.display().to_string()),
                cx.vars.get("parcours").cloned().unwrap_or_default(),
                fm
            ));
        }
    }

    #[test]
    fn host_draws_extended_include_with_context() {
        let seen = Rc::new(RefCell::new(vec![]));
        let mut ed = MarkdownEditor::new(
            "---\nparcours: expert\ntitre: T\n---\n\n![[vues/{parcours}.vues#Kanban]]\n",
        );
        ed.set_embed_host(Rec(seen.clone()));
        ed.set_document_path("/docs/cours/index.md");
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ed.show(ui);
            });
            out.textures_delta.clear();
        }
        let s = seen.borrow();
        assert!(!s.is_empty());
        assert_eq!(
            s[0],
            "vues/expert.vues|vues|Some(\"Kanban\")|Some(\"/docs/cours/vues/expert.vues\")|expert|[\"parcours\", \"titre\"]"
        );
    }
}

/// Hauteur approximative d'un bloc jamais dessiné (sert seulement à réserver la place hors écran).
fn estimate_height(b: &md_core::Block, th: &Theme, width: f32) -> f32 {
    use md_core::BlockKind as K;
    let line = th.base * 1.45;
    let lines = |s: &str| s.trim_end_matches('\n').split('\n').count().max(1) as f32;
    let src = b.source.as_str();
    match &b.kind {
        K::Text => {
            let cpl = (width / (th.base * 0.55)).max(10.0);
            let h: f32 = src
                .trim_end_matches('\n')
                .split('\n')
                .map(|l| {
                    let rows = ((l.chars().count() as f32) / cpl).ceil().max(1.0);
                    let scale = if l.starts_with('#') { 1.6 } else { 1.0 };
                    rows * line * scale
                })
                .sum();
            h + 8.0
        }
        K::Code { .. } => lines(src) * th.base * 1.3 + 44.0,
        K::Table => lines(src) * (line + 6.0) + 40.0,
        K::Image => 220.0,
        K::Mermaid => 260.0,
        K::Include => 180.0,
        K::Frontmatter => lines(src) * (line + 4.0) + 60.0,
        K::Toc => 120.0,
        _ => lines(src) * line + 24.0,
    }
}

#[cfg(test)]
mod static_tests {
    use super::*;

    #[test]
    fn two_editors_do_not_share_widget_ids() {
        // the blocks are numbered by document: without a salt the editors of two tabs would share the keyboard focus
        let (mut a, mut b) = (MarkdownEditor::new("a"), MarkdownEditor::new("a"));
        let ia = a.scoped(|_| widgets::widget_id(1));
        let ib = b.scoped(|_| widgets::widget_id(1));
        assert_ne!(ia, ib);
        assert_eq!(ia, a.scoped(|_| widgets::widget_id(1)), "stable for one editor");
    }

    #[test]
    fn show_static_headings_and_links() {
        let mut ed = MarkdownEditor::new(
            "---\ntitre: x\n---\n\n# Un\n\ntexte [lien](https://a.b) fin\n\n## Deux\n\nfin\n",
        );
        let ctx = egui::Context::default();
        let mut lay = StaticLayout::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 3000.0))),
                ..Default::default()
            },
            |ui| {
                lay = ed.show_static(ui);
            },
        );
        out.textures_delta.clear();
        assert_eq!(lay.headings.len(), 2);
        assert_eq!(lay.headings[0].text, "Un");
        assert!(lay.headings[1].y > lay.headings[0].y);
        assert_eq!(lay.links.len(), 1);
        assert_eq!(lay.links[0].url, "https://a.b");
        assert!(lay.height > 50.0);
    }
}

#[cfg(all(test, feature = "mermaid"))]
mod mermaid_async_tests {
    use super::*;

    #[test]
    fn mermaid_renders_in_background() {
        let mut ed = MarkdownEditor::new("```mermaid\ngraph TD\n A-->B\n```\n");
        let ctx = egui::Context::default();
        let mut ready = false;
        for _ in 0..200 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ed.show(ui);
            });
            out.textures_delta.clear();
            if ed
                .st
                .mermaid
                .values()
                .any(|r| matches!(r, media::Rendered::Ok(_)))
            {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(ready, "le rendu mermaid asynchrone n'a pas abouti");
    }
}

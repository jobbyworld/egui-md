//! Éditeur WYSIWYG façon Typora / Obsidian (`docs/PLAN-WYSIWYG.md`).
//!
//! Un seul texte Markdown, une seule sélection (en octets) qui traverse librement les lignes ;
//! la syntaxe est retirée du rendu sauf là où la sélection la touche ; préfixes de liste, de tâche
//! et de citation dessinés dans la gouttière (puce, numéro, case, barre). Le modèle (texte,
//! transactions, annulation, structure, commandes) est dans `md_core::live` ; ce module fait la
//! mise en page (virtualisée), l'entrée (souris, clavier, IME, presse-papiers) et le rendu.

mod actions;
pub use actions::{CALLOUTS, Command};
use actions::Request;
mod complete;
mod context_menu;
pub use context_menu::plain_text;
mod list_dialog;
mod task_dialog;
mod search;
mod snippets;
mod layout;
mod table_edit;
mod widgets;

use std::cell::RefCell;
use std::rc::Rc;

use egui::text::CCursor;
use egui::{
    Align2, Color32, CursorIcon, Event, EventFilter, FontId, Id, ImeEvent, Key, Modifiers, Pos2, Rect,
    Sense, Stroke, Ui, pos2, vec2,
};
use md_core::live::commands::{self, prev_char, word_at, word_left, word_right};
use md_core::live::syntax::{LineKind, Marker, Structure};
use md_core::live::{Doc, EditKind, Sel};

use layout::{CODE_PAD_X, Caches, Layout, LayoutParams, Opts, Role};
use md_core::live::syntax::WidgetKind;
use table_edit::{Outcome, TableEdit};
use widgets::{Env, WidgetState};

use crate::theme::Theme;
use crate::floating_toc::{FloatingToc, TocItem};
use crate::{EmbedHost, IncludeResolver, Overflow, PropType, PropertyHost, StaticHeading, StaticLayout, StaticLink, TypeMap, WideBlocks, WikiHost};
use md_core::live::Change;

pub use md_core::live as model;

pub struct Output {
    pub changed: bool,
    pub response: egui::Response,
    /// lien cliqué (Cmd/Ctrl+clic, ou clic simple en lecture seule)
    pub link_clicked: Option<String>,
    /// lien wiki cliqué : cible brute (`note#section`)
    pub wikilink_clicked: Option<String>,
    /// mention cliquée (`@joachim` → `joachim`, `@[Jean Dupont]` → `Jean Dupont`)
    pub mention_clicked: Option<String>,
    /// une image collée (⌘V, « Coller » du menu) : à l'hôte de l'enregistrer et d'insérer son lien
    /// (`attach::save_image`, `attach::markdown_for`, [`MarkdownEditor::insert_on_own_line`])
    pub pasted_image: Option<std::sync::Arc<egui::ColorImage>>,
    /// des fichiers collés (un texte fait d'URI `file://`) : à l'hôte d'insérer leurs liens (`attach::markdown_for`)
    pub pasted_files: Vec<std::path::PathBuf>,
    /// des fichiers déposés sur l'éditeur (`dropped_files` d'egui, le pointeur sur l'éditeur)
    pub dropped_files: Vec<std::path::PathBuf>,
    /// « Image… » choisi dans le menu contextuel ([`MarkdownEditor::set_image_picker`]) : l'hôte ouvre son sélecteur
    pub pick_image: bool,
}

/// Clé de validité d'une mise en page : texte, sélection, révélation, largeur, thème, numéros de titres.
type LayKey = (u64, Sel, bool, u32, u32, bool, bool, u64);

/// Déclare une fois par contexte les familles du vrai gras / italique ([`crate::fonts::install`]).
fn install_fonts_once(ctx: &egui::Context) {
    let id = egui::Id::new("egui-md-fonts-installed");
    if !ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        crate::fonts::install(ctx);
        ctx.data_mut(|d| d.insert_temp(id, true));
    }
}

pub struct MarkdownEditor {
    pub doc: Doc,
    id_salt: Id,
    /// abscisse visée par ↑/↓ (relative au widget)
    desired_x: Option<f32>,
    /// plage source du texte de préédition IME en cours
    preedit: Option<std::ops::Range<usize>>,
    /// glisser commencé dans le widget (sélection à la souris)
    dragging: bool,
    /// unité du glisser en cours : caractère (1 clic), mot (2 clics), ligne (3 clics), avec la plage de départ
    drag_unit: DragUnit,
    /// dernier appui (instant, position, nombre de clics rapprochés) : double et triple clic comptés à l'appui
    last_press: Option<(f64, Pos2, u8)>,
    caches: Rc<RefCell<Caches>>,
    /// (version du texte, structure, copie du texte)
    st: Option<(u64, Rc<Structure>, Rc<str>)>,
    lay: Option<(LayKey, Layout)>,
    /// un clic simple suit les liens (sinon Cmd/Ctrl+clic)
    plain_link_click: bool,
    opts: Opts,
    ws: WidgetState,
    pub(crate) base_dir: Option<std::path::PathBuf>,
    document_path: Option<std::path::PathBuf>,
    pub(crate) embed: Option<Rc<dyn EmbedHost>>,
    pub(crate) resolver: Option<IncludeResolver>,
    vars: std::collections::HashMap<String, String>,
    /// rendu statique en cours (export) : widgets rendus de façon synchrone
    exporting: bool,
    /// le bloc de code copié par son bouton (début du bloc dans le texte) et quand : le bouton montre une coche un instant
    copied: Option<(usize, f64)>,
    /// table en cours d'édition cellule par cellule, et son rectangle (écran) à la dernière frame
    table_edit: Option<TableEdit>,
    table_rect: Option<Rect>,
    /// lien suivi dans une table en édition (rendu à la sortie de la frame)
    pending_link: Option<(String, bool)>,
    /// id du widget (pour lui rendre le focus en sortant d'une table)
    widget_id: Option<Id>,
    /// numérotation des titres au début du texte (note incluse sous un titre)
    numbering_start: md_core::NumberingState,
    /// panneau des propriétés : hôte, repli, dernière erreur, rectangle (écran) à la dernière frame
    props: Option<Rc<dyn PropertyHost>>,
    fm_open: bool,
    fm_error: Option<String>,
    fm_rect: Option<Rect>,
    /// types imposés aux propriétés (hôte, ou choisis dans le panneau) ; `prop_types_changed` : choix à enregistrer
    prop_types: std::collections::HashMap<String, PropType>,
    prop_types_changed: bool,
    /// « Ajouter une propriété » : le champ d'ajout prendra le focus
    fm_focus_add: bool,
    /// colonne de contenu : largeur maximale, largeur par défaut, place (0 gauche … 1 droite)
    max_width: Option<f32>,
    default_width: Option<f32>,
    align: f32,
    wide: WideBlocks,
    overflow: Overflow,
    table_overflow: Option<Overflow>,
    max_image_width: Option<f32>,
    mermaid_theme: Option<String>,
    /// sections repliées (rang global des titres, comme `TocItem::index`)
    folded: std::collections::BTreeSet<usize>,
    /// admonitions repliables dont l'état a été changé d'un clic (rang parmi les admonitions)
    callouts_flipped: std::collections::BTreeSet<usize>,
    floating_toc: bool,
    /// taille du texte normal (titres et code en sont des multiples) ; `None` : celle de l'`ui` de l'hôte
    text_size: Option<f32>,
    /// feuille de style (tailles, graisses, citations, admonitions, propriétés, chevrons)
    sheet: Rc<crate::StyleSheet>,
    toc: FloatingToc,
    toc_items: Vec<TocItem>,
    /// titre (rang global) vers lequel défiler à la prochaine frame
    scroll_to: Option<usize>,
    wiki: Option<Rc<dyn WikiHost>>,
    /// menu de complétion ouvert ; début de la requête fermée par Échap (ne pas rouvrir)
    menu: Option<complete::Menu>,
    menu_closed: Option<usize>,
    /// rectangle du menu de complétion à la dernière frame
    menu_rect: Option<Rect>,
    slash_menu: bool,
    emoji_completion: bool,
    mention_completion: bool,
    /// recherche ouverte ; occurrences et occurrence courante de la frame ; barre déjà dessinée par `show`
    search: Option<search::Search>,
    hits: Vec<std::ops::Range<usize>>,
    hit_cur: Option<usize>,
    bar_drawn: bool,
    /// faire défiler jusqu'au caret à la prochaine frame
    scroll_caret: bool,
    /// défilement de la zone de `show` : dernier relevé, valeur à appliquer à la prochaine frame
    scroll_offset: f32,
    pending_scroll: Option<f32>,
    /// suivi des tâches à la Obsidian Tasks : `✅ date` / `❌ date`, récurrence
    task_tracking: bool,
    /// date du jour imposée par l'hôte (sinon celle du système, UTC)
    today: Option<String>,
    /// menu des états d'une case ouvert par un clic droit : `[` de la case, position (écran)
    task_menu: Option<(usize, Pos2)>,
    /// rendre le focus à la prochaine frame (après une commande de l'hôte)
    want_focus: bool,
    /// fenêtre de saisie demandée pendant ce rendu (ouverte à la fin du rendu)
    request: Option<Request>,
    /// fenêtre de saisie ouverte (tâche, bloc de liste)
    dialog: Option<Dialog>,
    /// le menu du clic droit ([`MarkdownEditor::set_context_menu`])
    context_menu: bool,
    /// « Image… » dans le menu du clic droit
    image_picker: bool,
    /// « Coller comme texte brut » : le prochain collage perd sa mise en forme
    paste_plain: bool,
    // ce que ce rendu rend à l'hôte (voir `Output`)
    pick_image: bool,
    pasted_image: Option<std::sync::Arc<egui::ColorImage>>,
    pasted_files: Vec<std::path::PathBuf>,
    dropped_files: Vec<std::path::PathBuf>,
}

/// Largeur de la marge des numéros de titres et des chevrons de repli.
const NUMBERS_W: f32 = 56.0;
const CHEVRON_W: f32 = 20.0;
/// Délai maximal (s) et écart maximal (points) entre deux appuis d'un double ou triple clic.
const MULTI_CLICK_DELAY: f64 = 0.4;
const MULTI_CLICK_SLOP: f32 = 6.0;

/// Unité de la sélection à la souris.
#[derive(Clone, Debug, PartialEq)]
enum DragUnit {
    Char,
    Word(std::ops::Range<usize>),
    Line(std::ops::Range<usize>),
}

/// Contexte de mise en page d'une frame.
struct Frame<'a> {
    ui: &'a Ui,
    th: &'a Theme,
    width: f32,
    focused: bool,
}

/// Le document d'une note qu'on ouvre : le caret juste après le frontmatter (au début, il l'afficherait en source).
fn opened_doc(markdown: &str) -> Doc {
    let mut doc = Doc::new(markdown);
    let fm = md_core::frontmatter::split(markdown).0.len();
    if fm > 0 {
        doc.set_sel(Sel::caret(fm));
    }
    doc
}

impl MarkdownEditor {
    pub fn new(markdown: &str) -> Self {
        MarkdownEditor {
            doc: opened_doc(markdown),
            id_salt: Id::new("egui_md_live"),
            desired_x: None,
            preedit: None,
            dragging: false,
            drag_unit: DragUnit::Char,
            last_press: None,
            caches: Default::default(),
            st: None,
            lay: None,
            plain_link_click: true,
            opts: Opts { hl: Some(shared_highlighter()), ..Default::default() },
            ws: WidgetState::default(),
            base_dir: None,
            document_path: None,
            embed: None,
            resolver: None,
            vars: Default::default(),
            exporting: false,
            copied: None,
            table_edit: None,
            table_rect: None,
            pending_link: None,
            widget_id: None,
            numbering_start: Default::default(),
            props: None,
            fm_open: true,
            fm_error: None,
            fm_rect: None,
            prop_types: Default::default(),
            prop_types_changed: false,
            fm_focus_add: false,
            max_width: None,
            default_width: None,
            align: 0.5,
            wide: WideBlocks::default(),
            overflow: Overflow::default(),
            table_overflow: None,
            max_image_width: None,
            mermaid_theme: None,
            folded: Default::default(),
            callouts_flipped: Default::default(),
            floating_toc: false,
            text_size: Some(crate::theme::TEXT_SIZE),
            sheet: Rc::new(crate::StyleSheet::default()),
            toc: FloatingToc::default(),
            toc_items: vec![],
            scroll_to: None,
            wiki: None,
            menu: None,
            menu_closed: None,
            menu_rect: None,
            slash_menu: true,
            emoji_completion: true,
            mention_completion: true,
            search: None,
            hits: vec![],
            hit_cur: None,
            bar_drawn: false,
            scroll_caret: false,
            scroll_offset: 0.0,
            pending_scroll: None,
            task_tracking: false,
            today: None,
            task_menu: None,
            want_focus: false,
            request: None,
            dialog: None,
            context_menu: false,
            image_picker: false,
            paste_plain: false,
            pick_image: false,
            pasted_image: None,
            pasted_files: vec![],
            dropped_files: vec![],
        }
    }

    /// Suivi des tâches à la Obsidian (extension Tasks) : cocher écrit `✅ AAAA-MM-JJ`, annuler `❌ AAAA-MM-JJ`
    /// (retirés en décochant) ; une tâche récurrente (`🔁 every week`) cochée laisse au-dessus d'elle sa
    /// prochaine occurrence, dates avancées. Désactivé par défaut (cocher ne change que la case).
    pub fn set_task_tracking(&mut self, on: bool) {
        self.task_tracking = on;
    }

    /// Date du jour (`AAAA-MM-JJ`) pour les échéances et les dates de fin ; `None` : celle du système (UTC ;
    /// aucune en WASM, où l'hôte doit la donner).
    pub fn set_today(&mut self, date: Option<&str>) {
        self.today = date.map(str::to_string);
    }

    /// Date du jour utilisée (`AAAA-MM-JJ`).
    pub fn today(&self) -> Option<String> {
        self.today.clone().or_else(system_today)
    }

    /// Tâches du texte (cases `- [ ]`, `- [/]`, `- [x]`…) avec leur état, leur texte, leurs métadonnées
    /// (📅 échéance, ⏫ priorité, 🔁 récurrence… ou champs `[due:: …]`) et leurs étiquettes, pour que l'hôte
    /// les indexe.
    pub fn tasks(&mut self) -> Vec<md_core::live::tasks::Task> {
        let (st, text) = self.sync_structure();
        md_core::live::tasks::tasks(&text, &st)
    }

    /// Met la case dont le `[` est à l'octet `checkbox` (voir [`Self::tasks`]) dans l'état `status`
    /// (`' '`, `'x'`, `'/'`, `'-'`…), avec le suivi de [`Self::set_task_tracking`].
    pub fn set_task_status(&mut self, checkbox: usize, status: char) {
        let today = self.task_tracking.then(|| self.today()).flatten();
        commands::set_task_status(&mut self.doc, checkbox, status, today.as_deref(), 0.0);
    }

    /// Défilement vertical de la zone de `show` à la dernière frame (à garder dans l'historique de l'hôte).
    pub fn scroll_offset(&self) -> f32 {
        self.scroll_offset
    }

    /// Remet la zone de `show` à ce défilement à la prochaine frame (retour dans l'historique).
    pub fn set_scroll_offset(&mut self, y: f32) {
        self.pending_scroll = Some(y);
    }

    /// Ouvre la barre de recherche (Cmd+F).
    pub fn open_search(&mut self) {
        let s = self.search.get_or_insert_with(Default::default);
        s.focus = true;
    }

    pub fn close_search(&mut self) {
        self.search = None;
        self.hits.clear();
        self.hit_cur = None;
    }

    pub fn set_search_query(&mut self, q: &str) {
        let s = self.search.get_or_insert_with(Default::default);
        s.query = q.to_string();
        s.cur = 0;
    }

    /// Barre de recherche : occurrences, navigation, remplacement.
    fn search_ui(&mut self, ui: &mut Ui) {
        let Some(mut s) = self.search.take() else { return };
        let mut hits = search::matches(&self.doc.text, &s.query, s.case);
        let cmd = search::bar(ui, &mut s, hits.len(), self.id_salt.with("search"));
        let now = ui.input(|i| i.time);
        let go = |me: &mut Self, hits: &[std::ops::Range<usize>], k: usize| {
            if let Some(r) = hits.get(k) {
                me.doc.set_sel(Sel::new(r.start, r.end));
                me.scroll_caret = true;
            }
        };
        match cmd {
            search::Cmd::None => {}
            search::Cmd::Go(k) => go(self, &hits, k),
            search::Cmd::ReplaceOne => {
                let k = s.cur.min(hits.len() - 1);
                let r = hits[k].clone();
                self.doc.edit(r, &s.replace, EditKind::Other, now);
                hits = search::matches(&self.doc.text, &s.query, s.case);
                if !hits.is_empty() {
                    s.cur = k % hits.len();
                    go(self, &hits, s.cur);
                }
            }
            search::Cmd::ReplaceAll => {
                let changes = hits.iter().map(|r| Change::new(r.clone(), s.replace.clone())).collect();
                self.doc.apply(changes, None, EditKind::Other, now);
                hits.clear();
            }
            search::Cmd::Close => {
                self.close_search();
                if let Some(w) = self.widget_id {
                    ui.memory_mut(|m| m.request_focus(w));
                }
                return;
            }
        }
        self.hit_cur = (!hits.is_empty()).then(|| s.cur.min(hits.len() - 1));
        self.hits = hits;
        self.search = Some(s);
    }

    /// Menu `/` en début de ligne : insère un titre, une liste, un bloc de code, une table…
    /// La fenêtre « Tâche » de l'éditeur (dates en mots ou au calendrier, récurrence, priorité, dépendances) : un clic
    /// sur une pastille (📅, 🔁…) l'ouvre sur ce champ, « Modifier la tâche… » au clic droit d'une case et « Tâche… »
    /// au menu `/` l'ouvrent en entier ; un bloc `[todo]` / `[done]` / `[mention]` choisi au menu `/` ouvre ses réglages.
    /// Ce qu'elles écrivent arrive dans [`Output::changed`]. Voir aussi [`Self::open_task_dialog`].
    pub fn set_task_editor(&mut self, on: bool) {
        // appelée à chaque rendu par un hôte : la mise en page n'est refaite que si l'option change
        if self.opts.task_editor != on {
            self.opts.task_editor = on;
            self.lay = None;
        }
    }

    /// Le menu du clic droit dans le document : annuler / rétablir, couper, copier, coller (aussi en texte brut),
    /// tout sélectionner, mise en forme, lien, type de bloc, supprimer le bloc. Coller passe par le presse-papiers
    /// du système (`ViewportCommand::RequestPaste`). Les cases à cocher et les tableaux gardent leur menu.
    pub fn set_context_menu(&mut self, on: bool) {
        self.context_menu = on;
    }

    /// « Image… » dans le menu du clic droit : son choix arrive dans [`Output::pick_image`] (l'hôte ouvre son
    /// sélecteur de fichier).
    pub fn set_image_picker(&mut self, on: bool) {
        self.image_picker = on;
    }

    /// Insère un texte sur sa propre ligne (une image) : un saut de ligne avant ou après la sélection s'il manque,
    /// pour qu'il ne se colle pas au texte voisin (`![…](…)# Titre`).
    pub fn insert_on_own_line(&mut self, text: &str) {
        let (t, sel) = (&self.doc.text, self.doc.sel);
        let (a, b) = (sel.min(), sel.max());
        let before = if a == 0 || t[..a].ends_with('\n') { "" } else { "\n" };
        let after = if b == t.len() || t[b..].starts_with('\n') { "" } else { "\n" };
        self.run(Command::InsertText(format!("{before}{text}{after}")));
    }

    pub fn set_slash_menu(&mut self, on: bool) {
        self.slash_menu = on;
    }

    /// Complétion des mentions après `@` : les personnes déjà mentionnées dans le texte et celles de
    /// [`WikiHost::suggest_mentions`].
    pub fn set_mention_completion(&mut self, on: bool) {
        self.mention_completion = on;
    }

    /// Mentions du texte (`@joachim`, `@[Jean Dupont]`, `@[Léa : relire]`), hors code, liens et lignes de blocs,
    /// dans l'ordre : personne, action, position, ligne, texte de la ligne, tâche éventuelle, étiquettes.
    pub fn mentions(&mut self) -> Vec<md_core::live::tasks::MentionRef> {
        let (st, text) = self.sync_structure();
        md_core::live::tasks::mention_refs(&text, &st)
    }

    /// Complétion des émojis `:nom` (feature `emoji`).
    pub fn set_emoji_completion(&mut self, on: bool) {
        self.emoji_completion = on;
    }

    /// Largeur maximale de la colonne de contenu (centrée selon `set_align`).
    pub fn set_max_width(&mut self, width: Option<f32>) {
        self.max_width = width;
    }

    /// Largeur de la colonne quand `set_max_width` n'a pas de valeur (`None` : toute la largeur).
    pub fn set_default_width(&mut self, width: Option<f32>) {
        self.default_width = width;
    }

    /// Place de la colonne : 0 à gauche, 0,5 au centre (défaut), 1 à droite.
    pub fn set_align(&mut self, align: f32) {
        self.align = align.clamp(0.0, 1.0);
    }

    /// Widgets dessinés dans toute la largeur disponible, hors de la colonne.
    pub fn set_wide_blocks(&mut self, wide: WideBlocks) {
        self.wide = wide;
    }

    /// Tableaux, images et schémas plus larges que la colonne : réduits (défaut) ou défilement horizontal.
    pub fn set_overflow(&mut self, mode: Overflow) {
        self.overflow = mode;
    }

    /// Débordement propre aux tableaux (`None` : celui de `set_overflow`).
    pub fn set_table_overflow(&mut self, mode: Option<Overflow>) {
        self.table_overflow = mode;
    }

    /// Largeur maximale des images.
    pub fn set_max_image_width(&mut self, width: Option<f32>) {
        self.max_image_width = width;
    }

    /// Thème Mermaid (`None` : selon le thème clair / sombre).
    pub fn set_mermaid_theme(&mut self, theme: Option<&str>) {
        self.mermaid_theme = theme.map(str::to_string);
    }

    /// Sections repliables : un chevron dans la marge de chaque titre.
    pub fn set_fold_sections(&mut self, on: bool) {
        self.opts.fold_sections = on;
    }

    /// Nombre de titres du texte.
    pub fn heading_count(&self) -> usize {
        self.with_structure(|st| st.lines.iter().filter(|l| l.heading_no.is_some()).count())
    }

    /// La structure à jour (celle en cache si le texte n'a pas changé, sinon calculée pour l'occasion).
    fn with_structure<R>(&self, f: impl FnOnce(&Structure) -> R) -> R {
        match &self.st {
            Some((v, st, _)) if *v == self.doc.version => f(st),
            _ => f(&Structure::with_numbering(&self.doc.text, &self.numbering_start)),
        }
    }

    /// Rangs (globaux, comme `TocItem::index`) des titres dont la section est repliée.
    pub fn folded_headings(&self) -> Vec<usize> {
        self.folded.iter().copied().collect()
    }

    pub fn set_folded_headings(&mut self, indices: &[usize]) {
        self.folded = if self.opts.fold_sections { indices.iter().copied().collect() } else { Default::default() };
        self.sync_folds();
    }

    fn sync_folds(&mut self) {
        let f: std::collections::BTreeSet<usize> = self.folded.clone();
        if *self.opts.folded != f {
            self.opts.folded = Rc::new(f);
        }
        self.opts.fold_base = self.numbering_start.count;
    }

    /// Feuille de style : [`crate::StyleSheet::default`] (le rendu de Rustidian), [`crate::StyleSheet::egui_md`] (l'ancien rendu), ou une
    /// feuille composée (chaque réglage est un champ public).
    pub fn set_style_sheet(&mut self, sheet: crate::StyleSheet) {
        if *self.sheet != sheet {
            self.sheet = Rc::new(sheet);
            self.lay = None;
        }
    }

    /// Feuille de style en cours.
    pub fn style_sheet(&self) -> &crate::StyleSheet {
        &self.sheet
    }

    /// Taille du texte normal (15 par défaut, comme Claude) ; titres et code en sont des multiples. `None` : la taille
    /// du texte de l'`ui` de l'hôte.
    pub fn set_text_size(&mut self, size: Option<f32>) {
        if self.text_size != size {
            self.text_size = size;
            self.lay = None;
        }
    }

    /// Sommaire flottant (pastille en haut à droite de la zone de défilement de `show`).
    pub fn set_floating_toc(&mut self, on: bool) {
        self.floating_toc = on;
    }

    /// Fait défiler jusqu'au titre de rang `index` (`TocItem::index`) à la prochaine frame.
    pub fn scroll_to_heading(&mut self, index: usize) {
        self.scroll_to = Some(index);
    }

    /// Titres du texte et leur position à l'écran à la dernière frame (sommaire de l'hôte).
    pub fn toc_items(&self) -> Vec<TocItem> {
        self.toc_items.clone()
    }

    /// Liens wiki : existence des cibles (lien atténué si absente) et suggestions après `[[`.
    pub fn set_wikilink_host(&mut self, host: impl WikiHost + 'static) {
        let host: Rc<dyn WikiHost> = Rc::new(host);
        let h = host.clone();
        self.opts.wiki_exists = Some(Rc::new(move |t: &str| h.exists(t) != Some(false)));
        self.wiki = Some(host);
        self.lay = None;
    }

    /// Mode source : toute la syntaxe visible en police à chasse fixe, sans widgets ni gouttière
    /// (même texte, même annulation, même recherche ; comme le « mode source » d'Obsidian).
    pub fn set_source_mode(&mut self, on: bool) {
        if on != self.opts.source {
            self.opts.source = on;
            self.lay = None;
            self.table_edit = None;
        }
    }

    pub fn is_source_mode(&self) -> bool {
        self.opts.source
    }

    /// Largeur de la marge de gauche (numéros de titres).
    fn gutter(&self) -> f32 {
        if self.opts.source {
            return 0.0;
        }
        let numbers = if self.opts.heading_numbers { NUMBERS_W } else { 0.0 };
        numbers + if self.folds_left() { CHEVRON_W } else { 0.0 }
    }

    /// Chevrons de repli des titres dans la marge de gauche ([`crate::FoldSide::Left`]).
    fn folds_left(&self) -> bool {
        self.opts.fold_sections && self.sheet.fold_side == crate::FoldSide::Left
    }

    /// Largeur de la marge de droite (chevrons de repli des titres : à gauche, ils croiseraient le sommaire flottant).
    fn right_gutter(&self) -> f32 {
        if self.opts.source || !self.opts.fold_sections || self.folds_left() { 0.0 } else { CHEVRON_W }
    }

    /// Types, éditeurs et format des propriétés du frontmatter (voir [`PropertyHost`]).
    pub fn set_property_host(&mut self, host: impl PropertyHost + 'static) {
        self.props = Some(Rc::new(host));
    }

    /// Types imposés aux propriétés, par-dessus ceux de l'hôte (par exemple ceux enregistrés par l'application).
    /// L'utilisateur les change dans le panneau (clic sur l'icône du type, clic droit sur la ligne) : voir
    /// [`Self::property_types`] et [`Self::take_property_types_changed`].
    pub fn set_property_types(&mut self, types: std::collections::HashMap<String, PropType>) {
        self.prop_types = types;
    }

    /// Types imposés aux propriétés (donnés par [`Self::set_property_types`] ou choisis dans le panneau).
    pub fn property_types(&self) -> &std::collections::HashMap<String, PropType> {
        &self.prop_types
    }

    /// Impose (ou retire, `None`) le type d'une propriété.
    pub fn set_property_type(&mut self, key: &str, ty: Option<PropType>) {
        match ty {
            Some(t) => self.prop_types.insert(key.to_string(), t),
            None => self.prop_types.remove(key),
        };
        self.prop_types_changed = true;
    }

    /// `true` une fois après qu'un type a été choisi dans le panneau (l'hôte l'enregistre).
    pub fn take_property_types_changed(&mut self) -> bool {
        std::mem::take(&mut self.prop_types_changed)
    }

    /// Ouvre le panneau des propriétés et met le focus sur « ajouter une propriété » ; sans frontmatter, en crée un
    /// (vide) en tête du document.
    pub fn add_property(&mut self) {
        if md_core::frontmatter::split(&self.doc.text).0.is_empty() {
            let block = "---\n---\n";
            let sel = self.doc.sel.map(&[Change::new(0..0, block.to_string())]);
            // le caret reste après les propriétés (dedans, elles s'afficheraient en source)
            let sel = if sel.min() < block.len() { Sel::caret(block.len()) } else { sel };
            self.doc.apply(vec![Change::new(0..0, block.to_string())], Some(sel), EditKind::Block, 0.0);
        }
        self.fm_open = true;
        self.fm_focus_add = true;
    }

    /// La numérotation des titres continue `start` (texte inclus sous un titre d'un autre document).
    pub fn set_numbering_start(&mut self, start: md_core::NumberingState) {
        if start != self.numbering_start {
            self.numbering_start = start;
            self.st = None;
            self.lay = None;
        }
    }

    /// État de la numérotation à la fin du texte (pour numéroter ce qui suit).
    pub fn numbering_end(&self) -> md_core::NumberingState {
        self.with_structure(|st| st.numbering_end())
    }

    /// Dossier des chemins relatifs (images).
    pub fn set_base_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.base_dir = Some(dir.into());
    }

    /// Le chemin du document donné par [`Self::set_document_path`].
    pub fn document_path(&self) -> Option<&std::path::Path> {
        self.document_path.as_deref()
    }

    /// Couleur des titres (`None` : celle du texte fort du thème).
    pub fn set_heading_color(&mut self, color: Option<Color32>) {
        if self.opts.heading_color != color {
            self.opts.heading_color = color;
            self.lay = None;
        }
    }

    /// Fichier du document : sert de dossier de base et est transmis aux inclusions de l'hôte.
    pub fn set_document_path(&mut self, path: impl Into<std::path::PathBuf>) {
        let p = path.into();
        if let Some(d) = p.parent() {
            self.base_dir = Some(d.to_path_buf());
        }
        self.document_path = Some(p);
    }

    /// Contenu des notes incluses par `![[note]]` / `![[note#section]]`.
    pub fn set_include_resolver(&mut self, f: impl Fn(&str) -> Option<String> + 'static) {
        self.resolver = Some(std::sync::Arc::new(f));
    }

    /// Widget des inclusions de format étendu (`![[x.vues]]`, `![[x.base]]`).
    pub fn set_embed_host(&mut self, host: impl EmbedHost + 'static) {
        self.embed = Some(Rc::new(host));
    }

    /// Variable de contexte transmise aux inclusions de l'hôte.
    pub fn set_variable(&mut self, name: &str, value: &str) {
        self.vars.insert(name.to_string(), value.to_string());
    }

    /// Un clic simple suit les liens (défaut) ; `false` : Cmd/Ctrl+clic, et le clic simple place le caret.
    pub fn set_plain_link_click(&mut self, on: bool) {
        self.plain_link_click = on;
    }

    /// Numéros de section (`1.2.3`) devant les titres (affichés, jamais écrits dans le texte).
    pub fn set_heading_numbers(&mut self, on: bool) {
        self.opts.heading_numbers = on;
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Id::new(salt);
        self
    }

    pub fn text(&self) -> &str {
        &self.doc.text
    }

    /// Le Markdown du document (exactement le texte édité).
    pub fn to_markdown(&self) -> String {
        self.doc.text.clone()
    }

    /// Remplace tout le texte (nouvelle note) : historique, sélection et état d'édition remis à zéro.
    pub fn set_markdown(&mut self, markdown: &str) {
        if markdown == self.doc.text {
            return;
        }
        self.doc = opened_doc(markdown);
        self.st = None;
        self.lay = None;
        self.menu = None;
        self.table_edit = None;
        self.preedit = None;
    }

    /// Nombre de lignes mises en page lors de la dernière frame (virtualisation).
    pub fn laid_out_lines(&self) -> usize {
        self.lay.as_ref().map_or(0, |l| l.1.built_count())
    }

    /// Structure du texte actuel (recalculée seulement quand le texte change).
    pub fn structure(&mut self) -> Rc<Structure> {
        self.sync_structure().0
    }

    fn sync_structure(&mut self) -> (Rc<Structure>, Rc<str>) {
        let v = self.doc.version;
        if self.st.as_ref().is_none_or(|s| s.0 != v) {
            self.caches.borrow_mut().inline.collect();
            self.st = Some((v, Rc::new(Structure::with_numbering(&self.doc.text, &self.numbering_start)), Rc::from(self.doc.text.as_str())));
        }
        let s = self.st.as_ref().unwrap();
        (s.1.clone(), s.2.clone())
    }

    fn key(&self, f: &Frame) -> LayKey {
        let reveal = f.focused;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&(self.opts.folded.as_ref(), self.opts.callouts_flipped.as_ref(), self.opts.fold_base, self.opts.margin_numbers, self.opts.fold_sections, self.opts.source), &mut h);
        std::hash::Hash::hash(&f.th.sheet_key, &mut h);
        // l'atlas des glyphes vidé par egui : les galleys gardés pointent dans l'ancien, tout est remis en page
        std::hash::Hash::hash(&crate::atlas_epoch(f.ui.ctx()), &mut h);
        let opts = std::hash::Hasher::finish(&h);
        (self.doc.version, self.doc.sel, reveal, f.width.to_bits(), f.th.base.to_bits(), f.th.dark, self.opts.heading_numbers, opts)
    }

    /// Mise en page valide pour l'état actuel : celle passée en argument si elle l'est encore, sinon une nouvelle.
    fn layout(&mut self, f: &Frame, prev: Option<(LayKey, Layout)>) -> (LayKey, Layout) {
        let key = self.key(f);
        if let Some(p) = prev {
            if p.0 == key {
                return p;
            }
            // seule la sélection (ou le focus) a changé : mise à jour partielle
            let (k, lay) = p;
            if (k.0, k.3, k.4, k.5, k.6, k.7) == (key.0, key.3, key.4, key.5, key.6, key.7) {
                return (key, lay.reselect(self.doc.sel, key.2));
            }
        }
        let (st, text) = self.sync_structure();
        let lay = Layout::new(LayoutParams {
            ctx: f.ui.ctx(),
            text,
            st,
            sel: self.doc.sel,
            focused: key.2,
            width: f.width,
            th: f.th,
            caches: self.caches.clone(),
            opts: self.opts.clone(),
        });
        (key, lay)
    }

    /// L'éditeur dans sa propre zone de défilement (avec le sommaire flottant).
    pub fn show(&mut self, ui: &mut Ui) -> Output {
        self.search_keys(ui);
        if self.search.is_some() {
            self.search_ui(ui);
            self.bar_drawn = true;
        }
        let mut out = None;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(self.id_salt.with("scroll"));
        if let Some(y) = self.pending_scroll.take() {
            area = area.vertical_scroll_offset(y);
        }
        // l'éditeur remplit la hauteur visible : un clic sous la dernière ligne (focus, menu du clic droit) lui revient
        let scrolled = area.show_viewport(ui, |ui, viewport| {
            out = Some(with_text_size(ui, self.text_size, |ui| self.show_flow_inner(ui, viewport.height())));
        });
        self.scroll_offset = scrolled.state.clamped_offset().y;
        if self.floating_toc {
            // le sommaire flottant s'arrête au niveau 3 (comme celui de Claude)
            // avec les numéros des titres seulement s'ils sont affichés
            let numbers = self.opts.heading_numbers;
            let items: Vec<TocItem> = self
                .toc_items
                .iter()
                .filter(|t| t.depth < 3)
                .map(|t| TocItem { number: if numbers { t.number.clone() } else { String::new() }, ..t.clone() })
                .collect();
            if let Some(k) = self.toc.show(ui, scrolled.inner_rect, self.scroll_offset, &items) {
                self.scroll_to = items.get(k).map(|t| t.index);
                ui.ctx().request_repaint();
            }
        }
        self.bar_drawn = false;
        crate::hand_over_clickables(ui.ctx());
        out.unwrap()
    }

    /// Cmd+F : ouvre la recherche (avec la sélection d'une ligne comme requête).
    fn search_keys(&mut self, ui: &Ui) {
        let focused = self.widget_id.is_some_and(|w| ui.memory(|m| m.has_focus(w)));
        if (focused || self.search.is_some()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            let sel = self.doc.selected().to_string();
            self.open_search();
            if !sel.is_empty() && !sel.contains('\n') {
                self.set_search_query(&sel);
            }
        }
    }

    /// L'éditeur dans le flux de l'`ui` (la zone de défilement est celle de l'hôte).
    pub fn show_flow(&mut self, ui: &mut Ui) -> Output {
        let out = with_text_size(ui, self.text_size, |ui| self.show_flow_inner(ui, 0.0));
        crate::hand_over_clickables(ui.ctx());
        out
    }

    /// `min_height` : la hauteur que la zone de saisie occupe au moins (la hauteur visible quand l'éditeur a sa
    /// propre zone de défilement).
    fn show_flow_inner(&mut self, ui: &mut Ui, min_height: f32) -> Output {
        // la fenêtre de saisie d'abord : ce qu'elle écrit compte dans `changed` de ce rendu
        self.dialog_ui(ui.ctx());
        #[cfg(feature = "svg-text")]
        crate::svgtext::install(ui.ctx());
        if !self.bar_drawn {
            self.search_keys(ui);
            if self.search.is_some() {
                self.search_ui(ui);
            }
        }
        self.sync_folds();
        self.opts.margin_numbers = self.opts.heading_numbers && !self.opts.source;
        let today = self.today();
        if self.opts.today.as_deref() != today.as_deref() {
            self.opts.today = today.map(Rc::from);
            self.lay = None;
        }
        if self.sheet.fonts == crate::TextFonts::Bundled {
            install_fonts_once(ui.ctx());
        }
        let th = Theme::with_sheet(ui, self.sheet.clone());
        let id = ui.make_persistent_id(self.id_salt);
        // colonne de contenu et marge
        let avail = ui.available_width();
        let col_w = self.max_width.or(self.default_width).map_or(avail, |w| w.min(avail));
        let gutter = self.gutter();
        let col_x = (avail - col_w) * self.align;
        let width = (col_w - gutter - self.right_gutter()).max(80.0);
        let full_min = ui.cursor().min;
        let origin = full_min.to_vec2() + vec2(col_x + gutter, 0.0);
        let clip = ui.clip_rect();
        let visible = (clip.min.y - origin.y - 50.0)..(clip.max.y - origin.y + 50.0);
        // une commande de l'hôte (barre d'outils, menu) rend le focus à l'éditeur
        // (pas tant qu'une fenêtre de saisie est ouverte : elle le rendra en se fermant)
        if self.dialog.is_none() && std::mem::take(&mut self.want_focus) {
            ui.memory_mut(|m| m.request_focus(id));
            self.scroll_caret = true;
        }
        // une fenêtre de saisie ouverte garde le clavier
        if self.dialog.is_some() && ui.memory(|m| m.has_focus(id)) {
            ui.memory_mut(|m| m.surrender_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let prev = self.lay.take();
        let (key, mut lay) = self.layout(&Frame { ui, th: &th, width, focused }, prev);
        lay.prepare(visible.clone());

        let (full, _) = ui.allocate_exact_size(vec2(avail, lay.height.max(th.base * 2.0).max(min_height)), Sense::hover());
        let rect = Rect::from_min_size(origin.to_pos2(), vec2(width, full.height()));
        let resp = ui.interact(full, id, Sense::click_and_drag());
        // Cmd/Ctrl tenu (état courant ou modificateurs de l'appui) : suivre le lien
        let cmd = ui.input(|i| {
            i.modifiers.command
                || i.events.iter().any(|e| matches!(e, Event::PointerButton { pressed: true, modifiers, .. } if modifiers.command))
        });
        let follow = cmd || self.plain_link_click;
        let mut link_clicked = None;
        let mut wikilink_clicked = None;
        let editing_here = |p: Pos2| self.table_rect.is_some_and(|r| r.contains(p));
        // lien dans une cellule de table affichée : un clic le suit (sans Cmd), le reste de la cellule s'édite
        let cell_link = match resp.hover_pos() {
            Some(p) if !self.opts.source && !editing_here(p) => table_link(&lay, p - origin, &th, ui),
            _ => None,
        };
        let hover_link = cell_link.clone().or_else(|| resp.hover_pos().and_then(|p| lay.link_under((p - origin).to_vec2())));
        if resp.hovered() {
            // main : lien suivable, ou case à cocher cliquable
            let over_task = !self.opts.source && resp.hover_pos().is_some_and(|p| task_hit(&lay, p - origin, &th).is_some());
            let over_pill = hover_link.as_ref().is_some_and(|(u, _)| u.starts_with(layout::TASK_FIELD_PREFIX));
            // hors des champs du panneau des propriétés, rien ne s'y saisit : la flèche
            let over_fm = resp.hover_pos().is_some_and(|p| self.fm_rect.is_some_and(|r| r.contains(p)));
            let icon = if (follow && hover_link.is_some()) || cell_link.is_some() || over_task || over_pill {
                CursorIcon::PointingHand
            } else if over_fm {
                CursorIcon::Default
            } else {
                CursorIcon::Text
            };
            ui.ctx().set_cursor_icon(icon);
        }

        let version0 = self.doc.version;
        let sel0 = self.doc.sel;
        let mut moved = false; // caret déplacé au clavier → défilement
        let now = ui.input(|i| i.time);

        // ---------------- souris
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let shift = ui.input(|i| i.modifiers.shift);
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        // clic dans une table affichée : édition de la cellule (le focus va au champ de la cellule)
        // un appui sur le nœud lié d'un diagramme est pour son lien (zones de la frame d'avant, redessinées plus bas)
        let diagram_links = std::mem::take(&mut self.ws.link_rects);
        self.ws.static_links.clear();
        let over_diagram_link = pointer.is_some_and(|p| diagram_links.iter().any(|r| r.contains(p)));
        let in_table = over_diagram_link || pointer.is_some_and(|p| self.table_rect.is_some_and(|r| r.contains(p)) || self.fm_rect.is_some_and(|r| r.contains(p)));
        // la cellule visée : à l'appui on ne fait rien (le caret n'entre pas dans la table), l'édition
        // commence au relâchement (un clic terminé hors du champ lui retirerait le focus)
        let over_table = match pointer {
            Some(p) if resp.hovered() && !in_table && !shift && !cmd && cell_link.is_none() && !self.opts.source => table_hit(&lay, p - origin, &th, ui),
            _ => None,
        };
        let table_target = if resp.clicked() { over_table.clone() } else { None };
        if pressed && resp.hovered() && !focused && over_table.is_none() && !in_table {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if let Some(p) = pointer {
            let local = p - origin;
            if pressed && resp.hovered() && !in_table && over_table.is_none() {
                self.table_edit = None;
            }
            if let Some(te) = table_target.clone() {
                {
                    // le caret du document sort de la table (sinon elle s'afficherait en source)
                    let w = lay.st.widgets.iter().find(|w| w.range.start == te.start).map(|w| w.range.end);
                    if let Some(end) = w {
                        self.doc.set_sel(Sel::caret((end + 1).min(self.doc.text.len())));
                    }
                    self.table_edit = Some(te);
                    if focused {
                        ui.memory_mut(|m| m.surrender_focus(id));
                    }
                }
            } else if pressed && resp.hovered() && !in_table && over_table.is_none() {
                let task = if self.opts.source { None } else { task_hit(&lay, local, &th) };
                if let Some(at) = task {
                    let today = self.task_tracking.then(|| self.today()).flatten();
                    commands::toggle_task(&mut self.doc, at, today.as_deref(), now);
                } else if let Some(f) = hover_link.as_ref().and_then(|(u, _)| u.strip_prefix(layout::TASK_FIELD_PREFIX)) {
                    // pastille de tâche : la fenêtre de saisie de l'hôte, sur ce champ
                    let field = f.chars().next().and_then(md_core::live::tasks::emoji_field);
                    let b = lay.src_at(local.to_vec2());
                    let end = self.doc.line_end(b);
                    self.doc.set_sel(Sel::caret(end));
                    if let Some(draft) = self.task() {
                        self.request = Some(Request::Task { draft, field });
                    }
                } else if let (true, Some((url, wiki))) = (follow || cell_link.is_some(), hover_link.clone()) {
                    if wiki { wikilink_clicked = Some(url) } else { link_clicked = Some(url) }
                } else {
                    let b = lay.src_at(local.to_vec2());
                    // clics rapprochés au même endroit : 2 = mot, 3 = ligne, puis on recommence
                    let count = match self.last_press {
                        Some((t, q, n)) if now - t <= MULTI_CLICK_DELAY && (q - p).length() <= MULTI_CLICK_SLOP && !shift => n % 3 + 1,
                        _ => 1,
                    };
                    self.last_press = Some((now, p, count));
                    self.drag_unit = match count {
                        2 => DragUnit::Word(word_at(&self.doc.text, b)),
                        3 => DragUnit::Line(self.line_range(b)),
                        _ => DragUnit::Char,
                    };
                    self.doc.set_sel(match &self.drag_unit {
                        DragUnit::Word(r) | DragUnit::Line(r) => Sel::new(r.start, r.end),
                        DragUnit::Char if shift => Sel::new(self.doc.sel.anchor, b),
                        DragUnit::Char => Sel::caret(b),
                    });
                    self.doc.break_group();
                    self.dragging = true;
                    self.desired_x = None;
                }
            }
            if self.dragging && ui.input(|i| i.pointer.primary_down()) {
                let b = lay.src_at(local.to_vec2());
                let sel = match &self.drag_unit {
                    DragUnit::Char => Sel::new(self.doc.sel.anchor, b),
                    // par mots / par lignes : la plage de départ reste sélectionnée, l'autre bout s'aligne sur l'unité
                    DragUnit::Word(r0) | DragUnit::Line(r0) => {
                        let r = if matches!(self.drag_unit, DragUnit::Word(_)) { word_at(&self.doc.text, b) } else { self.line_range(b) };
                        if r.start < r0.start { Sel::new(r0.end, r.start) } else { Sel::new(r0.start, r.end.max(r0.end)) }
                    }
                };
                self.doc.set_sel(sel);
                if !rect.contains(p) {
                    ui.scroll_to_rect(Rect::from_center_size(p, vec2(1.0, 1.0)), None);
                }
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        // clic droit sur une case : menu des états (à faire, en cours, faite, annulée, reportée…)
        if resp.secondary_clicked()
            && !self.opts.source
            && let Some(p) = resp.interact_pointer_pos()
            && let Some(at) = task_hit(&lay, p - origin, &th)
        {
            self.task_menu = Some((at, p));
        }
        // clic droit dans le panneau des propriétés : c'est son menu (le caret n'y entre pas, il l'afficherait en source)
        let fm_click = resp.secondary_clicked() && resp.interact_pointer_pos().is_some_and(|p| self.fm_rect.is_some_and(|r| r.contains(p)));
        // clic droit ailleurs : le caret y va, sauf dans la sélection (que le menu contextuel de l'hôte garde)
        if resp.secondary_clicked()
            && !fm_click
            && self.task_menu.is_none()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let b = lay.src_at((p - origin).to_vec2());
            if !self.doc.sel.range().contains(&b) {
                self.doc.set_sel(Sel::caret(b));
                self.doc.break_group();
            }
            ui.memory_mut(|m| m.request_focus(id));
        }
        self.task_menu_ui(ui, id, &th, now);
        if self.context_menu && self.task_menu.is_none() && self.dialog.is_none() && !fm_click {
            resp.context_menu(|ui| self.context_menu_ui(ui));
        }

        // ---------------- clavier / IME / presse-papiers
        let focused = ui.memory(|m| m.has_focus(id));
        // des fichiers déposés : sur l'éditeur (ou sans position du pointeur, l'éditeur ayant le focus)
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dropped: Vec<std::path::PathBuf> =
                ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
            if !dropped.is_empty() && (resp.contains_pointer() || (focused && ui.input(|i| i.pointer.hover_pos().is_none()))) {
                self.dropped_files = dropped;
            }
        }
        if focused {
            // l'éditeur se déclare comme champ de saisie : `ctx.text_edit_focused()` est vrai pour l'hôte
            // (raccourcis globaux comme Échap = fermer, qui ne doivent pas agir pendant la frappe)
            egui::text_edit::TextEditState::default().store(ui.ctx(), id);
        }
        let f = Frame { ui, th: &th, width, focused };
        let mut kl = (key, lay);
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
                )
            });
            // menu de complétion : ses touches passent avant celles de l'éditeur
            if let Some(mut m) = self.menu.take() {
                match complete::keys(ui, &mut m) {
                    complete::Action::Accept(k) => self.accept_menu(&m, k, now),
                    complete::Action::Close => self.menu_closed = Some(m.start),
                    complete::Action::None => self.menu = Some(m),
                }
            }
            let events = ui.input(|i| i.events.clone());
            let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
            for ev in events {
                // un événement précédent a pu changer le texte : la structure doit suivre
                kl = self.layout(&f, Some(kl));
                let lay = &kl.1;
                match ev {
                    Event::Text(t) if self.preedit.is_none() => self.doc.insert(&t, EditKind::Typing, now),
                    Event::Copy => {
                        if !self.doc.sel.is_empty() {
                            ui.ctx().copy_text(self.doc.selected().to_string());
                        }
                    }
                    Event::Cut => {
                        if !self.doc.sel.is_empty() {
                            ui.ctx().copy_text(self.doc.selected().to_string());
                            self.doc.insert("", EditKind::Other, now);
                        }
                    }
                    Event::Paste(s) => {
                        let plain = std::mem::take(&mut self.paste_plain);
                        #[cfg(not(target_arch = "wasm32"))]
                        if !plain && let Some(files) = crate::attach::files_in_text(&s) {
                            self.pasted_files = files;
                            continue;
                        }
                        let s = if plain { plain_text(&s) } else { s };
                        self.doc.insert(&s.replace("\r\n", "\n"), EditKind::Other, now);
                    }
                    Event::PasteImage(img) => {
                        self.paste_plain = false;
                        self.pasted_image = Some(img);
                    }
                    Event::Ime(ime) => self.ime(ime, now),
                    Event::Key { key, pressed: true, modifiers, .. } => moved |= self.on_key(lay, key, modifiers, mac, now),
                    _ => {}
                }
            }
        }

        // le texte a changé par le clavier de l'éditeur : on quitte l'édition de table
        if self.doc.version != version0 {
            self.table_edit = None;
        }
        self.widget_id = Some(id);
        let changed = self.doc.version != version0;
        if changed || self.doc.sel != sel0 || kl.0 != self.key(&f) {
            // le caret ne reste jamais dans un préfixe dessiné dans la gouttière
            let st = self.structure();
            let s = self.doc.sel;
            let head = if self.opts.source { s.head } else { st.clamp_gutter(s.head) };
            self.doc.sel = Sel::new(if s.is_empty() { head } else { s.anchor }, head);
            kl = self.layout(&f, Some(kl));
            // caret dans une section repliée : elle se déplie (on ne tape pas dans du texte invisible)
            if let Some(o) = kl.1.fold_owner(kl.1.line_of(self.doc.sel.head)) {
                self.folded.remove(&o);
                self.sync_folds();
                kl = self.layout(&f, Some(kl));
            }
            kl.1.prepare(visible);
            ui.ctx().request_repaint();
        }

        self.table_rect = None;
        self.fm_rect = None;
        let first = kl.1.line_at_y(clip.min.y - origin.y);
        let last = kl.1.line_at_y(clip.max.y - origin.y);
        let dirty = self.paint(ui, &kl.1, rect, full, &th, first..=last, focused, moved);
        self.after_paint(ui, &kl.1, rect, full);
        // menu de complétion sous le caret
        // un appui dans le menu retire le focus à l'éditeur : le menu reste affiché le temps du clic
        let over_menu = self.menu_rect.is_some_and(|r| ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| r.contains(p)));
        self.update_menu(focused || (over_menu && self.menu.is_some()));
        if self.menu.is_none() {
            self.menu_rect = None;
        }
        if let (true, Some(m)) = (focused || over_menu, self.menu.clone()) {
            let cr = kl.1.caret_rect(self.doc.sel.head).translate(origin);
            let shown = complete::show(ui, id.with("menu"), cr.left_bottom() + vec2(0.0, 4.0), cr.top() - 4.0, &m);
            self.menu_rect = Some(shown.rect);
            let (picked, hovered) = (shown.picked, shown.hovered);
            if let (Some(k), Some(cur)) = (hovered, self.menu.as_mut()) {
                cur.sel = k;
            }
            if let Some(k) = picked {
                self.accept_menu(&m, k, ui.input(|i| i.time));
                ui.memory_mut(|mem| mem.request_focus(id));
                self.lay = None;
                ui.ctx().request_repaint();
            }
        }
        // un widget a pris une autre hauteur que prévu : nouvelle mise en page à la prochaine frame
        self.lay = if dirty { None } else { Some(kl) };
        if dirty {
            ui.ctx().request_repaint();
        }
        if let Some((u, w)) = self.pending_link.take() {
            if w { wikilink_clicked = Some(u) } else { link_clicked = Some(u) }
        }
        // une fenêtre demandée (menu `/`, pastille, clic droit) : affichée dès la frame suivante
        if let Some(r) = self.request.take() {
            self.open_request(r);
            ui.ctx().request_repaint();
        }
        let mention_clicked = link_clicked.as_deref().and_then(|u| u.strip_prefix(layout::MENTION_PREFIX)).map(str::to_string);
        if mention_clicked.is_some() {
            link_clicked = None;
        }
        Output {
            changed,
            response: resp,
            link_clicked,
            wikilink_clicked,
            mention_clicked,
            pasted_image: self.pasted_image.take(),
            pasted_files: std::mem::take(&mut self.pasted_files),
            dropped_files: std::mem::take(&mut self.dropped_files),
            pick_image: std::mem::take(&mut self.pick_image),
        }
    }

    /// Rendu en lecture seule de tout le document (sans virtualisation ni syntaxe révélée), à la largeur
    /// de l'`ui` : point d'entrée de l'export PDF. Renvoie la position des titres et des liens.
    pub fn show_static(&mut self, ui: &mut Ui) -> StaticLayout {
        with_text_size(ui, self.text_size, |ui| self.show_static_inner(ui))
    }

    fn show_static_inner(&mut self, ui: &mut Ui) -> StaticLayout {
        #[cfg(feature = "svg-text")]
        crate::svgtext::install(ui.ctx());
        // la date du jour (échéances dépassées), comme `show`
        let today = self.today();
        if self.opts.today.as_deref() != today.as_deref() {
            self.opts.today = today.map(Rc::from);
            self.lay = None;
        }
        if self.sheet.fonts == crate::TextFonts::Bundled {
            install_fonts_once(ui.ctx());
        }
        let th = Theme::with_sheet(ui, self.sheet.clone());
        // colonne de contenu (comme `show`), sans marge : les numéros de titres sont dans le texte
        let avail = ui.available_width();
        let col_w = self.max_width.or(self.default_width).map_or(avail, |w| w.min(avail));
        let col_x = (avail - col_w) * self.align;
        let width = col_w;
        let (st, text) = self.sync_structure();
        let mut lay = Layout::new(LayoutParams {
            ctx: ui.ctx(),
            text,
            st,
            sel: Sel::default(),
            focused: false,
            width,
            th: &th,
            caches: self.caches.clone(),
            opts: layout::Opts { hide_frontmatter: true, margin_numbers: false, folded: Default::default(), ..self.opts.clone() },
        });
        lay.prepare(0.0..f32::INFINITY);
        let (full, _) = ui.allocate_exact_size(vec2(avail, lay.height), Sense::hover());
        let rect = Rect::from_min_size(full.min + vec2(col_x, 0.0), vec2(width, lay.height));
        let n = lay.views.len();
        self.exporting = true;
        self.ws.collected.clear();
        self.ws.static_links.clear();
        let dirty = self.paint(ui, &lay, rect, full, &th, 0..=n - 1, false, false);
        self.exporting = false;
        if dirty {
            // hauteurs des widgets apprises : l'appel suivant sera exact
            ui.ctx().request_repaint();
        }
        let origin = rect.min.to_vec2();
        let mut out = StaticLayout { height: lay.height, ..Default::default() };
        for i in 0..n {
            let l = &lay.st.lines[i];
            let o = (origin + lay.origin(i)).to_pos2();
            if let LineKind::Heading(level) = l.kind {
                // texte affiché, sans numéro ni syntaxe masquée
                let b = lay.built(i);
                let text: String = b.segs.iter().filter(|s| s.shown).map(|s| &lay.text[s.src.clone()]).collect();
                // le numéro : le texte ajouté à l'affichage, sans source
                let shown: Vec<char> = b.galley.text().chars().collect();
                let number: String = b
                    .segs
                    .iter()
                    .filter(|s| !s.shown && s.src.is_empty() && !s.disp.is_empty())
                    .map(|s| shown[s.disp.start.min(shown.len())..s.disp.end.min(shown.len())].iter().collect::<String>())
                    .collect();
                let number = number.trim().to_string();
                out.headings.push(StaticHeading { level, text: text.trim().to_string(), number, y: o.y - rect.min.y, height: lay.views[i].h });
            }
            // les liens des cellules d'une table (rectangles de la table affichée)
            if let Role::WidgetTop(k) = lay.views[i].role {
                let w = &lay.st.widgets[k];
                if w.kind == WidgetKind::Table {
                    if let Some((_, wr)) = lay.widget_rect(i) {
                        let scroll = self.table_overflow.unwrap_or(self.overflow) == Overflow::Scroll;
                        let at = origin + wr.min.to_vec2();
                        for (r, url) in widgets::table_links(ui, &lay.text[w.range.clone()], &th, if scroll { f32::INFINITY } else { wr.width() }) {
                            out.links.push(StaticLink { rect: r.translate(at), url });
                        }
                    }
                }
            }
            if matches!(lay.views[i].role, Role::Hidden | Role::WidgetTop(_)) {
                continue;
            }
            let b = lay.built(i);
            for (r, url, _) in b.links.iter().filter(|l| !l.1.starts_with(layout::MENTION_PREFIX)) {
                for rr in range_rects(&lay, i, r.start, r.end) {
                    out.links.push(StaticLink { rect: rr.translate(o.to_vec2()), url: url.clone() });
                }
            }
        }
        // les nœuds liés des diagrammes et des SVG (leur cible telle qu'écrite)
        out.links.append(&mut self.ws.static_links);
        // titres et liens des notes incluses (signets et liens du PDF)
        for (top, sl) in self.ws.collected.drain(..) {
            for h in sl.headings {
                out.headings.push(StaticHeading { y: top + h.y - rect.min.y, ..h });
            }
            out.links.extend(sl.links);
        }
        out.headings.sort_by(|a, b| a.y.total_cmp(&b.y));
        // sommaire de l'hôte (positions à l'écran de ce rendu)
        self.toc_items.clear();
        for (i, l) in lay.st.lines.iter().enumerate() {
            if let (Some(no), Some(gi)) = (&l.heading_no, lay.heading_index(i)) {
                let y = rect.min.y + lay.views[i].y;
                self.toc_items.push(TocItem { index: gi, depth: no.matches('.').count(), number: no.clone(), text: heading_text(&lay.text[l.start..l.end]), y });
            }
        }
        out
    }

    /// Ouvre / met à jour / ferme le menu de complétion selon le texte avant le caret : lien wiki après
    /// `[[`, menu `/` en début de ligne, émoji après `:nom`.
    fn update_menu(&mut self, focused: bool) {
        let s = self.doc.sel;
        let found = if focused && s.is_empty() { self.menu_query(s.head) } else { None };
        let Some((start, items)) = found else {
            self.menu = None;
            self.menu_closed = None;
            return;
        };
        if self.menu_closed == Some(start) || items.is_empty() {
            self.menu = None;
            return;
        }
        let sel = self.menu.as_ref().filter(|m| m.start == start).map_or(0, |m| m.sel.min(items.len() - 1));
        self.menu = Some(complete::Menu { start, items, sel });
    }

    fn menu_query(&self, head: usize) -> Option<(usize, Vec<complete::Item>)> {
        let text = &self.doc.text;
        if let Some((start, q)) = complete::wiki_query(text, head) {
            let items = self.wiki.as_ref().map(|w| w.suggest(&q)).unwrap_or_default();
            return Some((start, items.into_iter().map(|t| complete::Item { label: t.clone(), insert: format!("{t}]]"), detail: String::new() }).collect()));
        }
        // les fonctions de l'ancien éditeur comptent en caractères
        let ch = text[..head].chars().count();
        let byte = |c: usize| snippets::byte_of(text, c);
        // une ligne de tâche, après la case : ses champs (`/`), ses dates, sa récurrence, ses dépendances
        if self.slash_menu
            && let Some((range, draft)) = md_core::live::taskdraft::task_at(text, head)
        {
            let body = range.start + draft.prefix.len() + 3;
            if head > body {
                let today = self.today().and_then(|t| md_core::live::tasks::parse_date(&t));
                let all = self.st.as_ref().map(|(_, st, t)| md_core::live::tasks::tasks(t, st)).unwrap_or_default();
                let open = md_core::live::tasks::open_ids(&all);
                let ids: Vec<(String, String)> = all
                    .iter()
                    .filter_map(|t| t.get(md_core::live::tasks::Field::Id).filter(|id| open.contains(*id)).map(|id| (id.to_string(), t.text.clone())))
                    .collect();
                let taken: Vec<String> = all.iter().filter_map(|t| t.get(md_core::live::tasks::Field::Id)).map(str::to_string).collect();
                if let Some((k, items)) = snippets::task_completion(&text[body..head], today, &ids, &taken) {
                    let items = items.into_iter().map(|(label, insert, detail)| complete::Item { label, insert, detail }).collect();
                    return Some((body + k, items));
                }
            }
        }
        if self.slash_menu
            && let Some((start, q)) = snippets::open_slash(text, ch)
        {
            let mut items: Vec<_> = snippets::slash_matches(&q).into_iter().map(|(label, snip)| complete::Item { label, insert: snip, detail: String::new() }).collect();
            // la fenêtre de saisie des tâches de l'hôte
            let ql = q.to_lowercase();
            if self.opts.task_editor && (ql.is_empty() || ["tache", "tâche", "todo", "action", "task"].iter().any(|w| w.starts_with(&ql))) {
                let at = items.iter().position(|i| i.label == "Liste de tâches").map_or(items.len(), |i| i + 1);
                items.insert(at, complete::Item { label: "Tâche…".into(), insert: snippets::TASK_ITEM.into(), detail: "dates, récurrence, priorité".into() });
            }
            return Some((byte(start), items));
        }
        if self.mention_completion
            && let Some((start, q)) = complete::mention_query(text, head)
        {
            // les personnes déjà mentionnées, puis celles de l'hôte ; sans doublon, filtrées par la requête
            let ql = q.to_lowercase();
            let mut names: Vec<String> = vec![];
            // structure de la dernière frame (son texte, un peu en retard pendant la frappe, suffit pour les noms)
            if let Some((_, st, t)) = &self.st {
                names.extend(md_core::live::tasks::mention_refs(t, st).into_iter().map(|m| m.name));
            }
            if let Some(w) = &self.wiki {
                names.extend(w.suggest_mentions(&q));
            }
            let mut seen = std::collections::HashSet::new();
            let items: Vec<_> = names
                .into_iter()
                .filter(|n| seen.insert(n.to_lowercase()))
                .filter(|n| n.to_lowercase().contains(&ql) && n.to_lowercase() != ql)
                .take(12)
                .map(|n| complete::Item { insert: format!("{} ", complete::mention_text(&n)), label: n, detail: String::new() })
                .collect();
            return Some((start, items));
        }
        if self.emoji_completion
            && let Some((start, q)) = snippets::open_emoji(text, ch)
        {
            let items = snippets::emoji_matches(&q, 12).into_iter().map(|(label, e)| complete::Item { label, insert: e, detail: String::new() }).collect();
            return Some((byte(start), items));
        }
        None
    }

    /// Insère le choix `k` à la place de la requête : lien wiki (et `]]` déjà présent), extrait du menu `/`
    /// (`$0` = caret, `\u{1}` = bloc précédé d'une ligne vide), émoji.
    fn accept_menu(&mut self, m: &complete::Menu, k: usize, now: f64) {
        let Some(it) = m.items.get(k) else { return };
        let head = self.doc.sel.head;
        let mut end = head;
        if it.insert.ends_with("]]") && self.doc.text[head..].starts_with("]]") {
            end += 2;
        }
        let task_dialog = it.insert == snippets::TASK_ITEM;
        let insert = it.insert.trim_start_matches('\u{3}');
        let (block, snip) = match insert.strip_prefix('\u{1}') {
            Some(s) => (true, s),
            None => (false, insert),
        };
        let prev_nonblank = block
            && m.start > 0
            && self.doc.text[..m.start].strip_suffix('\n').is_some_and(|p| p.rsplit('\n').next().is_some_and(|l| !l.trim().is_empty()));
        let lead = if prev_nonblank { "\n" } else { "" };
        let (before, after) = snip.split_once("$0").unwrap_or((snip, ""));
        let caret = m.start + lead.len() + before.len();
        self.doc.apply(vec![Change::new(m.start..end, format!("{lead}{before}{after}"))], Some(Sel::caret(caret)), EditKind::Other, now);
        self.menu = None;
        if block && let Some(b) = md_core::live::blocks::ListBlock::parse(snip.split('\n').next().unwrap_or("").replace("$0", "").as_str()) {
            self.request = Some(Request::ListBlock(b));
        }
        if task_dialog
            && let Some(draft) = self.task()
        {
            self.request = Some(Request::Task { draft, field: None });
        }
    }

    /// Après le rendu : titres et leur position (sommaire), défilement demandé vers un titre.
    fn after_paint(&mut self, ui: &mut Ui, lay: &Layout, rect: Rect, _full: Rect) {
        let origin = rect.min.to_vec2();
        self.toc_items.clear();
        let mut target = None;
        for (i, l) in lay.st.lines.iter().enumerate() {
            let (Some(no), Some(gi)) = (&l.heading_no, lay.heading_index(i)) else { continue };
            let y = origin.y + lay.views[i].y;
            let text = heading_text(&lay.text[l.start..l.end]);
            self.toc_items.push(TocItem { index: gi, depth: no.matches('.').count(), number: no.clone(), text, y });
            if self.scroll_to == Some(gi) {
                target = Some(Rect::from_min_size(pos2(rect.min.x, y), vec2(rect.width(), lay.views[i].h.max(1.0))));
            }
        }
        if let Some(r) = target {
            ui.scroll_to_rect(r, Some(egui::Align::TOP));
            self.scroll_to = None;
        }
    }

    /// Dessine les lignes ; renvoie vrai si un widget a pris une autre hauteur que celle prévue.
    #[allow(clippy::too_many_arguments)]
    /// L'en-tête d'un bloc de code, en haut à droite (comme Claude) : le langage puis le bouton Copier, qui copie le
    /// contenu sans les fences et montre une coche un instant. La zone du bouton s'ajoute à celles des liens des
    /// diagrammes : un appui là n'est pas pour le texte (le caret n'entre pas dans le bloc). Dans un rendu statique
    /// (aide d'une application, export PDF), le bouton ne paraît qu'au survol du bloc : un PDF n'a que le langage.
    #[allow(clippy::too_many_arguments)]
    fn code_header(&mut self, ui: &mut Ui, painter: &egui::Painter, lay: &Layout, cb: &layout::CodeBlock, key: usize, rect: Rect, top: f32, th: &Theme) {
        let now = ui.input(|i| i.time);
        let copied = self.copied.is_some_and(|(at, t)| at == key && now - t < 1.5);
        let side = (th.base * 1.4).round();
        let (x0, x1) = code_x(lay, cb.open, rect);
        let r = Rect::from_min_size(pos2(x1 - CODE_PAD_X + 6.0 - side, top), vec2(side, side));
        let lang = cb.lang.as_str();
        let shown = !self.exporting || copied || {
            let last = &lay.views[cb.body.end.max(cb.open + 1) - 1];
            let first = &lay.views[cb.open];
            let block = Rect::from_min_max(pos2(x0, rect.min.y + first.y), pos2(x1, rect.min.y + last.y + last.h));
            ui.ctx().pointer_hover_pos().is_some_and(|p| block.contains(p) && ui.clip_rect().contains(p))
        };
        if !lang.is_empty() {
            let x = if shown { r.min.x - 4.0 } else { r.max.x };
            painter.text(pos2(x, r.center().y), Align2::RIGHT_CENTER, lang, FontId::proportional(th.base * 0.75), th.weak);
        }
        if !shown {
            return;
        }
        self.ws.link_rects.push(r.intersect(ui.clip_rect()));
        let resp = ui.interact(r, self.id_salt.with(("code_copy", key)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        crate::a11y::label(ui.ctx(), resp.id, "Copier le code");
        let resp = resp.on_hover_text(if copied { "Copié" } else { "Copier le code" });
        if resp.clicked() {
            // le corps sans les fences ni les préfixes `> ` d'une admonition
            ui.ctx().copy_text(cb.text.clone());
            self.copied = Some((key, now));
        }
        let color = if resp.hovered() { th.strong } else { th.weak };
        if resp.hovered() {
            painter.rect_filled(r, 4.0, th.weak.gamma_multiply(0.15));
        }
        let s = Stroke::new(1.3, color);
        let g = r.shrink(side * 0.24);
        if copied {
            // une coche
            painter.line(vec![g.lerp_inside(vec2(0.1, 0.55)), g.lerp_inside(vec2(0.4, 0.85)), g.lerp_inside(vec2(0.95, 0.2))], s);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            // deux feuilles l'une sur l'autre
            let d = g.width() * 0.28;
            let back = Rect::from_min_max(g.min, g.max - vec2(d, d));
            let front = Rect::from_min_max(g.min + vec2(d, d), g.max);
            painter.rect_stroke(back, 2.0, s, egui::StrokeKind::Middle);
            painter.rect_filled(front, 2.0, th.block_bg);
            painter.rect_stroke(front, 2.0, s, egui::StrokeKind::Middle);
        }
    }

    fn paint(&mut self, ui: &mut Ui, lay: &Layout, rect: Rect, full: Rect, th: &Theme, lines: std::ops::RangeInclusive<usize>, focused: bool, moved: bool) -> bool {
        let painter = ui.painter_at(full.expand(2.0));
        let origin = rect.min.to_vec2();
        let sel = self.doc.sel;
        let width = rect.width();
        let mut dirty = false;
        let mut framed: Option<usize> = None;
        let mut carded: Option<usize> = None;
        for i in lines {
            let l = &lay.st.lines[i];
            let v = &lay.views[i];
            // admonition en carte : une seule carte arrondie pour toute l'admonition (blocs inclus), dessinée avant sa
            // première ligne visible, sous les cadres des blocs de code qu'elle contient
            if let Some((k, _, _)) = lay.card_line(i)
                && carded != Some(k)
            {
                carded = Some(k);
                let w = &lay.st.widgets[k];
                if let WidgetKind::Callout { ty, .. } = &w.kind {
                    let bottom = w.lines.clone().filter(|&j| lay.views[j].h > 0.0).map(|j| lay.views[j].y + lay.views[j].h - lay.views[j].extra).fold(f32::MIN, f32::max);
                    if bottom > f32::MIN {
                        let depth = lay.st.lines[w.lines.start].cls.quote.saturating_sub(1);
                        let x0 = rect.min.x + depth as f32 * lay.quote_indent();
                        let r = Rect::from_min_max(pos2(x0, origin.y + lay.views[w.lines.start].y), pos2(rect.max.x, origin.y + bottom));
                        let c = th.sheet.callout_color(ty, th.dark);
                        painter.rect_filled(r, th.sheet.callout.radius, c.gamma_multiply(th.sheet.callout.fill));
                    }
                }
            }
            // bloc de code : un seul cadre arrondi pour tout le bloc, dessiné avant sa première ligne visible
            if let LineKind::Code { block, .. } = l.kind
                && framed != Some(block)
            {
                framed = Some(block);
                let b = &lay.st.code_blocks[block];
                let (a, z) = (lay.line_of(b.start), lay.line_of(b.end.saturating_sub(1)).max(lay.line_of(b.start)));
                let (va, vz) = (&lay.views[a], &lay.views[z]);
                // un diagramme qui remplace sa source a son propre cadre ; en cours d'édition, le cadre entoure la
                // source seule, pas l'aperçu dessous
                if !matches!(va.role, Role::WidgetTop(_) | Role::Hidden) {
                    let (x0, x1) = code_x(lay, a, rect);
                    let r = Rect::from_min_max(pos2(x0, origin.y + va.y), pos2(x1, origin.y + vz.y + vz.h - vz.extra));
                    painter.rect(r, 8.0, th.block_bg, Stroke::new(1.0, th.border), egui::StrokeKind::Inside);
                }
            }
            if v.role == Role::Hidden {
                continue;
            }
            let top = origin.y + v.y;
            // widget (à la place des lignes, ou en aperçu sous la source)
            if let Some((k, wr)) = lay.widget_rect(i) {
                let w = &lay.st.widgets[k];
                let outline: Vec<TocItem> = match w.kind {
                    WidgetKind::Toc(o) => toc_outline(&lay, w.lines.start, o),
                    _ => vec![],
                };
                let block_tasks = if let WidgetKind::Tasks(o) = &w.kind { task_rows(lay, w.lines.start, o) } else { vec![] };
                let block_mentions = if let WidgetKind::Mentions(o) = &w.kind { mention_rows(lay, w.lines.start, o) } else { vec![] };
                let env = Env {
                    th,
                    center: lay.st.lines[w.lines.start].centered,
                    outline: &outline,
                    tasks: &block_tasks,
                    mentions: &block_mentions,
                    today: self.opts.today.as_deref(),
                    base_dir: self.base_dir.as_deref(),
                    document_path: self.document_path.as_deref(),
                    embed: self.embed.as_ref(),
                    resolver: self.resolver.as_ref(),
                    vars: &self.vars,
                    read_only: false,
                    sync: self.exporting,
                    heading_numbers: self.opts.heading_numbers,
                    numbering: matches!(w.kind, WidgetKind::Embed { .. }).then(|| lay.st.numbering_before(w.lines.start)),
                    table_scroll: self.table_overflow.unwrap_or(self.overflow) == Overflow::Scroll,
                    image_scroll: self.overflow == Overflow::Scroll,
                    max_image_width: self.max_image_width,
                    mermaid_theme: self.mermaid_theme.as_deref(),
                };
                let mut wr = wr.translate(origin);
                // widget « large » : toute la largeur disponible, hors de la colonne
                let wide = match w.kind {
                    WidgetKind::Table => self.wide.table,
                    WidgetKind::Image { .. } => self.wide.image,
                    WidgetKind::Mermaid => self.wide.mermaid,
                    _ => false,
                };
                if wide {
                    wr = Rect::from_min_max(pos2(full.min.x, wr.min.y), pos2(full.max.x, wr.max.y));
                }
                let id = egui::Id::new(("live_widget", self.id_salt, k));
                let editing = self.table_edit.as_ref().is_some_and(|t| t.start == w.range.start) && v.role == Role::WidgetTop(k);
                let h = if w.kind == WidgetKind::Frontmatter && v.role == Role::WidgetTop(k) {
                    // panneau des propriétés : chaque modification réécrit le frontmatter (ses lignes seules)
                    let end = (w.range.end + 1).min(lay.text.len());
                    let src = lay.text[w.range.start..end].to_string();
                    let inner: Rc<dyn PropertyHost> = self.props.clone().unwrap_or_else(|| Rc::new(TypeMap::default()));
                    let host: Rc<dyn PropertyHost> = if self.prop_types.is_empty() {
                        inner
                    } else {
                        Rc::new(crate::props::Layered { types: self.prop_types.clone(), inner })
                    };
                    let (ro, mut open, mut err) = (false, self.fm_open, self.fm_error.take());
                    let mut type_change = None;
                    let focus_add = std::mem::take(&mut self.fm_focus_add);
                    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(wr).id_salt(id), |ui| {
                        crate::props::panel(
                            ui,
                            crate::props::Panel {
                                th,
                                read_only: ro,
                                host,
                                id,
                                open: &mut open,
                                raw: None,
                                error: &mut err,
                                type_change: &mut type_change,
                                focus_add,
                            },
                            &src,
                            &mut |_| {},
                        )
                    });
                    self.fm_open = open;
                    self.fm_error = err;
                    if let Some((key, ty)) = type_change {
                        self.set_property_type(&key, Some(ty));
                    }
                    // le chevron de repli « à gauche » est dessiné dans la marge, hors du panneau : la zone
                    // réservée l'inclut, sinon son clic place aussi le caret dans le frontmatter (affiché en source)
                    let mut fm = r.response.rect;
                    fm.min.x -= 24.0;
                    self.fm_rect = Some(fm);
                    if let Some(new) = r.inner
                        && new != src
                    {
                        let now = ui.input(|i| i.time);
                        self.doc.apply(vec![Change::new(w.range.start..end, new)], None, EditKind::Block, now);
                        dirty = true;
                    }
                    r.response.rect.height()
                } else if editing {
                    let src = lay.text[w.range.clone()].to_string();
                    let mut te = self.table_edit.take().unwrap();
                    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(wr).id_salt(id), |ui| table_edit::show(ui, th, &src, &mut te, id));
                    self.table_rect = Some(r.response.rect);
                    match r.inner {
                        Outcome::None => self.table_edit = Some(te),
                        Outcome::Link(u, w) => {
                            self.table_edit = Some(te);
                            self.pending_link = Some((u, w));
                        }
                        Outcome::Changed(new) => {
                            let now = ui.input(|i| i.time);
                            self.doc.edit(w.range.clone(), &new, EditKind::Block, now);
                            // le caret du document reste juste après la table
                            let after = (w.range.start + new.len() + 1).min(self.doc.text.len());
                            self.doc.sel = if sel.max() <= w.range.start { sel } else { Sel::caret(after) };
                            self.table_edit = Some(te);
                            dirty = true;
                        }
                        Outcome::Exit(after) => {
                            let len = self.doc.text.len();
                            let p = if after { (w.range.end + 1).min(len) } else { w.range.start.saturating_sub(1) };
                            self.doc.set_sel(Sel::caret(p));
                            if let Some(wid) = self.widget_id {
                                ui.memory_mut(|m| m.request_focus(wid));
                            }
                            dirty = true;
                        }
                    }
                    r.response.rect.height()
                } else {
                    widgets::show(ui, &mut self.ws, &env, &w.kind, &lay.text[w.range.clone()], wr, id)
                };
                if let Some(gi) = self.ws.jump.take() {
                    self.scroll_to = Some(gi);
                    ui.ctx().request_repaint();
                }
                if let Some(at) = self.ws.task_toggle.take() {
                    let today = self.task_tracking.then(|| self.today()).flatten();
                    commands::toggle_task(&mut self.doc, at, today.as_deref(), ui.input(|i| i.time));
                    dirty = true;
                }
                if let Some(at) = self.ws.task_goto.take() {
                    // le caret à la fin de la ligne de la tâche
                    self.doc.set_sel(Sel::caret(self.doc.line_end(at)));
                    self.scroll_caret = true;
                    if let Some(wid) = self.widget_id {
                        ui.memory_mut(|m| m.request_focus(wid));
                    }
                    dirty = true;
                }
                if std::mem::take(&mut self.ws.edit_source) {
                    // « Voir la source » : le caret au début de la première ligne du bloc, après la fence
                    let src = &lay.text[w.range.clone()];
                    let p = w.range.start + src.find('\n').map_or(src.len(), |n| n + 1);
                    self.doc.set_sel(Sel::caret(p.min(w.range.end)));
                    if let Some(wid) = self.widget_id {
                        ui.memory_mut(|m| m.request_focus(wid));
                    }
                    dirty = true;
                }
                if let Some(link) = self.ws.link.take() {
                    self.pending_link = Some(link);
                    ui.ctx().request_repaint();
                }
                dirty |= lay.record_widget_h(k, h, wr.height());
                if focused && sel.min() <= w.range.start && sel.max() >= w.range.end && !sel.is_empty() && v.role != Role::Preview(k) {
                    painter.rect_filled(wr, 2.0, th.sel_fill);
                }
                if let Role::WidgetTop(_) = v.role {
                    continue;
                }
            }
            let o = origin + lay.origin(i);
            let g = lay.galley(i);
            let row0 = g.rows.first().map_or(g.size().y * 0.5, |r| r.rect().center().y);
            let line_h = v.h - v.extra;
            // callout : fond teinté et barre de couleur ; code : langage en haut à droite
            let mut callout = None;
            if let (false, Some(k)) = (self.opts.source, l.widget) {
                let w = &lay.st.widgets[k];
                match &w.kind {
                    WidgetKind::Callout { ty, .. } => {
                        let c = th.sheet.callout_color(ty, th.dark);
                        match lay.card_line(i) {
                            // carte (déjà peinte) : l'icône du type devant le titre
                            Some((_, true, _)) => {
                                // le bord gauche de l'icône sur celui du texte de l'admonition
                                let size = th.base * 1.05;
                                let at = pos2(o.x - lay.card_icon_w() + size * 0.5, o.y + row0);
                                crate::style::paint_callout_icon(&painter, at, size, ty, c);
                            }
                            Some(_) => {}
                            None => {
                                painter.rect_filled(Rect::from_min_size(pos2(rect.min.x, top), vec2(width, line_h)), 0.0, c.gamma_multiply(th.sheet.callout.fill));
                                painter.line_segment([pos2(rect.min.x + 4.0, top), pos2(rect.min.x + 4.0, top + line_h)], Stroke::new(3.0, c));
                            }
                        }
                        callout = Some(c);
                        // admonition repliable : un chevron à droite du titre la (dé)plie ; dans le rendu statique (PDF),
                        // seulement au survol du titre
                        let cy = o.y + row0;
                        let hit = Rect::from_center_size(pos2(rect.min.x + width - 12.0, cy), vec2(18.0, 18.0));
                        let title = Rect::from_min_size(pos2(rect.min.x, top), vec2(width, line_h));
                        let shown = !self.exporting || ui.rect_contains_pointer(title);
                        if let (true, true, Some(folded), Some(ord)) = (shown, i == w.lines.start, lay.callout_folded(k), lay.callout_ord(k)) {
                            let r = ui.interact(hit, self.id_salt.with(("callout_fold", ord)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                            self.ws.link_rects.push(hit.intersect(ui.clip_rect()));
                            crate::a11y::label(ui.ctx(), r.id, if folded { "Déplier" } else { "Replier" });
                            crate::style::chevron(ui, hit.shrink(3.0), !folded, if r.hovered() { th.strong } else { c });
                            if r.clicked() {
                                if !self.callouts_flipped.remove(&ord) {
                                    self.callouts_flipped.insert(ord);
                                }
                                self.opts.callouts_flipped = Rc::new(self.callouts_flipped.clone());
                                dirty = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            // bloc de code (aussi dans une admonition) : langage et bouton Copier en haut à droite
            if let (false, &LineKind::Code { block, fence: false }) = (self.opts.source, &l.kind)
                && !l.widget.is_some_and(|k| lay.st.widgets[k].kind == WidgetKind::Mermaid)
            {
                let cb = lay.code_block(block);
                if cb.body.start == i {
                    self.code_header(ui, &painter, lay, &cb, lay.st.code_blocks[block].start, rect, top, th);
                }
            }
            // marge : numéro de section et chevron de repli des titres
            if let (false, LineKind::Heading(level), Some(no)) = (self.opts.source, &l.kind, &l.heading_no) {
                let cy = o.y + row0;
                // bord gauche du numéro dans la marge (le chevron de gauche se place devant)
                let mut margin_x = rect.min.x - 4.0;
                if self.opts.margin_numbers && !self.exporting {
                    let font = th.text_font((th.heading_size(*level as usize) * 0.62).max(th.base * 0.8), crate::Weight::Regular, false).0;
                    let r = painter.text(pos2(rect.min.x - 8.0, cy), Align2::RIGHT_CENTER, no, font, Color32::from_gray(140));
                    margin_x = r.min.x - 4.0;
                }
                if self.opts.fold_sections && !self.exporting
                    && let Some(gi) = lay.heading_index(i)
                {
                    let cx = if self.folds_left() { margin_x - 9.0 } else { rect.max.x + CHEVRON_W / 2.0 };
                    let hit = Rect::from_center_size(pos2(cx, cy), vec2(18.0, 18.0));
                    let r = ui.interact(hit, egui::Id::new(("live_fold", self.id_salt, gi)), Sense::click());
                    let folded = self.folded.contains(&gi);
                    // visible au survol de la ligne du titre, ou replié
                    let line = Rect::from_min_max(pos2(full.min.x, top), pos2(full.max.x, top + v.h));
                    let near = ui.rect_contains_pointer(line) || r.hovered();
                    if folded || near {
                        crate::style::chevron(ui, hit.shrink(3.0), !folded, if r.hovered() { th.strong } else { th.weak });
                    }
                    crate::a11y::label(ui.ctx(), r.id, if folded { "Déplier la section" } else { "Replier la section" });
                    if r.clicked() {
                        if folded {
                            self.folded.remove(&gi);
                        } else {
                            self.folded.insert(gi);
                        }
                        dirty = true;
                    }
                    r.on_hover_cursor(CursorIcon::PointingHand);
                }
            }
            let quote_bars = if self.opts.source { 0 } else { l.cls.quote };
            let qs = th.sheet.quote;
            let bar = match qs.bar {
                crate::QuoteBar::Muted => th.weak.gamma_multiply(0.6),
                crate::QuoteBar::Accent => th.link,
            };
            for q in (callout.is_some() as usize)..quote_bars {
                // la barre au bord gauche du retrait, sur toute la hauteur de la ligne (les lignes se touchent)
                let x = rect.min.x + q as f32 * qs.indent + 4.0;
                let r = Rect::from_min_max(pos2(x - qs.bar_width * 0.5, top), pos2(x + qs.bar_width * 0.5, top + v.h));
                painter.rect_filled(r, 0.0, bar);
            }
            if l.kind == LineKind::Rule && !v.revealed {
                let y = top + v.h * 0.5;
                painter.line_segment([pos2(o.x, y), pos2(rect.max.x, y)], Stroke::new(1.0, th.weak));
            }
            if let (false, Some(li)) = (self.opts.source, &l.cls.list) {
                let cy = o.y + row0;
                let cx = o.x - 12.0;
                match (&li.task, &li.marker) {
                    (Some((_, status)), _) => paint_checkbox(&painter, pos2(cx, cy), *status, th),
                    (None, Marker::Bullet(_)) => {
                        if li.indent >= 2 {
                            painter.circle_stroke(pos2(cx, cy), 2.6, Stroke::new(1.2, th.text));
                        } else {
                            painter.circle_filled(pos2(cx, cy), 2.8, th.text);
                        }
                    }
                    (None, Marker::Ordered(n, d)) => {
                        let n = l.num.unwrap_or(*n);
                        painter.text(pos2(o.x - 5.0, cy), Align2::RIGHT_CENTER, format!("{n}{d}"), th.text_font(th.base, crate::Weight::Regular, false).0, th.weak);
                    }
                }
            }
            // occurrences de la recherche
            if !self.hits.is_empty() && !self.exporting {
                let a = self.hits.partition_point(|r| r.end < l.start);
                for (k, r) in self.hits.iter().enumerate().skip(a) {
                    if r.start > l.end {
                        break;
                    }
                    let (x0, x1) = (r.start.max(l.start), r.end.min(l.end));
                    let fill = if self.hit_cur == Some(k) {
                        Color32::from_rgba_unmultiplied(255, 150, 0, 150)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 208, 0, 70)
                    };
                    for rr in range_rects(lay, i, x0, x1) {
                        painter.rect_filled(rr.translate(o), 2.0, fill);
                    }
                }
            }
            if focused && !sel.is_empty() && sel.min() <= l.end && sel.max() >= l.start {
                let a = sel.min().max(l.start);
                let b = sel.max().min(l.end);
                paint_range(&painter, lay, i, a, b, sel.max() > l.end, o.to_pos2(), th.sel_fill);
            }
            painter.galley(o.to_pos2(), g.clone(), th.text);
            if let Some(pr) = &self.preedit
                && pr.start >= l.start
                && pr.end <= l.end
            {
                let ga = g.pos_from_cursor(CCursor::new(lay.disp_of(i, pr.start)));
                let gb = g.pos_from_cursor(CCursor::new(lay.disp_of(i, pr.end)));
                let y = o.y + ga.max.y;
                painter.line_segment([pos2(o.x + ga.min.x, y), pos2(o.x + gb.min.x, y)], Stroke::new(1.5, th.text));
            }
        }
        let _ = &mut dirty;

        // occurrence de recherche choisie (le focus est dans la barre) : la faire voir
        if std::mem::take(&mut self.scroll_caret) && !self.exporting {
            let cr = lay.caret_rect(sel.head).translate(origin);
            ui.scroll_to_rect(cr.expand2(vec2(0.0, th.base * 3.0)), Some(egui::Align::Center));
        }
        if focused {
            let cr = lay.caret_rect(sel.head).translate(origin);
            let cr = Rect::from_min_max(cr.min, pos2(cr.min.x + 1.5, cr.max.y));
            painter.rect_filled(cr, 0.0, th.text);
            if moved {
                ui.scroll_to_rect(cr.expand2(vec2(0.0, th.base)), None);
            }
            let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Normal,
                    rect: to_global * rect,
                    cursor_rect: to_global * cr,
                    should_interrupt_composition: false,
                })
            });
        }
        dirty
    }

    fn ime(&mut self, ime: ImeEvent, now: f64) {
        let (text, commit) = match ime {
            ImeEvent::Preedit { text, .. } => (text, false),
            ImeEvent::Commit(text) => (text, true),
            _ => return,
        };
        if text.is_empty() && self.preedit.is_none() {
            return;
        }
        let r = self.preedit.take().unwrap_or(self.doc.sel.range());
        let start = r.start;
        self.doc.edit(r, &text, EditKind::Ime, now);
        if commit {
            self.doc.break_group();
        } else if !text.is_empty() {
            self.preedit = Some(start..start + text.len());
        }
    }

    /// Touche : renvoie vrai si le caret a bougé (défilement pour le garder visible).
    fn on_key(&mut self, lay: &Layout, key: Key, m: Modifiers, mac: bool, now: f64) -> bool {
        let word = if mac { m.alt } else { m.ctrl };
        let line_mod = mac && m.mac_cmd;
        let st = lay.st.clone();
        let sel = self.doc.sel;
        let head = sel.head;
        let len = self.doc.text.len();
        let go = |d: &mut Doc, p: usize, extend: bool| {
            d.set_sel(if extend { Sel::new(d.sel.anchor, p) } else { Sel::caret(p) });
        };
        match key {
            Key::ArrowLeft | Key::ArrowRight => {
                let left = key == Key::ArrowLeft;
                let t = &self.doc.text;
                let p = if !sel.is_empty() && !m.shift && !word && !line_mod {
                    if left { sel.min() } else { sel.max() }
                } else if line_mod {
                    row_edge(lay, head, left)
                } else if word {
                    if left { word_left(t, head) } else { word_right(t, head) }
                } else {
                    if self.opts.source {
                        if left { prev_char(t, head) } else { md_core::live::commands::next_char(t, head) }
                    } else {
                        commands::step(t, &st, head, left)
                    }
                };
                go(&mut self.doc, p, m.shift);
                self.desired_x = None;
            }
            Key::ArrowUp | Key::ArrowDown if m.alt && !m.command => {
                commands::move_lines(&mut self.doc, key == Key::ArrowUp, now);
            }
            Key::ArrowUp | Key::ArrowDown => {
                let up = key == Key::ArrowUp;
                let p = if m.command && !mac || line_mod {
                    if up { 0 } else { len }
                } else {
                    self.vertical(lay, head, up)
                };
                let keep = self.desired_x;
                go(&mut self.doc, p, m.shift);
                self.desired_x = keep;
            }
            Key::Home | Key::End => {
                let p = if m.command { if key == Key::Home { 0 } else { len } } else { row_edge(lay, head, key == Key::Home) };
                go(&mut self.doc, p, m.shift);
            }
            Key::A if m.command => {
                self.doc.set_sel(Sel::new(0, len));
                return false;
            }
            Key::Z if m.command => {
                if m.shift { self.doc.redo() } else { self.doc.undo() };
            }
            Key::Y if m.command && !mac => {
                self.doc.redo();
            }
            Key::B if m.command => {
                commands::toggle_wrap(&mut self.doc, "**", now);
                return false;
            }
            Key::I if m.command => {
                commands::toggle_wrap(&mut self.doc, "*", now);
                return false;
            }
            Key::Backspace => {
                if line_mod && sel.is_empty() {
                    let a = row_edge(lay, head, true);
                    let a = if a == head { prev_char(&self.doc.text, head) } else { a };
                    self.doc.edit(a..head, "", EditKind::Other, now);
                } else {
                    commands::backspace(&mut self.doc, &st, word, now);
                }
            }
            Key::Delete => {
                commands::delete_forward(&mut self.doc, word, now);
            }
            Key::Enter => commands::enter(&mut self.doc, &st, m.shift, now),
            Key::Tab => {
                commands::indent(&mut self.doc, &st, m.shift, now);
            }
            _ => return false,
        }
        true
    }

    fn vertical(&mut self, lay: &Layout, b: usize, up: bool) -> usize {
        let li = lay.line_of(b);
        let g = lay.galley(li);
        let cc = CCursor::new(lay.disp_of(li, b));
        let x = *self.desired_x.get_or_insert_with(|| lay.views[li].x + g.pos_from_cursor(cc).min.x);
        let row = g.layout_from_cursor(cc).row;
        let (target, r) = if up && row > 0 {
            (li, row - 1)
        } else if !up && row + 1 < g.rows.len() {
            (li, row + 1)
        } else if up {
            if li == 0 {
                return 0;
            }
            (li - 1, usize::MAX)
        } else {
            if li + 1 >= lay.views.len() {
                return self.doc.text.len();
            }
            (li + 1, 0)
        };
        let tg = lay.galley(target);
        let r = r.min(tg.rows.len().saturating_sub(1));
        let y = tg.rows.get(r).map_or(0.0, |r| r.rect().center().y);
        let c = tg.cursor_from_pos(vec2(x - lay.views[target].x, y));
        lay.src_of(target, c.index.0)
    }
}

thread_local! {
    static HIGHLIGHTER: Rc<crate::code::Highlighter> = Rc::new(crate::code::Highlighter::default());
}

/// Coloration syntaxique partagée (le chargement des définitions syntect est coûteux).
fn shared_highlighter() -> Rc<crate::code::Highlighter> {
    HIGHLIGHTER.with(Rc::clone)
}

impl MarkdownEditor {
    /// Ligne source de l'octet `b`, saut de ligne compris (triple clic).
    fn line_range(&self, b: usize) -> std::ops::Range<usize> {
        let (a, e) = (self.doc.line_start(b), self.doc.line_end(b));
        a..(e + 1).min(self.doc.text.len())
    }
}

/// Texte d'un titre sans `#` ni syntaxe inline.
fn heading_text(line: &str) -> String {
    let t = line.trim_start().trim_start_matches('#').trim();
    let job_text: String = {
        let spans = md_core::live::syntax::inline_spans(t);
        let mut hide = vec![false; t.len()];
        for sp in &spans {
            for m in &sp.marks {
                hide[m.clone()].iter_mut().for_each(|h| *h = true);
            }
        }
        t.char_indices().filter(|(i, _)| !hide[*i]).map(|(_, c)| c).collect()
    };
    job_text.trim().to_string()
}

fn row_edge(lay: &Layout, b: usize, start: bool) -> usize {
    let i = lay.line_of(b);
    let g = lay.galley(i);
    let c = CCursor::new(lay.disp_of(i, b));
    let e = if start { g.cursor_begin_of_row(&c) } else { g.cursor_end_of_row(&c) };
    lay.src_of(i, e.index.0)
}

/// Clic sur une table affichée (non éditée en source) : cellule visée.
fn table_hit(lay: &Layout, local: Pos2, th: &Theme, ui: &Ui) -> Option<TableEdit> {
    let i = lay.line_at_y(local.y);
    let Role::WidgetTop(k) = lay.views[i].role else { return None };
    let w = &lay.st.widgets[k];
    if w.kind != WidgetKind::Table {
        return None;
    }
    let (_, wr) = lay.widget_rect(i)?;
    let cell = table_edit::hit(&lay.text[w.range.clone()], th, wr.width(), ui, local - wr.min)?;
    Some(TableEdit { start: w.range.start, cell, focus: true })
}

/// Lien sous le pointeur dans une table affichée (non éditée).
fn table_link(lay: &Layout, local: Pos2, th: &Theme, ui: &Ui) -> Option<(String, bool)> {
    let i = lay.line_at_y(local.y);
    let Role::WidgetTop(k) = lay.views[i].role else { return None };
    let w = &lay.st.widgets[k];
    if w.kind != WidgetKind::Table {
        return None;
    }
    let (_, wr) = lay.widget_rect(i)?;
    table_edit::link_at(&lay.text[w.range.clone()], th, wr.width(), ui, local - wr.min)
}

fn task_hit(lay: &Layout, local: Pos2, th: &Theme) -> Option<usize> {
    let i = lay.line_at_y(local.y);
    let l = &lay.st.lines[i];
    let (at, _) = l.cls.list.as_ref()?.task?;
    let o = lay.origin(i);
    let row0 = lay.galley(i).rows.first().map_or(th.base * 0.5, |r| r.rect().center().y);
    let c = pos2(o.x - 12.0, o.y + row0);
    Rect::from_center_size(c, vec2(18.0, 18.0)).contains(local).then_some(l.start + at)
}

/// Case d'une tâche selon son état : vide, cochée (`x`), à moitié pleine (`/`), barrée (`-`), ou un symbole
/// (`>`, `<`, `?`, `!`, `*`, autre caractère).
fn paint_checkbox(p: &egui::Painter, c: Pos2, status: char, th: &Theme) {
    let r = Rect::from_center_size(c, vec2(13.0, 13.0));
    let outline = |col: Color32| {
        p.rect_stroke(r, 3.0, Stroke::new(1.3, col), egui::StrokeKind::Inside);
    };
    match status {
        ' ' => outline(th.weak),
        'x' | 'X' => {
            p.rect_filled(r, 3.0, th.accent);
            let s = Stroke::new(1.8, Color32::WHITE);
            p.line_segment([pos2(r.min.x + 3.0, c.y), pos2(c.x - 1.0, r.max.y - 3.5)], s);
            p.line_segment([pos2(c.x - 1.0, r.max.y - 3.5), pos2(r.max.x - 2.5, r.min.y + 3.0)], s);
        }
        '/' => {
            outline(th.accent);
            let half = Rect::from_min_max(r.min, pos2(c.x, r.max.y)).shrink(2.0);
            p.rect_filled(half, egui::CornerRadius { nw: 2, sw: 2, ne: 0, se: 0 }, th.accent);
        }
        '-' => {
            outline(th.weak);
            p.line_segment([pos2(r.min.x + 3.0, c.y), pos2(r.max.x - 3.0, c.y)], Stroke::new(1.8, th.weak));
        }
        other => {
            let col = match other {
                '!' => Color32::from_rgb(220, 70, 50),
                '?' => Color32::from_rgb(200, 140, 20),
                '*' => Color32::from_rgb(210, 160, 0),
                _ => th.accent,
            };
            outline(col);
            let g = match other {
                '>' => "›",
                '<' => "‹",
                '*' => "★",
                _ => "",
            };
            let t = if g.is_empty() { other.to_string() } else { g.to_string() };
            p.text(c + vec2(0.0, 0.5), Align2::CENTER_CENTER, t, FontId::proportional(10.5), col);
        }
    }
}

impl MarkdownEditor {
    /// Menu des états d'une case (ouvert par un clic droit) : choisir un état le met dans le texte.
    fn task_menu_ui(&mut self, ui: &Ui, id: Id, th: &Theme, now: f64) {
        let Some((at, pos)) = self.task_menu else { return };
        let b = self.doc.text.as_bytes();
        if b.get(at) != Some(&b'[') || b.get(at + 2) != Some(&b']') {
            self.task_menu = None;
            return;
        }
        let cur = (b[at + 1] as char).to_ascii_lowercase();
        let mut picked = None;
        let mut edit = false;
        let shown = egui::Area::new(id.with("task_menu")).order(egui::Order::Foreground).constrain(true).fixed_pos(pos).show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(150.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for s in md_core::live::tasks::STATUSES {
                        let r = ui.selectable_label(cur == s.symbol, format!("       {}", s.name));
                        paint_checkbox(ui.painter(), pos2(r.rect.min.x + 13.0, r.rect.center().y), s.symbol, th);
                        crate::a11y::label(ui.ctx(), r.id, s.name);
                        if r.clicked() {
                            picked = Some(s.symbol);
                        }
                    }
                    if self.opts.task_editor {
                        ui.separator();
                        if ui.selectable_label(false, "       Modifier la tâche…").clicked() {
                            edit = true;
                        }
                    }
                });
            });
        });
        let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p)));
        let just_opened = ui.input(|i| i.pointer.secondary_clicked());
        if edit {
            let end = self.doc.line_end(at);
            self.doc.set_sel(Sel::caret(end));
            if let Some(draft) = self.task() {
                self.request = Some(Request::Task { draft, field: None });
            }
            self.task_menu = None;
        } else if let Some(c) = picked {
            let today = self.task_tracking.then(|| self.today()).flatten();
            commands::set_task_status(&mut self.doc, at, c, today.as_deref(), now);
            self.task_menu = None;
        } else if ui.input(|i| i.key_pressed(Key::Escape)) || (outside && !just_opened) {
            self.task_menu = None;
        }
    }
}

/// Fenêtre de saisie de l'éditeur (avec [`MarkdownEditor::set_task_editor`]).
#[allow(clippy::large_enum_variant)]
enum Dialog {
    Task(task_dialog::TaskDialog),
    List(list_dialog::ListDialog),
}

impl MarkdownEditor {
    /// Ouvre la fenêtre « Tâche » : la tâche de la ligne du caret, ou une nouvelle (insérée là à la validation).
    pub fn open_task_dialog(&mut self) {
        let draft = self.task();
        self.dialog = Some(Dialog::Task(task_dialog::TaskDialog::new(self, draft, None)));
    }

    /// Ouvre la fenêtre de réglage d'un bloc `[todo]` / `[done]` / `[mention]` : celui de la ligne du caret (avec ce
    /// type), ou un nouveau.
    pub fn open_list_block_dialog(&mut self, kind: md_core::live::blocks::ListBlockKind) {
        let mut b = self.list_block().unwrap_or_default();
        b.kind = kind;
        self.dialog = Some(Dialog::List(list_dialog::ListDialog::new(b, self)));
    }

    /// Une fenêtre de saisie est ouverte (l'hôte peut suspendre ses raccourcis).
    pub fn is_dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// L'éditeur a le focus clavier (un collage lui est destiné).
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.widget_id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
    }

    /// Le menu des états d'une case à cocher est ouvert (l'hôte n'ouvre pas alors son menu contextuel).
    pub fn is_task_menu_open(&self) -> bool {
        self.task_menu.is_some()
    }

    fn open_request(&mut self, r: Request) {
        let d = match r {
            Request::ListBlock(b) => Dialog::List(list_dialog::ListDialog::new(b, self).inserted()),
            Request::Task { draft, field } => {
                // « Tâche… » du menu `/` : la ligne `- [ ] ` vient d'être écrite, c'est une nouvelle tâche
                let draft = Some(draft).filter(|d| !d.text.trim().is_empty() || field.is_some());
                Dialog::Task(task_dialog::TaskDialog::new(self, draft, field))
            }
        };
        self.dialog = Some(d);
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let done = match &mut d {
            Dialog::Task(t) => t.show(ctx, self).is_some(),
            Dialog::List(l) => match l.show(ctx) {
                None => false,
                Some(answer) => {
                    if let Some(b) = answer {
                        self.run(Command::SetListBlock(b));
                    }
                    true
                }
            },
        };
        if done {
            self.want_focus = true;
            self.lay = None;
        } else {
            self.dialog = Some(d);
        }
    }
}

/// Date du jour du système (UTC) ; aucune en WASM.
fn system_today() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
        Some(md_core::live::tasks::format_date(secs.div_euclid(86_400)))
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Rectangles (relatifs au galley) couvrant les octets `[a, b]` de la ligne `i`, rangée par rangée.
fn range_rects(lay: &Layout, i: usize, a: usize, b: usize) -> Vec<Rect> {
    let g = lay.galley(i);
    let (ca, cb) = (CCursor::new(lay.disp_of(i, a)), CCursor::new(lay.disp_of(i, b)));
    let (ra, rb) = (g.layout_from_cursor(ca).row, g.layout_from_cursor(cb).row);
    let (pa, pb) = (g.pos_from_cursor(ca), g.pos_from_cursor(cb));
    (ra..=rb)
        .map(|row| {
            let rr = g.rows[row].rect();
            let x0 = if row == ra { pa.min.x } else { rr.min.x };
            let x1 = if row == rb { pb.min.x } else { rr.max.x };
            Rect::from_min_max(pos2(x0, rr.min.y), pos2(x1.max(x0), rr.max.y))
        })
        .collect()
}

/// Surligne les octets `[a, b]` de la ligne `i` (`past_end` : la sélection continue après la ligne).
#[allow(clippy::too_many_arguments)]
fn paint_range(p: &egui::Painter, lay: &Layout, i: usize, a: usize, b: usize, past_end: bool, o: Pos2, fill: Color32) {
    let rects = range_rects(lay, i, a, b);
    let n = rects.len();
    for (k, mut r) in rects.into_iter().enumerate() {
        if k + 1 == n && past_end {
            r.max.x += 6.0;
        }
        if r.width() > 0.0 {
            p.rect_filled(r.translate(o.to_vec2()), 0.0, fill);
        }
    }
}

/// Donne au texte de l'éditeur la taille `size` (rien si `None`), puis rend à l'`ui` son style.
fn with_text_size<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(size) = size else {
        return f(ui);
    };
    let saved = ui.style().clone();
    for s in [egui::TextStyle::Body, egui::TextStyle::Button, egui::TextStyle::Monospace] {
        if let Some(font) = ui.style_mut().text_styles.get_mut(&s) {
            font.size = size;
        }
    }
    let r = f(ui);
    ui.set_style(saved);
    r
}

/// Les titres d'un bloc `[TOC]` placé à la ligne `at`, selon ses réglages : avec `local`, les sous-titres de la
/// section qui contient le bloc (tout le document s'il est avant le premier titre) ; avec `levels`, les N premiers
/// niveaux de la table. `depth` est relatif au premier niveau de la table (pour le retrait).
fn toc_outline(lay: &Layout, at: usize, o: md_core::live::syntax::TocOptions) -> Vec<TocItem> {
    let level = |j: usize| match lay.st.lines[j].kind {
        LineKind::Heading(h) => Some(h as usize),
        _ => None,
    };
    // la section du bloc : le dernier titre au-dessus, jusqu'au titre suivant de même niveau ou plus haut
    let (from, to) = match (0..at).rev().find_map(|j| level(j).map(|h| (j, h))).filter(|_| o.local) {
        Some((p, h)) => {
            let end = (p + 1..lay.st.lines.len()).find(|&j| level(j).is_some_and(|l| l <= h)).unwrap_or(lay.st.lines.len());
            (p + 1, end)
        }
        None => (0, lay.st.lines.len()),
    };
    let items: Vec<TocItem> = (from..to)
        .filter_map(|j| {
            let l = &lay.st.lines[j];
            let (no, gi) = (l.heading_no.as_ref()?, lay.heading_index(j)?);
            Some(TocItem { index: gi, depth: no.matches('.').count(), number: no.clone(), text: heading_text(&lay.text[l.start..l.end]), y: 0.0 })
        })
        .collect();
    // premier niveau de la table : le plus haut des titres retenus
    let base = items.iter().map(|t| t.depth).min().unwrap_or(0);
    items
        .into_iter()
        .filter(|t| o.levels.is_none_or(|n| t.depth - base < n))
        .map(|t| TocItem { depth: t.depth - base, ..t })
        .collect()
}

/// Lignes de la section qui contient la ligne `at` (tout le texte s'il n'y a pas de titre au-dessus ou sans `local`).
fn section_lines(lay: &Layout, at: usize, local: bool) -> std::ops::Range<usize> {
    let level = |j: usize| match lay.st.lines[j].kind {
        LineKind::Heading(h) => Some(h as usize),
        _ => None,
    };
    match (0..at).rev().find_map(|j| level(j).map(|h| (j, h))).filter(|_| local) {
        Some((p, h)) => p + 1..(p + 1..lay.st.lines.len()).find(|&j| level(j).is_some_and(|l| l <= h)).unwrap_or(lay.st.lines.len()),
        None => 0..lay.st.lines.len(),
    }
}

/// Étiquette `want` (minuscules) parmi `tags` : `#a` retient aussi `#a/b`.
fn has_tag(tags: &[String], want: &str) -> bool {
    tags.iter().any(|g| {
        let g = g.to_lowercase();
        g == want || g.strip_prefix(want).is_some_and(|r| r.starts_with('/'))
    })
}

/// Les mentions d'un bloc `[mention]` placé à la ligne `at`, selon ses réglages (section, étiquettes, personnes,
/// tâches seulement / ouvertes / fermées).
fn mention_rows(lay: &Layout, at: usize, o: &md_core::live::syntax::MentionBlockOptions) -> Vec<md_core::live::tasks::MentionRef> {
    use md_core::live::syntax::MentionScope;
    use md_core::live::tasks::{StatusKind, status_kind};
    let lines = section_lines(lay, at, o.local);
    lay.mentions()
        .iter()
        .filter(|m| lines.contains(&m.line))
        .filter(|m| o.people.is_empty() || o.people.iter().any(|p| m.name.to_lowercase() == *p))
        .filter(|m| o.tags.iter().all(|t| has_tag(&m.tags, t)))
        .filter(|m| {
            let closed = m.task.map(|(_, c)| matches!(status_kind(c), StatusKind::Done | StatusKind::Cancelled));
            match o.scope {
                MentionScope::All => true,
                MentionScope::Tasks => closed.is_some(),
                MentionScope::Todo => closed == Some(false),
                MentionScope::Done => closed == Some(true),
            }
        })
        .cloned()
        .collect()
}

/// Les tâches d'un bloc `[todo]` / `[done]` placé à la ligne `at`, selon ses réglages : état (à faire et en cours,
/// ou faites et annulées), section du bloc avec `local`, étiquettes (toutes requises ; `#a` retient aussi `#a/b`),
/// personnes mentionnées (toutes requises).
fn task_rows(lay: &Layout, at: usize, o: &md_core::live::syntax::TaskBlockOptions) -> Vec<md_core::live::tasks::Task> {
    use md_core::live::tasks::StatusKind;
    let lines = section_lines(lay, at, o.local);
    let has = |t: &md_core::live::tasks::Task, want: &str| has_tag(&t.tags, want);
    lay.tasks()
        .iter()
        .filter(|t| lines.contains(&t.line))
        .filter(|t| matches!(t.kind(), StatusKind::Done | StatusKind::Cancelled) == o.done)
        .filter(|t| o.tags.iter().all(|w| has(t, w)))
        .filter(|t| o.people.iter().all(|p| t.mentions_person(p)))
        .cloned()
        .collect()
}

/// Bords gauche et droit du cadre d'un bloc de code dont la fence ouvrante est la ligne `open` : dans une citation
/// (admonition), le cadre commence après ses barres et s'arrête un peu avant le bord.
fn code_x(lay: &Layout, open: usize, rect: Rect) -> (f32, f32) {
    let q = lay.st.lines[open].cls.quote;
    if q == 0 { (rect.min.x, rect.max.x) } else { (rect.min.x + q as f32 * lay.quote_indent(), rect.max.x - 10.0) }
}

//! Éditeur WYSIWYG façon Typora / Obsidian (`docs/PLAN-WYSIWYG.md`).
//!
//! Un seul texte Markdown, une seule sélection (en octets) qui traverse librement les lignes ;
//! la syntaxe est retirée du rendu sauf là où la sélection la touche ; préfixes de liste, de tâche
//! et de citation dessinés dans la gouttière (puce, numéro, case, barre). Le modèle (texte,
//! transactions, annulation, structure, commandes) est dans `md_core::live` ; ce module fait la
//! mise en page (virtualisée), l'entrée (souris, clavier, IME, presse-papiers) et le rendu.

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

use layout::{Caches, Layout, LayoutParams, Opts, QUOTE_W, Role};
use md_core::live::syntax::WidgetKind;
use table_edit::{Outcome, TableEdit};
use widgets::{Env, WidgetState};

use crate::theme::Theme;
use crate::{EmbedHost, IncludeResolver, PropType, PropertyHost, StaticHeading, StaticLayout, StaticLink, TypeMap};
use md_core::live::Change;

pub use md_core::live as model;

pub struct LiveOutput {
    pub changed: bool,
    pub response: egui::Response,
    /// lien cliqué (Cmd/Ctrl+clic, ou clic simple en lecture seule)
    pub link_clicked: Option<String>,
    /// lien wiki cliqué : cible brute (`note#section`)
    pub wikilink_clicked: Option<String>,
}

/// Clé de validité d'une mise en page : texte, sélection, révélation, largeur, thème, numéros de titres.
type LayKey = (u64, Sel, bool, u32, u32, bool, bool);

pub struct LiveEditor {
    pub doc: Doc,
    id_salt: Id,
    /// abscisse visée par ↑/↓ (relative au widget)
    desired_x: Option<f32>,
    /// plage source du texte de préédition IME en cours
    preedit: Option<std::ops::Range<usize>>,
    /// glisser commencé dans le widget (sélection à la souris)
    dragging: bool,
    caches: Rc<RefCell<Caches>>,
    /// (version du texte, structure, copie du texte)
    st: Option<(u64, Rc<Structure>, Rc<str>)>,
    lay: Option<(LayKey, Layout)>,
    read_only: bool,
    opts: Opts,
    ws: WidgetState,
    pub(crate) base_dir: Option<std::path::PathBuf>,
    document_path: Option<std::path::PathBuf>,
    pub(crate) embed: Option<Rc<dyn EmbedHost>>,
    pub(crate) resolver: Option<IncludeResolver>,
    vars: std::collections::HashMap<String, String>,
    /// rendu statique en cours (export) : widgets rendus de façon synchrone
    exporting: bool,
    /// table en cours d'édition cellule par cellule, et son rectangle (écran) à la dernière frame
    table_edit: Option<TableEdit>,
    table_rect: Option<Rect>,
    /// id du widget (pour lui rendre le focus en sortant d'une table)
    widget_id: Option<Id>,
    /// numérotation des titres au début du texte (note incluse sous un titre)
    numbering_start: md_core::NumberingState,
    /// panneau des propriétés : hôte, repli, dernière erreur, rectangle (écran) à la dernière frame
    props: Option<Rc<dyn PropertyHost>>,
    fm_open: bool,
    fm_error: Option<String>,
    fm_rect: Option<Rect>,
}

/// Contexte de mise en page d'une frame.
struct Frame<'a> {
    ui: &'a Ui,
    th: &'a Theme,
    width: f32,
    focused: bool,
}

impl LiveEditor {
    pub fn new(markdown: &str) -> Self {
        LiveEditor {
            doc: Doc::new(markdown),
            id_salt: Id::new("egui_md_live"),
            desired_x: None,
            preedit: None,
            dragging: false,
            caches: Default::default(),
            st: None,
            lay: None,
            read_only: false,
            opts: Opts { hl: Some(shared_highlighter()), ..Default::default() },
            ws: WidgetState::default(),
            base_dir: None,
            document_path: None,
            embed: None,
            resolver: None,
            vars: Default::default(),
            exporting: false,
            table_edit: None,
            table_rect: None,
            widget_id: None,
            numbering_start: Default::default(),
            props: None,
            fm_open: true,
            fm_error: None,
            fm_rect: None,
        }
    }

    /// Types, éditeurs et format des propriétés du frontmatter (voir [`PropertyHost`]).
    pub fn set_property_host(&mut self, host: impl PropertyHost + 'static) {
        self.props = Some(Rc::new(host));
    }

    /// Types des propriétés (sans hôte complet).
    pub fn set_property_types(&mut self, types: std::collections::HashMap<String, PropType>) {
        self.props = Some(Rc::new(TypeMap(types)));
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
    pub fn numbering_end(&mut self) -> md_core::NumberingState {
        self.structure().numbering_end()
    }

    /// Dossier des chemins relatifs (images).
    pub fn set_base_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.base_dir = Some(dir.into());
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

    /// Lecture seule : pas de caret ni de syntaxe révélée ; sélection et copie possibles ;
    /// un clic simple suit les liens ; les cases ne se cochent pas.
    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }

    /// Numéros de section (`1.2.3`) devant les titres (affichés, jamais écrits dans le texte).
    pub fn set_heading_numbers(&mut self, on: bool) {
        self.opts.heading_numbers = on;
    }

    /// Existence de la cible d'un lien wiki (`note#section`) : une cible absente est atténuée.
    pub fn set_wiki_exists(&mut self, f: impl Fn(&str) -> bool + 'static) {
        self.opts.wiki_exists = Some(Rc::new(f));
        self.lay = None;
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Id::new(salt);
        self
    }

    pub fn text(&self) -> &str {
        &self.doc.text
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
        let reveal = f.focused && !self.read_only;
        (self.doc.version, self.doc.sel, reveal, f.width.to_bits(), f.th.base.to_bits(), f.th.dark, self.opts.heading_numbers)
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
            if (k.0, k.3, k.4, k.5, k.6) == (key.0, key.3, key.4, key.5, key.6) {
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

    pub fn show(&mut self, ui: &mut Ui) -> LiveOutput {
        #[cfg(feature = "svg-text")]
        crate::svgtext::install(ui.ctx());
        let th = Theme::from_ui(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let width = ui.available_width();
        let origin = ui.cursor().min.to_vec2();
        let clip = ui.clip_rect();
        let visible = (clip.min.y - origin.y - 50.0)..(clip.max.y - origin.y + 50.0);
        let focused = ui.memory(|m| m.has_focus(id));
        let prev = self.lay.take();
        let (key, mut lay) = self.layout(&Frame { ui, th: &th, width, focused }, prev);
        lay.prepare(visible.clone());

        let (rect, _) = ui.allocate_exact_size(vec2(width, lay.height.max(th.base * 2.0)), Sense::hover());
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        // Cmd/Ctrl tenu (état courant ou modificateurs de l'appui) : suivre le lien
        let cmd = ui.input(|i| {
            i.modifiers.command
                || i.events.iter().any(|e| matches!(e, Event::PointerButton { pressed: true, modifiers, .. } if modifiers.command))
        });
        let follow = cmd || self.read_only;
        let mut link_clicked = None;
        let mut wikilink_clicked = None;
        let hover_link = resp.hover_pos().and_then(|p| lay.link_at(lay.src_at((p - origin).to_vec2())));
        if resp.hovered() {
            // main : lien suivable, ou case à cocher cliquable
            let over_task = !self.read_only && resp.hover_pos().is_some_and(|p| task_hit(&lay, p - origin, &th).is_some());
            let icon = if (follow && hover_link.is_some()) || over_task { CursorIcon::PointingHand } else { CursorIcon::Text };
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
        let in_table = pointer.is_some_and(|p| self.table_rect.is_some_and(|r| r.contains(p)) || self.fm_rect.is_some_and(|r| r.contains(p)));
        // la cellule visée : à l'appui on ne fait rien (le caret n'entre pas dans la table), l'édition
        // commence au relâchement (un clic terminé hors du champ lui retirerait le focus)
        let over_table = match pointer {
            Some(p) if resp.hovered() && !in_table && !self.read_only && !shift && !follow => table_hit(&lay, p - origin, &th, ui),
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
                let task = if self.read_only { None } else { task_hit(&lay, local, &th) };
                if let Some(at) = task {
                    commands::toggle_task(&mut self.doc, at, now);
                } else if let (true, Some((url, wiki))) = (follow, hover_link.clone()) {
                    if wiki { wikilink_clicked = Some(url) } else { link_clicked = Some(url) }
                } else {
                    let b = lay.src_at(local.to_vec2());
                    self.doc.set_sel(if shift { Sel::new(self.doc.sel.anchor, b) } else { Sel::caret(b) });
                    self.doc.break_group();
                    self.dragging = true;
                    self.desired_x = None;
                }
            }
            if self.dragging && ui.input(|i| i.pointer.primary_down()) {
                let b = lay.src_at(local.to_vec2());
                self.doc.set_sel(Sel::new(self.doc.sel.anchor, b));
                if !rect.contains(p) {
                    ui.scroll_to_rect(Rect::from_center_size(p, vec2(1.0, 1.0)), None);
                }
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        if resp.double_clicked() {
            let r = word_at(&self.doc.text, self.doc.sel.head);
            self.doc.set_sel(Sel::new(r.start, r.end));
        }
        if resp.triple_clicked() {
            let h = self.doc.sel.head;
            let (a, b) = (self.doc.line_start(h), self.doc.line_end(h));
            self.doc.set_sel(Sel::new(a, (b + 1).min(self.doc.text.len())));
        }

        // ---------------- clavier / IME / presse-papiers
        let focused = ui.memory(|m| m.has_focus(id));
        let f = Frame { ui, th: &th, width, focused };
        let mut kl = (key, lay);
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false },
                )
            });
            let events = ui.input(|i| i.events.clone());
            let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
            for ev in events {
                // un événement précédent a pu changer le texte : la structure doit suivre
                kl = self.layout(&f, Some(kl));
                let lay = &kl.1;
                if self.read_only {
                    match ev {
                        Event::Copy if !self.doc.sel.is_empty() => ui.ctx().copy_text(self.doc.selected().to_string()),
                        Event::Key { key: Key::A, pressed: true, modifiers, .. } if modifiers.command => {
                            self.doc.set_sel(Sel::new(0, self.doc.text.len()))
                        }
                        _ => {}
                    }
                    continue;
                }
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
                    Event::Paste(s) => self.doc.insert(&s.replace("\r\n", "\n"), EditKind::Other, now),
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
            let head = st.clamp_gutter(s.head);
            self.doc.sel = Sel::new(if s.is_empty() { head } else { s.anchor }, head);
            kl = self.layout(&f, Some(kl));
            kl.1.prepare(visible);
            ui.ctx().request_repaint();
        }

        self.table_rect = None;
        self.fm_rect = None;
        let first = kl.1.line_at_y(clip.min.y - origin.y);
        let last = kl.1.line_at_y(clip.max.y - origin.y);
        let dirty = self.paint(ui, &kl.1, rect, &th, first..=last, focused, moved);
        // un widget a pris une autre hauteur que prévu : nouvelle mise en page à la prochaine frame
        self.lay = if dirty { None } else { Some(kl) };
        if dirty {
            ui.ctx().request_repaint();
        }
        LiveOutput { changed, response: resp, link_clicked, wikilink_clicked }
    }

    /// Rendu en lecture seule de tout le document (sans virtualisation ni syntaxe révélée), à la largeur
    /// de l'`ui` : point d'entrée de l'export PDF. Renvoie la position des titres et des liens.
    pub fn show_static(&mut self, ui: &mut Ui) -> StaticLayout {
        #[cfg(feature = "svg-text")]
        crate::svgtext::install(ui.ctx());
        let th = Theme::from_ui(ui);
        let width = ui.available_width();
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
            opts: layout::Opts { hide_frontmatter: true, ..self.opts.clone() },
        });
        lay.prepare(0.0..f32::INFINITY);
        let (rect, _) = ui.allocate_exact_size(vec2(width, lay.height), Sense::hover());
        let n = lay.views.len();
        self.exporting = true;
        self.ws.collected.clear();
        let dirty = self.paint(ui, &lay, rect, &th, 0..=n - 1, false, false);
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
                out.headings.push(StaticHeading { level, text: text.trim().to_string(), y: o.y - rect.min.y });
            }
            if matches!(lay.views[i].role, Role::Hidden | Role::WidgetTop(_)) {
                continue;
            }
            let b = lay.built(i);
            for (r, url, _) in &b.links {
                for rr in range_rects(&lay, i, r.start, r.end) {
                    out.links.push(StaticLink { rect: rr.translate(o.to_vec2()), url: url.clone() });
                }
            }
        }
        // titres et liens des notes incluses (signets et liens du PDF)
        for (top, sl) in self.ws.collected.drain(..) {
            for h in sl.headings {
                out.headings.push(StaticHeading { y: top + h.y - rect.min.y, ..h });
            }
            out.links.extend(sl.links);
        }
        out.headings.sort_by(|a, b| a.y.total_cmp(&b.y));
        out
    }

    /// Dessine les lignes ; renvoie vrai si un widget a pris une autre hauteur que celle prévue.
    #[allow(clippy::too_many_arguments)]
    fn paint(&mut self, ui: &mut Ui, lay: &Layout, rect: Rect, th: &Theme, lines: std::ops::RangeInclusive<usize>, focused: bool, moved: bool) -> bool {
        let painter = ui.painter_at(rect.expand(2.0));
        let origin = rect.min.to_vec2();
        let sel = self.doc.sel;
        let width = rect.width();
        let mut dirty = false;
        for i in lines {
            let l = &lay.st.lines[i];
            let v = &lay.views[i];
            if v.role == Role::Hidden {
                continue;
            }
            let top = origin.y + v.y;
            // widget (à la place des lignes, ou en aperçu sous la source)
            if let Some((k, wr)) = lay.widget_rect(i) {
                let w = &lay.st.widgets[k];
                let env = Env {
                    th,
                    base_dir: self.base_dir.as_deref(),
                    document_path: self.document_path.as_deref(),
                    embed: self.embed.as_ref(),
                    resolver: self.resolver.as_ref(),
                    vars: &self.vars,
                    read_only: self.read_only,
                    sync: self.exporting,
                    heading_numbers: self.opts.heading_numbers,
                    numbering: matches!(w.kind, WidgetKind::Embed { .. }).then(|| lay.st.numbering_before(w.lines.start)),
                };
                let wr = wr.translate(origin);
                let id = egui::Id::new(("live_widget", self.id_salt, k));
                let editing = self.table_edit.as_ref().is_some_and(|t| t.start == w.range.start) && v.role == Role::WidgetTop(k);
                let h = if w.kind == WidgetKind::Frontmatter && v.role == Role::WidgetTop(k) {
                    // panneau des propriétés : chaque modification réécrit le frontmatter (ses lignes seules)
                    let end = (w.range.end + 1).min(lay.text.len());
                    let src = lay.text[w.range.start..end].to_string();
                    let host: Rc<dyn PropertyHost> = self.props.clone().unwrap_or_else(|| Rc::new(TypeMap::default()));
                    let (ro, mut open, mut err) = (self.read_only, self.fm_open, self.fm_error.take());
                    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(wr).id_salt(id), |ui| {
                        crate::props::panel(
                            ui,
                            crate::props::Panel { th, read_only: ro, host, id, open: &mut open, raw: None, error: &mut err },
                            &src,
                            &mut |_| {},
                        )
                    });
                    self.fm_open = open;
                    self.fm_error = err;
                    self.fm_rect = Some(r.response.rect);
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
            if l.is_code() {
                painter.rect_filled(Rect::from_min_size(pos2(rect.min.x, top), vec2(width, line_h)), 0.0, th.code_bg);
            }
            // callout : fond teinté et barre de couleur ; code : langage en haut à droite
            let mut callout = None;
            if let Some(k) = l.widget {
                let w = &lay.st.widgets[k];
                match &w.kind {
                    WidgetKind::Callout { ty, .. } => {
                        let (c, _) = crate::blocks::callout_style(ty);
                        painter.rect_filled(Rect::from_min_size(pos2(rect.min.x, top), vec2(width, line_h)), 0.0, c.gamma_multiply(0.12));
                        painter.line_segment([pos2(rect.min.x + 4.0, top), pos2(rect.min.x + 4.0, top + line_h)], Stroke::new(3.0, c));
                        callout = Some(c);
                    }
                    WidgetKind::Code { lang } if i == w.lines.start + 1 && !lang.is_empty() => {
                        painter.text(pos2(rect.max.x - 6.0, top + 2.0), Align2::RIGHT_TOP, lang, FontId::proportional(th.base * 0.75), th.weak);
                    }
                    _ => {}
                }
            }
            for q in (callout.is_some() as usize)..l.cls.quote {
                let x = rect.min.x + q as f32 * QUOTE_W + 4.0;
                painter.line_segment([pos2(x, top), pos2(x, top + v.h)], Stroke::new(3.0, th.weak.gamma_multiply(0.6)));
            }
            if l.kind == LineKind::Rule && !v.revealed {
                let y = top + v.h * 0.5;
                painter.line_segment([pos2(o.x, y), pos2(rect.max.x, y)], Stroke::new(1.0, th.weak));
            }
            if let Some(li) = &l.cls.list {
                let cy = o.y + row0;
                let cx = o.x - 12.0;
                match (&li.task, &li.marker) {
                    (Some((_, done)), _) => paint_checkbox(&painter, pos2(cx, cy), *done, th),
                    (None, Marker::Bullet(_)) => {
                        if li.indent >= 2 {
                            painter.circle_stroke(pos2(cx, cy), 2.6, Stroke::new(1.2, th.text));
                        } else {
                            painter.circle_filled(pos2(cx, cy), 2.8, th.text);
                        }
                    }
                    (None, Marker::Ordered(n, d)) => {
                        let n = l.num.unwrap_or(*n);
                        painter.text(pos2(o.x - 5.0, cy), Align2::RIGHT_CENTER, format!("{n}{d}"), FontId::proportional(th.base), th.weak);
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

        if focused && !self.read_only {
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
                    commands::step(t, &st, head, left)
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

fn task_hit(lay: &Layout, local: Pos2, th: &Theme) -> Option<usize> {
    let i = lay.line_at_y(local.y);
    let l = &lay.st.lines[i];
    let (at, _) = l.cls.list.as_ref()?.task?;
    let o = lay.origin(i);
    let row0 = lay.galley(i).rows.first().map_or(th.base * 0.5, |r| r.rect().center().y);
    let c = pos2(o.x - 12.0, o.y + row0);
    Rect::from_center_size(c, vec2(18.0, 18.0)).contains(local).then_some(l.start + at)
}

fn paint_checkbox(p: &egui::Painter, c: Pos2, done: bool, th: &Theme) {
    let r = Rect::from_center_size(c, vec2(13.0, 13.0));
    if done {
        p.rect_filled(r, 3.0, th.accent);
        let s = Stroke::new(1.8, Color32::WHITE);
        p.line_segment([pos2(r.min.x + 3.0, c.y), pos2(c.x - 1.0, r.max.y - 3.5)], s);
        p.line_segment([pos2(c.x - 1.0, r.max.y - 3.5), pos2(r.max.x - 2.5, r.min.y + 3.0)], s);
    } else {
        p.rect_stroke(r, 3.0, Stroke::new(1.3, th.weak), egui::StrokeKind::Inside);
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

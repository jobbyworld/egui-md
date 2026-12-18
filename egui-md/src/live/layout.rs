//! Mise en page : une ligne source = un galley, construit à la demande (seules les lignes visibles
//! ou visées par le caret sont mises en page) ; hauteurs mesurées gardées en cache, estimées sinon.
//! La syntaxe est retirée du galley (ou atténuée si la sélection la touche) ; correspondance
//! offset source ↔ caractère du galley par segments.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::hash::Hasher;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Color32, Context, FontId, Galley, Stroke, Vec2};
use md_core::live::Sel;
use md_core::live::syntax::{BOLD, BR, CODE, ITAL, InlineCache, LINK, LineKind, MARK, MENTION, STRIKE, Structure, WIKI, WidgetKind};

/// Préfixe des destinations de mentions dans `Built::links` (jamais dans une adresse) : `\u{1}nom`.
pub const MENTION_PREFIX: char = '\u{1}';
/// Préfixe des destinations des pastilles de tâche (avec `set_task_editor`) : `\u{2}` + émoji du champ.
pub const TASK_FIELD_PREFIX: char = '\u{2}';

use super::widgets;
use crate::code::Highlighter;

use crate::stylesheet::Weight;
use crate::theme::Theme;

/// Segment : plage source (octets absolus) ↔ plage du galley (caractères). Masqué : `disp` vide.
#[derive(Clone, Debug)]
pub struct Seg {
    pub src: Range<usize>,
    pub disp: Range<usize>,
    pub shown: bool,
}

pub struct Built {
    pub galley: Arc<Galley>,
    /// segments dans l'ordre du galley ; `shown == false` et `disp` non vide : texte ajouté à
    /// l'affichage (numéro de titre), sans source (`src` vide à sa position)
    pub segs: Vec<Seg>,
    /// liens de la ligne : plage source absolue, destination, lien wiki
    pub links: Vec<(Range<usize>, String, bool)>,
}

/// Options d'affichage venant de l'éditeur.
#[derive(Clone, Default)]
pub struct Opts {
    pub heading_numbers: bool,
    /// existence de la cible d'un lien wiki (absente : lien atténué)
    pub wiki_exists: Option<Rc<dyn Fn(&str) -> bool>>,
    /// coloration des blocs de code
    pub hl: Option<Rc<Highlighter>>,
    /// frontmatter masqué (rendu statique / export)
    pub hide_frontmatter: bool,
    /// numéros de titres dans la marge (sinon devant le titre, dans le texte)
    pub margin_numbers: bool,
    pub fold_sections: bool,
    /// sections repliées (rang global des titres) ; rang global du 1er titre du texte
    pub folded: Rc<std::collections::BTreeSet<usize>>,
    pub fold_base: usize,
    /// admonitions repliables (`[!type]-` / `[!type]+`, par rang parmi les admonitions) dont l'état n'est plus celui
    /// par défaut (`-` repliée, `+` ouverte)
    pub callouts_flipped: Rc<std::collections::BTreeSet<usize>>,
    /// mode source : toute la syntaxe visible, police à chasse fixe, ni widgets ni gouttière
    pub source: bool,
    /// date du jour (`AAAA-MM-JJ`) : échéances dépassées ou du jour en couleur
    pub today: Option<Rc<str>>,
    /// pastilles de tâche cliquables (l'hôte ouvre une fenêtre de saisie)
    pub task_editor: bool,
    /// couleur des titres (sinon celle du texte fort)
    pub heading_color: Option<Color32>,
}

/// Rôle d'une ligne vis-à-vis des blocs widgets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Normal,
    /// 1re ligne d'un widget non édité : le widget occupe toute la hauteur de la ligne
    WidgetTop(usize),
    /// ligne d'un widget non édité (ou d'un callout replié) : hauteur nulle
    Hidden,
    /// dernière ligne d'un widget en cours d'édition : aperçu sous la ligne (hauteur `extra`)
    Preview(usize),
}

/// Position d'une ligne (relative au widget).
#[derive(Clone, Debug)]
pub struct LineView {
    pub x: f32,
    pub y: f32,
    pub pad_top: f32,
    pub h: f32,
    /// syntaxe de la ligne visible (sélection sur la ligne / dans le bloc de code)
    pub revealed: bool,
    pub role: Role,
    /// hauteur de l'aperçu sous la ligne (`Role::Preview`)
    pub extra: f32,
    /// largeur où le texte de la ligne passe à la ligne (une ligne centrée a son origine au milieu)
    pub wrap: f32,
}

/// Marge verticale autour d'un widget.
pub const WIDGET_PAD: f32 = 6.0;

// format d'un octet du texte : les styles inline de md-core (bits 0 à 15), puis ceux-ci
const DIM: u32 = 1 << 16;
const HIDE: u32 = 1 << 17;
const MISSING: u32 = 1 << 18;
/// métadonnée de tâche (pastille) ; sa variante (couleur) dans les bits 20 à 22
const TMETA: u32 = 1 << 19;
const TMETA_SHIFT: u32 = 20;
/// couleur d'un `<span style="color">` : rang dans les couleurs de la ligne, plus un (bits 24 à 31)
const COLOR_SHIFT: u32 = 24;
/// retrait du texte d'un bloc de code dans son cadre
pub const CODE_PAD_X: f32 = 14.0;
/// hauteur d'une fence masquée : la marge haute et basse du cadre d'un bloc de code
pub const FENCE_H: f32 = 12.0;
pub const LIST_W: f32 = 26.0;
/// Marge intérieure haute et basse d'une admonition en carte.
pub const CARD_PAD: f32 = 8.0;

/// Caches conservés d'une frame à l'autre.
#[derive(Default)]
pub struct Caches {
    pub inline: InlineCache,
    /// hauteur mesurée d'une ligne, par (texte, type, révélée, largeur…)
    pub heights: HashMap<u64, f32>,
    /// hauteur mesurée d'un widget, par (source, largeur, thème)
    pub widget_h: HashMap<u64, f32>,
}

pub struct Layout {
    pub text: Rc<str>,
    pub st: Rc<Structure>,
    pub views: Vec<LineView>,
    pub height: f32,
    built: Vec<OnceCell<Built>>,
    ctx: Context,
    th: Theme,
    sel: Option<Sel>,
    width: f32,
    caches: Rc<RefCell<Caches>>,
    opts: Opts,
    /// widgets en cours d'édition (la sélection les touche)
    wrev: Vec<bool>,
    /// rang global du titre de chaque ligne ; titre replié qui cache la ligne
    head_idx: Vec<Option<usize>>,
    fold_by: Vec<Option<usize>>,
    /// rang de chaque widget parmi les admonitions
    callout_ord: Vec<Option<usize>>,
    /// blocs de code déjà lus (le texte ne change pas pendant la vie d'une mise en page)
    code_cache: RefCell<std::collections::HashMap<usize, Rc<CodeBlock>>>,
    /// tâches du texte (calculées à la première demande : dépendances ⛔, blocs `[todo]`)
    tasks: OnceCell<Rc<Vec<md_core::live::tasks::Task>>>,
    /// mentions du texte (calculées à la première demande : blocs `[mention]`)
    mentions: OnceCell<Rc<Vec<md_core::live::tasks::MentionRef>>>,
}

pub struct LayoutParams<'a> {
    pub ctx: &'a Context,
    pub text: Rc<str>,
    pub st: Rc<Structure>,
    pub sel: Sel,
    pub focused: bool,
    pub width: f32,
    pub th: &'a Theme,
    pub caches: Rc<RefCell<Caches>>,
    pub opts: Opts,
}

impl Layout {
    pub fn new(p: LayoutParams) -> Self {
        let n = p.st.lines.len();
        let mut lay = Layout {
            text: p.text,
            st: p.st,
            views: Vec::with_capacity(n),
            height: 0.0,
            built: (0..n).map(|_| OnceCell::new()).collect(),
            ctx: p.ctx.clone(),
            th: p.th.clone(),
            sel: p.focused.then_some(p.sel),
            width: p.width,
            caches: p.caches,
            opts: p.opts,
            wrev: vec![],
            head_idx: vec![None; n],
            fold_by: vec![None; n],
            callout_ord: vec![],
            code_cache: Default::default(),
            tasks: OnceCell::new(),
            mentions: OnceCell::new(),
        };
        let mut c = 0;
        lay.callout_ord = lay
            .st
            .widgets
            .iter()
            .map(|w| {
                matches!(w.kind, WidgetKind::Callout { .. }).then(|| {
                    c += 1;
                    c - 1
                })
            })
            .collect();
        // rangs des titres et sections repliées
        let mut ord = lay.opts.fold_base;
        let mut fold: Option<(u8, usize)> = None;
        for i in 0..n {
            if let LineKind::Heading(h) = lay.st.lines[i].kind {
                if fold.is_some_and(|(l, _)| h <= l) {
                    fold = None;
                }
                lay.head_idx[i] = Some(ord);
                lay.fold_by[i] = fold.map(|f| f.1);
                if fold.is_none() && lay.opts.fold_sections && lay.opts.folded.contains(&ord) {
                    fold = Some((h, ord));
                }
                ord += 1;
            } else {
                lay.fold_by[i] = fold.map(|f| f.1);
            }
        }
        lay.wrev = (0..lay.st.widgets.len()).map(|k| lay.widget_revealed(k)).collect();
        let caches = lay.caches.clone();
        let c = caches.borrow();
        for i in 0..n {
            let v = lay.view(i, &c);
            lay.views.push(v);
        }
        drop(c);
        lay.place();
        lay
    }

    fn widget_revealed(&self, k: usize) -> bool {
        let r = &self.st.widgets[k].range;
        self.touches(r.start, r.end)
    }

    /// Clé du cache de hauteur d'un widget.
    pub fn widget_key(&self, k: usize) -> u64 {
        let mut h = Fx::default();
        h.write(self.text[self.st.widgets[k].range.clone()].as_bytes());
        h.write_u64(self.width.to_bits() as u64);
        h.write_u64(self.th.dark as u64);
        h.write_u64(self.th.sheet_key);
        // taille du texte : un changement refait la mesure (tables, panneau des propriétés…)
        h.write_u64(self.th.base.to_bits() as u64);
        h.finish()
    }

    /// Tâches du texte (une passe, gardée le temps de la mise en page).
    pub fn tasks(&self) -> Rc<Vec<md_core::live::tasks::Task>> {
        self.tasks.get_or_init(|| Rc::new(md_core::live::tasks::tasks(&self.text, &self.st))).clone()
    }

    /// Mentions du texte (une passe, gardée le temps de la mise en page).
    pub fn mentions(&self) -> Rc<Vec<md_core::live::tasks::MentionRef>> {
        self.mentions.get_or_init(|| Rc::new(md_core::live::tasks::mention_refs(&self.text, &self.st))).clone()
    }

    fn widget_h(&self, k: usize, c: &Caches) -> f32 {
        let w = &self.st.widgets[k];
        c.widget_h.get(&self.widget_key(k)).copied().unwrap_or_else(|| widgets::estimate(&w.kind, &self.text[w.range.clone()], &self.th))
    }

    /// Rang global du titre de la ligne `i`.
    pub fn heading_index(&self, i: usize) -> Option<usize> {
        self.head_idx[i]
    }

    /// Admonition `k` repliable : repliée ou non (`None` : pas repliable).
    pub fn callout_folded(&self, k: usize) -> Option<bool> {
        let WidgetKind::Callout { fold: Some(f), .. } = self.st.widgets[k].kind else { return None };
        let flipped = self.callout_ord[k].is_some_and(|o| self.opts.callouts_flipped.contains(&o));
        Some((f == '-') != flipped)
    }

    /// Rang de l'admonition `k` parmi les admonitions du texte.
    pub fn callout_ord(&self, k: usize) -> Option<usize> {
        self.callout_ord[k]
    }

    /// Titre replié qui cache la ligne `i`.
    pub fn fold_owner(&self, i: usize) -> Option<usize> {
        self.fold_by[i]
    }

    fn role(&self, i: usize) -> Role {
        if self.opts.source {
            return Role::Normal;
        }
        if self.fold_by[i].is_some() {
            return Role::Hidden;
        }
        // une ligne de balises HTML de bloc (`<div align="center">`, `</details>`…) : cachée hors du caret ; la
        // première ligne d'un `<details>` est son titre
        let l = &self.st.lines[i];
        if l.html_only && !self.revealed(i) {
            let header = l.widget.is_some_and(|k| self.st.widgets[k].lines.start == i);
            let shown = l.widget.is_some_and(|k| self.wrev[k]);
            if !header && !shown {
                return Role::Hidden;
            }
        }
        let Some(k) = self.st.lines[i].widget else { return Role::Normal };
        let w = &self.st.widgets[k];
        if self.opts.hide_frontmatter && w.kind == WidgetKind::Frontmatter {
            return Role::Hidden;
        }
        let rev = self.wrev[k];
        if widgets::replaces(&w.kind) {
            if !rev {
                return if i == w.lines.start { Role::WidgetTop(k) } else { Role::Hidden };
            }
            if widgets::previews(&w.kind) && i + 1 == w.lines.end {
                return Role::Preview(k);
            }
        }
        if self.callout_folded(k) == Some(true) && !rev && i > w.lines.start {
            return Role::Hidden;
        }
        Role::Normal
    }

    /// Position et hauteur (mesurée en cache ou estimée) de la ligne `i`.
    fn view(&self, i: usize, c: &Caches) -> LineView {
        let th = &self.th;
        let revealed = self.revealed(i);
        let l = &self.st.lines[i];
        let mut x = l.cls.quote as f32 * self.quote_indent();
        if let Some(li) = &l.cls.list {
            x += li.indent as f32 * th.base * 0.45 + LIST_W;
        }
        if l.is_code() {
            // dans une citation (admonition), le bloc est décalé comme son texte
            x = l.cls.quote as f32 * self.quote_indent() + CODE_PAD_X;
        }
        let mut pad_top = match l.kind {
            LineKind::Heading(h) => th.base * if h <= 2 { 0.9 } else { 0.5 },
            _ => 0.0,
        };
        // un `<details>` (admonition sans `> `) : son texte en retrait comme celui d'une admonition
        if l.cls.quote == 0
            && let Some(k) = l.widget
            && matches!(self.st.widgets[k].kind, WidgetKind::Callout { .. })
        {
            x += self.quote_indent();
        }
        // admonition en carte : marge en haut de la carte, place de l'icône devant le titre
        if let Some((_, true, _)) = self.card_line(i) {
            pad_top += CARD_PAD;
            x += self.card_icon_w();
        }
        if self.opts.source {
            x = 4.0;
            pad_top = 0.0;
        }
        let role = self.role(i);
        let wrap = (self.width - x - 4.0).max(40.0);
        // ligne centrée (`<div align="center">`) : les rangées sont centrées autour de l'origine, au milieu
        if l.centered && !revealed && !self.opts.source && l.widget.is_none() {
            x += wrap * 0.5;
        }
        let mut v = LineView { x, y: 0.0, pad_top, h: 0.0, revealed, role, extra: 0.0, wrap };
        v.h = match role {
            Role::Hidden => 0.0,
            Role::WidgetTop(k) => self.widget_h(k, c) + 2.0 * WIDGET_PAD,
            _ => c.heights.get(&self.height_key(i, &v)).copied().unwrap_or_else(|| self.estimate(i, &v)),
        };
        if let Role::Preview(k) = role {
            v.extra = self.widget_h(k, c) + 2.0 * WIDGET_PAD;
            v.h += v.extra;
        }
        v
    }

    fn revealed(&self, i: usize) -> bool {
        if self.opts.source {
            return true;
        }
        let l = &self.st.lines[i];
        match l.kind {
            LineKind::Code { block, .. } => {
                let b = &self.st.code_blocks[block];
                self.touches(b.start, b.end)
            }
            _ => self.touches(l.start, l.end),
        }
    }

    /// Même texte et même largeur, autre sélection : seules les lignes dont la révélation change
    /// (ancienne et nouvelle sélection, blocs de code) sont remises en page.
    pub fn reselect(mut self, sel: Sel, focused: bool) -> Layout {
        let old = self.sel;
        self.sel = focused.then_some(sel);
        let lines_of = |s: Option<Sel>, st: &Structure| s.map(|s| st.line_of(s.min())..=st.line_of(s.max()));
        let (ro, rn) = (lines_of(old, &self.st), lines_of(self.sel, &self.st));
        let wrev: Vec<bool> = (0..self.st.widgets.len()).map(|k| self.widget_revealed(k)).collect();
        let changed_w: Vec<usize> = (0..wrev.len()).filter(|&k| wrev[k] != self.wrev[k]).collect();
        self.wrev = wrev;
        let caches = self.caches.clone();
        let c = caches.borrow();
        for i in 0..self.views.len() {
            let in_sel = ro.as_ref().is_some_and(|r| r.contains(&i)) || rn.as_ref().is_some_and(|r| r.contains(&i));
            let in_w = self.st.lines[i].widget.is_some_and(|k| changed_w.contains(&k));
            if in_sel || in_w || self.revealed(i) != self.views[i].revealed {
                self.built[i] = OnceCell::new();
                self.views[i] = self.view(i, &c);
            }
        }
        drop(c);
        self.place();
        self
    }

    /// Retrait du texte par niveau de citation (feuille de style).
    pub fn quote_indent(&self) -> f32 {
        self.th.sheet.quote.indent
    }

    fn touches(&self, a: usize, b: usize) -> bool {
        if self.opts.source {
            return true;
        }
        self.sel.is_some_and(|s| s.touches(a, b))
    }

    fn place(&mut self) {
        let mut y = 0.0;
        for v in &mut self.views {
            v.y = y;
            y += v.h;
        }
        self.height = y;
    }

    fn height_key(&self, i: usize, v: &LineView) -> u64 {
        let l = &self.st.lines[i];
        let mut h = Fx::default();
        h.write(self.text[l.start..l.end].as_bytes());
        let kind = match l.kind {
            LineKind::Text => 1,
            LineKind::Heading(n) => 10 + n as u64,
            LineKind::Rule => 2,
            LineKind::Blank => 3,
            LineKind::Code { fence, .. } => 4 + fence as u64,
            LineKind::Front => 6,
        };
        for x in [kind, l.num.map_or(0, |n| n + 1), v.revealed as u64, self.opts.heading_numbers as u64, v.x.to_bits() as u64, self.width.to_bits() as u64, self.th.base.to_bits() as u64, self.th.sheet_key, v.pad_top.to_bits() as u64, self.pad_bottom(i).to_bits() as u64] {
            h.write_u64(x);
        }
        h.finish()
    }

    fn base_size(&self, i: usize) -> f32 {
        if self.opts.source {
            return self.th.mono.size;
        }
        match self.st.lines[i].kind {
            LineKind::Heading(h) => self.th.heading_size(h as usize),
            LineKind::Code { .. } => self.th.mono.size,
            _ => self.th.base,
        }
    }

    fn estimate(&self, i: usize, v: &LineView) -> f32 {
        let l = &self.st.lines[i];
        if matches!(l.kind, LineKind::Code { fence: true, .. }) && !v.revealed {
            return FENCE_H;
        }
        let size = self.base_size(i);
        let chars = self.text[l.content()..l.end].chars().count() as f32;
        let rows = (chars * size * 0.5 / v.wrap.max(40.0)).ceil().max(1.0);
        v.pad_top + rows * size * 1.3 + self.pad_bottom(i)
    }

    fn pad_bottom(&self, i: usize) -> f32 {
        if self.opts.source {
            return 0.0;
        }
        let card = match self.card_line(i) {
            Some((_, _, true)) => CARD_PAD,
            _ => 0.0,
        };
        card + match self.st.lines[i].kind {
            LineKind::Heading(h) if h <= 2 => self.th.base * 0.3,
            _ => 0.0,
        }
    }

    /// Ligne d'une admonition rendue en carte ([`crate::CalloutLook::Card`]) : (widget, première ligne, dernière
    /// ligne visible de la carte).
    pub fn card_line(&self, i: usize) -> Option<(usize, bool, bool)> {
        if self.opts.source || self.th.sheet.callout.look != crate::CalloutLook::Card {
            return None;
        }
        let k = self.st.lines[i].widget?;
        let w = &self.st.widgets[k];
        if !matches!(w.kind, WidgetKind::Callout { .. }) {
            return None;
        }
        let first = i == w.lines.start;
        let folded = self.callout_folded(k) == Some(true) && !self.wrev.get(k).copied().unwrap_or(false);
        let last = i + 1 == w.lines.end || (first && folded);
        Some((k, first, last))
    }

    /// Largeur réservée à l'icône devant le titre d'une admonition en carte.
    pub fn card_icon_w(&self) -> f32 {
        (self.th.base * 1.5).round()
    }

    /// Met en page les lignes de la plage verticale `y` (relative) et corrige les positions ;
    /// recommence si les hauteurs mesurées déplacent la plage visible.
    pub fn prepare(&mut self, y: Range<f32>) {
        for _ in 0..4 {
            let (a, b) = (self.line_at_y(y.start), self.line_at_y(y.end));
            let mut moved = false;
            for i in a..=b {
                let h = self.measure(i);
                if (h - self.views[i].h).abs() > 0.1 {
                    self.views[i].h = h;
                    moved = true;
                }
            }
            if !moved {
                return;
            }
            self.place();
        }
    }

    /// Nombre de lignes déjà mises en page (tests de virtualisation).
    pub fn built_count(&self) -> usize {
        self.built.iter().filter(|c| c.get().is_some()).count()
    }

    fn measure(&self, i: usize) -> f32 {
        let v = &self.views[i];
        match v.role {
            Role::Hidden | Role::WidgetTop(_) => return v.h,
            _ => {}
        }
        let h = v.pad_top + self.built(i).galley.size().y + self.pad_bottom(i);
        self.caches.borrow_mut().heights.insert(self.height_key(i, v), h);
        h + v.extra
    }

    /// Rectangle (relatif) où dessiner le widget d'une ligne `WidgetTop` / `Preview`.
    pub fn widget_rect(&self, i: usize) -> Option<(usize, egui::Rect)> {
        let v = &self.views[i];
        let (k, top, h) = match v.role {
            Role::WidgetTop(k) => (k, v.y, v.h),
            Role::Preview(k) => (k, v.y + v.h - v.extra, v.extra),
            _ => return None,
        };
        // un diagramme (bloc de code) s'aligne sur les cadres des blocs de code, au bord de la colonne
        let x = if self.st.lines[i].is_code() { 0.0 } else { v.x.max(4.0) };
        Some((k, egui::Rect::from_min_size(egui::pos2(x, top + WIDGET_PAD), egui::vec2(self.width - x, (h - 2.0 * WIDGET_PAD).max(1.0)))))
    }

    /// Enregistre la hauteur mesurée d'un widget ; vrai si elle diffère de celle de la mise en page.
    pub fn record_widget_h(&self, k: usize, h: f32, laid: f32) -> bool {
        self.caches.borrow_mut().widget_h.insert(self.widget_key(k), h);
        (h - laid).abs() > 0.5
    }


    pub fn origin(&self, i: usize) -> Vec2 {
        let v = &self.views[i];
        Vec2::new(v.x, v.y + v.pad_top)
    }

    /// Ligne contenant l'octet `b`.
    pub fn line_of(&self, b: usize) -> usize {
        self.st.line_of(b)
    }

    /// Ligne sous l'ordonnée `y` (relative).
    pub fn line_at_y(&self, y: f32) -> usize {
        self.views.partition_point(|v| v.y + v.h <= y).min(self.views.len() - 1)
    }

    pub fn built(&self, i: usize) -> &Built {
        self.built[i].get_or_init(|| self.build(i))
    }

    pub fn galley(&self, i: usize) -> &Arc<Galley> {
        &self.built(i).galley
    }

    /// Caractère du galley pour l'octet source `b` de la ligne `i`.
    pub fn disp_of(&self, i: usize, b: usize) -> usize {
        let bl = self.built(i);
        for s in &bl.segs {
            if s.shown && s.src.start <= b && b <= s.src.end {
                return s.disp.start + self.text[s.src.start..b].chars().count();
            }
        }
        for s in &bl.segs {
            if s.src.start <= b && b < s.src.end {
                return s.disp.start;
            }
        }
        if b >= self.st.lines[i].end { bl.galley.end().index.0 } else { 0 }
    }

    /// Octet source pour le caractère `c` du galley de la ligne `i` (préférence : texte visible).
    pub fn src_of(&self, i: usize, c: usize) -> usize {
        let bl = self.built(i);
        for s in &bl.segs {
            if s.shown && s.disp.start <= c && c <= s.disp.end {
                let k = c - s.disp.start;
                let seg = &self.text[s.src.clone()];
                let b = s.src.start + seg.char_indices().nth(k).map_or(seg.len(), |(o, _)| o);
                // jamais au milieu d'un graphème (clic, ↑↓ entre deux lettres d'un « é » décomposé ou d'un émoji)
                return md_core::live::commands::grapheme_floor(&self.text, b).max(s.src.start);
            }
        }
        for s in &bl.segs {
            if !s.shown && s.disp.start <= c && c <= s.disp.end && !s.disp.is_empty() {
                return s.src.start;
            }
        }
        let l = &self.st.lines[i];
        if c == 0 { if self.opts.source { l.start } else { l.content() } } else { l.end }
    }

    /// Lien sous l'octet `b` : (destination, lien wiki).
    pub fn link_at(&self, b: usize) -> Option<(String, bool)> {
        let i = self.line_of(b);
        self.built(i).links.iter().find(|l| l.0.start <= b && b < l.0.end).map(|l| (l.1.clone(), l.2))
    }

    /// Lien sous le point `p` (relatif au widget), seulement si le point est sur le texte : à droite de la fin d'une
    /// ligne, un clic place le caret (au bout du lien) au lieu de le suivre.
    pub fn link_under(&self, p: Vec2) -> Option<(String, bool)> {
        let i = self.line_at_y(p.y);
        let rel = (p - self.origin(i)).to_pos2();
        let g = self.galley(i);
        if !g.rows.iter().any(|r| r.rect().expand2(Vec2::new(1.0, 0.0)).contains(rel)) {
            return None;
        }
        self.link_at(self.src_at(p))
    }

    /// Octet source sous le point `p` (relatif au widget).
    pub fn src_at(&self, p: Vec2) -> usize {
        let i = self.line_at_y(p.y);
        let c = self.galley(i).cursor_from_pos(p - self.origin(i));
        self.src_of(i, c.index.0)
    }

    /// Rectangle du caret (relatif) à l'octet `b`.
    pub fn caret_rect(&self, b: usize) -> egui::Rect {
        let i = self.line_of(b);
        let r = self.galley(i).pos_from_cursor(CCursor::new(self.disp_of(i, b)));
        r.translate(self.origin(i))
    }

    fn build(&self, i: usize) -> Built {
        let th = &self.th;
        let text = &*self.text;
        let l = &self.st.lines[i];
        let v = &self.views[i];
        let content = if self.opts.source { l.start } else { l.content() };
        let revealed = v.revealed;

        // style par octet du contenu
        let n = l.end - content;
        let mut st = vec![0u32; n];
        // couleurs des `<span style="color">` de la ligne (leur rang plus un dans les bits de COLOR_SHIFT)
        let mut palette: Vec<Color32> = vec![];
        let mut links = vec![];
        let mut set = |a: usize, b: usize, f: u32| {
            let (a, b) = (a.max(content), b.min(l.end));
            for x in a..b.max(a) {
                st[x - content] |= f;
            }
        };
        let hide = if revealed { DIM } else { HIDE };
        // en-tête de callout : `[!type]±` masqué, couleur du type, titre par défaut si vide
        let mut callout: Option<(Color32, Option<String>)> = None;
        if let Some(k) = l.widget
            && let WidgetKind::Callout { ty, title, .. } = &self.st.widgets[k].kind
            && i == self.st.widgets[k].lines.start
            && l.cls.quote == 0
        {
            // `<details>` : ses balises cachées, le texte de son `<summary>` pour titre
            set(content, l.end, hide);
            let color = th.sheet.callout_color(ty, th.dark);
            callout = Some((color, (!revealed).then(|| title.clone())));
        } else if let Some(k) = l.widget
            && let WidgetKind::Callout { ty, title, .. } = &self.st.widgets[k].kind
            && i == self.st.widgets[k].lines.start
        {
            let default = crate::style::callout_style(ty).1;
            let color = th.sheet.callout_color(ty, th.dark);
            let s = &text[content..l.end];
            let mut m = s.find(']').map_or(0, |x| x + 1);
            if s[m..].starts_with(['+', '-']) {
                m += 1;
            }
            m += s[m..].len() - s[m..].trim_start().len();
            set(content, content + m, hide);
            callout = Some((color, (title.is_empty() && !revealed).then(|| default.to_string())));
        }
        // couleurs de la coloration syntaxique d'une ligne de code
        let colors = self.code_colors(i, content);
        match &l.kind {
            LineKind::Code { fence: true, .. } | LineKind::Rule => set(content, l.end, hide),
            LineKind::Heading(_) => set(content, l.start + l.cls.heading.map_or(0, |h| h.1), hide),
            _ => {}
        }
        if let Some(p) = l.para {
            let pr = self.st.para_range(p);
            let spans = self.caches.borrow_mut().inline.get(&text[pr.clone()]);
            let off = pr.start;
            for sp in spans.iter() {
                let (a, b) = (sp.range.start + off, sp.range.end + off);
                if a >= l.end || b <= content {
                    continue;
                }
                let mut style = sp.style as u32;
                if let Some([r, g, b]) = sp.color
                    && palette.len() < 255
                {
                    palette.push(Color32::from_rgb(r, g, b));
                    style |= (palette.len() as u32) << COLOR_SHIFT;
                }
                if sp.style == WIKI
                    && let (Some(f), Some(u)) = (&self.opts.wiki_exists, &sp.url)
                    && !f(u)
                {
                    style |= MISSING;
                }
                set(a, b, style);
                if let Some(u) = &sp.url {
                    let u = if sp.style == MENTION { format!("{MENTION_PREFIX}{u}") } else { u.clone() };
                    links.push((a..b, u, sp.style == WIKI));
                }
                let m = if self.touches(a, b) { DIM } else { HIDE };
                for r in &sp.marks {
                    set(r.start + off, r.end + off, m);
                }
            }
        }

        // tâche : métadonnées (dates, priorité, récurrence…) en pastilles
        let task = if self.opts.source { None } else { l.cls.list.as_ref().and_then(|x| x.task).map(|t| t.1) };
        if let Some(status) = task {
            use md_core::live::tasks::{Field, Priority, StatusKind, parse_meta, status_kind};
            let open = matches!(status_kind(status), StatusKind::Todo | StatusKind::InProgress);
            let today = self.opts.today.as_deref();
            for m in parse_meta(&text[content..l.end]) {
                let blocked = || {
                    let all = self.tasks();
                    let open_ids = md_core::live::tasks::open_ids(&all);
                    m.value.split(',').any(|d| open_ids.contains(d.trim()))
                };
                let variant: u32 = match m.field {
                    Field::DependsOn if open && blocked() => 1,
                    Field::Due if open && today.is_some_and(|t| m.value.as_str() < t) => 1,
                    Field::Due if open && today.is_some_and(|t| m.value.as_str() == t) => 2,
                    Field::Done => 3,
                    Field::Priority(Priority::Highest | Priority::High) if open => 4,
                    Field::Priority(Priority::Medium) if open => 5,
                    Field::Priority(Priority::Low | Priority::Lowest) if open => 6,
                    _ => 0,
                };
                set(content + m.range.start, content + m.range.end, TMETA | variant << TMETA_SHIFT);
                if self.opts.task_editor {
                    let f = md_core::live::tasks::field_emoji(m.field);
                    links.push((content + m.range.start..content + m.range.end, format!("{TASK_FIELD_PREFIX}{f}"), false));
                }
            }
        }

        // format
        let size = self.base_size(i);
        let mono = l.is_code() || self.opts.source;
        let color = match (&l.kind, &callout) {
            (_, Some((c, _))) => *c,
            (LineKind::Heading(_), _) => self.opts.heading_color.unwrap_or(th.strong),
            _ => th.text,
        };
        let task_done = task.is_some_and(|c| {
            use md_core::live::tasks::{StatusKind, status_kind};
            matches!(status_kind(c), StatusKind::Done | StatusKind::Cancelled)
        });
        let fence = matches!(l.kind, LineKind::Code { fence: true, .. });
        let heading_weight = match l.kind {
            LineKind::Heading(h) if !self.opts.source => Some(th.sheet.heading_weight(h as usize)),
            // titre d'une admonition en carte : demi-gras, comme Obsidian
            _ if callout.is_some() && self.card_line(i).is_some() => Some(Weight::SemiBold),
            _ => None,
        };
        let fmt = |f: u32| {
            let (f8, link) = (f as u16, f & (LINK | WIKI) as u32 != 0);
            let code = mono || f8 & CODE != 0;
            // graisse : celle du titre, ou celle du gras ; la plus forte des deux
            let bold = f8 & BOLD != 0;
            let weight = match (heading_weight, bold) {
                (Some(w), true) => w.max(th.sheet.bold_weight),
                (Some(w), false) => w,
                (None, true) => th.sheet.bold_weight,
                (None, false) => Weight::Regular,
            };
            let (font, skew) = if code {
                (FontId::monospace(if mono { size } else { size * th.sheet.inline_code_scale }), f8 & ITAL != 0)
            } else {
                th.text_font(size, weight, f8 & ITAL != 0)
            };
            let mention = f8 & MENTION != 0 && f & DIM == 0;
            let c = if f & DIM != 0 || fence || task_done || f & MISSING != 0 {
                th.weak
            } else if mention {
                th.accent
            } else if link {
                th.link
            } else if bold && !th.real_bold() {
                // sans police grasse, le gras se voit à sa couleur
                th.strong
            } else {
                color
            };
            if f & TMETA != 0 {
                let (fg, bg) = task_meta_colors((f >> TMETA_SHIFT) & 7, th);
                return TextFormat {
                    font_id: th.text_font(size * 0.88, Weight::Regular, false).0,
                    color: if task_done { th.weak } else { fg },
                    background: if task_done { Color32::TRANSPARENT } else { bg },
                    valign: egui::Align::Center,
                    ..Default::default()
                };
            }
            let mut tf = TextFormat {
                font_id: font,
                color: c,
                italics: skew,
                background: if f8 & CODE != 0 && !mono {
                    th.code_bg
                } else if f8 & MARK != 0 {
                    Color32::from_rgba_unmultiplied(255, 208, 0, if th.dark { 70 } else { 110 })
                } else if mention {
                    th.accent.gamma_multiply(if th.dark { 0.22 } else { 0.14 })
                } else {
                    Color32::TRANSPARENT
                },
                strikethrough: if f8 & STRIKE != 0 || task_done { Stroke::new(1.0, th.weak) } else { Stroke::NONE },
                underline: if link && f & MISSING == 0 { Stroke::new(1.0, th.link.gamma_multiply(0.5)) } else { Stroke::NONE },
                ..Default::default()
            };
            let colored = (f >> COLOR_SHIFT) as usize;
            let colored = (colored > 0 && f & DIM == 0 && !link).then(|| palette.get(colored - 1).copied()).flatten();
            crate::live::widgets::html_format(&mut tf, f8, colored, size, th);
            tf
        };

        let mut job = LayoutJob::default();
        job.wrap.max_width = v.wrap;
        if l.centered && !revealed && !self.opts.source && l.widget.is_none() {
            job.halign = egui::Align::Center;
        }
        let mut segs = vec![];
        let mut dc = 0usize;
        if let (true, false, Some(no)) = (self.opts.heading_numbers, self.opts.margin_numbers, &l.heading_no) {
            let t = format!("{no}  ");
            let k = t.chars().count();
            let mut f = fmt(0);
            f.color = th.weak;
            job.append(&t, 0.0, f);
            segs.push(Seg { src: content..content, disp: 0..k, shown: false });
            dc = k;
        }
        if let Some((_, Some(title))) = &callout {
            let k = title.chars().count();
            job.append(title, 0.0, fmt(0));
            segs.push(Seg { src: l.end..l.end, disp: dc..dc + k, shown: false });
            dc += k;
        }
        let mut a = 0;
        while a < n {
            let f = st[a];
            let mut b = a + 1;
            while b < n && st[b] == f && colors.as_ref().is_none_or(|c| c[b] == c[a]) {
                b += 1;
            }
            let src = content + a..content + b;
            if f & HIDE != 0 {
                // `<br>` : un retour à la ligne à sa place (ajouté à l'affichage, sans source)
                let breaks = if f as u16 & BR != 0 { text[src.clone()].to_ascii_lowercase().matches("<br").count() } else { 0 };
                segs.push(Seg { src: src.clone(), disp: dc..dc, shown: false });
                for _ in 0..breaks {
                    job.append("\n", 0.0, fmt(0));
                    segs.push(Seg { src: src.end..src.end, disp: dc..dc + 1, shown: false });
                    dc += 1;
                }
            } else {
                let s = &text[src.clone()];
                let k = s.chars().count();
                let mut tf = fmt(f);
                if let Some(c) = &colors {
                    tf.color = c[a];
                }
                job.append(s, 0.0, tf);
                segs.push(Seg { src, disp: dc..dc + k, shown: true });
                dc += k;
            }
            a = b;
        }
        let galley = self.ctx.fonts_mut(|fo| {
            let row_h = fo.row_height(&fmt(0).font_id);
            job.first_row_min_height = if fence && !revealed { FENCE_H } else { row_h };
            if job.text.is_empty() {
                job.append("", 0.0, fmt(0));
            }
            fo.layout_job(job)
        });
        Built { galley, segs, links }
    }

    /// Le bloc de code `block` : lignes de la fence ouvrante et du corps, langage, et texte du corps sans les préfixes
    /// de citation (un bloc dans une admonition) avec la position du contenu de chaque ligne dans ce texte.
    pub fn code_block(&self, block: usize) -> Rc<CodeBlock> {
        if let Some(cb) = self.code_cache.borrow().get(&block) {
            return cb.clone();
        }
        let b = &self.st.code_blocks[block];
        let (a, z) = (self.line_of(b.start), self.line_of(b.end.saturating_sub(1)).max(self.line_of(b.start)));
        let closed = z > a && matches!(self.st.lines[z].kind, LineKind::Code { fence: true, .. });
        let body = a + 1..if closed { z } else { z + 1 };
        let first = &self.st.lines[a];
        let lang = md_core::live::syntax::fence_lang(&self.text[first.content()..first.end]);
        let mut text = String::new();
        let mut offsets = Vec::with_capacity(body.len());
        for j in body.clone() {
            let l = &self.st.lines[j];
            if j > body.start {
                text.push('\n');
            }
            offsets.push(text.len());
            text.push_str(&self.text[l.content()..l.end]);
        }
        let cb = Rc::new(CodeBlock { open: a, body, lang, text, offsets });
        self.code_cache.borrow_mut().insert(block, cb.clone());
        cb
    }

    /// Couleur de chaque octet d'une ligne de code à partir de `content` (coloration du bloc entier, découpée par ligne).
    fn code_colors(&self, i: usize, content: usize) -> Option<Vec<Color32>> {
        let l = &self.st.lines[i];
        let LineKind::Code { block, fence: false } = l.kind else { return None };
        let hl = self.opts.hl.as_ref()?;
        // un diagramme Mermaid en cours d'édition garde sa coloration (aucune)
        if l.widget.is_some_and(|k| self.st.widgets[k].kind == WidgetKind::Mermaid) {
            return None;
        }
        let cb = self.code_block(block);
        let off = *cb.offsets.get(i.checked_sub(cb.body.start)?)?;
        let job = hl.job(&cb.text, &cb.lang, &self.th, f32::INFINITY);
        let n = l.end - content;
        let mut col = vec![self.th.text; n];
        // octet `x` de la ligne (après le préfixe de citation) ↔ `off + x - l.content()` dans le texte du bloc
        for sec in &job.sections {
            let r = &sec.byte_range;
            let (a, z) = (r.start.0.max(off), r.end.0.min(off + l.end - l.content()));
            for x in a..z.max(a) {
                col[x - off + l.content() - content] = sec.format.color;
            }
        }
        Some(col)
    }
}

/// Un bloc de code vu par l'affichage (voir [`Layout::code_block`]).
pub struct CodeBlock {
    /// ligne de la fence ouvrante
    pub open: usize,
    /// lignes du corps (sans les fences)
    pub body: std::ops::Range<usize>,
    pub lang: String,
    /// corps sans les préfixes `> ` ; position du contenu de chaque ligne du corps
    pub text: String,
    pub offsets: Vec<usize>,
}

/// Hachage rapide (type FxHash) pour les clés du cache des hauteurs.
#[derive(Default)]
struct Fx(u64);

impl Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        let mut it = bytes.chunks_exact(8);
        for c in &mut it {
            self.write_u64(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let mut last = [0u8; 8];
        let r = it.remainder();
        last[..r.len()].copy_from_slice(r);
        self.write_u64(u64::from_le_bytes(last) ^ (r.len() as u64) << 56);
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

/// Couleurs (texte, fond) d'une pastille de tâche : 0 neutre, 1 échéance dépassée, 2 échéance du jour,
/// 3 date de fin, 4 priorité haute, 5 moyenne, 6 basse.
fn task_meta_colors(variant: u32, th: &Theme) -> (Color32, Color32) {
    let tint = |c: Color32| (c, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), if th.dark { 40 } else { 28 }));
    let (red, orange, green, blue) = if th.dark {
        (Color32::from_rgb(255, 110, 100), Color32::from_rgb(240, 170, 60), Color32::from_rgb(110, 200, 120), Color32::from_rgb(120, 170, 255))
    } else {
        (Color32::from_rgb(200, 40, 30), Color32::from_rgb(190, 110, 0), Color32::from_rgb(30, 130, 60), Color32::from_rgb(40, 100, 210))
    };
    match variant {
        1 | 4 => tint(red),
        2 | 5 => tint(orange),
        3 => tint(green),
        6 => tint(blue),
        _ => (th.weak, if th.dark { Color32::from_white_alpha(14) } else { Color32::from_black_alpha(12) }),
    }
}

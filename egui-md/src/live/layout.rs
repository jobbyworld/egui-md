//! Mise en page : une ligne source = un galley ; la syntaxe est retirée du galley (ou atténuée si la
//! sélection la touche) ; correspondance offset source ↔ caractère du galley par segments.

use std::ops::Range;
use std::sync::Arc;

use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley, Stroke, Ui, Vec2};
use pulldown_cmark::{Event, Options, Parser, Tag};

use super::model::{LineCls, Sel, classify, fence, list_numbers};
use crate::theme::Theme;

/// Segment : plage source (octets absolus) ↔ plage du galley (caractères). Masqué : `disp` vide.
#[derive(Clone, Debug)]
pub struct Seg {
    pub src: Range<usize>,
    pub disp: Range<usize>,
    pub shown: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    Heading(u8),
    Code { fence: bool },
    Rule,
}

pub struct Line {
    pub start: usize,
    pub end: usize,
    /// début (absolu) du texte mis en page ; avant : préfixe dessiné dans la gouttière
    pub content: usize,
    pub cls: LineCls,
    /// numéro affiché d'un item de liste ordonnée (calculé, pas celui écrit dans la source)
    pub num: Option<u64>,
    pub kind: Kind,
    /// syntaxe de la ligne visible (caret sur la ligne / dans le bloc de code)
    pub revealed: bool,
    pub galley: Arc<Galley>,
    pub segs: Vec<Seg>,
    /// position du galley (relative au widget)
    pub x: f32,
    pub y: f32,
    pub pad_top: f32,
    pub h: f32,
}

impl Line {
    pub fn origin(&self) -> Vec2 {
        Vec2::new(self.x, self.y + self.pad_top)
    }

    /// Caractère du galley pour l'octet source `b` (dans `[start, end]`).
    pub fn disp_of(&self, b: usize) -> usize {
        for s in &self.segs {
            if s.shown && s.src.start <= b && b <= s.src.end {
                return s.disp.start + self_chars(&self.galley, s, b);
            }
        }
        for s in &self.segs {
            if s.src.start <= b && b < s.src.end {
                return s.disp.start;
            }
        }
        if b >= self.end { self.galley.end().index.0 } else { 0 }
    }

    /// Octet source pour le caractère `c` du galley (préférence : texte visible).
    pub fn src_of(&self, c: usize) -> usize {
        for s in &self.segs {
            if s.shown && s.disp.start <= c && c <= s.disp.end {
                let text = self.galley.job.text.as_str();
                let db = char_to_byte(text, s.disp.start);
                let de = char_to_byte(text, c);
                return s.src.start + (de - db);
            }
        }
        if c == 0 { self.content } else { self.end }
    }
}

fn char_to_byte(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |(i, _)| i)
}

/// Nombre de caractères entre le début du segment visible et `b` (le texte du segment est identique à la source).
fn self_chars(g: &Galley, s: &Seg, b: usize) -> usize {
    let text = g.job.text.as_str();
    let db = char_to_byte(text, s.disp.start);
    text[db..db + (b - s.src.start).min(text.len() - db)].chars().count()
}

pub struct Layout {
    pub lines: Vec<Line>,
    pub height: f32,
}

impl Layout {
    /// Ligne contenant l'octet `b`.
    pub fn line_of(&self, b: usize) -> usize {
        self.lines.partition_point(|l| l.start <= b).saturating_sub(1)
    }

    /// Ligne sous l'ordonnée `y` (relative).
    pub fn line_at_y(&self, y: f32) -> usize {
        self.lines.partition_point(|l| l.y + l.h <= y).min(self.lines.len() - 1)
    }

    /// Octet source sous le point `p` (relatif au widget).
    pub fn src_at(&self, p: Vec2) -> usize {
        let l = &self.lines[self.line_at_y(p.y)];
        let c = l.galley.cursor_from_pos(p - l.origin());
        l.src_of(c.index.0)
    }

    /// Rectangle du caret (relatif) à l'octet `b`.
    pub fn caret_rect(&self, b: usize) -> egui::Rect {
        let l = &self.lines[self.line_of(b)];
        let r = l.galley.pos_from_cursor(CCursor::new(l.disp_of(b)));
        r.translate(l.origin())
    }
}

const BOLD: u8 = 1;
const ITAL: u8 = 2;
const STRIKE: u8 = 4;
const CODE: u8 = 8;
const LINK: u8 = 16;
const DIM: u8 = 32;
const HIDE: u8 = 64;

struct Span {
    range: Range<usize>,
    style: u8,
    /// délimiteurs à masquer
    marks: Vec<Range<usize>>,
}

/// Éléments inline (gras, italique, barré, liens, code) avec leurs délimiteurs.
fn inline_spans(text: &str) -> Vec<Span> {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    let mut out = vec![];
    // pile : (style, début, fin, 1er enfant, fin du dernier enfant)
    let mut stack: Vec<(u8, Range<usize>, Option<usize>, usize)> = vec![];
    for (ev, r) in Parser::new_ext(text, opts).into_offset_iter() {
        let child = |stack: &mut Vec<(u8, Range<usize>, Option<usize>, usize)>, r: &Range<usize>| {
            if let Some(top) = stack.last_mut() {
                top.2.get_or_insert(r.start);
                top.3 = top.3.max(r.end);
            }
        };
        match ev {
            Event::Start(t) => {
                let style = match t {
                    Tag::Strong => BOLD,
                    Tag::Emphasis => ITAL,
                    Tag::Strikethrough => STRIKE,
                    Tag::Link { .. } => LINK,
                    _ => 0,
                };
                if style != 0 {
                    child(&mut stack, &r);
                    stack.push((style, r.clone(), None, r.start));
                } else {
                    // conteneur de bloc : n'est pas un enfant inline
                }
            }
            Event::End(_) => {
                if let Some(top) = stack.last()
                    && top.1.end == r.end
                    && top.1.start == r.start
                {
                    let (style, range, first, last) = stack.pop().unwrap();
                    let (a, b) = match first {
                        Some(f) => (f, last),
                        None => (range.start, range.start),
                    };
                    let mut marks = vec![range.start..a];
                    if b < range.end {
                        marks.push(b..range.end);
                    }
                    out.push(Span { range: range.clone(), style, marks });
                    child(&mut stack, &range);
                }
            }
            Event::Code(_) => {
                child(&mut stack, &r);
                let s = &text[r.clone()];
                let n = s.bytes().take_while(|&b| b == b'`').count();
                let m = s.bytes().rev().take_while(|&b| b == b'`').count().min(n);
                if n > 0 && r.len() >= n + m {
                    out.push(Span {
                        range: r.clone(),
                        style: CODE,
                        marks: vec![r.start..r.start + n, r.end - m..r.end],
                    });
                }
            }
            _ => child(&mut stack, &r),
        }
    }
    out
}

pub struct Params<'a> {
    pub text: &'a str,
    pub sel: Sel,
    pub focused: bool,
    pub width: f32,
    pub th: &'a Theme,
}

pub const QUOTE_W: f32 = 18.0;
pub const LIST_W: f32 = 26.0;

pub fn build(ui: &Ui, p: &Params) -> Layout {
    let th = p.th;
    let text = p.text;
    let spans = inline_spans(text);
    // le caret ne révèle la syntaxe que si l'éditeur a le focus
    let sel = if p.focused { Some(p.sel) } else { None };
    let touches = |a: usize, b: usize| sel.is_some_and(|s| s.touches(a, b));

    // bornes des lignes et blocs de code
    let mut bounds = vec![];
    let mut s = 0;
    for l in text.split('\n') {
        bounds.push(s..s + l.len());
        s += l.len() + 1;
    }
    let mut code: Vec<Option<(usize, bool)>> = vec![None; bounds.len()]; // (n° du bloc, ligne de fence)
    let mut blocks: Vec<Range<usize>> = vec![];
    let mut open: Option<(char, usize, usize)> = None;
    for (i, r) in bounds.iter().enumerate() {
        let lt = &text[r.clone()];
        match (open, fence(lt)) {
            (None, Some((ch, n))) => {
                open = Some((ch, n, i));
                blocks.push(r.start..text.len());
                code[i] = Some((blocks.len() - 1, true));
            }
            (Some((ch, n, _)), Some((c2, n2))) if c2 == ch && n2 >= n && lt.trim().chars().all(|c| c == ch) => {
                let bi = blocks.len() - 1;
                blocks[bi].end = r.end;
                code[i] = Some((bi, true));
                open = None;
            }
            (Some(_), _) => code[i] = Some((blocks.len() - 1, false)),
            _ => {}
        }
    }

    // spans par ligne (un span peut couvrir plusieurs lignes d'un paragraphe)
    let mut per_line: Vec<Vec<usize>> = vec![vec![]; bounds.len()];
    let line_of = |b: usize| bounds.partition_point(|r| r.start <= b).saturating_sub(1);
    for (k, sp) in spans.iter().enumerate() {
        for l in line_of(sp.range.start)..=line_of(sp.range.end.saturating_sub(1).max(sp.range.start)) {
            per_line[l].push(k);
        }
    }

    let nums = list_numbers(text);
    let mut lines = Vec::with_capacity(bounds.len());
    let mut y = 0.0;
    for (i, r) in bounds.iter().enumerate() {
        let lt = &text[r.clone()];
        let on_line = touches(r.start, r.end);
        let (cls, kind, revealed) = match code[i] {
            Some((bi, f)) => {
                let b = &blocks[bi];
                (LineCls::default(), Kind::Code { fence: f }, touches(b.start, b.end))
            }
            None => {
                let c = classify(lt);
                let k = if c.rule {
                    Kind::Rule
                } else if let Some((h, _)) = c.heading {
                    Kind::Heading(h)
                } else {
                    Kind::Text
                };
                (c, k, on_line)
            }
        };
        let content = r.start + cls.content;

        // style par octet du contenu
        let n = r.end - content;
        let mut st = vec![0u8; n];
        let mut set = |a: usize, b: usize, f: u8| {
            let (a, b) = (a.max(content), b.min(r.end));
            for x in a..b.max(a) {
                st[x - content] |= f;
            }
        };
        let base_dim = |k: &Kind| matches!(k, Kind::Code { fence: true });
        match &kind {
            Kind::Code { fence: true } => set(content, r.end, if revealed { DIM } else { HIDE }),
            Kind::Rule => set(content, r.end, if revealed { DIM } else { HIDE }),
            Kind::Heading(_) => {
                let (_, me) = cls.heading.unwrap();
                set(content, r.start + me, if revealed { DIM } else { HIDE });
            }
            _ => {}
        }
        if !matches!(kind, Kind::Code { .. }) {
            for &k in &per_line[i] {
                let sp = &spans[k];
                set(sp.range.start, sp.range.end, sp.style);
                let rev = touches(sp.range.start, sp.range.end);
                for m in &sp.marks {
                    set(m.start, m.end, if rev { DIM } else { HIDE });
                }
            }
        }

        // format de base
        let (size, color, mono) = match &kind {
            Kind::Heading(h) => (th.heading_size(*h as usize), th.strong, false),
            Kind::Code { .. } => (th.mono.size, th.text, true),
            _ => (th.base, th.text, false),
        };
        let task_done = cls.list.as_ref().and_then(|l| l.task).is_some_and(|t| t.1);
        let fmt = |f: u8| {
            let code = mono || f & CODE != 0;
            let font = if code { FontId::monospace(if mono { size } else { size * 0.92 }) } else { FontId::proportional(size) };
            let mut c = if f & DIM != 0 || base_dim(&kind) || task_done {
                th.weak
            } else if f & LINK != 0 {
                th.link
            } else if f & BOLD != 0 {
                th.strong
            } else {
                color
            };
            if f & HIDE != 0 {
                c = Color32::TRANSPARENT;
            }
            TextFormat {
                font_id: font,
                color: c,
                italics: f & ITAL != 0,
                background: if f & CODE != 0 && !mono { th.code_bg } else { Color32::TRANSPARENT },
                strikethrough: if f & STRIKE != 0 || task_done { Stroke::new(1.0, th.weak) } else { Stroke::NONE },
                underline: if f & LINK != 0 { Stroke::new(1.0, th.link.gamma_multiply(0.5)) } else { Stroke::NONE },
                ..Default::default()
            }
        };

        // indentation (gouttière)
        let mut x = cls.quote as f32 * QUOTE_W;
        if let Some(l) = &cls.list {
            x += l.indent as f32 * th.base * 0.45 + LIST_W;
        }
        let x = if matches!(kind, Kind::Code { .. }) { 8.0 } else { x };

        let mut job = LayoutJob::default();
        job.wrap.max_width = (p.width - x - 4.0).max(40.0);
        let mut segs = vec![];
        let mut dc = 0usize;
        let mut a = 0;
        while a < n {
            let f = st[a];
            let mut b = a + 1;
            while b < n && st[b] == f {
                b += 1;
            }
            let src = content + a..content + b;
            if f & HIDE != 0 {
                segs.push(Seg { src, disp: dc..dc, shown: false });
            } else {
                let s = &text[src.clone()];
                let k = s.chars().count();
                job.append(s, 0.0, fmt(f));
                segs.push(Seg { src, disp: dc..dc + k, shown: true });
                dc += k;
            }
            a = b;
        }
        let row_h = ui.fonts_mut(|f| f.row_height(&fmt(0).font_id));
        let collapsed = matches!(kind, Kind::Code { fence: true } | Kind::Rule) && !revealed;
        job.first_row_min_height = if collapsed && matches!(kind, Kind::Code { .. }) { 6.0 } else { row_h };
        if job.text.is_empty() {
            // section vide pour que le galley ait la hauteur de la police
            job.append("", 0.0, fmt(0));
        }
        let galley = ui.painter().layout_job(job);
        let pad_top = match kind {
            Kind::Heading(h) => th.base * if h <= 2 { 0.9 } else { 0.5 },
            _ => 0.0,
        };
        let pad_bottom = match kind {
            Kind::Heading(h) if h <= 2 => th.base * 0.3,
            _ => 0.0,
        };
        let h = pad_top + galley.size().y + pad_bottom;
        lines.push(Line { start: r.start, end: r.end, content, cls, num: nums.get(i).copied().flatten(), kind, revealed, galley, segs, x, y, pad_top, h });
        y += h;
    }
    Layout { lines, height: y }
}

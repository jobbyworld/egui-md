//! Éditeur WYSIWYG façon Typora / Obsidian (prototype, phase 0 de `docs/PLAN-WYSIWYG.md`).
//!
//! Un seul texte Markdown, une seule sélection (en octets) qui traverse librement les lignes ;
//! la syntaxe est retirée du rendu sauf là où la sélection la touche ; préfixes de liste, de tâche
//! et de citation dessinés dans la gouttière (puce, numéro, case, barre).

mod layout;
pub mod model;

use egui::text::CCursor;
use egui::{
    Align2, Color32, CursorIcon, Event, EventFilter, FontId, Id, ImeEvent, Key, Modifiers, Pos2, Rect,
    Sense, Stroke, Ui, pos2, vec2,
};

use layout::{Kind, Layout, Params, QUOTE_W};
use model::{Doc, EditKind, Marker, Sel, next_char, prev_char, word_at, word_left, word_right};

use crate::theme::Theme;

pub struct LiveOutput {
    pub changed: bool,
    pub response: egui::Response,
}

pub struct LiveEditor {
    pub doc: Doc,
    id_salt: Id,
    /// abscisse visée par ↑/↓ (relative au widget)
    desired_x: Option<f32>,
    /// plage source du texte de préédition IME en cours
    preedit: Option<std::ops::Range<usize>>,
    /// glisser commencé dans le widget (sélection à la souris)
    dragging: bool,
}

impl LiveEditor {
    pub fn new(markdown: &str) -> Self {
        LiveEditor {
            doc: Doc::new(markdown),
            id_salt: Id::new("egui_md_live"),
            desired_x: None,
            preedit: None,
            dragging: false,
        }
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Id::new(salt);
        self
    }

    pub fn text(&self) -> &str {
        &self.doc.text
    }

    fn layout(&self, ui: &Ui, th: &Theme, width: f32, focused: bool) -> Layout {
        layout::build(ui, &Params { text: &self.doc.text, sel: self.doc.sel, focused, width, th })
    }

    pub fn show(&mut self, ui: &mut Ui) -> LiveOutput {
        let th = Theme::from_ui(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let width = ui.available_width();
        let focused = ui.memory(|m| m.has_focus(id));
        let mut lay = self.layout(ui, &th, width, focused);

        let (rect, _) = ui.allocate_exact_size(vec2(width, lay.height.max(th.base * 2.0)), Sense::hover());
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let origin = rect.min.to_vec2();
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }

        let before = (self.doc.text.len(), self.doc.sel);
        let mut changed = false;
        let mut moved = false; // caret déplacé au clavier → défilement

        // ---------------- souris
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let shift = ui.input(|i| i.modifiers.shift);
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        if pressed && resp.hovered() && !ui.memory(|m| m.has_focus(id)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if let Some(p) = pointer {
            let local = p - origin;
            if pressed && resp.hovered() {
                if let Some(at) = self.task_hit(&lay, local, &th) {
                    self.toggle_task(at, ui.input(|i| i.time));
                    changed = true;
                } else {
                    let b = lay.src_at(local.to_vec2());
                    self.doc.sel = if shift { Sel { anchor: self.doc.sel.anchor, head: b } } else { Sel::caret(b) };
                    self.doc.break_group();
                    self.dragging = true;
                    self.desired_x = None;
                }
            }
            if self.dragging && ui.input(|i| i.pointer.primary_down()) {
                let b = lay.src_at(local.to_vec2());
                self.doc.sel.head = b;
                if !rect.contains(p) {
                    // défilement automatique pendant le glisser
                    ui.scroll_to_rect(Rect::from_center_size(p, vec2(1.0, 1.0)), None);
                }
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        if resp.double_clicked() {
            let r = word_at(&self.doc.text, self.doc.sel.head);
            self.doc.sel = Sel { anchor: r.start, head: r.end };
        }
        if resp.triple_clicked() {
            let h = self.doc.sel.head;
            let (a, b) = (self.doc.line_start(h), self.doc.line_end(h));
            self.doc.sel = Sel { anchor: a, head: (b + 1).min(self.doc.text.len()) };
        }

        // ---------------- clavier / IME / presse-papiers
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false },
                )
            });
            let events = ui.input(|i| i.events.clone());
            let now = ui.input(|i| i.time);
            let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
            for ev in events {
                match ev {
                    Event::Text(t) if self.preedit.is_none() => {
                        self.doc.insert(&t, EditKind::Typing, now);
                        changed = true;
                    }
                    Event::Copy => {
                        if !self.doc.sel.is_empty() {
                            ui.ctx().copy_text(self.doc.selected().to_string());
                        }
                    }
                    Event::Cut => {
                        if !self.doc.sel.is_empty() {
                            ui.ctx().copy_text(self.doc.selected().to_string());
                            self.doc.insert("", EditKind::Other, now);
                            changed = true;
                        }
                    }
                    Event::Paste(s) => {
                        self.doc.insert(&s.replace("\r\n", "\n"), EditKind::Other, now);
                        changed = true;
                    }
                    Event::Ime(ime) => {
                        changed |= self.ime(ime, now);
                    }
                    Event::Key { key, pressed: true, modifiers, .. } => {
                        let (c, m) = self.key(&lay, key, modifiers, mac, now);
                        changed |= c;
                        moved |= m;
                    }
                    _ => {}
                }
            }
        }

        if changed || (self.doc.text.len(), self.doc.sel) != before {
            lay = self.layout(ui, &th, width, focused);
            // le caret ne reste jamais dans un préfixe dessiné dans la gouttière
            let s = self.doc.sel;
            let fixed = Sel { anchor: if s.is_empty() { clamp_gutter(&lay, s.head) } else { s.anchor }, head: clamp_gutter(&lay, s.head) };
            if fixed != s {
                self.doc.sel = fixed;
                lay = self.layout(ui, &th, width, focused);
            }
            ui.ctx().request_repaint();
        }

        // ---------------- rendu
        let painter = ui.painter_at(rect.expand(2.0));
        let clip = ui.clip_rect();
        let sel = self.doc.sel;
        let first = lay.line_at_y(clip.min.y - origin.y);
        let last = lay.line_at_y(clip.max.y - origin.y);
        for l in &lay.lines[first..=last] {
            let o = origin + l.origin();
            let top = origin.y + l.y;
            let row0 = l.galley.rows.first().map_or(l.galley.size().y * 0.5, |r| r.rect().center().y);
            // fond des blocs de code
            if matches!(l.kind, Kind::Code { .. }) {
                painter.rect_filled(Rect::from_min_size(pos2(rect.min.x, top), vec2(width, l.h)), 0.0, th.code_bg);
            }
            // barres de citation
            for q in 0..l.cls.quote {
                let x = rect.min.x + q as f32 * QUOTE_W + 4.0;
                painter.line_segment([pos2(x, top), pos2(x, top + l.h)], Stroke::new(3.0, th.weak.gamma_multiply(0.6)));
            }
            // règle
            if l.kind == Kind::Rule && !l.revealed {
                let y = top + l.h * 0.5;
                painter.line_segment([pos2(o.x, y), pos2(rect.max.x, y)], Stroke::new(1.0, th.weak));
            }
            // gouttière de liste
            if let Some(li) = &l.cls.list {
                let cy = o.y + row0;
                let cx = o.x - 12.0;
                match (&li.task, &li.marker) {
                    (Some((_, done)), _) => paint_checkbox(&painter, pos2(cx, cy), *done, &th),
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
            // sélection
            if focused && !sel.is_empty() && sel.min() <= l.end && sel.max() >= l.start && sel.max() > l.start.min(sel.max()) {
                let a = sel.min().max(l.start);
                let b = sel.max().min(l.end);
                paint_range(&painter, l, a, b, sel.max() > l.end, o.to_pos2(), th.sel_fill);
            }
            painter.galley(Pos2::new(o.x, o.y), l.galley.clone(), th.text);
            // préédition IME soulignée
            if let Some(pr) = &self.preedit
                && pr.start >= l.start
                && pr.end <= l.end
            {
                let ga = l.galley.pos_from_cursor(CCursor::new(l.disp_of(pr.start)));
                let gb = l.galley.pos_from_cursor(CCursor::new(l.disp_of(pr.end)));
                let y = o.y + ga.max.y;
                painter.line_segment([pos2(o.x + ga.min.x, y), pos2(o.x + gb.min.x, y)], Stroke::new(1.5, th.text));
            }
        }

        // caret + IME
        if focused {
            let cr = lay.caret_rect(sel.head).translate(origin);
            let cr = Rect::from_min_max(pos2(cr.min.x, cr.min.y), pos2(cr.min.x + 1.5, cr.max.y));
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

        LiveOutput { changed, response: resp }
    }

    fn task_hit(&self, lay: &Layout, local: Pos2, th: &Theme) -> Option<usize> {
        let l = &lay.lines[lay.line_at_y(local.y)];
        let li = l.cls.list.as_ref()?;
        let (at, _) = li.task?;
        let o = l.origin();
        let row0 = l.galley.rows.first().map_or(th.base * 0.5, |r| r.rect().center().y);
        let c = pos2(o.x - 12.0, o.y + row0);
        Rect::from_center_size(c, vec2(18.0, 18.0)).contains(local).then_some(l.start + at)
    }

    fn toggle_task(&mut self, at: usize, now: f64) {
        let sel = self.doc.sel;
        let done = self.doc.text.as_bytes().get(at + 1).is_some_and(|&b| b != b' ');
        self.doc.edit(at + 1..at + 2, if done { " " } else { "x" }, EditKind::Other, now);
        self.doc.sel = sel;
    }

    fn ime(&mut self, ime: ImeEvent, now: f64) -> bool {
        match ime {
            ImeEvent::Preedit { text, .. } => {
                if text.is_empty() && self.preedit.is_none() {
                    return false;
                }
                let r = self.preedit.take().unwrap_or(self.doc.sel.range());
                let start = r.start;
                self.doc.edit(r, &text, EditKind::Typing, now);
                if !text.is_empty() {
                    self.preedit = Some(start..start + text.len());
                }
                true
            }
            ImeEvent::Commit(text) => {
                if text.is_empty() && self.preedit.is_none() {
                    return false;
                }
                let r = self.preedit.take().unwrap_or(self.doc.sel.range());
                self.doc.edit(r, &text, EditKind::Typing, now);
                true
            }
            _ => false,
        }
    }

    /// Retourne (texte modifié, caret déplacé).
    fn key(&mut self, lay: &Layout, key: Key, m: Modifiers, mac: bool, now: f64) -> (bool, bool) {
        let word = if mac { m.alt } else { m.ctrl };
        let line_mod = mac && m.mac_cmd;
        let t = &self.doc.text;
        let sel = self.doc.sel;
        let head = sel.head;
        let set = |d: &mut Doc, p: usize, extend: bool| {
            d.sel = if extend { Sel { anchor: d.sel.anchor, head: p } } else { Sel::caret(p) };
            d.break_group();
        };
        match key {
            Key::ArrowLeft | Key::ArrowRight => {
                let left = key == Key::ArrowLeft;
                let p = if !sel.is_empty() && !m.shift && !word && !line_mod {
                    if left { sel.min() } else { sel.max() }
                } else if line_mod {
                    self.row_edge(lay, head, left)
                } else if word {
                    if left { word_left(t, head) } else { word_right(t, head) }
                } else {
                    let p = if left { prev_char(t, head) } else { next_char(t, head) };
                    skip_gutter(lay, p, left)
                };
                set(&mut self.doc, p, m.shift);
                self.desired_x = None;
                (false, true)
            }
            Key::ArrowUp | Key::ArrowDown => {
                let up = key == Key::ArrowUp;
                let p = if m.command && !mac || line_mod {
                    if up { 0 } else { t.len() }
                } else {
                    self.vertical(lay, head, up)
                };
                let keep = self.desired_x;
                set(&mut self.doc, p, m.shift);
                self.desired_x = keep;
                (false, true)
            }
            Key::Home | Key::End => {
                let p = if m.command { if key == Key::Home { 0 } else { t.len() } } else { self.row_edge(lay, head, key == Key::Home) };
                set(&mut self.doc, p, m.shift);
                (false, true)
            }
            Key::A if m.command => {
                self.doc.sel = Sel { anchor: 0, head: t.len() };
                (false, false)
            }
            Key::Z if m.command => {
                let c = if m.shift { self.doc.redo() } else { self.doc.undo() };
                (c, true)
            }
            Key::Y if m.command && !mac => (self.doc.redo(), true),
            Key::B if m.command => {
                self.doc.toggle_wrap("**", now);
                (true, false)
            }
            Key::I if m.command => {
                self.doc.toggle_wrap("*", now);
                (true, false)
            }
            Key::Backspace => (self.backspace(lay, word, line_mod, now), true),
            Key::Delete => {
                if sel.is_empty() {
                    let e = if word { word_right(t, head) } else { next_char(t, head) };
                    self.doc.edit(head..e, "", EditKind::Other, now);
                } else {
                    self.doc.insert("", EditKind::Other, now);
                }
                (true, true)
            }
            Key::Enter => {
                self.enter(lay, m.shift, now);
                (true, true)
            }
            Key::Tab => (self.indent(lay, m.shift, now), true),
            _ => (false, false),
        }
    }

    fn row_edge(&self, lay: &Layout, b: usize, start: bool) -> usize {
        let l = &lay.lines[lay.line_of(b)];
        let c = CCursor::new(l.disp_of(b));
        let e = if start { l.galley.cursor_begin_of_row(&c) } else { l.galley.cursor_end_of_row(&c) };
        l.src_of(e.index.0)
    }

    fn vertical(&mut self, lay: &Layout, b: usize, up: bool) -> usize {
        let li = lay.line_of(b);
        let l = &lay.lines[li];
        let cc = CCursor::new(l.disp_of(b));
        let x = *self.desired_x.get_or_insert_with(|| l.x + l.galley.pos_from_cursor(cc).min.x);
        let row = l.galley.layout_from_cursor(cc).row;
        let (target, first_row) = if up && row > 0 {
            (li, false)
        } else if !up && row + 1 < l.galley.rows.len() {
            (li, true)
        } else if up {
            if li == 0 {
                return 0;
            }
            (li - 1, false)
        } else {
            if li + 1 >= lay.lines.len() {
                return self.doc.text.len();
            }
            (li + 1, true)
        };
        let t = &lay.lines[target];
        let rows = &t.galley.rows;
        let r = if target == li {
            if up { row - 1 } else { row + 1 }
        } else if first_row {
            0
        } else {
            rows.len() - 1
        };
        let y = rows.get(r).map_or(0.0, |r| r.rect().center().y);
        let c = t.galley.cursor_from_pos(vec2(x - t.x, y));
        t.src_of(c.index.0)
    }

    fn backspace(&mut self, lay: &Layout, word: bool, line: bool, now: f64) -> bool {
        let sel = self.doc.sel;
        if !sel.is_empty() {
            self.doc.insert("", EditKind::Other, now);
            return true;
        }
        let h = sel.head;
        let l = &lay.lines[lay.line_of(h)];
        // en début de contenu d'une ligne à préfixe : retirer le préfixe (liste puis citation)
        if h == l.content && l.content > l.start && !matches!(l.kind, Kind::Code { .. }) {
            let from = match &l.cls.list {
                Some(li) => l.start + li.start,
                None => l.start + l.cls.quote_end - quote_last_len(&self.doc.text[l.start..l.content]),
            };
            self.doc.edit(from..l.content, "", EditKind::Other, now);
            return true;
        }
        if h == 0 {
            return false;
        }
        let t = &self.doc.text;
        let a = if line {
            self.row_edge(lay, h, true).min(prev_char(t, h))
        } else if word {
            word_left(t, h)
        } else {
            prev_char(t, h)
        };
        // retour arrière au début d'une ligne : on rejoint la fin du contenu de la précédente
        self.doc.edit(a..h, "", EditKind::Other, now);
        true
    }

    fn enter(&mut self, lay: &Layout, plain: bool, now: f64) {
        let h = self.doc.sel.min();
        let l = &lay.lines[lay.line_of(h)];
        if plain || matches!(l.kind, Kind::Code { fence: false }) {
            let ind: String = if matches!(l.kind, Kind::Code { .. }) {
                self.doc.text[l.start..l.end].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
            } else {
                String::new()
            };
            self.doc.insert(&format!("\n{ind}"), EditKind::Other, now);
            return;
        }
        let empty = self.doc.text[l.content..l.end].trim().is_empty();
        if l.content > l.start && empty && h >= l.content {
            // item / citation vide : sortir de la liste (retirer le préfixe)
            self.doc.edit(l.start..l.end, "", EditKind::Other, now);
            return;
        }
        let line = &self.doc.text[l.start..l.end];
        let mut prefix = line[..l.cls.quote_end].to_string();
        if let Some(li) = &l.cls.list {
            let lead: String = line[l.cls.quote_end..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            prefix.push_str(&lead);
            match li.marker {
                Marker::Bullet(c) => prefix.push_str(&format!("{c} ")),
                Marker::Ordered(n, d) => prefix.push_str(&format!("{}{d} ", l.num.unwrap_or(n) + 1)),
            }
            if li.task.is_some() {
                prefix.push_str("[ ] ");
            }
        }
        if h < l.content {
            self.doc.sel = Sel::caret(l.content);
        }
        self.doc.insert(&format!("\n{prefix}"), EditKind::Other, now);
    }

    fn indent(&mut self, lay: &Layout, out: bool, now: f64) -> bool {
        let h = self.doc.sel.head;
        let li = lay.line_of(h);
        let l = &lay.lines[li];
        let Some(lp) = &l.cls.list else {
            if !out {
                self.doc.insert("\t", EditKind::Other, now);
                return true;
            }
            return false;
        };
        let at = l.start + l.cls.quote_end;
        let lead_len = self.doc.text[at..].chars().take_while(|c| *c == ' ' || *c == '\t').map(char::len_utf8).sum::<usize>();
        // colonne du contenu de l'item parent (ligne de liste précédente moins indentée)
        let parent = lay.lines[..li].iter().rev().filter_map(|p| p.cls.list.as_ref().map(|pl| (p, pl))).find(|(_, pl)| pl.indent <= lp.indent);
        let sel = self.doc.sel;
        if out {
            if lead_len == 0 {
                return false;
            }
            let target = lay.lines[..li]
                .iter()
                .rev()
                .filter_map(|p| p.cls.list.as_ref())
                .find(|pl| pl.indent < lp.indent)
                .map_or(0, |pl| pl.indent);
            let remove = lead_len - target.min(lead_len);
            self.doc.edit(at..at + remove, "", EditKind::Other, now);
            self.doc.sel = Sel { anchor: sel.anchor.saturating_sub(remove), head: sel.head.saturating_sub(remove) };
        } else {
            let Some((p, pl)) = parent else { return false };
            let marker_w = p.content - p.start - p.cls.quote_end - pl.indent - pl.task.map_or(0, |_| 4);
            let target = pl.indent + marker_w;
            if target <= lp.indent {
                return false;
            }
            let add = " ".repeat(target - lp.indent);
            self.doc.edit(at..at, &add, EditKind::Other, now);
            self.doc.sel = Sel { anchor: sel.anchor + add.len(), head: sel.head + add.len() };
        }
        true
    }
}

/// Longueur du dernier `> ` d'un préfixe de citation.
fn quote_last_len(prefix: &str) -> usize {
    let t = prefix.trim_end_matches(' ');
    let spaces = prefix.len() - t.len();
    if t.ends_with('>') { 1 + spaces.min(1) } else { prefix.len() }
}

/// Le caret ne s'arrête pas dans un préfixe de gouttière : il saute au contenu ou à la ligne précédente.
fn clamp_gutter(lay: &Layout, p: usize) -> usize {
    let l = &lay.lines[lay.line_of(p)];
    if l.content > l.start && p >= l.start && p < l.content && !matches!(l.kind, Kind::Code { .. }) { l.content } else { p }
}

fn skip_gutter(lay: &Layout, p: usize, left: bool) -> usize {
    let l = &lay.lines[lay.line_of(p)];
    if l.content > l.start && p >= l.start && p < l.content {
        if left && l.start > 0 { l.start - 1 } else { l.content }
    } else {
        p
    }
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

/// Surligne les octets `[a, b]` d'une ligne (rangée par rangée du galley).
fn paint_range(p: &egui::Painter, l: &layout::Line, a: usize, b: usize, past_end: bool, o: Pos2, fill: Color32) {
    let g = &l.galley;
    let (ca, cb) = (CCursor::new(l.disp_of(a)), CCursor::new(l.disp_of(b)));
    let (ra, rb) = (g.layout_from_cursor(ca).row, g.layout_from_cursor(cb).row);
    let (pa, pb) = (g.pos_from_cursor(ca), g.pos_from_cursor(cb));
    for row in ra..=rb {
        let rr = g.rows[row].rect();
        let x0 = if row == ra { pa.min.x } else { rr.min.x };
        let mut x1 = if row == rb { pb.min.x } else { rr.max.x };
        if row == rb && past_end {
            x1 += 6.0;
        }
        if x1 > x0 {
            p.rect_filled(Rect::from_min_max(pos2(x0, rr.min.y), pos2(x1, rr.max.y)).translate(o.to_vec2()), 0.0, fill);
        }
    }
}

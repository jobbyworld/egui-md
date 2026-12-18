//! Édition d'une table cellule par cellule (comme Obsidian / Typora) : un champ par cellule ;
//! Tab / Maj+Tab : cellule suivante / précédente (Tab sur la dernière ajoute une ligne) ;
//! Entrée : même colonne, ligne suivante (ajoutée au besoin) ; ↑ / ↓ : ligne ; Échap : sortir.
//! Menu contextuel : insérer / supprimer lignes et colonnes, alignement. Chaque modification
//! réécrit la table (forme normalisée) en une transaction ; les frappes rapprochées forment un pas
//! d'annulation.

use egui::{Id, Key, Modifiers, RichText, Stroke, TextEdit, Ui, vec2};

use super::widgets::rich_job;
use crate::table::{self, Align, Table};
use crate::theme::Theme;

/// Table en cours d'édition.
#[derive(Clone, Debug)]
pub struct TableEdit {
    /// octet de début de la table dans le document
    pub start: usize,
    /// cellule active (ligne 0 = en-tête)
    pub cell: (usize, usize),
    /// donner le focus à la cellule active à la prochaine frame
    pub focus: bool,
}

pub enum Outcome {
    None,
    /// nouvelle source de la table
    Changed(String),
    /// lien suivi par un clic sur une cellule non active (url, wikilink ?)
    Link(String, bool),
    /// sortir de l'édition (après la table si vrai, avant sinon)
    Exit(bool),
}

fn cell_id(base: Id, r: usize, c: usize) -> Id {
    base.with(("cell", r, c))
}

fn cell(t: &Table, r: usize, c: usize) -> &str {
    if r == 0 { &t.header[c] } else { &t.rows[r - 1][c] }
}

/// Cellule sous un point relatif à la table (même géométrie que le rendu `widgets::table`).
pub fn hit(src: &str, th: &Theme, width: f32, ui: &Ui, p: egui::Vec2) -> Option<(usize, usize)> {
    let t = table::parse(src)?;
    let widths = super::widgets::col_widths(&t, th, width);
    let mut x = 0.0;
    let c = widths.iter().position(|w| {
        x += w;
        p.x < x
    })?;
    let mut y = 0.0;
    for r in 0..=t.rows.len() {
        let h = super::widgets::row_height(ui, &t, r, &widths, th);
        y += h;
        if p.y < y {
            return Some((r, c));
        }
    }
    None
}

/// Lien sous un point relatif à la table.
pub fn link_at(src: &str, th: &Theme, width: f32, ui: &Ui, p: egui::Vec2) -> Option<(String, bool)> {
    super::widgets::link_at(ui, src, th, width, p)
}

pub fn show(ui: &mut Ui, th: &Theme, src: &str, te: &mut TableEdit, base: Id) -> Outcome {
    let Some(mut t) = table::parse(src) else { return Outcome::Exit(true) };
    let n = t.ncols();
    let nrows = t.rows.len() + 1;
    te.cell = (te.cell.0.min(nrows - 1), te.cell.1.min(n - 1));
    let focused = (0..nrows).flat_map(|r| (0..n).map(move |c| (r, c))).find(|&(r, c)| ui.memory(|m| m.has_focus(cell_id(base, r, c))));
    if let Some(fc) = focused {
        te.cell = fc;
    }
    let mut changed = false;
    let mut outcome = None;
    let mut link = None;

    // navigation clavier (avant les champs, qui consommeraient les touches)
    if focused.is_some() {
        let (r, c) = te.cell;
        let k = |m: Modifiers, key: Key| ui.input_mut(|i| i.consume_key(m, key));
        let target = if k(Modifiers::SHIFT, Key::Tab) {
            Some(if c > 0 { (r, c - 1) } else if r > 0 { (r - 1, n - 1) } else { (r, c) })
        } else if k(Modifiers::NONE, Key::Tab) {
            if c + 1 < n {
                Some((r, c + 1))
            } else {
                if r + 1 == nrows {
                    t.add_row(t.rows.len());
                    changed = true;
                }
                Some((r + 1, 0))
            }
        } else if k(Modifiers::NONE, Key::Enter) {
            if r + 1 == nrows {
                t.add_row(t.rows.len());
                changed = true;
            }
            Some((r + 1, c))
        } else if k(Modifiers::NONE, Key::ArrowDown) {
            if r + 1 < nrows { Some((r + 1, c)) } else { outcome = Some(Outcome::Exit(true)); None }
        } else if k(Modifiers::NONE, Key::ArrowUp) {
            if r > 0 { Some((r - 1, c)) } else { outcome = Some(Outcome::Exit(false)); None }
        } else if k(Modifiers::NONE, Key::Escape) {
            outcome = Some(Outcome::Exit(true));
            None
        } else {
            None
        };
        if let Some(tc) = target {
            te.cell = tc;
            te.focus = true;
        }
    }

    let widths = super::widgets::col_widths(&t, th, ui.available_width());
    let border = Stroke::new(1.0, th.weak.gamma_multiply(0.4));
    let pad = vec2(8.0, 4.0);
    let top = ui.cursor().min;
    let mut y = top.y;
    let nrows = t.rows.len() + 1;
    for r in 0..nrows {
        let h = super::widgets::row_height(ui, &t, r, &widths, th);
        let mut x = top.x;
        let row_rect = egui::Rect::from_min_size(egui::pos2(x, y), vec2(widths.iter().sum(), h));
        if r == 0 {
            ui.painter().rect_filled(row_rect, 0.0, th.code_bg);
        } else if r % 2 == 1 {
            ui.painter().rect_filled(row_rect, 0.0, th.code_bg.gamma_multiply(0.45));
        }
        for (c, w) in widths.iter().enumerate() {
            let rect = egui::Rect::from_min_size(egui::pos2(x, y), vec2(*w, h));
            let id = cell_id(base, r, c);
            let active = te.cell == (r, c);
            let mut s = cell(&t, r, c).to_string();
            let inner = rect.shrink2(pad);
            let resp = if active {
                // cellule active : champ de saisie (syntaxe visible)
                let font = th.text_font(th.base, crate::Weight::Regular, false).0;
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                let resp = child.add(TextEdit::singleline(&mut s).id(id).font(font).frame(egui::Frame::NONE).desired_width(inner.width()).margin(vec2(0.0, 0.0)).event_filter(egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
                crate::a11y::label(ui.ctx(), resp.id, &format!("Cellule ligne {} colonne {}", r + 1, c + 1));
                ui.painter().rect_stroke(rect.shrink(1.0), 2.0, Stroke::new(1.5, th.accent), egui::StrokeKind::Inside);
                if te.focus {
                    resp.request_focus();
                    te.focus = false;
                }
                resp
            } else {
                // autres cellules : rendu (syntaxe masquée) ; clic → cellule active
                let color = if r == 0 { th.strong } else { th.text };
                let g = ui.ctx().fonts_mut(|f| f.layout_job(rich_job(&s, th, th.base, color, inner.width())));
                let dx = match t.align.get(c).copied().unwrap_or_default() {
                    Align::Center => (inner.width() - g.size().x) / 2.0,
                    Align::Right => inner.width() - g.size().x,
                    _ => 0.0,
                }
                .max(0.0);
                ui.painter().galley(inner.min + vec2(dx, 0.0), g, th.text);
                let resp = ui.interact(rect, id.with("hit"), egui::Sense::click());
                let over = resp.hover_pos().and_then(|p| super::widgets::cell_link(ui, th, &s, inner.width(), t.align.get(c).copied().unwrap_or_default(), (p - inner.min).to_pos2()));
                if over.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if let Some((u, w)) = over {
                        link = Some((u, w));
                    } else {
                        te.cell = (r, c);
                        te.focus = true;
                    }
                }
                resp
            };
            if s != cell(&t, r, c) {
                *t.cell_mut(r, c) = s.replace('\n', " ");
                changed = true;
            }
            resp.context_menu(|ui| {
                let mut op = |ui: &mut Ui, label: &str, f: &mut dyn FnMut(&mut Table)| {
                    if ui.button(label).clicked() {
                        f(&mut t);
                        changed = true;
                        ui.close();
                    }
                };
                op(ui, "Insérer une ligne au-dessus", &mut |t| t.add_row(r.saturating_sub(1)));
                op(ui, "Insérer une ligne en dessous", &mut |t| t.add_row(r));
                if r > 0 {
                    op(ui, "Supprimer la ligne", &mut |t| t.remove_row(r));
                }
                ui.separator();
                op(ui, "Insérer une colonne à gauche", &mut |t| t.add_col(c));
                op(ui, "Insérer une colonne à droite", &mut |t| t.add_col(c + 1));
                op(ui, "Supprimer la colonne", &mut |t| t.remove_col(c));
                ui.separator();
                for (label, a) in [("Aligner à gauche", Align::Left), ("Centrer", Align::Center), ("Aligner à droite", Align::Right)] {
                    op(ui, label, &mut |t| t.align[c] = a);
                }
            });
            x += w;
        }
        ui.painter().hline(row_rect.x_range(), row_rect.max.y, border);
        y += h;
    }
    let outer = egui::Rect::from_min_max(top, egui::pos2(top.x + widths.iter().sum::<f32>(), y));
    ui.painter().rect_stroke(outer, 2.0, border, egui::StrokeKind::Inside);
    let mut x = top.x;
    for w in &widths[..widths.len() - 1] {
        x += w;
        ui.painter().vline(x, outer.y_range(), border);
    }
    ui.allocate_rect(outer, egui::Sense::hover());
    ui.label(RichText::new("Tab / Entrée : cellule suivante · clic droit : lignes, colonnes, alignement · Échap : sortir").small().weak());

    if let Some((u, w)) = link {
        return Outcome::Link(u, w);
    }
    if let Some(o) = outcome {
        if changed {
            return Outcome::Changed(t.compose());
        }
        return o;
    }
    if changed { Outcome::Changed(t.compose()) } else { Outcome::None }
}

//! Rendu récursif des blocs : aiguillage par type, callouts, citations, listes.

use crate::code::Highlighter;
use crate::text;
use crate::theme::Theme;
use crate::{Edit, State};
use crate::{media, props, table, widgets};
use egui::{Color32, FontId, Id, Margin, Pos2, Sense, Shape, Stroke, TextEdit, Ui, Vec2};
use md_core::{Block, BlockKind};
use std::rc::Rc;

pub struct Cx<'a> {
    pub st: &'a mut State,
    pub th: &'a Theme,
    pub hl: &'a Rc<Highlighter>,
    pub ed: &'a mut Option<Edit>,
}

/// Dessine `b` et ses sous-blocs. `path` = indices depuis la racine jusqu'à `b` (inclus).
/// `lead` : `b` est le 1er enfant d'un item de liste de tâche (`[ ] …`).
pub fn show_block(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &mut Vec<usize>, lead: bool) {
    match &b.kind {
        BlockKind::Text => widgets::show_text(ui, cx.st, cx.th, b, path, cx.ed, lead),
        BlockKind::Code { .. } => widgets::show_code(ui, cx.st, cx.th, &**cx.hl, b, path, cx.ed),
        BlockKind::Callout { ty } => show_callout(ui, cx, b, path, ty),
        BlockKind::Container if b.prefix == "> " => show_quote(ui, cx, b, path),
        BlockKind::Container => show_children(ui, cx, b, path),
        BlockKind::ListItem => show_item(ui, cx, b, path),
        BlockKind::Table => table::show_table(ui, cx.st, cx.th, b, path, cx.ed),
        BlockKind::Image => media::show_image(ui, cx.st, cx.th, b, path, cx.ed),
        BlockKind::Mermaid => media::show_mermaid(ui, cx, b, path),
        BlockKind::Include => media::show_include(ui, cx, b, path),
        BlockKind::Toc => show_toc(ui, cx, b, path),
        BlockKind::Frontmatter if cx.st.export => {}
        BlockKind::Frontmatter => props::show_frontmatter(ui, cx, b, path),
        _ => widgets::show_raw(ui, cx.st, cx.th, b, path, cx.ed, ""),
    }
}

/// Bloc `[TOC]` : table des matières cliquable (numérotée) + la source `[TOC]` éditable dessous.
fn show_toc(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &[usize]) {
    let th = cx.th;
    let min = cx.st.outline.iter().map(|(_, l, _)| *l).min().unwrap_or(1);
    let mut counters = [0u32; 6];
    let mut jump = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .corner_radius(6.0)
        .fill(th.code_bg)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if cx.st.outline.is_empty() {
                ui.label(egui::RichText::new("(aucun titre)").color(th.weak));
            }
            for (idx, level, text) in &cx.st.outline {
                let d = (level.saturating_sub(min) as usize).min(5);
                counters[d] += 1;
                counters[d + 1..].iter_mut().for_each(|c| *c = 0);
                let num = counters[..=d]
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(".");
                ui.horizontal(|ui| {
                    ui.add_space(16.0 * d as f32);
                    ui.label(egui::RichText::new(num).color(th.weak).small());
                    if ui.link(text).clicked() {
                        jump = Some(*idx);
                    }
                });
            }
        });
    if jump.is_some() {
        cx.st.scroll_to = jump;
    }
    widgets::show_raw(ui, cx.st, cx.th, b, path, cx.ed, "toc");
}

fn show_children(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &mut Vec<usize>) {
    let task_item = b.kind == BlockKind::ListItem;
    for (i, c) in b.children.iter().enumerate() {
        path.push(i);
        let lead = task_item
            && i == 0
            && c.kind == BlockKind::Text
            && text::lead_task_of(&c.source).is_some();
        show_block(ui, cx, c, path, lead);
        path.pop();
        ui.add_space(4.0);
    }
}

// ---------------------------------------------------------------- citation

fn show_quote(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &mut Vec<usize>) {
    let r = egui::Frame::new()
        .inner_margin(Margin {
            left: 14,
            right: 0,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            show_children(ui, cx, b, path);
        });
    let rc = r.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rc.left() + 3.0, rc.top()),
            Pos2::new(rc.left() + 3.0, rc.bottom()),
        ],
        Stroke::new(3.0, cx.th.accent.gamma_multiply(1.4)),
    );
}

// ---------------------------------------------------------------- item de liste

fn show_item(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &mut Vec<usize>) {
    let task = b
        .children
        .first()
        .is_some_and(|c| c.kind == BlockKind::Text && text::lead_task_of(&c.source).is_some());
    let marker = b.prefix.trim();
    let shown = if matches!(marker, "-" | "*" | "+") {
        "•"
    } else {
        marker
    };
    ui.horizontal_top(|ui| {
        if !task {
            ui.label(egui::RichText::new(shown).color(cx.th.weak));
        }
        ui.vertical(|ui| show_children(ui, cx, b, path));
    });
}

// ---------------------------------------------------------------- callout

/// (couleur, titre par défaut) d'un type de callout Obsidian (alias inclus).
pub fn callout_style(ty: &str) -> (Color32, &'static str) {
    let c = Color32::from_rgb;
    match ty.to_lowercase().as_str() {
        "note" => (c(68, 138, 255), "Note"),
        "abstract" | "summary" | "tldr" => (c(0, 176, 255), "Résumé"),
        "info" => (c(0, 184, 212), "Info"),
        "todo" => (c(0, 184, 212), "À faire"),
        "tip" | "hint" | "important" => (c(0, 191, 165), "Astuce"),
        "success" | "check" | "done" => (c(0, 200, 83), "Succès"),
        "question" | "help" | "faq" => (c(100, 221, 23), "Question"),
        "warning" | "caution" | "attention" => (c(255, 145, 0), "Attention"),
        "failure" | "fail" | "missing" => (c(255, 82, 82), "Échec"),
        "danger" | "error" => (c(255, 23, 68), "Danger"),
        "bug" => (c(245, 0, 87), "Bug"),
        "example" => (c(124, 77, 255), "Exemple"),
        "quote" | "cite" => (c(158, 158, 158), "Citation"),
        _ => (c(68, 138, 255), "Note"),
    }
}

/// `> [!type]- Titre` → (type tel qu'écrit, marqueur de repli `+`/`-`/' ', titre)
pub fn parse_header(header: &str) -> (String, char, String) {
    let h = header.trim_end_matches(['\n', '\r']);
    let Some(i) = h.find("[!") else {
        return (String::new(), ' ', String::new());
    };
    let rest = &h[i + 2..];
    let Some(close) = rest.find(']') else {
        return (rest.to_string(), ' ', String::new());
    };
    let raw = rest[..close].to_string();
    let after = &rest[close + 1..];
    let fold = after
        .chars()
        .next()
        .filter(|c| *c == '+' || *c == '-')
        .unwrap_or(' ');
    let title = after.trim_start_matches(['+', '-']).trim().to_string();
    (raw, fold, title)
}

pub fn compose_header(raw: &str, fold: char, title: &str, newline: bool) -> String {
    let f = if fold == ' ' {
        String::new()
    } else {
        fold.to_string()
    };
    let t = if title.is_empty() {
        String::new()
    } else {
        format!(" {title}")
    };
    format!("> [!{raw}]{f}{t}{}", if newline { "\n" } else { "" })
}

fn triangle(ui: &Ui, rect: egui::Rect, open: bool, color: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.32;
    let pts = if open {
        vec![
            c + Vec2::new(-r, -r * 0.6),
            c + Vec2::new(r, -r * 0.6),
            c + Vec2::new(0.0, r * 0.8),
        ]
    } else {
        vec![
            c + Vec2::new(-r * 0.6, -r),
            c + Vec2::new(-r * 0.6, r),
            c + Vec2::new(r * 0.8, 0.0),
        ]
    };
    ui.painter()
        .add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn show_callout(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &mut Vec<usize>, ty: &str) {
    let (color, label) = callout_style(ty);
    let (raw, fold, title) = parse_header(&b.header);
    let folded = !cx.st.export && *cx.st.folded.entry(b.id).or_insert(fold == '-');
    let r = egui::Frame::new()
        .fill(color.gamma_multiply(0.13))
        .corner_radius(6.0)
        .inner_margin(Margin {
            left: 14,
            right: 10,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                triangle(ui, rect, !folded, color);
                if resp.clicked() {
                    cx.st.folded.insert(b.id, !folded);
                }
                let mut t = title.clone();
                let id = Id::new(("mdtitle", b.id));
                let tr = TextEdit::singleline(&mut t)
                    .id(id)
                    .hint_text(label)
                    .font(FontId::proportional(cx.th.base * 1.05))
                    .text_color(color)
                    .interactive(!cx.st.read_only)
                    .frame(egui::Frame::NONE)
                    .desired_width(ui.available_width())
                    .show(ui);
                crate::a11y::label(ui.ctx(), tr.response.id, "Titre du callout");
                if t != title {
                    let header = compose_header(&raw, fold, &t, b.header.ends_with('\n'));
                    *cx.ed = Some(Edit::Header {
                        path: path.clone(),
                        header,
                    });
                }
            });
            if !folded && !b.children.is_empty() {
                ui.add_space(4.0);
                show_children(ui, cx, b, path);
            }
        });
    let rc = r.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(rc.min, Pos2::new(rc.left() + 4.0, rc.bottom())),
        2.0,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_parse_compose() {
        let (raw, fold, title) = parse_header("> [!Warning]- Un titre\n");
        assert_eq!(
            (raw.as_str(), fold, title.as_str()),
            ("Warning", '-', "Un titre")
        );
        assert_eq!(
            compose_header(&raw, fold, "Autre", true),
            "> [!Warning]- Autre\n"
        );
        assert_eq!(compose_header("note", ' ', "", true), "> [!note]\n");
        let (r, f, t) = parse_header("> [!tip]");
        assert_eq!((r.as_str(), f, t.as_str()), ("tip", ' ', ""));
    }
}

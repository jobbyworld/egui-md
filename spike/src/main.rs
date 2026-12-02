//! Spike egui-md : valide 3 points durs du bloc `Text`
//!  1. marqueurs Markdown « masqués » (police ~0) hors ligne du curseur, sans casser le curseur
//!  2. case à cocher peinte + cliquable (toggle `[ ]` <-> `[x]` dans le source)
//!  3. détection 1re / dernière ligne visuelle -> navigation ↑/↓ entre blocs
use eframe::egui::{
    self, text::{CCursor, CCursorRange, LayoutJob}, text_edit::TextEditState, Color32, FontId, Id,
    Key, Modifiers, Pos2, Rect, Stroke, TextFormat, Vec2,
};
use std::sync::Arc;

const TINY: f32 = 0.5;

struct Block {
    text: String,
    id: Id,
    galley: Option<Arc<egui::Galley>>,
    caret_line: Option<usize>,
}

struct App {
    blocks: Vec<Block>,
    focus: usize,
    log: String,
}

fn fmt(size: f32, color: Color32) -> TextFormat {
    TextFormat { font_id: FontId::proportional(size), color, ..Default::default() }
}

/// Texte inline : `**gras**` ; marqueurs masqués si la ligne n'est pas active.
fn push_inline(job: &mut LayoutJob, s: &str, size: f32, color: Color32, active: bool, strike: bool) {
    let dim = Color32::from_gray(110);
    let mut bold = false;
    for (i, part) in s.split("**").enumerate() {
        if i > 0 {
            let f = if active { fmt(size, dim) } else { fmt(TINY, Color32::TRANSPARENT) };
            job.append("**", 0.0, f);
            bold = !bold;
        }
        let mut f = fmt(size, if bold { Color32::WHITE } else { color });
        if bold {
            f.underline = Stroke::new(0.0, Color32::TRANSPARENT);
        }
        if strike {
            f.strikethrough = Stroke::new(1.0, color);
        }
        job.append(part, 0.0, f);
    }
}

fn layout(ui: &egui::Ui, text: &str, wrap: f32, caret_line: Option<usize>) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let base = 15.0;
    let txt = Color32::from_gray(210);
    let dim = Color32::from_gray(110);
    for (li, raw) in text.split_inclusive('\n').enumerate() {
        let active = Some(li) == caret_line;
        let (line, nl) = match raw.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (raw, ""),
        };
        let hashes = line.chars().take_while(|c| *c == '#').count();
        let indent = line.len() - line.trim_start().len();
        let rest = &line[indent..];
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            let size = 34.0 - hashes as f32 * 4.0;
            let f = if active { fmt(base, dim) } else { fmt(TINY, Color32::TRANSPARENT) };
            job.append(&line[..hashes + 1], 0.0, f);
            push_inline(&mut job, &line[hashes + 1..], size, Color32::WHITE, active, false);
        } else if let Some((checked, body)) = task(rest) {
            job.append(&line[..indent], 0.0, fmt(base, txt));
            let f = if active { fmt(base, dim) } else { fmt(TINY, Color32::TRANSPARENT) };
            job.append("- ", 0.0, f);
            // `[ ]` : largeur normale, invisible : la case est peinte par-dessus
            job.append(if checked { "[x]" } else { "[ ]" }, 0.0, fmt(base, Color32::TRANSPARENT));
            let c = if checked { dim } else { txt };
            push_inline(&mut job, body, base, c, active, checked);
        } else if rest.starts_with("- ") {
            job.append(&line[..indent], 0.0, fmt(base, txt));
            job.append("• ", 0.0, fmt(base, dim));
            push_inline(&mut job, &rest[2..], base, txt, active, false);
        } else {
            push_inline(&mut job, line, base, txt, active, false);
        }
        if !nl.is_empty() {
            job.append(nl, 0.0, fmt(base, txt));
        }
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// `- [ ] reste` / `- [x] reste` -> (coché, " reste")
fn task(rest: &str) -> Option<(bool, &str)> {
    let r = rest.strip_prefix("- ")?;
    if let Some(b) = r.strip_prefix("[ ]") {
        return Some((false, b));
    }
    r.strip_prefix("[x]").map(|b| (true, b))
}

/// (offset en caractères du `[`, coché, ligne) pour chaque tâche
fn scan_tasks(text: &str) -> Vec<(usize, bool)> {
    let mut out = vec![];
    let mut off = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches('\n');
        let indent = line.len() - line.trim_start().len();
        if let Some((checked, _)) = task(&line[indent..]) {
            out.push((off + line[..indent].chars().count() + 2, checked));
        }
        off += raw.chars().count();
    }
    out
}

fn toggle_task(text: &mut String, char_off: usize) {
    let start: usize = text.char_indices().nth(char_off + 1).map(|(b, _)| b).unwrap();
    let c = if &text[start..start + 1] == " " { "x" } else { " " };
    text.replace_range(start..start + 1, c);
}

fn line_of(text: &str, c: usize) -> usize {
    text.chars().take(c).filter(|ch| *ch == '\n').count()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // --- navigation inter-blocs (avant que TextEdit ne consomme les flèches) ---
        let n = self.blocks.len();
        let f = self.focus;
        if ctx.memory(|m| m.has_focus(self.blocks[f].id)) {
            if let (Some(g), Some(st)) =
                (self.blocks[f].galley.clone(), TextEditState::load(&ctx, self.blocks[f].id))
            {
                if let Some(r) = st.cursor.char_range() {
                    let row = g.layout_from_cursor(r.primary).row;
                    let last = g.rows.len().saturating_sub(1);
                    let (up, down) = (
                        row == 0 && f > 0,
                        row == last && f + 1 < n,
                    );
                    let mut go = None;
                    if up && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                        go = Some((f - 1, true));
                    } else if down && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                        go = Some((f + 1, false));
                    }
                    if let Some((t, to_end)) = go {
                        let id = self.blocks[t].id;
                        let len = self.blocks[t].text.chars().count();
                        let mut s = TextEditState::load(&ctx, id).unwrap_or_default();
                        let c = if to_end { len } else { 0 };
                        s.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(c))));
                        s.store(&ctx, id);
                        ctx.memory_mut(|m| m.request_focus(id));
                        self.log = format!("nav bloc {f} -> {t} (row {row}/{last})");
                        self.focus = t;
                    }
                }
            }
        }

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.label(format!("focus bloc {} | {}", self.focus, self.log));
            ui.separator();
            for (bi, b) in self.blocks.iter_mut().enumerate() {
                let id = b.id;
                let caret_line = b.caret_line;
                let width = ui.available_width();
                let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, w: f32| {
                    layout(ui, buf.as_str(), w, caret_line)
                };
                let out = egui::TextEdit::multiline(&mut b.text)
                    .id(id)
                    .desired_width(width)
                    .desired_rows(1)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui);
                b.galley = Some(out.galley.clone());
                if let Some(r) = out.cursor_range {
                    b.caret_line = Some(line_of(&b.text, r.primary.index.0));
                    self.focus = bi;
                }
                // cases à cocher
                let mut clicked = None;
                for (off, checked) in scan_tasks(&b.text) {
                    let r = out.galley.pos_from_cursor(CCursor::new(off));
                    let r2 = out.galley.pos_from_cursor(CCursor::new(off + 3));
                    let (x0, x1) = (r.min.x, r2.min.x);
                    let h = (r.height() - 4.0).min(x1 - x0).max(10.0);
                    let cy = r.center().y;
                    let bx = Rect::from_min_size(
                        Pos2::new(out.galley_pos.x + x0, out.galley_pos.y + cy - h / 2.0),
                        Vec2::splat(h),
                    );
                    let p = ui.painter();
                    p.rect_stroke(bx, 3.0, Stroke::new(1.5, Color32::from_gray(160)), egui::StrokeKind::Inside);
                    if checked {
                        p.rect_filled(bx.shrink(2.0), 2.0, Color32::from_rgb(70, 140, 255));
                    }
                    if out.response.clicked()
                        && ui.input(|i| i.pointer.interact_pos()).is_some_and(|pp| bx.expand(3.0).contains(pp))
                    {
                        clicked = Some(off);
                    }
                }
                if let Some(off) = clicked {
                    toggle_task(&mut b.text, off);
                    self.log = format!("toggle tâche @{off}");
                }
                ui.add_space(8.0);
            }
        });
    }
}

fn main() -> eframe::Result {
    let blocks = [
        "# Titre un\nUn paragraphe avec du **gras** et du texte.\n## Sous-titre\nEncore une ligne.",
        "- [ ] première tâche\n- [x] tâche **faite**\n- [ ] une troisième tâche assez longue pour tester le repli de ligne dans le bloc texte egui",
        "Dernier bloc.\nDeux lignes.",
    ]
    .iter()
    .enumerate()
    .map(|(i, t)| Block { text: t.to_string(), id: Id::new(("blk", i)), galley: None, caret_line: None })
    .collect();
    eframe::run_native(
        "egui-md spike",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::new(App { blocks, focus: 0, log: String::new() }))),
    )
}

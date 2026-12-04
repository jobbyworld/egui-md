//! Bloc `Table` : tableau GFM éditable cellule par cellule.

use crate::theme::Theme;
use crate::{Edit, State};
use egui::{FontId, Id, Key, Modifiers, TextEdit, Ui};
use md_core::Block;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Table {
    pub header: Vec<String>,
    pub align: Vec<Align>,
    pub rows: Vec<Vec<String>>,
    /// lignes vides (et fin de bloc) après le tableau
    pub tail: String,
    /// la dernière ligne du tableau se terminait par `\n`
    pub final_nl: bool,
}

fn split_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with('|') && !t.ends_with("\\|") {
        &t[..t.len() - 1]
    } else {
        t
    };
    let mut cells = vec![];
    let mut cur = String::new();
    let mut esc = false;
    for ch in t.chars() {
        if esc {
            if ch != '|' {
                cur.push('\\');
            }
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if esc {
        cur.push('\\');
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_align(cell: &str) -> Option<Align> {
    let c = cell.trim();
    let (l, r) = (c.starts_with(':'), c.ends_with(':'));
    let core = c.trim_matches(':');
    if core.is_empty() || !core.chars().all(|x| x == '-') {
        return None;
    }
    Some(match (l, r) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        _ => Align::None,
    })
}

pub fn parse(src: &str) -> Option<Table> {
    let mut lines = vec![];
    let mut consumed = 0;
    for l in src.split_inclusive('\n') {
        if l.trim().is_empty() {
            break;
        }
        lines.push(l);
        consumed += l.len();
    }
    if lines.len() < 2 {
        return None;
    }
    let header = split_row(lines[1 - 1]);
    let align: Vec<Align> = split_row(lines[1])
        .iter()
        .map(|c| parse_align(c))
        .collect::<Option<_>>()?;
    let n = header.len();
    if align.len() != n {
        return None;
    }
    let rows = lines[2..]
        .iter()
        .map(|l| {
            let mut r = split_row(l);
            r.resize(n, String::new());
            r
        })
        .collect();
    Some(Table {
        header,
        align,
        rows,
        tail: src[consumed..].to_string(),
        final_nl: lines.last().is_some_and(|l| l.ends_with('\n')),
    })
}

fn esc(c: &str) -> String {
    c.replace('\n', " ").replace('|', "\\|")
}

impl Table {
    pub fn ncols(&self) -> usize {
        self.header.len()
    }

    pub fn compose(&self) -> String {
        let n = self.ncols();
        let cells = |r: &[String]| r.iter().map(|c| esc(c)).collect::<Vec<_>>();
        let head = cells(&self.header);
        let body: Vec<Vec<String>> = self.rows.iter().map(|r| cells(r)).collect();
        let w: Vec<usize> = (0..n)
            .map(|c| {
                std::iter::once(&head[c])
                    .chain(body.iter().map(|r| &r[c]))
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let row = |r: &[String]| {
            let parts: Vec<String> = r
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let pad = w[i] - c.chars().count();
                    match self.align[i] {
                        Align::Right => format!("{}{c}", " ".repeat(pad)),
                        Align::Center => {
                            format!("{}{c}{}", " ".repeat(pad / 2), " ".repeat(pad - pad / 2))
                        }
                        _ => format!("{c}{}", " ".repeat(pad)),
                    }
                })
                .collect();
            format!("| {} |", parts.join(" | "))
        };
        let delim: Vec<String> = (0..n)
            .map(|i| {
                let d = "-".repeat(w[i]);
                match self.align[i] {
                    Align::Left => format!(":{}", &d[1..]),
                    Align::Right => format!("{}:", &d[1..]),
                    Align::Center => format!(":{}:", &d[2..]),
                    Align::None => d,
                }
            })
            .collect();
        let mut lines = vec![row(&head), format!("| {} |", delim.join(" | "))];
        lines.extend(body.iter().map(|r| row(r)));
        format!(
            "{}{}{}",
            lines.join("\n"),
            if self.final_nl || !self.tail.is_empty() {
                "\n"
            } else {
                ""
            },
            self.tail
        )
    }

    pub fn cell_mut(&mut self, r: usize, c: usize) -> &mut String {
        if r == 0 {
            &mut self.header[c]
        } else {
            &mut self.rows[r - 1][c]
        }
    }

    pub fn add_row(&mut self, at: usize) {
        self.rows
            .insert(at.min(self.rows.len()), vec![String::new(); self.ncols()]);
    }

    pub fn add_col(&mut self, at: usize) {
        let at = at.min(self.ncols());
        self.header.insert(at, String::new());
        self.align.insert(at, Align::None);
        self.rows
            .iter_mut()
            .for_each(|r| r.insert(at, String::new()));
    }

    pub fn remove_row(&mut self, r: usize) {
        if r >= 1 && r <= self.rows.len() {
            self.rows.remove(r - 1);
        }
    }

    pub fn remove_col(&mut self, c: usize) {
        if self.ncols() > 1 && c < self.ncols() {
            self.header.remove(c);
            self.align.remove(c);
            self.rows.iter_mut().for_each(|r| {
                r.remove(c);
            });
        }
    }
}

fn orig_cell(t: &Table, r: usize, c: usize) -> &str {
    if r == 0 {
        &t.header[c]
    } else {
        &t.rows[r - 1][c]
    }
}

fn cell_id(bid: u64, r: usize, c: usize) -> Id {
    crate::gid(("mdcell", bid, r, c))
}

pub fn show_table(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
) {
    let Some(mut t) = parse(&b.source) else {
        return crate::widgets::show_raw(ui, st, th, b, path, ed, "table");
    };
    let ctx = ui.ctx().clone();
    let ro = st.read_only;
    let (nr, nc) = (t.rows.len() + 1, t.ncols());
    let orig = t.clone();

    // entrée par la navigation clavier
    if let Some((pid, ch)) = st.pending_focus {
        if pid == b.id {
            let (r, c) = if ch == usize::MAX {
                (nr - 1, nc - 1)
            } else {
                (0, 0)
            };
            st.cell_focus = Some(cell_id(b.id, r, c));
            st.pending_focus = None;
        }
    }
    if let Some(id) = st.cell_focus.take() {
        ctx.memory_mut(|m| m.request_focus(id));
    }

    // cellule qui a le focus
    let focused = (0..nr)
        .flat_map(|r| (0..nc).map(move |c| (r, c)))
        .find(|&(r, c)| ctx.memory(|m| m.has_focus(cell_id(b.id, r, c))));
    if let Some((r, c)) = focused {
        st.focus = Some(b.id);
        st.cell_pos.insert(b.id, (r, c));
        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let go = |st: &mut State, r: usize, c: usize| st.cell_focus = Some(cell_id(b.id, r, c));
        // Maj+Tab d'abord : `consume_key(NONE, Tab)` accepte aussi une Tab avec Maj (le motif sans Maj n'en exige pas)
        if k(Modifiers::SHIFT, Key::Tab) {
            if c > 0 {
                go(st, r, c - 1);
            } else if r > 0 {
                go(st, r - 1, nc - 1);
            }
        } else if k(Modifiers::NONE, Key::Tab) {
            if c + 1 < nc {
                go(st, r, c + 1);
            } else if r + 1 < nr {
                go(st, r + 1, 0);
            } else {
                t.add_row(t.rows.len());
                go(st, nr, 0);
            }
        } else if k(Modifiers::NONE, Key::Enter) || k(Modifiers::NONE, Key::ArrowDown) {
            if r + 1 < nr {
                go(st, r + 1, c);
            } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
                t.add_row(t.rows.len());
                go(st, nr, c);
            } else {
                st.nav_req = Some((b.id, true));
            }
        } else if k(Modifiers::NONE, Key::ArrowUp) {
            if r > 0 {
                go(st, r - 1, c);
            } else {
                st.nav_req = Some((b.id, false));
            }
        } else if k(Modifiers::NONE, Key::Escape) {
            ctx.memory_mut(|m| m.surrender_focus(cell_id(b.id, r, c)));
            st.sel = Some((path[0], path[0]));
            st.focus = None;
        }
    }

    let avail = ui.available_width();
    let scroll = st.table_scroll.unwrap_or(st.overflow_scroll);
    // largeur de chaque colonne : réparties dans la largeur (Shrink, jusqu'à 24 px) ou naturelles avec défilement (Scroll)
    let natural: Vec<f32> = (0..nc)
        .map(|c| {
            let chars = (0..nr)
                .map(|r| orig_cell(&orig, r, c).chars().count())
                .max()
                .unwrap_or(0) as f32;
            (chars * th.base * 0.55 + 16.0).clamp(60.0, 420.0)
        })
        .collect();
    let room = (avail - 8.0 * nc as f32).max(24.0 * nc as f32);
    let sum: f32 = natural.iter().sum();
    let widths: Vec<f32> = natural
        .iter()
        .map(|n| {
            if scroll {
                // taille naturelle ; si le tableau tient, on l'étire à la largeur disponible
                if sum < room { n * room / sum } else { *n }
            } else {
                // réduction proportionnelle au contenu (jamais plus large que la place)
                (n * room / sum).max(24.0)
            }
        })
        .collect();
    let strong = th.strong;
    let mut grid = |ui: &mut Ui| {
        egui::Grid::new(("mdgrid", b.id))
            .striped(true)
            .min_col_width(0.0)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for r in 0..nr {
                    for c in 0..nc {
                        let cell = t.cell_mut(r, c);
                        let cur = focused == Some((r, c));
                        let hth = if r == 0 {
                            Theme { text: strong, ..th.clone() }
                        } else {
                            th.clone()
                        };
                        let mut layouter = |ui: &Ui, s: &dyn egui::TextBuffer, w: f32| {
                            crate::text::layout(ui, s.as_str(), w, cur.then_some(0), &hth, false, None)
                        };
                        // survolée sur un lien, la cellule est inerte : le clic suit le lien au lieu de placer le curseur
                        let hover_key = cell_id(b.id, r, c).value();
                        let mut te = TextEdit::singleline(cell)
                            .layouter(&mut layouter)
                            .id(cell_id(b.id, r, c))
                            .desired_width(widths[c])
                            .interactive(!ro && !st.link_hover.contains(&hover_key))
                            .frame(egui::Frame::NONE)
                            .font(FontId::proportional(th.base));
                        te = te.horizontal_align(match orig.align[c] {
                            Align::Right => egui::Align::RIGHT,
                            Align::Center => egui::Align::Center,
                            _ => egui::Align::LEFT,
                        });
                        let wc = widths[c];
                        // `scope` takes the room the cell uses: an `allocate_ui` of a fixed height reserved a box first and
                        // added the content after it, so a wrapped cell made its row too tall and the text sat low
                        let out = ui
                            .scope_builder(egui::UiBuilder::new().layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                                ui.set_min_size(egui::vec2(wc, th.base * 1.5));
                                te.desired_width(wc).show(ui)
                            })
                            .inner;
                        let what = if r == 0 {
                            format!("En-tête, colonne {}", c + 1)
                        } else {
                            format!("Cellule, ligne {}, colonne {}", r, c + 1)
                        };
                        crate::a11y::label(ui.ctx(), out.response.id, &what);
                        // survol d'un lien : un clic le suit (éditeur), Cmd/Ctrl+clic aussi, et le clic simple en lecture seule avec `plain_link_click`
                        let cmd = ui.input(|i| i.modifiers.command || i.modifiers.mac_cmd || i.modifiers.ctrl);
                        let follows = cmd || !ro || st.plain_link_click;
                        let mut over_link = false;
                        let pointer = ui.input(|i| i.pointer.hover_pos());
                        if let Some(pp) = pointer.filter(|pp| out.response.rect.contains(*pp)) {
                            let txt = t.cell_mut(r, c).clone();
                            let ci = out.galley.cursor_from_pos(pp - out.galley_pos).index.0;
                            let url = crate::text::links(&txt)
                                .into_iter()
                                .find(|(a, e, _)| crate::text::link_hit(&out.galley, out.galley_pos, *a, *e, ci, pp))
                                .map(|(a, e, u)| (true, u, (a, e)));
                            let wiki = || {
                                crate::text::wikilinks(&txt)
                                    .into_iter()
                                    .find(|w| crate::text::link_hit(&out.galley, out.galley_pos, w.start, w.end, ci, pp))
                                    .map(|wl| {
                                        (
                                            false,
                                            match &wl.section {
                                                Some(s) => format!("{}#{s}", wl.target),
                                                None => wl.target.clone(),
                                            },
                                            (wl.start, wl.end),
                                        )
                                    })
                            };
                            if let Some((is_url, target, (a, e))) = url.or_else(wiki) {
                                // le curseur est dans ce lien (son source est affiché) : un clic place le curseur
                                let caret_in = !ro
                                    && out.response.has_focus()
                                    && out.cursor_range.is_some_and(|r| r.primary.index.0 >= a && r.primary.index.0 <= e);
                                if follows && !(caret_in && !cmd) {
                                    over_link = true;
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    if ui.input(|i| i.pointer.primary_clicked()) {
                                        if is_url {
                                            st.link_clicked = Some(target);
                                        } else {
                                            st.wikilink_clicked = Some(target);
                                        }
                                    }
                                }
                            }
                        }
                        if over_link {
                            st.link_hover.insert(hover_key);
                        } else {
                            st.link_hover.remove(&hover_key);
                        }
                        let len = t.cell_mut(r, c).chars().count();
                        crate::widgets::paint_matches(
                            ui,
                            st,
                            &out.galley,
                            out.galley_pos,
                            b.id,
                            Some((r, c)),
                            0,
                            len,
                        );
                    }
                    ui.end_row();
                }
            });
    };
    if scroll {
        egui::ScrollArea::horizontal()
            .id_salt(("mdtblscroll", b.id))
            .auto_shrink([false, true])
            .show(ui, |ui| grid(ui));
    } else {
        grid(ui);
    }

    if !ro {
        let (cr, cc) = st.cell_pos.get(&b.id).copied().unwrap_or((nr - 1, 0));
        ui.horizontal(|ui| {
            let small = |ui: &mut Ui, s: &str| ui.small_button(s).clicked();
            if small(ui, "+ ligne") {
                t.add_row(if cr == 0 { 0 } else { cr });
            }
            if small(ui, "+ col.") {
                t.add_col(cc + 1);
            }
            if small(ui, "− ligne") {
                t.remove_row(cr);
            }
            if small(ui, "− col.") {
                t.remove_col(cc);
            }
            ui.separator();
            for (label, a) in [
                ("←", Align::Left),
                ("↔", Align::Center),
                ("→", Align::Right),
            ] {
                if small(ui, label) && cc < t.ncols() {
                    t.align[cc] = if t.align[cc] == a { Align::None } else { a };
                }
            }
        });
    }

    if t != orig {
        *ed = Some(Edit::Source {
            path: path.to_vec(),
            new_source: t.compose(),
            caret: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "| a | b |\n|---|:-:|\n| 1 | x \\| y |\n\nfin\n";

    #[test]
    fn parse_basic() {
        let t = parse(SRC).unwrap();
        assert_eq!(t.header, ["a", "b"]);
        assert_eq!(t.align, [Align::None, Align::Center]);
        assert_eq!(t.rows, [["1", "x | y"]]);
        assert_eq!(t.tail, "\nfin\n");
    }

    #[test]
    fn compose_is_stable() {
        let t = parse(SRC).unwrap();
        let s = t.compose();
        assert_eq!(parse(&s).unwrap(), t);
        assert!(s.contains("x \\| y"));
        assert!(s.ends_with("\n\nfin\n"));
        // composer deux fois donne le même texte
        assert_eq!(parse(&s).unwrap().compose(), s);
    }

    #[test]
    fn row_col_ops() {
        let mut t = parse("| a | b |\n|---|---|\n| 1 | 2 |\n").unwrap();
        t.add_row(1);
        t.add_col(1);
        assert_eq!((t.rows.len(), t.ncols()), (2, 3));
        t.remove_col(1);
        t.remove_row(1);
        assert_eq!((t.rows.len(), t.ncols()), (1, 2));
        let s = t.compose();
        assert!(parse(&s).is_some());
    }

    #[test]
    fn invalid_is_none() {
        assert!(parse("| a |\n| b |\n").is_none());
        assert!(parse("seul\n").is_none());
    }
}

//! Un widget par type de bloc.

use crate::code::{self, Highlighter};
use crate::text::{self, Deco};
use crate::theme::Theme;
use crate::{Edit, State};
use egui::text::CCursor;
use egui::{Align, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2};
use md_core::{Block, BlockKind};

pub fn widget_id(block_id: u64) -> Id {
    crate::gid(("mdblk", block_id))
}

fn trailing_newlines(s: &str) -> usize {
    s.len() - s.trim_end_matches('\n').len()
}

/// Applique la demande de focus (navigation, re-découpage) au bloc concerné.
/// `map` convertit « caractère dans le source du bloc » en « caractère dans le buffer édité ».
fn apply_pending(ui: &Ui, st: &mut State, bid: u64, id: Id, map: impl Fn(usize) -> usize) -> bool {
    if let Some((pid, ch)) = st.pending_focus {
        if pid == bid {
            let ctx = ui.ctx();
            ctx.memory_mut(|m| m.request_focus(id));
            let c = map(ch);
            text::set_cursor(ctx, id, c, c);
            st.pending_focus = None;
            return true;
        }
    }
    false
}

fn finish(
    ui: &Ui,
    st: &mut State,
    b: &Block,
    id: Id,
    out: &egui::text_edit::TextEditOutput,
    jumped: bool,
) {
    if out.response.has_focus() && st.sel.is_none() {
        st.focus = Some(b.id);
    }
    if let Some(r) = out.cursor_range {
        let line = text::line_of(out.galley.job.text.as_str(), r.primary.index.0);
        st.caret_line.insert(b.id, line);
        // le curseur est entré dans une section repliée (flèches, recherche) : elle se déplie
        if out.response.has_focus() {
            crate::sections::reveal(st, b.id, line);
        }
        if jumped || out.response.has_focus() && out.response.changed() {
            let rc = out.galley.pos_from_cursor(r.primary);
            let rect = Rect::from_min_size(out.galley_pos + rc.min.to_vec2(), rc.size())
                .expand2(Vec2::new(0.0, 24.0));
            ui.scroll_to_rect(rect, None);
        }
    }
    // le bloc n'a plus le focus : sa ligne « active » (marqueurs `#`, `>`, `**` visibles) ne l'est plus. Sans cela la
    // dernière ligne du curseur restait dessinée en édition tant que le bloc n'était pas relu.
    if out.cursor_range.is_none() && !out.response.has_focus() {
        st.caret_line.remove(&b.id);
    }
    let _ = id;
    st.galleys.insert(b.id, out.galley.clone());
    st.gpos.insert(b.id, out.galley_pos);
}

fn edit_from(path: &[usize], new_source: String, caret: usize, ed: &mut Option<Edit>) {
    *ed = Some(Edit::Source {
        path: path.to_vec(),
        new_source,
        caret,
    });
}

/// Surligne les occurrences de la recherche situées dans ce widget (`off` = décalage du texte dans le source du bloc).
pub(crate) fn paint_matches(
    ui: &Ui,
    st: &mut State,
    galley: &egui::Galley,
    gpos: Pos2,
    bid: u64,
    cell: Option<(usize, usize)>,
    off: usize,
    len: usize,
) {
    if !st.search.open || st.search.matches.is_empty() {
        return;
    }
    let (cur, reveal) = (st.search.current, st.search.reveal);
    // texte aligné à droite / centré : l'origine de la galerie est décalée de `rect.min`
    let gpos = gpos - galley.rect.min.to_vec2();
    let mut revealed = false;
    for (i, m) in st
        .search
        .matches
        .iter()
        .enumerate()
        .filter(|(_, m)| m.id == bid && m.cell == cell)
    {
        if m.start < off || m.end - off > len {
            continue;
        }
        let (r0, r1) = (
            galley.pos_from_cursor(CCursor::new(m.start - off)),
            galley.pos_from_cursor(CCursor::new(m.end - off)),
        );
        let rect = if (r0.min.y - r1.min.y).abs() < 1.0 {
            Rect::from_min_max(
                gpos + r0.min.to_vec2(),
                gpos + Vec2::new(r1.min.x, r1.max.y),
            )
        } else {
            Rect::from_min_max(
                gpos + r0.min.to_vec2(),
                Pos2::new(gpos.x + galley.rect.right(), gpos.y + r0.max.y),
            )
        };
        let color = if i == cur {
            Color32::from_rgba_unmultiplied(255, 170, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(255, 220, 0, 55)
        };
        ui.painter()
            .rect_filled(rect.expand2(Vec2::new(1.0, 0.0)), 2.0, color);
        if i == cur && reveal {
            ui.scroll_to_rect(rect.expand(60.0), None);
            revealed = true;
        }
    }
    if revealed {
        st.search.reveal = false;
        st.search.force = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AcKind {
    Wiki,
    Emoji,
    Slash,
}

/// Liste de complétion ouverte : `[[cible` (wiki) ou `:emoji`.
struct Ac {
    kind: AcKind,
    /// début du déclencheur (`[[` ou `:`), en caractères
    open: usize,
    caret: usize,
    /// (libellé affiché, texte inséré)
    items: Vec<(String, String)>,
}

fn accept_completion(buf: &mut String, a: &Ac, i: usize) -> usize {
    let ins = &a.items[i].1;
    if a.kind == AcKind::Wiki {
        accept_wiki(buf, a.open, a.caret, ins)
    } else if a.kind == AcKind::Slash {
        text::insert_snippet(buf, a.open, a.caret, ins)
    } else {
        let (s, e) = (text::byte_of(buf, a.open), text::byte_of(buf, a.caret));
        buf.replace_range(s..e, ins);
        a.open + ins.chars().count()
    }
}

/// Remplace `[[requête` par `[[cible]]` ; retourne le caractère après `]]`.
fn accept_wiki(buf: &mut String, open: usize, caret: usize, target: &str) -> usize {
    let (a, b) = (text::byte_of(buf, open + 2), text::byte_of(buf, caret));
    let already = buf[b..].starts_with("]]");
    buf.replace_range(a..b, target);
    let end = open + 2 + target.chars().count();
    if already {
        end + 2
    } else {
        buf.insert_str(text::byte_of(buf, end), "]]");
        end + 2
    }
}

// ---------------------------------------------------------------- Text

pub fn show_text(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
    lead_task: bool,
) {
    let ro = st.read_only;
    let ctx = ui.ctx().clone();
    let id = widget_id(b.id);
    let n = trailing_newlines(&b.source);
    let t = st.tails.get(&b.id).copied().unwrap_or(n.min(2)).min(n);
    st.tails.insert(b.id, t);
    let core = &b.source[..b.source.len() - t];
    let core_len = core.chars().count();
    let mut buf = core.to_string();

    let jumped = apply_pending(ui, st, b.id, id, |c| c.min(core_len));
    // action de la barre de format demandée à la frame précédente
    if let Some((bid, op)) = st.fmt_req.filter(|(bid, _)| *bid == b.id) {
        let _ = bid;
        st.fmt_req = None;
        ctx.memory_mut(|m| m.request_focus(id));
        if let Some((p, s)) = text::cursor(&ctx, id) {
            let (na, nb) = text::apply_format(&mut buf, p.min(s), p.max(s), op);
            text::set_cursor(&ctx, id, nb, na);
        }
    }
    // autocomplétion : `[[cible` (hôte) ou `:emoji` (table intégrée)
    let mut ac: Option<Ac> = None;
    if !ro && ctx.memory(|m| m.has_focus(id)) {
        text::handle_keys(&ctx, id, &mut buf);
        if let Some((p, s)) = text::cursor(&ctx, id).filter(|(p, s)| p == s) {
            let cand = if let (Some(host), Some((open, q))) =
                (st.wiki.clone(), text::open_wiki(&buf, p))
            {
                let items: Vec<(String, String)> = host
                    .suggest(&q)
                    .into_iter()
                    .take(8)
                    .map(|t| (t.clone(), t))
                    .collect();
                (!items.is_empty()).then_some(Ac {
                    kind: AcKind::Wiki,
                    open,
                    caret: p,
                    items,
                })
            } else if let Some((open, q)) = text::open_slash(&buf, p).filter(|_| !st.no_slash) {
                let items = text::slash_matches(&q);
                (!items.is_empty()).then_some(Ac {
                    kind: AcKind::Slash,
                    open,
                    caret: p,
                    items,
                })
            } else if !st.no_emoji {
                text::open_emoji(&buf, p).and_then(|(open, q)| {
                    let items = text::emoji_matches(&q, 8);
                    (!items.is_empty()).then_some(Ac {
                        kind: AcKind::Emoji,
                        open,
                        caret: p,
                        items,
                    })
                })
            } else {
                None
            };
            let _ = s;
            if let Some(a) = cand {
                st.wiki_sel = st.wiki_sel.min(a.items.len() - 1);
                let (down, up, accept) = ctx.input_mut(|i| {
                    (
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                            || (!i.modifiers.shift && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)),
                    )
                });
                let n = a.items.len();
                if down {
                    st.wiki_sel = (st.wiki_sel + 1) % n;
                }
                if up {
                    st.wiki_sel = (st.wiki_sel + n - 1) % n;
                }
                if accept {
                    let c = accept_completion(&mut buf, &a, st.wiki_sel);
                    text::set_cursor(&ctx, id, c, c);
                } else {
                    ac = Some(a);
                }
            }
        }
    }

    let caret_line = st.caret_line.get(&b.id).copied();
    let width = ui.available_width();
    // lignes cachées par une section repliée
    let hidden: Option<Vec<bool>> = st.line_hidden.get(&b.id).map(|m| m.iter().map(|x| x.is_some()).collect());
    let mut layouter = |ui: &Ui, s: &dyn egui::TextBuffer, w: f32| {
        text::layout(ui, s.as_str(), w, caret_line, th, lead_task, hidden.as_deref())
    };
    let out = TextEdit::multiline(&mut buf)
        .id(id)
        .desired_width(width)
        .desired_rows(1)
        .lock_focus(true)
        .interactive(!ro && !st.link_hover.contains(&b.id))
        .frame(egui::Frame::NONE)
        .layouter(&mut layouter)
        .show(ui);
    crate::a11y::label(&ctx, id, "Texte");

    // décorations : cases, règles, barres de citation
    let gpos = out.galley_pos;
    crate::sections::decorate(ui, st, th, b, &out.galley, gpos, &buf);
    let mut clicked_task = None;
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let click = out.response.clicked()
        || (ro && ui.input(|i| i.pointer.primary_clicked()) && out.response.hovered());
    for d in text::decorations(&buf, lead_task) {
        match d {
            Deco::Task { off, checked } => {
                let r0 = out.galley.pos_from_cursor(CCursor::new(off));
                let r1 = out.galley.pos_from_cursor(CCursor::new(off + 3));
                let h = (r0.height() - 4.0).clamp(10.0, 20.0);
                let bx = Rect::from_min_size(
                    Pos2::new(gpos.x + r0.min.x, gpos.y + r0.center().y - h / 2.0),
                    Vec2::splat(h.min((r1.min.x - r0.min.x).max(h))),
                );
                let p = ui.painter();
                if checked {
                    p.rect_filled(bx, 3.0, th.accent.gamma_multiply(1.6));
                    p.line_segment(
                        [
                            bx.left_center() + Vec2::new(3.0, 0.0),
                            bx.center_bottom() + Vec2::new(-1.0, -3.0),
                        ],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                    p.line_segment(
                        [
                            bx.center_bottom() + Vec2::new(-1.0, -3.0),
                            bx.right_top() + Vec2::new(-3.0, 3.0),
                        ],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                } else {
                    p.rect_stroke(bx, 3.0, Stroke::new(1.4, th.weak), StrokeKind::Inside);
                }
                if pointer.is_some_and(|pp| bx.expand(3.0).contains(pp)) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if click {
                        clicked_task = Some(off);
                    }
                }
            }
            Deco::Hr { start, end } => {
                if st.caret_line.get(&b.id).copied() != Some(text::line_of(&buf, start)) {
                    let r = out.galley.pos_from_cursor(CCursor::new(start));
                    let y = gpos.y + r.center().y;
                    let _ = end;
                    ui.painter()
                        .hline(gpos.x..=gpos.x + width, y, Stroke::new(1.5, th.weak));
                }
            }
            Deco::Quote { start, end } => {
                let r0 = out.galley.pos_from_cursor(CCursor::new(start));
                let r1 = out.galley.pos_from_cursor(CCursor::new(end));
                let x = gpos.x + r0.min.x + 2.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(x, gpos.y + r0.min.y),
                        Pos2::new(x, gpos.y + r1.max.y),
                    ],
                    Stroke::new(3.0, th.accent.gamma_multiply(1.4)),
                );
            }
        }
    }
    if let Some(off) = clicked_task.filter(|_| !ro) {
        let bo = text::byte_of(&buf, off);
        let c = if &buf[bo + 1..bo + 2] == " " {
            "x"
        } else {
            " "
        };
        buf.replace_range(bo + 1..bo + 2, c);
    }
    // survol d'un lien : le curseur devient une main et un clic le suit, dans l'éditeur (le texte est alors inerte, le
    // curseur entre dans le lien par le clavier et le lien montre son source) comme avec Cmd/Ctrl ou, en lecture seule,
    // avec `plain_link_click`
    let cmd = ui.input(|i| i.modifiers.command || i.modifiers.mac_cmd || i.modifiers.ctrl);
    let follows = cmd || !ro || st.plain_link_click;
    let mut over_link = false;
    if let Some(pp) = pointer.filter(|pp| out.response.rect.contains(*pp)) {
        // un nouvel appui : on ne sait pas encore s'il est sur un lien
        if ui.input(|i| i.pointer.primary_pressed()) {
            st.press_link = None;
        }
        let c = out.galley.cursor_from_pos(pp - gpos).index.0;
        let url = text::links(&buf)
            .into_iter()
            .find(|(a, e, _)| text::link_hit(&out.galley, gpos, *a, *e, c, pp))
            .map(|(a, e, u)| (true, u, (a, e)));
        let wiki = || {
            text::wikilinks(&buf)
                .into_iter()
                .find(|w| text::link_hit(&out.galley, gpos, w.start, w.end, c, pp))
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
            // le curseur est dans ce lien (son source est affiché) : un clic place le curseur, il ne suit pas le lien
            let caret_in = !ro
                && out.response.has_focus()
                && out.cursor_range.is_some_and(|r| r.primary.index.0 >= a && r.primary.index.0 <= e);
            if follows && !(caret_in && !cmd) {
                over_link = true;
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if ui.input(|i| i.pointer.primary_pressed()) {
                    st.press_link = Some(b.id);
                }
                if (click || ui.input(|i| i.pointer.primary_clicked())) && st.press_link == Some(b.id) {
                    st.press_link = None;
                    if is_url {
                        st.link_clicked = Some(target);
                    } else {
                        st.wikilink_clicked = Some(target);
                    }
                }
            }
        }
    }

    // barre de format flottante au-dessus d'une sélection
    if !ro {
        let sel = out
            .cursor_range
            .filter(|r| r.primary.index != r.secondary.index && out.response.has_focus());
        let pressed_on_bar = st.bar.filter(|(bid, r)| {
            *bid == b.id
                && ui.input(|i| i.pointer.primary_down())
                && pointer.is_some_and(|p| r.expand(4.0).contains(p))
        });
        let at = if let Some(r) = sel {
            let a = r.primary.index.min(r.secondary.index);
            let rc = out.galley.pos_from_cursor(CCursor::new(a));
            Some(Pos2::new(
                out.galley_pos.x + rc.min.x,
                out.galley_pos.y + rc.min.y - 36.0,
            ))
        } else {
            pressed_on_bar.map(|(_, r)| r.min)
        };
        if let Some(at) = at {
            let clip = ui.clip_rect();
            let at = Pos2::new(
                at.x.clamp(clip.left(), (clip.right() - 330.0).max(clip.left())),
                at.y.max(clip.top() + 2.0),
            );
            let area = egui::Area::new(id.with("fmtbar"))
                .order(egui::Order::Tooltip)
                .fixed_pos(at)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(4, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let ops: [(&str, &str, &str); 13] = [
                                    ("B", "b", "Gras"),
                                    ("I", "i", "Italique"),
                                    ("S", "s", "Barré"),
                                    ("</>", "c", "Code"),
                                    ("🔗", "link", "Lien"),
                                    ("|", "", ""),
                                    ("H1", "h1", "Titre 1"),
                                    ("H2", "h2", "Titre 2"),
                                    ("H3", "h3", "Titre 3"),
                                    ("¶", "p", "Paragraphe"),
                                    ("•", "ul", "Liste"),
                                    ("[ ]", "task", "Case à cocher (action)"),
                                    ("❝", "quote", "Citation"),
                                ];
                                for (label, op, tip) in ops {
                                    if op.is_empty() {
                                        if label == "|" {
                                            ui.separator();
                                        }
                                        continue;
                                    }
                                    let mut t = egui::RichText::new(label);
                                    match op {
                                        "b" => t = t.strong(),
                                        "i" => t = t.italics(),
                                        "s" => t = t.strikethrough(),
                                        "c" | "task" => t = t.monospace(),
                                        _ => {}
                                    }
                                    let r = ui
                                        .add(
                                            egui::Button::new(t)
                                                .frame(false)
                                                .min_size(Vec2::new(24.0, 22.0)),
                                        )
                                        .on_hover_text(tip);
                                    // agit à l'appui : le clic fait perdre le focus au texte, le relâchement ne viendrait pas
                                    if r.contains_pointer()
                                        && ui.input(|i| i.pointer.primary_pressed())
                                    {
                                        st.fmt_req = Some((b.id, op));
                                    }
                                }
                            });
                        });
                });
            st.bar = Some((b.id, area.response.rect));
        } else if st.bar.is_some_and(|(bid, _)| bid == b.id) {
            st.bar = None;
        }
    }

    // au survol d'un lien avec Cmd : le prochain frame rend le texte inerte (le clic ne déplace pas le curseur)
    // (un bloc qui a le focus reste interactif : le rendre inerte lui ferait perdre le focus dès que le pointeur passe sur
    // un lien, par exemple quand l'affichage des marqueurs décale le texte sous la souris)
    if over_link && !out.response.has_focus() {
        st.link_hover.insert(b.id);
    } else {
        st.link_hover.remove(&b.id);
    }

    paint_matches(
        ui,
        st,
        &out.galley,
        out.galley_pos,
        b.id,
        None,
        0,
        buf.chars().count(),
    );

    // liste d'autocomplétion sous le curseur
    if let Some(a) = ac {
        let rc = out.galley.pos_from_cursor(CCursor::new(a.caret));
        let at = out.galley_pos + rc.left_bottom().to_vec2() + Vec2::new(0.0, 2.0);
        let mut picked = None;
        egui::Area::new(id.with("wikiac"))
            .order(egui::Order::Tooltip)
            .fixed_pos(at)
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    for (i, (label, _)) in a.items.iter().enumerate() {
                        let r = ui.selectable_label(i == st.wiki_sel, label);
                        // à l'appui : le clic ferait sinon perdre le focus au texte avant le relâchement
                        if r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
                            picked = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = picked {
            let c = accept_completion(&mut buf, &a, i);
            let new = format!("{buf}{}", "\n".repeat(t));
            edit_from(path, new, c, ed);
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    finish(ui, st, b, id, &out, jumped);
    if buf != core && !ro && ed.is_none() {
        let caret = out
            .cursor_range
            .map(|r| r.primary.index.0)
            .or_else(|| text::cursor(&ctx, id).map(|c| c.0))
            .unwrap_or(0);
        let new = format!("{buf}{}", "\n".repeat(t));
        edit_from(path, new, caret, ed);
    }
}

// ---------------------------------------------------------------- Code

pub fn show_code(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    hl: &Highlighter,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
) {
    let ro = st.read_only;
    let Some(mut parts) = code::parse(&b.source) else {
        return show_raw(ui, st, th, b, path, ed, "code");
    };
    let ctx = ui.ctx().clone();
    let id = widget_id(b.id);
    let lang_id = crate::gid(("mdlang", b.id));
    let start = parts.body_start();
    let body_len = parts.body.chars().count();
    let mut body = parts.body.clone();
    let mut info = parts.info.clone();
    let mut jumped = false;
    let mut out_opt = None;

    egui::Frame::new()
        .fill(th.code_bg)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let lr = ui.add(
                    TextEdit::singleline(&mut info)
                        .id(lang_id)
                        .desired_width(110.0)
                        .hint_text("langage")
                        .font(egui::TextStyle::Small)
                        .frame(egui::Frame::NONE)
                        .text_color(th.weak),
                );
                crate::a11y::label(ui.ctx(), lr.id, "Langage du bloc de code");
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("copier").clicked() {
                        ui.ctx().copy_text(parts.body.clone());
                    }
                });
            });
            jumped = apply_pending(ui, st, b.id, id, |c| c.saturating_sub(start).min(body_len));
            let lang = info.split_whitespace().next().unwrap_or("").to_string();
            let width = ui.available_width();
            let scroll = st.overflow_scroll;
            // défilement : lignes non coupées (la zone défile horizontalement) ; sinon retour à la ligne
            let mut layouter = |ui: &Ui, s: &dyn egui::TextBuffer, w: f32| {
                let job = hl.job(
                    s.as_str(),
                    &lang,
                    th,
                    if scroll { f32::INFINITY } else { w },
                );
                ui.fonts_mut(|f| f.layout_job(job))
            };
            if !ro && ui.ctx().memory(|m| m.has_focus(id)) {
                text::handle_move_keys(ui.ctx(), id, &mut body);
            }
            let mut edit = |ui: &mut Ui| {
                TextEdit::multiline(&mut body)
                    .id(id)
                    .desired_width(width)
                    .desired_rows(1)
                    .lock_focus(true)
                    .interactive(!ro)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui)
            };
            let out = if scroll {
                egui::ScrollArea::horizontal()
                    .id_salt(("mdcodescroll", b.id))
                    .auto_shrink([false, true])
                    .show(ui, |ui| edit(ui))
                    .inner
            } else {
                edit(ui)
            };
            crate::a11y::label(ui.ctx(), id, "Code");
            out_opt = Some(out);
        });
    let out = out_opt.unwrap();
    paint_matches(
        ui,
        st,
        &out.galley,
        out.galley_pos,
        b.id,
        None,
        start,
        body_len,
    );
    finish(ui, st, b, id, &out, jumped);
    if body != parts.body || info != parts.info {
        let caret = out.cursor_range.map(|r| r.primary.index.0).unwrap_or(0);
        parts.body = body;
        parts.info = info;
        edit_from(path, parts.compose(), start + caret, ed);
        let _ = &ctx;
    }
}

// ---------------------------------------------------------------- repli : source brut

pub fn kind_label(k: &BlockKind) -> String {
    match k {
        BlockKind::Frontmatter => "frontmatter".into(),
        BlockKind::Text => "texte".into(),
        BlockKind::Code { lang } => format!("code {lang}"),
        BlockKind::Mermaid => "mermaid".into(),
        BlockKind::Table => "table".into(),
        BlockKind::Image => "image".into(),
        BlockKind::Include => "inclusion".into(),
        BlockKind::Toc => "toc".into(),
        BlockKind::Callout { ty } => format!("callout {ty}"),
        BlockKind::Container => "conteneur".into(),
        BlockKind::ListItem => "item".into(),
        BlockKind::Html => "html".into(),
    }
}

/// Blocs pas encore dotés de leur widget (phase 3) : source brut éditable, dans un cadre étiqueté.
pub fn show_raw(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
    label: &str,
) {
    show_raw_inner(ui, st, th, b, path, ed, label, false)
}

/// Le titre d'un bloc rendu (inclusion, `[TOC]`) : une ligne grise qui, au survol (ou avec le focus), devient la source
/// du bloc, éditable sur place.
#[allow(clippy::too_many_arguments)]
pub fn show_title_source(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
    label: &str,
    title: &str,
) {
    if st.export {
        return;
    }
    // un bloc en lecture seule (le sous-bloc d'une inclusion, un document affiché sans édition) n'a pas de source à
    // montrer au survol : le titre reste un titre
    if st.read_only {
        ui.label(egui::RichText::new(title).small().color(th.weak));
        return;
    }
    let ctx = ui.ctx().clone();
    let key = crate::gid(("title-source-zone", b.id));
    let zone: Option<egui::Rect> = ctx.data(|d| d.get_temp(key));
    let focused = ctx.memory(|m| m.has_focus(widget_id(b.id)));
    let pending = st.pending_focus.is_some_and(|(i, _)| i == b.id);
    let hovered = zone.is_some_and(|z| ctx.pointer_hover_pos().is_some_and(|p| z.contains(p)));
    let width = ui.available_width();
    let rect = if focused || pending || hovered {
        ui.scope(|ui| show_raw_inner(ui, st, th, b, path, ed, label, true)).response.rect
    } else {
        ui.label(egui::RichText::new(title).small().color(th.weak)).rect
    };
    ctx.data_mut(|d| d.insert_temp(key, egui::Rect::from_min_size(rect.min, egui::vec2(width, rect.height().max(14.0)))));
}

/// Le corps de `show_raw`; `inline`: la ligne seule, sans cadre (dans le cadre d'un rendu).
#[allow(clippy::too_many_arguments)]
fn show_raw_inner(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
    label: &str,
    inline: bool,
) {
    if st.export && matches!(label, "image" | "inclusion" | "toc") {
        return;
    }
    let ro = st.read_only;
    let ctx = ui.ctx().clone();
    let id = widget_id(b.id);
    let n = trailing_newlines(&b.source);
    let t = st.tails.get(&b.id).copied().unwrap_or(n.min(2)).min(n);
    st.tails.insert(b.id, t);
    let core = &b.source[..b.source.len() - t];
    let core_len = core.chars().count();
    let mut buf = core.to_string();
    let mut jumped = false;
    let mut out_opt = None;
    // la source d'une inclusion ou d'une [TOC] tient sur une ligne : pas d'étiquette, une marge réduite
    let compact = matches!(label, "inclusion" | "toc");
    let mut body = |ui: &mut Ui| {
        if !compact && !inline {
            ui.label(
                egui::RichText::new(if label.is_empty() {
                    kind_label(&b.kind)
                } else {
                    label.to_string()
                })
                .small()
                .color(th.weak),
            );
        }
        jumped = apply_pending(ui, st, b.id, id, |c| c.min(core_len));
        let out = TextEdit::multiline(&mut buf)
            .id(id)
            .font(th.mono.clone())
            .desired_width(ui.available_width())
            .desired_rows(1)
            .lock_focus(true)
            .interactive(!ro)
            .frame(egui::Frame::NONE)
            .show(ui);
        crate::a11y::label(ui.ctx(), id, &format!("Source du bloc {label}"));
        out_opt = Some(out);
    };
    if inline {
        body(ui);
    } else {
        egui::Frame::new()
            .stroke(Stroke::new(1.0, th.weak.gamma_multiply(0.5)))
            .corner_radius(6.0)
            .inner_margin(if compact { egui::Margin::symmetric(8, 2) } else { egui::Margin::same(8) })
            .show(ui, body);
    }
    let out = out_opt.unwrap();
    finish(ui, st, b, id, &out, jumped);
    if buf != core {
        let caret = out
            .cursor_range
            .map(|r| r.primary.index.0)
            .or_else(|| text::cursor(&ctx, id).map(|c| c.0))
            .unwrap_or(0);
        let new = format!("{buf}{}", "\n".repeat(t));
        edit_from(path, new, caret, ed);
    }
    let _ = Sense::click();
}

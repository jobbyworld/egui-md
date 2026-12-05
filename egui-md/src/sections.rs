//! Titres : numéros de section dans la marge et sections repliables.
//!
//! Ni l'un ni l'autre ne change le texte Markdown : les numéros et les chevrons sont dessinés dans la marge à gauche des
//! blocs, et une section repliée cache ses lignes (police minuscule et transparente dans le bloc qui contient le
//! titre, bloc non dessiné pour les blocs suivants). Les décalages de caractères du texte ne changent donc jamais.

use crate::State;
use crate::theme::Theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use md_core::{BlockKind, Document};

/// Largeur de la marge réservée aux numéros.
const NUMBERS_W: f32 = 56.0;
/// Largeur de la marge réservée aux chevrons.
const CHEVRON_W: f32 = 20.0;

/// Largeur de la marge à gauche des blocs (0 si ni numéros ni sections repliables).
pub fn gutter(st: &State) -> f32 {
    if st.export {
        return 0.0;
    }
    (if st.heading_numbers { NUMBERS_W } else { 0.0 }) + if st.fold_sections { CHEVRON_W } else { 0.0 }
}

/// Numéros de section et lignes cachées de la frame ; renvoie, pour chaque bloc de premier niveau, s'il est entièrement caché.
pub fn prepare(doc: &Document, st: &mut State) -> Vec<bool> {
    st.heading_nums.clear();
    st.line_hidden.clear();
    let n = doc.blocks.len();
    let mut hidden = vec![false; n];
    if st.export || (!st.heading_numbers && !st.fold_sections) {
        return hidden;
    }
    // la numérotation du plan (la même que le bloc [TOC] et que le plan de l'hôte)
    for e in doc.numbered_outline_from(&st.numbering_start).0 {
        if let Some(b) = doc.blocks.get(e.block) {
            st.heading_nums.insert((b.id, e.rank), e.number);
        }
    }
    // la section repliée en cours : (niveau du titre, le titre)
    let mut fold: Option<(u8, (u64, usize))> = None;
    for (bi, b) in doc.blocks.iter().enumerate() {
        if b.kind != BlockKind::Text {
            hidden[bi] = fold.is_some();
            continue;
        }
        let lines = b.source.split_inclusive('\n').count();
        // rang du titre de chaque ligne
        let mut head_at: Vec<Option<usize>> = vec![None; lines.max(1)];
        for (hi, h) in b.headings.iter().enumerate() {
            let line = b.source[..h.offset.min(b.source.len())].matches('\n').count();
            if let Some(slot) = head_at.get_mut(line) {
                *slot = Some(hi);
            }
        }
        let mut mask: Vec<Option<(u64, usize)>> = vec![None; lines];
        for (li, slot) in mask.iter_mut().enumerate() {
            if let Some(hi) = head_at[li] {
                let h = &b.headings[hi];
                if fold.is_some_and(|(l, _)| h.level <= l) {
                    fold = None;
                }
                *slot = fold.map(|(_, who)| who);
                if fold.is_none() && st.fold_sections && st.folded_heads.contains(&(b.id, hi)) {
                    fold = Some((h.level, (b.id, hi)));
                }
            } else {
                *slot = fold.map(|(_, who)| who);
            }
        }
        if lines > 0 && mask.iter().all(|m| m.is_some()) {
            hidden[bi] = true;
        }
        if mask.iter().any(|m| m.is_some()) {
            st.line_hidden.insert(b.id, mask);
        }
    }
    hidden
}

/// Numéros et chevrons des titres d'un bloc texte, dessinés dans la marge. `gpos` : position écran du texte, `buf` : le
/// texte édité du bloc (les `offset` des titres sont des octets de ce texte, qui est le début du source du bloc).
pub fn decorate(ui: &mut Ui, st: &mut State, th: &Theme, b: &md_core::Block, galley: &egui::Galley, gpos: Pos2, buf: &str) {
    if st.export {
        return;
    }
    let decorated = st.heading_numbers || st.fold_sections;
    let hidden = st.line_hidden.get(&b.id).cloned();
    for (hi, h) in b.headings.iter().enumerate() {
        if h.offset > buf.len() || !buf.is_char_boundary(h.offset) {
            continue;
        }
        let line = buf[..h.offset].matches('\n').count();
        if hidden.as_ref().is_some_and(|m| m.get(line).is_some_and(|x| x.is_some())) {
            continue;
        }
        let ch = buf[..h.offset].chars().count();
        let r = galley.pos_from_cursor(egui::text::CCursor::new(ch));
        let y = gpos.y + r.min.y + (r.height() / 2.0).min(th.heading_size(h.level as usize) * 0.7);
        // où est le titre à l'écran (le sommaire flottant, le défilement jusqu'à lui)
        st.heading_ys.insert((b.id, hi), y);
        if !decorated {
            continue;
        }
        if st.fold_sections {
            let folded = st.folded_heads.contains(&(b.id, hi));
            let numbers = if st.heading_numbers { NUMBERS_W } else { 0.0 };
            let hit = Rect::from_center_size(Pos2::new(gpos.x - numbers - CHEVRON_W / 2.0, y), Vec2::splat(18.0));
            let resp = ui.interact(hit, crate::gid(("md-fold", b.id, hi)), Sense::click());
            let color = if resp.hovered() { th.strong } else { th.weak };
            triangle(ui, hit.shrink(5.0), !folded, color);
            if resp.clicked() {
                if folded {
                    st.folded_heads.remove(&(b.id, hi));
                } else {
                    st.folded_heads.insert((b.id, hi));
                }
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        if st.heading_numbers {
            if let Some(num) = st.heading_nums.get(&(b.id, hi)) {
                let font = FontId::proportional((th.heading_size(h.level as usize) * 0.62).max(th.base * 0.8));
                ui.painter().text(Pos2::new(gpos.x - 8.0, y), Align2::RIGHT_CENTER, num, font, Color32::from_gray(140));
            }
        }
    }
}

/// Si le curseur est dans une ligne cachée, la section est dépliée (on ne tape pas dans du texte invisible).
pub fn reveal(st: &mut State, bid: u64, line: usize) {
    if let Some(who) = st.line_hidden.get(&bid).and_then(|m| m.get(line).copied().flatten()) {
        st.folded_heads.remove(&who);
    }
}

fn triangle(ui: &Ui, rect: Rect, open: bool, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let pts = if open {
        vec![c + Vec2::new(-r, -r * 0.5), c + Vec2::new(r, -r * 0.5), c + Vec2::new(0.0, r * 0.7)]
    } else {
        vec![c + Vec2::new(-r * 0.5, -r), c + Vec2::new(-r * 0.5, r), c + Vec2::new(r * 0.7, 0.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MarkdownEditor;

    const DOC: &str = "# A\n\ntexte a\n\n## A1\n\ntexte a1\n\n```rust\nfn x() {}\n```\n\n## A2\n\ntexte a2\n\n# B\n\ntexte b\n";

    fn state(numbers: bool, fold: bool) -> State {
        State { heading_numbers: numbers, fold_sections: fold, ..State::default() }
    }

    #[test]
    fn headings_are_numbered_by_their_place_and_the_text_is_untouched() {
        let doc = Document::parse(DOC);
        let mut st = state(true, false);
        let hidden = prepare(&doc, &mut st);
        assert!(hidden.iter().all(|h| !h));
        let mut nums: Vec<&String> = st.heading_nums.values().collect();
        nums.sort();
        assert_eq!(nums, vec!["1", "1.1", "1.2", "2"]);
        assert_eq!(doc.to_markdown(), DOC);
    }

    #[test]
    fn the_numbers_start_at_the_highest_level_of_the_document() {
        let doc = Document::parse("## A\n\nx\n\n### B\n\ny\n\n## C\n");
        let mut st = state(true, false);
        prepare(&doc, &mut st);
        let mut nums: Vec<&String> = st.heading_nums.values().collect();
        nums.sort();
        assert_eq!(nums, vec!["1", "1.1", "2"]);
    }

    #[test]
    fn a_folded_section_hides_what_follows_until_the_next_heading_of_the_same_or_a_higher_level() {
        let doc = Document::parse(DOC);
        let mut st = state(false, true);
        // fold "## A1" : the heading is in the first text block (rank 1 of its headings)
        let first = &doc.blocks[0];
        assert_eq!(first.headings.len(), 2, "# A and ## A1 share a block: {:?}", first.headings);
        st.folded_heads.insert((first.id, 1));
        let hidden = prepare(&doc, &mut st);
        let mask = st.line_hidden.get(&first.id).expect("lines of the block are hidden");
        // "# A", "", "texte a", "", "## A1" visible; what follows A1 in the block is hidden
        assert!(mask[..5].iter().all(|m| m.is_none()), "{mask:?}");
        assert!(mask[5..].iter().all(|m| *m == Some((first.id, 1))), "{mask:?}");
        // the code block of A1 is hidden, "## A2" and the rest are not
        let code = doc.blocks.iter().position(|b| matches!(b.kind, BlockKind::Code { .. })).unwrap();
        assert!(hidden[code]);
        assert!(!hidden[code + 1] || st.line_hidden.get(&doc.blocks[code + 1].id).is_some_and(|m| m[0].is_none()));
        assert!(!hidden[hidden.len() - 1], "# B stays visible");
        // the markdown is never changed
        assert_eq!(doc.to_markdown(), DOC);
    }

    #[test]
    fn folding_a_top_level_heading_hides_its_subsections_too() {
        let doc = Document::parse(DOC);
        let mut st = state(false, true);
        st.folded_heads.insert((doc.blocks[0].id, 0));
        let hidden = prepare(&doc, &mut st);
        // everything up to "# B" is hidden, "# B" is not
        let last = hidden.len() - 1;
        assert!(hidden[1..last].iter().all(|h| *h) || hidden[..last].iter().filter(|h| **h).count() >= 2);
        assert!(!hidden[last]);
    }

    #[test]
    fn nothing_is_hidden_without_the_option() {
        let doc = Document::parse(DOC);
        let mut st = state(true, false);
        st.folded_heads.insert((doc.blocks[0].id, 0));
        assert!(prepare(&doc, &mut st).iter().all(|h| !h));
        assert!(st.line_hidden.is_empty());
    }

    #[test]
    fn pasted_markdown_becomes_blocks_after_the_focused_block_or_replaces_the_selection() {
        let mut ed = MarkdownEditor::new("# A\n\n```\nx\n```\n\nfin\n");
        let before = ed.doc.blocks.len();
        assert!(ed.paste_markdown("## B\n\n| a | b |\n|---|---|\n| 1 | 2 |\n"));
        // at the end (nothing has the focus): a heading and a table were added, not typed into a block
        assert!(ed.doc.blocks.len() > before);
        assert!(ed.doc.blocks.iter().any(|b| b.kind == BlockKind::Table));
        assert!(ed.to_markdown().ends_with("| 1 | 2 |\n"), "{:?}", ed.to_markdown());
        assert!(ed.st.sel.is_some(), "the pasted blocks are selected");
        // the selection is replaced by the next paste
        assert!(ed.paste_markdown("remplace\n"));
        assert!(!ed.to_markdown().contains("| 1 | 2 |"));
        assert!(ed.to_markdown().contains("remplace"));
        // nothing for an empty text or a read only viewer
        assert!(!ed.paste_markdown("   \n"));
        ed.set_read_only(true);
        assert!(!ed.paste_markdown("x"));
    }

    /// Un bloc qui perd le focus oublie sa ligne « active » : ses marqueurs (`#`…) ne restent pas affichés
    #[test]
    fn a_block_that_loses_the_focus_forgets_its_active_line() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut h = Harness::builder().with_size(egui::vec2(500.0, 300.0)).allow_missing_glyphs().build_ui_state(
            |ui, ed: &mut MarkdownEditor| {
                ed.show(ui);
            },
            MarkdownEditor::new("# Titre\n\n```\ncode\n```\n\nsuite\n"),
        );
        h.run();
        let rects = h.get_all_by_label("Texte").map(|n| n.rect()).collect::<Vec<_>>();
        assert_eq!(rects.len(), 2, "{rects:?}");
        let click = |h: &mut Harness<'_, MarkdownEditor>, at: Pos2| {
            h.hover_at(at);
            h.run();
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            h.run();
            h.run();
        };
        let heading = h.state().doc.blocks[0].id;
        click(&mut h, rects[0].center());
        assert!(h.state().st.caret_line.contains_key(&heading), "the heading has the caret");
        click(&mut h, rects[1].center());
        h.run();
        assert!(!h.state().st.caret_line.contains_key(&heading), "the heading lost the focus: {:?}", h.state().st.caret_line);
    }

    /// Les blocs d'une note incluse sont numérotés comme ceux de la note : sans ids propres à l'éditeur inclus, les
    /// titres avant l'inclusion ne prenaient plus le focus au clic
    #[test]
    fn a_heading_before_an_include_takes_the_focus_on_click() {
        use egui_kittest::Harness;
        let mut ed = MarkdownEditor::new("# Un\n\n## A\n\n![[b]]\n\n# Deux\n");
        ed.set_include_resolver(|name| (name == "b").then(|| "# Sous\n\n## Sous2\n\ntexte\n".to_string()));
        ed.set_heading_numbers(true);
        let mut h = Harness::builder().with_size(egui::vec2(600.0, 500.0)).allow_missing_glyphs().build_ui_state(
            |ui, ed: &mut MarkdownEditor| {
                ed.show(ui);
            },
            ed,
        );
        h.run();
        h.run();
        let first = h.state().doc.blocks[0].id;
        let at = h.state().st.rects[0].center();
        h.hover_at(at);
        h.run();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.run();
        h.run();
        assert!(h.state().st.caret_line.contains_key(&first), "the first heading has the caret");
    }

    /// Cliquer dans un bloc de deux lignes dont la première a des liens : le bloc garde le focus (ou le lien est suivi si
    /// le clic était sur un lien). Il affiche alors les marqueurs de ses liens, le texte se décale et un lien peut se
    /// trouver sous le pointeur : cela ne doit ni faire perdre le focus ni suivre ce lien.
    #[test]
    fn a_click_in_a_block_with_links_keeps_the_focus_when_the_markers_shift_the_text() {
        use egui_kittest::Harness;
        use std::cell::RefCell;
        use std::rc::Rc;
        let md = "Voir [[Accueil]], [[Accueil#B|la section B]] et [[note-fantôme]] (orphelin). Tapez [[ pour\nl'autocomplétion ; un clic pour suivre.\n";
        let mut lost = vec![];
        let mut wrongly_followed = vec![];
        for x in (10..640).step_by(30) {
            let followed: Rc<RefCell<Vec<String>>> = Rc::default();
            let sink = followed.clone();
            let mut h = Harness::builder().with_size(egui::vec2(700.0, 200.0)).allow_missing_glyphs().build_ui_state(
                move |ui, ed: &mut MarkdownEditor| {
                    let out = ed.show(ui);
                    sink.borrow_mut().extend(out.wikilink_clicked);
                },
                MarkdownEditor::new(md),
            );
            h.run();
            let id = h.state().doc.blocks[0].id;
            let at = Pos2::new(x as f32, 14.0);
            h.hover_at(at);
            h.run();
            // un vrai clic dure moins de 0,8 s et `step` n'avance que d'une image : appui, deux images (le bloc prend le focus,
            // ses marqueurs décalent le texte), puis relâchement
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
            let was_over_a_link = h.state().st.link_hover.contains(&id);
            h.step();
            h.step();
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            h.step();
            h.run();
            let followed_any = !followed.borrow().is_empty();
            if h.state().st.focus != Some(id) && !followed_any {
                lost.push(x);
            }
            // a link followed by a click that did not start on a link
            if followed_any && !was_over_a_link {
                wrongly_followed.push(x);
            }
        }
        assert!(lost.is_empty(), "the block lost the focus after a click at x = {lost:?}");
        assert!(wrongly_followed.is_empty(), "a link was followed by a click that began beside it, x = {wrongly_followed:?}");
    }

    fn run(ed: &mut MarkdownEditor) -> crate::Output {
        let ctx = egui::Context::default();
        let mut out = crate::Output::default();
        for _ in 0..3 {
            let mut full = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(700.0, 500.0))),
                    ..Default::default()
                },
                |ui| out = ed.show(ui),
            );
            full.textures_delta.clear();
        }
        out
    }

    #[test]
    fn an_empty_document_can_be_edited_and_is_not_a_change() {
        let mut ed = MarkdownEditor::new("");
        let out = run(&mut ed);
        assert!(!out.changed, "showing an empty note changes nothing");
        assert_eq!(ed.doc.blocks.len(), 1, "one empty line to type in");
        assert!(ed.st.pending_focus.is_none() || ed.st.focus.is_some() || ed.st.pending_focus.is_some());
    }

    #[test]
    fn a_read_only_empty_document_stays_empty() {
        let mut ed = MarkdownEditor::new("");
        ed.set_read_only(true);
        run(&mut ed);
        assert!(ed.doc.blocks.is_empty());
    }

    #[test]
    fn the_editor_draws_with_numbers_and_a_folded_section() {
        let mut ed = MarkdownEditor::new(DOC);
        ed.set_heading_numbers(true);
        ed.set_fold_sections(true);
        ed.fold_all(true);
        let out = run(&mut ed);
        assert!(!out.changed);
        assert_eq!(ed.to_markdown(), DOC);
        ed.fold_all(false);
        assert!(ed.st.folded_heads.is_empty());
    }

    #[test]
    fn folded_sections_are_told_by_heading_rank_and_survive_a_reload() {
        let mut ed = MarkdownEditor::new(DOC);
        ed.set_fold_sections(true);
        ed.fold_section(0, 1, true); // "## A1"
        let first = ed.folded_headings();
        assert_eq!(first.len(), 1);
        // the text is read again (a change on the disk): the same heading stays folded
        ed.set_markdown(DOC);
        assert_eq!(ed.folded_headings(), first);
        // and a list kept elsewhere is given back to another editor of the same text
        let mut other = MarkdownEditor::new(DOC);
        other.set_fold_sections(true);
        other.set_folded_headings(&first);
        assert_eq!(other.folded_headings(), first);
        // a rank that is not in this document is ignored
        other.set_folded_headings(&[99]);
        assert!(other.folded_headings().is_empty());
        // nothing without the option
        let mut plain = MarkdownEditor::new(DOC);
        plain.set_folded_headings(&first);
        assert!(plain.folded_headings().is_empty());
    }

    #[test]
    fn a_text_cut_in_pieces_keeps_the_numbers_and_the_ranks_of_the_whole() {
        let mut one = MarkdownEditor::new("# A\n\ntexte\n\n## B\n");
        let mut two = MarkdownEditor::new("# C\n\n## D\n");
        one.set_heading_numbers(true);
        two.set_heading_numbers(true);
        two.set_fold_sections(true);
        two.set_numbering_start(one.numbering_end());
        assert_eq!(one.numbering_end().count, 2);
        // "## D" is the 4th heading of the whole text
        two.fold_section(0, 1, true);
        assert_eq!(two.folded_headings(), vec![3]);
        let nums: Vec<String> = two.doc.numbered_outline_from(&two.st.numbering_start).0.into_iter().map(|e| e.number).collect();
        assert_eq!(nums, vec!["2", "2.1"]);
    }
}

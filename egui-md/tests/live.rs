//! Prototype WYSIWYG (`egui_md::live`) : frappe, sélection multi-lignes, listes, cases, IME, rendu.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_md::live::LiveEditor;

fn harness(md: &str) -> Harness<'static, LiveEditor> {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut LiveEditor| {
            ed.show(ui);
        },
        LiveEditor::new(md),
    );
    h.run();
    h
}

fn click(h: &mut Harness<'_, LiveEditor>, pos: Pos2) {
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
}

fn key(h: &mut Harness<'_, LiveEditor>, k: Key, m: Modifiers) {
    h.key_press_modifiers(m, k);
    h.run();
}

fn type_text(h: &mut Harness<'_, LiveEditor>, s: &str) {
    h.event(Event::Text(s.into()));
    h.run();
}

/// Focus + caret au début du document (clic en haut à gauche, puis Cmd+↑).
fn focus_start(h: &mut Harness<'_, LiveEditor>) {
    click(h, Pos2::new(300.0, 14.0));
    key(h, Key::ArrowUp, Modifiers::COMMAND);
}

#[test]
fn typing_writes_into_the_source() {
    let mut h = harness("Bonjour\n");
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::NONE);
    type_text(&mut h, " le monde");
    assert_eq!(h.state().text(), "Bonjour le monde\n");
}

#[test]
fn a_selection_crosses_paragraphs_and_headings() {
    let mut h = harness("# Titre\n\nUn paragraphe.\n\nFin.\n");
    focus_start(&mut h);
    for _ in 0..3 {
        key(&mut h, Key::ArrowDown, Modifiers::SHIFT);
    }
    assert_eq!(h.state().doc.sel.min(), 0);
    type_text(&mut h, "X");
    assert!(h.state().text().starts_with('X'), "{:?}", h.state().text());
    assert!(h.state().text().ends_with("Fin.\n"));
}

#[test]
fn enter_continues_a_list_and_leaves_it_when_empty() {
    let mut h = harness("- un\n");
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    type_text(&mut h, "deux");
    assert_eq!(h.state().text(), "- un\n- deux\n");
    key(&mut h, Key::Enter, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "- un\n- deux\n\n");
}

#[test]
fn tasks_continue_and_backspace_removes_the_marker() {
    let mut h = harness("- [ ] a\n");
    focus_start(&mut h);
    // le caret ne peut pas entrer dans le préfixe « - [ ] »
    assert_eq!(h.state().doc.sel.head, 6);
    key(&mut h, Key::End, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "- [ ] a\n- [ ] \n");
    key(&mut h, Key::Backspace, Modifiers::NONE);
    assert_eq!(h.state().text(), "- [ ] a\n\n");
}

#[test]
fn clicking_the_checkbox_toggles_the_task() {
    let mut h = harness("- [ ] à faire\n");
    // la case est dans la gouttière, à gauche du texte
    click(&mut h, Pos2::new(8.0 + 26.0 - 12.0, 16.0));
    assert_eq!(h.state().text(), "- [x] à faire\n");
}

#[test]
fn arrows_walk_through_revealed_syntax() {
    let mut h = harness("a **b** c\n");
    focus_start(&mut h);
    let mut seen = vec![h.state().doc.sel.head];
    for _ in 0..9 {
        key(&mut h, Key::ArrowRight, Modifiers::NONE);
        seen.push(h.state().doc.sel.head);
    }
    assert_eq!(seen, (0..=9).collect::<Vec<_>>());
}

#[test]
fn backspace_at_line_start_joins_paragraphs() {
    let mut h = harness("un\ndeux\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Home, Modifiers::NONE);
    key(&mut h, Key::Backspace, Modifiers::NONE);
    assert_eq!(h.state().text(), "undeux\n");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(h.state().text(), "un\ndeux\n");
}

#[test]
fn ime_composition_inserts_the_committed_text() {
    let mut h = harness("caf\n");
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::NONE);
    h.event(Event::Ime(egui::ImeEvent::Preedit { text: "´".into(), active_range_chars: None }));
    h.run();
    assert_eq!(h.state().text(), "caf´\n");
    h.event(Event::Ime(egui::ImeEvent::Commit("é".into())));
    h.run();
    assert_eq!(h.state().text(), "café\n");
}

#[test]
fn bold_shortcut_wraps_the_selection() {
    let mut h = harness("mot\n");
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::SHIFT);
    key(&mut h, Key::B, Modifiers::COMMAND);
    assert_eq!(h.state().text(), "**mot**\n");
}

const SAMPLE: &str = "# Titre principal\n\nDu **gras**, de l'*italique*, du `code` et [un lien](https://x.y).\n\n## Listes\n\n- point\n    - imbriqué\n1. un\n- [ ] à faire\n- [x] fait\n\n> Citation\n\n---\n\n```rust\nfn main() {}\n```\n";

/// Rendu sans focus : toute la syntaxe est masquée (image de référence relue à la main).
#[test]
fn snapshot_unfocused() {
    let mut h = harness(SAMPLE);
    h.run();
    h.snapshot("live_unfocused");
}

/// Caret sur la 3e ligne : la syntaxe de cette ligne seulement réapparaît.
#[test]
fn snapshot_caret_reveals_its_line() {
    let mut h = harness(SAMPLE);
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::End, Modifiers::NONE);
    for _ in 0..3 {
        key(&mut h, Key::ArrowLeft, Modifiers::NONE);
    }
    h.snapshot("live_caret");
}

/// Gros document : seules les lignes visibles sont mises en page ; la frappe reste correcte.
#[test]
fn only_visible_lines_are_laid_out() {
    let md: String = (0..5000).map(|i| format!("Ligne **{i}** avec du texte.\n")).collect();
    let mut h = harness(&md);
    h.run();
    let n = h.state().laid_out_lines();
    assert!(n > 5 && n < 100, "{n} lignes mises en page");
    focus_start(&mut h);
    type_text(&mut h, "X");
    assert!(h.state().text().starts_with("XLigne **0**"));
    assert!(h.state().laid_out_lines() < 100);
}

/// Annulation : une frappe groupée, puis Entrée qui continue la liste = deux pas.
#[test]
fn undo_steps_follow_typing_groups() {
    let mut h = harness("- a\n");
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::NONE);
    type_text(&mut h, "b");
    type_text(&mut h, "c");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "- abc\n- \n");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(h.state().text(), "- abc\n");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(h.state().text(), "- a\n");
}

/// Mesure (release) : `cargo test -p egui-md --release --test live -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_large_document() {
    let md: String = (0..20_000)
        .map(|i| match i % 10 {
            0 => format!("## Section {i}\n"),
            1 => format!("- [ ] tâche **{i}** avec un [lien](https://x.y/{i})\n"),
            2 => format!("{}. item numéroté\n", i % 7 + 1),
            _ => format!("Paragraphe {i} avec du *texte* assez long pour remplir une ligne entière de l'éditeur.\n"),
        })
        .collect();
    println!("{} Ko, {} lignes", md.len() / 1024, md.lines().count());
    let mut h = harness(&md);
    let t = std::time::Instant::now();
    h.run();
    println!("frame : {:?}", t.elapsed());
    let t = std::time::Instant::now();
    for _ in 0..20 {
        h.run();
    }
    println!("frame au repos : {:?}", t.elapsed() / 20);
    focus_start(&mut h);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        type_text(&mut h, "x");
    }
    println!("frappe : {:?} par caractère", t.elapsed() / 20);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    println!("flèche : {:?} par appui", t.elapsed() / 20);
}

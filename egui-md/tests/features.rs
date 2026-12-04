//! Tests d'interaction (egui_kittest) : note vide éditable, éditeur de propriétés qui écrit dans le frontmatter,
//! numérotation et repli des titres.

use egui::Vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_md::MarkdownEditor;

fn harness(ed: MarkdownEditor, size: Vec2) -> Harness<'static, MarkdownEditor> {
    Harness::builder().with_size(size).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        },
        ed,
    )
}

/// Une note vide : on peut cliquer dans le champ et taper, le texte tapé est le texte du document
#[test]
fn an_empty_note_can_be_typed_in() {
    let mut h = harness(MarkdownEditor::new(""), Vec2::new(500.0, 200.0));
    h.run();
    // le texte n'est pas modifié par l'affichage
    h.get_by_label("Texte").click();
    h.run();
    h.get_by_label("Texte").type_text("bonjour");
    h.run();
    h.run();
    assert_eq!(h.state().to_markdown().trim_end(), "bonjour");
}

/// Une note vide : le focus est déjà dans le champ, on tape sans cliquer
#[test]
fn an_empty_note_has_the_focus() {
    let mut h = harness(MarkdownEditor::new(""), Vec2::new(500.0, 200.0));
    h.run();
    h.run();
    h.event(egui::Event::Text("salut".into()));
    h.run();
    h.run();
    assert_eq!(h.state().to_markdown().trim_end(), "salut");
}

const NOTE: &str = "---\ntitre: Mon titre\nnote: 3\n---\n\nCorps de la note.\n";

/// L'éditeur de propriétés écrit dans le frontmatter (et seulement ses lignes), le corps est intact
#[test]
fn the_property_editor_writes_into_the_frontmatter() {
    let mut h = harness(MarkdownEditor::new(NOTE), Vec2::new(700.0, 400.0));
    h.run();
    // une valeur de texte
    let value = h.get_by_label("Valeur de la propriété");
    value.click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_label("Valeur de la propriété").type_text("Autre titre");
    h.run();
    h.run();
    assert_eq!(h.state().to_markdown(), "---\ntitre: Autre titre\nnote: 3\n---\n\nCorps de la note.\n");
    // un nombre
    h.get_by_label("Valeur numérique").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.get_by_label("Valeur numérique").type_text("12,5");
    h.run();
    h.run();
    assert_eq!(h.state().to_markdown(), "---\ntitre: Autre titre\nnote: 12.5\n---\n\nCorps de la note.\n");
}

/// Ajouter une propriété : son nom, Entrée
#[test]
fn a_new_property_is_added_to_the_frontmatter() {
    let mut h = harness(MarkdownEditor::new(NOTE), Vec2::new(700.0, 400.0));
    h.run();
    h.get_by_label("Nouvelle propriété").click();
    h.run();
    h.get_by_label("Nouvelle propriété").type_text("auteur");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.run();
    let md = h.state().to_markdown();
    assert!(md.starts_with("---\ntitre: Mon titre\nnote: 3\nauteur:"), "{md:?}");
    assert!(md.ends_with("---\n\nCorps de la note.\n"), "{md:?}");
}

/// Une note sans frontmatter : l'éditeur de propriétés n'existe pas, le texte n'est pas touché
#[test]
fn numbers_and_folds_do_not_change_the_markdown() {
    let doc = "# A\n\ntexte\n\n## B\n\nsuite\n\n# C\n\nfin\n";
    let mut ed = MarkdownEditor::new(doc);
    ed.set_heading_numbers(true);
    ed.set_fold_sections(true);
    let mut h = harness(ed, Vec2::new(700.0, 500.0));
    h.run();
    h.state_mut().fold_all(true);
    h.run();
    h.run();
    assert_eq!(h.state().to_markdown(), doc);
}

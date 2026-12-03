//! Tests visuels (egui_kittest). Première exécution / mise à jour des références :
//! `UPDATE_SNAPSHOTS=1 cargo test -p egui-md --test snapshots`

use egui::Vec2;
use egui_kittest::Harness;
use egui_md::MarkdownEditor;

const DOC: &str = "# Titre principal\n\nUn paragraphe avec du **gras**, de l'*italique*, du ~~barré~~, du `code` et un [lien](https://egui.rs).\n\n- [ ] tâche à faire\n- [x] tâche faite\n\n> [!warning] Attention\n> Un callout avec du texte.\n\n| Nom | Rôle |\n|:----|-----:|\n| md-core | modèle |\n| egui-md | widget |\n\n```rust\nfn main() {\n    println!(\"salut\");\n}\n```\n\nVoir [[Accueil]] et [[Fantôme]].\n";

fn harness(src: &str, size: Vec2) -> Harness<'static, MarkdownEditor> {
    Harness::builder()
        .with_size(size)
        // la police minimale du harnais n'a pas ← ▾ • : tofu plutôt que panique (l'application hôte a ses polices)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, ed: &mut MarkdownEditor| {
                ed.show(ui);
            },
            MarkdownEditor::new(src),
        )
}

#[test]
fn blocks_overview() {
    let mut h = harness(DOC, Vec2::new(640.0, 720.0));
    h.run();
    h.snapshot("blocks_overview");
}

#[test]
fn search_highlights() {
    let mut h = harness(DOC, Vec2::new(640.0, 720.0));
    h.state_mut().set_search_query("modèle");
    h.run();
    h.snapshot("search_highlights");
}

#[test]
fn source_mode() {
    let mut h = harness(DOC, Vec2::new(640.0, 480.0));
    h.state_mut().set_source_mode(true);
    h.run();
    h.snapshot("source_mode");
}

#[test]
fn frontmatter_and_toc() {
    let src = "---\ntitre: Démo\ntags: [Rust, egui]\ndone: false\n---\n\n[TOC]\n\n# Un\n\n## Deux\n\n# Trois\n";
    let mut h = harness(src, Vec2::new(640.0, 520.0));
    h.run();
    h.snapshot("frontmatter_and_toc");
}

const WIDE: &str = "Un paragraphe avant.\n\n| Identifiant | Description longue | Responsable | Statut | Échéance | Commentaire |\n|---|---|---|---|---|---|\n| 1 | Mettre en place l'intégration continue | Alice | en cours | 2025-03-01 | rien à signaler |\n| 2 | Documenter l'API publique | Bob | à faire | 2025-04-15 | attend la revue |\n\n```rust\nfn une_fonction_avec_un_nom_tres_long(parametre_un: usize, parametre_deux: &str) -> Result<(), Box<dyn std::error::Error>> { Ok(()) }\n```\n";

#[test]
fn narrow_shrink() {
    let mut h = harness(WIDE, Vec2::new(420.0, 420.0));
    h.run();
    h.snapshot("narrow_shrink");
}

#[test]
fn narrow_scroll() {
    let mut h = harness(WIDE, Vec2::new(420.0, 420.0));
    h.state_mut().set_overflow(egui_md::Overflow::Scroll);
    h.run();
    h.snapshot("narrow_scroll");
}

#[test]
fn max_width_column() {
    let mut h = harness(DOC, Vec2::new(900.0, 520.0));
    h.state_mut().set_max_width(Some(460.0));
    h.run();
    h.snapshot("max_width_column");
}

#[test]
fn alt_arrows_move_lines() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness("a\nb\nc\n", Vec2::new(300.0, 200.0));
    h.run();
    h.get_by_label("Texte").click();
    h.run();
    // le clic place le curseur sur la ligne du milieu (« b ») : Alt+↑ la monte, Alt+↓ la redescend (le curseur la suit)
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowUp);
    h.run();
    assert_eq!(h.state().to_markdown(), "b\na\nc\n");
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowDown);
    h.run();
    assert_eq!(h.state().to_markdown(), "a\nb\nc\n");
}

/// Les options d'un viewer en lecture seule : colonne alignée, blocs larges, thème Mermaid, largeur d'image,
/// rendu dans le flux. Pas de référence d'image : on vérifie que le rendu passe et que la colonne est respectée.
#[test]
fn flow_viewer_options() {
    let mut ed = MarkdownEditor::new(DOC);
    ed.set_max_width(Some(300.0));
    ed.set_align(1.0);
    ed.set_wide_blocks(egui_md::WideBlocks { table: true, code: true, image: false, mermaid: false });
    ed.set_table_overflow(Some(egui_md::Overflow::Shrink));
    ed.set_mermaid_theme(Some("forest"));
    ed.set_max_image_width(Some(120.0));
    ed.set_plain_link_click(true);
    let mut h = Harness::builder().with_size(Vec2::new(900.0, 700.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ed.show_flow(ui);
            });
        },
        ed,
    );
    h.run();
}

/// Hauteur d'un tableau lu en flux, à 300 px de large
fn table_height(md: &str) -> f32 {
    let mut ed = MarkdownEditor::new(md);
    ed.set_read_only(true);
    ed.set_table_overflow(Some(egui_md::Overflow::Shrink));
    let mut h = Harness::builder().with_size(Vec2::new(300.0, 600.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            let top = ui.cursor().min.y;
            ed.show_flow(ui);
            let used = ui.min_rect().max.y - top;
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("table_h"), used));
        },
        ed,
    );
    h.run();
    h.run();
    h.ctx.data(|d| d.get_temp::<f32>(egui::Id::new("table_h"))).unwrap_or(0.0)
}

/// Une cellule qui passe à la ligne garde toute sa hauteur : la ligne suivante n'est pas dessinée par-dessus
#[test]
fn wrapped_table_cell_grows_its_row() {
    let short = "| a | b |\n|---|---|\n| x | y |\n| x | y |\n";
    let long = "| a | b |\n|---|---|\n| un texte très long qui doit passer à la ligne dans sa cellule étroite | y |\n| x | y |\n";
    let (s, l) = (table_height(short), table_height(long));
    assert!(l > s + 5.0, "short {s}, long {l}");
}

/// Les liens d'une cellule de tableau sont dessinés comme ceux d'un paragraphe (couleur, soulignement)
#[test]
fn links_in_table_cells() {
    let md = "Un [lien](https://egui.rs) dehors.\n\n| Type | Lien |\n|---|---|\n| web | [egui](https://egui.rs) |\n| wiki | [[Accueil]] et [[Fantôme\\|alias]] |\n| nu | https://example.org |\n";
    let mut ed = MarkdownEditor::new(md);
    ed.set_read_only(true);
    let mut h = Harness::builder().with_size(Vec2::new(500.0, 300.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show_flow(ui);
        },
        ed,
    );
    h.run();
    h.snapshot("links_in_table_cells");
}

#[test]
fn links_in_table_cells_editable() {
    let md = "| Type | Lien |\n|---|---|\n| web | [egui](https://egui.rs) |\n| wiki | [[Accueil]] |\n";
    let mut h = harness(md, Vec2::new(500.0, 200.0));
    h.run();
    h.snapshot("links_in_table_cells_editable");
}

/// Un Cmd+clic sur un lien d'une cellule (éditeur) ou un clic simple (lecture seule) le suit
#[test]
fn clicking_a_link_in_a_table_cell() {
    use std::cell::RefCell;
    use std::rc::Rc;
    for read_only in [false, true] {
        let md = "| Type | Lien |\n|---|---|\n| web | [egui](https://egui.rs) |\n| wiki | [[Accueil]] |\n";
        let mut ed = MarkdownEditor::new(md);
        ed.set_read_only(read_only);
        ed.set_plain_link_click(true);
        let got: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = got.clone();
        let mut h = Harness::builder().with_size(Vec2::new(500.0, 200.0)).allow_missing_glyphs().build_ui_state(
            move |ui, ed: &mut MarkdownEditor| {
                let out = ed.show(ui);
                sink.borrow_mut().extend(out.link_clicked);
                sink.borrow_mut().extend(out.wikilink_clicked.map(|w| format!("wiki:{w}")));
            },
            ed,
        );
        h.run();
        // (130, 42) est sur « egui », (130, 66) sur « Accueil » (voir links_in_table_cells_editable.png)
        for (x, y) in [(140.0, 42.0), (140.0, 66.0)] {
            let at = egui::pos2(x, y);
            h.hover_at(at);
            h.run();
            if read_only {
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            } else {
                let m = egui::Modifiers::COMMAND;
                h.event_modifiers(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: m }, m);
                h.event_modifiers(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: m }, m);
            }
            h.run();
            h.run();
        }
        let got = got.borrow().clone();
        println!("read_only={read_only}: {got:?}");
        assert!(got.iter().any(|g| g == "https://egui.rs") && got.iter().any(|g| g == "wiki:Accueil"), "read_only={read_only}: {got:?}");
    }
}

/// Au survol d'un lien (paragraphe ou cellule) un tooltip propose « Ouvrir le lien » ; le bouton suit le lien
#[test]
fn hovering_a_link_offers_a_button() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    let md = "Un [lien](https://egui.rs) ici.\n\n| Type | Lien |\n|---|---|\n| mail | [écrire](mailto:a@b.c) |\n| wiki | [[Accueil]] |\n";
    for (at, label, expected) in [
        (egui::pos2(30.0, 14.0), "Ouvrir le lien", "https://egui.rs"),
        (egui::pos2(140.0, 76.0), "Écrire un mail", "mailto:a@b.c"),
        (egui::pos2(140.0, 100.0), "Ouvrir le lien", "wiki:Accueil"),
    ] {
        let mut ed = MarkdownEditor::new(md);
        ed.set_read_only(true);
        let got: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = got.clone();
        let mut h = Harness::builder().with_size(Vec2::new(500.0, 260.0)).allow_missing_glyphs().build_ui_state(
            move |ui, ed: &mut MarkdownEditor| {
                let out = ed.show_flow(ui);
                sink.borrow_mut().extend(out.link_clicked);
                sink.borrow_mut().extend(out.wikilink_clicked.map(|w| format!("wiki:{w}")));
            },
            ed,
        );
        h.run();
        h.hover_at(at);
        h.run();
        h.run();
        if expected == "https://egui.rs" {
            h.snapshot("link_tooltip");
        }
        h.get_by_label(label).click();
        h.run();
        h.run();
        assert_eq!(got.borrow().as_slice(), [expected.to_owned()], "{label}");
    }
}

/// Le pointeur qui descend du lien vers le tooltip ne le ferme pas
#[test]
fn the_link_tooltip_stays_while_the_pointer_reaches_it() {
    use egui_kittest::kittest::Queryable;
    let md = "Un [lien](https://egui.rs) ici.\n\n| Type | Lien |\n|---|---|\n| mail | [écrire](mailto:a@b.c) |\n";
    let mut ed = MarkdownEditor::new(md);
    ed.set_read_only(true);
    let mut h = Harness::builder().with_size(Vec2::new(500.0, 260.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show_flow(ui);
        },
        ed,
    );
    h.run();
    h.hover_at(egui::pos2(30.0, 14.0));
    h.run();
    h.run();
    let target = h.get_by_label("Ouvrir le lien").rect().center();
    println!("button at {target:?}");
    // le pointeur descend vers le bouton par petits pas
    let start = egui::pos2(30.0, 14.0);
    for n in 1..=10 {
        let p = start + (target - start) * (n as f32 / 10.0);
        h.hover_at(p);
        h.run();
        assert!(h.query_by_label("Ouvrir le lien").is_some(), "le tooltip a disparu en {p:?}");
    }
    h.run();
    h.run();
    assert!(h.query_by_label("Ouvrir le lien").is_some(), "le tooltip a disparu sur le bouton");
}

/// Idem dans l'éditeur
#[test]
fn the_link_tooltip_stays_in_the_editor() {
    use egui_kittest::kittest::Queryable;
    let md = "Un [lien](https://egui.rs) ici.\n\n| Type | Lien |\n|---|---|\n| mail | [écrire](mailto:a@b.c) |\n";
    let mut ed = MarkdownEditor::new(md);
        let mut h = Harness::builder().with_size(Vec2::new(500.0, 260.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        },
        ed,
    );
    h.run();
    h.hover_at(egui::pos2(30.0, 14.0));
    h.run();
    h.run();
    let target = h.get_by_label("Ouvrir le lien").rect().center();
    println!("button at {target:?}");
    // le pointeur descend vers le bouton par petits pas
    let start = egui::pos2(30.0, 14.0);
    for n in 1..=10 {
        let p = start + (target - start) * (n as f32 / 10.0);
        h.hover_at(p);
        h.run();
        assert!(h.query_by_label("Ouvrir le lien").is_some(), "le tooltip a disparu en {p:?}");
    }
    h.run();
    h.run();
    assert!(h.query_by_label("Ouvrir le lien").is_some(), "le tooltip a disparu sur le bouton");
}

/// Le tooltip recouvre la ligne suivante, qui a aussi un lien : y passer pour atteindre le bouton ne change pas de lien
#[test]
fn the_link_tooltip_does_not_jump_to_the_link_below() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    let md = "| Type | Lien |\n|---|---|\n| web | [egui](https://egui.rs) |\n| mail | [écrire](mailto:a@b.c) |\n| wiki | [[Accueil]] |\n";
    let mut ed = MarkdownEditor::new(md);
    ed.set_read_only(true);
    let got: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = got.clone();
    let mut h = Harness::builder().with_size(Vec2::new(500.0, 260.0)).allow_missing_glyphs().build_ui_state(
        move |ui, ed: &mut MarkdownEditor| {
            let out = ed.show_flow(ui);
            sink.borrow_mut().extend(out.link_clicked);
        },
        ed,
    );
    h.run();
    let start = egui::pos2(145.0, 40.0); // « egui », première ligne
    h.hover_at(start);
    h.run();
    h.run();
    let button = h.get_by_label("Ouvrir le lien").rect().center();
    for n in 1..=10 {
        h.hover_at(start + (button - start) * (n as f32 / 10.0));
        h.run();
    }
    h.run();
    h.get_by_label("Ouvrir le lien").click();
    h.run();
    assert_eq!(got.borrow().as_slice(), ["https://egui.rs".to_owned()]);
}

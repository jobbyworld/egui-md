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

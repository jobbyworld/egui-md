//! Prototype WYSIWYG (`egui_md::live`) : frappe, sélection multi-lignes, listes, cases, IME, rendu.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_md::MarkdownEditor;

fn harness(md: &str) -> Harness<'static, MarkdownEditor> {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        },
        MarkdownEditor::new(md),
    );
    h.run();
    h
}

fn click(h: &mut Harness<'_, MarkdownEditor>, pos: Pos2) {
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
}

fn key(h: &mut Harness<'_, MarkdownEditor>, k: Key, m: Modifiers) {
    h.key_press_modifiers(m, k);
    h.run();
}

fn type_text(h: &mut Harness<'_, MarkdownEditor>, s: &str) {
    h.event(Event::Text(s.into()));
    h.run();
}

/// Focus + caret au début du document (clic en haut à gauche, puis Cmd+↑).
fn focus_start(h: &mut Harness<'_, MarkdownEditor>) {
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
fn obsidian_task_states_and_done_date() {
    let mut h = harness("- [/] en cours 📅 2026-12-01\n- [-] annulée\n");
    h.state_mut().set_task_tracking(true);
    h.state_mut().set_today(Some("2026-12-14"));
    h.run();
    let t = h.state_mut().tasks();
    assert_eq!((t[0].status, t[0].text.as_str(), t[0].due()), ('/', "en cours", Some("2026-12-01")));
    assert!(t[0].is_overdue("2026-12-14"));
    // un clic : en cours → faite, datée
    click(&mut h, Pos2::new(8.0 + 26.0 - 12.0, 16.0));
    assert_eq!(h.state().text(), "- [x] en cours 📅 2026-12-01 ✅ 2026-12-14\n- [-] annulée\n");
    // clic droit sur la 2e case, puis « En cours » dans le menu
    let pos = Pos2::new(8.0 + 26.0 - 12.0, 16.0 + 24.0);
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
    h.get_by_label("En cours").click();
    h.run();
    assert_eq!(h.state().text(), "- [x] en cours 📅 2026-12-01 ✅ 2026-12-14\n- [/] annulée\n");
}

#[test]
fn todo_block_toggles_and_goes_to_the_task() {
    let mut h = harness("# Actions\n\n[todo]\n\n## Projet\n\n- [ ] écrire 🆔 w1\n- [ ] relire ⛔ w1\n- [x] lancer\n");
    h.state_mut().set_today(Some("2026-12-14"));
    h.run();
    // le bloc ne montre que les tâches ouvertes
    assert!(h.query_by_label("Case : lancer").is_none());
    h.get_by_label("Case : écrire").click();
    h.run();
    assert!(h.state().text().contains("- [x] écrire 🆔 w1"), "{}", h.state().text());
    h.run();
    // « relire » n'est plus bloquée ; un clic sur son texte met le caret au bout de sa ligne
    h.get_by_label("relire").click();
    h.run();
    h.run();
    let t = h.state().text().to_string();
    let end = t.find("relire ⛔ w1").unwrap() + "relire ⛔ w1".len();
    assert_eq!(h.state().doc.sel.head, end);
}

#[test]
fn snapshot_todo_block() {
    let mut h = harness("[todo]\n\n- [ ] écrire 🆔 w1 📅 2026-12-01\n- [/] relire ⛔ w1 📅 2027-01-10\n- [x] lancer\n\n[done]\n");
    h.state_mut().set_today(Some("2026-12-14"));
    h.run();
    h.snapshot("live_todo_block");
}

#[test]
fn snapshot_obsidian_tasks() {
    let mut h = harness("- [ ] à faire ⏫ 📅 2026-12-01 #travail\n- [/] en cours 🔼 📅 2026-12-14\n- [ ] plus tard 🔁 every week ⏳ 2027-01-04\n- [?] question 🔽\n- [>] reportée [due:: 2027-03-01]\n- [!] importante\n- [-] annulée ❌ 2026-12-12\n- [x] faite ✅ 2026-12-09\n");
    h.state_mut().set_today(Some("2026-12-14"));
    h.run();
    h.snapshot("live_obsidian_tasks");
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

/// Mesure (release) : `cargo test -p egui-md --release --test editor -- --ignored --nocapture`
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

// ------------------------------------------------------------------ phase 2

struct Exists(&'static str);

impl egui_md::WikiHost for Exists {
    fn exists(&self, t: &str) -> Option<bool> {
        Some(t == self.0)
    }
}

struct S {
    ed: MarkdownEditor,
    link: Option<String>,
    wiki: Option<String>,
    mention: Option<String>,
}

fn harness2(ed: MarkdownEditor) -> Harness<'static, S> {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut S| {
            let o = s.ed.show(ui);
            if o.link_clicked.is_some() {
                s.link = o.link_clicked;
            }
            if o.wikilink_clicked.is_some() {
                s.wiki = o.wikilink_clicked;
            }
            if o.mention_clicked.is_some() {
                s.mention = o.mention_clicked;
            }
        },
        S { ed, link: None, wiki: None, mention: None },
    );
    h.run();
    h
}

fn click2(h: &mut Harness<'_, S>, pos: Pos2, m: Modifiers) {
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: m });
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: m });
    h.run();
}

#[test]
fn plain_link_click_follows_links() {
    let mut ed = MarkdownEditor::new("[lien](https://x.y) et du texte\n");
    ed.set_plain_link_click(true);
    let mut h = harness2(ed);
    click2(&mut h, Pos2::new(14.0, 14.0), Modifiers::NONE);
    assert_eq!(h.state().link.as_deref(), Some("https://x.y"));
}

#[test]
fn clicking_a_mention_reports_the_person() {
    let mut ed = MarkdownEditor::new("@[Jean Dupont : relire] et @joachim\n");
    ed.set_plain_link_click(true);
    let mut h = harness2(ed);
    click2(&mut h, Pos2::new(20.0, 14.0), Modifiers::NONE);
    assert_eq!(h.state().mention.as_deref(), Some("Jean Dupont"));
    assert!(h.state().link.is_none());
    let m = h.state_mut().ed.mentions();
    assert_eq!((m[0].action.as_deref(), m[1].name.as_str()), (Some("relire"), "joachim"));
}

struct People;
impl egui_md::WikiHost for People {
    fn suggest_mentions(&self, _q: &str) -> Vec<String> {
        vec!["Jean Dupont".into(), "Léa".into()]
    }
}

#[test]
fn mention_completion_offers_known_people() {
    let mut h = harness("Déjà vu : @joachim.\n\n");
    h.state_mut().set_wikilink_host(People);
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    // un nom avec espace s'insère en @[…]
    type_text(&mut h, "@jea");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "Déjà vu : @joachim.\n\n@[Jean Dupont] ");
    // un nom déjà mentionné dans le texte
    type_text(&mut h, "et @jo");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "Déjà vu : @joachim.\n\n@[Jean Dupont] et @joachim ");
    // pas de menu dans une adresse
    type_text(&mut h, "x@jo");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.state().text().ends_with("x@jo\n"), "{:?}", h.state().text());
}

#[test]
fn snapshot_mentions() {
    let mut h = harness("Réunion avec @joachim et @[Jean Dupont].\n\n- [ ] Rapport @[Léa : relire le chapitre 2] 📅 2026-12-20\n- [ ] Écrire à jean@exemple.fr, pas une mention\n\n[todo @[Léa]]\n");
    h.run();
    h.snapshot("live_mentions");
}

#[test]
fn mention_block_groups_filters_and_clicks() {
    let md = "[mention @[Jean Dupont] todo]\n\nRéunion avec @[Jean Dupont].\n\n- [ ] Écrire @[Jean Dupont : brouillon]\n- [x] Lire @[jean dupont]\n- [ ] Voir @léa\n";
    let mut h = harness(md);
    h.run();
    // tâches ouvertes de Jean seulement
    assert!(h.query_by_label("Case : Écrire @[Jean Dupont : brouillon]").is_some());
    assert!(h.query_by_label("Case : Lire @[jean dupont]").is_none());
    assert!(h.query_by_label("Case : Voir @léa").is_none());
    h.get_by_label("Case : Écrire @[Jean Dupont : brouillon]").click();
    h.run();
    assert!(h.state().text().contains("- [x] Écrire"), "{}", h.state().text());
    // les mentions de la ligne du bloc ne comptent pas
    assert_eq!(h.state_mut().mentions().len(), 4);
}

#[test]
fn snapshot_mention_block() {
    let md = "[mention]\n\nRéunion avec @joachim et @[Jean Dupont].\n\n- [ ] Budget @joachim 📅 2026-12-18\n- [/] Maquette @[Jean Dupont : valider les couleurs]\n- [x] Contrat @[Jean Dupont : signer]\n";
    let mut h = harness(md);
    h.run();
    h.snapshot("live_mention_block");
}

#[test]
fn todo_block_filters_by_person() {
    let mut h = harness("[todo @[Jean Dupont]]\n\n- [ ] écrire @[Jean Dupont : brouillon]\n- [ ] relire @joachim\n");
    h.run();
    assert!(h.query_by_label("Case : écrire @[Jean Dupont : brouillon]").is_some());
    assert!(h.query_by_label("Case : relire @joachim").is_none());
}

#[test]
fn cmd_click_follows_a_wikilink_plain_click_edits() {
    let mut ed = MarkdownEditor::new("[[note#sec|alias]] suite\n");
    ed.set_plain_link_click(false);
    ed.set_wikilink_host(Exists("note#sec"));
    let mut h = harness2(ed);
    click2(&mut h, Pos2::new(14.0, 14.0), Modifiers::NONE);
    assert!(h.state().wiki.is_none());
    // le clic simple place le caret : la syntaxe du lien est révélée
    click2(&mut h, Pos2::new(400.0, 300.0), Modifiers::NONE);
    click2(&mut h, Pos2::new(14.0, 14.0), Modifiers::COMMAND);
    assert_eq!(h.state().wiki.as_deref(), Some("note#sec"));
}

const DOC: &str = "# Intro\n\nVoir [le site](https://ex.com) et ==important==.\n\n## Détails\n\n### Sous-partie\n\n# Annexe\n";

#[test]
fn static_render_returns_headings_and_links() {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 500.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut (MarkdownEditor, Option<egui_md::StaticLayout>)| {
            s.1 = Some(s.0.show_static(ui));
        },
        (
            {
                let mut e = MarkdownEditor::new(DOC);
                e.set_heading_numbers(true);
                e
            },
            None,
        ),
    );
    h.run();
    let st = h.state().1.clone().unwrap();
    let hs: Vec<_> = st.headings.iter().map(|x| (x.level, x.text.as_str())).collect();
    assert_eq!(hs, [(1, "Intro"), (2, "Détails"), (3, "Sous-partie"), (1, "Annexe")]);
    // le numéro affiché, à part du texte (la table des matières du PDF le met devant)
    let ns: Vec<_> = st.headings.iter().map(|x| x.number.as_str()).collect();
    assert_eq!(ns, ["1", "1.1", "1.1.1", "2"]);
    assert!(st.headings.windows(2).all(|w| w[0].y < w[1].y));
    assert_eq!(st.links.len(), 1);
    assert_eq!(st.links[0].url, "https://ex.com");
    assert!(st.links[0].rect.width() > 20.0);
    assert!(st.height > 100.0);
    h.snapshot("live_static_numbered");
}

/// `show_static` (the read-only rendering of finder-rs, which finds a link by the rectangles of `StaticLayout::links`)
/// lists the links of a paragraph AND those of the cells of a table, in the column finder-rs uses (820 wide, centered)
#[test]
fn static_render_lists_the_links_of_table_cells() {
    let md = "Un [lien](https://ex.com/p) dans un paragraphe.

| a | b |
|---|---|
| [lien](https://ex.com/t) | https://ex.org |
";
    let mut h = Harness::builder().with_size(Vec2::new(1000.0, 600.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut (MarkdownEditor, Option<egui_md::StaticLayout>)| {
            s.1 = Some(s.0.show_static(ui));
        },
        (
            {
                let mut e = MarkdownEditor::new(md);
                e.set_max_width(Some(820.0));
                e.set_align(0.5);
                e
            },
            None,
        ),
    );
    h.run();
    h.run();
    let st = h.state().1.clone().unwrap();
    let urls: Vec<&str> = st.links.iter().map(|l| l.url.as_str()).collect();
    println!("links: {:?}", st.links.iter().map(|l| (l.url.as_str(), l.rect)).collect::<Vec<_>>());
    assert!(urls.contains(&"https://ex.com/p"), "paragraph link missing: {urls:?}");
    assert!(urls.contains(&"https://ex.com/t"), "table cell link missing: {urls:?}");
    assert!(urls.contains(&"https://ex.org"), "table cell bare url missing: {urls:?}");
    assert!(st.links.iter().all(|l| l.rect.width() > 5.0 && l.rect.height() > 5.0));
}

#[test]
fn alt_arrows_move_the_selected_lines() {
    let mut h = harness("- un\n- deux\n- trois\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::SHIFT);
    key(&mut h, Key::ArrowUp, Modifiers::ALT);
    assert_eq!(h.state().text(), "- deux\n- trois\n- un\n");
    key(&mut h, Key::ArrowDown, Modifiers::ALT);
    assert_eq!(h.state().text(), "- un\n- deux\n- trois\n");
}

// ------------------------------------------------------------------ phase 3

const WIDGETS: &str = "## Widgets\n\n> [!warning] Attention\n> Un callout avec du **gras**.\n\n> [!tip]-\n> replié\n\n| Colonne | Valeur |\n|:--|--:|\n| **a** | 1 |\n| `b` | 22 |\n\n```rust\nfn main() { let x = 1; }\n```\n\n![[incluse#Partie]]\n\nfin\n";

fn widgets_editor() -> MarkdownEditor {
    let mut e = MarkdownEditor::new(WIDGETS);
    e.set_include_resolver(|n| (n == "incluse").then(|| "# Titre\n\n## Partie\n\nTexte **inclus**.\n\n## Autre\n\nnon\n".to_string()));
    e
}

/// Rendu statique des widgets (callouts, table, code coloré, inclusion) : deux passes, la 2e connaît
/// les hauteurs mesurées.
#[test]
fn snapshot_static_widgets() {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 560.0)).allow_missing_glyphs().build_ui_state(
        |ui, e: &mut MarkdownEditor| {
            e.show_static(ui);
        },
        widgets_editor(),
    );
    h.run();
    h.run();
    h.snapshot("live_static_widgets");
}

/// Caret dans la table : sa source réapparaît ; hors de la table, la grille revient.
#[test]
fn caret_in_a_table_reveals_its_source() {
    let mut h = harness("x\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
    focus_start(&mut h);
    h.run();
    let n = h.state().laid_out_lines();
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    type_text(&mut h, "Z");
    assert!(h.state().text().contains("Z| a | b |"), "{:?}", h.state().text());
    let _ = n;
}

#[test]
fn table_cells_are_edited_in_place() {
    let mut h = harness("| Nom | Qté |\n|---|--:|\n| pomme | 3 |\n\nAprès\n");
    // la table est en haut : clic dans la cellule d'en-tête « Nom » (marge du widget : 6 px)
    click(&mut h, Pos2::new(30.0, 18.0));
    h.run();
    h.event(Event::Text("Z".into()));
    h.run();
    h.run();
    let t = h.state().text().to_string();
    assert!(t.starts_with("| NomZ"), "{t:?}");
    assert!(t.ends_with("\n\nAprès\n"), "la table seule est réécrite : {t:?}");
    // Tab jusqu'à la dernière cellule puis encore Tab : une ligne est ajoutée
    let rows = |s: &str| s.lines().filter(|l| l.starts_with('|')).count();
    let before = rows(&t);
    for _ in 0..4 {
        h.key_press(Key::Tab);
        h.run();
        h.run();
    }
    assert_eq!(rows(h.state().text()), before + 1, "{:?}", h.state().text());
    h.event(Event::Text("kiwi".into()));
    h.run();
    h.run();
    assert!(h.state().text().contains("| kiwi"), "{:?}", h.state().text());
    // Échap : sortie, le caret revient dans le texte après la table
    h.key_press(Key::Escape);
    h.run();
    h.run();
    type_text(&mut h, "!");
    assert!(h.state().text().contains("\n!"), "{:?}", h.state().text());
    // Cmd+Z défait « ! », puis la table revient à l'original en peu de pas
    for _ in 0..4 {
        key(&mut h, Key::Z, Modifiers::COMMAND);
    }
    assert_eq!(h.state().text(), "| Nom | Qté |\n|---|--:|\n| pomme | 3 |\n\nAprès\n");
}

#[test]
fn the_cursor_is_a_hand_over_a_checkbox() {
    let mut h = harness("- [ ] tâche\n");
    h.event(Event::PointerMoved(Pos2::new(8.0 + 26.0 - 12.0, 16.0)));
    h.run();
    assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::PointingHand);
    h.event(Event::PointerMoved(Pos2::new(120.0, 16.0)));
    h.run();
    assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::Text);
}

/// Note incluse sous un titre : titres décalés, numérotation continuée, titres remontés dans le rendu statique.
#[test]
fn included_notes_continue_the_numbering() {
    let mut e = MarkdownEditor::new("# Un\n\n## Deux\n\n![[inc]]\n\n## Trois\n");
    e.set_heading_numbers(true);
    e.set_include_resolver(|n| (n == "inc").then(|| "# A\n\ntexte\n\n## B\n".to_string()));
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut (MarkdownEditor, Option<egui_md::StaticLayout>)| {
            s.1 = Some(s.0.show_static(ui));
        },
        (e, None),
    );
    h.run();
    h.run();
    let st = h.state().1.clone().unwrap();
    let hs: Vec<_> = st.headings.iter().map(|x| (x.level, x.text.as_str())).collect();
    assert_eq!(hs, [(1, "Un"), (2, "Deux"), (3, "A"), (4, "B"), (2, "Trois")]);
    h.snapshot("live_include_numbering");
}

const NOTE: &str = "---\ntitre: Mon titre\nnote: 3\n---\n\nCorps de la note.\n";

/// Le panneau des propriétés écrit dans le frontmatter, et seulement dans ses lignes.
#[test]
fn the_property_panel_writes_into_the_frontmatter() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness(NOTE);
    h.run();
    h.get_by_label("Valeur de la propriété").click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_label("Valeur de la propriété").type_text("Autre titre");
    h.run();
    h.run();
    assert_eq!(h.state().text(), "---\ntitre: Autre titre\nnote: 3\n---\n\nCorps de la note.\n");
}

/// Rendu statique (PDF) : le frontmatter n'apparaît pas ; flèche ↑ depuis le corps : la source YAML réapparaît.
#[test]
fn frontmatter_hidden_in_static_render_and_revealed_by_the_caret() {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 300.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut (MarkdownEditor, f32)| {
            s.1 = s.0.show_static(ui).height;
        },
        (MarkdownEditor::new(NOTE), 0.0),
    );
    h.run();
    h.run();
    assert!(h.state().1 < 60.0, "hauteur {}", h.state().1);

    // corps assez long pour cliquer dedans, sous le panneau
    let long = format!("{NOTE}{}", "ligne\n".repeat(30));
    let mut h = harness(&long);
    click(&mut h, Pos2::new(300.0, 400.0));
    key(&mut h, Key::ArrowUp, Modifiers::COMMAND);
    // Cmd+↑ : début du document = dans le frontmatter, sa source réapparaît
    type_text(&mut h, "#");
    assert!(h.state().text().starts_with("#---\n"), "{:?}", &h.state().text()[..40]);
}

// ------------------------------------------------------------------ API de finder-rs

struct Notes;

impl egui_md::WikiHost for Notes {
    fn exists(&self, t: &str) -> Option<bool> {
        Some(t == "Autre note")
    }
    fn suggest(&self, q: &str) -> Vec<String> {
        ["Autre note", "Journal"].iter().filter(|n| n.to_lowercase().starts_with(&q.to_lowercase())).map(|s| s.to_string()).collect()
    }
}

#[test]
fn wiki_completion_inserts_the_target() {
    let mut ed = MarkdownEditor::new("voir \n");
    ed.set_wikilink_host(Notes);
    let mut h = harness(ed.text());
    h.state_mut().set_wikilink_host(Notes);
    focus_start(&mut h);
    key(&mut h, Key::End, Modifiers::NONE);
    type_text(&mut h, "[[au");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "voir [[Autre note]]\n");
    // Échap ferme le menu : Entrée fait alors un saut de ligne
    type_text(&mut h, " [[jo");
    h.run();
    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().text(), "voir [[Autre note]] [[jo\n\n");
}

#[test]
fn sections_fold_and_unfold() {
    let md = "# Un\n\ntexte un\n\n## Sous\n\ntexte sous\n\n# Deux\n\ntexte deux\n";
    let mut h = harness(md);
    h.state_mut().set_fold_sections(true);
    h.run();
    assert_eq!(h.state().heading_count(), 3);
    let full = h.state().toc_items();
    assert_eq!(full.iter().map(|t| t.number.as_str()).collect::<Vec<_>>(), ["1", "1.1", "2"]);
    assert_eq!(full.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Un", "Sous", "Deux"]);
    // replier « Un » : « Deux » remonte
    h.state_mut().set_folded_headings(&[0]);
    h.run();
    h.run();
    let folded = h.state().toc_items();
    assert_eq!(h.state().folded_headings(), vec![0]);
    assert!(folded[2].y < full[2].y - 20.0, "{} vs {}", folded[2].y, full[2].y);
    // le caret qui entre dans la section repliée la déplie
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    h.run();
    assert!(h.state().folded_headings().is_empty());
}

#[test]
fn content_column_is_limited_and_centered() {
    let mut h = harness("Un texte.\n");
    h.state_mut().set_max_width(Some(200.0));
    h.run();
    h.run();
    // un clic à gauche de la colonne centrée (600 px de large) n'est pas dans le texte : le caret va en début de ligne
    click(&mut h, Pos2::new(250.0, 14.0));
    type_text(&mut h, "X");
    let t = h.state().text().to_string();
    assert!(t.starts_with("UnX") || t.starts_with("Un X") || t.starts_with("U"), "{t:?}");
    assert_ne!(t, "Un texte.X\n", "le clic doit tomber dans le texte, pas après lui");
}

#[test]
fn slash_menu_inserts_a_snippet() {
    let mut h = harness("intro\n\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::COMMAND);
    type_text(&mut h, "/tableau");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    let t = h.state().text().to_string();
    assert!(t.starts_with("intro\n\n| Colonne 1 | Colonne 2 |"), "{t:?}");
    // le caret est dans la 1re cellule de données
    type_text(&mut h, "X");
    assert!(h.state().text().contains("| X |"), "{:?}", h.state().text());
}

#[test]
fn search_and_replace_all_is_one_undo_step() {
    let mut h = harness("chat noir, Chat blanc, chien\n");
    focus_start(&mut h);
    key(&mut h, Key::F, Modifiers::COMMAND);
    h.run();
    h.event(Event::Text("chat".into()));
    h.run();
    h.run();
    h.state_mut().set_search_query("chat");
    h.run();
    // « Tout remplacer » via l'API de test : la requête est posée, on simule le bouton
    {
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Remplacer par").click();
        h.run();
        h.get_by_label("Remplacer par").type_text("félin");
        h.run();
        h.get_by_label("Tout remplacer").click();
        h.run();
        h.run();
    }
    assert_eq!(h.state().text(), "félin noir, félin blanc, chien\n");
    h.state_mut().close_search();
    h.run();
    focus_start(&mut h);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(h.state().text(), "chat noir, Chat blanc, chien\n");
}

/// L'éditeur focalisé est un champ de saisie pour egui (l'hôte ne traite pas Échap / les raccourcis à une lettre).
#[test]
fn the_focused_editor_counts_as_a_text_field() {
    let mut h = harness("texte\n");
    assert!(!h.ctx.text_edit_focused());
    focus_start(&mut h);
    assert!(h.ctx.text_edit_focused());
}

/// Mode source : toute la syntaxe est éditable, le caret entre dans « - [ ] », pas de case ni de widget.
#[test]
fn source_mode_shows_and_edits_all_the_syntax() {
    let mut h = harness("- [ ] tâche\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
    h.state_mut().set_source_mode(true);
    h.run();
    assert!(h.state().is_source_mode());
    focus_start(&mut h);
    // le caret reste au tout début (pas de saut après le préfixe)
    assert_eq!(h.state().doc.sel.head, 0);
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    type_text(&mut h, "x");
    key(&mut h, Key::Delete, Modifiers::NONE);
    assert!(h.state().text().starts_with("- [x] tâche"), "{:?}", h.state().text());
    h.snapshot("live_source_mode");
    // retour au WYSIWYG : même texte
    h.state_mut().set_source_mode(false);
    h.run();
    assert!(h.state().text().starts_with("- [x] tâche"));
}

#[test]
fn scroll_offset_is_restored() {
    let md: String = (0..300).map(|i| format!("Ligne {i}\n")).collect();
    let mut h = harness(&md);
    h.state_mut().set_scroll_offset(500.0);
    h.run();
    h.run();
    assert!((h.state().scroll_offset() - 500.0).abs() < 1.0, "{}", h.state().scroll_offset());
}

#[test]
fn links_in_paragraph_and_list_follow_after_table_edit() {
    let md = "| a | b |\n|---|---|\n| [x](https://t.ex) | texte |\n\nVoir [[01-bases]], puis [la note](sources/sous-note.md), ou https://www.rust-lang.org.\n\n- [[00-index|retour]]\n- [[sources/profond-1]]\n";
    let mut ed = MarkdownEditor::new(md);
    ed.set_plain_link_click(true);
    let mut h = harness2(ed);
    let scan = |h: &mut Harness<'_, S>, label: &str| {
        let mut found = vec![];
        for y in (6..300).step_by(8) {
            for x in (10..560).step_by(10) {
                let pos = Pos2::new(x as f32, y as f32);
                h.event(Event::PointerMoved(pos));
                h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
                h.step();
                h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
                h.step();
                let s = h.state_mut();
                if let Some(l) = s.link.take() { found.push(l); }
                if let Some(l) = s.wiki.take() { found.push(format!("wiki:{l}")); }
            }
        }
        found.sort();
        found.dedup();
        eprintln!("{label}: {found:?}");
        found
    };
    let f = scan(&mut h, "first");
    assert!(f.iter().any(|l| l == "wiki:01-bases"), "{f:?}");
    assert!(f.iter().any(|l| l == "sources/sous-note.md"), "{f:?}");
    assert!(f.iter().any(|l| l == "wiki:00-index"), "{f:?}");
}

#[test]
fn toc_markers_render_the_outline_and_a_click_jumps() {
    let md = "# Un\n\n[TOC]\n\n[[_TOC_]]\n\n[[toc]]\n\n<!-- toc -->\n\ntexte\n\n## Deux\n\nfin\n";
    let st = md_core::live::syntax::Structure::new(md);
    let tocs = st.widgets.iter().filter(|w| matches!(w.kind, md_core::live::syntax::WidgetKind::Toc(_))).count();
    assert_eq!(tocs, 4);
    let mut h = harness2(MarkdownEditor::new(md));
    h.run_steps(3);
    // une entrée de plan par titre dans chaque sommaire
    use egui_kittest::kittest::Queryable;
    let n = h.query_all_by_label("Deux").count();
    assert!(n >= 4, "{n}");
}

/// `[TOC local niveaux=1]` dans un chapitre : seulement les sous-titres directs de ce chapitre.
#[test]
fn a_local_toc_lists_the_chapter_s_own_headings_up_to_its_levels() {
    use egui_kittest::kittest::Queryable;
    let doc = |toc: &str| format!("# Un\n\n## Alpha\n\n### Alpha1\n\n# Deux\n\n{toc}\n\n## Beta\n\n### Beta1\n\n## Gamma\n\n# Trois\n");
    let count = |md: String| {
        let mut h = harness2(MarkdownEditor::new(&md));
        h.run_steps(3);
        ["Alpha", "Alpha1", "Deux", "Beta", "Beta1", "Gamma", "Trois"].map(|l| h.query_all_by_label(l).count())
    };
    let without = count(doc("texte"));
    let shown = |md: String| count(md).iter().zip(without).map(|(a, b)| a - b).collect::<Vec<_>>();
    // le chapitre « Deux », un niveau
    assert_eq!(shown(doc("[TOC local niveaux=1]")), [0, 0, 0, 1, 0, 1, 0]);
    // le chapitre entier
    assert_eq!(shown(doc("[TOC local]")), [0, 0, 0, 1, 1, 1, 0]);
    // tout le document, un niveau
    assert_eq!(shown(doc("[TOC niveaux=1]")), [0, 0, 1, 0, 0, 0, 1]);
}

/// `[!type]-` est repliée et `[!type]+` ouverte par défaut ; le chevron à droite du titre change l'état.
#[test]
fn a_click_on_the_chevron_folds_and_unfolds_an_admonition() {
    use egui_kittest::kittest::Queryable;
    let md = "intro\n\n> [!tip]- Repliée\n> caché au départ\n\n> [!note]+ Ouverte\n> visible au départ\n\n> [!info] Fixe\n> sans chevron\n";
    let mut h = harness2(MarkdownEditor::new(md));
    h.run_steps(3);
    let shown = |h: &mut Harness<'_, S>| (h.query_all_by_label("Déplier").count(), h.query_all_by_label("Replier").count());
    // une repliée, une ouverte, la fixe sans chevron
    assert_eq!(shown(&mut h), (1, 1));
    h.get_by_label("Déplier").click();
    h.run_steps(3);
    assert_eq!(shown(&mut h), (0, 2));
    h.get_all_by_label("Replier").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(shown(&mut h), (1, 1));
}

#[test]
fn click_past_the_end_of_a_line_does_not_follow_its_link() {
    let mut h = harness2(MarkdownEditor::new("- texte [[00-index|retour]]\n- suite\n"));
    // sur le lien : suivi
    let mut hit = false;
    for x in (20..200).step_by(6) {
        click2(&mut h, Pos2::new(x as f32, 14.0), Modifiers::NONE);
        hit |= h.state_mut().wiki.take().is_some();
    }
    assert!(hit);
    // loin à droite de la ligne : pas de lien, le caret se place
    click2(&mut h, Pos2::new(560.0, 14.0), Modifiers::NONE);
    assert!(h.state().wiki.is_none());
}

#[test]
fn slash_menu_item_can_be_clicked() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness("intro\n\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::COMMAND);
    type_text(&mut h, "/tableau");
    h.run();
    h.get_by_label("Tableau").click();
    h.run();
    let t = h.state().text().to_string();
    assert!(t.contains("| Colonne 1 | Colonne 2 |"), "{t:?}");
}

#[test]
fn slash_menu_enter_inserts_the_arrowed_item() {
    let mut h = harness("intro\n\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::COMMAND);
    type_text(&mut h, "/callout");
    h.run();
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    let t = h.state().text().to_string();
    assert!(t.contains("> [!info] "), "{t:?}");
}

#[test]
fn slash_menu_enter_after_many_arrows_on_the_full_list() {
    let mut h = harness("intro\n\n");
    focus_start(&mut h);
    key(&mut h, Key::ArrowDown, Modifiers::COMMAND);
    type_text(&mut h, "/");
    h.run();
    for _ in 0..13 {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    key(&mut h, Key::Enter, Modifiers::NONE);
    let t = h.state().text().to_string();
    eprintln!("{t:?}");
    assert!(t.contains("> [!") || t.contains("[!"), "{t:?}");
}

// ------------------------------------------------------------------ liens des diagrammes et des SVG

#[cfg(feature = "svg-text")]
fn link_harness(ed: MarkdownEditor) -> Harness<'static, S> {
    Harness::builder().with_max_steps(64).with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut S| {
            egui_extras::install_image_loaders(ui.ctx());
            let o = s.ed.show(ui);
            if o.link_clicked.is_some() {
                s.link = o.link_clicked;
            }
            if o.wikilink_clicked.is_some() {
                s.wiki = o.wikilink_clicked;
            }
        },
        S { ed, link: None, wiki: None, mention: None },
    )
}

/// The points where the hand shows (a linked zone), once the picture is drawn (a diagram is drawn in a thread)
#[cfg(feature = "svg-text")]
fn hands(h: &mut Harness<'_, S>) -> Vec<Pos2> {
    for _ in 0..100 {
        h.step();
        let mut found = Vec::new();
        for y in (0..300).step_by(8) {
            for x in (0..600).step_by(8) {
                let pos = Pos2::new(x as f32, y as f32);
                h.event(Event::PointerMoved(pos));
                h.step();
                // the hand over a linked node, not over the diagram's own buttons (zoom, source)
                let on_button = ["Agrandir le diagramme", "Voir la source"]
                    .iter()
                    .any(|l| h.query_by_label(l).is_some_and(|n| n.rect().contains(pos)));
                if h.output().platform_output.cursor_icon == egui::CursorIcon::PointingHand && !on_button {
                    found.push(pos);
                }
            }
        }
        if !found.is_empty() {
            return found;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    panic!("no hand over the picture");
}

/// One frame for the press, one for the release (a press held 0.8 s is not a click)
#[cfg(feature = "svg-text")]
fn tap(h: &mut Harness<'_, S>, pos: Pos2) {
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.step();
}

#[cfg(feature = "svg-text")]
fn leftmost_and_rightmost(points: &[Pos2]) -> (Pos2, Pos2) {
    let a = *points.iter().min_by(|p, q| p.x.total_cmp(&q.x)).unwrap();
    let b = *points.iter().max_by(|p, q| p.x.total_cmp(&q.x)).unwrap();
    (a, b)
}

/// Un nœud d'un diagramme mermaid lié (`click A href "#Titre"`, `click B "[[Note#Titre]]"`) : la main au survol, et
/// le clic rendu comme un lien de l'éditeur, sans placer le caret dans le diagramme
#[cfg(all(feature = "mermaid", feature = "svg-text"))]
#[test]
fn a_click_on_a_linked_node_of_mermaid_follows_its_link() {
    let md = "```mermaid\nflowchart LR\n  A[Début] --> B[Fin]\n  click A href \"#Introduction\"\n  click B \"[[Autre note#Suite]]\"\n```\n\nFin du texte.\n";
    let mut h = link_harness(MarkdownEditor::new(md));
    let (a, b) = leftmost_and_rightmost(&hands(&mut h));
    let sel = h.state().ed.doc.sel;
    tap(&mut h, a);
    assert_eq!(h.state().link.as_deref(), Some("#Introduction"));
    assert!(h.state().wiki.is_none());
    tap(&mut h, b);
    assert_eq!(h.state().wiki.as_deref(), Some("Autre note#Suite"));
    assert_eq!(h.state().ed.text(), md, "nothing typed");
    assert_eq!(h.state().ed.doc.sel, sel, "the caret stays where it was: the diagram is not opened as source");
}

/// Les `<a href>` d'un SVG du disque : une cible relative l'est au dossier du SVG
#[cfg(feature = "svg-text")]
#[test]
fn a_click_on_a_link_of_a_svg_file_follows_it() {
    let dir = std::env::temp_dir().join(format!("egui-md-svg-links-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("img")).unwrap();
    std::fs::write(
        dir.join("img/schema.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="300" height="100">
  <a href="#Contexte"><rect x="10" y="10" width="100" height="80" fill="#ccf"/></a>
  <a
     xlink:href="autre.md#Suite"><rect x="190" y="10" width="100" height="80" fill="#fcc"/></a>
</svg>"##,
    )
    .unwrap();
    let mut ed = MarkdownEditor::new("![schéma](img/schema.svg)\n\nFin.\n");
    ed.set_base_dir(&dir);
    let mut h = link_harness(ed);
    let (a, b) = leftmost_and_rightmost(&hands(&mut h));
    tap(&mut h, a);
    assert_eq!(h.state().link.as_deref(), Some("#Contexte"));
    tap(&mut h, b);
    assert_eq!(h.state().link.as_deref(), Some("img/autre.md#Suite"));
}

/// Un rendu statique (l'aide d'une application) donne les liens d'un SVG `bytes://` dans `StaticLayout::links`, avec
/// leur zone à l'écran
#[cfg(feature = "svg-text")]
#[test]
fn the_static_render_gives_the_links_of_a_svg_of_bytes() {
    const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100">
  <a href="help:gauche"><rect x="10" y="10" width="100" height="80" fill="#ccf"/></a>
  <a href="help:droite#chapitre"><rect x="190" y="10" width="100" height="80" fill="#fcc"/></a>
</svg>"##;
    struct St {
        ed: MarkdownEditor,
        links: Vec<egui_md::StaticLink>,
    }
    let mut h = Harness::builder().with_max_steps(64).with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut St| {
            egui_extras::install_image_loaders(ui.ctx());
            ui.ctx().include_bytes("bytes://aide/schema.svg", SVG);
            s.links = s.ed.show_static(ui).links;
        },
        St { ed: MarkdownEditor::new("![schéma](bytes://aide/schema.svg)\n\nFin.\n"), links: Vec::new() },
    );
    let mut urls = Vec::new();
    for _ in 0..50 {
        h.step();
        urls = h.state().links.iter().map(|l| l.url.clone()).collect::<Vec<_>>();
        if !urls.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(urls, ["help:gauche", "help:droite#chapitre"]);
    let (a, b) = (h.state().links[0].rect, h.state().links[1].rect);
    assert!(a.max.x <= b.min.x && a.width() > 10.0 && a.height() > 10.0, "{a:?} {b:?}");
}

/// Un bloc de code montre son langage et un bouton Copier en haut à droite : il copie le contenu sans les fences, sans
/// placer le caret dans le bloc
#[test]
fn the_copy_button_of_a_code_block_copies_its_content() {
    let md = "Avant.\n\n```rust\nfn main() {\n    println!(\"oui\");\n}\n```\n\nAprès.\n";
    let mut h = harness(md);
    let sel = h.state().doc.sel;
    // la souris passe sur le bloc
    let mut button = None;
    for y in (0..300).step_by(6) {
        h.event(Event::PointerMoved(Pos2::new(200.0, y as f32)));
        h.step();
        if let Some(n) = h.query_by_label("Copier le code") {
            button = Some(n.rect().center());
            break;
        }
    }
    let at = button.expect("the button shows over the block");
    let at = Pos2::new(at.x as f32, at.y as f32);
    h.event(Event::PointerMoved(at));
    h.step();
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    let copied: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
        .collect();
    assert_eq!(copied, ["fn main() {\n    println!(\"oui\");\n}"]);
    h.step();
    assert_eq!(h.state().text(), md, "nothing typed");
    assert_eq!(h.state().doc.sel, sel, "the caret does not go into the block");
}

/// Comme `harness`, mais une frame dure 1/60 s : des clics séparés d'une frame restent un double ou triple clic.
fn fast_harness(md: &str) -> Harness<'static, MarkdownEditor> {
    let mut h = Harness::builder()
        .with_size(Vec2::new(600.0, 420.0))
        .with_step_dt(1.0 / 60.0)
        .allow_missing_glyphs()
        .build_ui_state(|ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        }, MarkdownEditor::new(md));
    h.run();
    h
}

/// Un document qui montre ce que règle la feuille de style : titres, gras, italique, citation, admonition qui
/// contient un bloc de code, frontmatter.
const SHEET_SAMPLE: &str = "---\ntitle: Démo\ntags: [rust, egui]\nbrouillon: true\n---\n# Titre principal\n\nDu **gras**, de l'*italique*, du ***gras italique*** et du `code`.\n\n## Section\n\n> Une citation\n> sur deux lignes\n\n> [!warning] Attention\n> Un bloc de code dans l'admonition :\n> ```rust\n> fn main() {}\n> ```\n\n> [!tip]- Repliée\n> caché\n\nFin.\n";

fn sheet_harness(sheet: egui_md::StyleSheet) -> Harness<'static, MarkdownEditor> {
    let mut ed = MarkdownEditor::new(SHEET_SAMPLE);
    ed.set_style_sheet(sheet);
    ed.set_fold_sections(true);
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 720.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        },
        ed,
    );
    h.run();
    h
}

/// `n` clics rapprochés au même endroit (sans laisser passer le délai du double clic).
fn multi_click(h: &mut Harness<'_, MarkdownEditor>, pos: Pos2, n: usize) {
    h.event(Event::PointerMoved(pos));
    h.step();
    for _ in 0..n {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run();
}

fn selected(h: &Harness<'_, MarkdownEditor>) -> String {
    let s = h.state().doc.sel;
    h.state().text()[s.range()].to_string()
}

#[test]
fn double_click_selects_a_word_and_triple_click_the_line() {
    let mut h = fast_harness("Premier paragraphe assez long.\n\nSecond.\n");
    let p = Pos2::new(40.0, 14.0);
    multi_click(&mut h, p, 2);
    assert_eq!(selected(&h), "Premier");
    for _ in 0..30 {
        h.step(); // le délai du triple clic passe : les clics suivants recommencent à un
    }
    multi_click(&mut h, p, 3);
    assert_eq!(selected(&h), "Premier paragraphe assez long.\n");
}

/// Appui (le n-ième d'une série rapprochée), glisser jusqu'à `to`, relâcher.
fn click_drag(h: &mut Harness<'_, MarkdownEditor>, from: Pos2, to: Pos2, clicks: usize) {
    h.event(Event::PointerMoved(from));
    h.step();
    for k in 0..clicks {
        h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        if k + 1 < clicks {
            h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
            h.step();
        }
    }
    for t in 1..=4 {
        h.event(Event::PointerMoved(from + (to - from) * t as f32 / 4.0));
        h.step();
    }
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
}

#[test]
fn dragging_after_a_double_click_extends_by_whole_words() {
    let mut h = fast_harness("alpha beta gamma delta\n");
    // de l'intérieur de « beta » à l'intérieur de « gamma »
    click_drag(&mut h, Pos2::new(70.0, 14.0), Pos2::new(110.0, 14.0), 2);
    let s = selected(&h);
    assert!(s.starts_with("beta") && s.ends_with("gamma"), "{s:?}");
}

#[test]
fn dragging_after_a_triple_click_extends_by_whole_lines() {
    let mut h = fast_harness("un deux trois\nquatre cinq\nsix sept\n");
    let top = Pos2::new(40.0, 14.0);
    // la 3e ligne : sous la 1re de deux hauteurs de ligne environ
    let below = Pos2::new(20.0, 14.0 + 2.0 * 22.0);
    click_drag(&mut h, top, below, 3);
    let s = selected(&h);
    assert!(s.starts_with("un deux trois\nquatre cinq\n"), "{s:?}");
    assert!(s.ends_with('\n'), "{s:?}");
}

#[test]
fn snapshot_sheet_egui_md() {
    let mut h = sheet_harness(egui_md::StyleSheet::egui_md());
    h.snapshot("sheet_egui_md");
}

#[test]
fn snapshot_sheet_default() {
    let mut h = sheet_harness(egui_md::StyleSheet::default());
    h.snapshot("sheet_default");
}

// ------------------------------------------------------------------ propriétés : types et ajout

fn right_click(h: &mut Harness<'_, MarkdownEditor>, pos: Pos2) {
    h.event(Event::PointerMoved(pos));
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    h.event(Event::PointerButton { pos, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
    h.run();
}

/// Clic sur l'icône du type : le menu des types ; le choix est gardé par l'éditeur et la valeur convertie.
#[test]
fn the_type_icon_changes_the_property_type() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness("---\ntitre: Mon titre\nliens: a\n---\n\nCorps.\n");
    h.run();
    h.get_by_label("Type de liens : Texte").click();
    h.run();
    h.run();
    h.get_by_label_contains("Liste").click();
    h.run();
    h.run();
    assert_eq!(h.state().property_types().get("liens"), Some(&egui_md::PropType::List));
    assert!(h.state_mut().take_property_types_changed());
    assert!(h.state().text().contains("liens: [a]") || h.state().text().contains("liens:\n  - a"), "{}", h.state().text());
}

/// Clic droit dans le panneau : son menu, et le caret n'entre pas dans le frontmatter (pas de source YAML).
#[test]
fn right_click_in_the_panel_keeps_the_form() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness("---\ntitre: Mon titre\n---\n\nCorps.\n");
    h.run();
    let r = h.get_by_label("Type de titre : Texte").rect();
    right_click(&mut h, Pos2::new(r.center().x + 300.0, r.center().y));
    assert!(h.query_by_label_contains("Supprimer la propriété").is_some());
    let end = "---\ntitre: Mon titre\n---\n".len();
    assert!(h.state().doc.sel.head >= end || !h.state().has_focus(&h.ctx), "caret dans le frontmatter");
}

/// « Ajouter une propriété » (clic droit) sans frontmatter : il est créé et le champ d'ajout prend le focus.
#[test]
fn add_property_creates_the_frontmatter() {
    use egui_kittest::kittest::Queryable;
    let mut ed = MarkdownEditor::new("Corps de la note.\n");
    ed.set_context_menu(true);
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 420.0)).allow_missing_glyphs().build_ui_state(
        |ui, ed: &mut MarkdownEditor| {
            ed.show(ui);
        },
        ed,
    );
    h.run();
    right_click(&mut h, Pos2::new(100.0, 14.0));
    h.get_by_label_contains("Ajouter une propriété").click();
    h.run();
    h.run();
    h.run();
    assert_eq!(h.state().text(), "---\n---\nCorps de la note.\n");
    h.get_by_label("Nouvelle propriété").type_text("statut");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    h.run();
    assert_eq!(h.state().text(), "---\nstatut:\n---\nCorps de la note.\n");
}

/// Curseurs du panneau : une main sur ce qui se clique (icône du type), le I sur un champ, la flèche ailleurs.
#[test]
fn cursors_tell_clickable_from_editable() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness("---\ntitre: Mon titre\nfait: true\n---\n\nCorps.\n");
    h.run();
    let cursor_at = |h: &mut Harness<'_, MarkdownEditor>, p: Pos2| {
        h.event(Event::PointerMoved(p));
        h.run();
        h.run();
        h.output().platform_output.cursor_icon
    };
    let icon = h.get_by_label("Type de titre : Texte").rect().center();
    assert_eq!(cursor_at(&mut h, icon), egui::CursorIcon::PointingHand, "icône du type");
    let field = h.get_all_by_label("Valeur de la propriété").next().unwrap().rect().center();
    assert_eq!(cursor_at(&mut h, field), egui::CursorIcon::Text, "champ de valeur");
    let check = h.get_by_role(egui::accesskit::Role::CheckBox).rect().center();
    assert_eq!(cursor_at(&mut h, check), egui::CursorIcon::PointingHand, "case à cocher");
    // le corps de la note se saisit
    assert_eq!(cursor_at(&mut h, Pos2::new(300.0, 160.0)), egui::CursorIcon::Text, "corps");
}

/// À l'ouverture, le caret est après le frontmatter : le panneau des propriétés s'affiche, pas la source YAML.
#[test]
fn a_note_opens_with_the_caret_after_the_frontmatter() {
    let md = "---\ntitre: Mon titre\n---\n\nCorps.\n";
    let mut ed = MarkdownEditor::new(md);
    assert_eq!(ed.doc.sel.head, "---\ntitre: Mon titre\n---\n".len());
    ed.set_markdown("---\na: 1\n---\nX\n");
    assert_eq!(ed.doc.sel.head, "---\na: 1\n---\n".len());
    assert_eq!(MarkdownEditor::new("Sans propriétés\n").doc.sel.head, 0);
}

/// La taille du texte change la mise en page, widgets compris (leur hauteur est remesurée).
#[test]
fn text_size_relays_out_the_widgets() {
    let md = "---\ntitre: Mon titre\nnote: 3\n---\n\n| a | b |\n|--|--|\n| 1 | 2 |\n\nfin\n";
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 600.0)).allow_missing_glyphs().build_ui_state(
        |ui, s: &mut (MarkdownEditor, f32)| {
            s.1 = s.0.show_flow(ui).response.rect.height();
        },
        (MarkdownEditor::new(md), 0.0),
    );
    h.run();
    h.run();
    let normal = h.state().1;
    h.state_mut().0.set_text_size(Some(20.0));
    h.run();
    h.run();
    let large = h.state().1;
    assert!(large > normal * 1.15, "{normal} → {large}");
}

/// Les balises HTML courantes : en ligne (gras, souligné, touches, indice, exposant, couleur, lien, `<br>`, commentaire
/// caché) et dans une cellule de table ; une balise inconnue reste du texte.
const HTML_DOC: &str = "Du <b>gras</b>, de l'<i>italique</i>, <u>souligné</u>, <s>barré</s>, <mark>surligné</mark>.\n\
Touches : <kbd>Ctrl</kbd> + <kbd>C</kbd> ; H<sub>2</sub>O et x<sup>2</sup>.\n\
<span style=\"color: red\">Rouge</span>, <font color=\"#1e88e5\">bleu</font>, un <a href=\"https://ex.com\">lien</a>.<!-- caché -->\n\
Première ligne<br>deuxième ligne<br/>troisième.\n\
\n\
| Colonne | Détail |\n\
|---|---|\n\
| a<br>b | <b>gras</b> et <kbd>Tab</kbd> |\n\
\n\
Une <x>balise inconnue</x> reste visible.\n";

#[test]
fn snapshot_html_inline() {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 360.0)).allow_missing_glyphs().build_ui_state(
        |ui, e: &mut MarkdownEditor| {
            e.show_static(ui);
        },
        MarkdownEditor::new(HTML_DOC),
    );
    h.run();
    h.run();
    h.snapshot("html_inline");
}

/// `<br>` coupe la ligne : le rendu est plus haut que sans lui.
#[test]
fn a_br_breaks_the_line() {
    let height = |md: &str| {
        let mut h = Harness::builder().with_size(Vec2::new(600.0, 200.0)).allow_missing_glyphs().build_ui_state(
            |ui, s: &mut (MarkdownEditor, f32)| {
                s.1 = s.0.show_static(ui).height;
            },
            (MarkdownEditor::new(md), 0.0),
        );
        h.run();
        h.run();
        h.state().1
    };
    let (one, two) = (height("Une deux\n"), height("Une<br>deux\n"));
    assert!(two > one + 10.0, "{one} {two}");
}

/// Les blocs HTML : centrage (`<div align="center">`), image `<img>`, `<hr>`, `<details>` fermé et ouvert ; les lignes
/// de balises seules sont cachées.
const HTML_BLOCKS: &str = "<div align=\"center\">\n\n# Titre centré\n\nUn paragraphe centré, assez long pour passer à la ligne dans la colonne de six cents points de large.\n\n<img src=\"logo.svg\" width=\"64\" alt=\"Logo\">\n\n</div>\n\nAvant la règle.\n\n<hr>\n\n<details>\n<summary>Cliquer pour <b>voir</b></summary>\n\nLe contenu caché.\n\n</details>\n\n<details open>\n<summary>Déjà ouvert</summary>\n\n- un\n- deux\n\n</details>\n\nFin.\n";

#[test]
fn snapshot_html_blocks() {
    let mut h = Harness::builder().with_size(Vec2::new(600.0, 520.0)).allow_missing_glyphs().build_ui_state(
        |ui, e: &mut MarkdownEditor| {
            egui_extras::install_image_loaders(ui.ctx());
            e.show_static(ui);
        },
        {
            let mut e = MarkdownEditor::new(HTML_BLOCKS);
            e.set_base_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/images"));
            e
        },
    );
    for _ in 0..6 {
        h.run();
    }
    h.snapshot("html_blocks");
}

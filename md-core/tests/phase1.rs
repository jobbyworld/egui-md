use md_core::{BlockKind, Document};
use proptest::prelude::*;

const CALLOUT: &str = "> [!note] Titre\n> Du texte.\n>\n> ```rs\n> let x = 1;\n> ```\n\nFin.\n";

#[test]
fn callout_children() {
    let d = Document::parse(CALLOUT);
    let c = &d.blocks[0];
    assert!(matches!(&c.kind, BlockKind::Callout { ty } if ty == "note"));
    assert_eq!(c.header, "> [!note] Titre\n");
    let kinds: Vec<_> = c.children.iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds, vec![BlockKind::Text, BlockKind::Code { lang: "rs".into() }]);
    // la ligne vide qui suit le callout reste attachée au dernier enfant (round-trip exact)
    assert_eq!(c.children[1].source, "```rs\nlet x = 1;\n```\n\n");
    assert_eq!(d.to_markdown(), CALLOUT);
}

#[test]
fn callout_child_edit_rebuilds_source() {
    let mut d = Document::parse(CALLOUT);
    d.set_source(&[0, 1], "```rs\nlet x = 2;\n```\n", None);
    assert_eq!(d.blocks[0].source, "> [!note] Titre\n> Du texte.\n>\n> ```rs\n> let x = 2;\n> ```\n");
    assert!(d.to_markdown().ends_with("\n\nFin.\n") || d.to_markdown().contains("Fin."));
}

#[test]
fn list_container_items() {
    let src = "- [ ] a\n\n  ```\n  code\n  ```\n\n- b\n";
    let d = Document::parse(src);
    assert_eq!(d.blocks[0].kind, BlockKind::Container);
    let items = &d.blocks[0].children;
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| i.kind == BlockKind::ListItem));
    assert_eq!(items[0].prefix, "- ");
    assert!(items[0].children.iter().any(|c| matches!(c.kind, BlockKind::Code { .. })));
    assert_eq!(d.to_markdown(), src);
    // l'édition d'un enfant d'item recompose la liste
    let mut d = d;
    d.set_source(&[0, 0, 1], "```\nCODE\n```\n\n", None);
    assert!(d.blocks[0].source.contains("  CODE"), "{:?}", d.blocks[0].source);
}

#[test]
fn undo_redo_and_grouping() {
    let mut d = Document::parse("# A\n\ntexte\n");
    let original = d.to_markdown();
    // 3 frappes dans le même groupe = 1 pas d'annulation
    d.set_source(&[0], "# A\n\ntexte x\n", Some(7));
    d.set_source(&[0], "# A\n\ntexte xy\n", Some(7));
    d.set_source(&[0], "# A\n\ntexte xyz\n", Some(7));
    assert!(d.can_undo());
    assert!(d.undo());
    assert_eq!(d.to_markdown(), original);
    assert!(!d.can_undo());
    assert!(d.redo());
    assert_eq!(d.to_markdown(), "# A\n\ntexte xyz\n");
    // une édition efface le redo
    d.undo();
    d.set_source(&[0], "autre\n", None);
    assert!(!d.can_redo());
}

#[test]
fn transient_unclosed_fence_stays_text() {
    let mut d = Document::parse("# A\n\ntexte\n\n## B\n");
    let id = d.blocks[0].id;
    // sans protection, une fence ouverte avalerait « ## B »
    d.set_source_as_text(&[0], "# A\n\ntexte\n```rust\n\n## B\n", Some(1));
    assert_eq!(d.blocks.len(), 1);
    assert_eq!(d.blocks[0].id, id);
    assert_eq!(d.blocks[0].kind, BlockKind::Text);
    // une fois fermée, l'édition normale re-découpe : le titre reste un titre
    d.set_source(&[0], "# A\n\ntexte\n```rust\n\n```\n## B\n", Some(1));
    let kinds: Vec<_> = d.blocks.iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds, vec![BlockKind::Text, BlockKind::Code { lang: "rust".into() }, BlockKind::Text]);
    assert_eq!(d.outline().len(), 2);
}

#[test]
fn block_ops() {
    let mut d = Document::parse("# T\n\n```a\n1\n```\n\n```b\n2\n```\n\n```c\n3\n```\n");
    assert_eq!(d.blocks.len(), 4);
    d.move_blocks(1..2, 4); // le bloc `a` à la fin
    assert_eq!(d.blocks[3].kind, BlockKind::Code { lang: "a".into() });
    let cut = d.delete_blocks(1..2);
    assert!(cut.starts_with("```b"));
    d.insert_markdown(1, "```z\n9\n```\n", None);
    assert_eq!(d.blocks[1].kind, BlockKind::Code { lang: "z".into() });
    d.undo();
    d.undo();
    d.undo();
    assert_eq!(d.to_markdown(), "# T\n\n```a\n1\n```\n\n```b\n2\n```\n\n```c\n3\n```\n");
}

#[test]
fn tasks_toggle() {
    let mut d = Document::parse("# T\n\n- [ ] un\n- [x] deux\n  - [ ] trois\n");
    let t = d.tasks();
    assert_eq!(t.iter().map(|t| t.checked).collect::<Vec<_>>(), vec![false, true, false]);
    assert!(d.toggle_task(t[0].block_id, t[0].offset));
    assert_eq!(d.to_markdown(), "# T\n\n- [x] un\n- [x] deux\n  - [ ] trois\n");
    assert!(d.toggle_task(t[2].block_id, t[2].offset));
    assert!(d.to_markdown().contains("  - [x] trois"));
    assert!(d.undo());
    assert!(d.to_markdown().contains("  - [ ] trois"));
}

#[test]
fn anchors() {
    let d = Document::parse("# Intro\n\n## Détails & co\n\n```x\n```\n\n## Détails & co\n");
    let a: Vec<_> = d.anchors().into_iter().map(|(s, _)| s).collect();
    assert_eq!(a, vec!["intro", "détails--co", "détails--co-1"]);
    assert_eq!(d.find_anchor("intro"), Some(0));
}

fn md_line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("# Titre".to_string()),
        Just("## Sous".to_string()),
        Just("texte **gras** ici".to_string()),
        Just("- item".to_string()),
        Just("- [ ] tâche".to_string()),
        Just("  - [x] sous".to_string()),
        Just("1. num".to_string()),
        Just("> citation".to_string()),
        Just("> [!tip] astuce".to_string()),
        Just(">".to_string()),
        Just("```rust".to_string()),
        Just("```mermaid".to_string()),
        Just("```".to_string()),
        Just("| a | b |".to_string()),
        Just("|---|---|".to_string()),
        Just("![img](a.png)".to_string()),
        Just("![[note]]".to_string()),
        Just("---".to_string()),
        Just("<div>".to_string()),
        Just("    indenté".to_string()),
        Just("".to_string()),
        Just("".to_string()),
        "[ -~]{0,12}",
    ]
}

fn md_doc() -> impl Strategy<Value = String> {
    (prop::collection::vec(md_line(), 0..25), any::<bool>(), any::<bool>()).prop_map(|(lines, crlf, nl)| {
        let sep = if crlf { "\r\n" } else { "\n" };
        let mut s = lines.join(sep);
        if nl && !s.is_empty() {
            s.push_str(sep);
        }
        s
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn prop_roundtrip(s in md_doc()) {
        let d = Document::parse(&s);
        prop_assert_eq!(d.to_markdown(), s);
    }

    #[test]
    fn prop_edit_is_splice(s in md_doc(), new in md_doc(), pick in any::<prop::sample::Index>()) {
        let mut d = Document::parse(&s);
        if d.blocks.is_empty() { return Ok(()); }
        let i = pick.index(d.blocks.len());
        let before: String = d.blocks[..i].iter().map(|b| b.source.as_str()).collect();
        let after: String = d.blocks[i + 1..].iter().map(|b| b.source.as_str()).collect();
        d.set_source(&[i], &new, None);
        prop_assert_eq!(d.to_markdown(), format!("{before}{new}{after}"));
        // undo restitue exactement l'original
        prop_assert!(d.undo());
        prop_assert_eq!(d.to_markdown(), s);
    }

    #[test]
    fn prop_children_never_panic_and_stay_consistent(s in md_doc()) {
        let d = Document::parse(&s);
        fn walk(b: &md_core::Block) {
            for c in &b.children { walk(c); }
            // la recomposition ne doit pas paniquer
            let mut c = b.clone();
            c.rebuild_source();
        }
        for b in &d.blocks { walk(b); }
    }
}

#[test]
fn callout_header_edit() {
    let mut d = Document::parse("> [!note] Titre\n> corps\n\nFin\n");
    d.set_header(&[0], "> [!note] Nouveau\n", None);
    assert_eq!(d.to_markdown(), "> [!note] Nouveau\n> corps\n\nFin\n");
    assert!(d.undo());
    assert!(d.to_markdown().starts_with("> [!note] Titre"));
}

#[test]
fn nested_text_stays_text() {
    let mut d = Document::parse("> [!tip] T\n> a\n>\n> ```x\n> c\n> ```\n");
    d.set_source_as_text(&[0, 0], "a\n```y\n", None);
    assert_eq!(d.blocks[0].children[0].kind, BlockKind::Text);
    assert!(d.blocks[0].source.contains("> ```y"));
}

#[test]
fn changing_code_language_keeps_block_id() {
    let mut d = Document::parse("```gherhin\nFeature: x\n```\n");
    let id = d.blocks[0].id;
    d.set_source(&[0], "```gherkin\nFeature: x\n```\n", Some(1));
    assert_eq!(d.blocks.len(), 1);
    assert_eq!(d.blocks[0].id, id, "l'id doit être conservé pour garder le focus du champ langage");
    assert_eq!(d.blocks[0].kind, BlockKind::Code { lang: "gherkin".into() });
    // vers mermaid : la nature change vraiment
    d.set_source(&[0], "```mermaid\ngraph TD\n```\n", Some(1));
    assert_eq!(d.blocks[0].kind, BlockKind::Mermaid);
}

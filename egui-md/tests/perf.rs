//! Perf : un gros document doit s'ouvrir et se redessiner sans coût proportionnel à sa taille entière.
//! Ignoré par défaut (mesure) : `cargo test -p egui-md --release --test perf -- --ignored --nocapture`

use std::time::Instant;

fn big_doc(sections: usize) -> String {
    let mut s = String::from("---\ntitre: Gros\n---\n\n");
    for i in 0..sections {
        s += &format!(
            "## Section {i}\n\nUn paragraphe avec du **gras**, du *italique*, un [lien](http://x) et un [[wikilink]] numéro {i}.\n\n- [ ] tâche {i}\n- [x] faite\n\n```rust\nfn f{i}() {{ println!(\"{i}\"); }}\n```\n\n| a | b |\n|---|---|\n| {i} | x |\n\n> [!note] Note {i}\n> contenu\n\n"
        );
    }
    s
}

#[test]
#[ignore]
fn big_document_frame_time() {
    for sections in [100, 1000] {
        let src = big_doc(sections);
        let t = Instant::now();
        let mut ed = egui_md::MarkdownEditor::new(&src);
        let parse = t.elapsed();
        let ctx = egui::Context::default();
        let mut frames = vec![];
        for _ in 0..6 {
            let t = Instant::now();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ed.show(ui);
            });
            out.textures_delta.clear();
            frames.push(t.elapsed());
        }
        let blocks = ed.doc.blocks.len();
        eprintln!(
            "{sections} sections ({} Ko, {blocks} blocs) : parse {parse:?}, frames {:?}",
            src.len() / 1024,
            frames
        );
        assert_eq!(ed.to_markdown(), src);
    }
}

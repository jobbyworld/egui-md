//! Prototype de l'éditeur WYSIWYG (Typora / Obsidian) : `cargo run -p egui-md --example live [fichier.md]`
//! Panneau de droite (Cmd+U) : source Markdown en direct, pour vérifier ce qui est écrit.

use eframe::egui;
use egui_md::live::LiveEditor;

const SAMPLE: &str = "# Prototype WYSIWYG

Un **seul flux de texte** : la sélection traverse les paragraphes, les titres et les listes. La syntaxe \
*disparaît* sauf là où est le curseur : `code`, ~~barré~~, [un lien](https://example.com).

## Listes et tâches

- premier point
- second point avec du **gras**
    - imbriqué
1. un
2. deux
- [ ] tâche à faire (clic sur la case)
- [x] tâche faite

> Une citation sur
> deux lignes, avec *style*.

---

### Code

```rust
fn main() {
    println!(\"bonjour\");
}
```

Accents : été, cœur, ça, naïve — essayez ^ puis e (touche morte), ou un IME.
";

struct App {
    ed: LiveEditor,
    path: Option<std::path::PathBuf>,
    show_source: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::U)) {
            self.show_source = !self.show_source;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S))
            && let Some(p) = &self.path
        {
            let _ = std::fs::write(p, self.ed.text());
        }
        if self.show_source {
            egui::Panel::right("source").default_size(380.0).show_inside(ui, |ui| {
                ui.label(egui::RichText::new("Source (Cmd+U)").weak());
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(self.ed.text()).monospace()).wrap());
                });
            });
        }
        egui::CentralPanel::default().show_inside(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(760.0);
                ui.add_space(12.0);
                self.ed.show(ui);
                ui.add_space(200.0);
            });
        });
    }
}

fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| SAMPLE.to_string());
    eframe::run_native(
        "egui-md — WYSIWYG (prototype)",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 800.0]),
            ..Default::default()
        },
        Box::new(move |_| Ok(Box::new(App { ed: LiveEditor::new(&text), path, show_source: true }))),
    )
}

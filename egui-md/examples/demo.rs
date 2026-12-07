//! Prototype de l'éditeur WYSIWYG (Typora / Obsidian) : `cargo run -p egui-md --example demo [fichier.md]`
//! Panneau de droite (Cmd+U) : source Markdown en direct, pour vérifier ce qui est écrit.

use eframe::egui;
use egui_md::MarkdownEditor;

const SAMPLE: &str = "---
titre: Démo WYSIWYG
tags: [egui, markdown]
brouillon: true
---

# Prototype WYSIWYG

Un **seul flux de texte** : la sélection traverse les paragraphes, les titres et les listes. La syntaxe \
*disparaît* sauf là où est le curseur : `code`, ~~barré~~, ==surligné==, [un lien](https://example.com) \
et un lien wiki [[Autre note#Section|vers une autre note]] (Cmd+clic pour les suivre).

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

## Widgets

> [!tip] Callout
> Le caret dans le callout fait réapparaître `> [!tip]`.

| Format | Rendu | Note |
|:--|:-:|--:|
| **gras** | oui | 1 |
| `code` | oui | 22 |

```mermaid
graph LR
  Source --> Rendu
  Rendu --> PDF
```

![[Autre note#Section]]

Accents : été, cœur, ça, naïve — essayez ^ puis e (touche morte), ou un IME.
";

/// Les notes de la démo : « Autre note » existe, le reste non.
struct Wiki;

impl egui_md::WikiHost for Wiki {
    fn exists(&self, target: &str) -> Option<bool> {
        Some(target.is_empty() || target.starts_with("Autre note"))
    }
    fn suggest(&self, query: &str) -> Vec<String> {
        ["Autre note", "Autre note#Section", "Journal", "Projets"].iter().filter(|n| n.to_lowercase().contains(&query.to_lowercase())).map(|n| n.to_string()).collect()
    }
}

struct App {
    ed: MarkdownEditor,
    path: Option<std::path::PathBuf>,
    show_source: bool,
    numbers: bool,
    folds: bool,
    toc: bool,
    last_link: String,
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
        egui::Panel::top("bar").show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.numbers, "Numéros de titres").changed() {
                    self.ed.set_heading_numbers(self.numbers);
                }
                if ui.checkbox(&mut self.folds, "Sections repliables").changed() {
                    self.ed.set_fold_sections(self.folds);
                }
                if ui.checkbox(&mut self.toc, "Sommaire flottant").changed() {
                    self.ed.set_floating_toc(self.toc);
                }
                ui.checkbox(&mut self.show_source, "Source (Cmd+U)");
                ui.label(egui::RichText::new(&self.last_link).weak());
            });
        });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            {
                let o = self.ed.show(ui);
                if let Some(url) = o.link_clicked {
                    self.last_link = format!("lien : {url}");
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
                if let Some(w) = o.wikilink_clicked {
                    self.last_link = format!("lien wiki : {w}");
                }
            }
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
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let mut ed = MarkdownEditor::new(&text);
            ed.set_max_width(Some(760.0));
            if let Some(p) = &path {
                ed.set_document_path(p);
            }
            ed.set_include_resolver(|name| {
                (name == "Autre note").then(|| "# Autre note\n\n## Section\n\nContenu **inclus** depuis une autre note.\n".to_string())
            });
            ed.set_wikilink_host(Wiki);
            Ok(Box::new(App { ed, path, show_source: true, numbers: false, folds: false, toc: false, last_link: String::new() }))
        }),
    )
}

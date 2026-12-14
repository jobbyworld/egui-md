//! Éditeur Markdown simple (WYSIWYG, Typora / Obsidian) : `cargo run -p egui-md --example demo [fichier.md]`
//! Menu Fichier (nouveau, ouvrir, enregistrer…), menu Réglages (options de l'éditeur).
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

### Tâches à la Obsidian

Clic droit sur une case : son état. Cocher écrit la date de fin ; une tâche récurrente revient.

[todo]

- [/] Écrire le rapport ⏫ 🛫 2026-12-01 📅 2026-12-10 #travail 🆔 rapport
- [ ] Envoyer le rapport ⛔ rapport #travail
- [ ] Réunion d'équipe 🔁 every week on Monday, Thursday 📅 2026-12-15
- [ ] Payer le loyer 🔁 every month on the last day 📅 2026-12-31
- [ ] Appeler le garage 🔼 📅 2030-01-15
- [ ] Arroser les plantes 🔁 every week ⏳ 2026-12-14
- [?] Changer d'opérateur ? 🔽
- [>] Ranger le grenier [due:: 2027-03-01]
- [!] Renouveler le passeport
- [-] Réserver le restaurant ❌ 2026-12-12
- [x] Payer la facture ✅ 2026-12-09

[done]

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

/// Les notes du dossier du fichier ouvert (le sous-arborescence), pour résoudre les liens wiki et les inclusions.
struct Vault {
    root: RefCell<PathBuf>,
    cache: RefCell<HashMap<String, Option<PathBuf>>>,
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, out);
            }
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("md" | "markdown")) {
            out.push(p);
        }
    }
}

impl Vault {
    fn set_root(&self, root: PathBuf) {
        *self.root.borrow_mut() = root;
        self.cache.borrow_mut().clear();
    }

    /// Note désignée par une cible de lien wiki (`nom`, `dossier/nom`, avec ou sans `.md`, sans `#section`).
    fn find(&self, target: &str) -> Option<PathBuf> {
        let name = target.split(['#', '|']).next().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return None;
        }
        if let Some(hit) = self.cache.borrow().get(&name) {
            return hit.clone();
        }
        let root = self.root.borrow().clone();
        let with_ext = if name.to_lowercase().ends_with(".md") { name.clone() } else { format!("{name}.md") };
        let mut found = [root.join(&with_ext), root.join(&name)].into_iter().find(|p| p.is_file());
        if found.is_none() {
            let (want, want_ext) = (name.to_lowercase(), with_ext.to_lowercase());
            let mut all = vec![];
            walk(&root, 6, &mut all);
            found = all.into_iter().find(|p| {
                let rel = p.strip_prefix(&root).unwrap_or(p).to_string_lossy().to_lowercase();
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                rel == want_ext || rel.ends_with(&format!("/{want_ext}")) || stem == want
            });
        }
        self.cache.borrow_mut().insert(name, found.clone());
        found
    }
}

struct Wiki(Rc<Vault>);

impl egui_md::WikiHost for Wiki {
    fn exists(&self, target: &str) -> Option<bool> {
        let name = target.split('#').next().unwrap_or("");
        Some(name.is_empty() || name == "Autre note" || self.0.find(name).is_some())
    }
    fn suggest(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        let mut all = vec![];
        walk(&self.0.root.borrow(), 6, &mut all);
        let mut names: Vec<String> = all.iter().filter_map(|p| p.file_stem()?.to_str().map(str::to_string)).filter(|n| n.to_lowercase().contains(&q)).collect();
        names.sort();
        names.dedup();
        names.truncate(30);
        names
    }
}

/// Ancre `#titre` : le texte du titre ou son « slug » (minuscules, tirets).
fn slug(s: &str) -> String {
    s.trim().to_lowercase().chars().filter_map(|c| if c.is_alphanumeric() { Some(c) } else if c.is_whitespace() || c == '-' { Some('-') } else { None }).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

use egui_md::{Overflow, WideBlocks};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Action en attente de la confirmation « abandonner les modifications ? ».
#[derive(Clone, PartialEq)]
enum Pending {
    New,
    Open,
    Quit,
    /// suivre un lien vers une autre note (chemin, ancre)
    Goto(PathBuf, Option<String>),
    Back,
}

struct App {
    ed: MarkdownEditor,
    path: Option<PathBuf>,
    /// texte tel qu'enregistré (pour savoir s'il y a des modifications)
    saved: String,
    pending: Option<Pending>,
    vault: Rc<Vault>,
    /// notes précédentes (Retour)
    history: Vec<PathBuf>,
    /// titre à rejoindre dès que le plan est connu
    anchor: Option<String>,
    quit_ok: bool,
    status: String,
    show_source: bool,
    source_mode: bool,
    numbers: bool,
    folds: bool,
    toc: bool,
    plain_click: bool,
    slash: bool,
    emoji: bool,
    max_width: Option<f32>,
    align: f32,
    overflow: Overflow,
    wide_tables: bool,
    theme: egui::ThemePreference,
}

const WIDTHS: [(&str, Option<f32>); 4] = [("Étroite (640)", Some(640.0)), ("Normale (760)", Some(760.0)), ("Large (960)", Some(960.0)), ("Pleine largeur", None)];

impl App {
    fn dirty(&self) -> bool {
        self.ed.text() != self.saved
    }

    fn load(&mut self, path: Option<PathBuf>, text: String) {
        self.ed.set_markdown(&text);
        if let Some(p) = &path {
            self.ed.set_document_path(p);
            if let Some(d) = p.parent() {
                self.ed.set_base_dir(d);
            }
        }
        self.saved = self.ed.text().to_string();
        let root = path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        self.vault.set_root(root);
        self.path = path;
    }

    fn new_doc(&mut self) {
        self.load(None, String::new());
        self.status = "Nouveau document".into();
    }

    fn open(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Markdown", &["md", "markdown", "txt"]).pick_file() else { return };
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                self.status = format!("Ouvert : {}", p.display());
                self.load(Some(p), t);
            }
            Err(e) => self.status = format!("Lecture impossible : {e}"),
        }
    }

    fn save_as(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name(self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("sans-titre.md"));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.save_file() {
            self.write(p);
        }
    }

    fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.write(p),
            None => self.save_as(),
        }
    }

    fn write(&mut self, p: PathBuf) {
        match std::fs::write(&p, self.ed.text()) {
            Ok(()) => {
                self.ed.set_document_path(&p);
                self.saved = self.ed.text().to_string();
                self.status = format!("Enregistré : {}", p.display());
                self.path = Some(p);
            }
            Err(e) => self.status = format!("Écriture impossible : {e}"),
        }
    }

    /// Lance l'action, après confirmation s'il y a des modifications non enregistrées.
    fn request(&mut self, a: Pending) {
        if self.dirty() {
            self.pending = Some(a);
        } else {
            self.run(a);
        }
    }

    fn run(&mut self, a: Pending) {
        match a {
            Pending::New => self.new_doc(),
            Pending::Open => self.open(),
            Pending::Quit => self.quit_ok = true,
            Pending::Goto(p, anchor) => self.goto(p, anchor, true),
            Pending::Back => {
                if let Some(p) = self.history.pop() {
                    self.goto(p, None, false);
                }
            }
        }
    }

    /// Ouvre la note `p` (et rejoint le titre `anchor`) ; `remember` : l'ajouter à l'historique.
    fn goto(&mut self, p: PathBuf, anchor: Option<String>, remember: bool) {
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                if remember && let Some(cur) = self.path.clone() {
                    self.history.push(cur);
                }
                self.status = format!("Ouvert : {}", p.display());
                self.load(Some(p), t);
                self.anchor = anchor;
            }
            Err(e) => self.status = format!("Lecture impossible : {e}"),
        }
    }

    /// Lien `[texte](url)` : adresse web / mail → système ; chemin relatif au fichier ouvert → note ou fichier.
    fn follow_link(&mut self, ctx: &egui::Context, url: &str) {
        let is_web = url.split_once(':').is_some_and(|(sch, _)| sch.len() > 1 && sch.chars().all(|c| c.is_ascii_alphabetic()));
        if is_web {
            ctx.open_url(egui::OpenUrl::new_tab(url));
            return;
        }
        let (file, anchor) = match url.split_once('#') {
            Some((f, a)) => (f, Some(percent_decode(a))),
            None => (url, None),
        };
        let file = percent_decode(file.split('?').next().unwrap_or(""));
        if file.is_empty() {
            self.anchor = anchor; // `#titre` : cette note
            return;
        }
        let base = self.vault.root.borrow().clone();
        let p = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { base.join(&file) };
        if !p.exists() {
            self.status = format!("Fichier introuvable : {}", p.display());
        } else if matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "markdown")) {
            self.request(Pending::Goto(p, anchor));
        } else {
            ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", p.display())));
        }
    }

    /// Lien wiki `[[note#titre]]` : la note est cherchée par son nom dans le dossier du fichier ouvert.
    fn follow_wikilink(&mut self, target: &str) {
        let (name, anchor) = match target.split_once('#') {
            Some((n, a)) => (n, Some(a.to_string())),
            None => (target, None),
        };
        let anchor = anchor.filter(|a| !a.starts_with('^'));
        if name.trim().is_empty() {
            self.anchor = anchor;
        } else if let Some(p) = self.vault.find(name) {
            self.request(Pending::Goto(p, anchor));
        } else {
            self.status = format!("Note introuvable : {name}");
        }
    }

    /// Fait défiler jusqu'au titre demandé quand le plan du document est connu.
    fn scroll_to_anchor(&mut self) {
        let Some(a) = self.anchor.clone() else { return };
        let items = self.ed.toc_items();
        if items.is_empty() {
            return;
        }
        let want = slug(&a);
        match items.iter().find(|t| slug(&t.text) == want).or_else(|| items.iter().find(|t| t.text.trim().eq_ignore_ascii_case(a.trim()))) {
            Some(t) => self.ed.scroll_to_heading(t.index),
            None => self.status = format!("Titre introuvable : {a}"),
        }
        self.anchor = None;
    }

    fn apply_settings(&mut self) {
        self.ed.set_heading_numbers(self.numbers);
        self.ed.set_fold_sections(self.folds);
        self.ed.set_floating_toc(self.toc);
        self.ed.set_source_mode(self.source_mode);
        self.ed.set_plain_link_click(self.plain_click);
        self.ed.set_slash_menu(self.slash);
        self.ed.set_emoji_completion(self.emoji);
        self.ed.set_task_tracking(true);
        self.ed.set_max_width(self.max_width);
        self.ed.set_align(self.align);
        self.ed.set_overflow(self.overflow);
        self.ed.set_wide_blocks(WideBlocks { table: self.wide_tables, ..Default::default() });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        let item = |ui: &mut egui::Ui, label: &str, keys: &str| ui.add(egui::Button::new(label).shortcut_text(keys)).clicked();
        if item(ui, "Nouveau", "⌘N") {
            self.request(Pending::New);
            ui.close();
        }
        if item(ui, "Ouvrir…", "⌘O") {
            self.request(Pending::Open);
            ui.close();
        }
        ui.add_enabled_ui(!self.history.is_empty(), |ui| {
            if ui.add(egui::Button::new("Note précédente").shortcut_text("⇧⌘R")).clicked() {
                self.request(Pending::Back);
                ui.close();
            }
        });
        ui.separator();
        if item(ui, "Enregistrer", "⌘S") {
            self.save();
            ui.close();
        }
        if item(ui, "Enregistrer sous…", "⇧⌘S") {
            self.save_as();
            ui.close();
        }
        ui.add_enabled_ui(self.path.is_some(), |ui| {
            if ui.button("Recharger depuis le disque").clicked() {
                if let Some(p) = self.path.clone() {
                    match std::fs::read_to_string(&p) {
                        Ok(t) => self.load(Some(p), t),
                        Err(e) => self.status = format!("Lecture impossible : {e}"),
                    }
                }
                ui.close();
            }
        });
        ui.separator();
        if item(ui, "Quitter", "⌘Q") {
            self.request(Pending::Quit);
            ui.close();
        }
    }

    fn settings_menu(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.label(egui::RichText::new("Titres").weak());
        changed |= ui.checkbox(&mut self.numbers, "Numéros de titres").changed();
        changed |= ui.checkbox(&mut self.folds, "Sections repliables").changed();
        changed |= ui.checkbox(&mut self.toc, "Sommaire flottant").changed();
        ui.separator();
        ui.label(egui::RichText::new("Édition").weak());
        changed |= ui.checkbox(&mut self.plain_click, "Un clic suit les liens").changed();
        changed |= ui.checkbox(&mut self.slash, "Menu « / »").changed();
        changed |= ui.checkbox(&mut self.emoji, "Complétion des émojis (:nom)").changed();
        changed |= ui.checkbox(&mut self.source_mode, "Mode source brut").changed();
        ui.separator();
        ui.label(egui::RichText::new("Mise en page").weak());
        ui.menu_button("Largeur de la colonne", |ui| {
            for (label, w) in WIDTHS {
                if ui.radio_value(&mut self.max_width, w, label).clicked() {
                    changed = true;
                }
            }
        });
        ui.menu_button("Alignement de la colonne", |ui| {
            for (label, a) in [("Gauche", 0.0), ("Centre", 0.5), ("Droite", 1.0)] {
                if ui.radio_value(&mut self.align, a, label).clicked() {
                    changed = true;
                }
            }
        });
        ui.menu_button("Tableaux et images trop larges", |ui| {
            if ui.radio_value(&mut self.overflow, Overflow::Shrink, "Réduire").clicked() {
                changed = true;
            }
            if ui.radio_value(&mut self.overflow, Overflow::Scroll, "Défilement horizontal").clicked() {
                changed = true;
            }
        });
        changed |= ui.checkbox(&mut self.wide_tables, "Tableaux pleine largeur").changed();
        ui.separator();
        ui.label(egui::RichText::new("Affichage").weak());
        ui.checkbox(&mut self.show_source, "Panneau source (⌘U)");
        ui.menu_button("Thème", |ui| {
            for (label, t) in [("Système", egui::ThemePreference::System), ("Clair", egui::ThemePreference::Light), ("Sombre", egui::ThemePreference::Dark)] {
                if ui.radio_value(&mut self.theme, t, label).clicked() {
                    ui.ctx().set_theme(t);
                }
            }
        });
        if changed {
            self.apply_settings();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // raccourcis (⌘ sur macOS, Ctrl ailleurs)
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        if cmd && pressed(egui::Key::U) {
            self.show_source = !self.show_source;
        }
        if cmd && pressed(egui::Key::S) {
            if shift { self.save_as() } else { self.save() }
        }
        if cmd && pressed(egui::Key::N) {
            self.request(Pending::New);
        }
        if cmd && pressed(egui::Key::O) {
            self.request(Pending::Open);
        }
        if cmd && shift && pressed(egui::Key::R) && !self.history.is_empty() {
            self.request(Pending::Back);
        }
        if cmd && pressed(egui::Key::Q) {
            self.request(Pending::Quit);
        }
        // fermeture de la fenêtre : confirmation s'il y a des modifications
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_ok {
            if self.dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending = Some(Pending::Quit);
            }
        }
        if self.quit_ok {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let name = self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Sans titre").to_string();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{}{name} — egui-md", if self.dirty() { "● " } else { "" })));

        egui::Panel::top("menu").show_inside(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Fichier", |ui| self.file_menu(ui));
                ui.menu_button("Réglages", |ui| self.settings_menu(ui));
            });
        });
        egui::Panel::bottom("status").show_inside(ui, |ui| {
            ui.label(egui::RichText::new(if self.status.is_empty() { name.as_str() } else { self.status.as_str() }).weak().small());
        });
        if self.show_source {
            egui::Panel::right("source").default_size(380.0).show_inside(ui, |ui| {
                ui.label(egui::RichText::new("Source (⌘U)").weak());
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(self.ed.text()).monospace()).wrap());
                });
            });
        }
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let o = self.ed.show(ui);
            if let Some(url) = o.link_clicked {
                self.follow_link(ui.ctx(), &url);
            }
            if let Some(w) = o.wikilink_clicked {
                self.follow_wikilink(&w);
            }
        });
        self.scroll_to_anchor();

        if let Some(a) = self.pending.clone() {
            let mut choice = None;
            egui::Window::new("Modifications non enregistrées").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(&ctx, |ui| {
                ui.label(format!("« {name} » a des modifications non enregistrées."));
                ui.horizontal(|ui| {
                    if ui.button("Enregistrer").clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Abandonner").clicked() {
                        choice = Some(false);
                    }
                    if ui.button("Annuler").clicked() {
                        self.pending = None;
                    }
                });
            });
            match choice {
                Some(true) => {
                    self.save();
                    if !self.dirty() {
                        self.pending = None;
                        self.run(a);
                    }
                }
                Some(false) => {
                    self.pending = None;
                    self.run(a);
                }
                None => {}
            }
        }
    }
}

fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(PathBuf::from);
    let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| SAMPLE.to_string());
    eframe::run_native(
        "egui-md",
        eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 800.0]), ..Default::default() },
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let mut ed = MarkdownEditor::new(&text);
            if let Some(p) = &path {
                ed.set_document_path(p);
                if let Some(d) = p.parent() {
                    ed.set_base_dir(d);
                }
            }
            let root = path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            let vault = Rc::new(Vault { root: RefCell::new(root), cache: RefCell::new(HashMap::new()) });
            let inc = vault.clone();
            ed.set_include_resolver(move |name| {
                let name = name.split('#').next().unwrap_or("");
                match inc.find(name) {
                    Some(p) => std::fs::read_to_string(p).ok(),
                    None => (name == "Autre note").then(|| "# Autre note\n\n## Section\n\nContenu **inclus** depuis une autre note.\n".to_string()),
                }
            });
            ed.set_wikilink_host(Wiki(vault.clone()));
            let saved = ed.text().to_string();
            let mut app = App {
                ed,
                path,
                saved,
                pending: None,
                vault,
                history: vec![],
                anchor: None,
                quit_ok: false,
                status: String::new(),
                show_source: false,
                source_mode: false,
                numbers: true,
                folds: false,
                toc: true,
                plain_click: true,
                slash: true,
                emoji: true,
                max_width: Some(760.0),
                align: 0.5,
                overflow: Overflow::Shrink,
                wide_tables: false,
                theme: egui::ThemePreference::System,
            };
            app.apply_settings();
            Ok(Box::new(app))
        }),
    )
}

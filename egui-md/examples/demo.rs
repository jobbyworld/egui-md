//! cargo run -p egui-md --example demo -- [fichier.md]
use eframe::egui;
use egui_md::md_core::frontmatter::Value;
use egui_md::{MarkdownEditor, PropCtx, PropType, PropertyHost};

/// Hôte de démonstration : types, widgets personnalisés (étoiles, personne) et formatter.
struct Host;

impl PropertyHost for Host {
    fn type_of(&self, key: &str, value: &Value) -> PropType {
        match key {
            "tags" => PropType::Tags,
            "status" => PropType::Select(vec!["idée".into(), "en cours".into(), "terminé".into()]),
            "due" => PropType::Date,
            "parcours" => {
                PropType::Select(vec!["debutant".into(), "avancé".into(), "expert".into()])
            }
            "done" => PropType::Checkbox,
            "rating" => PropType::Custom("stars".into()),
            "owner" => PropType::Custom("person".into()),
            _ => PropType::infer(value),
        }
    }

    /// Widgets de l'hôte : 5 étoiles pour `rating`, liste de personnes pour `owner`.
    fn editor(&self, ui: &mut egui::Ui, cx: &PropCtx<'_>, value: &mut Value) -> Option<bool> {
        match cx.ty {
            PropType::Custom(t) if t == "stars" => {
                let n = match value {
                    Value::Number(n) => *n as usize,
                    _ => 0,
                };
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for i in 1..=5 {
                        let star = egui::Button::new(
                            egui::RichText::new(if i <= n { "★" } else { "☆" })
                                .size(18.0)
                                .color(egui::Color32::from_rgb(240, 190, 40)),
                        )
                        .frame(false);
                        if ui.add_enabled(!cx.read_only, star).clicked() {
                            *value = if i == n {
                                Value::Empty
                            } else {
                                Value::Number(i as f64)
                            };
                            changed = true;
                        }
                    }
                });
                Some(changed)
            }
            PropType::Custom(t) if t == "person" => {
                let cur = value.to_text();
                let mut changed = false;
                egui::ComboBox::from_id_salt(cx.id.with("person"))
                    .selected_text(format!("👤 {}", if cur.is_empty() { "—" } else { &cur }))
                    .show_ui(ui, |ui| {
                        for p in ["alice", "bob", "carol"] {
                            if ui.selectable_label(cur == p, p).clicked() {
                                *value = Value::Text(p.into());
                                changed = true;
                            }
                        }
                    });
                Some(changed)
            }
            _ => None,
        }
    }

    /// Formatter : les tags sont écrits en minuscules, en liste sur une ligne.
    fn format(&self, _key: &str, ty: &PropType, value: &Value) -> Option<String> {
        match (ty, value) {
            (PropType::Tags, Value::List(l)) => Some(format!(
                "[{}]",
                l.iter()
                    .map(|s| s.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => None,
        }
    }

    fn suggestions(&self, key: &str, _ty: &PropType) -> Vec<String> {
        if key == "tags" {
            ["rust", "egui", "markdown", "obsidian", "typora", "mermaid"]
                .map(String::from)
                .to_vec()
        } else {
            vec![]
        }
    }

    fn known_keys(&self) -> Vec<(String, PropType)> {
        [
            "tags", "status", "due", "rating", "done", "owner", "aliases",
        ]
        .iter()
        .map(|k| (k.to_string(), self.type_of(k, &Value::Empty)))
        .collect()
    }
}

const SAMPLE: &str = "---\ntitle: Démo\ntags: [Rust, egui]\nstatus: en cours\ndue: 2025-03-01\nrating: 3\ndone: false\nowner: alice\nparcours: debutant\n# commentaire conservé\nmeta:\n  k: v\n---\n\n# egui-md\n\n[TOC]\n\nÉdition **directement** dans le *rendu*. Lien : [egui](https://egui.rs) (un clic).\n\n## Tâches\n\n- [ ] première tâche\n- [x] tâche **faite**\n  - [ ] sous-tâche\n\n> Une citation\n> sur deux lignes\n\n---\n\n## Callouts\n\n> [!warning] Attention\n> Un callout avec du **texte** et du code :\n>\n> ```rust\n> let x = 1;\n> ```\n\n> [!tip]- Repliable (clic sur la flèche)\n> Contenu caché au départ.\n\n- une liste avec du code\n\n  ```py\n  print(\"dans un item\")\n  ```\n\n- [ ] item tâche\n\n## Table\n\n| Nom | Rôle | Statut |\n|:----|:----:|-------:|\n| md-core | modèle | ok |\n| egui-md | widget | en cours |\n\n## Parcours\n\nContenu selon la propriété `parcours` (changez-la dans les propriétés) :\n\n![[parcours#{parcours}]]\n\n## Vues (format étendu)\n\n![[taches-{parcours}.vues#Kanban]]\n\n## Wikilinks\n\nVoir [[Accueil]], [[note-incluse#Section B|la section B]] et [[note-fantôme]] (orphelin, en orange). Tapez `[[` pour l'autocomplétion ; Un clic pour suivre.\n\n## Image\n\n![logo](logo.svg)\n\n## Mermaid\n\n```mermaid\ngraph TD\n    A[Texte] --> B{Bloc ?}\n    B -->|code| C[Code]\n    B -->|table| D[Table]\n    B -->|diagramme| E[Mermaid]\n```\n\n## Inclusion\n\n![[note-incluse#Section B]]\n\n## Code\n\n```gherkin\nFeature: Panier\n  Scenario: Ajout\n    Given un panier vide\n    When j'ajoute \"2\" articles\n    Then le total est <total>\n```\n\nFin.\n";

const PARCOURS: &str = "# Parcours\n\n## debutant\n\nBienvenue ! On commence par les **bases**. Cette note hérite de `{parcours}` : ![[parcours#{parcours}-annexe]]\n\n## debutant-annexe\n\n- [ ] installer l'outil\n\n## avancé\n\nOn aborde les **patterns** avancés.\n\n## expert\n\nInternals, performances et extensions.\n";

const INCLUDED: &str = "# Note incluse\n\nintro\n\n## Section A\n\ntexte A\n\n## Section B\n\nContenu **inclus** en lecture seule :\n\n- [x] fait\n- [ ] à faire\n\n```mermaid\npie\n  \"a\": 3\n  \"b\": 5\n```\n";

const NOTES: &[&str] = &[
    "Accueil",
    "Idées",
    "Roadmap",
    "note-incluse",
    "Réunion 2025-03",
];

/// Démo du hook d'inclusions de format étendu : un vrai hôte dessinerait ici sa vue (tableau, kanban…).
struct Embeds;

impl egui_md::EmbedHost for Embeds {
    fn handles(&self, ext: &str) -> bool {
        matches!(ext, "vues" | "base")
    }
    fn show(&self, ui: &mut egui::Ui, cx: &egui_md::EmbedCtx<'_>) {
        ui.label(egui::RichText::new(format!("Vue .{} : {}", cx.ext, cx.target)).strong());
        ui.label(format!(
            "vue / section : {}",
            cx.section.unwrap_or("(défaut)")
        ));
        ui.label(format!(
            "fichier : {}",
            cx.path
                .as_ref()
                .map_or("(dossier inconnu)".into(), |p| p.display().to_string())
        ));
        let fm: Vec<String> = cx
            .frontmatter
            .iter()
            .map(|e| format!("{}={}", e.key, e.value.to_text()))
            .collect();
        ui.label(format!("frontmatter : {}", fm.join(", ")));
        ui.label(format!("lecture seule : {}", cx.read_only));
    }
}

struct Wiki;

impl egui_md::WikiHost for Wiki {
    fn exists(&self, target: &str) -> Option<bool> {
        Some(NOTES.iter().any(|n| n.eq_ignore_ascii_case(target)))
    }
    fn suggest(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        NOTES
            .iter()
            .filter(|n| n.to_lowercase().contains(&q))
            .map(|n| n.to_string())
            .collect()
    }
}

struct App {
    ed: MarkdownEditor,
    path: Option<std::path::PathBuf>,
    status: String,
    narrow: bool,
    scroll: bool,
    numbers: bool,
    fold: bool,
    floating_toc: bool,
    /// panneau « Code » : tout le Markdown (frontmatter compris) dans un champ de code, synchronisé avec l'éditeur
    code: bool,
    code_text: String,
    /// le texte que l'éditeur et le champ de code avaient en commun à la dernière frame
    code_synced: String,
    /// menu contextuel : position d'ouverture et champ qui avait le focus
    menu: Option<(egui::Pos2, Option<egui::Id>)>,
    /// action du menu à jouer au début de la frame suivante (l'éditeur a alors retrouvé le focus)
    pending: Option<egui::Event>,
    /// « Coller du markdown » demandé : le texte du presse-papiers arrive (événement `Paste`) à la frame suivante, il est
    /// alors collé comme des blocs et n'est pas donné au champ de texte
    paste_markdown: u8,
}

/// Les fins de ligne finales ne comptent pas pour savoir si l'éditeur et le champ de code diffèrent
fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('\n') == b.trim_end_matches('\n')
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // couper / copier / coller du menu contextuel : les mêmes événements que les raccourcis du clavier
        raw_input.events.extend(self.pending.take());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui_extras::install_image_loaders(&ctx);
        if self.paste_markdown > 0 {
            let text = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None }));
            if let Some(text) = text {
                // le texte est du Markdown : ses blocs sont insérés, le champ de texte ne le reçoit pas
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
                self.status = if self.ed.paste_markdown(&text) { "markdown collé".into() } else { "rien à coller".into() };
                self.paste_markdown = 0;
            } else {
                self.paste_markdown -= 1;
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            if let Some(p) = &self.path {
                self.status = match std::fs::write(p, self.ed.to_markdown()) {
                    Ok(_) => format!("enregistré : {}", p.display()),
                    Err(e) => format!("erreur : {e}"),
                };
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::V)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            self.paste_markdown = 30;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Slash)) {
            self.ed.set_source_mode(!self.ed.is_source_mode());
        }
        egui::Panel::left("toc").default_size(220.0).show(ui, |ui| {
            let src = self.ed.is_source_mode();
            if ui.selectable_label(src, "Mode source (Cmd+/)").clicked() {
                self.ed.set_source_mode(!src);
            }
            if ui.checkbox(&mut self.narrow, "Colonne 640 px").changed() {
                self.ed.set_max_width(self.narrow.then_some(640.0));
            }
            if ui
                .checkbox(&mut self.scroll, "Défiler si ça dépasse")
                .changed()
            {
                self.ed.set_overflow(if self.scroll {
                    egui_md::Overflow::Scroll
                } else {
                    egui_md::Overflow::Shrink
                });
            }
            if ui.checkbox(&mut self.numbers, "Numéroter les titres").changed() {
                self.ed.set_heading_numbers(self.numbers);
            }
            if ui.checkbox(&mut self.floating_toc, "Sommaire flottant").changed() {
                self.ed.set_floating_toc(self.floating_toc);
            }
            if ui.checkbox(&mut self.fold, "Sections repliables").changed() {
                self.ed.set_fold_sections(self.fold);
            }
            if self.fold {
                ui.horizontal(|ui| {
                    if ui.small_button("Tout replier").clicked() {
                        self.ed.fold_all(true);
                    }
                    if ui.small_button("Tout déplier").clicked() {
                        self.ed.fold_all(false);
                    }
                });
            }
            ui.checkbox(&mut self.code, "Code (front matter inclus)");
            if ui.button("+ propriétés").clicked() {
                self.ed.add_frontmatter();
            }
            ui.heading("Plan");
            // la même numérotation que le bloc [TOC] et que les numéros de titres, option cochée ou non
            for e in self.ed.doc.numbered_outline() {
                ui.horizontal(|ui| {
                    ui.add_space(10.0 * e.depth as f32);
                    ui.weak(&e.number);
                    if ui.link(&e.text).clicked() {
                        self.ed.scroll_to_block(e.block);
                    }
                });
            }
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            let sel = self
                .ed
                .selected_blocks()
                .map(|r| format!(" | blocs sélectionnés {}..={}", r.start(), r.end()))
                .unwrap_or_default();
            ui.label(format!(
                "{} blocs{sel} | {}",
                self.ed.doc.blocks.len(),
                self.status
            ));
        });
        // panneau « Code » : tout le fichier, front matter compris, à gauche du rendu (éditable dans les deux sens)
        if self.code && !self.ed.is_source_mode() {
            let current = self.ed.to_markdown();
            if !same(&current, &self.code_synced) || self.code_text.is_empty() && !current.trim().is_empty() {
                // l'éditeur a changé : le champ de code suit
                self.code_text = current.clone();
                self.code_synced = current;
            }
            egui::Panel::right("code").default_size(420.0).resizable(true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Code");
                    ui.weak("Markdown complet");
                });
                let mut edited = false;
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    edited = ui
                        .add(
                            egui::TextEdit::multiline(&mut self.code_text)
                                .id(egui::Id::new("demo-code"))
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(30)
                                .lock_focus(true),
                        )
                        .changed();
                });
                if edited {
                    // le champ de code a changé : l'éditeur relit tout le texte
                    self.ed.set_markdown(&self.code_text);
                    self.code_synced = self.code_text.clone();
                    self.status = "modifié (Cmd+S pour enregistrer)".into();
                }
            });
        } else if !self.code {
            self.code_synced.clear();
            self.code_text.clear();
        }
        egui::CentralPanel::default().show(ui, |ui| {
            // menu contextuel : clic droit dans l'éditeur
            let area = ui.max_rect();
            if ctx.input(|i| i.pointer.secondary_clicked()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()).filter(|p| area.contains(*p)) {
                    self.menu = Some((pos, ctx.memory(|m| m.focused())));
                }
            }
            let out = self.ed.show(ui);
            if let Some(url) = out.link_clicked {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            if let Some(w) = out.wikilink_clicked {
                self.status = format!("wikilink suivi : {w}");
            }
            if out.changed {
                self.status = "modifié (Cmd+S pour enregistrer)".into();
            }
        });
        self.context_menu(&ctx);
    }
}

impl App {
    /// Couper, copier, coller, tout sélectionner : le clic sur un bouton prendrait le focus du champ de texte, donc le
    /// menu le lui rend et l'événement (`Cut`, `Copy`, `Paste`) est joué au début de la frame suivante
    fn context_menu(&mut self, ctx: &egui::Context) {
        let Some((pos, focus)) = self.menu else { return };
        let mut action: Option<egui::Event> = None;
        let mut close = false;
        let mut select_all = false;
        let mut md_paste = false;
        let area = egui::Area::new(egui::Id::new("demo-context-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(170.0);
                ui.style_mut().spacing.button_padding = egui::vec2(8.0, 4.0);
                if ui.add(egui::Button::new("Couper").shortcut_text("Ctrl+X").frame(false)).clicked() {
                    action = Some(egui::Event::Cut);
                }
                if ui.add(egui::Button::new("Copier").shortcut_text("Ctrl+C").frame(false)).clicked() {
                    action = Some(egui::Event::Copy);
                }
                if ui.add(egui::Button::new("Coller").shortcut_text("Ctrl+V").frame(false)).clicked() {
                    // le texte du presse-papiers est donné par le système à la frame suivante
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    close = true;
                }
                if ui.add(egui::Button::new("Coller du markdown").shortcut_text("Ctrl+Maj+V").frame(false)).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    self.paste_markdown = 30;
                    md_paste = true;
                    close = true;
                }
                ui.separator();
                if ui.add(egui::Button::new("Tout sélectionner").shortcut_text("Ctrl+A").frame(false)).clicked() {
                    select_all = true;
                }
            });
        });
        if action.is_some() || select_all {
            close = true;
        }
        if let Some(e) = action {
            self.pending = Some(e);
        }
        if select_all {
            // Ctrl+A passe par le clavier de l'éditeur : un événement touche
            self.pending = Some(egui::Event::Key {
                key: egui::Key::A,
                physical_key: Some(egui::Key::A),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            });
        }
        if close {
            // le Markdown collé est inséré en blocs : le champ de texte ne doit pas le recevoir, il ne retrouve pas le focus
            if let Some(id) = focus.filter(|_| !md_paste) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            self.menu = None;
        } else if ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape))
            && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| area.response.rect.contains(p)))
            && !ctx.input(|i| i.pointer.secondary_pressed())
        {
            self.menu = None;
        }
    }
}

fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let src = path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| SAMPLE.to_string());
    let base = path
        .as_ref()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| {
            std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples"))
        });
    eframe::run_native(
        "egui-md demo",
        eframe::NativeOptions::default(),
        Box::new(move |_| {
            let mut ed = MarkdownEditor::new(&src);
            ed.set_base_dir(base.clone());
            ed.set_floating_toc(true);
            ed.set_property_host(Host);
            ed.set_wikilink_host(Wiki);
            ed.set_embed_host(Embeds);
            if let Some(p) = &path {
                ed.set_document_path(p.clone());
            }
            let vault = base.clone();
            ed.set_include_resolver(move |name| {
                if name == "parcours" {
                    return Some(PARCOURS.to_string());
                }
                if name == "note-incluse" {
                    return Some(INCLUDED.to_string());
                }
                std::fs::read_to_string(vault.join(format!("{name}.md"))).ok()
            });
            Ok(Box::new(App {
                ed,
                path,
                status: String::new(),
                narrow: false,
                numbers: false,
                fold: false,
                floating_toc: true,
                code: false,
                code_text: String::new(),
                code_synced: String::new(),
                menu: None,
                pending: None,
                paste_markdown: 0,
                scroll: false,
            }))
        }),
    )
}

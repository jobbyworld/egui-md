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

const SAMPLE: &str = "---\ntitle: Démo\ntags: [Rust, egui]\nstatus: en cours\ndue: 2025-03-01\nrating: 3\ndone: false\nowner: alice\nparcours: debutant\n# commentaire conservé\nmeta:\n  k: v\n---\n\n# egui-md\n\n[TOC]\n\nÉdition **directement** dans le *rendu*. Lien : [egui](https://egui.rs) (Cmd+clic).\n\n## Tâches\n\n- [ ] première tâche\n- [x] tâche **faite**\n  - [ ] sous-tâche\n\n> Une citation\n> sur deux lignes\n\n---\n\n## Callouts\n\n> [!warning] Attention\n> Un callout avec du **texte** et du code :\n>\n> ```rust\n> let x = 1;\n> ```\n\n> [!tip]- Repliable (clic sur la flèche)\n> Contenu caché au départ.\n\n- une liste avec du code\n\n  ```py\n  print(\"dans un item\")\n  ```\n\n- [ ] item tâche\n\n## Table\n\n| Nom | Rôle | Statut |\n|:----|:----:|-------:|\n| md-core | modèle | ok |\n| egui-md | widget | en cours |\n\n## Parcours\n\nContenu selon la propriété `parcours` (changez-la dans les propriétés) :\n\n![[parcours#{parcours}]]\n\n## Vues (format étendu)\n\n![[taches-{parcours}.vues#Kanban]]\n\n## Wikilinks\n\nVoir [[Accueil]], [[note-incluse#Section B|la section B]] et [[note-fantôme]] (orphelin, en orange). Tapez `[[` pour l'autocomplétion ; Cmd+clic pour suivre.\n\n## Image\n\n![logo](logo.svg)\n\n## Mermaid\n\n```mermaid\ngraph TD\n    A[Texte] --> B{Bloc ?}\n    B -->|code| C[Code]\n    B -->|table| D[Table]\n    B -->|diagramme| E[Mermaid]\n```\n\n## Inclusion\n\n![[note-incluse#Section B]]\n\n## Code\n\n```gherkin\nFeature: Panier\n  Scenario: Ajout\n    Given un panier vide\n    When j'ajoute \"2\" articles\n    Then le total est <total>\n```\n\nFin.\n";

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
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui_extras::install_image_loaders(&ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            if let Some(p) = &self.path {
                self.status = match std::fs::write(p, self.ed.to_markdown()) {
                    Ok(_) => format!("enregistré : {}", p.display()),
                    Err(e) => format!("erreur : {e}"),
                };
            }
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
            if ui.button("+ propriétés").clicked() {
                self.ed.add_frontmatter();
            }
            ui.heading("Plan");
            let outline: Vec<(usize, u8, String)> = self
                .ed
                .doc
                .outline()
                .into_iter()
                .map(|(i, h)| (i, h.level, h.text.clone()))
                .collect();
            for (idx, level, text) in outline {
                ui.horizontal(|ui| {
                    ui.add_space(8.0 * (level as f32 - 1.0));
                    if ui.link(text).clicked() {
                        self.ed.scroll_to_block(idx);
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
        egui::CentralPanel::default().show(ui, |ui| {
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
                scroll: false,
            }))
        }),
    )
}

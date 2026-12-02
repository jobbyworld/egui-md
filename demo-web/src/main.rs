//! Démo d'egui-md, native (`cargo run -p egui-md-demo-web`) et web (`trunk serve` dans `demo-web/`).
//! Tout est en mémoire : pas d'accès aux fichiers, donc identique dans le navigateur.

use eframe::egui;
use egui_md::{MarkdownEditor, Overflow, PropType, WikiHost};
use std::collections::HashMap;

const SAMPLE: &str = include_str!("sample.md");
const INCLUDED: &str = "# Parcours\n\n## debutant\n\nBienvenue ! On commence par les **bases**.\n\n- [ ] installer l'outil\n- [ ] lancer l'exemple\n\n## avancé\n\nOn aborde les **patterns** avancés.\n\n## expert\n\nInternals, performances et extensions.\n";
const NOTES: &[&str] = &["Accueil", "Idées", "Roadmap", "parcours"];

struct Wiki;

impl WikiHost for Wiki {
    fn exists(&self, target: &str) -> Option<bool> {
        Some(NOTES.iter().any(|n| n.eq_ignore_ascii_case(target)))
    }
    fn suggest(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        NOTES.iter().filter(|n| n.to_lowercase().contains(&q)).map(|n| n.to_string()).collect()
    }
}

struct App {
    ed: MarkdownEditor,
    narrow: bool,
    scroll: bool,
    status: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        cc.egui_ctx.include_bytes("bytes://logo.svg", include_bytes!("../logo.svg"));
        let mut ed = MarkdownEditor::new(SAMPLE);
        let mut types: HashMap<String, PropType> = HashMap::new();
        types.insert("tags".into(), PropType::Tags);
        types.insert("status".into(), PropType::Select(vec!["idée".into(), "en cours".into(), "terminé".into()]));
        types.insert("parcours".into(), PropType::Select(vec!["debutant".into(), "avancé".into(), "expert".into()]));
        types.insert("due".into(), PropType::Date);
        ed.set_property_types(types);
        ed.set_wikilink_host(Wiki);
        ed.set_include_resolver(|name| (name == "parcours").then(|| INCLUDED.to_string()));
        App { ed, narrow: false, scroll: false, status: "Édition directement dans le rendu · Cmd/Ctrl+F : rechercher · / : insérer un bloc".into() }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("toc").default_size(210.0).show(ui, |ui| {
            ui.heading("egui-md");
            let src = self.ed.is_source_mode();
            if ui.selectable_label(src, "Mode source").clicked() {
                self.ed.set_source_mode(!src);
            }
            if ui.checkbox(&mut self.narrow, "Colonne 640 px").changed() {
                self.ed.set_max_width(self.narrow.then_some(640.0));
            }
            if ui.checkbox(&mut self.scroll, "Défiler si ça dépasse").changed() {
                self.ed.set_overflow(if self.scroll { Overflow::Scroll } else { Overflow::Shrink });
            }
            ui.separator();
            let outline: Vec<(usize, u8, String)> = self.ed.doc.outline().into_iter().map(|(i, h)| (i, h.level, h.text.clone())).collect();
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
            ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let out = self.ed.show(ui);
            if let Some(url) = out.link_clicked {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            if let Some(w) = out.wikilink_clicked {
                self.status = format!("wikilink suivi : {w}");
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    eframe::run_native("egui-md démo", eframe::NativeOptions::default(), Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().expect("pas de window").document().expect("pas de document");
        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("canvas introuvable")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("the_canvas_id n'est pas un canvas");
        let result = eframe::WebRunner::new().start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(App::new(cc))))).await;
        if let Some(loading) = document.get_element_by_id("loading") {
            match result {
                Ok(_) => loading.remove(),
                Err(e) => loading.set_inner_html(&format!("Erreur au démarrage : {e:?}")),
            }
        }
    });
}

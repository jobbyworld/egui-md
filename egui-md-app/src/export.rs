//! L'export PDF : une fenêtre d'options, puis le rendu d'egui-md-pdf dans un thread (la fenêtre ne se fige pas). Le
//! thread a son propre éditeur, branché sur les notes du dossier comme celui de la fenêtre.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use eframe::egui;
use egui_md_pdf::{Bar, Cover, Geo, Options, Theme};

#[derive(Clone, Copy, PartialEq)]
pub enum Paper {
    A4,
    A5,
    Letter,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Light,
    Print,
    Dark,
}

/// Les choix de la fenêtre d'export (gardés d'un export à l'autre).
#[derive(Clone)]
pub struct Settings {
    pub paper: Paper,
    pub landscape: bool,
    pub look: Look,
    pub cover: bool,
    pub toc: bool,
    pub numbers: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { paper: Paper::A4, landscape: false, look: Look::Light, cover: false, toc: false, numbers: true }
    }
}

impl Settings {
    fn options(&self) -> Options {
        let mut geo = match self.paper {
            Paper::A4 => Geo::a4(),
            Paper::A5 => Geo::parse("a5").unwrap(),
            Paper::Letter => Geo::letter(),
        };
        if self.landscape {
            geo = geo.landscape();
        }
        Options {
            geo,
            theme: match self.look {
                Look::Light => Theme::light(),
                Look::Print => Theme::print(),
                Look::Dark => Theme::dark(),
            },
            cover: self.cover.then(Cover::default),
            toc: self.toc.then(|| ("Table des matières".to_string(), 3)),
            footer: self.numbers.then(Bar::page_numbers),
            ..Options::default()
        }
    }

    pub fn encode(&self) -> String {
        let paper = match self.paper {
            Paper::A4 => "a4",
            Paper::A5 => "a5",
            Paper::Letter => "letter",
        };
        let look = match self.look {
            Look::Light => "light",
            Look::Print => "print",
            Look::Dark => "dark",
        };
        format!("{paper} {look} {} {} {} {}", self.landscape, self.cover, self.toc, self.numbers)
    }

    pub fn parse(s: &str) -> Self {
        let w: Vec<&str> = s.split(' ').collect();
        let mut out = Self::default();
        if w.len() == 6 {
            out.paper = match w[0] {
                "a5" => Paper::A5,
                "letter" => Paper::Letter,
                _ => Paper::A4,
            };
            out.look = match w[1] {
                "print" => Look::Print,
                "dark" => Look::Dark,
                _ => Look::Light,
            };
            let b = |i: usize| w[i] == "true";
            (out.landscape, out.cover, out.toc, out.numbers) = (b(2), b(3), b(4), b(5));
        }
        out
    }
}

/// Un export en cours : son fichier et la réponse du thread.
pub struct Running {
    pub out: PathBuf,
    rx: mpsc::Receiver<Result<usize, String>>,
}

impl Running {
    /// La fin de l'export, quand elle est arrivée : le nombre de pages ou l'erreur.
    pub fn poll(&self) -> Option<Result<usize, String>> {
        self.rx.try_recv().ok()
    }
}

/// Lance l'export de `text` (le document `path`, s'il en a un) vers `out`.
pub fn start(ctx: &egui::Context, text: String, path: Option<PathBuf>, out: PathBuf, settings: &Settings) -> Running {
    let (tx, rx) = mpsc::channel();
    let options = settings.options();
    let ctx = ctx.clone();
    let target = out.clone();
    std::thread::spawn(move || {
        let result = (|| {
            let mut editor = egui_md::MarkdownEditor::new(&text);
            let root = path.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
            let vault = crate::vault::Vault::new(root);
            crate::vault::attach(&mut editor, path.as_deref(), &vault);
            let pdf = egui_md_pdf::build(&mut editor, &options)?;
            std::fs::write(&target, &pdf.bytes).map_err(|e| format!("{} : {e}", target.display()))?;
            Ok(pdf.pages)
        })();
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    Running { out, rx }
}

/// La fenêtre d'options. Renvoie vrai quand « Exporter… » est choisi, faux pour « Annuler » ; None tant qu'elle est
/// ouverte.
pub fn dialog(ctx: &egui::Context, s: &mut Settings) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("export-pdf")).show(ctx, |ui| {
        ui.set_width(320.0);
        ui.heading("Exporter en PDF");
        ui.add_space(10.0);
        egui::Grid::new("export-grid").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            ui.label("Format");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.paper, Paper::A4, "A4");
                ui.selectable_value(&mut s.paper, Paper::A5, "A5");
                ui.selectable_value(&mut s.paper, Paper::Letter, "Letter");
            });
            ui.end_row();
            ui.label("Orientation");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.landscape, false, "Portrait");
                ui.selectable_value(&mut s.landscape, true, "Paysage");
            });
            ui.end_row();
            ui.label("Apparence");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.look, Look::Light, "Claire");
                ui.selectable_value(&mut s.look, Look::Print, "Impression");
                ui.selectable_value(&mut s.look, Look::Dark, "Sombre");
            });
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.checkbox(&mut s.cover, "Page de garde");
        ui.checkbox(&mut s.toc, "Table des matières");
        ui.checkbox(&mut s.numbers, "Numéros de page");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("Exporter…").fill(ui.visuals().selection.bg_fill)).clicked() {
                    answer = Some(true);
                }
                if ui.button("Annuler").clicked() {
                    answer = Some(false);
                }
            });
        });
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
    }
    answer
}

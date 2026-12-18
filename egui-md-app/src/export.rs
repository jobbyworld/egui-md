//! L'export PDF : une fenêtre d'options, puis le rendu d'egui-md-pdf dans un thread (la fenêtre ne se fige pas). Le
//! thread a son propre éditeur, branché sur les notes du dossier comme celui de la fenêtre.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use eframe::egui;
use eframe::egui::Color32;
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
    /// couleur principale, des titres, des liens (None : celles du thème)
    pub accent: Option<Color32>,
    pub heading: Option<Color32>,
    pub link: Option<Color32>,
    /// le logo de la page de garde et sa hauteur en points
    pub logo: Option<PathBuf>,
    pub logo_height: f32,
    /// gauche, centre, droite
    pub header: [String; 3],
    pub footer: [String; 3],
    /// l'onglet ouvert, et le dernier champ de barre choisi (0..6) où vont les variables
    tab: Tab,
    field: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Document,
    Custom,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            landscape: false,
            look: Look::Light,
            cover: false,
            toc: false,
            accent: None,
            heading: None,
            link: None,
            logo: None,
            logo_height: 60.0,
            header: Default::default(),
            footer: [String::new(), "{page} / {pages}".into(), String::new()],
            tab: Tab::Document,
            field: 4,
        }
    }
}

fn bar(slots: &[String; 3]) -> Option<Bar> {
    slots.iter().any(|s| !s.trim().is_empty()).then(|| Bar { left: slots[0].clone(), center: slots[1].clone(), right: slots[2].clone() })
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

impl Settings {
    fn options(&self, stem: Option<String>) -> Options {
        let mut geo = match self.paper {
            Paper::A4 => Geo::a4(),
            Paper::A5 => Geo::parse("a5").unwrap(),
            Paper::Letter => Geo::letter(),
        };
        if self.landscape {
            geo = geo.landscape();
        }
        let mut theme = match self.look {
            Look::Light => Theme::light(),
            Look::Print => Theme::print(),
            Look::Dark => Theme::dark(),
        };
        (theme.accent, theme.heading, theme.link) = (self.accent, self.heading, self.link);
        Options {
            geo,
            theme,
            cover: self.cover.then(|| Cover {
                logo: self.logo.clone().filter(|p| p.exists()),
                logo_height: Some(self.logo_height),
                ..Cover::default()
            }),
            toc: self.toc.then(|| ("Table des matières".to_string(), 3)),
            header: bar(&self.header),
            footer: bar(&self.footer),
            stem,
            ..Options::default()
        }
    }

    /// Une ligne `format apparence paysage couverture sommaire numéros`, puis une ligne `clé=valeur` par réglage.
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
        let mut out = format!("{paper} {look} {} {} {} true", self.landscape, self.cover, self.toc);
        for (key, c) in [("accent", self.accent), ("heading", self.heading), ("link", self.link)] {
            if let Some(c) = c {
                out += &format!("\n{key}={}", hex(c));
            }
        }
        if let Some(logo) = &self.logo {
            out += &format!("\nlogo={}", logo.display());
        }
        out += &format!("\nlogo_height={}", self.logo_height);
        out += &format!("\nheader={}", self.header.join("\t"));
        out += &format!("\nfooter={}", self.footer.join("\t"));
        out
    }

    pub fn parse(s: &str) -> Self {
        let mut lines = s.lines();
        let w: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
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
            (out.landscape, out.cover, out.toc) = (b(2), b(3), b(4));
            // les anciens réglages : sans numéros de page, un pied vide
            if !b(5) {
                out.footer = Default::default();
            }
        }
        let slots = |v: &str| {
            let mut it = v.split('\t').map(str::to_string);
            [(); 3].map(|_| it.next().unwrap_or_default())
        };
        for line in lines {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key {
                "accent" => out.accent = parse_hex(value),
                "heading" => out.heading = parse_hex(value),
                "link" => out.link = parse_hex(value),
                "logo" => out.logo = Some(PathBuf::from(value)),
                "logo_height" => out.logo_height = value.parse().unwrap_or(60.0),
                "header" => out.header = slots(value),
                "footer" => out.footer = slots(value),
                _ => {}
            }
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
pub fn start(ctx: &egui::Context, text: String, path: Option<PathBuf>, out: PathBuf, settings: &Settings, sheet: egui_md::StyleSheet, faces: Option<egui_md::fonts::Faces>) -> Running {
    let (tx, rx) = mpsc::channel();
    let stem = path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned());
    let mut options = settings.options(stem);
    // le PDF a la police de l'écran
    options.text_faces = faces;
    let ctx = ctx.clone();
    let target = out.clone();
    std::thread::spawn(move || {
        let result = (|| {
            let mut editor = egui_md::MarkdownEditor::new(&text);
            // le PDF a le rendu de l'écran
            editor.set_style_sheet(sheet);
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

/// Les variables des en-têtes et pieds de page : (texte inséré, nom affiché).
const VARIABLES: [(&str, &str); 8] = [
    ("{title}", "Titre"),
    ("{author}", "Auteur"),
    ("{date}", "Date"),
    ("{stem}", "Nom du fichier"),
    ("{chapter}", "Chapitre"),
    ("{section}", "Section"),
    ("{page}", "Page"),
    ("{pages}", "Nombre de pages"),
];

/// La fenêtre d'options. Renvoie vrai quand « Exporter… » est choisi, faux pour « Annuler » ; None tant qu'elle est
/// ouverte. `text` et `stem` servent à l'aperçu des en-têtes et pieds de page.
pub fn dialog(ctx: &egui::Context, s: &mut Settings, text: &str, stem: Option<&str>) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("export-pdf")).show(ctx, |ui| {
        ui.set_width(if s.tab == Tab::Custom { 470.0 } else { 340.0 });
        ui.heading("Exporter en PDF");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.tab, Tab::Document, "Document");
            ui.selectable_value(&mut s.tab, Tab::Custom, "Personnaliser");
        });
        ui.separator();
        match s.tab {
            Tab::Document => document_tab(ui, s),
            Tab::Custom => custom_tab(ui, s, text, stem),
        }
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

fn document_tab(ui: &mut egui::Ui, s: &mut Settings) {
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
    let mut numbers = s.footer.iter().any(|f| f.contains("{page}"));
    if ui.checkbox(&mut numbers, "Numéros de page").changed() {
        if numbers {
            s.footer[1] = "{page} / {pages}".into();
        } else {
            for f in &mut s.footer {
                *f = f.replace("{page} / {pages}", "").replace("{pages}", "").replace("{page}", "").trim().to_string();
            }
        }
    }
}

/// Une couleur à choisir, ou celle du thème.
fn color_row(ui: &mut egui::Ui, label: &str, color: &mut Option<Color32>, theme: Color32) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut c = color.unwrap_or(theme);
        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
            *color = Some(c);
        }
        match color {
            Some(c) => {
                ui.monospace(hex(*c));
                if ui.small_button("×").on_hover_text("Revenir à la couleur du thème").clicked() {
                    *color = None;
                }
            }
            None => {
                ui.weak("celle du thème");
            }
        }
    });
    ui.end_row();
}

fn custom_tab(ui: &mut egui::Ui, s: &mut Settings, text: &str, stem: Option<&str>) {
    let v = match s.look {
        Look::Dark => egui::Visuals::dark(),
        _ => egui::Visuals::light(),
    };
    ui.strong("Couleurs");
    egui::Grid::new("export-colors").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        color_row(ui, "Principale", &mut s.accent, v.selection.bg_fill);
        color_row(ui, "Titres", &mut s.heading, v.strong_text_color());
        color_row(ui, "Liens", &mut s.link, v.hyperlink_color);
    });

    ui.add_space(10.0);
    ui.strong("Page de garde");
    ui.checkbox(&mut s.cover, "Ajouter une page de garde");
    ui.add_enabled_ui(s.cover, |ui| {
        ui.horizontal(|ui| {
            ui.label("Logo");
            match &s.logo {
                Some(p) => {
                    let name = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
                    ui.label(name).on_hover_text(p.display().to_string());
                    if ui.small_button("×").on_hover_text("Retirer le logo").clicked() {
                        s.logo = None;
                    }
                }
                None => {
                    ui.weak("aucun");
                }
            }
            if ui.button("Choisir…").clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"]).pick_file()
            {
                s.logo = Some(p);
            }
        });
        if s.logo.is_some() {
            ui.horizontal(|ui| {
                ui.label("Hauteur");
                ui.add(egui::Slider::new(&mut s.logo_height, 20.0..=200.0).suffix(" pt"));
            });
        }
        ui.weak("Titre, sous-titre et auteur : title, subtitle, author du front matter, sinon le premier titre.");
    });

    ui.add_space(10.0);
    ui.strong("En-tête et pied de page");
    ui.weak("Sur toutes les pages sauf la page de garde.");
    ui.add_space(4.0);
    let mut chosen = None;
    egui::Grid::new("export-bars").num_columns(4).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label("");
        for h in ["Gauche", "Centre", "Droite"] {
            ui.weak(h);
        }
        ui.end_row();
        for (row, (label, slots)) in [("En-tête", &mut s.header), ("Pied", &mut s.footer)].into_iter().enumerate() {
            ui.label(label);
            for (col, slot) in slots.iter_mut().enumerate() {
                let i = row * 3 + col;
                let r = ui.add_sized([126.0, 22.0], egui::TextEdit::singleline(slot).id(egui::Id::unique(("export-bar", i))));
                if r.has_focus() || r.gained_focus() {
                    chosen = Some(i);
                }
            }
            ui.end_row();
        }
    });
    if let Some(i) = chosen {
        s.field = i;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.weak("Insérer :");
        for (var, name) in VARIABLES {
            if ui.small_button(name).on_hover_text(var).clicked() {
                let i = s.field.min(5);
                let slot = if i < 3 { &mut s.header[i] } else { &mut s.footer[i - 3] };
                if !slot.is_empty() && !slot.ends_with(' ') {
                    slot.push(' ');
                }
                slot.push_str(var);
                ui.memory_mut(|m| m.request_focus(egui::Id::unique(("export-bar", i))));
            }
        }
    });
    ui.weak("Toute clé du front matter aussi : {client}, {version}…");

    // l'aperçu d'une page, avec les valeurs de ce document
    ui.add_space(8.0);
    let vars = egui_md_pdf::preview_vars(text, stem, 12);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 78.0), egui::Sense::hover());
    let paper = if s.look == Look::Dark { Color32::from_gray(27) } else { Color32::WHITE };
    let ink = if s.look == Look::Dark { Color32::from_gray(150) } else { Color32::from_gray(110) };
    ui.painter().rect(rect, 4.0, paper, egui::Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.5)), egui::StrokeKind::Inside);
    let inner = rect.shrink2(egui::vec2(14.0, 8.0));
    let font = egui::FontId::proportional(10.5);
    for (slots, y, align) in [(&s.header, inner.top(), egui::Align::TOP), (&s.footer, inner.bottom(), egui::Align::BOTTOM)] {
        for (col, t) in slots.iter().enumerate() {
            let filled = egui_md_pdf::fill_template(t, &vars);
            let x = [egui::Align::LEFT, egui::Align::Center, egui::Align::RIGHT][col];
            let at = egui::pos2(inner.left() + inner.width() * [0.0, 0.5, 1.0][col], y);
            ui.painter().text(at, egui::Align2([x, align]), filled, font.clone(), ink);
        }
    }
    // le corps : un titre et quelques lignes grises
    let heading = s.heading.unwrap_or(if s.look == Look::Dark { Color32::from_gray(230) } else { Color32::from_gray(20) });
    let mid = rect.center().y;
    ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(inner.left(), mid - 14.0), egui::vec2(90.0, 6.0)), 2.0, heading);
    for (k, w) in [0.9, 0.75].iter().enumerate() {
        let y = mid - 2.0 + k as f32 * 8.0;
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(inner.left(), y), egui::vec2(inner.width() * w, 3.0)), 1.5, ink.gamma_multiply(0.35));
    }
    let link = s.link.unwrap_or(v.hyperlink_color);
    ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(inner.left() + inner.width() * 0.75 + 6.0, mid + 6.0), egui::vec2(40.0, 3.0)), 1.5, link);
}

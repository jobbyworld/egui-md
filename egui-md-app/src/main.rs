//! Éditeur Markdown sur egui-md : un document centré, une barre de mise en forme flottante, l'export PDF.
//!
//! `cargo run -p egui-md-app [fichier.md]`

// Pas de console sous Windows en build release (le debug garde le terminal pour les logs).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod dnd;
mod export;
mod paste;
/// polices du système (fontconfig) : sous Linux seulement
#[cfg(target_os = "linux")]
mod system_fonts;
mod toolbar;
mod vault;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui::{self, Button, RichText, Vec2};
use egui_md::{BlockKind, Command, MarkdownEditor};
use toolbar::{shortcut, tinted};
use vault::Vault;

/// Nom de la police intégrée (choix « police du texte »).
const INTER: &str = "Inter";
/// Nom de la police d'egui (choix « police du texte ») : le texte garde la police de l'interface, ses émojis compris.
const EGUI_FONT: &str = "egui";

const WIDTHS: [(&str, Option<f32>); 4] =
    [("Étroite", Some(640.0)), ("Normale", Some(760.0)), ("Large", Some(960.0)), ("Pleine largeur", None)];
const RECENT_MAX: usize = 12;
/// Tailles du texte du document (le texte normal ; titres et code suivent).
const TEXT_SIZES: [(&str, &str, f32); 3] = [("small", "Petites", 13.0), ("normal", "Normales", 15.0), ("large", "Grandes", 18.0)];

/// Ce qui attend la réponse à « Enregistrer les modifications ? ».
#[derive(Clone, PartialEq)]
enum Pending {
    New,
    Open(Option<PathBuf>),
    Quit,
}

/// Une ligne d'information en bas de la fenêtre, qui s'efface seule.
struct Toast {
    text: String,
    until: f64,
    open: Option<PathBuf>,
}

struct App {
    ed: MarkdownEditor,
    path: Option<PathBuf>,
    /// le texte tel qu'enregistré
    saved: String,
    vault: Rc<Vault>,
    pending: Option<Pending>,
    quit_ok: bool,
    recent: Vec<PathBuf>,
    theme: egui::ThemePreference,
    width: Option<f32>,
    toolbar: bool,
    numbers: bool,
    floating_toc: bool,
    /// sections repliables (chevron devant ou après chaque titre)
    folds: bool,
    /// feuille de style : « default » (Rustidian) ou « egui-md » (l'ancienne)
    sheet: String,
    /// rendu des admonitions imposé (sinon celui de la feuille)
    callouts: Option<egui_md::CalloutLook>,
    /// police du texte : « Inter » (intégrée) ou une famille du système
    text_font: String,
    /// taille du texte : « small », « normal » ou « large » (voir `TEXT_SIZES`)
    text_size: String,
    /// familles du système proposées (avec un vrai gras et un vrai italique)
    system_fonts: Vec<String>,
    source: bool,
    export: export::Settings,
    export_open: bool,
    exporting: Option<export::Running>,
    toast: Option<Toast>,
    clipboard: Option<arboard::Clipboard>,
    /// le glisser-déposer Wayland (winit ne le gère qu'en X11)
    #[cfg(target_os = "linux")]
    dnd: Option<dnd::Dnd>,
    /// des données glissées survolent la fenêtre (Wayland)
    drop_hover: bool,
    /// les images glissées depuis un navigateur, en cours de téléchargement
    downloads: Vec<paste::Download>,
    /// le titre de la fenêtre envoyé en dernier
    title: String,
    /// types des propriétés choisis dans le panneau (gardés d'une note et d'une session à l'autre)
    prop_types: std::collections::HashMap<String, egui_md::PropType>,
}

/// Types de propriétés enregistrés : une ligne `clé<TAB>type` par propriété.
fn encode_prop_types(t: &std::collections::HashMap<String, egui_md::PropType>) -> String {
    use egui_md::PropType as T;
    let mut v: Vec<String> = t
        .iter()
        .filter_map(|(k, ty)| {
            let n = match ty {
                T::Text => "text",
                T::Number => "number",
                T::Checkbox => "checkbox",
                T::Date => "date",
                T::DateTime => "datetime",
                T::Tags => "tags",
                T::List => "list",
                _ => return None,
            };
            Some(format!("{k}\t{n}"))
        })
        .collect();
    v.sort();
    v.join("\n")
}

fn decode_prop_types(s: &str) -> std::collections::HashMap<String, egui_md::PropType> {
    use egui_md::PropType as T;
    s.lines()
        .filter_map(|l| {
            let (k, n) = l.split_once('\t')?;
            let ty = match n {
                "text" => T::Text,
                "number" => T::Number,
                "checkbox" => T::Checkbox,
                "date" => T::Date,
                "datetime" => T::DateTime,
                "tags" => T::Tags,
                "list" => T::List,
                _ => return None,
            };
            Some((k.to_string(), ty))
        })
        .collect()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let get = |key: &str| cc.storage.and_then(|s| s.get_string(key));
        let flag = |key: &str, default: bool| get(key).map_or(default, |v| v == "true");
        let theme = match get("theme").as_deref() {
            Some("light") => egui::ThemePreference::Light,
            Some("dark") => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        };
        let width = match get("width").as_deref() {
            Some("none") => None,
            Some(w) => w.parse().ok().or(Some(760.0)),
            None => Some(760.0),
        };
        let recent = get("recent").map(|s| s.lines().map(PathBuf::from).filter(|p| p.is_file()).collect()).unwrap_or_default();
        let mut app = Self {
            ed: MarkdownEditor::new(""),
            path: None,
            saved: String::new(),
            vault: Vault::new(std::env::current_dir().unwrap_or_default()),
            pending: None,
            quit_ok: false,
            recent,
            theme,
            width,
            toolbar: flag("toolbar", true),
            numbers: flag("numbers", false),
            floating_toc: flag("floating_toc", true),
            folds: flag("folds", true),
            sheet: get("style_sheet").filter(|s| s == "egui-md").unwrap_or_else(|| "default".into()),
            callouts: match get("callouts").as_deref() {
                Some("bar") => Some(egui_md::CalloutLook::Bar),
                Some("card") => Some(egui_md::CalloutLook::Card),
                _ => None,
            },
            text_font: get("text_font").unwrap_or_else(|| INTER.into()),
            text_size: get("text_size").filter(|k| TEXT_SIZES.iter().any(|t| t.0 == k)).unwrap_or_else(|| "normal".into()),
            #[cfg(target_os = "linux")]
            system_fonts: system_fonts::available(),
            #[cfg(not(target_os = "linux"))]
            system_fonts: vec![],
            source: false,
            export: get("export").map(|s| export::Settings::parse(&s)).unwrap_or_default(),
            export_open: false,
            exporting: None,
            toast: None,
            clipboard: arboard::Clipboard::new().ok(),
            #[cfg(target_os = "linux")]
            dnd: dnd::start(cc),
            drop_hover: false,
            downloads: vec![],
            title: String::new(),
            // par défaut, comme Obsidian : `tags` en étiquettes
            prop_types: get("property_types")
                .map(|s| decode_prop_types(&s))
                .unwrap_or_else(|| [("tags".to_string(), egui_md::PropType::Tags)].into()),
        };
        cc.egui_ctx.set_theme(app.theme);
        if let Err(e) = app.apply_text_font(&cc.egui_ctx) {
            app.say(&cc.egui_ctx, e, None);
        }
        match path {
            Some(p) => app.open_path(p),
            None => app.load(None, String::new()),
        }
        app
    }

    fn dirty(&self) -> bool {
        self.ed.text() != self.saved
    }

    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Sans titre").to_string()
    }

    fn say(&mut self, ctx: &egui::Context, text: impl Into<String>, open: Option<PathBuf>) {
        let now = ctx.input(|i| i.time);
        self.toast = Some(Toast { text: text.into(), until: now + 5.0, open });
    }

    /// Un nouvel éditeur pour ce texte, réglé et branché sur les notes du dossier.
    fn load(&mut self, path: Option<PathBuf>, text: String) {
        let path = path.map(|p| std::path::absolute(&p).unwrap_or(p));
        let root = path.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        self.vault.set_root(root);
        let mut ed = MarkdownEditor::new(&text);
        vault::attach(&mut ed, path.as_deref(), &self.vault);
        ed.set_task_tracking(true);
        ed.set_task_editor(true);
        // le menu du clic droit de l'éditeur, avec « Image… » (le sélecteur de l'application)
        ed.set_context_menu(true);
        ed.set_image_picker(true);
        ed.set_floating_toc(self.floating_toc);
        ed.set_heading_numbers(self.numbers);
        ed.set_fold_sections(self.folds);
        ed.set_style_sheet(self.style_sheet());
        ed.set_text_size(Some(self.text_size_pt()));
        ed.set_property_types(self.prop_types.clone());
        ed.set_max_width(self.width);
        ed.set_source_mode(self.source);
        ed.request_focus();
        self.saved = ed.text().to_string();
        self.ed = ed;
        if let Some(p) = &path {
            self.remember(p.clone());
        }
        self.path = path;
    }

    fn remember(&mut self, p: PathBuf) {
        let p = std::fs::canonicalize(&p).unwrap_or(p);
        self.recent.retain(|r| *r != p);
        self.recent.insert(0, p);
        self.recent.truncate(RECENT_MAX);
    }

    fn open_path(&mut self, p: PathBuf) {
        match std::fs::read_to_string(&p) {
            Ok(t) => self.load(Some(p), t.replace("\r\n", "\n")),
            Err(e) => {
                self.load(None, String::new());
                self.toast = Some(Toast { text: format!("{} : {e}", p.display()), until: f64::MAX, open: None });
            }
        }
    }

    fn pick_open(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("Markdown", &["md", "markdown", "txt"]);
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open_path(p);
        }
    }

    fn save_as(&mut self, ctx: &egui::Context) {
        let mut d = rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name(if self.path.is_some() { self.name() } else { "Sans titre.md".into() });
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.save_file() {
            self.write(ctx, p);
        }
    }

    fn save(&mut self, ctx: &egui::Context) {
        match self.path.clone() {
            Some(p) => self.write(ctx, p),
            None => self.save_as(ctx),
        }
    }

    fn write(&mut self, ctx: &egui::Context, p: PathBuf) {
        match std::fs::write(&p, self.ed.text()) {
            Ok(()) => {
                if self.path.as_ref() != Some(&p) {
                    // un nouveau chemin : liens, images et inclusions partent de son dossier
                    let text = self.ed.text().to_string();
                    let caret_kept = std::mem::replace(&mut self.ed, MarkdownEditor::new(""));
                    self.ed = caret_kept;
                    self.vault.set_root(p.parent().map(Path::to_path_buf).unwrap_or_default());
                    vault::attach(&mut self.ed, Some(&p), &self.vault);
                    let _ = text;
                }
                self.saved = self.ed.text().to_string();
                self.remember(p.clone());
                self.path = Some(p);
                self.say(ctx, "Enregistré", None);
            }
            Err(e) => self.say(ctx, format!("Enregistrement impossible : {e}"), None),
        }
    }

    /// Lance l'action, après « Enregistrer les modifications ? » s'il y en a.
    fn request(&mut self, a: Pending) {
        if self.dirty() {
            self.pending = Some(a);
        } else {
            self.run_pending(a);
        }
    }

    fn run_pending(&mut self, a: Pending) {
        match a {
            Pending::New => self.load(None, String::new()),
            Pending::Open(Some(p)) => self.open_path(p),
            Pending::Open(None) => self.pick_open(),
            Pending::Quit => self.quit_ok = true,
        }
    }

    fn start_export(&mut self, ctx: &egui::Context) {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("Sans titre").to_string();
        let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{stem}.pdf"));
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            d = d.set_directory(dir);
        }
        if let Some(out) = d.save_file() {
            self.exporting = Some(export::start(ctx, self.ed.text().to_string(), self.path.clone(), out, &self.export, self.style_sheet(), self.text_faces().ok().flatten()));
            self.say(ctx, "Export PDF en cours…", None);
        }
    }

    fn pick_image(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"]);
        let dir = self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        if let Some(dir) = &dir {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            // relatif au dossier du document quand l'image est dessous
            self.ed.run(Command::InsertText(paste::markdown_for(&p, dir.as_deref())));
        }
    }

    /// « Coller » des menus : des fichiers copiés, du texte, sinon une image (en texte brut : le texte seul).
    fn paste(&mut self, ctx: &egui::Context, plain: bool) {
        if !plain && let Some(files) = self.clipboard_files() {
            return self.paste_files(ctx, files);
        }
        let text = self.clipboard.as_mut().and_then(|c| c.get_text().ok()).filter(|t| !t.is_empty());
        // « Copier l'image » d'un navigateur : l'image et son adresse ; on colle l'image
        if !plain && text.as_deref().is_some_and(|t| paste::lone_url(t).is_some())
            && let Some(img) = self.clipboard.as_mut().and_then(|c| c.get_image().ok())
        {
            return self.paste_image(ctx, |dir| paste::save_rgba(img.width, img.height, &img.bytes, dir));
        }
        if let Some(text) = text {
            let text = if plain { egui_md::plain_text(&text) } else { text };
            self.ed.run(Command::InsertText(text));
        } else if !plain && let Some(img) = self.clipboard.as_mut().and_then(|c| c.get_image().ok()) {
            self.paste_image(ctx, |dir| paste::save_rgba(img.width, img.height, &img.bytes, dir));
        }
    }

    /// Les fichiers copiés dans le gestionnaire de fichiers (liste d'URI du presse-papiers, ou texte de `file://`).
    fn clipboard_files(&mut self) -> Option<Vec<PathBuf>> {
        let c = self.clipboard.as_mut()?;
        if let Ok(files) = c.get().file_list() {
            let files: Vec<PathBuf> = files.into_iter().filter(|p| p.exists()).collect();
            if !files.is_empty() {
                return Some(files);
            }
        }
        c.get_text().ok().and_then(|t| paste::files_in_text(&t))
    }

    /// Le dossier du document, après « Enregistrer sous » s'il n'a pas encore de fichier.
    fn doc_dir(&mut self, ctx: &egui::Context, why: &str) -> Option<PathBuf> {
        if self.path.is_none() {
            self.say(ctx, format!("Enregistrez le document pour {why}"), None);
            self.save_as(ctx);
        }
        self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
    }

    /// Une image collée : `save` l'enregistre dans le dossier du document (en PNG dans `images/`), puis son lien
    /// va au caret, sur sa propre ligne.
    fn paste_image(&mut self, ctx: &egui::Context, save: impl FnOnce(&Path) -> Result<PathBuf, String>) {
        let Some(dir) = self.doc_dir(ctx, "y coller une image") else { return };
        match save(&dir) {
            Ok(p) => {
                self.ed.insert_on_own_line(&paste::markdown_for(&p, Some(&dir)));
                self.say(ctx, format!("Image enregistrée : {}", paste::link_path(&p, Some(&dir)).replace("%20", " ")), None);
            }
            Err(e) => self.say(ctx, format!("Image non collée : {e}"), None),
        }
    }

    /// Des fichiers collés : un lien par fichier (une image venue d'ailleurs est copiée dans `images/`).
    fn paste_files(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        let mut dir = self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        if dir.is_none() && files.iter().any(|p| paste::is_image(p)) {
            dir = self.doc_dir(ctx, "y copier les images");
        }
        let (mut links, mut copied, mut failed) = (vec![], 0, None);
        for p in files {
            let p = match (&dir, paste::is_image(&p)) {
                (Some(d), true) => match paste::bring_image(&p, d) {
                    Ok(to) => {
                        copied += usize::from(to != p);
                        to
                    }
                    Err(e) => {
                        failed = Some(e);
                        p
                    }
                },
                _ => p,
            };
            links.push(paste::markdown_for(&p, dir.as_deref()));
        }
        let text = links.join("\n");
        if links.iter().any(|l| l.starts_with('!')) {
            self.ed.insert_on_own_line(&text);
        } else {
            self.ed.run(Command::InsertText(text));
        }
        if let Some(e) = failed {
            self.say(ctx, format!("Copie d'image impossible : {e}"), None);
        } else if copied > 0 {
            let s = if copied > 1 { "s" } else { "" };
            self.say(ctx, format!("{copied} image{s} copiée{s} dans « {} »", paste::IMAGES_DIR), None);
        }
    }

    /// Une fenêtre de saisie est ouverte : un dépôt n'y a pas sa place.
    fn busy(&self) -> bool {
        self.ed.is_dialog_open() || self.export_open || self.pending.is_some()
    }

    /// Des fichiers déposés : un document Markdown s'ouvre, le reste devient des liens au caret.
    fn drop_files(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        if self.busy() {
            return;
        }
        let markdown = |p: &PathBuf| matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "markdown" | "txt"));
        if files.iter().all(markdown) {
            self.request(Pending::Open(files.into_iter().next()));
        } else {
            self.paste_files(ctx, files);
        }
    }

    /// Ce qu'apporte le glisser-déposer Wayland.
    fn poll_dnd(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        {
            let got: Vec<dnd::Dropped> = self.dnd.as_ref().map(|d| d.rx.try_iter().collect()).unwrap_or_default();
            for d in got {
                match d {
                    dnd::Dropped::Hover(on) => self.drop_hover = on,
                    dnd::Dropped::Files(files) => self.drop_files(ctx, files),
                    _ if self.busy() => {}
                    dnd::Dropped::Text(text) => self.ed.run(Command::InsertText(text)),
                    dnd::Dropped::Image { stem, ext, bytes } => {
                        let Some(dir) = self.doc_dir(ctx, "y déposer une image") else { continue };
                        match paste::save_bytes(&dir, &stem, &ext, &bytes) {
                            Ok(p) => {
                                self.ed.insert_on_own_line(&paste::markdown_for(&p, Some(&dir)));
                                self.say(ctx, format!("Image enregistrée : {}", paste::link_path(&p, Some(&dir)).replace("%20", " ")), None);
                            }
                            Err(e) => self.say(ctx, format!("Image non enregistrée : {e}"), None),
                        }
                    }
                    dnd::Dropped::Urls(urls) => {
                        let Some(dir) = self.doc_dir(ctx, "y déposer une image") else { continue };
                        self.say(ctx, "Téléchargement de l'image…", None);
                        for url in urls {
                            self.downloads.push(paste::download(url, dir.clone(), ctx.clone()));
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = ctx;
    }

    /// Les téléchargements terminés : l'image (ou un lien) au caret.
    fn poll_downloads(&mut self, ctx: &egui::Context) {
        let mut done = vec![];
        self.downloads.retain(|d| match d.0.try_recv() {
            Ok(r) => {
                done.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        let dir = self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        for r in done {
            match r {
                Ok(paste::Fetched::Image(p)) => {
                    self.ed.insert_on_own_line(&paste::markdown_for(&p, dir.as_deref()));
                    self.say(ctx, format!("Image enregistrée : {}", paste::link_path(&p, dir.as_deref()).replace("%20", " ")), None);
                }
                Ok(paste::Fetched::Link(url)) => self.ed.run(Command::InsertText(format!("<{url}>"))),
                Err(e) => self.say(ctx, format!("Téléchargement impossible : {e}"), None),
            }
        }
    }

    /// Ctrl+V dans l'éditeur, ce qu'il ne verrait que comme du texte : des fichiers copiés (la liste de fichiers du
    /// presse-papiers, que le texte ne donne pas toujours), et « Copier l'image » d'un navigateur (l'image et son
    /// adresse : l'image). Avant [`MarkdownEditor::show`] ; une image seule lui arrive en `Output::pasted_image`.
    fn intercept_paste(&mut self, ctx: &egui::Context) {
        if !self.ed.has_focus(ctx) || self.busy() {
            return;
        }
        let Some(text) = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            })
        }) else {
            return;
        };
        let files = self.clipboard_files();
        let image = if files.is_none() && paste::lone_url(&text).is_some() { self.clipboard.as_mut().and_then(|c| c.get_image().ok()) } else { None };
        if files.is_none() && image.is_none() {
            return;
        }
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        if let Some(files) = files {
            self.paste_files(ctx, files);
        } else if let Some(img) = image {
            self.paste_image(ctx, |dir| paste::save_rgba(img.width, img.height, &img.bytes, dir));
        }
    }

    /// Ce que la barre ou le menu contextuel demandent à l'application.
    fn handle(&mut self, ctx: &egui::Context, asked: toolbar::Asked) {
        if asked.hide {
            self.toolbar = false;
        }
        if let Some(text) = asked.copy {
            ctx.copy_text(text);
        }
        if asked.paste || asked.paste_plain {
            self.paste(ctx, asked.paste_plain);
        }
        if asked.pick_image {
            self.pick_image();
        }
    }

    /// La fenêtre « Tâche » : celle de la ligne du caret, ou une nouvelle.
    fn open_task(&mut self) {
        self.ed.open_task_dialog();
    }

    /// Les polices du texte choisies (`None` : Inter, intégrée, ou la police d'egui).
    fn text_faces(&self) -> Result<Option<egui_md::fonts::Faces>, String> {
        if self.text_font == INTER || self.text_font == EGUI_FONT {
            return Ok(None);
        }
        #[cfg(target_os = "linux")]
        return system_fonts::load(&self.text_font).map(Some);
        #[cfg(not(target_os = "linux"))]
        Err(format!("{} : polices du système indisponibles", self.text_font))
    }

    /// Déclare les polices du texte choisies ; en cas d'échec, revient à Inter.
    fn apply_text_font(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let faces = self.text_faces().inspect_err(|_| self.text_font = INTER.into());
        let mut defs = ctx.fonts(|f| f.definitions().clone());
        let chosen = faces.clone().ok().flatten().unwrap_or_else(egui_md::fonts::Faces::inter);
        egui_md::fonts::apply(&mut defs, &chosen);
        ctx.set_fonts(defs);
        faces.map(|_| ())
    }

    /// La feuille de style choisie, avec le rendu des admonitions imposé s'il y en a un ; avec la police d'egui, le
    /// texte garde celle de l'interface.
    fn style_sheet(&self) -> egui_md::StyleSheet {
        let mut sheet = if self.sheet == "egui-md" { egui_md::StyleSheet::egui_md() } else { egui_md::StyleSheet::default() };
        if self.text_font == EGUI_FONT {
            sheet.fonts = egui_md::TextFonts::Host;
        }
        if let Some(look) = self.callouts {
            sheet.callout.look = look;
        }
        sheet
    }

    fn apply_view(&mut self) {
        self.ed.set_floating_toc(self.floating_toc);
        self.ed.set_heading_numbers(self.numbers);
        self.ed.set_fold_sections(self.folds);
        self.ed.set_style_sheet(self.style_sheet());
        self.ed.set_max_width(self.width);
        self.ed.set_source_mode(self.source);
        self.ed.set_text_size(Some(self.text_size_pt()));
    }

    fn text_size_pt(&self) -> f32 {
        TEXT_SIZES.iter().find(|t| t.0 == self.text_size).map_or(15.0, |t| t.2)
    }

    /// Les raccourcis de l'application (avant l'éditeur, qui garde les siens : ⌘B, ⌘I, ⌘Z…).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut as K, Modifiers as M};
        // une fenêtre ouverte garde le clavier
        if self.ed.is_dialog_open() || self.export_open || self.pending.is_some() {
            return;
        }
        let hit = |m: M, k: Key| ctx.input_mut(|i| i.consume_shortcut(&K::new(m, k)));
        let shift = M::COMMAND | M::SHIFT;
        if hit(shift, Key::T) {
            self.open_task();
        }
        if hit(M::COMMAND, Key::N) {
            self.request(Pending::New);
        }
        if hit(M::COMMAND, Key::O) {
            self.request(Pending::Open(None));
        }
        if hit(shift, Key::S) {
            self.save_as(ctx);
        }
        if hit(M::COMMAND, Key::S) {
            self.save(ctx);
        }
        if hit(shift, Key::E) {
            self.export_open = true;
        }
        if hit(M::COMMAND, Key::Backslash) {
            self.toolbar = !self.toolbar;
        }
        if hit(M::COMMAND, Key::Slash) {
            self.source = !self.source;
            self.apply_view();
        }
        if hit(M::COMMAND, Key::K) {
            self.ed.run(Command::Link);
        }
        if hit(M::COMMAND, Key::E) {
            self.ed.run(Command::InlineCode);
        }
        if hit(shift, Key::X) {
            self.ed.run(Command::Strikethrough);
        }
        if hit(shift, Key::H) {
            self.ed.run(Command::Highlight);
        }
        let digits = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
        for (n, key) in digits.into_iter().enumerate() {
            if hit(M::COMMAND, key) {
                let kind = if n == 0 { BlockKind::Paragraph } else { BlockKind::Heading(n as u8) };
                self.ed.run(Command::SetBlock(kind));
            }
        }
        if hit(M::COMMAND, Key::Q) {
            self.request(Pending::Quit);
        }
    }

    /// Le menu principal (icône ☰ en haut à gauche).
    fn main_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let entry = |ui: &mut egui::Ui, label: &str, keys: Option<String>| {
            let mut b = Button::new(label).frame_when_inactive(false).min_size(Vec2::new(230.0, 0.0));
            if let Some(k) = keys {
                b = b.shortcut_text(RichText::new(k).weak());
            }
            let c = ui.add(b).clicked();
            if c {
                ui.close();
            }
            c
        };
        if entry(ui, "Nouveau", Some(shortcut("N"))) {
            self.request(Pending::New);
        }
        if entry(ui, "Ouvrir…", Some(shortcut("O"))) {
            self.request(Pending::Open(None));
        }
        ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
            ui.menu_button("Récents", |ui| {
                for p in self.recent.clone() {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
                    let dir = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    if ui.add(Button::new(name).shortcut_text(RichText::new(dir).weak().small()).frame_when_inactive(false)).clicked() {
                        ui.close();
                        self.request(Pending::Open(Some(p)));
                    }
                }
                ui.separator();
                if ui.add(Button::new("Effacer la liste").frame_when_inactive(false)).clicked() {
                    self.recent.clear();
                    ui.close();
                }
            });
        });
        ui.separator();
        if entry(ui, "Enregistrer", Some(shortcut("S"))) {
            self.save(&ctx);
        }
        if entry(ui, "Enregistrer sous…", Some(shortcut("⇧S").replace("⌘⇧", "⇧⌘"))) {
            self.save_as(&ctx);
        }
        if entry(ui, "Exporter en PDF…", Some(shortcut("⇧E").replace("⌘⇧", "⇧⌘"))) {
            self.export_open = true;
        }
        ui.separator();
        ui.menu_button("Affichage", |ui| {
            ui.menu_button("Thème", |ui| {
                for (pref, label) in [(egui::ThemePreference::System, "Système"), (egui::ThemePreference::Light, "Clair"), (egui::ThemePreference::Dark, "Sombre")] {
                    if ui.add(Button::selectable(self.theme == pref, label).frame_when_inactive(false)).clicked() {
                        self.theme = pref;
                        ui.ctx().set_theme(pref);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Largeur du texte", |ui| {
                for (label, w) in WIDTHS {
                    if ui.add(Button::selectable(self.width == w, label).frame_when_inactive(false)).clicked() {
                        self.width = w;
                        self.apply_view();
                        ui.close();
                    }
                }
            });
            ui.menu_button("Feuille de style", |ui| {
                for (key, label) in [("default", "Par défaut"), ("egui-md", "egui-md (ancien)")] {
                    if ui.add(Button::selectable(self.sheet == key, label).frame_when_inactive(false)).clicked() {
                        self.sheet = key.into();
                        self.apply_view();
                        ui.close();
                    }
                }
            });
            ui.menu_button("Taille du texte", |ui| {
                for (key, label, _) in TEXT_SIZES {
                    if ui.add(Button::selectable(self.text_size == key, label).frame_when_inactive(false)).clicked() {
                        self.text_size = key.into();
                        self.apply_view();
                        ui.close();
                    }
                }
            });
            ui.menu_button("Police du texte", |ui| {
                let names: Vec<String> = [EGUI_FONT, INTER].map(String::from).into_iter().chain(self.system_fonts.iter().cloned()).collect();
                for name in names {
                    let label = match name.as_str() {
                        EGUI_FONT => "Police d'egui (comme l'interface)".to_string(),
                        INTER => "Inter (intégrée)".to_string(),
                        _ => format!("{name} (système)"),
                    };
                    if ui.add(Button::selectable(self.text_font == name, label).frame_when_inactive(false)).clicked() {
                        self.text_font = name;
                        if let Err(e) = self.apply_text_font(ui.ctx()) {
                            self.say(ui.ctx(), e, None);
                        }
                        self.apply_view();
                        ui.close();
                    }
                }
            });
            ui.menu_button("Admonitions", |ui| {
                for (look, label) in [(None, "Selon la feuille de style"), (Some(egui_md::CalloutLook::Bar), "Barre de couleur"), (Some(egui_md::CalloutLook::Card), "Carte avec icône")] {
                    if ui.add(Button::selectable(self.callouts == look, label).frame_when_inactive(false)).clicked() {
                        self.callouts = look;
                        self.apply_view();
                        ui.close();
                    }
                }
            });
            ui.separator();
            let mut changed = false;
            changed |= ui.checkbox(&mut self.source, "Source Markdown").changed();
            changed |= ui.checkbox(&mut self.numbers, "Numéros des titres").changed();
            changed |= ui.checkbox(&mut self.folds, "Sections repliables").changed();
            changed |= ui.checkbox(&mut self.floating_toc, "Sommaire flottant").changed();
            ui.checkbox(&mut self.toolbar, "Barre de mise en forme");
            if changed {
                self.apply_view();
            }
        });
        ui.separator();
        if entry(ui, "Quitter", Some(shortcut("Q"))) {
            self.request(Pending::Quit);
        }
    }

    /// L'en-tête : le menu à gauche, le nom du document au centre, l'export à droite.
    fn header(&mut self, ui: &mut egui::Ui) {
        let dirty = self.dirty();
        ui.horizontal(|ui| {
            // la place des boutons de la fenêtre sur Mac (le contenu passe sous la barre de titre)
            if cfg!(target_os = "macos") {
                ui.add_space(70.0);
            }
            let menu = Button::image(tinted(ui, toolbar::MENU, 17.0)).frame_when_inactive(false).min_size(Vec2::splat(28.0));
            egui::containers::menu::MenuButton::from_button(menu).ui(ui, |ui| self.main_menu(ui));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let busy = self.exporting.is_some();
                let pdf = Button::image(tinted(ui, toolbar::PDF, 17.0)).frame_when_inactive(false).min_size(Vec2::splat(28.0));
                if ui.add_enabled(!busy, pdf).on_hover_text("Exporter en PDF…").clicked() {
                    self.export_open = true;
                }
                if busy {
                    ui.spinner();
                }
                // le nom, au centre de la fenêtre
                let full = ui.max_rect();
                let center = ui.ctx().content_rect().center().x;
                let name = self.name();
                let galley = ui.painter().layout_no_wrap(name, egui::FontId::proportional(13.5), ui.visuals().strong_text_color());
                let state = if dirty { "modifié" } else { "" };
                let state_g = ui.painter().layout_no_wrap(state.to_string(), egui::FontId::proportional(12.0), ui.visuals().weak_text_color());
                let total = galley.size().x + if dirty { 8.0 + state_g.size().x } else { 0.0 };
                let x = center - total / 2.0;
                let y = full.center().y;
                ui.painter().galley(egui::pos2(x, y - galley.size().y / 2.0), galley.clone(), ui.visuals().strong_text_color());
                if dirty {
                    ui.painter().galley(egui::pos2(x + galley.size().x + 8.0, y - state_g.size().y / 2.0), state_g, ui.visuals().weak_text_color());
                }
            });
        });
    }

    fn save_settings(&self, storage: &mut dyn eframe::Storage) {
        let theme = match self.theme {
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::System => "system",
        };
        storage.set_string("theme", theme.into());
        storage.set_string("width", self.width.map_or("none".into(), |w| w.to_string()));
        storage.set_string("toolbar", self.toolbar.to_string());
        storage.set_string("numbers", self.numbers.to_string());
        storage.set_string("floating_toc", self.floating_toc.to_string());
        storage.set_string("folds", self.folds.to_string());
        storage.set_string("style_sheet", self.sheet.clone());
        storage.set_string("property_types", encode_prop_types(&self.prop_types));
        storage.set_string("text_font", self.text_font.clone());
        storage.set_string("text_size", self.text_size.clone());
        storage.set_string(
            "callouts",
            match self.callouts {
                Some(egui_md::CalloutLook::Bar) => "bar",
                Some(egui_md::CalloutLook::Card) => "card",
                None => "sheet",
            }
            .into(),
        );
        storage.set_string("export", self.export.encode());
        storage.set_string("recent", self.recent.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.ed.take_property_types_changed() {
            self.prop_types = self.ed.property_types().clone();
        }
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        self.intercept_paste(&ctx);

        // fichiers déposés sur la fenêtre : un document Markdown s'ouvre, le reste devient des liens au caret
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.drop_files(&ctx, dropped);
        }
        self.poll_dnd(&ctx);
        self.poll_downloads(&ctx);
        // fermeture de la fenêtre : « Enregistrer les modifications ? »
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_ok && self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        if self.quit_ok {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let title = format!("{}{}", if self.dirty() { "● " } else { "" }, self.name());
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        // la fin d'un export
        if let Some(done) = self.exporting.as_ref().and_then(export::Running::poll) {
            let out = self.exporting.take().map(|r| r.out).unwrap_or_default();
            match done {
                Ok(pages) => self.say(&ctx, format!("PDF exporté : {} ({pages} pages)", out.file_name().and_then(|n| n.to_str()).unwrap_or("")), Some(out)),
                Err(e) => self.say(&ctx, format!("Export impossible : {e}"), None),
            }
        }

        let bg = ctx.global_style().visuals.panel_fill;
        egui::Panel::top("header").frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin::symmetric(10, 6))).show(ui, |ui| self.header(ui));
        let mut menu_asked = toolbar::Asked::default();
        let mut pasted = None;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 0 })).show(ui, |ui| {
            let o = self.ed.show(ui);
            // le menu du clic droit et ⌘V : « Image… », une image ou des fichiers collés (les fichiers déposés passent
            // par `drop_files`, qui ouvre aussi un document)
            menu_asked.pick_image = o.pick_image;
            pasted = Some((o.pasted_image, o.pasted_files));
            if let Some(url) = o.link_clicked {
                let web = url.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphabetic()));
                if web {
                    ctx.open_url(egui::OpenUrl::new_tab(&url));
                } else if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
                    let file = vault::percent_decode(url.split('#').next().unwrap_or(""));
                    let p = dir.join(file);
                    if matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "markdown")) && p.is_file() {
                        self.request(Pending::Open(Some(p)));
                    } else if p.exists() {
                        ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", p.display())));
                    }
                }
            }
            if let Some(target) = o.wikilink_clicked {
                let name = target.split('#').next().unwrap_or("");
                if let Some(p) = self.vault.find(name) {
                    self.request(Pending::Open(Some(p)));
                }
            }
        });

        self.handle(&ctx, menu_asked);
        if let Some((image, files)) = pasted {
            if let Some(img) = image {
                self.paste_image(&ctx, |dir| paste::save_image(&img, dir));
            }
            if !files.is_empty() {
                self.paste_files(&ctx, files);
            }
        }
        if self.toolbar && !self.source {
            let asked = toolbar::show(&ctx, &mut self.ed);
            self.handle(&ctx, asked);
        }

        // des fichiers survolent la fenêtre : ce que fera le dépôt
        let hovered: Vec<Option<PathBuf>> = ctx.input(|i| i.raw.hovered_files.iter().map(|f| f.path.clone()).collect());
        if !hovered.is_empty() || self.drop_hover {
            let open = !hovered.is_empty() && hovered.iter().all(|p| p.as_ref().is_some_and(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "markdown" | "txt"))));
            let text = if open { "Déposer pour ouvrir le document" } else { "Déposer pour insérer un lien au curseur" };
            egui::Area::new(egui::Id::unique("drop-hint")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Tooltip).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).corner_radius(10).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.label(RichText::new(text).size(15.0));
                });
            });
        }

        // la ligne d'information
        let now = ctx.input(|i| i.time);
        if let Some(t) = self.toast.as_ref().filter(|t| t.until > now) {
            let (text, open) = (t.text.clone(), t.open.clone());
            let lift = if self.toolbar && !self.source { 70.0 } else { 18.0 };
            egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -lift]).order(egui::Order::Tooltip).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).corner_radius(10).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(text);
                        if let Some(p) = open
                            && ui.link("Ouvrir").clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", p.display())));
                                self.toast = None;
                            }
                    });
                });
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        if self.export_open {
            match export::dialog(&ctx, &mut self.export, self.ed.text(), self.path.as_deref().and_then(|p| p.file_stem()).and_then(|s| s.to_str())) {
                Some(true) => {
                    self.export_open = false;
                    self.start_export(&ctx);
                }
                Some(false) => self.export_open = false,
                None => {}
            }
        }

        if let Some(a) = self.pending.clone() {
            let name = self.name();
            let mut choice = None;
            let modal = egui::Modal::new(egui::Id::unique("unsaved")).show(&ctx, |ui| {
                ui.set_width(340.0);
                ui.heading("Enregistrer les modifications ?");
                ui.add_space(6.0);
                ui.label(format!("« {name} » a des modifications qui ne sont pas enregistrées."));
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(Button::new("Enregistrer").fill(ui.visuals().selection.bg_fill)).clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Ne pas enregistrer").clicked() {
                        choice = Some(false);
                    }
                    if ui.button("Annuler").clicked() {
                        self.pending = None;
                    }
                });
            });
            if modal.should_close() {
                self.pending = None;
            }
            match choice {
                Some(true) => {
                    self.save(&ctx);
                    if !self.dirty() {
                        self.pending = None;
                        self.run_pending(a);
                    }
                }
                Some(false) => {
                    self.pending = None;
                    self.saved = self.ed.text().to_string();
                    self.run_pending(a);
                }
                None => {}
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_settings(storage);
    }

    fn on_exit(&mut self) {
        // avant que winit ne ferme la connexion Wayland que l'écoute partage
        #[cfg(target_os = "linux")]
        if let Some(d) = self.dnd.as_mut() {
            d.stop();
        }
    }
}

fn main() -> eframe::Result {
    // absolu : le dossier du document (images collées, liens relatifs, fichiers récents) en dépend
    let path = std::env::args().nth(1).map(|a| std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(a)));
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1000.0, 760.0]).with_min_inner_size([480.0, 360.0]).with_title("Markdown").with_app_id("egui-md-app");
    // l'icône de la fenêtre et de la barre des tâches (celle de l'exe vient de `build.rs`)
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/app_icon/egui-md-app_256.png")) {
        viewport = viewport.with_icon(icon);
    }
    if cfg!(target_os = "macos") {
        // le contenu passe sous la barre de titre ; les boutons de la fenêtre restent
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    }
    eframe::run_native(
        "egui-md-app",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(move |cc| Ok(Box::new(App::new(cc, path)))),
    )
}

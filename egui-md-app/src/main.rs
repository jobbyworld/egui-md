//! Éditeur Markdown sur egui-md : un document centré, une barre de mise en forme flottante, l'export PDF.
//!
//! `cargo run -p egui-md-app [fichier.md]`

mod export;
mod listblock;
mod taskdialog;
mod toolbar;
mod vault;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui::{self, Button, RichText, Vec2};
use egui_md::{BlockKind, Command, MarkdownEditor};
use toolbar::{shortcut, tinted};
use vault::Vault;

const WIDTHS: [(&str, Option<f32>); 4] =
    [("Étroite", Some(640.0)), ("Normale", Some(760.0)), ("Large", Some(960.0)), ("Pleine largeur", None)];
const RECENT_MAX: usize = 12;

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
    source: bool,
    export: export::Settings,
    export_open: bool,
    exporting: Option<export::Running>,
    list_block: Option<listblock::Dialog>,
    task: Option<taskdialog::Dialog>,
    toast: Option<Toast>,
    clipboard: Option<arboard::Clipboard>,
    /// le titre de la fenêtre envoyé en dernier
    title: String,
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
            source: false,
            export: get("export").map(|s| export::Settings::parse(&s)).unwrap_or_default(),
            export_open: false,
            exporting: None,
            list_block: None,
            task: None,
            toast: None,
            clipboard: arboard::Clipboard::new().ok(),
            title: String::new(),
        };
        cc.egui_ctx.set_theme(app.theme);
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
        let root = path.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        self.vault.set_root(root);
        let mut ed = MarkdownEditor::new(&text);
        vault::attach(&mut ed, path.as_deref(), &self.vault);
        ed.set_task_tracking(true);
        ed.set_task_editor(true);
        ed.set_floating_toc(self.floating_toc);
        ed.set_heading_numbers(self.numbers);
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
            self.exporting = Some(export::start(ctx, self.ed.text().to_string(), self.path.clone(), out, &self.export));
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
            let shown = dir.as_ref().and_then(|d| p.strip_prefix(d).ok()).map_or_else(|| p.display().to_string(), |r| r.display().to_string());
            let shown = shown.replace(' ', "%20");
            let alt = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            self.ed.run(Command::InsertText(format!("![{alt}]({shown})")));
        }
    }

    fn paste(&mut self, plain: bool) {
        if let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text().ok()) {
            let text = if plain { toolbar::plain(&text) } else { text };
            self.ed.run(Command::InsertText(text));
        }
    }

    /// La fenêtre « Tâche » : celle de la ligne du caret, ou une nouvelle.
    fn open_task(&mut self) {
        let draft = self.ed.task();
        self.task = Some(taskdialog::Dialog::new(&mut self.ed, draft, None));
    }

    fn apply_view(&mut self) {
        self.ed.set_floating_toc(self.floating_toc);
        self.ed.set_heading_numbers(self.numbers);
        self.ed.set_max_width(self.width);
        self.ed.set_source_mode(self.source);
    }

    /// Les raccourcis de l'application (avant l'éditeur, qui garde les siens : ⌘B, ⌘I, ⌘Z…).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut as K, Modifiers as M};
        // une fenêtre ouverte garde le clavier
        if self.task.is_some() || self.list_block.is_some() || self.export_open || self.pending.is_some() {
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
            ui.separator();
            let mut changed = false;
            changed |= ui.checkbox(&mut self.source, "Source Markdown").changed();
            changed |= ui.checkbox(&mut self.numbers, "Numéros des titres").changed();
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
        storage.set_string("export", self.export.encode());
        storage.set_string("recent", self.recent.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);

        // un fichier déposé sur la fenêtre s'ouvre
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty())))
            && matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "markdown" | "txt")) {
                self.request(Pending::Open(Some(p)));
            }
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
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 0 })).show(ui, |ui| {
            let o = self.ed.show(ui);
            // un bloc [todo] / [done] / [mention] choisi dans le menu « / » : ses réglages tout de suite
            match o.request.clone() {
                Some(egui_md::Request::ListBlock(b)) => self.list_block = Some(listblock::Dialog::new(b, &mut self.ed).inserted()),
                // « Tâche… » du menu « / », « Modifier la tâche… » d'une case, une pastille (📅, 🔁…)
                Some(egui_md::Request::Task { draft, field }) => {
                    let draft = Some(draft).filter(|d| !d.text.trim().is_empty() || field.is_some());
                    self.task = Some(taskdialog::Dialog::new(&mut self.ed, draft, field));
                }
                None => {}
            }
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

        if self.toolbar && !self.source {
            let asked = toolbar::show(&ctx, &mut self.ed);
            if asked.hide {
                self.toolbar = false;
            }
            if let Some(text) = asked.copy {
                ctx.copy_text(text);
            }
            if asked.paste || asked.paste_plain {
                self.paste(asked.paste_plain);
            }
            if asked.pick_image {
                self.pick_image();
            }
            if asked.task {
                self.open_task();
            }
            if let Some(b) = asked.list_block {
                self.list_block = Some(listblock::Dialog::new(b, &mut self.ed));
            }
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

        if let Some(d) = self.task.as_mut()
            && d.show(&ctx, &mut self.ed).is_some()
        {
            self.task = None;
            self.ed.request_focus();
        }
        if let Some(d) = self.list_block.as_mut()
            && let Some(answer) = d.show(&ctx) {
                self.list_block = None;
                match answer {
                    Some(b) => self.ed.run(Command::SetListBlock(b)),
                    None => self.ed.request_focus(),
                }
            }

        if self.export_open {
            match export::dialog(&ctx, &mut self.export) {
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
}

fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(PathBuf::from);
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1000.0, 760.0]).with_min_inner_size([480.0, 360.0]).with_title("Markdown");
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

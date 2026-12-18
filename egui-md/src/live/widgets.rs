//! Widgets qui remplacent des lignes source quand la sélection ne les touche pas : image, Mermaid,
//! table, inclusion `![[…]]` (note Markdown, image, format de l'hôte). Chacun se dessine dans un
//! rectangle donné et renvoie la hauteur réellement utilisée (gardée en cache par la mise en page).
//! Ils servent aussi au rendu statique (export PDF) : aucun état d'édition.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Rect, RichText, Stroke, Ui, UiBuilder, vec2};
use md_core::live::syntax::{BOLD, CODE, ITAL, LINK, MARK, MENTION, STRIKE, WIKI, WidgetKind, inline_spans};

use crate::media::{DiagramLink, MermaidChan, Rendered, add_image, diagram_links, diagram_target, embed_height, extract, hash_of, image_uri, render_mermaid, shift_headings};
use crate::table::{self, Align};
use crate::theme::Theme;
use crate::{EmbedCtx, EmbedHost, IncludeResolver};

/// État des widgets conservé entre les frames (rendus Mermaid, éditeurs des notes incluses).
#[derive(Default)]
pub struct WidgetState {
    mermaid: HashMap<u64, Rendered>,
    pending: HashSet<u64>,
    chan: MermaidChan,
    subs: HashMap<String, super::MarkdownEditor>,
    /// rendu statique : titres et liens des notes incluses (ordonnée écran du haut de l'inclusion)
    pub collected: Vec<(f32, crate::StaticLayout)>,
    /// titre (rang) choisi dans une table des matières à cette frame
    pub jump: Option<usize>,
    /// case (`[` dans le texte) cochée dans un bloc `[todo]` / `[done]` à cette frame
    pub task_toggle: Option<usize>,
    /// tâche (`[` de sa case) choisie dans un bloc `[todo]` / `[done]` : le caret va à sa ligne
    pub task_goto: Option<usize>,
    /// les liens de chaque diagramme rendu (même clé que `mermaid`)
    links: HashMap<u64, Arc<[DiagramLink]>>,
    /// lien d'un diagramme cliqué à cette frame : la cible et vrai pour un lien wiki
    pub link: Option<(String, bool)>,
    /// les zones cliquables des diagrammes à la dernière frame : un appui là n'est pas pour le texte
    pub link_rects: Vec<egui::Rect>,
    /// les liens des diagrammes dessinés par un rendu statique, avec leur zone à l'écran (`StaticLayout::links`)
    pub static_links: Vec<crate::StaticLink>,
    /// « Voir la source » cliqué sur un diagramme à cette frame : le caret entre dans le bloc
    pub edit_source: bool,
    /// le diagramme agrandi (clé de son rendu)
    zoomed: Option<u64>,
}

/// Contexte fourni par l'éditeur.
pub struct Env<'a> {
    pub th: &'a Theme,
    pub base_dir: Option<&'a Path>,
    pub document_path: Option<&'a Path>,
    pub embed: Option<&'a Rc<dyn EmbedHost>>,
    pub resolver: Option<&'a IncludeResolver>,
    pub vars: &'a HashMap<String, String>,
    pub read_only: bool,
    /// rendu synchrone (export) : pas de rendu Mermaid en arrière-plan
    pub sync: bool,
    pub heading_numbers: bool,
    /// numérotation juste avant une inclusion : la note incluse se range sous le dernier titre ouvert
    pub numbering: Option<md_core::NumberingState>,
    /// tableaux / images plus larges que la place : défilement horizontal (sinon réduits)
    pub table_scroll: bool,
    pub image_scroll: bool,
    pub max_image_width: Option<f32>,
    pub mermaid_theme: Option<&'a str>,
    /// plan du document (pour `[TOC]`)
    pub outline: &'a [crate::floating_toc::TocItem],
    /// tâches retenues par un bloc `[todo]` / `[done]`, et la date du jour
    pub tasks: &'a [md_core::live::tasks::Task],
    /// mentions retenues par un bloc `[mention]`
    pub mentions: &'a [md_core::live::tasks::MentionRef],
    pub today: Option<&'a str>,
    /// le widget est dans un `<div align="center">` (ou `<p align="center"><img …></p>`) : centré
    pub center: bool,
}

thread_local! {
    /// profondeur d'inclusion en cours (garde anti-cycle)
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

const MAX_DEPTH: usize = 3;
const IMAGE_EXT: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// Estimation de la hauteur avant le premier rendu.
pub fn estimate(kind: &WidgetKind, src: &str, th: &Theme) -> f32 {
    match kind {
        WidgetKind::Image { height: Some(h), .. } => *h,
        WidgetKind::Image { width: Some(w), .. } => w * 0.6,
        WidgetKind::Table => src.lines().count().saturating_sub(1) as f32 * th.base * 1.7 + 8.0,
        WidgetKind::Embed { .. } => 120.0,
        WidgetKind::Toc(_) | WidgetKind::Tasks(_) | WidgetKind::Mentions(_) => 60.0,
        WidgetKind::Frontmatter => 40.0 + src.lines().count() as f32 * th.base * 1.8,
        _ => 200.0,
    }
}

/// Le widget remplace-t-il ses lignes (sinon : les lignes restent, stylées) ?
pub fn replaces(kind: &WidgetKind) -> bool {
    matches!(kind, WidgetKind::Image { .. } | WidgetKind::Mermaid | WidgetKind::Table | WidgetKind::Embed { .. } | WidgetKind::Frontmatter | WidgetKind::Toc(_) | WidgetKind::Tasks(_) | WidgetKind::Mentions(_))
}

/// Aperçu sous la source quand le widget est en cours d'édition (comme Obsidian).
pub fn previews(kind: &WidgetKind) -> bool {
    matches!(kind, WidgetKind::Image { .. } | WidgetKind::Mermaid | WidgetKind::Embed { .. })
}

/// Dessine le widget dans `rect` (hauteur indicative) ; renvoie la hauteur utilisée.
pub fn show(ui: &mut Ui, ws: &mut WidgetState, env: &Env, kind: &WidgetKind, src: &str, rect: Rect, id: egui::Id) -> f32 {
    let r = ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(id), |ui| {
        ui.set_width(rect.width());
        match kind {
            WidgetKind::Image { src: s, width, .. } => image(ui, ws, env, s, *width),
            WidgetKind::Mermaid => mermaid(ui, ws, env, src),
            WidgetKind::Table => table(ui, env, src),
            WidgetKind::Embed { target, .. } => embed(ui, ws, env, target, src, id),
            WidgetKind::Toc(_) => toc(ui, ws, env),
            WidgetKind::Tasks(o) => task_block(ui, ws, env, o),
            WidgetKind::Mentions(o) => mention_block(ui, ws, env, o),
            _ => {}
        }
    });
    r.response.rect.height().max(4.0)
}

/// Table des matières cliquable (numérotée) ; le clic choisit le titre à rejoindre.
fn toc(ui: &mut Ui, ws: &mut WidgetState, env: &Env) {
    let th = env.th;
    // le cadre des blocs de code
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 10))
        .corner_radius(8.0)
        .fill(th.block_bg)
        .stroke(egui::Stroke::new(1.0, th.border))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Table des matières").small().color(th.weak));
            if env.outline.is_empty() {
                ui.label(RichText::new("(aucun titre)").color(th.weak));
            }
            for e in env.outline {
                ui.horizontal(|ui| {
                    ui.add_space(16.0 * e.depth as f32);
                    ui.label(RichText::new(&e.number).color(th.weak).small());
                    if ui.link(&e.text).clicked() {
                        ws.jump = Some(e.index);
                    }
                });
            }
        });
}

/// Bloc `[todo]` / `[done]` : les tâches retenues, chacune avec sa case (cocher coche la ligne d'origine), son
/// texte (un clic va à la ligne) et son échéance.
fn task_block(ui: &mut Ui, ws: &mut WidgetState, env: &Env, o: &md_core::live::syntax::TaskBlockOptions) {
    let th = env.th;
    let framed = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 10))
        .corner_radius(8.0)
        .fill(th.block_bg)
        .stroke(egui::Stroke::new(1.0, th.border))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut title = format!("{} · {}", if o.done { "Faites" } else { "À faire" }, env.tasks.len());
            for t in &o.tags {
                title.push_str(&format!("  #{t}"));
            }
            for p in &o.people {
                title.push_str(&if p.contains(' ') { format!("  @[{p}]") } else { format!("  @{p}") });
            }
            if o.local {
                title.push_str("  (section)");
            }
            ui.label(RichText::new(title).small().color(th.weak));
            if env.tasks.is_empty() {
                ui.label(RichText::new("(aucune tâche)").color(th.weak));
            }
            for t in env.tasks {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(18.0, th.base * 1.3), egui::Sense::click());
                    super::paint_checkbox(ui.painter(), r.center(), t.status, th);
                    crate::a11y::label(ui.ctx(), resp.id, &format!("Case : {}", t.text));
                    if !env.read_only && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ws.task_toggle = Some(t.checkbox);
                    }
                    let closed = matches!(t.kind(), md_core::live::tasks::StatusKind::Done | md_core::live::tasks::StatusKind::Cancelled);
                    let mut job = rich_job(&t.text, th, th.base, if closed { th.weak } else { th.text }, ui.available_width() - 110.0);
                    if closed {
                        for s in &mut job.sections {
                            s.format.strikethrough = Stroke::new(1.0, th.weak);
                        }
                    }
                    let resp = ui.add(egui::Label::new(job).sense(egui::Sense::click()));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Aller à la tâche").clicked() {
                        ws.task_goto = Some(t.checkbox);
                    }
                    if t.is_blocked() {
                        ui.label(RichText::new("⛔").small().color(Color32::from_rgb(220, 70, 50))).on_hover_text(format!("Attend : {}", t.blocked_by.join(", ")));
                    }
                    if let Some(d) = t.due() {
                        let overdue = env.today.is_some_and(|today| t.is_overdue(today));
                        let c = if overdue { Color32::from_rgb(220, 70, 50) } else { th.weak };
                        ui.label(RichText::new(format!("📅 {d}")).small().color(c));
                    }
                });
            }
        });
    // un appui dans le bloc est pour ses cases et ses tâches, pas pour le texte (le caret n'y entre pas)
    ws.link_rects.push(framed.response.rect.intersect(ui.clip_rect()));
}

/// Bloc `[mention]` : les mentions retenues groupées par personne (dans l'ordre de première apparition) ; chaque
/// ligne : sa case si c'est une tâche (cocher coche la ligne d'origine), l'action de `@[nom : action]`, le texte de
/// la ligne (un clic y met le caret).
fn mention_block(ui: &mut Ui, ws: &mut WidgetState, env: &Env, o: &md_core::live::syntax::MentionBlockOptions) {
    use md_core::live::syntax::MentionScope;
    use md_core::live::tasks::{StatusKind, status_kind};
    let th = env.th;
    // personnes dans l'ordre de première apparition (casse ignorée, première graphie gardée)
    let mut groups: Vec<(String, Vec<&md_core::live::tasks::MentionRef>)> = vec![];
    for m in env.mentions {
        match groups.iter_mut().find(|g| g.0.to_lowercase() == m.name.to_lowercase()) {
            Some(g) => g.1.push(m),
            None => groups.push((m.name.clone(), vec![m])),
        }
    }
    let framed = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 10))
        .corner_radius(8.0)
        .fill(th.block_bg)
        .stroke(egui::Stroke::new(1.0, th.border))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut title = format!("Mentions · {}", env.mentions.len());
            for p in &o.people {
                title.push_str(&if p.contains(' ') { format!("  @[{p}]") } else { format!("  @{p}") });
            }
            for t in &o.tags {
                title.push_str(&format!("  #{t}"));
            }
            match o.scope {
                MentionScope::All => {}
                MentionScope::Tasks => title.push_str("  (tâches)"),
                MentionScope::Todo => title.push_str("  (à faire)"),
                MentionScope::Done => title.push_str("  (faites)"),
            }
            if o.local {
                title.push_str("  (section)");
            }
            ui.label(RichText::new(title).small().color(th.weak));
            if groups.is_empty() {
                ui.label(RichText::new("(aucune mention)").color(th.weak));
            }
            for (name, refs) in &groups {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("@{name}  ·  {}", refs.len())).color(th.accent).strong());
                for m in refs {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let closed = m.task.is_some_and(|(_, c)| matches!(status_kind(c), StatusKind::Done | StatusKind::Cancelled));
                        if let Some((at, status)) = m.task {
                            let (r, resp) = ui.allocate_exact_size(vec2(18.0, th.base * 1.3), egui::Sense::click());
                            super::paint_checkbox(ui.painter(), r.center(), status, th);
                            crate::a11y::label(ui.ctx(), resp.id, &format!("Case : {}", m.context));
                            if !env.read_only && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                ws.task_toggle = Some(at);
                            }
                        }
                        if let Some(a) = &m.action {
                            ui.label(RichText::new(format!("{a}  —")).color(if closed { th.weak } else { th.strong }).strong());
                        }
                        let mut job = rich_job(&m.context, th, th.base * 0.95, th.weak, ui.available_width());
                        if closed {
                            for s in &mut job.sections {
                                s.format.strikethrough = Stroke::new(1.0, th.weak);
                            }
                        }
                        let resp = ui.add(egui::Label::new(job).sense(egui::Sense::click()));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Aller à la ligne").clicked() {
                            ws.task_goto = Some(m.range.start);
                        }
                    });
                }
            }
        });
    ws.link_rects.push(framed.response.rect.intersect(ui.clip_rect()));
}

fn image(ui: &mut Ui, ws: &mut WidgetState, env: &Env, src: &str, width: Option<f32>) {
    let uri = image_uri(src, env.base_dir);
    let mut w = width.unwrap_or(ui.available_width()).min(ui.available_width());
    if let Some(m) = env.max_image_width {
        w = w.min(m);
    }
    let links = svg_file_links(ws, env, src).or_else(|| svg_loaded_links(ui, ws, &uri));
    let scroll = env.image_scroll && width.is_none();
    let shown = if env.center {
        ui.vertical_centered(|ui| add_image(ui, egui::Image::new(uri), w, Color32::WHITE, scroll)).inner
    } else {
        add_image(ui, egui::Image::new(uri), w, Color32::WHITE, scroll)
    };
    if let (Some(shown), Some((key, links))) = (shown, links) {
        diagram_clicks(ui, ws, &links, shown, key);
    }
}

/// Les liens (`<a href>`) d'un SVG du disque, lus une fois par date du fichier. Une cible relative (`autre.md#Titre`)
/// l'est au dossier du SVG : elle est récrite pour la note (`img/autre.md#Titre` pour `img/schema.svg`) ; `#Titre`,
/// `[[Note]]` et les adresses restent telles quelles.
fn svg_file_links(ws: &mut WidgetState, env: &Env, src: &str) -> Option<(u64, Arc<[DiagramLink]>)> {
    let local = src.strip_prefix("file://").unwrap_or(src);
    if !local.to_ascii_lowercase().ends_with(".svg") || local.contains("://") {
        return None;
    }
    let path = Path::new(local);
    let path = if path.is_absolute() { path.to_path_buf() } else { env.base_dir.map_or_else(|| path.to_path_buf(), |b| b.join(path)) };
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let key = hash_of((&path, modified));
    if let Some(links) = ws.links.get(&key) {
        return Some((key, links.clone()));
    }
    let bytes = std::fs::read(&path).ok()?;
    let dir = Path::new(src).parent().filter(|d| !d.as_os_str().is_empty() && !Path::new(src).is_absolute());
    let links: Arc<[DiagramLink]> = diagram_links(&bytes)
        .into_iter()
        .map(|mut l| {
            let u = l.url.trim();
            let relative = !u.is_empty() && !u.starts_with(['#', '/']) && !u.starts_with("[[") && !u.split(['/', '#', '?']).next().unwrap_or("").contains(':');
            if let (true, Some(d)) = (relative, dir) {
                l.url = format!("{}/{u}", crate::media::slash(d));
            }
            l
        })
        .collect();
    if ws.links.len() > 256 {
        ws.links.clear();
    }
    ws.links.insert(key, links.clone());
    Some((key, links))
}

/// Les liens d'un SVG qui n'est pas un fichier (`bytes://…` donné par l'hôte avec `ctx.include_bytes`) : ses octets
/// viennent des loaders d'egui ; les cibles restent telles quelles
fn svg_loaded_links(ui: &Ui, ws: &mut WidgetState, uri: &str) -> Option<(u64, Arc<[DiagramLink]>)> {
    if !uri.starts_with("bytes://") || !uri.to_ascii_lowercase().ends_with(".svg") {
        return None;
    }
    let egui::load::BytesPoll::Ready { bytes, .. } = ui.ctx().try_load_bytes(uri).ok()? else { return None };
    let key = hash_of((uri, bytes.len()));
    if let Some(links) = ws.links.get(&key) {
        return Some((key, links.clone()));
    }
    let links: Arc<[DiagramLink]> = diagram_links(&bytes).into();
    ws.links.insert(key, links.clone());
    Some((key, links))
}

/// Corps d'un bloc ```` ```mermaid ```` (sans les fences).
pub(crate) fn fenced_body(src: &str) -> &str {
    let after = src.split_once('\n').map_or("", |x| x.1);
    match after.rfind('\n') {
        Some(i) if after[i + 1..].trim_start().starts_with(['`', '~']) => &after[..i],
        _ if after.trim_start().starts_with(['`', '~']) => "",
        _ => after,
    }
}

fn mermaid(ui: &mut Ui, ws: &mut WidgetState, env: &Env, src: &str) {
    while let Ok((k, r)) = ws.chan.rx.try_recv() {
        ws.pending.remove(&k);
        ws.mermaid.insert(k, r);
    }
    let body = fenced_body(src).to_string();
    let theme = env.mermaid_theme.unwrap_or(if env.th.dark { "dark" } else { "default" });
    let key = hash_of((&body, theme));
    if !ws.mermaid.contains_key(&key) {
        if env.sync || cfg!(target_arch = "wasm32") {
            ws.mermaid.insert(key, render_mermaid(&body, theme));
        } else if ws.pending.insert(key) {
            let tx = ws.chan.tx.clone();
            let ctx = ui.ctx().clone();
            let theme = theme.to_string();
            std::thread::spawn(move || {
                let _ = tx.send((key, render_mermaid(&body, &theme)));
                ctx.request_repaint();
            });
        }
    }
    if ws.mermaid.len() > 128 {
        ws.mermaid.retain(|k, _| *k == key);
        ws.links.retain(|k, _| *k == key);
    }
    // un cadre arrondi comme les blocs de code, le diagramme centré dedans
    let th = env.th;
    let framed = egui::Frame::new()
        .fill(th.block_bg)
        .stroke(Stroke::new(1.0, th.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match ws.mermaid.get(&key).cloned() {
                Some(Rendered::Ok(svg)) => {
                    let links = ws.links.entry(key).or_insert_with(|| diagram_links(&svg).into()).clone();
                    let img = egui::Image::from_bytes(format!("bytes://mermaid-{key:x}.svg"), egui::load::Bytes::Shared(svg.clone()));
                    let shown = if env.image_scroll {
                        add_image(ui, img, ui.available_width(), Color32::WHITE, true)
                    } else {
                        ui.vertical_centered(|ui| add_image(ui, img, ui.available_width(), Color32::WHITE, false)).inner
                    };
                    if let Some(shown) = shown {
                        diagram_clicks(ui, ws, &links, shown, key);
                    }
                    Some(svg.clone())
                }
                Some(Rendered::Err(e)) => {
                    ui.label(RichText::new(format!("⚠ Mermaid : {e}")).small().color(Color32::from_rgb(230, 90, 90)));
                    None
                }
                None => {
                    ui.vertical_centered(|ui| ui.spinner());
                    None
                }
            }
        });
    if env.sync {
        return;
    }
    let frame = framed.response.rect;
    // au survol : « Agrandir » et « Voir la source » en haut à droite du cadre
    let hover = ui.ctx().pointer_hover_pos().is_some_and(|p| frame.contains(p) && ui.clip_rect().contains(p));
    let svg = framed.inner;
    if hover {
        let side = (th.base * 1.5).round();
        let mut x = frame.max.x - 8.0;
        if !env.read_only {
            let r = egui::Rect::from_min_size(egui::pos2(x - side, frame.min.y + 8.0), vec2(side, side));
            x -= side + 4.0;
            if icon_button(ui, ws, r, ui.id().with(("mermaid-src", key)), "Voir la source", th, |p, g, s| {
                p.text(g.center(), egui::Align2::CENTER_CENTER, "</>", FontId::monospace(g.height() * 0.85), s.color);
            }) {
                ws.edit_source = true;
            }
        }
        if svg.is_some() {
            let r = egui::Rect::from_min_size(egui::pos2(x - side, frame.min.y + 8.0), vec2(side, side));
            if icon_button(ui, ws, r, ui.id().with(("mermaid-zoom", key)), "Agrandir le diagramme", th, |p, g, s| {
                // deux flèches vers les coins opposés
                let (a, b) = (g.left_bottom(), g.right_top());
                let k = g.width() * 0.38;
                p.line(vec![a + vec2(0.0, -k), a, a + vec2(k, 0.0)], s);
                p.line(vec![b + vec2(-k, 0.0), b, b + vec2(0.0, k)], s);
                p.line_segment([a + vec2(1.0, -1.0), a + vec2(k, -k)], s);
                p.line_segment([b + vec2(-1.0, 1.0), b + vec2(-k, k)], s);
            }) {
                ws.zoomed = Some(key);
            }
        }
    }
    // le diagramme agrandi, dans une fenêtre modale (Échap ou un clic à côté la ferme)
    if ws.zoomed == Some(key)
        && let Some(svg) = svg
    {
        let screen = ui.ctx().content_rect();
        let modal = egui::Modal::new(ui.id().with(("mermaid-modal", key))).show(ui.ctx(), |ui| {
            let w = screen.width() * 0.85;
            ui.set_width(w);
            let img = egui::Image::from_bytes(format!("bytes://mermaid-{key:x}.svg"), egui::load::Bytes::Shared(svg))
                .max_width(w)
                .max_height(screen.height() * 0.8)
                .maintain_aspect_ratio(true);
            ui.vertical_centered(|ui| ui.add(img));
        });
        if modal.should_close() {
            ws.zoomed = None;
        }
    }
}

/// Un petit bouton dessiné (aucun glyphe de police à part ceux du texte) ; sa zone n'est pas pour le texte. Rend vrai
/// au clic.
fn icon_button(ui: &mut Ui, ws: &mut WidgetState, r: egui::Rect, id: egui::Id, tip: &str, th: &Theme, draw: impl FnOnce(&egui::Painter, egui::Rect, Stroke)) -> bool {
    ws.link_rects.push(r.intersect(ui.clip_rect()));
    let resp = ui.interact(r, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::label(ui.ctx(), resp.id, tip);
    let resp = resp.on_hover_text(tip);
    let p = ui.painter();
    p.rect(r, 5.0, th.block_bg, Stroke::new(1.0, th.border), egui::StrokeKind::Inside);
    if resp.hovered() {
        p.rect_filled(r, 5.0, th.weak.gamma_multiply(0.15));
    }
    let color = if resp.hovered() { th.strong } else { th.weak };
    draw(p, r.shrink(r.width() * 0.27), Stroke::new(1.3, color));
    resp.clicked()
}

/// Les nœuds liés d'un diagramme dessiné dans `shown` : la main au survol, la cible en bulle, le clic rendu comme un
/// lien de l'éditeur (`Output::link_clicked` ou `wikilink_clicked`)
fn diagram_clicks(ui: &mut Ui, ws: &mut WidgetState, links: &[DiagramLink], shown: egui::Rect, key: u64) {
    let clip = ui.clip_rect();
    for (i, link) in links.iter().enumerate() {
        let a = link.area;
        let r = egui::Rect::from_min_max(shown.lerp_inside(a.min.to_vec2()), shown.lerp_inside(a.max.to_vec2())).intersect(clip);
        if !r.is_positive() {
            continue;
        }
        ws.link_rects.push(r);
        ws.static_links.push(crate::StaticLink { rect: r, url: link.url.clone() });
        let resp = ui.interact(r, ui.id().with(("mermaid-link", key, i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = resp.on_hover_text(link.url.as_str());
        if resp.clicked() {
            ws.link = Some(diagram_target(&link.url));
        }
    }
}

/// Le rendu des balises HTML d'un texte (`<u>`, `<kbd>`, `<sub>`, `<sup>`, `<span style="color">`), par-dessus le
/// format du reste : `f` les styles inline de md-core, `color` celle d'un `<span>`.
pub fn html_format(tf: &mut TextFormat, f: u16, color: Option<Color32>, size: f32, th: &Theme) {
    use md_core::live::syntax::{KBD, SUB, SUP, UNDER};
    if let Some(c) = color {
        tf.color = c;
    }
    if f & KBD != 0 {
        tf.font_id = FontId::monospace(size * th.sheet.inline_code_scale);
        tf.background = th.code_bg;
    }
    if f & (SUB | SUP) != 0 {
        tf.font_id.size *= 0.72;
        tf.valign = if f & SUP != 0 { egui::Align::TOP } else { egui::Align::BOTTOM };
    }
    if f & UNDER != 0 {
        tf.underline = Stroke::new(1.0, tf.color);
    }
}

/// Texte d'une cellule : éléments inline stylés, syntaxe retirée ; un `<br>` y est un retour à la ligne.
pub fn rich_job(s: &str, th: &Theme, size: f32, color: Color32, wrap: f32) -> LayoutJob {
    const HIDDEN: u32 = 1 << 17;
    const BREAK: u32 = 1 << 18;
    let n = s.len();
    let mut st = vec![0u32; n];
    let mut colors: Vec<Option<Color32>> = vec![None; n];
    for sp in inline_spans(s) {
        for b in sp.range.clone() {
            st[b] |= sp.style as u32;
            if let Some([r, g, bl]) = sp.color {
                colors[b] = Some(Color32::from_rgb(r, g, bl));
            }
        }
        for m in &sp.marks {
            for b in m.clone() {
                st[b] |= HIDDEN;
            }
        }
        if sp.style == md_core::live::syntax::BR {
            st[sp.range.start] |= BREAK;
        }
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut a = 0;
    while a < n {
        let f = st[a];
        let mut b = a + 1;
        while b < n && ((st[b] == f && colors[b] == colors[a]) || !s.is_char_boundary(b)) {
            b += 1;
        }
        if f & BREAK != 0 {
            job.append("\n", 0.0, TextFormat { font_id: th.text_font(size, crate::Weight::Regular, false).0, color, ..Default::default() });
            // le reste de la balise est caché
            b = a + 1;
            while b < n && st[b] & HIDDEN != 0 && st[b] & BREAK == 0 && st[b] as u16 == f as u16 {
                b += 1;
            }
        } else if f & HIDDEN == 0 {
            let f8 = f as u16;
            let link = f8 & (LINK | WIKI) != 0;
            let bold = f8 & BOLD != 0;
            let weight = if bold { th.sheet.bold_weight } else { crate::Weight::Regular };
            let (font_id, skew) = if f8 & CODE != 0 {
                (FontId::monospace(size * th.sheet.inline_code_scale), f8 & ITAL != 0)
            } else {
                th.text_font(size, weight, f8 & ITAL != 0)
            };
            let mut tf = TextFormat {
                    font_id,
                    color: if f8 & MENTION != 0 {
                        th.accent
                    } else if link {
                        th.link
                    } else if bold && !th.real_bold() {
                        th.strong
                    } else {
                        color
                    },
                    italics: skew,
                    background: if f8 & CODE != 0 {
                        th.code_bg
                    } else if f8 & MARK != 0 {
                        Color32::from_rgba_unmultiplied(255, 208, 0, if th.dark { 70 } else { 110 })
                    } else if f8 & MENTION != 0 {
                        th.accent.gamma_multiply(if th.dark { 0.22 } else { 0.14 })
                    } else {
                        Color32::TRANSPARENT
                    },
                    strikethrough: if f8 & STRIKE != 0 { Stroke::new(1.0, th.weak) } else { Stroke::NONE },
                    underline: if link { Stroke::new(1.0, th.link.gamma_multiply(0.5)) } else { Stroke::NONE },
                    ..Default::default()
                };
            html_format(&mut tf, f8, colors[a].filter(|_| !link), size, th);
            job.append(&s[a..b], 0.0, tf);
        }
        a = b;
    }
    if job.text.is_empty() {
        job.append("", 0.0, TextFormat { font_id: th.text_font(size, crate::Weight::Regular, false).0, color, ..Default::default() });
    }
    job
}

/// Lien (url, wikilink ?) sous le point `p` (relatif au coin haut-gauche de la table) d'une table affichée.
pub fn link_at(ui: &Ui, src: &str, th: &Theme, width: f32, p: egui::Vec2) -> Option<(String, bool)> {
    let t = table::parse(src)?;
    let widths = col_widths(&t, th, width);
    let mut x = 0.0;
    let c = widths.iter().position(|w| {
        x += w;
        p.x < x
    })?;
    let x0 = x - widths[c];
    let mut y = 0.0;
    for r in 0..=t.rows.len() {
        let h = row_height(ui, &t, r, &widths, th);
        if p.y < y + h {
            let row = if r == 0 { &t.header } else { &t.rows[r - 1] };
            let txt = row.get(c)?.as_str();
            let align = t.align.get(c).copied().unwrap_or_default();
            return cell_link(ui, th, txt, widths[c] - 16.0, align, egui::pos2(p.x - x0 - 8.0, p.y - y - 4.0));
        }
        y += h;
    }
    None
}

/// Liens (url, rectangle) des cellules d'une table affichée, rectangles relatifs au coin haut-gauche de la table.
/// Même géométrie que `table_grid` et `link_at` ; sert au rendu statique (`StaticLayout::links`). `avail` : la largeur
/// donnée à la table (`f32::INFINITY` quand elle défile : largeurs naturelles).
pub fn table_links(ui: &Ui, src: &str, th: &Theme, avail: f32) -> Vec<(Rect, String)> {
    let Some(t) = table::parse(src) else { return Vec::new() };
    let widths = col_widths(&t, th, avail);
    let mut out = Vec::new();
    let mut y = 0.0;
    for r in 0..=t.rows.len() {
        let h = row_height(ui, &t, r, &widths, th);
        let row = if r == 0 { &t.header } else { &t.rows[r - 1] };
        let mut x = 0.0;
        for (c, w) in widths.iter().enumerate() {
            let txt = row.get(c).map_or("", |s| s.as_str());
            let spans: Vec<_> = inline_spans(txt).into_iter().filter(|sp| sp.style & (LINK | WIKI) != 0 && sp.url.is_some()).collect();
            if !spans.is_empty() {
                let color = if r == 0 { th.strong } else { th.text };
                let wrap = w - 16.0;
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(rich_job(txt, th, th.base, color, wrap)));
                let dx = match t.align.get(c).copied().unwrap_or_default() {
                    Align::Center => (wrap - galley.size().x) / 2.0,
                    Align::Right => wrap - galley.size().x,
                    _ => 0.0,
                }
                .max(0.0);
                // octet source -> numéro du caractère affiché (les marques de la syntaxe ne sont pas affichées)
                let mut hidden = vec![false; txt.len()];
                for sp in inline_spans(txt) {
                    for m in &sp.marks {
                        for b in m.clone() {
                            hidden[b] = true;
                        }
                    }
                    // un `<br>` est affiché comme un caractère (le retour à la ligne de `rich_job`)
                    if sp.style == md_core::live::syntax::BR {
                        hidden[sp.range.start] = false;
                    }
                }
                let mut shown_before = vec![0usize; txt.len() + 1];
                let mut n = 0;
                for (b, ch) in txt.char_indices() {
                    for k in b..b + ch.len_utf8() {
                        shown_before[k] = n;
                    }
                    if !hidden[b] {
                        n += 1;
                    }
                }
                shown_before[txt.len()] = n;
                let origin = egui::vec2(x + 8.0 + dx, y + 4.0);
                for sp in spans {
                    let (a, b) = (shown_before[sp.range.start], shown_before[sp.range.end]);
                    if b <= a {
                        continue;
                    }
                    let (ca, cb) = (egui::text::CCursor::new(a), egui::text::CCursor::new(b));
                    let (ra, rb) = (galley.layout_from_cursor(ca).row, galley.layout_from_cursor(cb).row);
                    let (pa, pb) = (galley.pos_from_cursor(ca), galley.pos_from_cursor(cb));
                    for row_i in ra..=rb {
                        let rr = galley.rows[row_i].rect();
                        let x0 = if row_i == ra { pa.min.x } else { rr.min.x };
                        let x1 = if row_i == rb { pb.min.x } else { rr.max.x };
                        let rect = Rect::from_min_max(egui::pos2(x0, rr.min.y), egui::pos2(x1.max(x0), rr.max.y)).translate(origin);
                        out.push((rect, sp.url.clone().unwrap_or_default()));
                    }
                }
            }
            x += w;
        }
        y += h;
    }
    out
}

/// Lien sous `local` (relatif au coin haut-gauche du texte de la cellule, de largeur `wrap`).
pub fn cell_link(ui: &Ui, th: &Theme, txt: &str, wrap: f32, align: Align, local: egui::Pos2) -> Option<(String, bool)> {
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(rich_job(txt, th, th.base, th.text, wrap)));
    let free = wrap - galley.size().x;
    let dx = match align {
        Align::Center => free / 2.0,
        Align::Right => free,
        _ => 0.0,
    }
    .max(0.0);
    let local = egui::pos2(local.x - dx, local.y);
    // le point doit être sur le texte (pas dans le vide à droite d'une ligne courte)
    if !galley.rect.expand(2.0).contains(local) {
        return None;
    }
    let ch = galley.cursor_from_pos(local.to_vec2()).index;
    let shown = galley.job.text.char_indices().nth(ch.into()).map_or(galley.job.text.len(), |(i, _)| i);
    // octet affiché → octet source (la syntaxe des marques est retirée)
    let spans = inline_spans(txt);
    let mut skip = vec![false; txt.len()];
    for sp in &spans {
        for m in &sp.marks {
            for b in m.clone() {
                skip[b] = true;
            }
        }
        if sp.style == md_core::live::syntax::BR {
            skip[sp.range.start] = false;
        }
    }
    let src_b = (0..txt.len()).filter(|&b| !skip[b]).nth(shown)?;
    spans
        .iter()
        .filter(|sp| sp.style & (LINK | WIKI) != 0 && sp.range.contains(&src_b))
        .min_by_key(|sp| sp.range.len())
        .and_then(|sp| sp.url.clone().map(|u| (u, sp.style & WIKI != 0)))
}

/// Largeurs des colonnes : selon le contenu, réduites proportionnellement à la largeur disponible.
pub fn col_widths(t: &table::Table, th: &Theme, avail: f32) -> Vec<f32> {
    let n = t.ncols().max(1);
    let mut widths: Vec<f32> = (0..n)
        .map(|c| {
            // la largeur du plus long contenu de la colonne, mesurée dans la police du texte
            let text_w = std::iter::once(&t.header)
                .chain(t.rows.iter())
                .filter_map(|r| r.get(c))
                .map(|s| th.ctx.fonts_mut(|f| f.layout_job(rich_job(s, th, th.base, th.text, f32::INFINITY))).size().x)
                .fold(0.0, f32::max);
            (text_w.ceil() + 18.0).clamp(48.0, 420.0)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    if total > avail {
        widths.iter_mut().for_each(|w| *w = (*w * avail / total).max(24.0));
    }
    widths
}

/// Hauteur de la ligne `r` (0 = en-tête) de la table.
pub fn row_height(ui: &Ui, t: &table::Table, r: usize, widths: &[f32], th: &Theme) -> f32 {
    let row = if r == 0 { &t.header } else { &t.rows[r - 1] };
    widths
        .iter()
        .enumerate()
        .map(|(c, w)| {
            let txt = row.get(c).map_or("", |s| s.as_str());
            ui.ctx().fonts_mut(|f| f.layout_job(rich_job(txt, th, th.base, th.text, w - 16.0))).size().y
        })
        .fold(0.0, f32::max)
        + 8.0
}

fn table(ui: &mut Ui, env: &Env, src: &str) {
    if env.table_scroll {
        // défilement : largeurs naturelles dans une zone qui défile horizontalement
        egui::ScrollArea::horizontal().id_salt(("live_table_scroll", hash_of(src))).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_max_width(f32::INFINITY);
            table_grid(ui, env, src, f32::INFINITY);
        });
    } else {
        let w = ui.available_width();
        table_grid(ui, env, src, w);
    }
}

fn table_grid(ui: &mut Ui, env: &Env, src: &str, avail: f32) {
    let th = env.th;
    let Some(t) = table::parse(src) else {
        ui.label(RichText::new(src).monospace());
        return;
    };
    let n = t.ncols().max(1);
    let widths = col_widths(&t, th, avail);
    let pad = vec2(8.0, 4.0);
    let top = ui.cursor().min;
    let mut y = top.y;
    let rows = std::iter::once((&t.header, true)).chain(t.rows.iter().map(|r| (r, false)));
    let painter = ui.painter().clone();
    let border = Stroke::new(1.0, th.weak.gamma_multiply(0.4));
    for (ri, (row, head)) in rows.enumerate() {
        let jobs: Vec<_> = (0..n)
            .map(|c| {
                let txt = row.get(c).map_or("", |s| s.as_str());
                let color = if head { th.strong } else { th.text };
                ui.ctx().fonts_mut(|f| f.layout_job(rich_job(txt, th, th.base, color, widths[c] - 2.0 * pad.x)))
            })
            .collect();
        let h = jobs.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * pad.y;
        let row_rect = Rect::from_min_size(egui::pos2(top.x, y), vec2(widths.iter().sum(), h));
        if head {
            painter.rect_filled(row_rect, 0.0, th.code_bg);
        } else if ri % 2 == 0 {
            painter.rect_filled(row_rect, 0.0, th.code_bg.gamma_multiply(0.45));
        }
        let mut x = top.x;
        for (c, g) in jobs.into_iter().enumerate() {
            let free = widths[c] - 2.0 * pad.x - g.size().x;
            let dx = match t.align.get(c).copied().unwrap_or_default() {
                Align::Center => free / 2.0,
                Align::Right => free,
                _ => 0.0,
            }
            .max(0.0);
            painter.galley(egui::pos2(x + pad.x + dx, y + pad.y), g, th.text);
            x += widths[c];
        }
        painter.hline(row_rect.x_range(), row_rect.max.y, border);
        y += h;
    }
    let w: f32 = widths.iter().sum();
    let outer = Rect::from_min_max(top, egui::pos2(top.x + w, y));
    painter.rect_stroke(outer, 2.0, border, egui::StrokeKind::Inside);
    let mut x = top.x;
    for wc in &widths[..n - 1] {
        x += wc;
        painter.vline(x, outer.y_range(), border);
    }
    ui.allocate_rect(outer, egui::Sense::hover());
}

fn embed(ui: &mut Ui, ws: &mut WidgetState, env: &Env, target: &str, src: &str, id: egui::Id) {
    let th = env.th;
    let (name, section) = match target.split_once('#') {
        Some((n, s)) => (n.trim(), Some(s.trim())),
        None => (target.trim(), None),
    };
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if IMAGE_EXT.contains(&ext.as_str()) {
        let w = crate::media::embed_size(src).0;
        image(ui, ws, env, name, w);
        return;
    }
    if !ext.is_empty() && ext != "md" {
        match env.embed.filter(|h| h.handles(&ext)) {
            Some(host) => {
                let path: Option<PathBuf> = env
                    .document_path
                    .and_then(|p| p.parent())
                    .or(env.base_dir)
                    .map(|d| d.join(name));
                let cx = EmbedCtx {
                    target: name,
                    ext: &ext,
                    section,
                    document_path: env.document_path,
                    path,
                    frontmatter: &[],
                    vars: env.vars,
                    read_only: env.read_only,
                    width: ui.available_width(),
                    height: embed_height(src),
                    size: crate::media::embed_size(src),
                    id,
                };
                egui::Frame::new().stroke(Stroke::new(1.0, th.weak.gamma_multiply(0.4))).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
                    host.show(ui, &cx);
                });
            }
            None => {
                ui.label(RichText::new(format!("![[{target}]] : format non pris en charge")).weak().italics());
            }
        }
        return;
    }
    // note Markdown
    let depth = DEPTH.with(|d| d.get());
    let text = env.resolver.and_then(|r| r(name));
    let body = match (&text, depth >= MAX_DEPTH) {
        (_, true) => Err("inclusion trop profonde (cycle ?)".to_string()),
        (None, _) => Err(format!("note introuvable : {name}")),
        (Some(t), _) => {
            let body = md_core::frontmatter::split(t).1;
            match section {
                Some(s) => extract(body, s).ok_or_else(|| format!("section introuvable : {s}")),
                None => Ok(body.to_string()),
            }
        }
    };
    let bar = th.accent;
    egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 4, top: 4, bottom: 4 }).show(ui, |ui| {
        let top = ui.cursor().min;
        match body {
            Err(e) => {
                ui.label(RichText::new(e).weak().italics());
            }
            Ok(body) => {
                // titres décalés sous le titre qui précède l'inclusion, numérotation continuée
                let ns = env.numbering.clone().unwrap_or_default();
                let body = shift_headings(&body, ns.level());
                // un éditeur par emplacement (une même note incluse deux fois n'a pas la même numérotation)
                let sub = ws.subs.entry(format!("{target}#{id:?}")).or_insert_with(|| super::MarkdownEditor::new(""));
                if sub.text() != body {
                    *sub = super::MarkdownEditor::new(&body);
                }
                sub.set_heading_numbers(env.heading_numbers);
                sub.set_numbering_start(ns);
                sub.base_dir = env.base_dir.map(Path::to_path_buf);
                sub.resolver = env.resolver.cloned();
                sub.embed = env.embed.cloned();
                DEPTH.with(|d| d.set(depth + 1));
                let top_abs = ui.cursor().min.y;
                let sl = sub.show_static(ui);
                DEPTH.with(|d| d.set(depth));
                if env.sync {
                    ws.collected.push((top_abs, sl));
                }
            }
        }
        let bottom = ui.min_rect().max.y;
        ui.painter().vline(top.x - 8.0, top.y..=bottom, Stroke::new(3.0, bar.gamma_multiply(0.6)));
    });
}

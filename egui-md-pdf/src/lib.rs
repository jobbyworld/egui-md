//! Export PDF d'egui-md.
//!
//! Le document est dessiné par egui-md hors écran ([`MarkdownEditor::show_static`] : le même rendu que
//! l'éditeur, diagrammes Mermaid, blocs de tâches et inclusions compris). Ce qu'egui a dessiné (texte en glyphes
//! placés, rectangles, chemins, images) est découpé en pages entre deux lignes de texte et écrit avec le writer de
//! `craft-pdf`. La couverture, la table des matières, l'en-tête et le pied de page sont dessinés par egui aussi,
//! dans le même contexte : un thème est un jeu de `Visuals`.
//!
//! Les titres de `show_static` donnent les signets et la table des matières ; ses liens deviennent des liens du
//! PDF (`#Titre` mène au titre dans le document).
//!
//! ```no_run
//! let mut editor = egui_md::MarkdownEditor::new("# Titre\n\nTexte.");
//! editor.set_base_dir("docs");
//! let pdf = egui_md_pdf::build(&mut editor, &egui_md_pdf::Options::default()).unwrap();
//! std::fs::write("titre.pdf", pdf.bytes).unwrap();
//! ```

mod paint;

use std::collections::HashMap;
use std::sync::Arc;

use craft_pdf::write::{self as w, backend as k};
use egui::{self, epaint, Color32, FontId, Pos2, Rect, RichText};
use egui_md::MarkdownEditor;

use paint::{fill_of, Fonts, Painter};

/// Points PDF par point egui (un point egui est un pixel CSS : 96 par pouce ; un point PDF vaut 1/72 de pouce).
const SCALE: f32 = 0.75;
/// Densité des textures (images, diagrammes) : nettes à l'impression.
const DENSITY: f32 = 2.0;

type Textures = HashMap<egui::TextureId, Arc<egui::ColorImage>>;

// ---- options -----------------------------------------------------------------------------------------

/// Taille de la page et marge, en points PDF.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub w: f32,
    pub h: f32,
    pub margin: f32,
}

impl Geo {
    const MM: f32 = 72.0 / 25.4;

    /// A4 portrait, marges de 20 mm.
    pub fn a4() -> Self {
        Self { w: 210.0 * Self::MM, h: 297.0 * Self::MM, margin: 20.0 * Self::MM }
    }

    /// Letter US portrait, marges de 20 mm.
    pub fn letter() -> Self {
        Self { w: 612.0, h: 792.0, margin: 20.0 * Self::MM }
    }

    /// Format par son nom (`a4`, `a5`, `a3`, `letter`, `legal`), marges de 20 mm (15 en A5).
    pub fn parse(name: &str) -> Option<Self> {
        let mm = Self::MM;
        Some(match name.to_ascii_lowercase().as_str() {
            "a4" => Self::a4(),
            "a5" => Self { w: 148.0 * mm, h: 210.0 * mm, margin: 15.0 * mm },
            "a3" => Self { w: 297.0 * mm, h: 420.0 * mm, margin: 20.0 * mm },
            "letter" => Self::letter(),
            "legal" => Self { w: 612.0, h: 1008.0, margin: 20.0 * mm },
            _ => return None,
        })
    }

    /// La même page couchée.
    pub fn landscape(self) -> Self {
        Self { w: self.h, h: self.w, ..self }
    }

    /// largeur du texte, en points egui
    fn content_w(&self) -> f32 {
        (self.w - 2.0 * self.margin) / SCALE
    }
    /// hauteur du texte d'une page, en points egui
    fn content_h(&self) -> f32 {
        (self.h - 2.0 * self.margin) / SCALE
    }
}

impl Default for Geo {
    fn default() -> Self {
        Self::a4()
    }
}

/// Couleurs du document.
#[derive(Clone, Debug)]
pub struct Theme {
    pub dark: bool,
    /// le papier, quand il n'est pas blanc
    pub background: Option<Color32>,
    /// texte noir, sans teinte : pour une imprimante
    pub print: bool,
    /// couleur principale : cases cochées, mentions, filet de la couverture (sinon celle du thème)
    pub accent: Option<Color32>,
    /// couleur des titres
    pub heading: Option<Color32>,
    /// couleur des liens
    pub link: Option<Color32>,
}

impl Theme {
    pub fn light() -> Self {
        Self { dark: false, background: None, print: false, accent: None, heading: None, link: None }
    }
    pub fn dark() -> Self {
        Self { background: Some(Color32::from_gray(27)), dark: true, ..Self::light() }
    }
    pub fn print() -> Self {
        Self { print: true, ..Self::light() }
    }

    /// `light`, `dark` ou `print`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "light" | "clair" => Some(Self::light()),
            "dark" | "sombre" => Some(Self::dark()),
            "print" | "impression" => Some(Self::print()),
            _ => None,
        }
    }

    fn visuals(&self) -> egui::Visuals {
        let mut visuals = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        if self.print {
            visuals.widgets.noninteractive.fg_stroke.color = Color32::BLACK;
            visuals.widgets.active.fg_stroke.color = Color32::BLACK;
            visuals.hyperlink_color = Color32::from_rgb(0, 51, 153);
        }
        if let Some(bg) = self.background {
            visuals.panel_fill = bg;
            visuals.window_fill = bg;
        }
        if let Some(c) = self.accent {
            visuals.selection.bg_fill = c;
        }
        if let Some(c) = self.link {
            visuals.hyperlink_color = c;
        }
        visuals
    }

    fn mermaid(&self) -> &'static str {
        if self.dark { "dark" } else { "default" }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}

/// La page de garde. Le titre manquant est celui du document.
#[derive(Default, Clone, Debug)]
pub struct Cover {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
    /// une image (PNG, JPEG, SVG…) en haut de la page
    pub logo: Option<std::path::PathBuf>,
    /// hauteur du logo, en points (défaut 60)
    pub logo_height: Option<f32>,
}

/// Textes de gauche, du centre et de droite d'un en-tête ou d'un pied de page, avec des variables :
/// - `{page}`, `{pages}` : la page et le nombre de pages ;
/// - `{chapter}` (`{chapitre}`) : le dernier titre de premier niveau commencé à cette page ; `{section}` : le
///   dernier sous-titre de ce chapitre ;
/// - `{title}` (`{titre}`), `{author}` (`{auteur}`), `{date}` (`AAAA-MM-JJ`), `{stem}` (`{fichier}`) : le nom du
///   fichier sans extension ;
/// - toute clé du front matter (`{client}`, `{version}`…). Une variable inconnue ne donne rien.
#[derive(Default, Clone, Debug)]
pub struct Bar {
    pub left: String,
    pub center: String,
    pub right: String,
}

impl Bar {
    /// `{page} / {pages}` au centre.
    pub fn page_numbers() -> Self {
        Self { center: "{page} / {pages}".into(), ..Default::default() }
    }
}

/// Réglages de l'export.
#[derive(Clone, Debug)]
pub struct Options {
    pub theme: Theme,
    pub geo: Geo,
    /// titre du PDF (métadonnées, couverture, `{title}`) ; sinon le premier titre de niveau 1
    pub title: Option<String>,
    pub author: Option<String>,
    pub cover: Option<Cover>,
    /// table des matières : son titre et le niveau de titres le plus profond qu'elle montre
    pub toc: Option<(String, u8)>,
    /// les titres en signets du PDF
    pub bookmarks: bool,
    pub header: Option<Bar>,
    pub footer: Option<Bar>,
    /// `{stem}` des barres (sinon le nom du document de l'éditeur)
    pub stem: Option<String>,
    /// taille du texte courant, en points egui (None : celle de l'éditeur)
    pub text_size: Option<f32>,
    /// polices du système pour les caractères que les polices d'egui n'ont pas (émojis, idéogrammes…)
    pub system_fonts: bool,
    /// polices du texte (normal, italique, demi-gras, gras) ; `None` : Inter avec la feature `fonts`
    pub text_faces: Option<egui_md::fonts::Faces>,
}

impl Default for Options {
    /// A4, thème clair, signets, numéros de page en bas ; sans couverture ni table des matières.
    fn default() -> Self {
        Self {
            theme: Theme::light(),
            geo: Geo::a4(),
            title: None,
            author: None,
            cover: None,
            toc: None,
            bookmarks: true,
            header: None,
            footer: Some(Bar::page_numbers()),
            stem: None,
            text_size: None,
            system_fonts: true,
            text_faces: None,
        }
    }
}

/// Le PDF écrit.
pub struct Pdf {
    pub bytes: Vec<u8>,
    /// nombre de pages
    pub pages: usize,
    /// ce qui n'a pas pu être dessiné, et combien de fois (un glyphe sans police, une ombre floue…)
    pub skipped: Vec<(String, usize)>,
}

// ---- egui hors écran ---------------------------------------------------------------------------------

struct Rendered {
    shapes: Vec<epaint::ClippedShape>,
    height: f32,
}

struct Env {
    ctx: egui::Context,
    textures: Textures,
    provider: Option<Arc<dyn epaint::text::FontProvider>>,
}

impl Env {
    fn new(o: &Options) -> Self {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let provider: Option<Arc<dyn epaint::text::FontProvider>> =
            o.system_fonts.then(|| Arc::new(egui_system_font_provider::SystemFontProvider::new()) as _);
        if let Some(p) = &provider {
            ctx.add_font_provider(p.clone());
        }
        if let Some(faces) = &o.text_faces {
            egui_md::fonts::set(&ctx, faces);
        }
        ctx.set_pixels_per_point(DENSITY);
        let which = if o.theme.dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.set_theme(which);
        ctx.set_visuals_of(which, o.theme.visuals());
        Self { ctx, textures: Textures::new(), provider }
    }

    /// Lance `f` dans un `Ui` de cette largeur. Avec `wait`, la frame est relancée jusqu'à ce que plus rien ne
    /// change : les images se chargent dans des threads.
    fn render(&mut self, width: f32, wait: bool, mut f: impl FnMut(&mut egui::Ui)) -> Rendered {
        let mut height = 0.0;
        let mut shapes = Vec::new();
        let mut quiet = 0;
        let (passes, patience) = if wait { (200, 6) } else { (2, 2) };
        for _ in 0..passes {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 200_000.0))),
                ..Default::default()
            };
            let before = (height, self.textures.len());
            let mut output = self.ctx.run_ui(input, |ui| {
                f(ui);
                height = ui.min_rect().height();
            });
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    if let (None, egui::ImageData::Color(image)) = (delta.pos, &delta.image) {
                        self.textures.insert(*id, image.clone());
                    }
                }
            }
            output.textures_delta.clear();
            shapes = output.shapes;
            let again = output.viewport_output.values().any(|v| v.repaint_delay.is_zero());
            if again || before != (height, self.textures.len()) {
                quiet = 0;
            } else {
                quiet += 1;
                if quiet >= patience {
                    break;
                }
            }
            if wait {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        Rendered { shapes, height }
    }

    /// Trois textes sur une ligne : à gauche, au centre, à droite.
    fn bar(&mut self, width: f32, slots: [&str; 3], size: f32) -> Rendered {
        self.render(width, false, |ui| {
            let color = ui.visuals().weak_text_color();
            for (i, text) in slots.iter().enumerate() {
                if text.is_empty() {
                    continue;
                }
                let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(size), color);
                let w = galley.size().x;
                let x = match i {
                    0 => 0.0,
                    1 => (width - w) / 2.0,
                    _ => width - w,
                };
                ui.painter().galley(Pos2::new(x, 0.0), galley, color);
            }
        })
    }
}

// ---- titres et lignes --------------------------------------------------------------------------------

struct Heading {
    level: u8,
    title: String,
    /// numéro affiché devant le titre (vide sans numérotation)
    number: String,
    /// haut et bas, dans les coordonnées d'egui
    span: (f32, f32),
}

impl Heading {
    /// le titre tel que la table des matières et les signets le montrent : avec son numéro
    fn label(&self) -> String {
        if self.number.is_empty() { self.title.clone() } else { format!("{} {}", self.number, self.title) }
    }
}

fn text_shapes<'a>(shape: &'a epaint::Shape, out: &mut Vec<&'a epaint::TextShape>) {
    match shape {
        epaint::Shape::Vec(v) => v.iter().for_each(|s| text_shapes(s, out)),
        epaint::Shape::Text(t) => out.push(t),
        _ => {}
    }
}

/// Haut et bas de chaque ligne de texte dessinée.
fn row_spans(shapes: &[epaint::ClippedShape]) -> Vec<(f32, f32)> {
    let mut texts = Vec::new();
    shapes.iter().for_each(|s| text_shapes(&s.shape, &mut texts));
    let mut spans = Vec::new();
    for t in texts {
        for row in &t.galley.rows {
            let top = t.pos.y + row.pos.y;
            spans.push((top, top + row.row.size.y));
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

/// Ancre d'un titre : minuscules, espaces et `-` ignorés (`#Mon-titre` ≡ `# Mon titre`).
fn anchor(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

// ---- pages -------------------------------------------------------------------------------------------

/// Le haut de chaque page, en points egui. Une page finit avant la première ligne de texte qu'elle couperait, et
/// un titre n'est jamais la dernière chose d'une page : il passe à la suivante avec le texte qui le suit.
fn page_tops(spans: &[(f32, f32)], height: f32, headings: &[(f32, f32)], page: f32) -> Vec<f32> {
    let mut tops = vec![0.0];
    let mut start = 0.0;
    while start + page < height {
        let limit = start + page;
        let mut cut = spans
            .iter()
            .filter(|(top, bottom)| *top < limit - 0.5 && *bottom > limit + 0.5)
            .map(|(top, _)| *top)
            .fold(limit, f32::min);
        // un titre près du bas, ou suivi d'aucune ligne de texte avant la coupure (un sous-titre déjà passé à la
        // page suivante), y passe aussi
        let alone = |bottom: f32, cut: f32| !spans.iter().any(|(t, _)| *t > bottom - 1.0 && *t < cut - 0.5);
        while let Some((top, _)) = headings
            .iter()
            .find(|(top, bottom)| *top > start + 1.0 && *bottom <= cut + 1.0 && (*bottom >= cut - 36.0 || alone(*bottom, cut)))
        {
            cut = *top;
        }
        start = if cut > start + 1.0 { cut } else { limit };
        tops.push(start);
    }
    tops
}

fn page_of(tops: &[f32], y: f32) -> usize {
    tops.iter().rposition(|t| *t <= y + 0.5).unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq)]
enum Sec {
    Cover,
    Toc,
    Body,
}

struct PageSpec {
    sec: Sec,
    top: f32,
    /// le premier y qui n'est plus sur cette page
    end: f32,
}

fn specs(sec: Sec, tops: &[f32], page: f32) -> Vec<PageSpec> {
    tops.iter()
        .enumerate()
        .map(|(i, top)| PageSpec { sec, top: *top, end: tops.get(i + 1).copied().unwrap_or(f32::MAX).min(top + page) })
        .collect()
}

type OutlineItem = (u8, String, k::destination::XyzDestination);

fn outline(items: &[OutlineItem]) -> k::outline::Outline {
    fn nest(items: &[OutlineItem], i: &mut usize, level: u8) -> Vec<k::outline::OutlineNode> {
        let mut out = Vec::new();
        while *i < items.len() && items[*i].0 >= level {
            let (lvl, title, dest) = &items[*i];
            *i += 1;
            let mut node = k::outline::OutlineNode::new(title.clone(), dest.clone());
            for child in nest(items, i, *lvl + 1) {
                node.push_child(child);
            }
            out.push(node);
        }
        out
    }
    let mut outline = k::outline::Outline::new();
    let mut i = 0;
    let first = items.iter().map(|it| it.0).min().unwrap_or(1);
    for node in nest(items, &mut i, first) {
        outline.push_child(node);
    }
    outline
}

/// Les variables d'un document pour l'aperçu d'une barre : celles de l'export, avec la page 1, son nombre de
/// pages (`pages`) et le premier chapitre.
pub fn preview_vars(text: &str, stem: Option<&str>, pages: usize) -> HashMap<String, String> {
    let fm = egui_md::md_core::frontmatter::read(text);
    let headings: Vec<(usize, &str)> = egui_md::md_core::frontmatter::split(text)
        .1
        .lines()
        .filter_map(|l| {
            let n = l.chars().take_while(|c| *c == '#').count();
            (1..=6).contains(&n).then(|| l[n..].strip_prefix(' ')).flatten().map(|t| (n, t.trim()))
        })
        .collect();
    let top = headings.iter().map(|h| h.0).min().unwrap_or(1);
    let title = fm
        .get("title")
        .or_else(|| fm.get("titre"))
        .map(|e| e.value.to_text())
        .or_else(|| headings.iter().find(|h| h.0 == 1).map(|h| h.1.to_string()))
        .unwrap_or_default();
    let mut vars = document_vars(text, &title, None, stem, None);
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    vars.insert("date".into(), egui_md::md_core::live::tasks::format_date(today.div_euclid(86_400)));
    vars.insert("page".into(), "1".into());
    vars.insert("pages".into(), pages.to_string());
    if let Some(c) = headings.iter().find(|h| h.0 == top) {
        vars.insert("chapter".into(), c.1.to_string());
        vars.insert("chapitre".into(), c.1.to_string());
    }
    if let Some(sct) = headings.iter().find(|h| h.0 == top + 1) {
        vars.insert("section".into(), sct.1.to_string());
    }
    vars
}

/// Remplace les `{variable}` de `template` par leur valeur dans `vars` (clé en minuscules), ou par rien.
pub fn fill_template(template: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('}') {
            Some(b) if !after[..b].is_empty() && after[..b].chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) => {
                out.push_str(vars.get(&after[..b].to_lowercase()).map_or("", String::as_str));
                rest = &after[b + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Les variables communes à toutes les pages : front matter, titre, auteur, date, nom du fichier.
fn document_vars(text: &str, title: &str, author: Option<&str>, stem: Option<&str>, today: Option<String>) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    let fm = egui_md::md_core::frontmatter::read(text);
    for e in fm.entries.iter().filter(|e| !e.duplicate) {
        vars.insert(e.key.to_lowercase(), e.value.to_text());
    }
    let mut set = |keys: &[&str], v: &str| {
        for k in keys {
            vars.insert(k.to_string(), v.to_string());
        }
    };
    set(&["title", "titre"], title);
    if let Some(a) = author.map(str::to_string).or_else(|| fm.get("author").or_else(|| fm.get("auteur")).map(|e| e.value.to_text())) {
        set(&["author", "auteur"], &a);
    }
    if let Some(s) = stem {
        set(&["stem", "fichier"], s);
    }
    if let Some(d) = today {
        set(&["date"], &d);
    }
    vars
}

// ---- couverture et table des matières ----------------------------------------------------------------

fn draw_cover(ui: &mut egui::Ui, cover: &Cover, title: &str, geo: &Geo, heading: Option<Color32>) {
    let accent = ui.visuals().selection.bg_fill;
    let mut space = geo.content_h() * 0.30;
    if let Some(logo) = &cover.logo {
        let h = cover.logo_height.unwrap_or(60.0) / SCALE;
        ui.vertical_centered(|ui| {
            let uri = format!("file://{}", logo.display());
            ui.add(egui::Image::new(uri).max_height(h).max_width(geo.content_w() * 0.6).fit_to_exact_size(egui::vec2(geo.content_w() * 0.6, h)));
        });
        space -= h;
    }
    ui.add_space(space.max(20.0));
    ui.vertical_centered(|ui| {
        let mut t = RichText::new(title).size(38.0).strong();
        if let Some(c) = heading {
            t = t.color(c);
        }
        ui.label(t);
        ui.add_space(14.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(90.0, 3.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 1.5, accent);
        ui.add_space(18.0);
        if let Some(subtitle) = &cover.subtitle {
            ui.label(RichText::new(subtitle).size(19.0).weak());
            ui.add_space(8.0);
        }
    });
    ui.add_space(geo.content_h() * 0.30);
    ui.vertical_centered(|ui| {
        for line in [&cover.author, &cover.date].into_iter().flatten() {
            ui.label(RichText::new(line).size(15.0));
        }
    });
}

const TOC_ROW: f32 = 24.0;

fn draw_toc(ui: &mut egui::Ui, width: f32, title: &str, entries: &[(u8, String, usize)], rects: &mut Vec<Rect>) {
    rects.clear();
    ui.label(RichText::new(title).size(30.0));
    ui.add_space(14.0);
    let top_level = entries.iter().map(|e| e.0).min().unwrap_or(1);
    for (level, text, page) in entries {
        let indent = (*level - top_level) as f32 * 20.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, TOC_ROW), egui::Sense::hover());
        rects.push(rect);
        let color = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let size = if *level == top_level { 16.0 } else { 14.5 };
        let number = ui.painter().layout_no_wrap(page.to_string(), FontId::proportional(size), color);
        let room = (width - indent - number.size().x - 30.0).max(50.0);
        let mut job = egui::text::LayoutJob::simple(text.clone(), FontId::proportional(size), color, room);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let title_galley = ui.fonts_mut(|f| f.layout_job(job));
        let y = rect.top() + (TOC_ROW - title_galley.size().y) / 2.0;
        let title_w = title_galley.size().x;
        ui.painter().galley(Pos2::new(rect.left() + indent, y), title_galley, color);
        // les points de conduite entre le titre et le numéro
        let dot = ui.painter().layout_no_wrap(". ".to_string(), FontId::proportional(size), weak);
        let from = rect.left() + indent + title_w + 8.0;
        let to = rect.right() - number.size().x - 8.0;
        let count = ((to - from) / dot.size().x).floor().max(0.0) as usize;
        if count > 0 {
            let dots = ui.painter().layout_no_wrap(". ".repeat(count), FontId::proportional(size), weak);
            ui.painter().galley(Pos2::new(from, y), dots, weak);
        }
        ui.painter().galley(Pos2::new(rect.right() - number.size().x, y), number, color);
    }
}

// ---- le document -------------------------------------------------------------------------------------

/// Un texte Markdown en PDF, avec un éditeur réglé par défaut ; `base_dir` résout les images et inclusions
/// relatives. Pour un hôte (liens wiki, inclusions, variables), régler un [`MarkdownEditor`] et appeler [`build`].
pub fn markdown_to_pdf(text: &str, base_dir: Option<&std::path::Path>, o: &Options) -> Result<Pdf, String> {
    let mut editor = MarkdownEditor::new(text);
    if let Some(dir) = base_dir {
        editor.set_base_dir(dir);
    }
    build(&mut editor, o)
}

/// Le document de l'éditeur en PDF. L'éditeur garde ses réglages d'hôte (liens wiki, inclusions, dossier de
/// base…) ; l'export lui impose la largeur de la page, le thème Mermaid et `text_size` s'il est donné.
pub fn build(editor: &mut MarkdownEditor, o: &Options) -> Result<Pdf, String> {
    let geo = o.geo;
    let mut env = Env::new(o);

    // le corps
    editor.set_max_width(None);
    editor.set_default_width(None);
    editor.set_floating_toc(false);
    editor.set_mermaid_theme(Some(o.theme.mermaid()));
    editor.set_heading_color(o.theme.heading);
    if o.text_size.is_some() {
        editor.set_text_size(o.text_size);
    }
    let mut layout = egui_md::StaticLayout::default();
    let mut origin = 0.0;
    let body = env.render(geo.content_w(), true, |ui| {
        origin = ui.cursor().top();
        layout = editor.show_static(ui);
    });
    let spans = row_spans(&body.shapes);
    let headings: Vec<Heading> = layout
        .headings
        .iter()
        .map(|h| {
            let top = origin + h.y;
            let bottom = top + h.height;
            Heading { level: h.level, title: h.text.clone(), number: h.number.clone(), span: (top, bottom) }
        })
        .collect();
    let found: Vec<(f32, f32)> = headings.iter().map(|h| h.span).collect();
    let body_tops = page_tops(&spans, body.height, &found, geo.content_h());

    let fm = egui_md::md_core::frontmatter::read(editor.text());
    let fm_title = fm.get("title").or_else(|| fm.get("titre")).map(|e| e.value.to_text()).filter(|t| !t.is_empty());
    let title = o
        .title
        .clone()
        .or(fm_title)
        .or_else(|| headings.iter().find(|h| h.level == 1).map(|h| h.title.clone()))
        .unwrap_or_default();
    let stem = o.stem.clone().or_else(|| editor.document_path().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()));
    let vars = document_vars(editor.text(), &title, o.author.as_deref(), stem.as_deref(), editor.today());
    let top_level = headings.iter().map(|h| h.level).min().unwrap_or(1);

    // la couverture
    let cover = o.cover.as_ref().map(|c| {
        let cover_title = c.title.clone().unwrap_or_else(|| title.clone());
        env.render(geo.content_w(), c.logo.is_some(), |ui| draw_cover(ui, c, &cover_title, &geo, o.theme.heading))
    });
    let cover_pages = usize::from(cover.is_some());

    // la table des matières : dessinée une fois pour compter ses pages, puis avec les numéros
    let toc_entries: Vec<&Heading> =
        headings.iter().filter(|h| o.toc.as_ref().is_some_and(|(_, depth)| h.level <= *depth)).collect();
    let mut toc_rects = Vec::new();
    let mut toc = None;
    let mut toc_tops = Vec::new();
    if let Some((toc_title, _)) = &o.toc {
        let probe: Vec<(u8, String, usize)> = toc_entries.iter().map(|h| (h.level, h.label(), 0)).collect();
        let first = env.render(geo.content_w(), false, |ui| draw_toc(ui, geo.content_w(), toc_title, &probe, &mut toc_rects));
        toc_tops = page_tops(&row_spans(&first.shapes), first.height, &[], geo.content_h());
        let offset = cover_pages + toc_tops.len();
        let entries: Vec<(u8, String, usize)> =
            toc_entries.iter().map(|h| (h.level, h.label(), offset + page_of(&body_tops, h.span.0) + 1)).collect();
        toc = Some(env.render(geo.content_w(), false, |ui| draw_toc(ui, geo.content_w(), toc_title, &entries, &mut toc_rects)));
    }
    let offset = cover_pages + toc_tops.len();

    // les pages, dans l'ordre
    let mut pages: Vec<PageSpec> = Vec::new();
    if cover.is_some() {
        pages.push(PageSpec { sec: Sec::Cover, top: 0.0, end: f32::MAX });
    }
    if toc.is_some() {
        pages.extend(specs(Sec::Toc, &toc_tops, geo.content_h()));
    }
    pages.extend(specs(Sec::Body, &body_tops, geo.content_h()));
    let total = pages.len();

    let mut skipped = HashMap::new();
    let provider = env.provider.clone();
    let defs = env.ctx.fonts(|f| f.definitions().clone());
    let bytes = w::guard::<_, w::WriteError>(|| {
        let metadata = w::Metadata {
            creator: "egui-md".into(),
            producer: "egui-md-pdf".into(),
            title: (!title.is_empty()).then(|| title.clone()),
            authors: o.author.iter().cloned().collect(),
            ..Default::default()
        };
        let mut writer = w::Writer::new(k::SerializeSettings::default(), metadata);
        let mut fonts = Fonts::new(defs.clone(), provider.clone());

        let dest = |y: f32| {
            let page = page_of(&body_tops, y);
            let local = ((y - body_tops[page]) * SCALE + geo.margin - 6.0).max(0.0);
            k::destination::XyzDestination::new(offset + page, k::geom::Point::from_xy(geo.margin, local))
        };
        // la cible d'un lien : une adresse, ou un titre du document (`#Titre`)
        let target = |url: &str| -> Option<k::annotation::Target> {
            if let Some(name) = url.strip_prefix('#') {
                let wanted = anchor(name);
                let h = headings.iter().find(|h| anchor(&h.title) == wanted)?;
                return Some(k::annotation::Target::Destination(k::destination::Destination::Xyz(dest(h.span.0))));
            }
            w::uri_target(url)
        };

        if o.bookmarks {
            let items: Vec<OutlineItem> = headings.iter().map(|h| (h.level, h.label(), dest(h.span.0))).collect();
            if !items.is_empty() {
                writer.document_mut().set_outline(outline(&items));
            }
        }

        for (index, spec) in pages.iter().enumerate() {
            let rendered = match spec.sec {
                Sec::Cover => cover.as_ref().unwrap(),
                Sec::Toc => toc.as_ref().unwrap(),
                Sec::Body => &body,
            };
            let document = writer.document_mut();
            let mut page = document.start_page_with(k::page::PageSettings::from_wh(geo.w, geo.h).unwrap());
            {
                let mut surface = page.surface();
                // le papier
                if let Some(color) = o.theme.background {
                    let mut pb = k::geom::PathBuilder::new();
                    pb.push_rect(k::geom::Rect::from_xywh(0.0, 0.0, geo.w, geo.h).unwrap());
                    surface.set_fill(Some(fill_of(color)));
                    surface.set_stroke(None);
                    surface.draw_path(&pb.finish().unwrap());
                }
                // le contenu, coupé au corps de la page
                let mut clip = k::geom::PathBuilder::new();
                let height = ((spec.end - spec.top) * SCALE).min(geo.h - 2.0 * geo.margin);
                // un peu de marge à gauche et à droite : les cadres arrondis débordent d'un trait
                clip.push_rect(k::geom::Rect::from_xywh(geo.margin - 4.0, geo.margin, geo.w - 2.0 * geo.margin + 8.0, height).unwrap());
                surface.push_clip_path(&clip.finish().unwrap(), &k::paint::FillRule::NonZero);
                let mut painter = Painter {
                    surface: &mut surface,
                    fonts: &mut fonts,
                    textures: &env.textures,
                    page_h: geo.h,
                    top: spec.top,
                    origin: (geo.margin, geo.margin),
                    skipped: &mut skipped,
                };
                for clipped in &rendered.shapes {
                    painter.shape(&clipped.shape);
                }
                surface.pop();

                // en-tête et pied de page, sauf sur la couverture
                if spec.sec != Sec::Cover {
                    for (bar, y) in [(&o.header, geo.margin * 0.45), (&o.footer, geo.h - geo.margin * 0.55)] {
                        let Some(bar) = bar else { continue };
                        let mut vars = vars.clone();
                        vars.insert("page".into(), (index + 1).to_string());
                        vars.insert("pages".into(), total.to_string());
                        // le chapitre et la section en cours à cette page (le dernier commencé avant sa fin)
                        if spec.sec == Sec::Body {
                            let before: Vec<&Heading> = headings.iter().filter(|h| h.span.0 < spec.end).collect();
                            let chapter = before.iter().rposition(|h| h.level == top_level);
                            if let Some(c) = chapter {
                                vars.insert("chapter".into(), before[c].title.clone());
                                vars.insert("chapitre".into(), before[c].title.clone());
                            }
                            let from = chapter.map_or(0, |c| c + 1);
                            if let Some(sec) = before[from..].iter().rev().find(|h| h.level == top_level + 1) {
                                vars.insert("section".into(), sec.title.clone());
                            }
                        }
                        let slots = [&bar.left, &bar.center, &bar.right].map(|s| fill_template(s, &vars));
                        if slots.iter().all(|s| s.is_empty()) {
                            continue;
                        }
                        let strip = env.bar(geo.content_w(), [&slots[0], &slots[1], &slots[2]], 11.0);
                        let mut painter = Painter {
                            surface: &mut surface,
                            fonts: &mut fonts,
                            textures: &env.textures,
                            page_h: geo.h,
                            top: 0.0,
                            origin: (geo.margin, y),
                            skipped: &mut skipped,
                        };
                        for clipped in &strip.shapes {
                            painter.shape(&clipped.shape);
                        }
                    }
                }
                surface.finish();
            }

            // les liens de la page
            let on_page = |y: f32| y >= spec.top - 0.5 && y < spec.end;
            let to_pdf = |r: Rect| {
                k::geom::Rect::from_xywh(
                    r.min.x * SCALE + geo.margin,
                    (r.min.y - spec.top) * SCALE + geo.margin,
                    r.width() * SCALE,
                    r.height() * SCALE,
                )
            };
            let mut annotations: Vec<(k::geom::Rect, k::annotation::Target)> = Vec::new();
            match spec.sec {
                Sec::Body => {
                    for link in &layout.links {
                        if let (true, Some(r), Some(t)) = (on_page(link.rect.min.y), to_pdf(link.rect), target(&link.url)) {
                            annotations.push((r, t));
                        }
                    }
                }
                Sec::Toc => {
                    for (rect, heading) in toc_rects.iter().zip(&toc_entries) {
                        if let (true, Some(r)) = (on_page(rect.min.y), to_pdf(*rect)) {
                            let t = k::annotation::Target::Destination(k::destination::Destination::Xyz(dest(heading.span.0)));
                            annotations.push((r, t));
                        }
                    }
                }
                Sec::Cover => {}
            }
            for (rect, t) in annotations {
                page.add_annotation(k::annotation::LinkAnnotation::new(rect, t).into());
            }
            page.finish();
        }
        writer.finish()
    })
    .map_err(|e| e.to_string())?;

    let mut skipped: Vec<(String, usize)> = skipped.into_iter().collect();
    skipped.sort();
    Ok(Pdf { bytes, pages: total, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_anchor_ignores_case_spaces_and_dashes() {
        assert_eq!(anchor("Les tâches récurrentes"), anchor("les-tâches-récurrentes"));
        assert_ne!(anchor("Un"), anchor("Deux"));
    }

    #[test]
    fn a_page_breaks_before_a_row_it_would_cut_and_keeps_a_heading_with_its_text() {
        // des lignes de 20 points ; une page de 100
        let spans: Vec<(f32, f32)> = (0..20).map(|i| (i as f32 * 20.0 + 5.0, i as f32 * 20.0 + 25.0)).collect();
        let tops = page_tops(&spans, 400.0, &[], 100.0);
        assert_eq!(tops[1], 85.0, "la ligne 85..105 passe à la page suivante");
        // un titre en bas de la première page la suit
        let tops = page_tops(&spans, 400.0, &[(65.0, 85.0)], 100.0);
        assert_eq!(tops[1], 65.0);
        // un titre suivi d'un blanc jusqu'à la coupure (le sous-titre passé à la page suivante) la suit aussi
        let spans = vec![(5.0, 25.0), (25.0, 45.0), (95.0, 115.0), (115.0, 135.0)];
        let tops = page_tops(&spans, 300.0, &[(25.0, 45.0), (95.0, 115.0)], 100.0);
        assert_eq!(tops[1], 25.0);
    }

    #[test]
    fn a_bar_says_its_variables() {
        let text = "---\ntitle: Rapport\nclient: ACME\n---\n# Un\n";
        let mut vars = document_vars(text, "Rapport", None, Some("rapport-2026"), Some("2026-12-15".into()));
        vars.insert("page".into(), "2".into());
        assert_eq!(fill_template("{titre} · {client} — {stem}", &vars), "Rapport · ACME — rapport-2026");
        assert_eq!(fill_template("{page}/{pages}{inconnue} {date} {pas une variable}", &vars), "2/ 2026-12-15 {pas une variable}");
    }

    #[test]
    fn a_markdown_text_gives_a_pdf_with_its_pages() {
        let text = "# Titre\n\nUn paragraphe.\n\n## Partie\n\n- [ ] une tâche 📅 2026-12-20\n\n[vers la partie](#Partie)\n";
        let o = Options { system_fonts: false, toc: Some(("Sommaire".into(), 3)), cover: Some(Cover::default()), ..Default::default() };
        let pdf = markdown_to_pdf(text, None, &o).expect("un PDF");
        assert!(pdf.bytes.starts_with(b"%PDF"));
        assert_eq!(pdf.pages, 3, "couverture, sommaire, corps");
        // chaque lettre a sa police (les émojis demandent celles du système, coupées ici)
        assert!(pdf.skipped.iter().all(|(what, _)| what.contains("U+1F")), "{:?}", pdf.skipped);
    }
}

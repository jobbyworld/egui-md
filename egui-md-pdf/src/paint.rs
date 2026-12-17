//! Le dessin : les formes d'egui (texte en glyphes placés, rectangles, chemins, images) écrites sur une page
//! PDF par le writer de craft-pdf. Repris de l'export de finder-rs (`finder-text/src/markdown_pdf.rs`).

use std::collections::HashMap;
use std::sync::Arc;

use craft_pdf::write::{self as w, backend as k};
use egui::{epaint, Color32, FontFamily, Pos2, Rect};
use egui::epaint::text::{FallbackRequest, FontProvider};

use crate::{Textures, SCALE};

// ---- fonts -------------------------------------------------------------------------------------------

/// Les polices du PDF, choisies comme egui les choisit : celles des `FontDefinitions` d'abord, puis celle que le
/// fournisseur de polices du système (le même que celui du contexte) trouve pour un caractère qu'elles n'ont pas
/// (émojis, idéogrammes…).
pub(crate) struct Fonts {
    defs: egui::FontDefinitions,
    provider: Option<Arc<dyn FontProvider>>,
    /// polices trouvées par le fournisseur, par famille, dans l'ordre où elles l'ont été
    discovered: HashMap<FontFamily, Vec<String>>,
    pdf: HashMap<String, k::text::Font>,
    shapers: HashMap<String, harfrust::Font>,
}

impl Fonts {
    /// `defs` : les polices du contexte qui a fait le rendu (celles qu'egui a déclarées, dont les familles du gras et
    /// de l'italique d'egui-md), pour retrouver la police de chaque glyphe.
    pub(crate) fn new(defs: egui::FontDefinitions, provider: Option<Arc<dyn FontProvider>>) -> Self {
        Self { defs, provider, discovered: HashMap::new(), pdf: HashMap::new(), shapers: HashMap::new() }
    }

    /// Les polices de la famille dans l'ordre où egui les essaie ; une police du système est ajoutée quand
    /// aucune n'a `c`.
    fn chain(&mut self, family: &FontFamily, c: char) -> Vec<String> {
        let mut names = self.defs.families.get(family).cloned().unwrap_or_default();
        names.extend(self.discovered.get(family).cloned().unwrap_or_default());
        let has = |defs: &egui::FontDefinitions, name: &str| {
            defs.font_data.get(name).is_some_and(|d| ttf_parser::Face::parse((*d.font).as_ref(), d.index).is_ok_and(|f| f.glyph_index(c).is_some()))
        };
        if !names.iter().any(|n| has(&self.defs, n))
            && let Some(found) = self.provider.as_ref().and_then(|p| p.font_for(&FallbackRequest { cluster: &c.to_string(), family })) {
                let name = found.name.clone();
                self.defs.font_data.entry(name.clone()).or_insert_with(|| Arc::new(found.data));
                let list = self.discovered.entry(family.clone()).or_default();
                if !list.contains(&name) {
                    list.push(name.clone());
                    names.push(name);
                }
            }
        names
    }

    /// The glyphs of a text in a font, as egui shaped them (it uses the same shaper): a ligature such as "fi"
    /// is one glyph that stands for two characters, which the character to glyph table of the font cannot say.
    fn shape(&mut self, name: &str, text: &str) -> Option<Vec<k::text::KrillaGlyph>> {
        let data = self.defs.font_data.get(name)?.clone();
        let bytes: &[u8] = (*data.font).as_ref();
        let upem = ttf_parser::Face::parse(bytes, data.index).ok()?.units_per_em() as f32;
        if !self.shapers.contains_key(name) {
            let font = harfrust::Font::new(bytes.to_vec(), data.index)?;
            self.shapers.insert(name.to_string(), font);
        }
        let shaper_font = harfrust::ShaperFont::new(&self.shapers[name]);
        let mut buffer = harfrust::Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        harfrust::shape(&shaper_font, &mut buffer, harfrust::ShapeOptions::new()).ok()?;
        let shaped = buffer;
        let (infos, positions) = (shaped.glyph_infos(), shaped.glyph_positions());
        let glyphs = infos
            .iter()
            .zip(positions)
            .map(|(info, pos)| {
                let start = info.cluster as usize;
                let end = infos.iter().map(|i| i.cluster as usize).filter(|c| *c > start).min().unwrap_or(text.len());
                k::text::KrillaGlyph::new(
                    k::text::GlyphId::new(info.glyph_id),
                    pos.x_advance as f32 / upem,
                    pos.x_offset as f32 / upem,
                    pos.y_offset as f32 / upem,
                    0.0,
                    start..end,
                    None,
                )
            })
            .collect();
        Some(glyphs)
    }

    /// The font of the family that has a glyph for `c`, as egui picks it (the first one of the family),
    /// with the id of the glyph. Fonts are embedded once.
    fn resolve(&mut self, family: &FontFamily, c: char) -> Option<(String, k::text::Font, k::text::GlyphId)> {
        for name in self.chain(family, c) {
            let data = self.defs.font_data.get(&name)?.clone();
            let bytes: &[u8] = (*data.font).as_ref();
            let Ok(face) = ttf_parser::Face::parse(bytes, data.index) else { continue };
            let Some(glyph) = face.glyph_index(c) else { continue };
            if !self.pdf.contains_key(&name) {
                let font = w::font(bytes, data.index, None).ok()?;
                self.pdf.insert(name.clone(), font);
            }
            return Some((name.clone(), self.pdf[&name].clone(), k::text::GlyphId::new(glyph.0 as u32)));
        }
        None
    }
}

// ---- drawing -----------------------------------------------------------------------------------------

pub(crate) fn fill_of(c: Color32) -> k::paint::Fill {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    k::paint::Fill {
        paint: k::color::rgb::Color::new(r, g, b).into(),
        opacity: k::num::NormalizedF32::new(a as f32 / 255.0).unwrap(),
        ..Default::default()
    }
}

fn stroke_of(c: Color32, width: f32) -> k::paint::Stroke {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    k::paint::Stroke {
        paint: k::color::rgb::Color::new(r, g, b).into(),
        width: width * SCALE,
        opacity: k::num::NormalizedF32::new(a as f32 / 255.0).unwrap(),
        ..Default::default()
    }
}

pub(crate) struct Painter<'a, 'b> {
    pub surface: &'a mut k::surface::Surface<'b>,
    pub fonts: &'a mut Fonts,
    pub textures: &'a Textures,
    pub page_h: f32,
    /// the y of the top of the page in the coordinates of egui
    pub top: f32,
    /// where the origin of egui lands on the page, in PDF points
    pub origin: (f32, f32),
    /// what was not drawn, to be reported
    pub skipped: &'a mut HashMap<String, usize>,
}

impl Painter<'_, '_> {
    fn pt(&self, p: Pos2) -> (f32, f32) {
        (p.x * SCALE + self.origin.0, (p.y - self.top) * SCALE + self.origin.1)
    }

    pub(crate) fn shape(&mut self, shape: &epaint::Shape) {
        use epaint::Shape;
        match shape {
            Shape::Noop => {}
            Shape::Vec(shapes) => shapes.iter().for_each(|s| self.shape(s)),
            Shape::Text(t) => self.text(t),
            Shape::Rect(r) => self.rect(r),
            Shape::LineSegment { points, stroke } => {
                let mut pb = k::geom::PathBuilder::new();
                let (x0, y0) = self.pt(points[0]);
                let (x1, y1) = self.pt(points[1]);
                pb.move_to(x0, y0);
                pb.line_to(x1, y1);
                self.draw_path(pb, None, Some(stroke_of(stroke.color, stroke.width)));
            }
            Shape::Path(p) => {
                if p.points.len() >= 2 {
                    let mut pb = k::geom::PathBuilder::new();
                    for (i, point) in p.points.iter().enumerate() {
                        let (x, y) = self.pt(*point);
                        if i == 0 {
                            pb.move_to(x, y)
                        } else {
                            pb.line_to(x, y)
                        }
                    }
                    if p.closed {
                        pb.close();
                    }
                    let stroke = match p.stroke.color {
                        epaint::ColorMode::Solid(c) if p.stroke.width > 0.0 => Some(stroke_of(c, p.stroke.width)),
                        _ => None,
                    };
                    let fill = (p.fill != Color32::TRANSPARENT).then(|| fill_of(p.fill));
                    self.draw_path(pb, fill, stroke);
                }
            }
            Shape::Circle(c) => {
                let (cx, cy) = self.pt(c.center);
                let r = c.radius * SCALE;
                let mut pb = k::geom::PathBuilder::new();
                ellipse(&mut pb, cx, cy, r, r);
                let stroke = (c.stroke.width > 0.0).then(|| stroke_of(c.stroke.color, c.stroke.width));
                let fill = (c.fill != Color32::TRANSPARENT).then(|| fill_of(c.fill));
                self.draw_path(pb, fill, stroke);
            }
            Shape::Mesh(mesh) => self.mesh(mesh),
            _ => *self.skipped.entry("other shapes".to_string()).or_default() += 1,
        }
    }

    fn draw_path(&mut self, pb: k::geom::PathBuilder, fill: Option<k::paint::Fill>, stroke: Option<k::paint::Stroke>) {
        if fill.is_none() && stroke.is_none() {
            return;
        }
        if let Some(path) = pb.finish() {
            self.surface.set_fill(fill);
            self.surface.set_stroke(stroke);
            self.surface.draw_path(&path);
        }
    }

    fn rect(&mut self, r: &epaint::RectShape) {
        if let Some(brush) = r.brush.as_ref().filter(|b| b.uv != Rect::ZERO) {
            self.image(r.rect.min, r.rect.max, brush.uv.min, brush.uv.max, brush.fill_texture_id);
            return;
        }
        let (x0, y0) = self.pt(r.rect.min);
        let (x1, y1) = self.pt(r.rect.max);
        let c = r.corner_radius;
        let mut pb = k::geom::PathBuilder::new();
        rounded_rect(&mut pb, x0, y0, x1, y1, [c.nw, c.ne, c.se, c.sw].map(|v| v as f32 * SCALE));
        let stroke = (r.stroke.width > 0.0 && r.stroke.color != Color32::TRANSPARENT)
            .then(|| stroke_of(r.stroke.color, r.stroke.width));
        let fill = (r.fill != Color32::TRANSPARENT && r.blur_width <= 0.0).then(|| fill_of(r.fill));
        if r.blur_width > 0.0 {
            *self.skipped.entry("blurred shadows".to_string()).or_default() += 1;
        }
        self.draw_path(pb, fill, stroke);
    }

    fn text(&mut self, t: &epaint::TextShape) {
        let job = &t.galley.job;
        // the chars of the job, without the newlines that the rows leave out
        let mut chars = job.text.char_indices().filter(|(_, c)| *c != '\n');
        let mut section = 0usize;
        for placed in &t.galley.rows {
            let base_y = t.pos.y + placed.pos.y;
            if (base_y - self.top) * SCALE > self.page_h || (base_y + placed.row.size.y - self.top) < -1.0 {
                for _ in &placed.row.glyphs {
                    chars.next();
                }
                continue;
            }
            // the backgrounds of the sections first (the pills of the tasks, inline code): under the glyphs
            {
                let mut chars = chars.clone();
                let mut section = section;
                let mut band: Option<(Color32, f32, f32)> = None;
                let (top, bottom) = (base_y, base_y + placed.row.size.y);
                let mut bands = Vec::new();
                for glyph in &placed.row.glyphs {
                    let Some((byte, _)) = chars.next() else { break };
                    while section + 1 < job.sections.len() && byte >= job.sections[section].byte_range.end.0 {
                        section += 1;
                    }
                    let bg = job.sections[section].format.background;
                    let x = t.pos.x + placed.pos.x + glyph.pos.x;
                    match band.as_mut() {
                        Some((c, _, x1)) if *c == bg => *x1 = x + glyph.advance_width,
                        _ => {
                            bands.extend(band.take());
                            band = Some((bg, x, x + glyph.advance_width));
                        }
                    }
                }
                bands.extend(band);
                for (color, x0, x1) in bands {
                    if color == Color32::TRANSPARENT || x1 <= x0 {
                        continue;
                    }
                    let (px0, py0) = self.pt(Pos2::new(x0, top));
                    let (px1, py1) = self.pt(Pos2::new(x1, bottom));
                    let mut pb = k::geom::PathBuilder::new();
                    rounded_rect(&mut pb, px0, py0, px1, py1, [2.0 * SCALE; 4]);
                    self.draw_path(pb, Some(fill_of(color)), None);
                }
            }
            // a run: consecutive glyphs of one font, one section
            let mut run: Option<Run> = None;
            for glyph in &placed.row.glyphs {
                let Some((byte, ch)) = chars.next() else { break };
                while section + 1 < job.sections.len() && byte >= job.sections[section].byte_range.end.0 {
                    section += 1;
                }
                // the "copy" button of the code blocks
                if ch == '\u{1F5D0}' {
                    continue;
                }
                let format = &job.sections[section].format;
                let mut color = t.override_text_color.unwrap_or(format.color);
                if color == Color32::PLACEHOLDER {
                    color = t.fallback_color;
                }
                let size = format.font_id.size;
                let Some((name, font, id)) = self.fonts.resolve(&format.font_id.family, ch) else {
                    *self
                        .skipped
                        .entry(format!("glyph without a font: {ch:?} U+{:04X}", ch as u32))
                        .or_default() += 1;
                    continue;
                };
                if ch.is_whitespace() && run.is_none() {
                    continue;
                }
                let x = t.pos.x + placed.pos.x + glyph.pos.x;
                let y = base_y + glyph.pos.y;
                let same = run.as_ref().is_some_and(|r| r.name == name && r.section == section && r.size == size);
                if !same {
                    if let Some(r) = run.take() {
                        self.flush(r);
                    }
                    run = Some(Run {
                        name,
                        font,
                        section,
                        size,
                        color,
                        x,
                        y,
                        text: String::new(),
                        glyphs: Vec::new(),
                        underline: format.underline,
                        strike: format.strikethrough,
                        end_x: x,
                        last_x: x,
                    });
                }
                let r = run.as_mut().unwrap();
                // egui places the glyphs itself (kerning included): the advance of the one before is the
                // distance to this one, so the PDF puts every glyph where egui did
                if let Some(previous) = r.glyphs.last_mut() {
                    previous.x_advance = (x - r.last_x) / size;
                }
                r.last_x = x;
                let start = r.text.len();
                r.text.push(ch);
                r.glyphs.push(k::text::KrillaGlyph::new(
                    id,
                    glyph.advance_width / size,
                    0.0,
                    0.0,
                    0.0,
                    start..r.text.len(),
                    None,
                ));
                r.end_x = x + glyph.advance_width;
            }
            if let Some(r) = run.take() {
                self.flush(r);
            }
        }
    }

    fn flush(&mut self, r: Run) {
        let (x, y) = self.pt(Pos2::new(r.x, r.y));
        self.surface.set_fill(Some(fill_of(r.color)));
        self.surface.set_stroke(None);
        // shaped again, like egui did; the glyphs placed one by one are the fallback
        let glyphs = self.fonts.shape(&r.name, &r.text).unwrap_or(r.glyphs);
        self.surface.draw_glyphs(k::geom::Point::from_xy(x, y), &glyphs, r.font, &r.text, r.size * SCALE, false);
        for (line, dy) in [(r.underline, 2.0), (r.strike, -r.size * 0.3)] {
            if line.width > 0.0 {
                let (x0, y0) = self.pt(Pos2::new(r.x, r.y + dy));
                let (x1, y1) = self.pt(Pos2::new(r.end_x, r.y + dy));
                let mut pb = k::geom::PathBuilder::new();
                pb.move_to(x0, y0);
                pb.line_to(x1, y1);
                self.draw_path(pb, None, Some(stroke_of(line.color, line.width)));
            }
        }
    }

    /// An image drawn as a mesh: a quad with the part of its texture it shows.
    fn mesh(&mut self, mesh: &epaint::Mesh) {
        if mesh.vertices.is_empty() || mesh.texture_id == egui::TextureId::Managed(0) {
            return;
        }
        let (mut min, mut max) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
        let (mut uv_min, mut uv_max) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
        for v in &mesh.vertices {
            min = min.min(v.pos);
            max = max.max(v.pos);
            uv_min = uv_min.min(v.uv);
            uv_max = uv_max.max(v.uv);
        }
        self.image(min, max, uv_min, uv_max, mesh.texture_id);
    }

    /// A part of a texture (uv in 0..1) drawn in a rectangle of egui points.
    fn image(&mut self, min: Pos2, max: Pos2, uv_min: Pos2, uv_max: Pos2, texture: egui::TextureId) {
        let Some(image) = self.textures.get(&texture) else {
            *self.skipped.entry(format!("image without a texture: {texture:?}")).or_default() += 1;
            return;
        };
        let [iw, ih] = image.resolution();
        let x0 = (uv_min.x * iw as f32).round().clamp(0.0, iw as f32) as usize;
        let x1 = (uv_max.x * iw as f32).round().clamp(0.0, iw as f32) as usize;
        let y0 = (uv_min.y * ih as f32).round().clamp(0.0, ih as f32) as usize;
        let y1 = (uv_max.y * ih as f32).round().clamp(0.0, ih as f32) as usize;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 {
            for x in x0..x1 {
                rgba.extend_from_slice(&image.pixels()[y * iw + x].to_srgba_unmultiplied());
            }
        }
        let mut png = Vec::new();
        let encoded = image::RgbaImage::from_raw((x1 - x0) as u32, (y1 - y0) as u32, rgba)
            .map(|img| img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png));
        if !matches!(encoded, Some(Ok(()))) {
            return;
        }
        let Ok(pdf_image) = k::image::Image::from_png(Arc::new(png).into(), true) else { return };
        let (px0, py0) = self.pt(min);
        let (px1, py1) = self.pt(max);
        let Some(size) = k::geom::Size::from_wh(px1 - px0, py1 - py0) else { return };
        self.surface.push_transform(&k::geom::Transform::from_translate(px0, py0));
        self.surface.draw_image(pdf_image, size);
        self.surface.pop();
    }
}

struct Run {
    name: String,
    font: k::text::Font,
    section: usize,
    size: f32,
    color: Color32,
    x: f32,
    y: f32,
    text: String,
    glyphs: Vec<k::text::KrillaGlyph>,
    underline: epaint::Stroke,
    strike: epaint::Stroke,
    end_x: f32,
    last_x: f32,
}

fn ellipse(pb: &mut k::geom::PathBuilder, cx: f32, cy: f32, rx: f32, ry: f32) {
    const K: f32 = 0.552_284_8;
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + K * ry, cx + K * rx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - K * rx, cy + ry, cx - rx, cy + K * ry, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - K * ry, cx - K * rx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + K * rx, cy - ry, cx + rx, cy - K * ry, cx + rx, cy);
    pb.close();
}

/// radii: top left, top right, bottom right, bottom left
fn rounded_rect(pb: &mut k::geom::PathBuilder, x0: f32, y0: f32, x1: f32, y1: f32, radii: [f32; 4]) {
    const K: f32 = 0.552_284_8;
    let limit = ((x1 - x0).min(y1 - y0) / 2.0).max(0.0);
    let [tl, tr, br, bl] = radii.map(|r| r.min(limit));
    pb.move_to(x0 + tl, y0);
    pb.line_to(x1 - tr, y0);
    pb.cubic_to(x1 - tr + K * tr, y0, x1, y0 + tr - K * tr, x1, y0 + tr);
    pb.line_to(x1, y1 - br);
    pb.cubic_to(x1, y1 - br + K * br, x1 - br + K * br, y1, x1 - br, y1);
    pb.line_to(x0 + bl, y1);
    pb.cubic_to(x0 + bl - K * bl, y1, x0, y1 - bl + K * bl, x0, y1 - bl);
    pb.line_to(x0, y0 + tl);
    pb.cubic_to(x0, y0 + tl - K * tl, x0 + tl - K * tl, y0, x0 + tl, y0);
    pb.close();
}


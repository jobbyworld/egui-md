//! Chargeur SVG qui rend aussi le texte (`<text>`), y compris en WASM où il n'y a pas de polices
//! système : on charge la police embarquée d'egui. Installé en tête de la liste des chargeurs
//! pour passer avant celui d'`egui_extras` (qui, sans polices, dessine les formes mais pas le texte).

use egui::load::{BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use egui::mutex::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

type Bucket = HashMap<SizeHint, Result<Arc<egui::ColorImage>, String>>;

struct TextSvgLoader {
    options: resvg::usvg::Options<'static>,
    cache: Mutex<HashMap<String, Bucket>>,
}

impl TextSvgLoader {
    fn new(system_fonts: bool) -> Self {
        let mut options = resvg::usvg::Options::default();
        let db = options.fontdb_mut();
        #[cfg(not(target_arch = "wasm32"))]
        if system_fonts {
            db.load_system_fonts();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = system_fonts;
        let fonts = egui::FontDefinitions::default();
        // polices embarquées d'egui : proportionnelle puis monospace
        for name in ["Ubuntu-Light", "Hack"] {
            if let Some(d) = fonts.font_data.get(name) {
                db.load_font_data((*d.font).as_ref().to_vec());
            }
        }
        let fam = db
            .faces()
            .find(|f| f.post_script_name.starts_with("Ubuntu"))
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()));
        if let Some(fam) = fam {
            db.set_sans_serif_family(fam.clone());
            db.set_serif_family(fam.clone());
            db.set_cursive_family(fam.clone());
            db.set_fantasy_family(fam.clone());
            options.font_family = fam;
        }
        Self {
            options,
            cache: Mutex::new(HashMap::new()),
        }
    }
}

impl ImageLoader for TextSvgLoader {
    fn id(&self) -> &str {
        egui::generate_loader_id!(TextSvgLoader)
    }

    fn load(&self, ctx: &egui::Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        if !egui::load::has_extension(uri, "svg") {
            return Err(LoadError::NotSupported);
        }
        if let Some(r) = self.cache.lock().get(uri).and_then(|b| b.get(&size_hint)) {
            return match r.clone() {
                Ok(image) => Ok(ImagePoll::Ready { image }),
                Err(e) => Err(LoadError::Loading(e)),
            };
        }
        match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, .. }) => {
                let r =
                    egui_extras::image::load_svg_bytes_with_size(&bytes, size_hint, &self.options)
                        .map(Arc::new);
                self.cache
                    .lock()
                    .entry(uri.to_owned())
                    .or_default()
                    .insert(size_hint, r.clone());
                match r {
                    Ok(image) => Ok(ImagePoll::Ready { image }),
                    Err(e) => Err(LoadError::Loading(e)),
                }
            }
            Ok(BytesPoll::Pending { size }) => Ok(ImagePoll::Pending { size }),
            Err(e) => Err(e),
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .values()
            .flat_map(|b| b.values())
            .map(|r| match r {
                Ok(i) => i.size()[0] * i.size()[1] * 4,
                Err(e) => e.len(),
            })
            .sum()
    }
}

/// Installe (une fois par contexte) le chargeur SVG avec texte, avant ceux d'`egui_extras`.
pub fn install(ctx: &egui::Context) {
    let id = egui::Id::new("egui_md_svg_text_loader");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, true));
    ctx.loaders()
        .image
        .lock()
        .insert(0, Arc::new(TextSvgLoader::new(true)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans polices système (comme en WASM), le texte doit tout de même être dessiné.
    #[test]
    fn text_renders_with_embedded_font_only() {
        let l = TextSvgLoader::new(false);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><text x="5" y="40" font-size="32" font-family="trebuchet ms, verdana" fill="black">Hello</text></svg>"#;
        let img =
            egui_extras::image::load_svg_bytes_with_size(svg, SizeHint::default(), &l.options)
                .unwrap();
        assert!(
            img.pixels().iter().any(|p| p.a() > 0),
            "aucun texte dessiné"
        );
    }
}

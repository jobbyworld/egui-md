//! Coller ou déposer une image ou des fichiers : les fonctions d'`egui_md::attach` (enregistrer l'image dans
//! `images/` à côté du document, y copier une image venue d'ailleurs, écrire le lien), et le téléchargement d'une
//! image glissée depuis un navigateur.

use std::path::{Path, PathBuf};

pub use egui_md::attach::*;

/// Ce qu'a donné une adresse web déposée.
pub enum Fetched {
    /// une image, enregistrée dans `images/`
    Image(PathBuf),
    /// pas une image (une page…) : on en fait un lien
    Link(String),
}

/// Télécharge une adresse web : une image est enregistrée dans `<doc>/images/`, le reste devient un lien.
pub fn fetch(url: &str, doc_dir: &Path) -> Result<Fetched, String> {
    let mut resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let mime = resp.body().mime_type().map(str::to_string);
    let (stem, url_ext) = egui_md::attach::name_from_url(url);
    let ext = match mime.as_deref().and_then(image_ext) {
        Some(e) => e.to_string(),
        None if mime.is_none() => match url_ext {
            Some(e) => e,
            None => return Ok(Fetched::Link(url.to_string())),
        },
        None => return Ok(Fetched::Link(url.to_string())),
    };
    let bytes = resp.body_mut().with_config().limit(50 << 20).read_to_vec().map_err(|e| e.to_string())?;
    save_bytes(doc_dir, &stem, &ext, &bytes).map(Fetched::Image)
}

/// Un téléchargement en cours, dans un fil à part.
pub struct Download(pub std::sync::mpsc::Receiver<Result<Fetched, String>>);

pub fn download(url: String, doc_dir: PathBuf, ctx: eframe::egui::Context) -> Download {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(fetch(&url, &doc_dir));
        ctx.request_repaint();
    });
    Download(rx)
}


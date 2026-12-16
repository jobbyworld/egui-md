//! Coller une image ou des fichiers. L'image du presse-papiers (capture d'écran, image copiée d'un navigateur)
//! est enregistrée en PNG dans le dossier `images/` du document ; les fichiers copiés depuis le gestionnaire de
//! fichiers deviennent des liens (`![…](…)` pour une image, `[…](…)` sinon), relatifs au dossier du document.

use std::path::{Path, PathBuf};

/// Le dossier, à côté du document, où vont les images collées.
pub const IMAGES_DIR: &str = "images";

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

/// Une adresse web seule (`https://…`, sur une ligne).
pub fn lone_url(text: &str) -> Option<&str> {
    let t = text.trim();
    ((t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace)).then_some(t)
}

/// Le chemin écrit dans un lien : relatif au dossier du document quand le fichier est dessous, espaces en `%20`.
pub fn link_path(p: &Path, dir: Option<&Path>) -> String {
    let shown = dir.and_then(|d| p.strip_prefix(d).ok()).map_or_else(|| p.display().to_string(), |r| r.display().to_string());
    shown.replace('\\', "/").replace(' ', "%20")
}

/// Le Markdown d'un fichier : `![nom](chemin)` pour une image, `[nom.ext](chemin)` sinon.
pub fn markdown_for(p: &Path, dir: Option<&Path>) -> String {
    let link = link_path(p, dir);
    if is_image(p) {
        let alt = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        format!("![{alt}]({link})")
    } else {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("fichier");
        format!("[{name}]({link})")
    }
}

/// Les fichiers d'un texte collé qui n'est fait que d'URI `file://` (une par ligne), sinon rien.
pub fn files_in_text(text: &str) -> Option<Vec<PathBuf>> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    if lines.is_empty() {
        return None;
    }
    lines.iter().map(|l| l.strip_prefix("file://").map(|p| PathBuf::from(crate::vault::percent_decode(p)))).collect::<Option<Vec<_>>>().filter(|f| f.iter().all(|p| p.exists()))
}

/// Un chemin libre dans `dir` : `nom.ext`, sinon `nom-2.ext`, `nom-3.ext`…
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    p
}

/// `AAAA-MM-JJ-HHMMSS` (UTC), pour nommer une image collée.
fn stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let day = egui_md::md_core::live::tasks::format_date(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{day}-{:02}{:02}{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// Enregistre une image RGBA (non prémultipliée) dans `<doc>/images/collage-<date>.png`.
pub fn save_image(width: usize, height: usize, rgba: Vec<u8>, doc_dir: &Path) -> Result<PathBuf, String> {
    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba).ok_or("image du presse-papiers invalide")?;
    let dir = doc_dir.join(IMAGES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = free_path(&dir, &format!("collage-{}", stamp()), "png");
    img.save_with_format(&p, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(p)
}

/// `image/png` → `png`, `image/jpeg` → `jpg`… (types d'image qu'on sait afficher)
pub fn image_ext(mime: &str) -> Option<&'static str> {
    Some(match mime.split(';').next()?.trim() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => return None,
    })
}

/// Enregistre des octets d'image dans `<doc>/images/<nom>.<ext>` (nom libre).
pub fn save_bytes(doc_dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = doc_dir.join(IMAGES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = if stem.is_empty() { format!("depot-{}", stamp()) } else { stem.to_string() };
    let p = free_path(&dir, &stem, ext);
    std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Ce qu'a donné une adresse web déposée.
pub enum Fetched {
    /// une image, enregistrée dans `images/`
    Image(PathBuf),
    /// pas une image (une page…) : on en fait un lien
    Link(String),
}

/// Le nom d'un fichier d'après la fin d'une adresse (`…/photo%20de%20nuit.jpg?w=800` → `photo-de-nuit`, `jpg`).
fn name_from_url(url: &str) -> (String, Option<String>) {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = crate::vault::percent_decode(path.rsplit('/').next().unwrap_or(""));
    let (stem, ext) = match last.rsplit_once('.') {
        Some((s, e)) if is_image(Path::new(&last)) => (s.to_string(), Some(e.to_ascii_lowercase())),
        _ => (last.clone(), None),
    };
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let stem = stem.trim_matches('-').chars().take(60).collect();
    (stem, ext)
}

/// Télécharge une adresse web : une image est enregistrée dans `<doc>/images/`, le reste devient un lien.
pub fn fetch(url: &str, doc_dir: &Path) -> Result<Fetched, String> {
    let mut resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let mime = resp.body().mime_type().map(str::to_string);
    let (stem, url_ext) = name_from_url(url);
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

/// Copie une image hors du dossier du document dans son dossier `images/` (le document reste autonome).
/// Une image déjà sous le dossier est gardée telle quelle.
pub fn bring_image(p: &Path, doc_dir: &Path) -> Result<PathBuf, String> {
    if p.starts_with(doc_dir) {
        return Ok(p.to_path_buf());
    }
    let dir = doc_dir.join(IMAGES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let to = free_path(&dir, stem, ext);
    std::fs::copy(p, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let dir = Path::new("/notes");
        assert_eq!(markdown_for(Path::new("/notes/images/a b.png"), Some(dir)), "![a b](images/a%20b.png)");
        assert_eq!(markdown_for(Path::new("/ailleurs/rapport.pdf"), Some(dir)), "[rapport.pdf](/ailleurs/rapport.pdf)");
        assert_eq!(markdown_for(Path::new("/notes/x.PDF"), None), "[x.PDF](/notes/x.PDF)");
    }

    #[test]
    fn uri_list() {
        assert_eq!(files_in_text("du texte"), None);
        assert_eq!(files_in_text("file:///nexiste/pas.png"), None);
        let here = std::env::current_dir().unwrap().join("Cargo.toml");
        let uri = format!("file://{}", here.display().to_string().replace(' ', "%20"));
        assert_eq!(files_in_text(&format!("{uri}\r\n")), Some(vec![here]));
    }

    #[test]
    fn url_names() {
        assert_eq!(name_from_url("https://x.org/a/photo%20de%20nuit.JPG?w=8"), ("photo-de-nuit".into(), Some("jpg".into())));
        assert_eq!(name_from_url("https://x.org/img/view?id=3"), ("view".into(), None));
    }

    #[test]
    fn stamp_format() {
        let s = stamp();
        assert_eq!(s.len(), "2026-12-16-143005".len(), "{s}");
    }
}

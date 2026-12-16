//! Les images et fichiers collés ou déposés dans un document ([`crate::Output::pasted_image`],
//! [`crate::Output::pasted_files`], [`crate::Output::dropped_files`]) : l'hôte choisit le dossier du document,
//! ces fonctions enregistrent l'image (PNG) dans son dossier `images/`, y copient une image venue d'ailleurs et
//! écrivent le lien Markdown (`![…](…)` pour une image, `[…](…)` sinon), relatif au dossier du document.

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
    lines.iter().map(|l| l.strip_prefix("file://").map(|p| PathBuf::from(percent_decode(p)))).collect::<Option<Vec<_>>>().filter(|f| f.iter().all(|p| p.exists()))
}

/// `%20` → espace… (les chemins des URI `file://`).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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
    let day = md_core::live::tasks::format_date(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{day}-{:02}{:02}{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// Enregistre une image RGBA (non prémultipliée) en PNG dans `<doc>/images/collage-<date>.png`.
pub fn save_rgba(width: usize, height: usize, rgba: &[u8], doc_dir: &Path) -> Result<PathBuf, String> {
    if rgba.len() != width * height * 4 {
        return Err("image du presse-papiers invalide".into());
    }
    let dir = doc_dir.join(IMAGES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = free_path(&dir, &format!("collage-{}", stamp()), "png");
    let file = std::io::BufWriter::new(std::fs::File::create(&p).map_err(|e| e.to_string())?);
    let mut enc = png::Encoder::new(file, width as u32, height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(p)
}

/// Enregistre une image collée ([`crate::Output::pasted_image`]) en PNG dans `<doc>/images/collage-<date>.png`.
pub fn save_image(img: &egui::ColorImage, doc_dir: &Path) -> Result<PathBuf, String> {
    let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    save_rgba(img.resolution()[0], img.resolution()[1], &rgba, doc_dir)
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

/// Le nom d'un fichier d'après la fin d'une adresse (`…/photo%20de%20nuit.jpg?w=800` → `photo-de-nuit`, `jpg`).
pub fn name_from_url(url: &str) -> (String, Option<String>) {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = percent_decode(path.rsplit('/').next().unwrap_or(""));
    let (stem, ext) = match last.rsplit_once('.') {
        Some((s, e)) if is_image(Path::new(&last)) => (s.to_string(), Some(e.to_ascii_lowercase())),
        _ => (last.clone(), None),
    };
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let stem = stem.trim_matches('-').chars().take(60).collect();
    (stem, ext)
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
    fn png_round_trip() {
        let dir = std::env::temp_dir().join(format!("egui-md-attach-{}", std::process::id()));
        let img = egui::ColorImage::new([2, 1], vec![egui::Color32::RED, egui::Color32::from_rgba_unmultiplied(0, 0, 255, 128)]);
        let p = save_image(&img, &dir).unwrap();
        assert!(p.starts_with(dir.join(IMAGES_DIR)) && p.extension().is_some_and(|e| e == "png"));
        let info = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&p).unwrap())).read_info().unwrap().info().clone();
        assert_eq!((info.width, info.height), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stamp_format() {
        let s = stamp();
        assert_eq!(s.len(), "2026-12-16-143005".len(), "{s}");
    }
}

//! Polices du texte prises dans le système (fontconfig, `fc-match`) : normal, italique, demi-gras et gras d'une
//! famille, pour `egui_md::fonts::set`. Une police variable donne toutes ses graisses d'un seul fichier.

use std::collections::HashMap;
use std::process::Command;

use eframe::egui;
use egui_md::fonts::{Face, Faces};

/// Familles proposées, dans l'ordre du menu, si elles sont installées avec un vrai gras et un vrai italique.
/// Adwaita Sans (GNOME) est dérivée d'Inter.
/// (« Inter » lui-même n'y est pas : le menu propose déjà l'Inter intégrée.)
const CANDIDATES: [&str; 9] = [
    "Adwaita Sans",
    "Inter Variable",
    "Noto Sans",
    "Roboto",
    "Open Sans",
    "Source Sans 3",
    "IBM Plex Sans",
    "Liberation Sans",
    "DejaVu Sans",
];

/// Ce que fontconfig choisit pour une famille et un style.
struct Match {
    family: String,
    style: String,
    file: String,
    index: u32,
}

fn fc_match(family: &str, style: &str) -> Option<Match> {
    let out = Command::new("fc-match").arg("-f").arg("%{family[0]}|%{style[0]}|%{file}|%{index}").arg(format!("{family}:{style}")).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.splitn(4, '|');
    let (family, style, file, index) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    Some(Match { family: family.into(), style: style.into(), file: file.into(), index: index.trim().parse().ok()? })
}

/// Les familles de [`CANDIDATES`] installées, avec leurs quatre styles (fontconfig remplace une famille absente par
/// une autre : on vérifie le nom ; un italique qui n'en est pas un écarte la famille).
pub fn available() -> Vec<String> {
    CANDIDATES
        .iter()
        .filter(|f| {
            let regular = fc_match(f, "regular").is_some_and(|m| m.family == **f);
            let italic = fc_match(f, "italic").is_some_and(|m| m.family == **f && m.style.to_lowercase().contains("italic"));
            regular && italic
        })
        .map(|f| f.to_string())
        .collect()
}

/// Les polices d'une famille du système.
pub fn load(family: &str) -> Result<Faces, String> {
    let mut files: HashMap<String, std::sync::Arc<Vec<u8>>> = HashMap::new();
    let mut face = |style: &str, weight: f32| -> Result<Face, String> {
        let m = fc_match(family, style).filter(|m| m.family == family).ok_or_else(|| format!("{family} {style} : introuvable"))?;
        let bytes = match files.get(&m.file) {
            Some(b) => b.clone(),
            None => {
                let b = std::sync::Arc::new(std::fs::read(&m.file).map_err(|e| format!("{} : {e}", m.file))?);
                files.insert(m.file.clone(), b.clone());
                b
            }
        };
        let mut data = egui::FontData::from_owned((*bytes).clone());
        // les 16 bits du haut désignent une instance nommée d'une police variable ; la graisse est fixée à part
        data.index = m.index & 0xffff;
        Ok(Face::new(data, weight))
    };
    Ok(Faces {
        label: family.into(),
        regular: face("regular", 400.0)?,
        italic: face("italic", 400.0)?,
        semibold: face("semibold", 600.0)?,
        bold: face("bold", 700.0)?,
    })
}

/// La police d'émojis en couleur du système (Noto Color Emoji…), si fontconfig en connaît une.
pub fn color_emoji() -> Option<egui::FontData> {
    let out = Command::new("fc-match").arg("-f").arg("%{color}|%{file}|%{index}").arg("emoji:color=true").output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.splitn(3, '|');
    let (color, file, index) = (parts.next()?, parts.next()?, parts.next()?);
    if color != "True" {
        return None;
    }
    let mut data = egui::FontData::from_owned(std::fs::read(file).ok()?);
    data.index = index.trim().parse::<u32>().ok()? & 0xffff;
    Some(data)
}

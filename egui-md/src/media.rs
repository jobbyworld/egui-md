//! Blocs « média » : image, diagramme mermaid, inclusion `![[note]]`.
//!
//! Les images et le SVG des diagrammes sont affichés par `egui::Image`. L'application hôte doit donc
//! avoir installé les loaders : `egui_extras::install_image_loaders(ctx)` (features `all_loaders`
//! et `svg_text` pour le texte des diagrammes).

use egui::{Color32, RichText, Ui};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Résultat d'un rendu mermaid (mis en cache par contenu).
pub enum Rendered {
    #[cfg_attr(not(feature = "mermaid"), allow(dead_code))]
    Ok(Arc<[u8]>),
    Err(String),
}

pub(crate) fn hash_of<T: Hash>(t: T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

// ---------------------------------------------------------------- Image


/// Un chemin écrit toujours avec des `/`, quel que soit le système (`C:\docs\a.png` donne `C:/docs/a.png`) : les
/// chemins qui sortent d'egui-md (URI des images, cible des inclusions) sont les mêmes partout.
pub fn slash(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// `file://` + chemin normalisé (`file:///docs/a.png`, `file:///C:/docs/a.png`).
pub fn file_uri(p: &std::path::Path) -> String {
    let s = slash(p);
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// URI affichable par les loaders d'egui.
pub fn image_uri(src: &str, base: Option<&std::path::Path>) -> String {
    if src.starts_with("http://")
        || src.starts_with("https://")
        || src.starts_with("file://")
        || src.starts_with("bytes://")
    {
        return src.to_string();
    }
    let p = std::path::Path::new(src);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.map_or_else(|| p.to_path_buf(), |b| b.join(p))
    };
    file_uri(&abs)
}

/// Affiche l'image, ou la raison précise de l'échec du chargement/décodage.
pub(crate) fn add_image(ui: &mut Ui, img: egui::Image<'_>, w: f32, tint: Color32, scroll: bool) {
    let size = egui::vec2(w, 560.0);
    // défilement : taille naturelle (échelle 1) ; sinon mise à l'échelle dans la largeur
    let img = if scroll {
        img.fit_to_original_size(1.0)
    } else {
        img
    };
    match img.load_for_size(ui.ctx(), size) {
        Err(e) => {
            ui.label(
                RichText::new(format!("⚠ décodage impossible : {e}"))
                    .small()
                    .color(Color32::from_rgb(230, 90, 90)),
            );
        }
        Ok(egui::load::TexturePoll::Ready { texture }) => {
            // on affiche la texture déjà chargée : évite un 2e chargement (avec un autre `SizeHint`) qui échouait
            if scroll {
                egui::ScrollArea::horizontal()
                    .id_salt(("mdimgscroll", format!("{:?}", texture.id)))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Image::from_texture(texture)
                                .corner_radius(4.0)
                                .tint(tint),
                        );
                    });
            } else {
                ui.add(
                    egui::Image::from_texture(texture)
                        .max_width(w)
                        .max_height(560.0)
                        .maintain_aspect_ratio(true)
                        .corner_radius(4.0)
                        .tint(tint),
                );
            }
        }
        Ok(egui::load::TexturePoll::Pending { .. }) => {
            ui.spinner();
            ui.ctx().request_repaint();
        }
    }
}


// ---------------------------------------------------------------- Mermaid

#[cfg(not(feature = "mermaid"))]
pub(crate) fn render_mermaid(_src: &str, _theme: &str) -> Rendered {
    Rendered::Err("rendu Mermaid désactivé (feature `mermaid`)".into())
}

#[cfg(feature = "mermaid")]
pub(crate) fn render_mermaid(src: &str, theme: &str) -> Rendered {
    let theme = mermaid_svg::Theme::by_name(theme).unwrap_or_default();
    // un diagramme mal formé ne doit jamais faire tomber l'éditeur
    let src = src.to_string();
    match std::panic::catch_unwind(move || mermaid_svg::render_with(&src, &theme)) {
        Ok(Ok(svg)) => Rendered::Ok(Arc::from(svg.into_bytes())),
        Ok(Err(e)) => Rendered::Err(e.to_string()),
        Err(_) => Rendered::Err("le moteur de rendu a échoué sur ce diagramme".into()),
    }
}

/// Canal des rendus mermaid calculés en tâche de fond.
pub struct MermaidChan {
    pub tx: std::sync::mpsc::Sender<(u64, Rendered)>,
    pub rx: std::sync::mpsc::Receiver<(u64, Rendered)>,
}

impl Default for MermaidChan {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self { tx, rx }
    }
}


// ---------------------------------------------------------------- Variables


// ---------------------------------------------------------------- Include

/// `![[cible#section|alias]]` → (cible, section/bloc)
/// Largeur et hauteur demandées par `![[a.png|200]]` ou `![[a.png|200x100]]`
pub(crate) fn embed_size(source: &str) -> (Option<f32>, Option<f32>) {
    let Some(t) = source.trim().strip_prefix("![[").and_then(|t| t.strip_suffix("]]")) else { return (None, None) };
    let Some((_, spec)) = t.split_once('|') else { return (None, None) };
    let spec = spec.trim();
    match spec.split_once('x') {
        Some((w, h)) => (w.trim().parse().ok(), h.trim().parse().ok()),
        None => (spec.parse().ok(), None),
    }
}

/// La hauteur d'un lien `![[x.vues|400]]` (`|auto`, `|800x400`).
pub fn embed_height(source: &str) -> crate::EmbedHeight {
    let spec = source.trim().strip_prefix("![[").and_then(|t| t.strip_suffix("]]")).and_then(|t| t.split_once('|')).map(|(_, s)| s.trim());
    if spec.is_some_and(|s| s.eq_ignore_ascii_case("auto")) {
        return crate::EmbedHeight::Auto;
    }
    match embed_size(source) {
        (_, Some(h)) | (Some(h), None) => crate::EmbedHeight::Points(h),
        _ => crate::EmbedHeight::Default,
    }
}


/// Extrait d'un texte Markdown une section (`#titre`) ou un bloc (`^id`).
pub fn extract(text: &str, what: &str) -> Option<String> {
    if let Some(id) = what.strip_prefix('^') {
        let lines: Vec<&str> = text.lines().collect();
        let i = lines
            .iter()
            .position(|l| l.trim_end().ends_with(&format!("^{id}")))?;
        let mut a = i;
        while a > 0 && !lines[a - 1].trim().is_empty() {
            a -= 1;
        }
        let mut out: Vec<String> = lines[a..=i].iter().map(|l| l.to_string()).collect();
        let last = out.last_mut()?;
        *last = last
            .trim_end()
            .trim_end_matches(&format!("^{id}"))
            .trim_end()
            .to_string();
        return Some(out.join("\n") + "\n");
    }
    let (mut start, mut level, mut fence) = (None::<usize>, 0usize, false);
    let mut out = String::new();
    for l in text.split_inclusive('\n') {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
        }
        let h = if fence {
            0
        } else {
            t.chars().take_while(|c| *c == '#').count()
        };
        let is_head = (1..=6).contains(&h) && t[h..].starts_with(' ');
        if let Some(_s) = start {
            if is_head && h <= level {
                break;
            }
            out.push_str(l);
        } else if is_head && t[h..].trim().eq_ignore_ascii_case(what.trim()) {
            start = Some(0);
            level = h;
            out.push_str(l);
        }
    }
    start.map(|_| out)
}

/// Décale de `shift` niveaux les titres ATX de `text` (6 au plus), hors des blocs de code.
pub fn shift_headings(text: &str, shift: usize) -> String {
    if shift == 0 {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut fence = None::<char>;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start_matches(' ');
        let indent = line.len() - t.len();
        if let Some(c) = t.chars().next().filter(|c| matches!(c, '`' | '~')) {
            if t.starts_with(&c.to_string().repeat(3)) && indent < 4 {
                fence = match fence {
                    Some(f) if f == c => None,
                    None => Some(c),
                    f => f,
                };
            }
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        let heading = fence.is_none() && indent < 4 && (1..=6).contains(&hashes) && t[hashes..].chars().next().is_none_or(|c| c.is_whitespace());
        if heading {
            out.push_str(&line[..indent]);
            out.push_str(&"#".repeat((hashes + shift).min(6)));
            out.push_str(&t[hashes..]);
        } else {
            out.push_str(line);
        }
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_included_note_has_no_front_matter() {
        let (front, body) = md_core::frontmatter::split("---\ntitle: x\n---\n# T\ntexte\n");
        assert_eq!(front, "---\ntitle: x\n---\n");
        assert_eq!(body, "# T\ntexte\n");
    }

    #[test]
    fn embed_size_reads_width_and_height() {
        assert_eq!(embed_size("![[a.png]]"), (None, None));
        assert_eq!(embed_size("![[a.png|200]]"), (Some(200.0), None));
        assert_eq!(embed_size("![[a.png|200x100]]"), (Some(200.0), Some(100.0)));
        assert_eq!(embed_size("![[a.pdf#page=2|x300]]"), (None, Some(300.0)));
    }

    #[test]
    fn embed_height_reads_points_and_auto() {
        use crate::EmbedHeight::*;
        assert_eq!(embed_height("![[a.vues]]"), Default);
        assert_eq!(embed_height("![[a.vues|400]]"), Points(400.0));
        assert_eq!(embed_height("![[a.vues#Kanban|800x300]]"), Points(300.0));
        assert_eq!(embed_height("![[a.vues|Auto]]"), Auto);
        assert_eq!(embed_height("![[a.vues|une légende]]"), Default);
    }


    #[test]
    fn uris() {
        assert_eq!(image_uri("https://x/y.png", None), "https://x/y.png");
        assert_eq!(
            image_uri("a.png", Some(std::path::Path::new("/docs"))),
            "file:///docs/a.png"
        );
        assert_eq!(
            image_uri("/abs/a.png", Some(std::path::Path::new("/docs"))),
            "file:///abs/a.png"
        );
    }

    #[test]
    fn extract_sections_and_blocks() {
        let t = "# A\nx\n## B\ny\n```\n# pas un titre\n```\n## C\nz\n# D\nw\n";
        assert_eq!(
            extract(t, "B").unwrap(),
            "## B\ny\n```\n# pas un titre\n```\n"
        );
        assert_eq!(
            extract(t, "A").unwrap(),
            "# A\nx\n## B\ny\n```\n# pas un titre\n```\n## C\nz\n"
        );
        assert!(extract(t, "Z").is_none());
        let b = "para un\n\npara deux ^abc\n\nfin\n";
        assert_eq!(extract(b, "^abc").unwrap(), "para deux\n");
    }


    #[cfg(feature = "mermaid")]
    #[test]
    fn mermaid_renders_and_survives_garbage() {
        assert!(matches!(
            render_mermaid("graph TD\n A-->B", "dark"),
            Rendered::Ok(_)
        ));
        // ne doit pas paniquer, quelle que soit l'entrée
        let _ = render_mermaid("%%%% pas un diagramme ((", "default");
        let _ = render_mermaid("", "default");
    }
}

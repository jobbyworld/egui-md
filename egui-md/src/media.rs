//! Blocs « média » : image, diagramme mermaid, inclusion `![[note]]`.
//!
//! Les images et le SVG des diagrammes sont affichés par `egui::Image`. L'application hôte doit donc
//! avoir installé les loaders : `egui_extras::install_image_loaders(ctx)` (features `all_loaders`
//! et `svg_text` pour le texte des diagrammes).

use crate::blocks::Cx;
use crate::code;
use crate::theme::Theme;
use crate::widgets::{self, widget_id};
use crate::{Edit, MarkdownEditor, State};
use egui::{Color32, RichText, Ui};
use md_core::Block;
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

/// `![alt](src "titre")` → (alt, src)
pub fn parse_image(source: &str) -> Option<(String, String)> {
    let t = source.trim();
    let rest = t.strip_prefix("![")?;
    let close = rest.find("](")?;
    let alt = rest[..close].to_string();
    let inner = rest[close + 2..].strip_suffix(')')?;
    let inner = inner.trim();
    let src = if let Some(s) = inner.strip_prefix('<') {
        s.split('>').next()?.to_string()
    } else {
        // retire un titre éventuel ` "titre"`
        match inner.find(" \"") {
            Some(i) => inner[..i].to_string(),
            None => inner.to_string(),
        }
    };
    Some((alt, src))
}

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

pub fn show_image(
    ui: &mut Ui,
    st: &mut State,
    th: &Theme,
    b: &Block,
    path: &[usize],
    ed: &mut Option<Edit>,
) {
    if let Some((alt, src)) = parse_image(&b.source) {
        // variables du contexte dans le chemin : `![](img/{parcours}.png)`
        let (src, _) = substitute(&src, &st.vars);
        let uri = image_uri(&src, st.base_dir.as_deref());
        let w = st.max_image_width.map_or(ui.available_width(), |m| m.min(ui.available_width()));
        // le titre de l'image devient sa source (éditable sur place) au survol
        let title = if alt.is_empty() { format!("🖼 {src}") } else { format!("🖼 {alt} · {src}") };
        widgets::show_title_source(ui, st, th, b, path, ed, "image", &title);
        // on interroge le loader nous-mêmes pour pouvoir dire *pourquoi* une image ne s'affiche pas
        match ui.ctx().try_load_image(&uri, egui::SizeHint::default()) {
            Err(e) => {
                let msg = match e {
                    egui::load::LoadError::NoImageLoaders => "aucun loader d'images installé : l'application hôte doit appeler egui_extras::install_image_loaders(ctx)".to_string(),
                    other => other.to_string(),
                };
                ui.label(
                    RichText::new(format!("⚠ image non chargée ({alt}) : {msg}"))
                        .small()
                        .color(Color32::from_rgb(230, 90, 90)),
                );
                ui.label(RichText::new(&uri).small().monospace().color(th.weak));
            }
            Ok(_) => {
                let img = egui::Image::new(uri)
                    .max_width(w)
                    .max_height(560.0)
                    .corner_radius(4.0)
                    .alt_text(alt);
                add_image(ui, img, w, Color32::WHITE, st.overflow_scroll);
            }
        }
    } else {
        widgets::show_raw(ui, st, th, b, path, ed, "image");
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

pub fn show_mermaid(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &[usize]) {
    let th = cx.th;
    let ctx = ui.ctx().clone();
    let body = code::parse(&b.source).map(|p| p.body).unwrap_or_default();
    let theme_name = cx
        .st
        .mermaid_theme
        .clone()
        .unwrap_or_else(|| if th.dark { "dark" } else { "default" }.to_string());
    let key = hash_of((&body, &theme_name));
    while let Ok((k, r)) = cx.st.mermaid_chan.rx.try_recv() {
        cx.st.mermaid_pending.remove(&k);
        cx.st.mermaid.insert(k, r);
    }
    if !cx.st.mermaid.contains_key(&key) {
        if cx.st.mermaid.len() > 128 {
            cx.st.mermaid.clear();
        }
        // export et wasm (pas de threads) : rendu synchrone ; sinon en tâche de fond
        if cfg!(target_arch = "wasm32") || cx.st.export {
            let r = render_mermaid(&body, &theme_name);
            cx.st.mermaid.insert(key, r);
        } else if cx.st.mermaid_pending.insert(key) {
            let tx = cx.st.mermaid_chan.tx.clone();
            let (c, theme, src) = (ctx.clone(), theme_name.clone(), body.clone());
            std::thread::spawn(move || {
                let _ = tx.send((key, render_mermaid(&src, &theme)));
                c.request_repaint();
            });
        }
    }
    if cx.st.mermaid_pending.contains(&key) {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("rendu du diagramme…").small().color(th.weak));
        });
        // on garde le dernier rendu valide pendant le calcul
        if let Some(Rendered::Ok(bytes)) = cx
            .st
            .mermaid_ok
            .get(&b.id)
            .and_then(|k| cx.st.mermaid.get(k))
        {
            let k = cx.st.mermaid_ok[&b.id];
            let img = egui::Image::from_bytes(
                format!("bytes://mermaid-{k:x}.svg"),
                egui::load::Bytes::Shared(bytes.clone()),
            )
            .max_width(ui.available_width())
            .maintain_aspect_ratio(true);
            add_image(
                ui,
                img,
                ui.available_width(),
                Color32::from_white_alpha(110),
                cx.st.overflow_scroll,
            );
        }
    }
    match cx.st.mermaid.get(&key) {
        Some(Rendered::Ok(bytes)) => {
            cx.st.mermaid_ok.insert(b.id, key);
            let img = egui::Image::from_bytes(
                format!("bytes://mermaid-{key:x}.svg"),
                egui::load::Bytes::Shared(bytes.clone()),
            )
            .max_width(ui.available_width())
            .maintain_aspect_ratio(true);
            add_image(
                ui,
                img,
                ui.available_width(),
                Color32::WHITE,
                cx.st.overflow_scroll,
            );
        }
        Some(Rendered::Err(msg)) => {
            ui.label(
                RichText::new(format!("Diagramme invalide : {msg}"))
                    .color(Color32::from_rgb(230, 90, 90))
                    .small(),
            );
            // on garde le dernier rendu valide sous l'erreur
            if let Some(Rendered::Ok(bytes)) = cx
                .st
                .mermaid_ok
                .get(&b.id)
                .and_then(|k| cx.st.mermaid.get(k))
            {
                let k = cx.st.mermaid_ok[&b.id];
                let img = egui::Image::from_bytes(
                    format!("bytes://mermaid-{k:x}.svg"),
                    egui::load::Bytes::Shared(bytes.clone()),
                )
                .max_width(ui.available_width())
                .maintain_aspect_ratio(true);
                add_image(
                    ui,
                    img,
                    ui.available_width(),
                    Color32::from_white_alpha(110),
                    cx.st.overflow_scroll,
                );
            }
        }
        None => {}
    }

    // entrée par la navigation clavier = ouvre l'édition
    if cx.st.pending_focus.is_some_and(|(id, _)| id == b.id) {
        cx.st
            .mermaid_editing
            .insert(b.id, ctx.cumulative_frame_nr());
    }
    let editing = cx.st.mermaid_editing.get(&b.id).copied();
    let focused = ctx.memory(|m| m.has_focus(widget_id(b.id)));
    if let Some(since) = editing {
        if !focused && ctx.cumulative_frame_nr() > since + 3 && cx.st.pending_focus.is_none() {
            cx.st.mermaid_editing.remove(&b.id);
        }
    }
    if cx.st.mermaid_editing.contains_key(&b.id) {
        widgets::show_code(ui, cx.st, th, &**cx.hl, b, path, cx.ed);
    } else if !cx.st.read_only && ui.small_button("éditer le diagramme").clicked() {
        cx.st
            .mermaid_editing
            .insert(b.id, ctx.cumulative_frame_nr());
        cx.st.pending_focus = Some((b.id, usize::MAX));
    }
}

// ---------------------------------------------------------------- Variables

/// Remplace `{nom}` et `{nom:défaut}` par la valeur du contexte. Retourne le texte et les variables introuvables.
/// Les accolades qui ne ressemblent pas à une variable restent telles quelles.
pub fn substitute(
    s: &str,
    vars: &std::collections::HashMap<String, String>,
) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut missing = vec![];
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else {
            out.push_str(&rest[i..]);
            return (out, missing);
        };
        let inner = &after[..j];
        let (name, default) = match inner.split_once(':') {
            Some((n, d)) => (n.trim(), Some(d)),
            None => (inner.trim(), None),
        };
        let valid = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
        if !valid {
            out.push('{');
            rest = after;
            continue;
        }
        let val = vars
            .get(name)
            .or_else(|| vars.get(&name.to_lowercase()))
            .filter(|v| !v.is_empty());
        match (val, default) {
            (Some(v), _) => out.push_str(v),
            (None, Some(d)) => out.push_str(d),
            (None, None) => {
                missing.push(name.to_string());
                out.push_str(&rest[i..i + 2 + j]);
            }
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    (out, missing)
}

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

pub fn parse_include(source: &str) -> Option<(String, Option<String>)> {
    let t = source.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    let t = t.split('|').next()?.trim();
    match t.split_once('#') {
        Some((n, s)) => Some((n.trim().to_string(), Some(s.trim().to_string()))),
        None => Some((t.to_string(), None)),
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

pub fn show_include(ui: &mut Ui, cx: &mut Cx, b: &Block, path: &[usize]) {
    let th = cx.th;
    let red = Color32::from_rgb(230, 90, 90);
    if let Some((raw_name, raw_what)) = parse_include(&b.source) {
        // `![[note#{parcours}]]` : variables du frontmatter / du contexte hérité
        let (name, mut missing) = substitute(&raw_name, &cx.st.vars);
        let what = raw_what.map(|w| {
            let (w, m) = substitute(&w, &cx.st.vars);
            missing.extend(m);
            w
        });
        let key = format!("{name}#{}", what.clone().unwrap_or_default());
        // format étendu (`.vues`, `.base`…) : le widget est fourni par l'hôte
        if missing.is_empty() {
            let ext = std::path::Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            // une image `![[a.png]]`, `![[a.png|200]]`, `![[a.svg|200x100]]` (syntaxe d'Obsidian) : dessinée comme `![](a.png)`
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg") {
                let (w, h) = embed_size(&b.source);
                let uri = image_uri(&name, cx.st.base_dir.as_deref());
                let room = ui.available_width();
                // la source `![[a.png|200]]` apparaît au survol, comme celle d'une image `![](a.png)`
                widgets::show_title_source(ui, cx.st, th, b, path, cx.ed, "inclusion", &format!("🖼 {name}"));
                match ui.ctx().try_load_image(&uri, egui::SizeHint::default()) {
                    Err(e) => {
                        ui.label(
                            RichText::new(format!("⚠ image non chargée ({name}) : {e}"))
                                .small()
                                .color(red),
                        );
                    }
                    Ok(_) => {
                        let img = egui::Image::new(uri).corner_radius(4.0).alt_text(name.clone());
                        let img = match (w, h) {
                            (Some(w), Some(h)) => img.fit_to_exact_size(egui::vec2(w.min(room), h)),
                            (Some(w), None) => img.fit_to_exact_size(egui::vec2(w.min(room), 100_000.0)),
                            _ => img.fit_to_original_size(1.0).max_size(egui::vec2(room, 560.0)),
                        };
                        ui.add(img);
                    }
                }
                return;
            }
            if let Some(host) = cx
                .st
                .embed
                .clone()
                .filter(|h| !ext.is_empty() && h.handles(&ext))
            {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, th.weak.gamma_multiply(0.5)))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        let title = format!(
                            "⤷ {name}{}",
                            what.as_ref().map(|w| format!(" › {w}")).unwrap_or_default()
                        );
                        widgets::show_title_source(ui, cx.st, th, b, path, cx.ed, "inclusion", &title);
                        let dir = cx
                            .st
                            .doc_path
                            .as_ref()
                            .and_then(|p| p.parent())
                            .or(cx.st.base_dir.as_deref());
                        let p = std::path::Path::new(&name);
                        let path = if p.is_absolute() {
                            Some(p.to_path_buf())
                        } else {
                            dir.map(|d| d.join(p))
                        }
                        .map(|p| std::path::PathBuf::from(slash(&p)));
                        let ectx = crate::EmbedCtx {
                            target: &name,
                            ext: &ext,
                            section: what.as_deref(),
                            document_path: cx.st.doc_path.as_deref(),
                            path,
                            frontmatter: &cx.st.fm_entries,
                            vars: &cx.st.vars,
                            read_only: cx.st.read_only,
                            width: ui.available_width(),
                            height: embed_height(&b.source),
                            id: crate::gid(("mdembed", &key, b.id)),
                        };
                        host.show(ui, &ectx);
                    });
                return;
            }
        }
        let text = if missing.is_empty() {
            cx.st.resolver.as_ref().and_then(|r| r(&name))
        } else {
            None
        };
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, th.weak.gamma_multiply(0.5)))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                let title = format!(
                    "⤷ {name}{}",
                    what.as_ref().map(|w| format!(" › {w}")).unwrap_or_default()
                );
                widgets::show_title_source(ui, cx.st, th, b, path, cx.ed, "inclusion", &title);
                if !missing.is_empty() {
                    let list = missing
                        .iter()
                        .map(|v| format!("{{{v}}}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    ui.label(
                        RichText::new(format!(
                            "variable non définie : {list} (à renseigner dans les propriétés)"
                        ))
                        .small()
                        .color(red),
                    );
                    return;
                }
                let Some(text) = text else {
                    ui.label(
                        RichText::new(format!("note introuvable : {name}"))
                            .small()
                            .color(th.weak),
                    );
                    return;
                };
                // ni le front matter ni les propriétés d'une note incluse : seulement son corps
                let text = md_core::frontmatter::split(&text).1.to_string();
                let content = match &what {
                    Some(w) => match extract(&text, w) {
                        Some(c) => c,
                        None => {
                            ui.label(
                                RichText::new(format!("(aucun contenu pour « {w} »)"))
                                    .small()
                                    .color(th.weak),
                            );
                            return;
                        }
                    },
                    None => text,
                };
                // la note incluse se range sous le titre qui précède l'inclusion : ses titres sont décalés d'autant et sa
                // numérotation continue celle de la note
                let before: Vec<_> = cx.st.outline.iter().filter(|e| path.first().is_some_and(|p| e.block < *p)).cloned().collect();
                let numbering = md_core::NumberingState::after(&before, &cx.st.numbering_start);
                let content = shift_headings(&content, numbering.level());
                let cyclic = cx.st.include_stack.contains(&key) || cx.st.include_stack.len() >= 3;
                if cyclic {
                    ui.label(
                        RichText::new("(inclusion circulaire ou trop profonde)")
                            .color(red)
                            .small(),
                    );
                    return;
                }
                let stack = {
                    let mut s = cx.st.include_stack.clone();
                    s.push(key.clone());
                    s
                };
                let hl = cx.hl.clone();
                let sub = cx.st.subs.entry(key.clone()).or_insert_with(|| {
                    let mut e = MarkdownEditor::with_highlighter(&content, hl);
                    e.st.read_only = true;
                    Box::new(e)
                });
                if sub.to_markdown() != content {
                    sub.set_markdown(&content);
                    sub.st.read_only = true;
                }
                sub.st.include_stack = stack;
                sub.st.heading_numbers = cx.st.heading_numbers;
                sub.st.numbering_start = numbering;
                sub.st.resolver = cx.st.resolver.clone();
                sub.st.base_dir = cx.st.base_dir.clone();
                // le contexte (variables) est hérité par la note incluse
                sub.st.is_sub = true;
                sub.st.overflow_scroll = cx.st.overflow_scroll;
                sub.st.embed = cx.st.embed.clone();
                sub.st.doc_path = cx.st.doc_path.clone();
                sub.st.inherited_vars = cx.st.vars.clone();
                sub.render_embedded(ui);
                if let Some(l) = sub.st.link_clicked.take() {
                    cx.st.link_clicked = Some(l);
                }
            });
    } else {
        widgets::show_raw(ui, cx.st, th, b, path, cx.ed, "inclusion");
    }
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
    fn image_parse() {
        assert_eq!(
            parse_image("![logo](a/b.png)\n"),
            Some(("logo".into(), "a/b.png".into()))
        );
        assert_eq!(
            parse_image("![](x.png \"titre\")"),
            Some(("".into(), "x.png".into()))
        );
        assert_eq!(
            parse_image("![a](<un chemin/x y.png>)"),
            Some(("a".into(), "un chemin/x y.png".into()))
        );
        assert!(parse_image("texte").is_none());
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
    fn include_parse_and_extract() {
        assert_eq!(parse_include("![[note]]"), Some(("note".into(), None)));
        assert_eq!(
            parse_include("![[note#Titre|alias]]"),
            Some(("note".into(), Some("Titre".into())))
        );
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

    #[test]
    fn variables() {
        let v: std::collections::HashMap<String, String> =
            [("parcours".to_string(), "expert".to_string())].into();
        assert_eq!(
            substitute("note#{parcours}", &v),
            ("note#expert".into(), vec![])
        );
        assert_eq!(substitute("a-{parcours}-b", &v).0, "a-expert-b");
        assert_eq!(substitute("x#{niveau:débutant}", &v).0, "x#débutant");
        assert_eq!(
            substitute("x#{niveau}", &v),
            ("x#{niveau}".into(), vec!["niveau".to_string()])
        );
        assert_eq!(
            substitute("pas {une variable} ni {", &v),
            ("pas {une variable} ni {".into(), vec![])
        );
        assert_eq!(substitute("{}", &v).0, "{}");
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

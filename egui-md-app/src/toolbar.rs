//! La barre de mise en forme flottante, en bas au centre : type de bloc, gras, italique, code, lien | image,
//! citation, listes | autres actions. Ses menus s'ouvrent au-dessus d'elle.

use eframe::egui::{self, Button, Color32, CornerRadius, Image, ImageSource, RichText, Ui, Vec2};
use egui_md::{BlockKind, Command, ListBlockKind, MarkdownEditor, CALLOUTS};

macro_rules! icon {
    ($name:literal) => {
        egui::include_image!(concat!("../assets/icons/", $name, ".svg"))
    };
}

pub const BOLD: ImageSource<'static> = icon!("bold");
pub const ITALIC: ImageSource<'static> = icon!("italic");
pub const STRIKE: ImageSource<'static> = icon!("strike");
pub const CODE: ImageSource<'static> = icon!("code");
pub const LINK: ImageSource<'static> = icon!("link");
pub const IMAGE: ImageSource<'static> = icon!("image");
pub const QUOTE: ImageSource<'static> = icon!("quote");
pub const LIST: ImageSource<'static> = icon!("list");
pub const LIST_ORDERED: ImageSource<'static> = icon!("list-ordered");
pub const LIST_CHECKS: ImageSource<'static> = icon!("list-checks");
pub const MORE: ImageSource<'static> = icon!("more");
pub const MENU: ImageSource<'static> = icon!("menu");
pub const COPY: ImageSource<'static> = icon!("copy");
pub const PASTE: ImageSource<'static> = icon!("paste");
pub const TRASH: ImageSource<'static> = icon!("trash");
pub const ERASER: ImageSource<'static> = icon!("eraser");
pub const PDF: ImageSource<'static> = icon!("pdf");
pub const HIGHLIGHT: ImageSource<'static> = icon!("highlight");

/// Une icône à la couleur du texte.
pub fn tinted(ui: &Ui, src: ImageSource<'static>, size: f32) -> Image<'static> {
    Image::new(src).fit_to_exact_size(Vec2::splat(size)).tint(ui.visuals().text_color())
}

/// Le raccourci affiché dans les menus : ⌘ sur Mac, Ctrl ailleurs.
pub fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{key}") } else { format!("Ctrl+{key}") }
}

/// Une entrée de menu avec son raccourci, cochée ou non.
fn item(ui: &mut Ui, checked: bool, label: &str, keys: Option<String>) -> bool {
    let mark = if checked { "✓" } else { " " };
    let mut b = Button::new(format!("{mark}  {label}")).frame_when_inactive(false).min_size(Vec2::new(200.0, 0.0));
    if let Some(k) = keys {
        b = b.shortcut_text(RichText::new(k).weak());
    }
    let clicked = ui.add(b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Une entrée de menu avec son icône.
fn icon_item(ui: &mut Ui, src: ImageSource<'static>, label: &str, keys: Option<String>) -> bool {
    let mut b = Button::image_and_text(tinted(ui, src, 16.0), label).frame_when_inactive(false).min_size(Vec2::new(200.0, 0.0));
    if let Some(k) = keys {
        b = b.shortcut_text(RichText::new(k).weak());
    }
    let clicked = ui.add(b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Ce que la barre demande à l'application, en plus des commandes de l'éditeur.
#[derive(Default)]
pub struct Asked {
    pub hide: bool,
    pub copy: Option<String>,
    pub paste_plain: bool,
    pub paste: bool,
    pub pick_image: bool,
}

/// Le menu du type de bloc (titres, paragraphe, blocs à insérer).
pub fn block_menu(ui: &mut Ui, ed: &mut MarkdownEditor) {
    let kind = ed.block_kind();
    for n in 1..=6u8 {
        if item(ui, kind == BlockKind::Heading(n), &format!("Titre {n}"), Some(shortcut(&n.to_string()))) {
            ed.run(Command::SetBlock(BlockKind::Heading(n)));
        }
    }
    ui.separator();
    if item(ui, kind == BlockKind::Paragraph, "Paragraphe", Some(shortcut("0"))) {
        ed.run(Command::SetBlock(BlockKind::Paragraph));
    }
    ui.separator();
    if item(ui, false, "Tableau", None) {
        ed.run(Command::InsertTable);
    }
    if item(ui, false, "Bloc de code", None) {
        ed.run(Command::InsertCodeBlock);
    }
    if item(ui, false, "Bloc Maths", None) {
        ed.run(Command::InsertMath);
    }
    if item(ui, false, "Diagramme Mermaid", None) {
        ed.run(Command::InsertMermaid);
    }
    ui.menu_button("   Alerte", |ui| {
        for (kind, label) in CALLOUTS {
            if item(ui, false, label, None) {
                ed.run(Command::InsertCallout(kind.to_string()));
            }
        }
    });
    if item(ui, false, "Table des matières", None) {
        ed.run(Command::InsertToc);
    }
    // les blocs de liste : la fenêtre de réglage, reprise du bloc sous le caret s'il y en a un
    let here = ed.list_block();
    for (kind, label) in [(ListBlockKind::Todo, "Tâches à faire…"), (ListBlockKind::Done, "Tâches terminées…"), (ListBlockKind::Mention, "Mentions…")] {
        let on = here.as_ref().is_some_and(|b| b.kind == kind);
        if item(ui, on, label, None) {
            ed.open_list_block_dialog(kind);
        }
    }
    if item(ui, false, "Ligne horizontale", None) {
        ed.run(Command::InsertRule);
    }
}

/// Le menu des listes.
fn list_menu(ui: &mut Ui, ed: &mut MarkdownEditor) {
    let kind = ed.block_kind();
    for (src, label, k) in
        [(LIST_ORDERED, "Liste numérotée", BlockKind::Numbered), (LIST, "Liste à puces", BlockKind::Bullet), (LIST_CHECKS, "Liste de tâches", BlockKind::Task)]
    {
        let b = Button::image_and_text(tinted(ui, src, 16.0), label).frame_when_inactive(false).selected(kind == k).min_size(Vec2::new(180.0, 0.0));
        if ui.add(b).clicked() {
            ed.run(Command::SetBlock(k));
            ui.close();
        }
    }
    ui.separator();
    let label = if ed.task().is_some() { "Modifier la tâche…" } else { "Tâche…" };
    let b = Button::image_and_text(tinted(ui, LIST_CHECKS, 16.0), label)
        .shortcut_text(RichText::new(shortcut("⇧T").replace("⌘⇧", "⇧⌘")).weak())
        .frame_when_inactive(false)
        .min_size(Vec2::new(180.0, 0.0));
    if ui.add(b).on_hover_text("Dates, récurrence, priorité, dépendances").clicked() {
        ed.open_task_dialog();
        ui.close();
    }
}

/// Le menu « … » : presse-papiers, formatage, bloc, barre.
fn more_menu(ui: &mut Ui, ed: &mut MarkdownEditor, asked: &mut Asked) {
    if icon_item(ui, COPY, "Copier", Some(shortcut("C"))) {
        asked.copy = Some(ed.selected_text().to_string());
    }
    if icon_item(ui, PASTE, "Coller", Some(shortcut("V"))) {
        asked.paste = true;
    }
    ui.menu_button("      Copier / Coller comme…", |ui| {
        if item(ui, false, "Copier comme Markdown", None) {
            asked.copy = Some(ed.selected_text().to_string());
        }
        if item(ui, false, "Copier comme texte brut", None) {
            asked.copy = Some(plain(ed.selected_text()));
        }
        if item(ui, false, "Coller comme texte brut", None) {
            asked.paste_plain = true;
        }
    });
    if icon_item(ui, ERASER, "Supprimer formatage", None) {
        ed.run(Command::ClearFormatting);
    }
    if icon_item(ui, HIGHLIGHT, "Surligner", None) {
        ed.run(Command::Highlight);
    }
    if icon_item(ui, STRIKE, "Barrer", None) {
        ed.run(Command::Strikethrough);
    }
    ui.separator();
    if icon_item(ui, TRASH, "Supprimer le bloc", None) {
        ed.run(Command::DeleteBlock);
    }
    ui.separator();
    if item(ui, false, "Masquer la barre d'outils", Some(shortcut("\\"))) {
        asked.hide = true;
    }
}

/// Une entrée du menu contextuel : icône (ou retrait), raccourci, grisée quand elle ne s'applique pas.
fn ctx_item(ui: &mut Ui, enabled: bool, src: Option<ImageSource<'static>>, label: &str, keys: Option<String>) -> bool {
    let mut b = match src {
        Some(src) => Button::image_and_text(tinted(ui, src, 16.0), label),
        None => Button::new(format!("      {label}")),
    }
    .frame_when_inactive(false)
    .min_size(Vec2::new(220.0, 0.0));
    if let Some(k) = keys {
        b = b.shortcut_text(RichText::new(k).weak());
    }
    let clicked = ui.add_enabled(enabled, b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Le menu du clic droit dans le document : historique, presse-papiers, sélection, mise en forme, insertion.
pub fn context_menu(ui: &mut Ui, ed: &mut MarkdownEditor, asked: &mut Asked) {
    let has_sel = !ed.selected_text().is_empty();
    let shift = |k: &str| shortcut(&format!("⇧{k}")).replace("⌘⇧", "⇧⌘");
    if ctx_item(ui, ed.can_undo(), None, "Annuler", Some(shortcut("Z"))) {
        ed.run(Command::Undo);
    }
    if ctx_item(ui, ed.can_redo(), None, "Rétablir", Some(shift("Z"))) {
        ed.run(Command::Redo);
    }
    ui.separator();
    if ctx_item(ui, has_sel, None, "Couper", Some(shortcut("X"))) {
        asked.copy = Some(ed.selected_text().to_string());
        ed.run(Command::InsertText(String::new()));
    }
    if ctx_item(ui, has_sel, Some(COPY), "Copier", Some(shortcut("C"))) {
        asked.copy = Some(ed.selected_text().to_string());
    }
    if ctx_item(ui, true, Some(PASTE), "Coller", Some(shortcut("V"))) {
        asked.paste = true;
    }
    ui.menu_button("      Copier / Coller comme…", |ui| {
        if ctx_item(ui, has_sel, None, "Copier comme texte brut", None) {
            asked.copy = Some(plain(ed.selected_text()));
        }
        if ctx_item(ui, true, None, "Coller comme texte brut", None) {
            asked.paste_plain = true;
        }
    });
    if ctx_item(ui, true, None, "Tout sélectionner", Some(shortcut("A"))) {
        ed.run(Command::SelectAll);
    }
    ui.separator();
    ui.menu_button("      Mise en forme", |ui| {
        if ctx_item(ui, true, Some(BOLD), "Gras", Some(shortcut("B"))) {
            ed.run(Command::Bold);
        }
        if ctx_item(ui, true, Some(ITALIC), "Italique", Some(shortcut("I"))) {
            ed.run(Command::Italic);
        }
        if ctx_item(ui, true, Some(STRIKE), "Barrer", Some(shift("X"))) {
            ed.run(Command::Strikethrough);
        }
        if ctx_item(ui, true, Some(HIGHLIGHT), "Surligner", Some(shift("H"))) {
            ed.run(Command::Highlight);
        }
        if ctx_item(ui, true, Some(CODE), "Code", Some(shortcut("E"))) {
            ed.run(Command::InlineCode);
        }
        ui.separator();
        if ctx_item(ui, true, Some(ERASER), "Supprimer formatage", None) {
            ed.run(Command::ClearFormatting);
        }
    });
    if ctx_item(ui, true, Some(LINK), "Lien", Some(shortcut("K"))) {
        ed.run(Command::Link);
    }
    if ctx_item(ui, true, Some(IMAGE), "Image…", None) {
        asked.pick_image = true;
    }
    ui.menu_button("      Bloc", |ui| block_menu(ui, ed));
    ui.separator();
    if ctx_item(ui, true, Some(TRASH), "Supprimer le bloc", None) {
        ed.run(Command::DeleteBlock);
    }
}

/// Le texte d'un Markdown sans sa mise en forme inline (gras, liens…) : celui de « Copier comme texte brut ».
pub fn plain(markdown: &str) -> String {
    let mut ed = egui_md::MarkdownEditor::new(markdown);
    ed.run(Command::SelectAll);
    ed.run(Command::ClearFormatting);
    ed.text().to_string()
}

/// Un bouton d'icône de la barre.
fn tool(ui: &mut Ui, src: ImageSource<'static>, tip: &str) -> bool {
    ui.add(Button::image(tinted(ui, src, 17.0)).frame_when_inactive(false).min_size(Vec2::splat(30.0))).on_hover_text(tip).clicked()
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 18.0), egui::Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
}

/// La barre, dessinée par-dessus le document.
pub fn show(ctx: &egui::Context, ed: &mut MarkdownEditor) -> Asked {
    let mut asked = Asked::default();
    egui::Area::new(egui::Id::unique("format-bar"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -18.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let v = ui.visuals().clone();
            let fill = if v.dark_mode { Color32::from_gray(38) } else { Color32::from_gray(250) };
            egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color))
                .corner_radius(CornerRadius::same(20))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if v.dark_mode { 90 } else { 40 }) })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        let label = ed.block_kind().label();
                        let title = Button::new(RichText::new(format!("{label}  ▾")).size(13.0)).frame_when_inactive(false).min_size(Vec2::new(0.0, 30.0));
                        egui::containers::menu::MenuButton::from_button(title).ui(ui, |ui| block_menu(ui, ed));
                        divider(ui);
                        if tool(ui, BOLD, &format!("Gras ({})", shortcut("B"))) {
                            ed.run(Command::Bold);
                        }
                        if tool(ui, ITALIC, &format!("Italique ({})", shortcut("I"))) {
                            ed.run(Command::Italic);
                        }
                        if tool(ui, CODE, &format!("Code ({})", shortcut("E"))) {
                            ed.run(Command::InlineCode);
                        }
                        if tool(ui, LINK, &format!("Lien ({})", shortcut("K"))) {
                            ed.run(Command::Link);
                        }
                        divider(ui);
                        if tool(ui, IMAGE, "Image…") {
                            asked.pick_image = true;
                        }
                        if tool(ui, QUOTE, "Citation") {
                            ed.run(Command::SetBlock(BlockKind::Quote));
                        }
                        let lists = Button::image_and_text(tinted(ui, LIST, 17.0), RichText::new("▾").size(10.0)).frame_when_inactive(false).min_size(Vec2::new(0.0, 30.0));
                        egui::containers::menu::MenuButton::from_button(lists).ui(ui, |ui| list_menu(ui, ed));
                        divider(ui);
                        let more = Button::image(tinted(ui, MORE, 17.0)).frame_when_inactive(false).min_size(Vec2::splat(30.0));
                        egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| more_menu(ui, ed, &mut asked));
                    });
                });
        });
    asked
}

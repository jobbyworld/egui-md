//! Le menu du clic droit dans le document ([`MarkdownEditor::set_context_menu`]) : historique, presse-papiers,
//! sélection, mise en forme, lien, image, type de bloc. Coller passe par le système (`ViewportCommand::RequestPaste`) :
//! l'éditeur reçoit le texte ou l'image comme avec ⌘V.

use egui::{Button, RichText, Ui, Vec2};
use md_core::live::blocks::{BlockKind, ListBlockKind};

use super::{Command, MarkdownEditor, CALLOUTS};

/// Le raccourci affiché : ⌘ sur Mac, Ctrl ailleurs ; `shift` ajoute Maj.
fn keys(ui: &Ui, key: &str, shift: bool) -> String {
    let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
    match (mac, shift) {
        (true, true) => format!("⇧⌘{key}"),
        (true, false) => format!("⌘{key}"),
        (false, true) => format!("Ctrl+Maj+{key}"),
        (false, false) => format!("Ctrl+{key}"),
    }
}

/// Une entrée : grisée quand elle ne s'applique pas, cochée (`✓`) au besoin ; ferme le menu une fois choisie.
fn entry(ui: &mut Ui, enabled: bool, checked: bool, label: &str, shortcut: Option<String>) -> bool {
    let mark = if checked { "✓" } else { "   " };
    let mut b = Button::new(format!("{mark}  {label}")).frame_when_inactive(false).min_size(Vec2::new(210.0, 0.0));
    if let Some(k) = shortcut {
        b = b.shortcut_text(RichText::new(k).weak());
    }
    let clicked = ui.add_enabled(enabled, b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Le texte d'un Markdown sans sa mise en forme inline (gras, liens…) : « Copier / coller comme texte brut ».
pub fn plain_text(markdown: &str) -> String {
    let mut ed = MarkdownEditor::new(markdown);
    ed.run(Command::SelectAll);
    ed.run(Command::ClearFormatting);
    ed.text().to_string()
}

impl MarkdownEditor {
    /// Coller par le système : le texte (ou l'image) arrive en événement à la frame suivante.
    fn request_paste(&mut self, ui: &Ui, plain: bool) {
        self.paste_plain = plain;
        self.want_focus = true;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    pub(super) fn context_menu_ui(&mut self, ui: &mut Ui) {
        let has_sel = !self.doc.sel.is_empty();
        if entry(ui, self.can_undo(), false, "Annuler", Some(keys(ui, "Z", false))) {
            self.run(Command::Undo);
        }
        if entry(ui, self.can_redo(), false, "Rétablir", Some(keys(ui, "Z", true))) {
            self.run(Command::Redo);
        }
        ui.separator();
        if entry(ui, has_sel, false, "Couper", Some(keys(ui, "X", false))) {
            ui.ctx().copy_text(self.selected_text().to_string());
            self.run(Command::InsertText(String::new()));
        }
        if entry(ui, has_sel, false, "Copier", Some(keys(ui, "C", false))) {
            ui.ctx().copy_text(self.selected_text().to_string());
        }
        if entry(ui, true, false, "Coller", Some(keys(ui, "V", false))) {
            self.request_paste(ui, false);
        }
        ui.menu_button("      Copier / Coller comme…", |ui| {
            if entry(ui, has_sel, false, "Copier comme texte brut", None) {
                ui.ctx().copy_text(plain_text(self.selected_text()));
            }
            if entry(ui, true, false, "Coller comme texte brut", None) {
                self.request_paste(ui, true);
            }
        });
        if entry(ui, true, false, "Tout sélectionner", Some(keys(ui, "A", false))) {
            self.run(Command::SelectAll);
        }
        ui.separator();
        ui.menu_button("      Mise en forme", |ui| {
            for (label, cmd, k) in [
                ("Gras", Command::Bold, Some(keys(ui, "B", false))),
                ("Italique", Command::Italic, Some(keys(ui, "I", false))),
                ("Barré", Command::Strikethrough, None),
                ("Surligné", Command::Highlight, None),
                ("Code", Command::InlineCode, None),
            ] {
                if entry(ui, true, false, label, k) {
                    self.run(cmd);
                }
            }
            ui.separator();
            if entry(ui, true, false, "Supprimer la mise en forme", None) {
                self.run(Command::ClearFormatting);
            }
        });
        if entry(ui, true, false, "Lien", None) {
            self.run(Command::Link);
        }
        if self.image_picker && entry(ui, true, false, "Image…", None) {
            self.pick_image = true;
        }
        ui.menu_button("      Bloc", |ui| self.block_menu_ui(ui));
        if !self.opts.source && entry(ui, true, false, "Ajouter une propriété", None) {
            self.add_property();
        }
        ui.separator();
        if entry(ui, true, false, "Supprimer le bloc", None) {
            self.run(Command::DeleteBlock);
        }
    }

    fn block_menu_ui(&mut self, ui: &mut Ui) {
        let kind = self.block_kind();
        for n in 1..=6u8 {
            if entry(ui, true, kind == BlockKind::Heading(n), &format!("Titre {n}"), None) {
                self.run(Command::SetBlock(BlockKind::Heading(n)));
            }
        }
        if entry(ui, true, kind == BlockKind::Paragraph, "Paragraphe", None) {
            self.run(Command::SetBlock(BlockKind::Paragraph));
        }
        ui.separator();
        for (k, label) in [
            (BlockKind::Quote, "Citation"),
            (BlockKind::Bullet, "Liste à puces"),
            (BlockKind::Numbered, "Liste numérotée"),
            (BlockKind::Task, "Liste de tâches"),
        ] {
            if entry(ui, true, kind == k, label, None) {
                self.run(Command::SetBlock(k));
            }
        }
        if self.opts.task_editor {
            let label = if self.task().is_some() { "Modifier la tâche…" } else { "Tâche…" };
            if entry(ui, true, false, label, None) {
                self.open_task_dialog();
            }
        }
        ui.separator();
        for (label, cmd) in [
            ("Tableau", Command::InsertTable),
            ("Bloc de code", Command::InsertCodeBlock),
            ("Bloc Maths", Command::InsertMath),
            ("Diagramme Mermaid", Command::InsertMermaid),
        ] {
            if entry(ui, true, false, label, None) {
                self.run(cmd);
            }
        }
        ui.menu_button("      Alerte", |ui| {
            for (k, label) in CALLOUTS {
                if entry(ui, true, false, label, None) {
                    self.run(Command::InsertCallout(k.to_string()));
                }
            }
        });
        if entry(ui, true, false, "Table des matières", None) {
            self.run(Command::InsertToc);
        }
        if self.opts.task_editor {
            let here = self.list_block();
            for (k, label) in [(ListBlockKind::Todo, "Tâches à faire…"), (ListBlockKind::Done, "Tâches terminées…"), (ListBlockKind::Mention, "Mentions…")] {
                if entry(ui, true, here.as_ref().is_some_and(|b| b.kind == k), label, None) {
                    self.open_list_block_dialog(k);
                }
            }
        }
        if entry(ui, true, false, "Ligne horizontale", None) {
            self.run(Command::InsertRule);
        }
    }
}

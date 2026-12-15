//! Les commandes de l'hôte : ce qu'une barre d'outils ou un menu fait sur le document (mise en forme, type de bloc,
//! insertions, presse-papiers, annulation). L'éditeur reprend le focus à la frame suivante.

use md_core::live::blocks::{self, BlockKind};
use md_core::live::commands;
use md_core::live::Sel;

use super::MarkdownEditor;

/// Une commande d'édition, pour une barre d'outils ou un menu (`MarkdownEditor::run`).
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    Highlight,
    /// `[texte](https://)`, l'adresse sélectionnée
    Link,
    /// le type de bloc des lignes sélectionnées (le même une seconde fois : paragraphe)
    SetBlock(BlockKind),
    InsertTable,
    InsertCodeBlock,
    InsertMath,
    InsertMermaid,
    /// une alerte `> [!type]` (`note`, `tip`, `warning`…)
    InsertCallout(String),
    InsertRule,
    InsertImage,
    InsertToc,
    /// écrit un bloc `[todo]` / `[done]` / `[mention]` : remplace celui de la ligne du caret, sinon l'insère
    SetListBlock(md_core::live::blocks::ListBlock),
    /// écrit une tâche : remplace celle de la ligne du caret, sinon l'insère (ligne vide, sous la ligne de liste ou
    /// sous le paragraphe)
    SetTask(md_core::live::taskdraft::TaskDraft),
    /// réécrit la tâche de la ligne qui contient cet octet (une autre que celle du caret : son 🆔 pour une
    /// dépendance), sans déplacer le caret
    SetTaskAt(usize, md_core::live::taskdraft::TaskDraft),
    /// retire gras, italique, code, liens… de la sélection (ou de la ligne)
    ClearFormatting,
    /// supprime le paragraphe du caret (ou les lignes sélectionnées)
    DeleteBlock,
    /// remplace la sélection par ce texte (coller)
    InsertText(String),
    SelectAll,
    Undo,
    Redo,
}

/// Les alertes d'Obsidian proposées par un menu : (type, libellé).
pub const CALLOUTS: &[(&str, &str)] = &[
    ("note", "Note"),
    ("abstract", "Résumé"),
    ("info", "Info"),
    ("todo", "À faire"),
    ("tip", "Astuce"),
    ("success", "Succès"),
    ("question", "Question"),
    ("warning", "Attention"),
    ("failure", "Échec"),
    ("danger", "Danger"),
    ("bug", "Bug"),
    ("example", "Exemple"),
    ("quote", "Citation"),
];

/// Ce que l'éditeur demande à l'hôte (dans [`crate::Output::request`]) : ouvrir une fenêtre de saisie, puis écrire le
/// résultat avec [`Command::SetListBlock`] ou [`Command::SetTask`]. Le caret est déjà sur la ligne concernée.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Request {
    /// un bloc `[todo]` / `[done]` / `[mention]` inséré par le menu `/`
    ListBlock(md_core::live::blocks::ListBlock),
    /// une tâche à éditer (menu `/` « Tâche… », clic droit « Modifier la tâche… », clic sur une pastille) ;
    /// `field` : la pastille cliquée (📅, 🔁…), le champ à montrer d'abord
    Task { draft: md_core::live::taskdraft::TaskDraft, field: Option<md_core::live::tasks::Field> },
}

impl MarkdownEditor {
    /// Exécute une commande d'édition sur le document, là où est le caret (ou la sélection).
    pub fn run(&mut self, command: Command) {
        let d = &mut self.doc;
        d.break_group();
        let now = 0.0;
        match command {
            Command::Bold => commands::toggle_wrap(d, "**", now),
            Command::Italic => commands::toggle_wrap(d, "*", now),
            Command::Strikethrough => commands::toggle_wrap(d, "~~", now),
            Command::InlineCode => commands::toggle_wrap(d, "`", now),
            Command::Highlight => commands::toggle_wrap(d, "==", now),
            Command::Link => blocks::insert_link(d, now),
            Command::SetBlock(kind) => blocks::set_block(d, kind, now),
            Command::InsertTable => {
                blocks::insert_block(d, "| $0Colonne 1 | Colonne 2 |\n|-----------|-----------|\n|  |  |\n", now)
            }
            Command::InsertCodeBlock => blocks::insert_block(d, "```\n$0\n```\n", now),
            Command::InsertMath => blocks::insert_block(d, "$$\n$0\n$$\n", now),
            Command::InsertMermaid => blocks::insert_block(d, "```mermaid\ngraph TD\n    A[Début] --> B[Fin]$0\n```\n", now),
            Command::InsertCallout(kind) => blocks::insert_block(d, &format!("> [!{kind}] $0\n> \n"), now),
            Command::InsertRule => blocks::insert_block(d, "---\n$0", now),
            // `![](…)` : le caret entre les parenthèses, pour le chemin
            Command::InsertImage => {
                let at = d.sel.min() + 4;
                d.apply(vec![md_core::live::Change::new(d.sel.range(), "![]()")], Some(Sel::caret(at)), md_core::live::EditKind::Other, now);
            }
            Command::InsertToc => blocks::insert_block(d, "[TOC]\n$0", now),
            Command::SetListBlock(b) => blocks::set_list_block(d, &b, now),
            Command::SetTask(t) => md_core::live::taskdraft::set_task(d, &t, now),
            Command::SetTaskAt(at, t) => md_core::live::taskdraft::set_task_at(d, at, &t, now),
            Command::ClearFormatting => blocks::clear_inline(d, now),
            Command::DeleteBlock => blocks::delete_block(d, now),
            Command::InsertText(text) => d.insert(&text.replace("\r\n", "\n"), md_core::live::EditKind::Other, now),
            Command::SelectAll => {
                let len = d.text.len();
                d.set_sel(Sel::new(0, len));
            }
            Command::Undo => {
                d.undo();
            }
            Command::Redo => {
                d.redo();
            }
        }
        d.break_group();
        self.want_focus = true;
    }

    /// Le type de bloc de la ligne du caret (`Titre 1`, `Paragraphe`… pour une barre d'outils).
    pub fn block_kind(&self) -> BlockKind {
        blocks::block_kind_at(&self.doc.text, self.doc.sel.head)
    }

    /// Le texte sélectionné (vide sans sélection).
    /// La tâche de la ligne du caret, pour l'ouvrir dans une fenêtre de saisie.
    pub fn task(&self) -> Option<md_core::live::taskdraft::TaskDraft> {
        md_core::live::taskdraft::task_at(&self.doc.text, self.doc.sel.max()).map(|t| t.1)
    }

    /// Le bloc `[todo]` / `[done]` / `[mention]` de la ligne du caret, pour le rouvrir dans une fenêtre de réglage.
    pub fn list_block(&self) -> Option<md_core::live::blocks::ListBlock> {
        blocks::list_block_at(&self.doc.text, self.doc.sel.max())
    }

    pub fn selected_text(&self) -> &str {
        self.doc.selected()
    }

    pub fn can_undo(&self) -> bool {
        self.doc.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.doc.can_redo()
    }

    /// Rend le focus à l'éditeur à la prochaine frame.
    pub fn request_focus(&mut self) {
        self.want_focus = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_of_a_toolbar_change_the_document_where_the_caret_is() {
        let mut ed = MarkdownEditor::new("Titre\n\ntexte");
        assert_eq!(ed.block_kind(), BlockKind::Paragraph);
        ed.run(Command::SetBlock(BlockKind::Heading(2)));
        assert_eq!(ed.text(), "## Titre\n\ntexte");
        assert_eq!(ed.block_kind(), BlockKind::Heading(2));
        ed.run(Command::InsertRule);
        assert_eq!(ed.text(), "## Titre\n\n---\n\ntexte");
        ed.run(Command::Undo);
        assert_eq!(ed.text(), "## Titre\n\ntexte");
        ed.run(Command::SelectAll);
        ed.run(Command::Bold);
        assert_eq!(ed.text(), "**## Titre\n\ntexte**");
        ed.run(Command::Undo);
        ed.run(Command::InsertCallout("tip".into()));
        assert!(ed.text().contains("> [!tip] "), "{}", ed.text());
        assert!(ed.can_undo());
    }

    #[test]
    fn a_list_block_is_inserted_then_replaced_in_place() {
        use md_core::live::blocks::{ListBlock, ListBlockKind};
        let mut ed = MarkdownEditor::new("Intro");
        let mut b = ListBlock::new(ListBlockKind::Todo);
        b.tags = vec!["travail".into()];
        ed.run(Command::SetListBlock(b));
        assert_eq!(ed.text(), "Intro\n\n[todo #travail]");
        let mut again = ed.list_block().expect("le caret est sur le bloc");
        again.kind = ListBlockKind::Mention;
        again.people = vec!["Léa Martin".into()];
        ed.run(Command::SetListBlock(again));
        assert_eq!(ed.text(), "Intro\n\n[mention #travail @[Léa Martin]]");
    }
}

#[cfg(test)]
mod task_tests {
    use super::*;

    #[test]
    fn a_task_is_written_then_read_back_at_the_caret() {
        let mut ed = MarkdownEditor::new("");
        let draft = md_core::live::taskdraft::TaskDraft { text: "Arroser".into(), recurrence: Some("every week".into()), due: Some("2026-12-18".into()), ..Default::default() };
        ed.run(Command::SetTask(draft.clone()));
        assert_eq!(ed.text(), "- [ ] Arroser 🔁 every week 📅 2026-12-18");
        assert_eq!(ed.task(), Some(draft));
    }
}

#[cfg(test)]
mod slash_tests {
    use super::*;

    #[test]
    fn a_list_block_from_the_slash_menu_is_reported_with_the_caret_on_its_line() {
        let mut ed = MarkdownEditor::new("Intro\n/ment");
        let start = "Intro\n".len();
        ed.doc.set_sel(Sel::caret(ed.doc.text.len()));
        let items = crate::live::snippets::slash_matches("ment")
            .into_iter()
            .map(|(label, insert)| crate::live::complete::Item { label, insert, detail: String::new() })
            .collect::<Vec<_>>();
        let k = items.iter().position(|i| i.label == "Mentions").expect("entrée Mentions");
        let m = crate::live::complete::Menu { start, items, sel: k };
        ed.accept_menu(&m, k, 0.0);
        assert_eq!(ed.text(), "Intro\n\n[mention]\n");
        let Some(Request::ListBlock(b)) = ed.request.take() else { panic!("bloc signalé") };
        assert_eq!(b.kind, md_core::live::blocks::ListBlockKind::Mention);
        assert_eq!(ed.list_block(), Some(b), "le caret reste sur la ligne du bloc");
    }
}

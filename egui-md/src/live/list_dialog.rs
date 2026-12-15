//! La fenêtre de réglage d'un bloc `[todo]` / `[done]` / `[mention]` : ce qu'il liste, la section, les étiquettes et
//! les personnes (proposées depuis le document), et la ligne Markdown qui en sort.

use egui::{Button, RichText};
use md_core::live::blocks::{ListBlock, ListBlockKind};
use md_core::live::syntax::MentionScope;

use super::MarkdownEditor;

pub(crate) struct ListDialog {
    block: ListBlock,
    /// le caret est sur un bloc : on le modifie au lieu d'en insérer un
    editing: bool,
    tag_input: String,
    person_input: String,
    known_tags: Vec<String>,
    known_people: Vec<String>,
}

/// Ajoute `v` si sa forme en minuscules n'y est pas déjà.
fn push_unique(list: &mut Vec<String>, v: &str) {
    let v = v.trim();
    if !v.is_empty() && !list.iter().any(|x| x.to_lowercase() == v.to_lowercase()) {
        list.push(v.to_string());
    }
}

fn has(list: &[String], v: &str) -> bool {
    list.iter().any(|x| x.to_lowercase() == v.to_lowercase())
}

fn toggle(list: &mut Vec<String>, v: &str) {
    if has(list, v) {
        list.retain(|x| x.to_lowercase() != v.to_lowercase());
    } else {
        list.push(v.to_string());
    }
}

impl ListDialog {
    pub(crate) fn new(block: ListBlock, ed: &mut MarkdownEditor) -> Self {
        let editing = ed.list_block().is_some();
        let mut known_tags = vec![];
        for t in ed.tasks() {
            for tag in &t.tags {
                push_unique(&mut known_tags, tag);
            }
        }
        let mut known_people = vec![];
        for m in ed.mentions() {
            push_unique(&mut known_people, &m.name);
        }
        known_tags.sort_by_key(|t| t.to_lowercase());
        known_people.sort_by_key(|p| p.to_lowercase());
        // le bloc relu garde ses noms en minuscules : on reprend la casse du document quand on la connaît
        let mut block = block;
        for list in [&mut block.tags, &mut block.people] {
            for v in list.iter_mut() {
                if let Some(k) = known_tags.iter().chain(&known_people).find(|k| k.to_lowercase() == *v) {
                    *v = k.clone();
                }
            }
        }
        Self { block, editing, tag_input: String::new(), person_input: String::new(), known_tags, known_people }
    }

    /// Le bloc vient d'être écrit (menu « / ») : le bouton dit « Insérer », et Annuler le garde tel quel.
    pub(crate) fn inserted(mut self) -> Self {
        self.editing = false;
        self
    }

    /// `None` : toujours ouverte ; `Some(None)` : annulée ; `Some(Some(bloc))` : à écrire.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Option<ListBlock>> {
        let mut answer = None;
        let b = &mut self.block;
        let title = match b.kind {
            ListBlockKind::Todo => "Bloc de tâches à faire",
            ListBlockKind::Done => "Bloc de tâches terminées",
            ListBlockKind::Mention => "Bloc de mentions",
        };
        let modal = egui::Modal::new(egui::Id::unique("list-block")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(title);
            ui.add_space(10.0);
            egui::Grid::new("list-block-grid").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label("Liste");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut b.kind, ListBlockKind::Todo, "À faire");
                    ui.selectable_value(&mut b.kind, ListBlockKind::Done, "Terminées");
                    ui.selectable_value(&mut b.kind, ListBlockKind::Mention, "Mentions");
                });
                ui.end_row();
                if b.kind == ListBlockKind::Mention {
                    ui.label("Mentions");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut b.scope, MentionScope::All, "Toutes");
                        ui.selectable_value(&mut b.scope, MentionScope::Tasks, "Dans les tâches");
                        ui.selectable_value(&mut b.scope, MentionScope::Todo, "Ouvertes");
                        ui.selectable_value(&mut b.scope, MentionScope::Done, "Terminées");
                    });
                    ui.end_row();
                }
                ui.label("Portée");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut b.local, false, "Tout le document");
                    ui.selectable_value(&mut b.local, true, "Cette section");
                });
                ui.end_row();
            });
            ui.add_space(12.0);
            chips(ui, "Étiquettes", "#", &self.known_tags, &mut b.tags, &mut self.tag_input, "travail");
            ui.add_space(10.0);
            chips(ui, "Personnes", "@", &self.known_people, &mut b.people, &mut self.person_input, "Léa Martin");
            ui.add_space(4.0);
            ui.label(RichText::new("Si plusieurs sont choisies, il les faut toutes.").weak().small());
            ui.add_space(12.0);
            egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(b.to_line()).monospace());
            });
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = if self.editing { "Modifier" } else { "Insérer" };
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
                if ui.add(Button::new(ok).fill(ui.visuals().selection.bg_fill)).clicked() || enter {
                    answer = Some(Some(b.clone()));
                }
                if ui.button("Annuler").clicked() {
                    answer = Some(None);
                }
            });
        });
        if answer.is_none() && modal.should_close() {
            answer = Some(None);
        }
        answer
    }
}

/// Une rangée de pastilles à cocher (les valeurs du document et celles déjà choisies), et un champ pour en ajouter.
fn chips(ui: &mut egui::Ui, label: &str, sigil: &str, known: &[String], chosen: &mut Vec<String>, input: &mut String, hint: &str) {
    ui.label(RichText::new(label).strong());
    ui.add_space(4.0);
    let mut all: Vec<String> = known.to_vec();
    for c in chosen.iter() {
        push_unique(&mut all, c);
    }
    ui.horizontal_wrapped(|ui| {
        for v in &all {
            if ui.selectable_label(has(chosen, v), format!("{sigil}{v}")).clicked() {
                toggle(chosen, v);
            }
        }
        let field = ui.add(egui::TextEdit::singleline(input).hint_text(format!("{sigil}{hint}")).desired_width(130.0));
        let add = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (add || ui.small_button("Ajouter").clicked()) && !input.trim().is_empty() {
            let v = input.trim().trim_start_matches(sigil).to_string();
            if !has(chosen, &v) {
                chosen.push(v);
            }
            input.clear();
            if add {
                field.request_focus();
            }
        }
    });
}

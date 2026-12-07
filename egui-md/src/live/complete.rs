//! Menu de complétion sous le caret : liens wiki après `[[` (suggestions de l'hôte). Le même menu
//! sert au menu `/` et aux émojis `:nom`. ↑ / ↓ : choix ; Entrée / Tab : insérer ; Échap : fermer.

use egui::{Area, Frame, Id, Key, Order, Pos2, RichText, Ui};

/// Un choix : libellé affiché, texte qui remplace la requête.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub insert: String,
    /// détail affiché à droite (description)
    pub detail: String,
}

/// Menu ouvert : la requête va de `start` au caret.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub start: usize,
    pub items: Vec<Item>,
    pub sel: usize,
}

/// Requête de lien wiki : `[[` sur la ligne du caret, sans `]]` ni `|` ni `#` fermant avant le caret.
pub fn wiki_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let ls = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[ls..caret];
    let open = line.rfind("[[")?;
    let q = &line[open + 2..];
    if q.contains("]]") || q.contains('|') {
        return None;
    }
    Some((ls + open + 2, q.to_string()))
}

pub enum Action {
    None,
    Accept(usize),
    Close,
}

/// Touches du menu (consommées s'il est ouvert).
pub fn keys(ui: &Ui, m: &mut Menu) -> Action {
    let n = m.items.len();
    if n == 0 {
        return Action::None;
    }
    let mut act = Action::None;
    ui.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) {
            m.sel = (m.sel + 1) % n;
        } else if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) {
            m.sel = (m.sel + n - 1) % n;
        } else if i.consume_key(egui::Modifiers::NONE, Key::Enter) || i.consume_key(egui::Modifiers::NONE, Key::Tab) {
            act = Action::Accept(m.sel);
        } else if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
            act = Action::Close;
        }
    });
    act
}

/// Dessine le menu sous `at` (écran) ; renvoie le choix cliqué.
pub fn show(ui: &Ui, id: Id, at: Pos2, m: &Menu) -> Option<usize> {
    let mut picked = None;
    Area::new(id).order(Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(180.0);
            for (k, it) in m.items.iter().enumerate().take(12) {
                ui.horizontal(|ui| {
                    let r = ui.selectable_label(k == m.sel, &it.label);
                    if !it.detail.is_empty() {
                        ui.label(RichText::new(&it.detail).weak().small());
                    }
                    if r.clicked() {
                        picked = Some(k);
                    }
                });
            }
        });
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiki_queries() {
        assert_eq!(wiki_query("voir [[Aut", 10), Some((7, "Aut".into())));
        assert_eq!(wiki_query("voir [[A]] b", 12), None);
        assert_eq!(wiki_query("[[A|alias", 9), None);
        assert_eq!(wiki_query("[[\nb", 4), None);
    }
}

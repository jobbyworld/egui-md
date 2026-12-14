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

/// Requête de mention : `@` qui ouvre un mot (début, espace, `(`…) sur la ligne du caret, suivi de caractères de
/// nom (`@jo`), ou `@[` sans `]` ni `:` avant le caret (`@[Jean D`). Début : l'octet du `@`.
pub fn mention_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let ls = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[ls..caret];
    let at = line.rfind('@')?;
    let prev = line[..at].chars().next_back();
    if !prev.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '"' | '\'' | '«' | '“' | '*' | '_' | '~')) {
        return None;
    }
    let q = &line[at + 1..];
    if let Some(inner) = q.strip_prefix('[') {
        if inner.contains([']', ':', '[']) {
            return None;
        }
        return Some((ls + at, inner.to_string()));
    }
    if !q.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) || q.chars().next().is_some_and(|c| !c.is_alphabetic()) {
        return None;
    }
    Some((ls + at, q.to_string()))
}

/// Texte d'une mention : `@nom`, ou `@[nom composé]` quand le nom a des espaces ou d'autres caractères.
pub fn mention_text(name: &str) -> String {
    let simple = name.chars().next().is_some_and(char::is_alphabetic) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) && !name.ends_with(['.', '-']);
    if simple { format!("@{name}") } else { format!("@[{name}]") }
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

/// Résultat du dessin du menu.
pub struct Shown {
    /// ligne choisie (clic)
    pub picked: Option<usize>,
    /// ligne survolée par la souris : elle devient la ligne active
    pub hovered: Option<usize>,
    /// rectangle du menu à l'écran
    pub rect: egui::Rect,
}

/// Dessine le menu sous `below` (écran), ou au-dessus (`above_y`) quand la place manque ; défile quand il est long.
pub fn show(ui: &Ui, id: Id, below: Pos2, above_y: f32, m: &Menu) -> Shown {
    let mut picked = None;
    let mut hovered = None;
    let screen = ui.ctx().content_rect();
    let want = (m.items.len() as f32 * 24.0 + 12.0).min(320.0);
    let space_below = screen.max.y - below.y - 8.0;
    let space_above = above_y - screen.min.y - 8.0;
    let up = space_below < want && space_above > space_below;
    let max_h = (if up { space_above } else { space_below }).clamp(60.0, 320.0);
    let sel_key = id.with("last_sel");
    let moved = ui.ctx().data_mut(|d| {
        let last = d.get_temp::<usize>(sel_key);
        d.insert_temp(sel_key, m.sel);
        last != Some(m.sel)
    });
    let area = Area::new(id).order(Order::Foreground).constrain(true);
    let area = if up { area.pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(Pos2::new(below.x, above_y)) } else { area.fixed_pos(below) };
    let r = area.show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(200.0);
            // barre de défilement qui prend sa place à droite (sinon elle flotte sur le texte)
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([true, true]).show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (k, it) in m.items.iter().enumerate() {
                        let text = if it.detail.is_empty() { it.label.clone() } else { format!("{}   {}", it.label, it.detail) };
                        // toute la largeur de la ligne est cliquable
                        let r = ui.selectable_label(k == m.sel, text);
                        if r.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            hovered = Some(k);
                        }
                        if k == m.sel && moved {
                            r.scroll_to_me(None);
                        }
                        // à l'appui : au relâchement, l'éditeur aurait déjà perdu le focus (et le menu avec)
                        if r.clicked() || (r.hovered() && ui.input(|i| i.pointer.primary_pressed())) {
                            picked = Some(k);
                        }
                    }
                });
            });
        });
    });
    Shown { picked, hovered, rect: r.response.rect }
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

//! Recherche / remplacement dans tout le texte (Cmd+F) : occurrences surlignées, Entrée / Cmd+G :
//! suivante, Maj : précédente, Échap : fermer. « Tout remplacer » = une seule transaction (un pas
//! d'annulation).

use std::ops::Range;

use egui::{Id, Key, Modifiers, RichText, TextEdit, Ui};

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub replace: String,
    pub case: bool,
    /// occurrence courante
    pub cur: usize,
    /// donner le focus au champ de recherche à la prochaine frame
    pub focus: bool,
}

/// Occurrences de `q` dans `text` (sans chevauchement), sensibles à la casse ou non.
pub fn matches(text: &str, q: &str, case: bool) -> Vec<Range<usize>> {
    if q.is_empty() {
        return vec![];
    }
    if case {
        return text.match_indices(q).map(|(i, m)| i..i + m.len()).collect();
    }
    // insensible à la casse : comparaison caractère par caractère (les longueurs en octets peuvent différer)
    let ql: Vec<char> = q.chars().flat_map(char::to_lowercase).collect();
    let mut out = vec![];
    let idx: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < idx.len() {
        let mut k = 0;
        let mut j = i;
        while j < idx.len() && k < ql.len() {
            let lower: Vec<char> = idx[j].1.to_lowercase().collect();
            if ql[k..].starts_with(&lower) {
                k += lower.len();
                j += 1;
            } else {
                break;
            }
        }
        if k == ql.len() {
            let end = idx.get(j).map_or(text.len(), |x| x.0);
            out.push(idx[i].0..end);
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

pub enum Cmd {
    None,
    /// aller à l'occurrence (indice)
    Go(usize),
    ReplaceOne,
    ReplaceAll,
    Close,
}

/// Barre de recherche ; renvoie l'action demandée.
pub fn bar(ui: &mut Ui, s: &mut Search, n: usize, id: Id) -> Cmd {
    let mut cmd = Cmd::None;
    ui.horizontal_wrapped(|ui| {
        let qid = id.with("query");
        let r = ui.add(TextEdit::singleline(&mut s.query).id(qid).hint_text("Rechercher").desired_width(200.0));
        crate::a11y::label(ui.ctx(), qid, "Rechercher");
        if s.focus {
            r.request_focus();
            s.focus = false;
        }
        if r.changed() {
            s.cur = 0;
            cmd = Cmd::Go(0);
        }
        let shift = ui.input(|i| i.modifiers.shift);
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            if n > 0 {
                s.cur = if shift { (s.cur + n - 1) % n } else { (s.cur + 1) % n };
                cmd = Cmd::Go(s.cur);
            }
            r.request_focus();
        }
        if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            cmd = Cmd::Close;
        }
        ui.label(RichText::new(if n == 0 { "0".to_string() } else { format!("{}/{n}", s.cur.min(n - 1) + 1) }).weak());
        if ui.small_button("▲").on_hover_text("Précédente (Maj+Entrée)").clicked() && n > 0 {
            s.cur = (s.cur + n - 1) % n;
            cmd = Cmd::Go(s.cur);
        }
        if ui.small_button("▼").on_hover_text("Suivante (Entrée, Cmd+G)").clicked() && n > 0 {
            s.cur = (s.cur + 1) % n;
            cmd = Cmd::Go(s.cur);
        }
        if ui.toggle_value(&mut s.case, "Aa").on_hover_text("Respecter la casse").changed() {
            s.cur = 0;
            cmd = Cmd::Go(0);
        }
        let rid = id.with("replace");
        ui.add(TextEdit::singleline(&mut s.replace).id(rid).hint_text("Remplacer par").desired_width(160.0));
        crate::a11y::label(ui.ctx(), rid, "Remplacer par");
        if ui.button("Remplacer").clicked() && n > 0 {
            cmd = Cmd::ReplaceOne;
        }
        if ui.button("Tout remplacer").clicked() && n > 0 {
            cmd = Cmd::ReplaceAll;
        }
        if ui.small_button("✕").on_hover_text("Fermer (Échap)").clicked() {
            cmd = Cmd::Close;
        }
    });
    // Cmd+G / Cmd+Maj+G : suivante / précédente, où que soit le focus
    let (next, prev) = ui.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key::G), i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G)));
    if n > 0 && (next || prev) {
        s.cur = if prev { (s.cur + n - 1) % n } else { (s.cur + 1) % n };
        cmd = Cmd::Go(s.cur);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_matches() {
        assert_eq!(matches("Été été ÉTÉ", "été", false), vec![0..5, 6..11, 12..17]);
        assert_eq!(matches("Été été", "été", true), vec![6..11]);
        assert_eq!(matches("aaa", "aa", false), vec![0..2]);
    }
}

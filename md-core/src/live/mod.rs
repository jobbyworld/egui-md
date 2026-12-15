//! Modèle de l'éditeur WYSIWYG (Typora / Obsidian) : un seul texte Markdown, une sélection en octets,
//! des transactions (listes de changements) et un historique par changements inverses.
//!
//! Le texte reste une `String` : un `replace_range` sur 1 Mo coûte quelques dizaines de µs, et
//! pulldown-cmark comme la mise en page travaillent sur des `&str` contigus (une rope imposerait des copies).

pub mod blocks;
pub mod commands;
pub mod dates;
pub mod syntax;
pub mod taskdraft;
pub mod tasks;

use std::ops::Range;

/// Sélection en octets dans la source : `anchor` = point fixe, `head` = caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
}

impl Sel {
    pub fn caret(p: usize) -> Self {
        Sel { anchor: p, head: p }
    }
    pub fn new(anchor: usize, head: usize) -> Self {
        Sel { anchor, head }
    }
    pub fn min(&self) -> usize {
        self.anchor.min(self.head)
    }
    pub fn max(&self) -> usize {
        self.anchor.max(self.head)
    }
    pub fn range(&self) -> Range<usize> {
        self.min()..self.max()
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
    /// La sélection touche `[a, b]` (bornes incluses : un caret collé à l'élément le révèle).
    pub fn touches(&self, a: usize, b: usize) -> bool {
        self.min() <= b && self.max() >= a
    }
    /// Sélection reportée à travers des changements.
    pub fn map(&self, changes: &[Change]) -> Sel {
        Sel { anchor: map_pos(self.anchor, changes), head: map_pos(self.head, changes) }
    }
}

/// Remplacement de `range` (coordonnées du texte AVANT la transaction) par `insert`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub range: Range<usize>,
    pub insert: String,
}

impl Change {
    pub fn new(range: Range<usize>, insert: impl Into<String>) -> Self {
        Change { range, insert: insert.into() }
    }
}

/// Position `p` après les changements (triés, disjoints) ; une position dans une plage remplacée va à sa fin.
pub fn map_pos(p: usize, changes: &[Change]) -> usize {
    let mut delta: isize = 0;
    for c in changes {
        if c.range.end <= p {
            delta += c.insert.len() as isize - c.range.len() as isize;
        } else if c.range.start < p {
            return (c.range.start as isize + delta) as usize + c.insert.len();
        } else {
            break;
        }
    }
    (p as isize + delta) as usize
}

/// Nature d'une modification, pour regrouper les pas d'annulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// frappe : les frappes contiguës et rapprochées forment un pas
    Typing,
    /// retour arrière / suppr. caractère par caractère
    Delete,
    /// composition IME : toute la composition forme un pas
    Ime,
    /// réécriture répétée d'un même bloc (cellule de table) : les réécritures rapprochées forment un pas
    Block,
    Other,
}

struct Step {
    /// changements inverses, en coordonnées du texte APRÈS la transaction
    inverse: Vec<Change>,
    sel_before: Sel,
    sel_after: Sel,
    kind: EditKind,
    time: f64,
}

#[derive(Default)]
pub struct Doc {
    pub text: String,
    pub sel: Sel,
    /// incrémenté à chaque modification du texte (clé des caches)
    pub version: u64,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// interdit de fusionner la prochaine modification avec le pas précédent
    sealed: bool,
}

const MAX_UNDO: usize = 1000;
const GROUP_DELAY: f64 = 1.0;

impl Doc {
    pub fn new(text: &str) -> Self {
        Doc { text: text.to_string(), ..Default::default() }
    }

    /// Applique les changements (triés, disjoints, en coordonnées actuelles). `sel` : sélection après
    /// (sinon : sélection reportée).
    pub fn apply(&mut self, changes: Vec<Change>, sel: Option<Sel>, kind: EditKind, now: f64) {
        if changes.is_empty() {
            return;
        }
        debug_assert!(changes.windows(2).all(|w| w[0].range.end <= w[1].range.start));
        let sel_before = self.sel;
        let sel_after = sel.unwrap_or_else(|| self.sel.map(&changes));
        // inverses en coordonnées après
        let mut inverse = Vec::with_capacity(changes.len());
        let mut delta: isize = 0;
        for c in &changes {
            let start = (c.range.start as isize + delta) as usize;
            inverse.push(Change { range: start..start + c.insert.len(), insert: self.text[c.range.clone()].to_string() });
            delta += c.insert.len() as isize - c.range.len() as isize;
        }
        for c in changes.iter().rev() {
            self.text.replace_range(c.range.clone(), &c.insert);
        }
        self.sel = sel_after;
        self.version += 1;
        self.redo.clear();
        if !self.merge(&inverse, kind, now, sel_after) {
            self.undo.push(Step { inverse, sel_before, sel_after, kind, time: now });
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        self.sealed = false;
    }

    /// Fusionne un changement unique dans le pas précédent s'il le prolonge (frappe, effacement, IME).
    fn merge(&mut self, inv: &[Change], kind: EditKind, now: f64, sel_after: Sel) -> bool {
        if self.sealed || kind == EditKind::Other || inv.len() != 1 {
            return false;
        }
        let Some(top) = self.undo.last_mut() else { return false };
        if top.kind != kind || top.inverse.len() != 1 || (kind != EditKind::Ime && now - top.time > GROUP_DELAY) {
            return false;
        }
        let (p, n) = (&top.inverse[0], &inv[0]);
        // n.range = texte inséré par le nouveau changement ; n.insert = texte qu'il a retiré
        let removed = n.insert.as_str();
        let merged = match kind {
            // frappe : insertion collée à la fin de la précédente, sans newline
            EditKind::Typing
                if removed.is_empty()
                    && n.range.start == p.range.end
                    && !self.text[p.range.start..n.range.end].contains('\n') =>
            {
                Change { range: p.range.start..n.range.end, insert: p.insert.clone() }
            }
            // IME : la préédition remplace le texte inséré par le pas précédent
            EditKind::Ime | EditKind::Block if n.range.start == p.range.start && removed.len() == p.range.len() => {
                Change { range: n.range.clone(), insert: p.insert.clone() }
            }
            // retour arrière : on efface juste avant ; suppr. : juste au même endroit
            EditKind::Delete if n.range.is_empty() && p.range.is_empty() && n.range.start + removed.len() == p.range.start => {
                Change { range: n.range.clone(), insert: format!("{removed}{}", p.insert) }
            }
            EditKind::Delete if n.range.is_empty() && p.range.is_empty() && n.range.start == p.range.start => {
                Change { range: n.range.clone(), insert: format!("{}{removed}", p.insert) }
            }
            _ => return false,
        };
        top.inverse = vec![merged];
        top.sel_after = sel_after;
        top.time = now;
        true
    }

    /// Un seul changement ; caret après le texte inséré.
    pub fn edit(&mut self, r: Range<usize>, s: &str, kind: EditKind, now: f64) {
        let p = r.start + s.len();
        self.apply(vec![Change::new(r, s)], Some(Sel::caret(p)), kind, now);
    }

    /// Remplace la sélection.
    pub fn insert(&mut self, s: &str, kind: EditKind, now: f64) {
        let r = self.sel.range();
        let kind = if r.is_empty() || kind == EditKind::Ime { kind } else { EditKind::Other };
        self.edit(r, s, kind, now);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else { return false };
        let redo = self.revert(step);
        self.redo.push(redo);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else { return false };
        let undo = self.revert(step);
        self.undo.push(undo);
        true
    }

    /// Applique les inverses d'un pas et renvoie le pas qui le défait.
    fn revert(&mut self, step: Step) -> Step {
        let mut inverse = Vec::with_capacity(step.inverse.len());
        let mut delta: isize = 0;
        for c in &step.inverse {
            let start = (c.range.start as isize + delta) as usize;
            inverse.push(Change { range: start..start + c.insert.len(), insert: self.text[c.range.clone()].to_string() });
            delta += c.insert.len() as isize - c.range.len() as isize;
        }
        for c in step.inverse.iter().rev() {
            self.text.replace_range(c.range.clone(), &c.insert);
        }
        self.sel = step.sel_before;
        self.version += 1;
        self.sealed = true;
        Step { inverse, sel_before: step.sel_after, sel_after: step.sel_before, kind: step.kind, time: step.time }
    }

    /// Coupe le regroupement (après un déplacement du caret, un clic…).
    pub fn break_group(&mut self) {
        self.sealed = true;
    }

    pub fn selected(&self) -> &str {
        &self.text[self.sel.range()]
    }

    pub fn set_sel(&mut self, sel: Sel) {
        if sel != self.sel {
            self.sel = sel;
            self.sealed = true;
        }
    }

    pub fn line_start(&self, p: usize) -> usize {
        self.text[..p].rfind('\n').map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, p: usize) -> usize {
        self.text[p..].find('\n').map_or(self.text.len(), |i| p + i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_grouped_newline_splits() {
        let mut d = Doc::new("");
        for (i, c) in "abc".chars().enumerate() {
            d.insert(&c.to_string(), EditKind::Typing, i as f64 * 0.1);
        }
        d.insert("\n", EditKind::Typing, 0.4);
        d.insert("d", EditKind::Typing, 0.5);
        assert_eq!(d.text, "abc\nd");
        d.undo();
        assert_eq!(d.text, "abc\n");
        d.undo();
        assert_eq!(d.text, "abc");
        d.undo();
        assert_eq!(d.text, "");
        d.redo();
        d.redo();
        assert_eq!(d.text, "abc\n");
    }

    #[test]
    fn backspaces_are_grouped() {
        let mut d = Doc::new("abcdef");
        d.sel = Sel::caret(6);
        for (i, p) in [6, 5, 4].into_iter().enumerate() {
            d.edit(p - 1..p, "", EditKind::Delete, i as f64 * 0.1);
        }
        assert_eq!(d.text, "abc");
        d.undo();
        assert_eq!((d.text.as_str(), d.sel), ("abcdef", Sel::caret(6)));
    }

    #[test]
    fn ime_composition_is_one_step() {
        let mut d = Doc::new("caf");
        d.sel = Sel::caret(3);
        d.edit(3..3, "´", EditKind::Ime, 0.0);
        d.edit(3..5, "é", EditKind::Ime, 5.0);
        assert_eq!(d.text, "café");
        d.undo();
        assert_eq!(d.text, "caf");
    }

    #[test]
    fn block_rewrites_are_grouped() {
        let mut d = Doc::new("x\n|a|\ny");
        d.edit(2..5, "| ab |", EditKind::Block, 0.0);
        d.edit(2..8, "| abc |", EditKind::Block, 0.3);
        assert_eq!(d.text, "x\n| abc |\ny");
        d.undo();
        assert_eq!(d.text, "x\n|a|\ny");
    }

    #[test]
    fn multi_change_transaction_undoes_at_once() {
        let mut d = Doc::new("a\nb\nc");
        d.apply(vec![Change::new(0..0, "- "), Change::new(2..2, "- "), Change::new(4..4, "- ")], None, EditKind::Other, 0.0);
        assert_eq!(d.text, "- a\n- b\n- c");
        d.undo();
        assert_eq!(d.text, "a\nb\nc");
        d.redo();
        assert_eq!(d.text, "- a\n- b\n- c");
    }

    #[test]
    fn map_positions() {
        let ch = [Change::new(2..4, "xyz")];
        assert_eq!(map_pos(1, &ch), 1);
        assert_eq!(map_pos(3, &ch), 5);
        assert_eq!(map_pos(4, &ch), 5);
        assert_eq!(map_pos(6, &ch), 7);
        // insertion au caret : le caret passe après
        assert_eq!(map_pos(2, &[Change::new(2..2, "ab")]), 4);
    }

    use proptest::prelude::*;

    proptest! {
        /// Modifications aléatoires puis tout annuler = texte d'origine ; tout rétablir = texte final.
        #[test]
        fn undo_redo_roundtrip(src in "[a-c\n é]{0,30}", ops in proptest::collection::vec((0usize..40, 0usize..5, "[x\nà]{0,3}", 0u8..4, 0u8..10), 1..25)) {
            let mut d = Doc::new(&src);
            let mut t = 0.0;
            for (a, len, ins, kind, dt) in ops {
                let n = d.text.len();
                let mut a = a.min(n);
                while !d.text.is_char_boundary(a) { a -= 1; }
                let mut b = (a + len).min(n);
                while !d.text.is_char_boundary(b) { b += 1; }
                let kind = [EditKind::Typing, EditKind::Delete, EditKind::Ime, EditKind::Other][kind as usize];
                t += dt as f64 * 0.2;
                d.sel = Sel::caret(a);
                d.edit(a..b, &ins, kind, t);
            }
            let end = d.text.clone();
            while d.undo() {}
            prop_assert_eq!(&d.text, &src);
            while d.redo() {}
            prop_assert_eq!(&d.text, &end);
        }
    }
}

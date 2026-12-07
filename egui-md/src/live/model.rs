//! Modèle de l'éditeur WYSIWYG : un seul texte Markdown, une sélection en octets, l'historique.
//! Aucune dépendance à egui (testable seul).

use std::ops::Range;

/// Sélection en octets dans la source : `anchor` = point fixe, `head` = caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
}

impl Sel {
    pub fn caret(p: usize) -> Self {
        Sel { anchor: p, head: p }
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// Frappe : les frappes contiguës et rapprochées forment un seul pas d'annulation.
    Typing,
    Other,
}

#[derive(Clone)]
struct Snap {
    text: String,
    sel: Sel,
}

#[derive(Default)]
pub struct Doc {
    pub text: String,
    pub sel: Sel,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// (type, instant, fin de la dernière insertion) pour le groupage des frappes
    last: Option<(EditKind, f64, usize)>,
}

impl Doc {
    pub fn new(text: &str) -> Self {
        Doc { text: text.to_string(), ..Default::default() }
    }

    /// Remplace `r` par `s` ; le caret se place après le texte inséré.
    pub fn edit(&mut self, r: Range<usize>, s: &str, kind: EditKind, now: f64) {
        let merge = matches!(self.last, Some((EditKind::Typing, t, end))
            if kind == EditKind::Typing && now - t < 1.0 && end == r.start && r.is_empty() && !s.contains('\n'));
        if !merge {
            self.undo.push(Snap { text: self.text.clone(), sel: self.sel });
            if self.undo.len() > 500 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.text.replace_range(r.clone(), s);
        let end = r.start + s.len();
        self.sel = Sel::caret(end);
        self.last = Some((kind, now, end));
    }

    /// Remplace la sélection.
    pub fn insert(&mut self, s: &str, kind: EditKind, now: f64) {
        let r = self.sel.range();
        let kind = if r.is_empty() { kind } else { EditKind::Other };
        self.edit(r, s, kind, now);
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(Snap { text: std::mem::take(&mut self.text), sel: self.sel });
        self.text = s.text;
        self.sel = s.sel;
        self.last = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(Snap { text: std::mem::take(&mut self.text), sel: self.sel });
        self.text = s.text;
        self.sel = s.sel;
        self.last = None;
        true
    }

    /// Coupe le groupage des frappes (après un déplacement du caret).
    pub fn break_group(&mut self) {
        self.last = None;
    }

    pub fn selected(&self) -> &str {
        &self.text[self.sel.range()]
    }

    pub fn line_start(&self, p: usize) -> usize {
        self.text[..p].rfind('\n').map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, p: usize) -> usize {
        self.text[p..].find('\n').map_or(self.text.len(), |i| p + i)
    }

    /// Entoure la sélection de `m` (ou retire `m` s'il l'entoure déjà).
    pub fn toggle_wrap(&mut self, m: &str, now: f64) {
        let (a, b) = (self.sel.min(), self.sel.max());
        let n = m.len();
        if a >= n && self.text[..a].ends_with(m) && self.text[b..].starts_with(m) {
            self.edit(b..b + n, "", EditKind::Other, now);
            self.text.replace_range(a - n..a, "");
            self.sel = Sel { anchor: a - n, head: b - n };
            return;
        }
        let inner = self.text[a..b].to_string();
        self.edit(a..b, &format!("{m}{inner}{m}"), EditKind::Other, now);
        self.sel = Sel { anchor: a + n, head: b + n };
    }
}

pub fn prev_char(s: &str, p: usize) -> usize {
    s[..p].char_indices().next_back().map_or(0, |(i, _)| i)
}

pub fn next_char(s: &str, p: usize) -> usize {
    s[p..].chars().next().map_or(p, |c| p + c.len_utf8())
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn word_left(s: &str, p: usize) -> usize {
    let mut it = s[..p].char_indices().rev().peekable();
    while let Some(&(_, c)) = it.peek() {
        if is_word(c) {
            break;
        }
        it.next();
    }
    let mut out = p;
    for (i, c) in it {
        if !is_word(c) {
            break;
        }
        out = i;
    }
    if out == p { prev_char(s, p) } else { out }
}

pub fn word_right(s: &str, p: usize) -> usize {
    let mut i = p;
    let mut seen = false;
    for c in s[p..].chars() {
        if is_word(c) {
            seen = true;
        } else if seen {
            break;
        }
        i += c.len_utf8();
    }
    i
}

/// Mot autour de `p` (double-clic).
pub fn word_at(s: &str, p: usize) -> Range<usize> {
    let a = s[..p].char_indices().rev().take_while(|&(_, c)| is_word(c)).last().map_or(p, |(i, _)| i);
    let b = p + s[p..].chars().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
    if a == b { p..next_char(s, p) } else { a..b }
}

// ---------------------------------------------------------------------------------------------
// Classification d'une ligne (préfixes de structure)

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    Bullet(char),
    /// numéro et délimiteur (`.` ou `)`)
    Ordered(u64, char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListPrefix {
    /// colonnes d'indentation avant le marqueur
    pub indent: usize,
    /// octets (relatifs à la ligne) : début de l'indentation, fin du marqueur + espace
    pub start: usize,
    pub marker: Marker,
    /// position relative du `[` d'une tâche et état
    pub task: Option<(usize, bool)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineCls {
    /// profondeur de citation et fin (relative) des `> `
    pub quote: usize,
    pub quote_end: usize,
    pub list: Option<ListPrefix>,
    /// niveau et fin (relative) du marqueur `## `
    pub heading: Option<(u8, usize)>,
    pub rule: bool,
    /// début (relatif) du contenu après les préfixes « gouttière » (citation, liste, tâche)
    pub content: usize,
}

pub fn classify(line: &str) -> LineCls {
    let b = line.as_bytes();
    let mut c = LineCls::default();
    let mut i = 0;
    loop {
        let mut j = i;
        while j < b.len() && j - i < 3 && b[j] == b' ' {
            j += 1;
        }
        if j < b.len() && b[j] == b'>' {
            j += 1;
            if j < b.len() && b[j] == b' ' {
                j += 1;
            }
            i = j;
            c.quote += 1;
        } else {
            break;
        }
    }
    c.quote_end = i;
    c.content = i;
    let rest = &line[i..];
    let t: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    if t.len() >= 3 && t.chars().all(|x| x == t.chars().next().unwrap()) && matches!(t.as_bytes()[0], b'-' | b'*' | b'_') {
        c.rule = true;
        return c;
    }
    let ws = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let cols: usize = rest[..ws].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let r = &rest[ws..];
    let rb = r.as_bytes();
    let mut marker = None;
    if rb.len() >= 2 && matches!(rb[0], b'-' | b'*' | b'+') && rb[1] == b' ' {
        marker = Some((Marker::Bullet(rb[0] as char), 2));
    } else {
        let d = rb.iter().take_while(|x| x.is_ascii_digit()).count();
        if (1..=9).contains(&d) && rb.len() > d + 1 && matches!(rb[d], b'.' | b')') && rb[d + 1] == b' ' {
            marker = Some((Marker::Ordered(r[..d].parse().unwrap_or(1), rb[d] as char), d + 2));
        }
    }
    if let Some((m, len)) = marker {
        let mut end = i + ws + len;
        let mut task = None;
        let after = &line[end..];
        let ab = after.as_bytes();
        if ab.len() >= 3 && ab[0] == b'[' && ab[2] == b']' && matches!(ab[1], b' ' | b'x' | b'X') && (ab.len() == 3 || ab[3] == b' ') {
            task = Some((end, ab[1] != b' '));
            end += if ab.len() > 3 { 4 } else { 3 };
        }
        c.list = Some(ListPrefix { indent: cols, start: i, marker: m, task });
        c.content = end;
        return c;
    }
    if cols <= 3 {
        let h = rb.iter().take_while(|&&x| x == b'#').count();
        if (1..=6).contains(&h) && rb.len() > h && rb[h] == b' ' {
            c.heading = Some((h as u8, i + ws + h + 1));
        }
    }
    c
}

/// Ligne de fence (```` ``` ```` ou `~~~`) : (caractère, longueur).
pub fn fence(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start();
    let ch = t.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let n = t.chars().take_while(|&c| c == ch).count();
    (n >= 3).then_some((ch, n))
}

/// Numéro affiché de chaque ligne de liste ordonnée (règle CommonMark : seul le 1er numéro compte,
/// les items suivants de la même liste valent n+1, n+2… quel que soit le numéro écrit).
pub fn list_numbers(text: &str) -> Vec<Option<u64>> {
    // pile des listes ouvertes : (citation, indentation, délimiteur ou None pour une liste à puces, prochain numéro)
    let mut stack: Vec<(usize, usize, Option<char>, u64)> = vec![];
    let mut out = vec![];
    let mut fenced: Option<(char, usize)> = None;
    for line in text.split('\n') {
        if let Some((ch, n)) = fenced {
            if fence(line).is_some_and(|(c, m)| c == ch && m >= n) {
                fenced = None;
            }
            out.push(None);
            continue;
        }
        if let Some(f) = fence(line) {
            fenced = Some(f);
            if !line.starts_with([' ', '\t']) {
                stack.clear();
            }
            out.push(None);
            continue;
        }
        let c = classify(line);
        let rest = &line[c.quote_end..];
        if rest.trim().is_empty() {
            out.push(None); // ligne vide : la liste continue (liste « lâche »)
            continue;
        }
        stack.retain(|e| e.0 == c.quote);
        match &c.list {
            Some(l) => {
                stack.retain(|e| e.1 <= l.indent);
                let delim = match l.marker {
                    Marker::Ordered(_, d) => Some(d),
                    Marker::Bullet(_) => None,
                };
                let same = stack.last().is_some_and(|e| e.1 == l.indent && e.2 == delim);
                if !same {
                    if stack.last().is_some_and(|e| e.1 == l.indent) {
                        stack.pop();
                    }
                    let start = match l.marker {
                        Marker::Ordered(n, _) => n,
                        Marker::Bullet(_) => 0,
                    };
                    stack.push((c.quote, l.indent, delim, start));
                }
                let top = stack.last_mut().unwrap();
                out.push(delim.map(|_| top.3));
                top.3 += 1;
            }
            None => {
                let cols: usize = rest.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum();
                // un paragraphe non indenté termine les listes ; une ligne indentée reste dans l'item
                stack.retain(|e| e.1 < cols);
                out.push(None);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_lists_are_numbered_from_their_first_number() {
        let n = list_numbers("1. un\n1. deux\n5. trois\n    - puce\n    1. a\n    1. b\n7. quatre\n\n8. cinq\n\nfin\n3. neuf\n");
        assert_eq!(
            n,
            vec![Some(1), Some(2), Some(3), None, Some(1), Some(2), Some(4), None, Some(5), None, None, Some(3), None]
        );
        // un délimiteur différent commence une nouvelle liste
        assert_eq!(list_numbers("1. a\n1) b\n"), vec![Some(1), Some(1), None]);
    }

    #[test]
    fn classify_prefixes() {
        let c = classify("- [x] fait");
        assert_eq!(c.list.as_ref().unwrap().task, Some((2, true)));
        assert_eq!(c.content, 6);
        let c = classify("> > 12. item");
        assert_eq!((c.quote, c.quote_end), (2, 4));
        assert_eq!(c.list.unwrap().marker, Marker::Ordered(12, '.'));
        assert_eq!(classify("## Titre").heading, Some((2, 3)));
        assert!(classify("#Titre").heading.is_none());
        assert!(classify("- - -").rule);
        assert!(classify("*emph*").list.is_none());
        assert_eq!(classify("- [ ]").content, 5);
    }

    #[test]
    fn words() {
        let s = "été, deux mots";
        assert_eq!(word_right(s, 0), "été".len());
        assert_eq!(word_left(s, s.len()), s.len() - 4);
        assert_eq!(word_at(s, 2), 0.."été".len());
    }

    #[test]
    fn undo_groups_typing() {
        let mut d = Doc::new("");
        for (i, c) in "abc".chars().enumerate() {
            d.insert(&c.to_string(), EditKind::Typing, i as f64 * 0.1);
        }
        d.insert("\n", EditKind::Typing, 0.4);
        assert_eq!(d.text, "abc\n");
        d.undo();
        assert_eq!(d.text, "abc");
        d.undo();
        assert_eq!(d.text, "");
        d.redo();
        assert_eq!(d.text, "abc");
    }

    #[test]
    fn wrap_toggle() {
        let mut d = Doc::new("un mot");
        d.sel = Sel { anchor: 3, head: 6 };
        d.toggle_wrap("**", 0.0);
        assert_eq!(d.text, "un **mot**");
        assert_eq!(d.selected(), "mot");
        d.toggle_wrap("**", 1.0);
        assert_eq!(d.text, "un mot");
        assert_eq!(d.selected(), "mot");
    }
}

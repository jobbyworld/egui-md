//! Commandes de mise en forme d'une barre d'outils, sans egui : le type de bloc des lignes sélectionnées (titre,
//! paragraphe, citation, listes), l'insertion d'un bloc (tableau, code, maths, alerte, séparateur), un lien, le
//! retrait de la mise en forme inline, la suppression d'un bloc.

use super::syntax::{MentionScope, inline_spans, parse_mention_line, parse_tasks_line};
use super::{Change, Doc, EditKind, Sel};

/// Type de bloc d'une ligne, tel que la barre d'outils le montre et le change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    Quote,
    Bullet,
    Numbered,
    Task,
}

impl BlockKind {
    /// Libellé français (`Titre 1`, `Paragraphe`, `Liste à puces`…).
    pub fn label(self) -> String {
        match self {
            BlockKind::Paragraph => "Paragraphe".into(),
            BlockKind::Heading(n) => format!("Titre {n}"),
            BlockKind::Quote => "Citation".into(),
            BlockKind::Bullet => "Liste à puces".into(),
            BlockKind::Numbered => "Liste numérotée".into(),
            BlockKind::Task => "Liste de tâches".into(),
        }
    }
}

/// Une ligne coupée en indentation, préfixe de bloc et contenu (octets relatifs à la ligne).
fn split_prefix(line: &str) -> (usize, usize, BlockKind) {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && (rest.len() == hashes || rest.as_bytes()[hashes] == b' ') {
        let end = (hashes + 1).min(rest.len());
        return (indent, indent + end, BlockKind::Heading(hashes as u8));
    }
    if let Some(r) = rest.strip_prefix('>') {
        let n = 1 + usize::from(r.starts_with(' '));
        return (indent, indent + n, BlockKind::Quote);
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(r) = rest.strip_prefix(bullet) {
            let b = r.as_bytes();
            if b.len() >= 3 && b[0] == b'[' && b[2] == b']' && (b.len() == 3 || b[3] == b' ') {
                let n = 2 + 3 + usize::from(b.len() > 3);
                return (indent, indent + n, BlockKind::Task);
            }
            return (indent, indent + 2, BlockKind::Bullet);
        }
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) {
        let r = &rest[digits..];
        if (r.starts_with(". ") || r.starts_with(") ")) || r == "." || r == ")" {
            let n = digits + 1 + usize::from(r.len() > 1);
            return (indent, indent + n, BlockKind::Numbered);
        }
    }
    (indent, indent, BlockKind::Paragraph)
}

/// Le type de bloc de la ligne qui contient `p`.
pub fn block_kind_at(text: &str, p: usize) -> BlockKind {
    let p = p.min(text.len());
    let a = text[..p].rfind('\n').map_or(0, |i| i + 1);
    let b = text[p..].find('\n').map_or(text.len(), |i| p + i);
    split_prefix(&text[a..b]).2
}

/// Les débuts et fins des lignes couvertes par la sélection (une sélection qui finit au début d'une ligne ne la
/// prend pas).
fn selected_lines(d: &Doc) -> Vec<(usize, usize)> {
    let (s, mut e) = (d.sel.min(), d.sel.max());
    if e > s && d.line_start(e) == e {
        e -= 1;
    }
    let mut out = Vec::new();
    let mut a = d.line_start(s);
    loop {
        let b = d.line_end(a);
        out.push((a, b));
        if b >= e || b >= d.text.len() {
            break;
        }
        a = b + 1;
    }
    out
}

/// Donne aux lignes sélectionnées le type `kind` : le préfixe de bloc qu'elles ont est remplacé (l'indentation
/// reste), les listes numérotées sont numérotées 1, 2, 3… Si toutes les lignes ont déjà ce type, elles redeviennent
/// des paragraphes (le bouton bascule). La sélection suit le texte.
pub fn set_block(d: &mut Doc, kind: BlockKind, now: f64) {
    let lines = selected_lines(d);
    let all_same = kind != BlockKind::Paragraph
        && lines.iter().all(|(a, b)| split_prefix(&d.text[*a..*b]).2 == kind);
    let target = if all_same { BlockKind::Paragraph } else { kind };
    let mut changes = Vec::new();
    let mut number = 0;
    for (a, b) in lines {
        let line = &d.text[a..b];
        let (indent, end, _) = split_prefix(line);
        // une ligne vide d'une sélection de plusieurs lignes reste vide
        if line[end..].trim().is_empty() && d.sel.min() != d.sel.max() && kind != BlockKind::Paragraph {
            continue;
        }
        number += 1;
        let prefix = match target {
            BlockKind::Paragraph => String::new(),
            BlockKind::Heading(n) => format!("{} ", "#".repeat(n as usize)),
            BlockKind::Quote => "> ".into(),
            BlockKind::Bullet => "- ".into(),
            BlockKind::Numbered => format!("{number}. "),
            BlockKind::Task => "- [ ] ".into(),
        };
        // un titre n'est pas indenté
        let from = if matches!(target, BlockKind::Heading(_)) { a } else { a + indent };
        if d.text[from..a + end] != prefix {
            changes.push(Change::new(from..a + end, prefix));
        }
    }
    if !changes.is_empty() {
        d.apply(changes, None, EditKind::Other, now);
    }
}

/// Insère un bloc : `snippet` (où `$0` marque le caret) remplace la ligne du caret si elle est vide, sinon il va sous
/// le paragraphe du caret, séparé par une ligne vide.
pub fn insert_block(d: &mut Doc, snippet: &str, now: f64) {
    let (snippet, caret) = match snippet.find("$0") {
        Some(i) => (snippet.replacen("$0", "", 1), i),
        None => (snippet.to_string(), snippet.len()),
    };
    let p = d.sel.max();
    let (a, b) = (d.line_start(p), d.line_end(p));
    if d.text[a..b].trim().is_empty() {
        let body = snippet.strip_suffix('\n').unwrap_or(&snippet).to_string();
        let at = a + caret.min(body.len());
        d.apply(vec![Change::new(a..b, body)], Some(Sel::caret(at)), EditKind::Other, now);
        return;
    }
    // la fin du paragraphe : la dernière ligne non vide qui suit
    let mut end = b;
    while end < d.text.len() {
        let next_end = d.line_end(end + 1);
        if d.text[end + 1..next_end].trim().is_empty() {
            break;
        }
        end = next_end;
    }
    let body = snippet.strip_suffix('\n').unwrap_or(&snippet);
    let insert = format!("\n\n{body}");
    let at = end + 2 + caret.min(body.len());
    d.apply(vec![Change::new(end..end, insert)], Some(Sel::caret(at)), EditKind::Other, now);
}

/// Un lien : la sélection devient `[texte](https://)` avec l'adresse sélectionnée ; sans sélection, `[](https://)`
/// avec le caret dans les crochets.
pub fn insert_link(d: &mut Doc, now: f64) {
    let (a, b) = (d.sel.min(), d.sel.max());
    let text = d.text[a..b].to_string();
    let url = "https://";
    let insert = format!("[{text}]({url})");
    let sel = if text.is_empty() { Sel::caret(a + 1) } else { Sel::new(a + text.len() + 3, a + text.len() + 3 + url.len()) };
    d.apply(vec![Change::new(a..b, insert)], Some(sel), EditKind::Other, now);
}

/// Retire la mise en forme inline (gras, italique, barré, code, surlignage, liens : leur texte reste) de la
/// sélection, ou de la ligne du caret sans sélection.
pub fn clear_inline(d: &mut Doc, now: f64) {
    let (a, b) = if d.sel.is_empty() {
        let p = d.sel.head;
        let (a, b) = (d.line_start(p), d.line_end(p));
        (a + split_prefix(&d.text[a..b]).1, b)
    } else {
        (d.sel.min(), d.sel.max())
    };
    let part = &d.text[a..b];
    let mut marks: Vec<std::ops::Range<usize>> = inline_spans(part).into_iter().flat_map(|s| s.marks).collect();
    marks.sort_by_key(|m| m.start);
    marks.dedup();
    let changes: Vec<Change> = marks.into_iter().filter(|m| !m.is_empty()).map(|m| Change::new(a + m.start..a + m.end, "")).collect();
    if !changes.is_empty() {
        d.apply(changes, None, EditKind::Other, now);
    }
}

/// Supprime le bloc du caret (ses lignes non vides contiguës, ou les lignes sélectionnées) et la ligne vide qui le
/// suit.
pub fn delete_block(d: &mut Doc, now: f64) {
    let (mut a, mut b) = (d.line_start(d.sel.min()), d.line_end(d.sel.max()));
    if d.sel.is_empty() && !d.text[a..b].trim().is_empty() {
        while a > 0 {
            let prev = d.line_start(a - 1);
            if d.text[prev..a - 1].trim().is_empty() {
                break;
            }
            a = prev;
        }
        while b < d.text.len() {
            let next = d.line_end(b + 1);
            if d.text[b + 1..next].trim().is_empty() {
                break;
            }
            b = next;
        }
    }
    // le saut de ligne qui suit, et une ligne vide
    if b < d.text.len() {
        b += 1;
        if d.text[b..].starts_with('\n') {
            b += 1;
        }
    } else {
        a = a.saturating_sub(1);
    }
    d.apply(vec![Change::new(a..b, "")], Some(Sel::caret(a.min(d.text.len()))), EditKind::Other, now);
}

/// Ce que liste un bloc de liste : `[todo]`, `[done]` ou `[mention]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListBlockKind {
    #[default]
    Todo,
    Done,
    Mention,
}

/// Réglages d'un bloc `[todo]` / `[done]` / `[mention]`, pour une fenêtre qui les écrit ou les relit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListBlock {
    pub kind: ListBlockKind,
    /// seulement la section du bloc
    pub local: bool,
    /// étiquettes requises, sans `#`
    pub tags: Vec<String>,
    /// personnes requises, sans `@`
    pub people: Vec<String>,
    /// pour `[mention]` : quelles mentions
    pub scope: MentionScope,
}

impl ListBlock {
    pub fn new(kind: ListBlockKind) -> Self {
        Self { kind, ..Default::default() }
    }

    /// La ligne Markdown du bloc : `[todo local #travail @[Léa Martin]]`.
    pub fn to_line(&self) -> String {
        let mut words = vec![match self.kind {
            ListBlockKind::Todo => "todo",
            ListBlockKind::Done => "done",
            ListBlockKind::Mention => "mention",
        }
        .to_string()];
        if self.local {
            words.push("local".into());
        }
        for t in &self.tags {
            let t = t.trim().trim_start_matches('#');
            if !t.is_empty() && !t.contains(char::is_whitespace) {
                words.push(format!("#{t}"));
            }
        }
        for p in &self.people {
            let p = p.trim().trim_start_matches('@');
            let p = p.strip_prefix('[').and_then(|p| p.strip_suffix(']')).unwrap_or(p).trim();
            if p.is_empty() {
                continue;
            }
            let simple = p.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
            words.push(if simple { format!("@{p}") } else { format!("@[{p}]") });
        }
        if self.kind == ListBlockKind::Mention {
            match self.scope {
                MentionScope::All => {}
                MentionScope::Tasks => words.push("tâches".into()),
                MentionScope::Todo => words.push("todo".into()),
                MentionScope::Done => words.push("done".into()),
            }
        }
        format!("[{}]", words.join(" "))
    }

    /// Relit une ligne de bloc ; `None` si ce n'en est pas un.
    pub fn parse(line: &str) -> Option<Self> {
        if let Some(o) = parse_tasks_line(line) {
            let kind = if o.done { ListBlockKind::Done } else { ListBlockKind::Todo };
            return Some(Self { kind, local: o.local, tags: o.tags, people: o.people, scope: MentionScope::All });
        }
        let o = parse_mention_line(line)?;
        Some(Self { kind: ListBlockKind::Mention, local: o.local, tags: o.tags, people: o.people, scope: o.scope })
    }
}

/// Le bloc de liste de la ligne du caret, s'il y en a un.
pub fn list_block_at(text: &str, p: usize) -> Option<ListBlock> {
    let p = p.min(text.len());
    let a = text[..p].rfind('\n').map_or(0, |i| i + 1);
    let b = text[p..].find('\n').map_or(text.len(), |i| p + i);
    ListBlock::parse(&text[a..b])
}

/// Écrit le bloc : remplace celui de la ligne du caret, sinon l'insère comme [`insert_block`].
pub fn set_list_block(d: &mut Doc, block: &ListBlock, now: f64) {
    let line = block.to_line();
    let p = d.sel.max();
    let (a, b) = (d.line_start(p), d.line_end(p));
    if ListBlock::parse(&d.text[a..b]).is_some() {
        let at = a + line.len();
        d.apply(vec![Change::new(a..b, line)], Some(Sel::caret(at)), EditKind::Other, now);
    } else {
        insert_block(d, &format!("{line}\n$0"), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str, a: usize, b: usize) -> Doc {
        let mut d = Doc::new(text);
        d.set_sel(Sel::new(a, b));
        d
    }

    #[test]
    fn a_line_tells_its_block() {
        assert_eq!(block_kind_at("## Titre", 3), BlockKind::Heading(2));
        assert_eq!(block_kind_at("texte\n- [x] fait", 8), BlockKind::Task);
        assert_eq!(block_kind_at("  - point", 0), BlockKind::Bullet);
        assert_eq!(block_kind_at("12. douze", 0), BlockKind::Numbered);
        assert_eq!(block_kind_at("> cité", 0), BlockKind::Quote);
        assert_eq!(block_kind_at("#hashtag", 0), BlockKind::Paragraph);
    }

    #[test]
    fn a_block_kind_replaces_the_prefix_and_toggles_back() {
        let mut d = doc("## Titre", 4, 4);
        set_block(&mut d, BlockKind::Heading(1), 0.0);
        assert_eq!(d.text, "# Titre");
        set_block(&mut d, BlockKind::Heading(1), 0.0);
        assert_eq!(d.text, "Titre");
        let mut d = doc("un\ndeux\n- trois", 0, 14);
        set_block(&mut d, BlockKind::Numbered, 0.0);
        assert_eq!(d.text, "1. un\n2. deux\n3. trois");
        set_block(&mut d, BlockKind::Task, 0.0);
        assert_eq!(d.text, "- [ ] un\n- [ ] deux\n- [ ] trois");
        let mut d = doc("  - point", 5, 5);
        set_block(&mut d, BlockKind::Quote, 0.0);
        assert_eq!(d.text, "  > point");
    }

    #[test]
    fn a_block_goes_on_an_empty_line_or_under_the_paragraph() {
        let mut d = doc("a\n\nb", 2, 2);
        insert_block(&mut d, "---\n", 0.0);
        assert_eq!(d.text, "a\n---\nb");
        let mut d = doc("un\ndeux\n\nsuite", 1, 1);
        insert_block(&mut d, "```\n$0\n```\n", 0.0);
        assert_eq!(d.text, "un\ndeux\n\n```\n\n```\n\nsuite");
        assert_eq!(d.sel.head, "un\ndeux\n\n```\n".len());
    }

    #[test]
    fn a_link_wraps_the_selection_and_selects_the_address() {
        let mut d = doc("voir ici", 5, 8);
        insert_link(&mut d, 0.0);
        assert_eq!(d.text, "voir [ici](https://)");
        assert_eq!(d.selected(), "https://");
    }

    #[test]
    fn formatting_is_cleared_and_the_text_stays() {
        let mut d = doc("- un **gras** et `code` [lien](u)", 0, 0);
        clear_inline(&mut d, 0.0);
        assert_eq!(d.text, "- un gras et code lien");
    }

    #[test]
    fn a_block_is_deleted_with_its_blank_line() {
        let mut d = doc("a\n\nb1\nb2\n\nc", 4, 4);
        delete_block(&mut d, 0.0);
        assert_eq!(d.text, "a\n\nc");
    }

    #[test]
    fn a_list_block_is_written_and_read_back() {
        let mut b = ListBlock::new(ListBlockKind::Mention);
        b.local = true;
        b.tags = vec!["#travail".into(), "mal formé".into()];
        b.people = vec!["joachim".into(), "Léa Martin".into(), "@[Jean Dupont]".into()];
        b.scope = MentionScope::Todo;
        let line = b.to_line();
        assert_eq!(line, "[mention local #travail @joachim @[Léa Martin] @[Jean Dupont] todo]");
        let back = ListBlock::parse(&line).unwrap();
        assert_eq!(back.kind, ListBlockKind::Mention);
        assert_eq!(back.scope, MentionScope::Todo);
        assert_eq!(back.people, ["joachim", "léa martin", "jean dupont"]);
        assert_eq!(ListBlock::parse("[done #x]").unwrap().kind, ListBlockKind::Done);
        assert_eq!(ListBlock::new(ListBlockKind::Todo).to_line(), "[todo]");
        assert!(ListBlock::parse("[todo bizarre]").is_none());
        assert!(list_block_at("a\n[todo local]\nb", 4).unwrap().local);
    }
}

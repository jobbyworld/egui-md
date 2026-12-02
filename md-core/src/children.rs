//! Sous-blocs : callouts, citations et listes contenant des blocs non-texte.
//!
//! `Block::source` reste la référence ; les enfants en sont une vue (préfixes retirés).
//! `Block::rebuild_source` recompose le source depuis les enfants après une édition.

use crate::{split, Block, BlockKind, Document, Parser};
use pulldown_cmark::{Event, Tag};

/// `> texte` / `>texte` / `   > texte` -> `texte` ; ligne sans `>` (continuation paresseuse) inchangée.
fn strip_quote(line: &str) -> &str {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() <= 3 {
        if let Some(r) = t.strip_prefix('>') {
            return r.strip_prefix(' ').unwrap_or(r);
        }
    }
    line
}

fn strip_quote_all(src: &str) -> String {
    src.split_inclusive('\n').map(strip_quote).collect()
}

/// Longueur (en octets) du marqueur d'item en début de `line` : indent + `-`/`*`/`+`/`1.`/`1)` + espaces.
fn marker_len(line: &str) -> usize {
    let t = line.trim_start_matches(' ');
    let indent = line.len() - t.len();
    let m = if t.starts_with(['-', '*', '+']) {
        1
    } else {
        let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if d > 0 && t[d..].starts_with(['.', ')']) { d + 1 } else { return 0 }
    };
    let sp = t[m..].chars().take_while(|c| *c == ' ').count().clamp(1, 4);
    indent + m + sp
}

/// Découpe une liste en items `(préfixe, contenu sans préfixe)`. Chaque item va jusqu'au début du suivant
/// (les lignes vides entre items restent donc dans l'item précédent : pas de perte).
fn split_items(src: &str) -> Vec<(String, String)> {
    let mut starts = vec![];
    let mut depth = 0;
    for (ev, r) in Parser::new_ext(src, crate::md_options()).into_offset_iter() {
        match ev {
            Event::Start(tag) => {
                if matches!(tag, Tag::Item) && depth == 1 {
                    starts.push(r.start);
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    if let Some(f) = starts.first_mut() {
        *f = 0;
    }
    let mut out = vec![];
    for (i, &st) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(src.len());
        let slice = &src[st..end];
        let first = slice.split_inclusive('\n').next().unwrap_or("");
        let ml = marker_len(first);
        let (prefix, _) = slice.split_at(ml.min(slice.len()));
        let ind = " ".repeat(prefix.chars().count());
        let mut inner = String::new();
        for (n, line) in slice.split_inclusive('\n').enumerate() {
            if n == 0 {
                inner.push_str(&line[ml.min(line.len())..]);
            } else {
                let t = line.trim_start_matches(' ');
                let strip = (line.len() - t.len()).min(ind.len());
                inner.push_str(&line[strip..]);
            }
        }
        out.push((prefix.to_string(), inner));
    }
    out
}

impl Document {
    pub(crate) fn build_children(&mut self, b: &mut Block) {
        match b.kind.clone() {
            BlockKind::Callout { .. } => {
                let (head, rest) = b.source.split_once('\n').map_or((b.source.as_str(), ""), |(h, r)| (h, r));
                let had_nl = b.source.contains('\n');
                b.header = format!("{head}{}", if had_nl { "\n" } else { "" });
                b.prefix = "> ".into();
                b.cont_prefix = "> ".into();
                let inner = strip_quote_all(rest);
                self.fill(b, &inner);
            }
            BlockKind::Container => {
                if b.source.trim_start().starts_with('>') {
                    b.prefix = "> ".into();
                    b.cont_prefix = "> ".into();
                    let inner = strip_quote_all(&b.source.clone());
                    self.fill(b, &inner);
                } else {
                    for (prefix, inner) in split_items(&b.source.clone()) {
                        let mut item = self.make_raw(BlockKind::ListItem, String::new());
                        item.cont_prefix = " ".repeat(prefix.chars().count());
                        item.prefix = prefix;
                        self.fill(&mut item, &inner);
                        item.rebuild_source();
                        b.children.push(item);
                    }
                }
            }
            _ => {}
        }
    }

    fn make_raw(&mut self, kind: BlockKind, source: String) -> Block {
        self.next_id += 1;
        Block {
            id: self.next_id,
            kind,
            source,
            children: vec![],
            headings: vec![],
            heading_path: vec![],
            section_number: String::new(),
            prefix: String::new(),
            cont_prefix: String::new(),
            header: String::new(),
        }
    }

    fn fill(&mut self, b: &mut Block, inner: &str) {
        if inner.is_empty() {
            return;
        }
        let parts = split(inner);
        for (k, s) in parts {
            let c = self.make_block(k, s);
            b.children.push(c);
        }
    }
}

impl Block {
    /// Contenu des enfants, préfixes retirés.
    pub fn inner_markdown(&self) -> String {
        self.children.iter().map(|c| c.source.as_str()).collect()
    }

    fn is_quote(&self) -> bool {
        matches!(self.kind, BlockKind::Callout { .. }) || (self.kind == BlockKind::Container && self.prefix == "> ")
    }

    /// Recompose `source` depuis les enfants (après édition d'un enfant).
    pub fn rebuild_source(&mut self) {
        match self.kind {
            BlockKind::Container if !self.is_quote() => {
                self.source = self.children.iter().map(|c| c.source.as_str()).collect();
            }
            BlockKind::Callout { .. } | BlockKind::Container | BlockKind::ListItem => {
                let inner = self.inner_markdown();
                let mut out = self.header.clone();
                let quote = self.is_quote();
                let first_is_line1 = !quote; // item : la 1re ligne du contenu reçoit le préfixe d'item
                // lignes vides finales : elles séparent du bloc suivant, hors de la citation
                let main_len = inner.trim_end_matches(['\n', '\r']).len();
                let nl_after = inner[main_len..].find('\n').map_or(inner.len(), |i| main_len + i + 1);
                for (n, line) in inner.split_inclusive('\n').enumerate() {
                    let blank = line.trim_end_matches(['\n', '\r']).is_empty();
                    if quote {
                        let pos = line.as_ptr() as usize - inner.as_ptr() as usize;
                        if blank && pos >= nl_after {
                            out.push_str(line);
                            continue;
                        }
                        out.push_str(if blank { ">" } else { "> " });
                    } else if n == 0 && first_is_line1 {
                        out.push_str(&self.prefix);
                    } else if !blank {
                        out.push_str(&self.cont_prefix);
                    }
                    out.push_str(line);
                }
                if !quote && inner.is_empty() {
                    out.push_str(&self.prefix);
                    out.push('\n');
                }
                self.source = out;
            }
            _ => {}
        }
    }
}

//! Recherche / remplacement dans tout le document (blocs `Text` et corps des blocs `Code`).

use crate::code;
use egui::Id;
use md_core::{Block, BlockKind, Document};

/// Occurrence : positions en **caractères** dans le source du bloc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub id: u64,
    pub path: Vec<usize>,
    /// indice du bloc de premier niveau (pour le défilement)
    pub top: usize,
    pub start: usize,
    pub end: usize,
    /// cellule (ligne, colonne) pour un bloc table ; `start`/`end` sont alors relatifs au texte de la cellule
    pub cell: Option<(usize, usize)>,
}

#[derive(Default)]
pub struct Search {
    pub open: bool,
    pub query: String,
    pub replace: String,
    pub case: bool,
    pub current: usize,
    pub focus_query: bool,
    /// faire défiler jusqu'à l'occurrence courante
    pub reveal: bool,
    /// bloc de premier niveau à dessiner même hors écran (virtualisation)
    pub force: Option<usize>,
    pub matches: Vec<Match>,
}

pub fn query_id() -> Id {
    crate::gid("md-search-query")
}

const MAX_MATCHES: usize = 5000;

/// Occurrences de `q` dans `text` (non chevauchantes), en caractères. Insensible à la casse par défaut.
pub fn find_all(text: &str, q: &str, case: bool) -> Vec<(usize, usize)> {
    if q.is_empty() {
        return vec![];
    }
    let fold = |c: char| {
        if case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let t: Vec<char> = text.chars().map(fold).collect();
    let p: Vec<char> = q.chars().map(fold).collect();
    let mut out = vec![];
    let mut i = 0;
    while i + p.len() <= t.len() {
        if t[i..i + p.len()] == p[..] {
            out.push((i, i + p.len()));
            i += p.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Toutes les occurrences du document, dans l'ordre de lecture.
pub fn all(doc: &Document, q: &str, case: bool) -> Vec<Match> {
    fn go(blocks: &[Block], path: &mut Vec<usize>, q: &str, case: bool, out: &mut Vec<Match>) {
        for (i, b) in blocks.iter().enumerate() {
            if out.len() >= MAX_MATCHES {
                return;
            }
            path.push(i);
            if b.children.is_empty() && b.kind == BlockKind::Table {
                if let Some(mut t) = crate::table::parse(&b.source) {
                    for r in 0..=t.rows.len() {
                        for c in 0..t.ncols() {
                            for (s, e) in find_all(t.cell_mut(r, c), q, case) {
                                out.push(Match {
                                    id: b.id,
                                    path: path.clone(),
                                    top: path[0],
                                    start: s,
                                    end: e,
                                    cell: Some((r, c)),
                                });
                            }
                        }
                    }
                }
            } else if b.children.is_empty() {
                let (text, off): (String, usize) = match &b.kind {
                    BlockKind::Text => (b.source.clone(), 0),
                    BlockKind::Code { .. } => code::parse(&b.source)
                        .map(|p| (p.body.clone(), p.body_start()))
                        .unwrap_or_default(),
                    _ => (String::new(), 0),
                };
                for (s, e) in find_all(&text, q, case) {
                    out.push(Match {
                        id: b.id,
                        path: path.clone(),
                        top: path[0],
                        start: s + off,
                        end: e + off,
                        cell: None,
                    });
                }
            } else {
                go(&b.children, path, q, case, out);
            }
            path.pop();
        }
    }
    let mut out = vec![];
    go(&doc.blocks, &mut vec![], q, case, &mut out);
    out
}

/// Remplace les caractères `[start, end)` de `src` par `with`.
pub fn splice(src: &str, ranges: &[(usize, usize)], with: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    for &(s, e) in ranges {
        out.extend(&chars[pos..s]);
        out.push_str(with);
        pos = e;
    }
    out.extend(&chars[pos..]);
    out
}

/// Applique le remplacement à toutes les occurrences `ms` (d'un même bloc, dans l'ordre de lecture).
pub fn replace_in_block(src: &str, ms: &[&Match], with: &str) -> String {
    if ms.iter().any(|m| m.cell.is_some()) {
        let Some(mut t) = crate::table::parse(src) else {
            return src.to_string();
        };
        let mut i = 0;
        while i < ms.len() {
            let cell = ms[i].cell;
            let j = ms[i..]
                .iter()
                .position(|m| m.cell != cell)
                .map_or(ms.len(), |p| i + p);
            if let Some((r, c)) = cell {
                let ranges: Vec<(usize, usize)> =
                    ms[i..j].iter().map(|m| (m.start, m.end)).collect();
                let new = splice(t.cell_mut(r, c), &ranges, with);
                *t.cell_mut(r, c) = new;
            }
            i = j;
        }
        t.compose()
    } else {
        let ranges: Vec<(usize, usize)> = ms.iter().map(|m| (m.start, m.end)).collect();
        splice(src, &ranges, with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_basic() {
        assert_eq!(
            find_all("Un chat, un CHAT", "chat", false),
            vec![(3, 7), (12, 16)]
        );
        assert_eq!(find_all("Un chat, un CHAT", "chat", true), vec![(3, 7)]);
        assert!(find_all("abc", "", false).is_empty());
        assert_eq!(find_all("aaaa", "aa", false), vec![(0, 2), (2, 4)]);
    }

    #[test]
    fn table_cells() {
        let src = "| Nom | Rôle |\n|-----|------|\n| md | modèle |\n| egui | modèle x |\n";
        let d = Document::parse(src);
        let m = all(&d, "modèle", false);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].cell, Some((1, 1)));
        let refs: Vec<&Match> = m.iter().collect();
        let out = replace_in_block(&d.blocks[0].source, &refs, "rôle|x");
        assert!(out.contains("rôle\\|x"), "{out}");
        assert!(crate::table::parse(&out).is_some());
    }

    #[test]
    fn splice_ranges() {
        assert_eq!(
            splice("un chat, un chat", &[(3, 7), (12, 16)], "chien"),
            "un chien, un chien"
        );
    }

    #[test]
    fn document_matches_and_code_body() {
        let d = Document::parse("# Chat\n\nle chat dort\n\n```rust\nlet chat = 1;\n```\n");
        let m = all(&d, "chat", false);
        assert_eq!(m.len(), 3);
        // l'occurrence du code est repérée dans le source du bloc code
        let code_block = d
            .blocks
            .iter()
            .find(|b| matches!(b.kind, BlockKind::Code { .. }))
            .unwrap();
        let cm: Vec<_> = m.iter().filter(|x| x.id == code_block.id).collect();
        assert_eq!(cm.len(), 1);
        let chars: Vec<char> = code_block.source.chars().collect();
        assert_eq!(
            chars[cm[0].start..cm[0].end].iter().collect::<String>(),
            "chat"
        );
    }
}

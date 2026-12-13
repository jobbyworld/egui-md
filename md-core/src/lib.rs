//! md-core : modèle de document en blocs, sans dépendance GUI.
//!
//! Invariant central : `Document::to_markdown()` == texte d'origine, octet pour octet.
//! Chaque bloc possède son texte source *y compris* les lignes vides qui le suivent.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

pub mod frontmatter;
mod children;
mod ops;
pub mod live;
pub use ops::TaskRef;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// `---\n…\n---` en tête de document
    Frontmatter,
    /// Markdown « pur » : titres, paragraphes, listes, citations simples, hr…
    Text,
    Code { lang: String },
    Mermaid,
    Table,
    /// Paragraphe ne contenant qu'une image `![alt](src)`
    Image,
    /// Paragraphe ne contenant qu'un `![[note]]`
    Include,
    /// paragraphe `[TOC]` : table des matières générée
    Toc,
    /// `> [!type] …`
    Callout { ty: String },
    /// Citation / liste contenant un bloc non-texte (code, table, image)
    Container,
    /// Item d'une liste `Container` ; ses `children` sont le contenu de l'item
    ListItem,
    Html,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// offset en octets dans `Block::source`
    pub offset: usize,
}

/// Où en est la numérotation des titres : de quoi continuer le plan d'un autre document ([`Document::numbered_outline_from`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NumberingState {
    open: Vec<u8>,
    counters: [u32; 7],
    /// nombre de titres déjà numérotés
    pub count: usize,
}

impl NumberingState {
    /// Le niveau du dernier titre ouvert (0 s'il n'y en a pas) : une note incluse se range sous lui.
    pub fn level(&self) -> usize {
        self.open.last().map_or(0, |l| *l as usize)
    }

    /// L'état de la numérotation après `entries` (le début du plan d'un document qui continue `start`) : de quoi
    /// numéroter ce qui s'insère entre deux titres, une note incluse par exemple.
    pub fn after(entries: &[OutlineEntry], start: &NumberingState) -> NumberingState {
        let Some(last) = entries.last() else { return start.clone() };
        let mut open: Vec<u8> = start.open.clone();
        for e in entries {
            while open.last().is_some_and(|l| *l >= e.level) {
                open.pop();
            }
            open.push(e.level);
        }
        let mut counters = [0u32; 7];
        for (i, n) in last.number.split('.').enumerate().take(7) {
            counters[i] = n.parse().unwrap_or(0);
        }
        NumberingState { open, counters, count: last.index + 1 }
    }
}

/// Un titre du plan numéroté ([`Document::numbered_outline`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    /// rang du titre dans tout le plan (0 pour le premier ; il continue après `NumberingState::count` quand le plan en
    /// continue un autre) : l'identité stable d'un titre, par exemple pour garder les sections repliées d'une note
    pub index: usize,
    /// indice du bloc de premier niveau qui contient le titre
    pub block: usize,
    /// rang du titre parmi ceux de ce bloc
    pub rank: usize,
    /// niveau Markdown (1 pour `#`)
    pub level: u8,
    /// profondeur dans le plan (0 pour le titre le plus haut, 1 pour ses sous-titres…) : de quoi indenter
    pub depth: usize,
    pub text: String,
    /// « 1 », « 1.2 », « 1.2.1 »…
    pub number: String,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub id: u64,
    pub kind: BlockKind,
    pub source: String,
    pub children: Vec<Block>,
    /// Titres contenus dans ce bloc (kind == Text)
    pub headings: Vec<Heading>,
    /// Titres englobants au début du bloc (le plus proche en dernier)
    pub heading_path: Vec<String>,
    /// Numéro de section du titre englobant, ex. "1.2.3" (vide avant le premier titre)
    pub section_number: String,
    /// Préfixe de 1re ligne : `"> "` (citation/callout) ou marqueur d'item (`"- "`, `"1. "`)
    pub prefix: String,
    /// Préfixe des lignes suivantes (indentation d'item ou `"> "`)
    pub cont_prefix: String,
    /// Callout : 1re ligne complète (`> [!type] titre\n`)
    pub header: String,
}

#[derive(Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    next_id: u64,
    pub(crate) undo: Vec<Vec<Block>>,
    pub(crate) redo: Vec<Vec<Block>>,
    pub(crate) last_group: Option<u64>,
}

fn md_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
}

/// Fin (en octets) du frontmatter YAML en tête de `src`, ligne de fermeture incluse.
fn frontmatter_end(src: &str) -> Option<usize> {
    let first = src.split_inclusive('\n').next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut pos = first.len();
    for line in src[pos..].split_inclusive('\n') {
        pos += line.len();
        let t = line.trim_end();
        if t == "---" || t == "..." {
            return Some(pos);
        }
    }
    None
}

#[derive(PartialEq)]
enum Raw {
    Text,
    Other(BlockKind),
}

/// Découpe `src` en (kind, source) successifs dont la concaténation redonne `src`.
fn split(src: &str) -> Vec<(BlockKind, String)> {
    let mut out: Vec<(BlockKind, String)> = vec![];
    let mut body = src;
    if let Some(end) = frontmatter_end(src) {
        // les lignes vides qui suivent restent attachées au frontmatter
        let rest = &src[end..];
        let blank = rest.len() - rest.trim_start_matches(['\n', '\r']).len();
        out.push((BlockKind::Frontmatter, src[..end + blank].to_string()));
        body = &src[end + blank..];
    }
    if body.is_empty() {
        return out;
    }

    // blocs de premier niveau : (début, nature)
    let mut tops: Vec<(usize, Raw)> = vec![];
    let mut depth = 0usize;
    let mut para: Option<(usize, usize)> = None; // (start, nb d'événements enfants)
    let mut para_only_image = true;
    for (ev, range) in Parser::new_ext(body, md_options()).into_offset_iter() {
        match &ev {
            Event::Start(tag) => {
                if depth == 0 {
                    let raw = match tag {
                        Tag::CodeBlock(kind) => {
                            let lang = match kind {
                                pulldown_cmark::CodeBlockKind::Fenced(l) => {
                                    l.split_whitespace().next().unwrap_or("").to_string()
                                }
                                _ => String::new(),
                            };
                            if lang.eq_ignore_ascii_case("mermaid") {
                                Raw::Other(BlockKind::Mermaid)
                            } else {
                                Raw::Other(BlockKind::Code { lang })
                            }
                        }
                        Tag::Table(_) => Raw::Other(BlockKind::Table),
                        Tag::HtmlBlock => Raw::Other(BlockKind::Html),
                        Tag::Paragraph => {
                            para = Some((range.start, 0));
                            para_only_image = true;
                            Raw::Text // affiné à la fin du paragraphe
                        }
                        Tag::BlockQuote(_) | Tag::List(_) => Raw::Text, // affiné ci-dessous
                        _ => Raw::Text,
                    };
                    tops.push((range.start, raw));
                } else if depth == 1 {
                    if let Some((_, n)) = &mut para {
                        *n += 1;
                        if !matches!(tag, Tag::Image { .. }) {
                            para_only_image = false;
                        }
                    }
                }
                depth += 1;
            }
            Event::End(end) => {
                depth -= 1;
                if depth == 0 {
                    if matches!(end, TagEnd::Paragraph) {
                        if let Some((s, n)) = para.take() {
                            let p = body[s..range.end].trim();
                            let kind = if p.starts_with("![[") && p.ends_with("]]") && !p[3..p.len() - 2].contains("]]") {
                                Some(BlockKind::Include)
                            } else if crate::live::syntax::is_toc_line(p) {
                                Some(BlockKind::Toc)
                            } else if n == 1 && para_only_image && p.starts_with("![") {
                                Some(BlockKind::Image)
                            } else {
                                None
                            };
                            if let (Some(k), Some(last)) = (kind, tops.last_mut()) {
                                last.1 = Raw::Other(k);
                            }
                        }
                    }
                } else if depth == 1 {
                    // un événement top-level fils fermé
                }
            }
            Event::Rule if depth == 0 => tops.push((range.start, Raw::Text)),
            Event::Html(_) | Event::InlineHtml(_) if depth == 0 => {
                tops.push((range.start, Raw::Other(BlockKind::Html)))
            }
            Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak if depth == 1 => {
                if para.is_some() {
                    para_only_image = false;
                }
            }
            _ => {}
        }
    }

    if tops.is_empty() {
        out.push((BlockKind::Text, body.to_string())); // blancs seuls
        return out;
    }
    // première borne = 0 : le texte avant le 1er bloc (lignes vides) reste attaché
    if let Some(first) = tops.first_mut() {
        first.0 = 0;
    }
    for i in 0..tops.len() {
        let start = tops[i].0;
        let end = tops.get(i + 1).map_or(body.len(), |t| t.0);
        let slice = &body[start..end];
        let kind = match &tops[i].1 {
            Raw::Text => classify_text(slice),
            Raw::Other(k) => k.clone(),
        };
        // fusion des Text adjacents
        match (out.last_mut(), &kind) {
            (Some((BlockKind::Text, s)), BlockKind::Text) => s.push_str(slice),
            _ => out.push((kind, slice.to_string())),
        }
    }
    out
}

/// Affine un bloc Text : callout, conteneur (citation/liste avec bloc non-texte) ou texte pur.
fn classify_text(slice: &str) -> BlockKind {
    let t = slice.trim_start();
    if let Some(rest) = t.strip_prefix('>') {
        let rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("[!") {
            if let Some(end) = r.find(']') {
                return BlockKind::Callout { ty: r[..end].trim().to_lowercase() };
            }
        }
    }
    if t.starts_with('>') || t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ")
        || t.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        let mut has_rich = false;
        let mut d = 0;
        for ev in Parser::new_ext(slice, md_options()) {
            match ev {
                Event::Start(Tag::CodeBlock(_) | Tag::Table(_) | Tag::HtmlBlock) => has_rich = true,
                Event::Start(Tag::Image { .. }) if d >= 1 => {}
                _ => {}
            }
            if matches!(ev, Event::Start(_)) {
                d += 1;
            } else if matches!(ev, Event::End(_)) {
                d -= 1;
            }
        }
        if has_rich {
            return BlockKind::Container;
        }
    }
    BlockKind::Text
}

fn scan_headings(source: &str) -> Vec<Heading> {
    let mut out = vec![];
    let mut cur: Option<(u8, usize, String)> = None;
    for (ev, range) in Parser::new_ext(source, md_options()).into_offset_iter() {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => cur = Some((level as u8, range.start, String::new())),
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, _, s)) = &mut cur {
                    s.push_str(&t)
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, offset, text)) = cur.take() {
                    out.push(Heading { level, text, offset });
                }
            }
            _ => {}
        }
    }
    out
}

impl Document {
    pub fn parse(src: &str) -> Self {
        let mut d = Document::default();
        d.blocks = split(src).into_iter().map(|(k, s)| d.make_block(k, s)).collect();
        d.reindex();
        d
    }

    fn make_block(&mut self, kind: BlockKind, source: String) -> Block {
        self.next_id += 1;
        let headings = if matches!(kind, BlockKind::Text) { scan_headings(&source) } else { vec![] };
        let mut b = Block {
            id: self.next_id,
            kind,
            source,
            children: vec![],
            headings,
            heading_path: vec![],
            section_number: String::new(),
            prefix: String::new(),
            cont_prefix: String::new(),
            header: String::new(),
        };
        self.build_children(&mut b);
        b
    }

    /// Sérialisation : concaténation des blocs, identique au source d'origine.
    pub fn to_markdown(&self) -> String {
        self.blocks.iter().map(|b| b.source.as_str()).collect()
    }

    /// Recalcule heading_path / section_number de tous les blocs.
    pub fn reindex(&mut self) {
        let mut counters = [0u32; 6];
        let mut path: Vec<(u8, String)> = vec![];
        let mut number = String::new();
        for b in &mut self.blocks {
            b.heading_path = path.iter().map(|(_, t)| t.clone()).collect();
            b.section_number = number.clone();
            for h in &b.headings {
                let l = (h.level as usize).clamp(1, 6) - 1;
                counters[l] += 1;
                counters[l + 1..].iter_mut().for_each(|c| *c = 0);
                number = counters[..=l].iter().map(|c| c.to_string()).collect::<Vec<_>>().join(".");
                path.retain(|(pl, _)| *pl < h.level);
                path.push((h.level, h.text.clone()));
            }
        }
    }

    /// Tous les titres du document, avec index de bloc et numéro de section.
    /// Le plan numéroté du document : **la** numérotation des titres, partagée par le bloc `[TOC]`, les numéros dans la
    /// marge (`set_heading_numbers`) et le plan d'un hôte (sa barre latérale), pour qu'ils disent tous la même chose.
    ///
    /// La numérotation suit l'imbrication, pas l'écart de niveaux : un `###` sous un `#` est « 1.1 ». Un titre de niveau
    /// plus haut que le précédent reprend le numéro de son niveau (`## A`, `# B` : « 1 », « 2 »).
    pub fn numbered_outline(&self) -> Vec<OutlineEntry> {
        self.numbered_outline_from(&NumberingState::default()).0
    }

    /// Le plan numéroté d'un document qui **continue** un autre : `start` est l'état de la numérotation à la fin du
    /// précédent. Renvoie aussi l'état à la fin de celui-ci. C'est ainsi qu'un texte découpé en plusieurs morceaux (un
    /// morceau par inclusion, dans une note) garde une seule numérotation.
    pub fn numbered_outline_from(&self, start: &NumberingState) -> (Vec<OutlineEntry>, NumberingState) {
        let mut out = vec![];
        let mut open: Vec<u8> = start.open.clone();
        let mut counters = start.counters;
        let mut index = start.count;
        for (block, b) in self.blocks.iter().enumerate() {
            for (rank, h) in b.headings.iter().enumerate() {
                while open.last().is_some_and(|l| *l >= h.level) {
                    open.pop();
                }
                let depth = open.len().min(6);
                counters[depth] += 1;
                counters[depth + 1..].iter_mut().for_each(|c| *c = 0);
                open.push(h.level);
                out.push(OutlineEntry {
                    index,
                    block,
                    rank,
                    level: h.level,
                    depth,
                    text: h.text.clone(),
                    number: counters[..=depth].iter().map(|c| c.to_string()).collect::<Vec<_>>().join("."),
                });
                index += 1;
            }
        }
        (out, NumberingState { open, counters, count: index })
    }

    pub fn outline(&self) -> Vec<(usize, &Heading)> {
        self.blocks
            .iter()
            .enumerate()
            .flat_map(|(i, b)| b.headings.iter().map(move |h| (i, h)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_after_the_headings_before_an_include() {
        let d = Document::parse("# A\n\n## B\n\n## C\n");
        let entries = d.numbered_outline();
        let state = NumberingState::after(&entries, &NumberingState::default());
        assert_eq!(state.level(), 2);
        let (next, _) = Document::parse("### S\n").numbered_outline_from(&state);
        assert_eq!(next[0].number, "1.2.1");
    }

    fn kinds(d: &Document) -> Vec<BlockKind> {
        d.blocks.iter().map(|b| b.kind.clone()).collect()
    }

    const SAMPLE: &str = "---\ntitle: Test\ntags: [a, b]\n---\n\n# Titre\n\nUn paragraphe.\n\n- [ ] tâche\n- [x] faite\n\n## Sous-titre\n\n```rust\nfn main() {}\n```\n\n```mermaid\ngraph TD; A-->B\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n![logo](logo.png)\n\n![[autre note]]\n\n> [!warning] Attention\n> contenu\n\n> citation\n> simple\n\nFin.\n";

    #[test]
    fn roundtrip_sample() {
        assert_eq!(Document::parse(SAMPLE).to_markdown(), SAMPLE);
    }

    #[test]
    fn kinds_detected() {
        let d = Document::parse(SAMPLE);
        assert_eq!(
            kinds(&d),
            vec![
                BlockKind::Frontmatter,
                BlockKind::Text, // titre, paragraphe, tâches, sous-titre (fusionnés)
                BlockKind::Code { lang: "rust".into() },
                BlockKind::Mermaid,
                BlockKind::Table,
                BlockKind::Image,
                BlockKind::Include,
                BlockKind::Callout { ty: "warning".into() },
                BlockKind::Text, // citation simple + « Fin. »
            ]
        );
    }

    #[test]
    fn container_detected() {
        let d = Document::parse("- item\n\n  ```\n  code\n  ```\n\n- autre\n");
        assert_eq!(kinds(&d), vec![BlockKind::Container]);
    }

    #[test]
    fn toc_block() {
        let d = Document::parse("# A\n\n[TOC]\n\ntexte\n");
        assert!(d.blocks.iter().any(|b| b.kind == BlockKind::Toc));
        assert_eq!(d.to_markdown(), "# A\n\n[TOC]\n\ntexte\n");
    }

    #[test]
    fn section_numbers() {
        let d = Document::parse("# A\n\ntxt\n\n## B\n\n```x\n```\n\n## C\n\n```y\n```\n\n# D\n\n```z\n```\n");
        let sec: Vec<_> = d.blocks.iter().map(|b| b.section_number.as_str()).collect();
        assert_eq!(sec, vec!["", "1.1", "1.1", "1.2", "1.2", "2"]);
        assert_eq!(d.blocks[3].heading_path, vec!["A", "C"]);
        assert_eq!(d.outline().len(), 4);
    }

    #[test]
    fn edit_changes_nature() {
        let mut d = Document::parse("Bonjour\n\nSuite\n");
        assert_eq!(d.blocks.len(), 1);
        // l'utilisateur tape une fence : le bloc se scinde
        d.set_block_source(0, "Bonjour\n\n```py\nx=1\n```\n\nSuite\n");
        assert_eq!(d.blocks.len(), 3);
        assert_eq!(d.blocks[1].kind, BlockKind::Code { lang: "py".into() });
        assert_eq!(d.to_markdown(), "Bonjour\n\n```py\nx=1\n```\n\nSuite\n");
        // et on referme : refusion des Text
        let i = 1;
        d.set_block_source(i, "texte\n\n");
        assert_eq!(d.blocks.len(), 1);
    }

    #[test]
    fn edit_same_kind_keeps_id() {
        let mut d = Document::parse("# A\n\ntexte\n");
        let id = d.blocks[0].id;
        d.set_block_source(0, "# AB\n\ntexte modifié\n");
        assert_eq!(d.blocks[0].id, id);
        assert_eq!(d.outline()[0].1.text, "AB");
    }

    #[test]
    fn edge_cases_roundtrip() {
        for s in ["", "\n\n", "texte sans fin", "---\nsans fermeture\n", "\n\n# t\n\n\n\n```\nx", "a\r\nb\r\n\r\n```\r\nc\r\n```\r\n"] {
            assert_eq!(Document::parse(s).to_markdown(), s, "{s:?}");
        }
    }

    #[test]
    fn roundtrip_corpus() {
        for f in ["../ref/mdmdview/tests.md", "../ref/mdmdview/test_stress.md", "../docs/ANALYSE.md", "../docs/PLAN.md"] {
            if let Ok(s) = std::fs::read_to_string(f) {
                let d = Document::parse(&s);
                assert_eq!(d.to_markdown(), s, "{f}");
                eprintln!("{f}: {} blocs", d.blocks.len());
            }
        }
    }

    #[test]
    fn numbered_outline_follows_the_nesting_not_the_gap_between_levels() {
        let d = Document::parse("# A\n\ntexte\n\n### B\n\n## C\n\n# D\n\n## E\n");
        let nums: Vec<(String, usize)> = d.numbered_outline().into_iter().map(|e| (e.number, e.depth)).collect();
        assert_eq!(
            nums,
            vec![("1".into(), 0), ("1.1".into(), 1), ("1.2".into(), 1), ("2".into(), 0), ("2.1".into(), 1)]
        );
        // a heading of a higher level than the first one starts again at the top
        let d = Document::parse("## A\n\n# B\n");
        let nums: Vec<String> = d.numbered_outline().into_iter().map(|e| e.number).collect();
        assert_eq!(nums, vec!["1", "2"]);
        let e = &Document::parse("x\n\n```\ncode\n```\n\n# T\n").numbered_outline()[0];
        assert_eq!((e.level, e.text.as_str()), (1, "T"));
    }

    #[test]
    fn a_split_document_keeps_one_numbering() {
        let whole = Document::parse("# A\n\n## B\n\n# C\n\n## D\n");
        let all: Vec<String> = whole.numbered_outline().into_iter().map(|e| e.number).collect();
        // the same text cut in two pieces, the second one continues the first
        let first = Document::parse("# A\n\n## B\n");
        let second = Document::parse("# C\n\n## D\n");
        let (a, end) = first.numbered_outline_from(&NumberingState::default());
        let (b, end2) = second.numbered_outline_from(&end);
        let joined: Vec<String> = a.iter().chain(b.iter()).map(|e| e.number.clone()).collect();
        assert_eq!(joined, all);
        let idx: Vec<usize> = a.iter().chain(b.iter()).map(|e| e.index).collect();
        assert_eq!(idx, vec![0, 1, 2, 3]);
        assert_eq!(end2.count, 4);
    }
}

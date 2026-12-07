//! Syntaxe Markdown pour l'éditeur WYSIWYG : classification des lignes (préfixes de structure),
//! blocs de code, numéros de listes, éléments inline et leurs délimiteurs.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use pulldown_cmark::{Event, Options, Parser, Tag};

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
    let mut marks = rest.bytes().filter(|b| !b.is_ascii_whitespace());
    let first = marks.clone().next();
    if matches!(first, Some(b'-' | b'*' | b'_')) && marks.clone().count() >= 3 && marks.all(|b| Some(b) == first) {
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
    let mut nb = Numberer::default();
    let mut fenced: Option<(char, usize)> = None;
    let mut out = vec![];
    for line in text.split('\n') {
        if let Some((ch, n)) = fenced {
            if fence(line).is_some_and(|(c, m)| c == ch && m >= n) {
                fenced = None;
            }
            out.push(None);
        } else if let Some(f) = fence(line) {
            fenced = Some(f);
            nb.fence(line);
            out.push(None);
        } else {
            out.push(nb.line(line, &classify(line)));
        }
    }
    out
}

/// Numérotation des listes ordonnées, ligne après ligne (voir [`list_numbers`]).
#[derive(Default)]
pub struct Numberer {
    /// listes ouvertes : (citation, indentation, délimiteur ou None pour une liste à puces, prochain numéro)
    stack: Vec<(usize, usize, Option<char>, u64)>,
}

impl Numberer {
    /// Ligne d'ouverture d'un bloc de code (les lignes du bloc ne sont pas transmises).
    pub fn fence(&mut self, line: &str) {
        if !line.starts_with([' ', '\t']) {
            self.stack.clear();
        }
    }

    /// Numéro affiché de la ligne (hors code) déjà classée.
    pub fn line(&mut self, line: &str, c: &LineCls) -> Option<u64> {
        let rest = &line[c.quote_end..];
        if rest.trim().is_empty() {
            return None; // ligne vide : la liste continue (liste « lâche »)
        }
        let stack = &mut self.stack;
        stack.retain(|e| e.0 == c.quote);
        match &c.list {
            Some(l) => {
                stack.retain(|e| e.1 <= l.indent);
                let delim = match l.marker {
                    Marker::Ordered(_, d) => Some(d),
                    Marker::Bullet(_) => None,
                };
                if !stack.last().is_some_and(|e| e.1 == l.indent && e.2 == delim) {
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
                top.3 += 1;
                delim.map(|_| top.3 - 1)
            }
            None => {
                let cols: usize = rest.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum();
                // un paragraphe non indenté termine les listes ; une ligne indentée reste dans l'item
                stack.retain(|e| e.1 < cols);
                None
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Structure du document (recalculée quand le texte change : une passe linéaire, sans pulldown)

#[derive(Clone, Debug, PartialEq)]
pub enum LineKind {
    Text,
    Heading(u8),
    Rule,
    Blank,
    /// ligne d'un bloc de code (n° du bloc, ligne de fence ```` ``` ````)
    Code { block: usize, fence: bool },
}

#[derive(Clone, Debug)]
pub struct LineInfo {
    /// octets absolus ; `end` exclut le `\n`
    pub start: usize,
    pub end: usize,
    pub cls: LineCls,
    pub kind: LineKind,
    /// numéro affiché d'un item de liste ordonnée
    pub num: Option<u64>,
    /// unité d'analyse inline (paragraphe) contenant la ligne
    pub para: Option<usize>,
    /// numéro de section d'un titre (`1.2.3`, par profondeur d'imbrication comme `Document::numbered_outline`)
    pub heading_no: Option<String>,
}

impl LineInfo {
    /// Début absolu du contenu (après les préfixes dessinés dans la gouttière).
    pub fn content(&self) -> usize {
        self.start + self.cls.content
    }
    pub fn is_code(&self) -> bool {
        matches!(self.kind, LineKind::Code { .. })
    }
    /// La ligne a un préfixe de gouttière (liste, tâche, citation) dans lequel le caret n'entre pas.
    pub fn has_gutter(&self) -> bool {
        self.cls.content > 0 && !self.is_code()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Structure {
    pub lines: Vec<LineInfo>,
    /// plages absolues des blocs de code (fences comprises)
    pub code_blocks: Vec<Range<usize>>,
    /// unités d'analyse inline : lignes non vides consécutives hors code (plages d'indices de lignes)
    pub paras: Vec<Range<usize>>,
}

impl Structure {
    pub fn new(text: &str) -> Self {
        let mut st = Structure::default();
        let mut nb = Numberer::default();
        let mut open_h: Vec<u8> = vec![];
        let mut counters = [0u32; 7];
        let mut open: Option<(char, usize)> = None;
        let mut start = 0;
        let mut para_start: Option<usize> = None;
        for (i, line) in text.split('\n').enumerate() {
            let end = start + line.len();
            let kind;
            let mut cls = LineCls::default();
            match (open, fence(line)) {
                (None, Some(f)) => {
                    open = Some(f);
                    nb.fence(line);
                    st.code_blocks.push(start..text.len());
                    kind = LineKind::Code { block: st.code_blocks.len() - 1, fence: true };
                }
                (Some((ch, n)), Some((c2, n2))) if c2 == ch && n2 >= n && line.trim().chars().all(|c| c == ch) => {
                    let b = st.code_blocks.len() - 1;
                    st.code_blocks[b].end = end;
                    open = None;
                    kind = LineKind::Code { block: b, fence: true };
                }
                (Some(_), _) => kind = LineKind::Code { block: st.code_blocks.len() - 1, fence: false },
                (None, None) => {
                    cls = classify(line);
                    kind = if cls.rule {
                        LineKind::Rule
                    } else if line[cls.quote_end..].trim().is_empty() && cls.list.is_none() {
                        LineKind::Blank
                    } else if let Some((h, _)) = cls.heading {
                        LineKind::Heading(h)
                    } else {
                        LineKind::Text
                    };
                }
            }
            let inline = matches!(kind, LineKind::Text | LineKind::Heading(_));
            // une unité s'arrête aux lignes vides, aux titres, à chaque item de liste (l'emphase ne
            // traverse pas ces frontières) et après 64 lignes (borne le coût d'une frappe)
            let starts_block = matches!(kind, LineKind::Heading(_)) || cls.list.is_some();
            if let Some(a) = para_start
                && (!inline || starts_block || i - a >= 64 || matches!(st.lines[i - 1].kind, LineKind::Heading(_)))
            {
                st.paras.push(a..i);
                para_start = None;
            }
            if inline && para_start.is_none() {
                para_start = Some(i);
            }
            let para = inline.then_some(st.paras.len());
            let num = if matches!(kind, LineKind::Code { .. }) { None } else { nb.line(line, &cls) };
            let heading_no = if let LineKind::Heading(h) = kind {
                while open_h.last().is_some_and(|l| *l >= h) {
                    open_h.pop();
                }
                let depth = open_h.len().min(6);
                counters[depth] += 1;
                counters[depth + 1..].iter_mut().for_each(|c| *c = 0);
                open_h.push(h);
                Some(counters[..=depth].iter().map(|c| c.to_string()).collect::<Vec<_>>().join("."))
            } else {
                None
            };
            st.lines.push(LineInfo { start, end, cls, kind, num, para, heading_no });
            start = end + 1;
        }
        if let Some(a) = para_start {
            st.paras.push(a..st.lines.len());
        }
        st
    }

    /// Indice de la ligne contenant l'octet `b`.
    pub fn line_of(&self, b: usize) -> usize {
        self.lines.partition_point(|l| l.start <= b).saturating_sub(1)
    }

    pub fn line(&self, b: usize) -> &LineInfo {
        &self.lines[self.line_of(b)]
    }

    /// Plage absolue d'une unité inline.
    pub fn para_range(&self, p: usize) -> Range<usize> {
        let r = &self.paras[p];
        self.lines[r.start].start..self.lines[r.end - 1].end
    }

    /// Ramène `p` hors d'un préfixe de gouttière (au début du contenu).
    pub fn clamp_gutter(&self, p: usize) -> usize {
        let l = self.line(p);
        if l.has_gutter() && p >= l.start && p < l.content() { l.content() } else { p }
    }
}

// ---------------------------------------------------------------------------------------------
// Éléments inline

pub const BOLD: u8 = 1;
pub const ITAL: u8 = 2;
pub const STRIKE: u8 = 4;
pub const CODE: u8 = 8;
pub const LINK: u8 = 16;
/// lien wiki `[[cible#section|alias]]`
pub const WIKI: u8 = 32;
/// surlignage `==texte==`
pub const MARK: u8 = 64;

/// Élément inline : plage, style, délimiteurs à masquer (offsets relatifs à l'unité analysée),
/// destination des liens (cible brute d'un lien wiki : `note#section`).
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: u8,
    pub marks: Vec<Range<usize>>,
    pub url: Option<String>,
}

/// Éléments inline d'un fragment Markdown (gras, italique, barré, liens, liens wiki, code, surlignage).
pub fn inline_spans(text: &str) -> Vec<Span> {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_WIKILINKS;
    let mut out = vec![];
    // pile : (style, plage, début du 1er enfant, fin du dernier enfant, destination)
    type Frame = (u8, Range<usize>, Option<usize>, usize, Option<String>);
    fn child(stack: &mut [Frame], r: &Range<usize>) {
        if let Some(top) = stack.last_mut() {
            top.2.get_or_insert(r.start);
            top.3 = top.3.max(r.end);
        }
    }
    let mut stack: Vec<Frame> = vec![];
    for (ev, r) in Parser::new_ext(text, opts).into_offset_iter() {
        match ev {
            Event::Start(t) => {
                let (style, url) = match t {
                    Tag::Strong => (BOLD, None),
                    Tag::Emphasis => (ITAL, None),
                    Tag::Strikethrough => (STRIKE, None),
                    Tag::Link { link_type: pulldown_cmark::LinkType::WikiLink { .. }, dest_url, .. } => (WIKI, Some(dest_url.to_string())),
                    Tag::Link { dest_url, .. } => (LINK, Some(dest_url.to_string())),
                    _ => (0, None),
                };
                if style != 0 {
                    child(&mut stack, &r);
                    stack.push((style, r.clone(), None, r.start, url));
                }
            }
            Event::End(_) => {
                if stack.last().is_some_and(|top| top.1 == r) {
                    let (style, range, first, last, url) = stack.pop().unwrap();
                    let (a, b) = first.map_or((range.start, range.start), |f| (f, last));
                    let mut marks = vec![range.start..a];
                    if b < range.end {
                        marks.push(b..range.end);
                    }
                    out.push(Span { range: range.clone(), style, marks, url });
                    child(&mut stack, &range);
                }
            }
            Event::Code(_) => {
                child(&mut stack, &r);
                let s = &text[r.clone()];
                let n = s.bytes().take_while(|&b| b == b'`').count();
                let m = s.bytes().rev().take_while(|&b| b == b'`').count().min(n);
                if n > 0 && r.len() >= n + m {
                    out.push(Span { range: r.clone(), style: CODE, marks: vec![r.start..r.start + n, r.end - m..r.end], url: None });
                }
            }
            Event::Text(_) => {
                child(&mut stack, &r);
                highlights(text, r.clone(), &mut out);
            }
            _ => child(&mut stack, &r),
        }
    }
    out.sort_by_key(|s| s.range.start);
    out
}

/// `==texte==` dans un fragment de texte (pas d'espace juste après l'ouverture ni avant la fermeture).
fn highlights(text: &str, r: Range<usize>, out: &mut Vec<Span>) {
    let s = &text[r.clone()];
    let mut i = 0;
    while let Some(o) = s[i..].find("==") {
        let a = i + o;
        let inner = a + 2;
        let Some(c) = s[inner..].find("==") else { break };
        let b = inner + c;
        let body = &s[inner..b];
        if !body.is_empty() && !body.starts_with(' ') && !body.ends_with(' ') {
            let (a, b) = (r.start + a, r.start + b);
            out.push(Span { range: a..b + 2, style: MARK, marks: vec![a..a + 2, b..b + 2], url: None });
            i = b + 2 - r.start;
        } else {
            i = inner;
        }
    }
}

/// Cache des éléments inline par contenu d'unité : seule l'unité modifiée est réanalysée.
#[derive(Default)]
pub struct InlineCache {
    map: HashMap<u64, (Rc<Vec<Span>>, u64)>,
    generation: u64,
}

impl InlineCache {
    pub fn get(&mut self, src: &str) -> Rc<Vec<Span>> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        src.hash(&mut h);
        let g = self.generation;
        let e = self.map.entry(h.finish()).or_insert_with(|| (Rc::new(inline_spans(src)), g));
        e.1 = g;
        e.0.clone()
    }

    /// Oublie les entrées non utilisées depuis la génération précédente (à appeler quand le texte change).
    pub fn collect(&mut self) {
        let g = self.generation;
        self.map.retain(|_, e| e.1 + 1 >= g);
        self.generation += 1;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn structure_kinds_code_blocks_and_paragraphs() {
        let t = "# T\ntexte\n\n- a\n```\nx\n\n```\n---\nfin";
        let st = Structure::new(t);
        let k: Vec<_> = st.lines.iter().map(|l| l.kind.clone()).collect();
        assert_eq!(
            k,
            vec![
                LineKind::Heading(1),
                LineKind::Text,
                LineKind::Blank,
                LineKind::Text,
                LineKind::Code { block: 0, fence: true },
                LineKind::Code { block: 0, fence: false },
                LineKind::Code { block: 0, fence: false },
                LineKind::Code { block: 0, fence: true },
                LineKind::Rule,
                LineKind::Text,
            ]
        );
        assert_eq!(st.paras, vec![0..1, 1..2, 3..4, 9..10]);
        assert_eq!(&t[st.code_blocks[0].clone()], "```\nx\n\n```");
        assert_eq!(st.line_of(t.len()), 9);
        let st2 = Structure::new("## a\n### b\n### c\n## d\n# e\n## f");
        let nos: Vec<_> = st2.lines.iter().map(|l| l.heading_no.clone().unwrap_or_default()).collect();
        assert_eq!(nos, ["1", "1.1", "1.2", "2", "3", "3.1"]);
        // « - [ ] » : préfixe de gouttière
        let st = Structure::new("- [ ] a");
        assert_eq!(st.clamp_gutter(2), 6);
    }

    #[test]
    fn inline_spans_and_their_marks() {
        let t = "a **b** [l](u) `c`";
        let sp = inline_spans(t);
        let got: Vec<_> = sp.iter().map(|s| (&t[s.range.clone()], s.style, s.marks.iter().map(|m| &t[m.clone()]).collect::<Vec<_>>())).collect();
        assert_eq!(got, vec![("**b**", BOLD, vec!["**", "**"]), ("[l](u)", LINK, vec!["[", "](u)"]), ("`c`", CODE, vec!["`", "`"])]);
        let t = "voir [[note#sec|alias]] et ==ceci== ici";
        let sp = inline_spans(t);
        let got: Vec<_> = sp.iter().map(|s| (&t[s.range.clone()], s.style, s.url.clone(), s.marks.iter().map(|m| &t[m.clone()]).collect::<Vec<_>>())).collect();
        assert_eq!(
            got,
            vec![
                ("[[note#sec|alias]]", WIKI, Some("note#sec".into()), vec!["[[note#sec|", "]]"]),
                ("==ceci==", MARK, None, vec!["==", "=="]),
            ]
        );
        let mut c = InlineCache::default();
        let a = c.get(t);
        let b = c.get(t);
        assert!(Rc::ptr_eq(&a, &b));
    }
}

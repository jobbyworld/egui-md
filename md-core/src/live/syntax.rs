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
    /// position relative du `[` d'une tâche et caractère d'état (` `, `x`, `/`, `-`, `>`… voir `tasks`)
    pub task: Option<(usize, char)>,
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

/// Préfixe de citation `> ` d'une ligne, sur `max` niveaux au plus : (profondeur, fin relative du préfixe).
pub fn quote_prefix(line: &str, max: usize) -> (usize, usize) {
    let b = line.as_bytes();
    let (mut depth, mut i) = (0, 0);
    while depth < max {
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
            depth += 1;
        } else {
            break;
        }
    }
    (depth, i)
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
    if parse_html_tag(rest).is_some_and(|t| t.name == "hr" && !t.closing) {
        c.rule = true;
        return c;
    }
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
        if ab.len() >= 3 && ab[0] == b'[' && ab[2] == b']' && super::tasks::is_status_char(ab[1]) && (ab.len() == 3 || ab[3] == b' ') {
            task = Some((end, ab[1] as char));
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

/// Langage d'une ligne de fence ouvrante (sans son préfixe de citation) : ```` ```rust ```` → `rust`.
pub fn fence_lang(line: &str) -> String {
    line.trim_start().trim_start_matches(['`', '~']).trim().split_whitespace().next().unwrap_or("").to_string()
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
    /// ligne du frontmatter YAML (`---` … `---` en tête du texte)
    Front,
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
    /// bloc widget contenant la ligne (indice dans `Structure::widgets`)
    pub widget: Option<usize>,
    /// la ligne n'a que des balises HTML de bloc (`<div align="center">`, `</details>`, `<summary>…</summary>`…) :
    /// cachée hors du caret
    pub html_only: bool,
    /// dans un `<div align="center">`, `<center>`, `<p align="center">` : centrée
    pub centered: bool,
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
        self.cls.content > 0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Structure {
    pub lines: Vec<LineInfo>,
    /// plages absolues des blocs de code (fences comprises)
    pub code_blocks: Vec<Range<usize>>,
    /// unités d'analyse inline : lignes non vides consécutives hors code (plages d'indices de lignes)
    pub paras: Vec<Range<usize>>,
    /// blocs rendus par un widget (image, Mermaid, table, inclusion, callout, code)
    pub widgets: Vec<Widget>,
    /// état de la numérotation au début du texte
    pub numbering_start: crate::NumberingState,
}

/// Bloc rendu par un widget à la place de ses lignes source (quand la sélection ne le touche pas).
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    /// indices des lignes couvertes
    pub lines: Range<usize>,
    /// plage absolue (du début de la 1re ligne à la fin de la dernière, sans le `\n` final)
    pub range: Range<usize>,
    pub kind: WidgetKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    /// bloc de code (langage de la fence, éventuellement vide)
    Code { lang: String },
    /// ```` ```mermaid ````
    Mermaid,
    /// image seule sur sa ligne : `![alt](src)` ou `![alt|400](src)` / `![alt|800x400](src)`
    Image { alt: String, src: String, width: Option<f32>, height: Option<f32> },
    /// inclusion seule sur sa ligne : `![[note#section|400]]` (cible brute, sans `|…`)
    Embed { target: String, size: Option<String> },
    /// table GFM (ligne d'en-tête + ligne de séparation `|---|`)
    Table,
    /// callout `> [!type]± titre` et ses lignes de citation
    Callout { ty: String, fold: Option<char>, title: String },
    /// frontmatter YAML (panneau de propriétés)
    Frontmatter,
    /// `[TOC]`, `[[_TOC_]]`, `[[toc]]` ou `<!-- toc -->` seul sur sa ligne : table des matières générée.
    /// Options après le mot `toc` (voir [`parse_toc_line`]) : `[TOC niveaux=2 local]`.
    Toc(TocOptions),
    /// `[todo]` / `[done]` seul sur sa ligne : les tâches du document qui restent à faire, ou faites (et annulées).
    /// Options : `[todo local #urgent]` (voir [`parse_tasks_line`]).
    Tasks(TaskBlockOptions),
    /// `[mention]` seul sur sa ligne : les mentions du document groupées par personne.
    /// Options : `[mention local @joachim todo]` (voir [`parse_mention_line`]).
    Mentions(MentionBlockOptions),
}

/// Quelles mentions retient un bloc `[mention]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MentionScope {
    #[default]
    All,
    /// seulement dans des tâches
    Tasks,
    /// dans des tâches à faire ou en cours
    Todo,
    /// dans des tâches faites ou annulées
    Done,
}

/// Réglages d'un bloc `[mention]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentionBlockOptions {
    pub local: bool,
    /// lignes qui portent toutes ces étiquettes
    pub tags: Vec<String>,
    /// seulement ces personnes (en minuscules)
    pub people: Vec<String>,
    pub scope: MentionScope,
}

/// Réglages d'un bloc `[todo]` / `[done]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskBlockOptions {
    /// `[done]` : faites et annulées ; `[todo]` : à faire et en cours
    pub done: bool,
    /// seulement les tâches de la section où est le bloc
    pub local: bool,
    /// seulement les tâches qui portent toutes ces étiquettes (sans `#`, en minuscules)
    pub tags: Vec<String>,
    /// seulement les tâches qui mentionnent toutes ces personnes (`@nom`, `@[nom composé]`, en minuscules)
    pub people: Vec<String>,
}

/// Réglages d'un bloc `[TOC]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TocOptions {
    /// nombre de niveaux affichés, comptés depuis le premier niveau de la table (tous si `None`)
    pub levels: Option<usize>,
    /// seulement les sous-titres de la section où est le bloc : une table des matières du chapitre
    pub local: bool,
}

impl Structure {
    pub fn new(text: &str) -> Self {
        Self::with_numbering(text, &crate::NumberingState::default())
    }

    /// Comme [`Structure::new`], la numérotation des titres continuant `start` (note incluse sous un titre).
    pub fn with_numbering(text: &str, start: &crate::NumberingState) -> Self {
        let mut st = Structure { numbering_start: start.clone(), ..Default::default() };
        let mut nb = Numberer::default();
        let mut open_h: Vec<u8> = start.open.clone();
        let mut counters = start.counters;
        // fence ouverte : caractère, longueur, profondeur de citation (un bloc de code peut être dans une citation)
        let mut open: Option<(char, usize, usize)> = None;
        let mut start = 0;
        let mut para_start: Option<usize> = None;
        // frontmatter : de la 1re ligne `---` à la ligne `---` / `...` qui le ferme
        let front_last = text.split('\n').next().filter(|l| l.trim_end() == "---").and_then(|_| {
            text.split('\n').enumerate().skip(1).find(|(_, l)| matches!(l.trim_end(), "---" | "...")).map(|(i, _)| i)
        });
        for (i, line) in text.split('\n').enumerate() {
            let end = start + line.len();
            let kind;
            let mut cls = LineCls::default();
            if front_last.is_some_and(|f| i <= f) {
                st.lines.push(LineInfo { start, end, cls, kind: LineKind::Front, num: None, para: None, heading_no: None, widget: None, html_only: false, centered: false });
                start = end + 1;
                continue;
            }
            // une ligne qui perd le préfixe de citation de son bloc de code le ferme
            if let Some((_, _, d)) = open
                && quote_prefix(line, d).0 < d
            {
                open = None;
                let b = st.code_blocks.len() - 1;
                st.code_blocks[b].end = start.saturating_sub(1);
            }
            let (qd, qe) = quote_prefix(line, open.map_or(usize::MAX, |o| o.2));
            let code_cls = LineCls { quote: qd, quote_end: qe, content: qe, ..Default::default() };
            let body = &line[qe..];
            match (open, fence(body)) {
                (None, Some((ch, n))) => {
                    open = Some((ch, n, qd));
                    nb.fence(body);
                    st.code_blocks.push(start..text.len());
                    kind = LineKind::Code { block: st.code_blocks.len() - 1, fence: true };
                    cls = code_cls;
                }
                (Some((ch, n, _)), Some((c2, n2))) if c2 == ch && n2 >= n && body.trim().chars().all(|c| c == ch) => {
                    let b = st.code_blocks.len() - 1;
                    st.code_blocks[b].end = end;
                    open = None;
                    kind = LineKind::Code { block: b, fence: true };
                    cls = code_cls;
                }
                (Some(_), _) => {
                    kind = LineKind::Code { block: st.code_blocks.len() - 1, fence: false };
                    cls = code_cls;
                }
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
            let widget = None;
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
            st.lines.push(LineInfo { start, end, cls, kind, num, para, heading_no, widget, html_only: false, centered: false });
            start = end + 1;
        }
        if let Some(a) = para_start {
            st.paras.push(a..st.lines.len());
        }
        html_blocks(text, &mut st);
        st.widgets = detect_widgets(text, &st);
        for (k, w) in st.widgets.iter().enumerate() {
            for i in w.lines.clone() {
                st.lines[i].widget = Some(k);
            }
        }
        st
    }

    /// État de la numérotation juste avant la ligne `i` : une note incluse à cet endroit se range sous le
    /// dernier titre ouvert et continue sa numérotation.
    pub fn numbering_before(&self, i: usize) -> crate::NumberingState {
        let mut ns = self.numbering_start.clone();
        let mut last = None;
        for l in &self.lines[..i.min(self.lines.len())] {
            if let LineKind::Heading(h) = l.kind {
                while ns.open.last().is_some_and(|x| *x >= h) {
                    ns.open.pop();
                }
                ns.open.push(h);
                ns.count += 1;
                last = l.heading_no.as_deref();
            }
        }
        if let Some(no) = last {
            ns.counters = [0; 7];
            for (k, n) in no.split('.').enumerate().take(7) {
                ns.counters[k] = n.parse().unwrap_or(0);
            }
        }
        ns
    }

    /// État de la numérotation à la fin du texte.
    pub fn numbering_end(&self) -> crate::NumberingState {
        self.numbering_before(self.lines.len())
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
// Blocs widgets

fn detect_widgets(text: &str, st: &Structure) -> Vec<Widget> {
    let lines = &st.lines;
    let mut out = vec![];
    let span = |a: usize, b: usize| lines[a].start..lines[b - 1].end;
    let mut i = 0;
    let nf = lines.iter().take_while(|l| l.kind == LineKind::Front).count();
    if nf > 0 {
        out.push(Widget { lines: 0..nf, range: span(0, nf), kind: WidgetKind::Frontmatter });
        i = nf;
    }
    while i < lines.len() {
        let l = &lines[i];
        let lt = &text[l.start..l.end];
        match &l.kind {
            LineKind::Code { block, fence: true } => {
                // ligne d'ouverture : le bloc va jusqu'à la fence fermante (ou la fin)
                let mut j = i + 1;
                while j < lines.len() && matches!(lines[j].kind, LineKind::Code { block: b, .. } if b == *block) {
                    let closing = matches!(lines[j].kind, LineKind::Code { fence: true, .. });
                    j += 1;
                    if closing {
                        break;
                    }
                }
                let lang = fence_lang(&lt[l.cls.quote_end..]);
                let kind = if lang.eq_ignore_ascii_case("mermaid") { WidgetKind::Mermaid } else { WidgetKind::Code { lang } };
                out.push(Widget { lines: i..j, range: span(i, j), kind });
                i = j;
                continue;
            }
            LineKind::Text if l.cls.quote == 0 && l.cls.list.is_none() && details_open(lt.trim()).is_some() => {
                let open = details_open(lt.trim()).unwrap_or(false);
                // jusqu'au `</details>` qui le ferme (les `<details>` imbriqués comptés)
                let mut depth = 0usize;
                let mut j = i;
                let mut title = String::new();
                while j < lines.len() {
                    let t = &text[lines[j].start..lines[j].end];
                    if title.is_empty() {
                        title = summary_text(t).unwrap_or_default();
                    }
                    depth += html_tags(t).iter().filter(|t| t.name == "details" && !t.closing).count();
                    let closed = html_tags(t).iter().filter(|t| t.name == "details" && t.closing).count();
                    depth = depth.saturating_sub(closed);
                    j += 1;
                    if depth == 0 {
                        break;
                    }
                }
                let title = if title.is_empty() { "Détails".to_string() } else { title };
                out.push(Widget { lines: i..j, range: span(i, j), kind: WidgetKind::Callout { ty: "details".into(), fold: Some(if open { '+' } else { '-' }), title } });
                i = j;
                continue;
            }
            LineKind::Text if l.cls.quote == 0 && l.cls.list.is_none() => {
                let t = lt.trim();
                if let Some(o) = parse_toc_line(t) {
                    out.push(Widget { lines: i..i + 1, range: span(i, i + 1), kind: WidgetKind::Toc(o) });
                } else if let Some(o) = parse_tasks_line(t) {
                    out.push(Widget { lines: i..i + 1, range: span(i, i + 1), kind: WidgetKind::Tasks(o) });
                } else if let Some(o) = parse_mention_line(t) {
                    out.push(Widget { lines: i..i + 1, range: span(i, i + 1), kind: WidgetKind::Mentions(o) });
                } else if let Some(k) = parse_image_line(t).or_else(|| parse_embed_line(t)) {
                    out.push(Widget { lines: i..i + 1, range: span(i, i + 1), kind: k });
                } else if t.starts_with('|') && i + 1 < lines.len() && is_table_sep(&text[lines[i + 1].start..lines[i + 1].end]) {
                    let mut j = i + 2;
                    while j < lines.len() && lines[j].kind == LineKind::Text && text[lines[j].start..lines[j].end].trim_start().starts_with('|') {
                        j += 1;
                    }
                    out.push(Widget { lines: i..j, range: span(i, j), kind: WidgetKind::Table });
                    i = j;
                    continue;
                }
            }
            LineKind::Text if l.cls.quote > 0 && l.cls.list.is_none() => {
                if let Some((ty, fold, title)) = parse_callout(&lt[l.cls.quote_end..]) {
                    let mut j = i + 1;
                    while j < lines.len() && lines[j].cls.quote > 0 {
                        j += 1;
                    }
                    out.push(Widget { lines: i..j, range: span(i, j), kind: WidgetKind::Callout { ty, fold, title } });
                    i = j;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Marqueur de table des matières : `[TOC]`, `[[_TOC_]]`, `[[toc]]`, `<!-- toc -->` (casse libre).
pub fn is_toc_line(t: &str) -> bool {
    parse_toc_line(t).is_some()
}

/// Marqueur de table des matières et ses options, séparées par des espaces après le mot `toc` :
/// - `niveaux=N` (ou `levels=`, `max=`) : N niveaux de titres, comptés depuis le premier niveau de la table ;
/// - `local` (ou `local=oui`, `chapitre`) : seulement les sous-titres de la section où est le bloc.
///
/// `[TOC niveaux=2 local]`, `[[toc local]]`, `<!-- toc niveaux=3 -->`. Une option inconnue : pas une table des matières.
pub fn parse_toc_line(t: &str) -> Option<TocOptions> {
    let t = t.trim().to_ascii_lowercase();
    let inner = if let Some(r) = t.strip_prefix("<!--").and_then(|r| r.strip_suffix("-->")) {
        r
    } else if let Some(r) = t.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        r
    } else {
        t.strip_prefix('[').and_then(|r| r.strip_suffix(']'))?
    };
    let mut words = inner.split_whitespace();
    if !matches!(words.next()?, "toc" | "_toc_") {
        return None;
    }
    let yes = |v: &str| match v {
        "oui" | "yes" | "true" | "1" => Some(true),
        "non" | "no" | "false" | "0" => Some(false),
        _ => None,
    };
    let mut o = TocOptions::default();
    for w in words {
        match w.split_once('=') {
            Some(("niveaux" | "niveau" | "levels" | "max", n)) => o.levels = Some(n.parse::<usize>().ok().filter(|n| *n > 0)?),
            Some(("local" | "chapitre", v)) => o.local = yes(v)?,
            None if matches!(w, "local" | "chapitre") => o.local = true,
            _ => return None,
        }
    }
    Some(o)
}

/// Bloc de tâches seul sur sa ligne : `[todo]` (à faire et en cours) ou `[done]` (faites et annulées), aussi en
/// `[[todo]]` ou `<!-- todo -->` (casse libre). Options séparées par des espaces : `local` (ou `chapitre`) — les
/// tâches de la section du bloc —, `#tag` — celles qui portent l'étiquette —, `@nom` ou `@[nom composé]` — celles
/// qui mentionnent la personne (toutes requises si plusieurs). `[todo local #urgent @[Jean Dupont]]`.
/// Une option inconnue : pas un bloc de tâches.
pub fn parse_tasks_line(t: &str) -> Option<TaskBlockOptions> {
    let (first, f) = parse_block_line(t)?;
    let done = match first.as_str() {
        "todo" => false,
        "done" => true,
        _ => return None,
    };
    if !f.rest.is_empty() {
        return None;
    }
    Some(TaskBlockOptions { done, local: f.local, tags: f.tags, people: f.people })
}

/// Bloc de mentions seul sur sa ligne : `[mention]` (ou `[mentions]`, `[[mention]]`, `<!-- mention -->`, casse
/// libre) — les mentions du document groupées par personne. Options : `local`, `#tag`, `@nom` / `@[nom composé]`
/// (comme `[todo]`), et `tâches` (seulement dans des tâches), `todo` (tâches ouvertes), `done` (faites ou annulées).
/// `[mention @joachim todo]`. Une option inconnue : pas un bloc de mentions.
pub fn parse_mention_line(t: &str) -> Option<MentionBlockOptions> {
    let (first, f) = parse_block_line(t)?;
    if !matches!(first.as_str(), "mention" | "mentions") {
        return None;
    }
    let mut scope = MentionScope::All;
    for w in &f.rest {
        scope = match w.as_str() {
            "tâches" | "taches" | "tasks" => MentionScope::Tasks,
            "todo" => MentionScope::Todo,
            "done" => MentionScope::Done,
            _ => return None,
        };
    }
    Some(MentionBlockOptions { local: f.local, tags: f.tags, people: f.people, scope })
}

/// Options communes des blocs `[todo]` / `[mention]` ; `rest` : les autres mots.
#[derive(Default)]
struct BlockFilter {
    local: bool,
    tags: Vec<String>,
    people: Vec<String>,
    rest: Vec<String>,
}

/// `[mot options…]`, `[[…]]` ou `<!-- … -->` : le premier mot et les options (en minuscules ; `@[…]` est un seul mot).
fn parse_block_line(t: &str) -> Option<(String, BlockFilter)> {
    let t = t.trim().to_lowercase();
    let inner = if let Some(r) = t.strip_prefix("<!--").and_then(|r| r.strip_suffix("-->")) {
        r
    } else if let Some(r) = t.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        r
    } else {
        t.strip_prefix('[').and_then(|r| r.strip_suffix(']'))?
    };
    let mut ws = vec![];
    let mut rest = inner.trim_start();
    while !rest.is_empty() {
        let n = if rest.starts_with("@[") { rest.find(']').map(|k| k + 1)? } else { rest.find(char::is_whitespace).unwrap_or(rest.len()) };
        ws.push(&rest[..n]);
        rest = rest[n..].trim_start();
    }
    let mut words = ws.into_iter();
    let first = words.next()?.to_string();
    let mut f = BlockFilter::default();
    for w in words {
        match w {
            "local" | "chapitre" => f.local = true,
            _ if w.len() > 1 && w.starts_with('#') => f.tags.push(w[1..].to_string()),
            _ if w.starts_with("@[") => {
                let name = w[2..w.len() - 1].split(':').next().unwrap_or("").trim();
                if name.is_empty() {
                    return None;
                }
                f.people.push(name.to_string());
            }
            _ if w.len() > 1 && w.starts_with('@') => f.people.push(w[1..].to_string()),
            _ => f.rest.push(w.to_string()),
        }
    }
    Some((first, f))
}

/// `![alt](src)` / `![alt|400](src)` / `![alt|800x400](src)` occupant toute la ligne.
pub fn parse_image_line(t: &str) -> Option<WidgetKind> {
    if let Some((kind, _)) = html_image_line(t) {
        return Some(kind);
    }
    let rest = t.strip_prefix("![")?;
    let close = rest.find("](")?;
    let alt_full = &rest[..close];
    let src = rest[close + 2..].strip_suffix(')')?;
    if src.contains(['(', ')']) || alt_full.contains(']') {
        return None;
    }
    let src = src.split_whitespace().next().unwrap_or("").trim_matches(['<', '>']).to_string();
    let (alt, size) = match alt_full.rsplit_once('|') {
        Some((a, sz)) if parse_size(sz).is_some() => (a.to_string(), parse_size(sz)),
        _ => (alt_full.to_string(), None),
    };
    let (width, height) = size.unwrap_or((None, None));
    Some(WidgetKind::Image { alt, src, width, height })
}

/// `400` → (400, -) ; `800x400` → (800, 400).
pub fn parse_size(s: &str) -> Option<(Option<f32>, Option<f32>)> {
    let s = s.trim();
    match s.split_once('x') {
        Some((w, h)) => Some((Some(w.trim().parse().ok()?), Some(h.trim().parse().ok()?))),
        None => Some((Some(s.parse().ok()?), None)),
    }
}

/// `![[cible|taille]]` occupant toute la ligne.
pub fn parse_embed_line(t: &str) -> Option<WidgetKind> {
    let inner = t.strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("]]") || inner.is_empty() {
        return None;
    }
    let (target, size) = match inner.split_once('|') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (inner.to_string(), None),
    };
    Some(WidgetKind::Embed { target, size })
}

fn is_table_sep(line: &str) -> bool {
    let t = line.trim();
    t.contains('-') && t.contains('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// `[!type]` suivi de `+`/`-` facultatif et d'un titre.
pub fn parse_callout(content: &str) -> Option<(String, Option<char>, String)> {
    let rest = content.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let ty = rest[..close].trim().to_lowercase();
    if ty.is_empty() || ty.contains(char::is_whitespace) {
        return None;
    }
    let mut after = &rest[close + 1..];
    let fold = after.chars().next().filter(|c| *c == '+' || *c == '-');
    if fold.is_some() {
        after = &after[1..];
    }
    Some((ty, fold, after.trim().to_string()))
}

// ---------------------------------------------------------------------------------------------
// Éléments inline

pub const BOLD: u16 = 1;
pub const ITAL: u16 = 2;
pub const STRIKE: u16 = 4;
pub const CODE: u16 = 8;
pub const LINK: u16 = 16;
/// lien wiki `[[cible#section|alias]]`
pub const WIKI: u16 = 32;
/// surlignage `==texte==`
pub const MARK: u16 = 64;
/// mention `@nom` / `@[nom composé]` (destination : le nom)
pub const MENTION: u16 = 128;
/// souligné `<u>` / `<ins>`
pub const UNDER: u16 = 1 << 8;
/// touche `<kbd>`
pub const KBD: u16 = 1 << 9;
/// indice `<sub>`
pub const SUB: u16 = 1 << 10;
/// exposant `<sup>`
pub const SUP: u16 = 1 << 11;
/// couleur `<span style="color: …">` / `<font color="…">` (la couleur : [`Span::color`])
pub const COLOR: u16 = 1 << 12;
/// saut de ligne `<br>` (la balise est la marque ; l'affichage la remplace par un retour à la ligne)
pub const BR: u16 = 1 << 13;

/// Élément inline : plage, style, délimiteurs à masquer (offsets relatifs à l'unité analysée),
/// destination des liens (cible brute d'un lien wiki : `note#section`).
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: u16,
    pub marks: Vec<Range<usize>>,
    pub url: Option<String>,
    /// couleur d'un [`COLOR`] (rouge, vert, bleu)
    pub color: Option<[u8; 3]>,
}

/// Éléments inline d'un fragment Markdown (gras, italique, barré, liens, liens wiki, code, surlignage).
pub fn inline_spans(text: &str) -> Vec<Span> {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_WIKILINKS;
    let mut out = vec![];
    // pile : (style, plage, début du 1er enfant, fin du dernier enfant, destination)
    type Frame = (u16, Range<usize>, Option<usize>, usize, Option<String>);
    fn child(stack: &mut [Frame], r: &Range<usize>) {
        if let Some(top) = stack.last_mut() {
            top.2.get_or_insert(r.start);
            top.3 = top.3.max(r.end);
        }
    }
    let mut stack: Vec<Frame> = vec![];
    let mut html = HtmlInline::default();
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
                    out.push(Span { range: range.clone(), style, marks, url, color: None });
                    child(&mut stack, &range);
                }
            }
            Event::Code(_) => {
                child(&mut stack, &r);
                let s = &text[r.clone()];
                let n = s.bytes().take_while(|&b| b == b'`').count();
                let m = s.bytes().rev().take_while(|&b| b == b'`').count().min(n);
                if n > 0 && r.len() >= n + m {
                    out.push(Span { range: r.clone(), style: CODE, marks: vec![r.start..r.start + n, r.end - m..r.end], url: None, color: None });
                }
            }
            Event::Text(_) => {
                child(&mut stack, &r);
                highlights(text, r.clone(), &mut out);
            }
            Event::InlineHtml(_) => {
                child(&mut stack, &r);
                html.tag(&text[r.clone()], r.clone(), &mut out);
            }
            _ => child(&mut stack, &r),
        }
    }
    bare_urls(text, &mut out);
    for (r, name) in mentions(text) {
        // pas dans un lien, un lien wiki ou du code
        if out.iter().any(|s| s.style & (LINK | WIKI | CODE) != 0 && s.range.start < r.end && r.start < s.range.end) {
            continue;
        }
        let marks = if text[r.clone()].starts_with("@[") { vec![r.start + 1..r.start + 2, r.end - 1..r.end] } else { vec![] };
        out.push(Span { range: r, style: MENTION, marks, url: Some(name), color: None });
    }
    out.sort_by_key(|s| s.range.start);
    out
}

// ---------------------------------------------------------------------------------------------
// HTML dans le texte : les balises courantes des notes (Obsidian, GitHub) ; les autres restent du texte

/// Une balise HTML : nom en minuscules, fermante, attributs (noms en minuscules, valeurs sans guillemets).
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlTag {
    pub name: String,
    pub closing: bool,
    pub attrs: Vec<(String, String)>,
}

impl HtmlTag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// Lit une balise `<nom attr="v" …>`, `</nom>` ou `<nom/>` (tout `s`, espaces autour permis). `None` pour un
/// commentaire, une déclaration ou un texte qui n'est pas une balise.
pub fn parse_html_tag(s: &str) -> Option<HtmlTag> {
    let s = s.trim();
    let inner = s.strip_prefix('<')?.strip_suffix('>')?;
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let name_len = inner.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(inner.len());
    if name_len == 0 || !inner.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let name = inner[..name_len].to_ascii_lowercase();
    let mut attrs = vec![];
    let mut rest = inner[name_len..].trim_start();
    while !rest.is_empty() {
        let n = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
        if n == 0 {
            return None;
        }
        let key = rest[..n].to_ascii_lowercase();
        rest = rest[n..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let (v, tail) = match after.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let end = after[1..].find(q)? + 1;
                    (&after[1..end], &after[end + 1..])
                }
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
            value = v.to_string();
            rest = tail.trim_start();
        }
        attrs.push((key, value));
    }
    Some(HtmlTag { name, closing, attrs })
}

/// Couleur CSS : `#rgb`, `#rrggbb`, `rgb(r, g, b)` ou un nom courant.
pub fn css_color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let v = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok();
        return match h.len() {
            3 => Some([v(0, 1)? * 17, v(1, 1)? * 17, v(2, 1)? * 17]),
            6 | 8 => Some([v(0, 2)?, v(2, 2)?, v(4, 2)?]),
            _ => None,
        };
    }
    if let Some(args) = s.strip_prefix("rgb(").or_else(|| s.strip_prefix("rgba(")).and_then(|a| a.strip_suffix(')')) {
        let mut it = args.split(',').map(|x| x.trim().parse::<f32>().ok().map(|f| f.clamp(0.0, 255.0) as u8));
        return Some([it.next()??, it.next()??, it.next()??]);
    }
    Some(match s.as_str() {
        "red" => [229, 57, 53],
        "darkred" => [139, 0, 0],
        "green" => [46, 160, 67],
        "darkgreen" => [0, 100, 0],
        "lime" => [0, 200, 0],
        "blue" => [30, 136, 229],
        "darkblue" => [0, 0, 139],
        "navy" => [0, 0, 128],
        "orange" => [245, 124, 0],
        "yellow" => [214, 170, 0],
        "gold" => [212, 160, 23],
        "purple" => [142, 36, 170],
        "violet" => [143, 0, 255],
        "magenta" | "fuchsia" => [216, 27, 96],
        "pink" => [236, 64, 122],
        "cyan" | "aqua" => [0, 172, 193],
        "teal" => [0, 128, 128],
        "brown" => [121, 85, 72],
        "gray" | "grey" => [128, 128, 128],
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        _ => return None,
    })
}

/// La couleur d'un `style="… color: X; …"`.
fn style_color(style: &str) -> Option<[u8; 3]> {
    style.split(';').find_map(|decl| {
        let (k, v) = decl.split_once(':')?;
        (k.trim().eq_ignore_ascii_case("color")).then(|| css_color(v)).flatten()
    })
}

/// Style d'une balise ouvrante prise en charge : (style, destination, couleur).
fn html_style(t: &HtmlTag) -> Option<(u16, Option<String>, Option<[u8; 3]>)> {
    Some(match t.name.as_str() {
        "b" | "strong" => (BOLD, None, None),
        "i" | "em" | "cite" | "dfn" | "var" => (ITAL, None, None),
        "s" | "del" | "strike" => (STRIKE, None, None),
        "u" | "ins" => (UNDER, None, None),
        "mark" => (MARK, None, None),
        "code" | "tt" | "samp" => (CODE, None, None),
        "kbd" => (KBD, None, None),
        "sub" => (SUB, None, None),
        "sup" => (SUP, None, None),
        "a" => (LINK, Some(t.attr("href")?.to_string()), None),
        "span" | "font" => {
            let c = t.attr("color").and_then(css_color).or_else(|| t.attr("style").and_then(style_color))?;
            (COLOR, None, Some(c))
        }
        _ => return None,
    })
}

/// Une balise ouverte : nom, plage de la balise, style, destination, couleur.
type OpenTag = (String, Range<usize>, u16, Option<String>, Option<[u8; 3]>);

/// Les balises HTML ouvertes d'un fragment, jusqu'à leur fermeture.
#[derive(Default)]
struct HtmlInline {
    open: Vec<OpenTag>,
}

impl HtmlInline {
    fn tag(&mut self, s: &str, r: Range<usize>, out: &mut Vec<Span>) {
        // un commentaire est caché
        if s.starts_with("<!--") {
            out.push(Span { range: r.clone(), style: 0, marks: vec![r], url: None, color: None });
            return;
        }
        let Some(t) = parse_html_tag(s) else { return };
        if t.name == "br" {
            out.push(Span { range: r.clone(), style: BR, marks: vec![r], url: None, color: None });
            return;
        }
        if t.closing {
            if let Some(k) = self.open.iter().rposition(|o| o.0 == t.name) {
                let (_, open, style, url, color) = self.open.remove(k);
                out.push(Span { range: open.start..r.end, style, marks: vec![open, r], url, color });
            }
            return;
        }
        if let Some((style, url, color)) = html_style(&t) {
            self.open.push((t.name, r, style, url, color));
        }
    }
}

/// Balises de bloc qui peuvent occuper seules une ligne (cachée hors du caret).
const BLOCK_TAGS: &[&str] = &["div", "center", "p", "details", "summary", "section", "article", "header", "footer", "figure", "figcaption", "br"];

/// Les balises d'une ligne, dans l'ordre (le texte entre elles ignoré).
pub fn html_tags(line: &str) -> Vec<HtmlTag> {
    let mut out = vec![];
    let mut rest = line;
    while let Some(a) = rest.find('<') {
        let Some(b) = rest[a..].find('>') else { break };
        if let Some(t) = parse_html_tag(&rest[a..a + b + 1]) {
            out.push(t);
        }
        rest = &rest[a + b + 1..];
    }
    out
}

/// La ligne n'est faite que de balises de bloc (et du texte d'un `<summary>`) : ses balises.
fn block_tags_line(t: &str) -> Option<Vec<HtmlTag>> {
    let t = t.trim();
    if !t.starts_with('<') {
        return None;
    }
    let mut out = vec![];
    let mut rest = t;
    let mut in_summary = false;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('<') {
            let end = r.find('>')? + 1;
            let tag = parse_html_tag(&rest[..end + 1])?;
            if !BLOCK_TAGS.contains(&tag.name.as_str()) {
                return None;
            }
            if tag.name == "summary" {
                in_summary = !tag.closing;
            }
            out.push(tag);
            rest = rest[end + 1..].trim_start();
        } else if in_summary {
            // le titre d'un `<summary>` : jusqu'à sa balise fermante
            let end = rest.to_ascii_lowercase().find("</summary")?;
            rest = &rest[end..];
        } else {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Une balise qui centre ce qu'elle contient.
fn centers(t: &HtmlTag) -> bool {
    t.name == "center"
        || t.attr("align").is_some_and(|a| a.eq_ignore_ascii_case("center"))
        || t.attr("style").is_some_and(|s| s.replace(' ', "").to_ascii_lowercase().contains("text-align:center"))
}

/// Une ligne qui ouvre un `<details>` : est-il ouvert d'emblée (`<details open>`) ?
fn details_open(t: &str) -> Option<bool> {
    let first = block_tags_line(t)?.into_iter().next()?;
    (first.name == "details" && !first.closing).then(|| first.attr("open").is_some())
}

/// Le texte du `<summary>…</summary>` d'une ligne, sans ses balises.
fn summary_text(t: &str) -> Option<String> {
    let low = t.to_ascii_lowercase();
    let a = low.find("<summary")?;
    let a = a + t[a..].find('>')? + 1;
    let b = a + low[a..].find("</summary")?;
    let mut out = String::new();
    let mut tag = false;
    for c in t[a..b].chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    Some(out.trim().to_string())
}

/// Une image HTML seule sur sa ligne, éventuellement dans des balises de bloc ou un lien (`<p align="center"><img
/// src="a.png" width="300"></p>`) : l'image, et si elle est centrée.
pub fn html_image_line(t: &str) -> Option<(WidgetKind, bool)> {
    let t = t.trim();
    if !t.starts_with('<') {
        return None;
    }
    let mut img = None;
    let mut center = false;
    let mut rest = t;
    while !rest.is_empty() {
        let r = rest.strip_prefix('<')?;
        let end = r.find('>')? + 1;
        let tag = parse_html_tag(&rest[..end + 1])?;
        match tag.name.as_str() {
            "img" if img.is_none() => img = Some(tag),
            n if BLOCK_TAGS.contains(&n) || n == "a" => center |= !tag.closing && centers(&tag),
            _ => return None,
        }
        rest = rest[end + 1..].trim_start();
    }
    let img = img?;
    let px = |k: &str| img.attr(k).and_then(|v| v.trim_end_matches("px").trim().parse::<f32>().ok());
    let kind = WidgetKind::Image { alt: img.attr("alt").unwrap_or("").to_string(), src: img.attr("src")?.to_string(), width: px("width"), height: px("height") };
    Some((kind, center))
}

/// Les lignes de balises de bloc et les lignes centrées (hors code et frontmatter).
fn html_blocks(text: &str, st: &mut Structure) {
    // balises ouvertes qui contiennent la ligne : (nom, centre)
    let mut open: Vec<(String, bool)> = vec![];
    for l in st.lines.iter_mut() {
        if l.is_code() || l.kind == LineKind::Front {
            continue;
        }
        let t = &text[l.start..l.end];
        let inside = open.iter().any(|o| o.1);
        if let Some(tags) = block_tags_line(t) {
            l.html_only = true;
            for tag in tags {
                if tag.name == "br" || tag.name == "summary" {
                    continue;
                }
                if tag.closing {
                    if let Some(k) = open.iter().rposition(|o| o.0 == tag.name) {
                        open.truncate(k);
                    }
                } else {
                    open.push((tag.name.clone(), centers(&tag)));
                }
            }
        } else if let Some((_, center)) = html_image_line(t) {
            l.centered = center || inside;
        } else {
            l.centered = inside;
        }
    }
}

/// Caractère d'un nom de mention simple (`@jean-luc.martin`).
fn mention_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Mentions candidates d'un fragment (sans tenir compte du code ni des liens : voir [`inline_spans`]) :
/// - `@nom` : une lettre puis lettres, chiffres, `_`, `-`, `.` (sans `.` ni `-` final) ;
/// - `@[nom composé]` : tout jusqu'au `]` sur la ligne, sauf `[` ; pas suivi de `(`, `[` ni `:` (lien Markdown) ;
/// - `@[nom : action]` : une personne et ce qu'elle doit faire (le nom est avant le premier `:`).
///
/// Le `@` doit ouvrir le mot (début, espace, `(`, guillemet, `*`, `_`, `~`) : `nom@domaine.fr` n'est pas une mention.
pub fn mentions(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    for (a, _) in text.match_indices('@') {
        let prev = text[..a].chars().next_back();
        if !prev.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '"' | '\'' | '«' | '“' | '‘' | '*' | '_' | '~')) {
            continue;
        }
        let rest = &text[a + 1..];
        if let Some(inner) = rest.strip_prefix('[') {
            let Some(close) = inner.find([']', '\n', '[']) else { continue };
            if inner.as_bytes()[close] != b']' {
                continue;
            }
            let m = split_mention(&inner[..close]);
            let after = inner[close + 1..].chars().next();
            if m.name.is_empty() || m.name.chars().count() > 80 || matches!(after, Some('(' | '[' | ':')) {
                continue;
            }
            out.push((a..a + 2 + close + 1, m.name));
        } else {
            if !rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            let n = rest.find(|c: char| !mention_char(c)).unwrap_or(rest.len());
            let name = rest[..n].trim_end_matches(['.', '-']);
            out.push((a..a + 1 + name.len(), name.to_string()));
        }
    }
    out
}

/// Une mention : la personne et, pour `@[nom : action]`, ce qu'elle doit faire.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mention {
    pub name: String,
    pub action: Option<String>,
}

/// `nom : action` → nom et action (sans espaces autour) ; sans `:`, le tout est le nom.
fn split_mention(inner: &str) -> Mention {
    match inner.split_once(':') {
        Some((n, a)) => Mention { name: n.trim().to_string(), action: Some(a.trim().to_string()).filter(|a| !a.is_empty()) },
        None => Mention { name: inner.trim().to_string(), action: None },
    }
}

/// Mentions d'un fragment (hors code et liens), dans l'ordre.
pub fn mentions_in(text: &str) -> Vec<Mention> {
    let mut v: Vec<_> = inline_spans(text).into_iter().filter(|s| s.style == MENTION).collect();
    v.sort_by_key(|s| s.range.start);
    v.into_iter()
        .map(|s| {
            let raw = &text[s.range.clone()];
            match raw.strip_prefix("@[").and_then(|r| r.strip_suffix(']')) {
                Some(inner) => split_mention(inner),
                None => Mention { name: raw[1..].to_string(), action: None },
            }
        })
        .collect()
}

/// Noms mentionnés dans un fragment (hors code et liens), dans l'ordre.
pub fn mention_names(text: &str) -> Vec<String> {
    mentions_in(text).into_iter().map(|m| m.name).collect()
}

/// Adresses nues `http(s)://…` hors liens, liens wiki et code : liens cliquables.
fn bare_urls(text: &str, out: &mut Vec<Span>) {
    let mut found = vec![];
    for scheme in ["https://", "http://"] {
        let mut from = 0;
        while let Some(o) = text[from..].find(scheme) {
            let a = from + o;
            from = a + scheme.len();
            if text[..a].chars().next_back().is_some_and(|c| c.is_alphanumeric()) {
                continue;
            }
            let mut b = a + text[a..].find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"')).unwrap_or(text.len() - a);
            while text[a..b].ends_with(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_', '\'']) && b > a + scheme.len() {
                b -= 1;
            }
            if b <= a + scheme.len() {
                continue;
            }
            let covered = out.iter().any(|s| s.style & (LINK | WIKI | CODE) != 0 && s.range.start < b && a < s.range.end);
            if !covered && !found.iter().any(|f: &Range<usize>| f.start < b && a < f.end) {
                found.push(a..b);
            }
        }
    }
    for r in found {
        out.push(Span { range: r.clone(), style: LINK, marks: vec![], url: Some(text[r].to_string()), color: None });
    }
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
            out.push(Span { range: a..b + 2, style: MARK, marks: vec![a..a + 2, b..b + 2], url: None, color: None });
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
    fn a_code_block_in_a_callout_is_code_and_stays_in_the_callout() {
        let t = "> [!example]\n> avant :\n> ```python\n> print(1)\n> ```\n> après\n\nfin\n";
        let st = Structure::new(t);
        let kinds: Vec<_> = st.lines.iter().map(|l| l.kind.clone()).collect();
        assert!(matches!(kinds[2], LineKind::Code { fence: true, .. }));
        assert!(matches!(kinds[3], LineKind::Code { fence: false, .. }));
        assert!(matches!(kinds[4], LineKind::Code { fence: true, .. }));
        assert_eq!(kinds[5], LineKind::Text);
        // le préfixe `> ` est une gouttière : le contenu de la ligne de code commence après
        assert_eq!(&t[st.lines[3].content()..st.lines[3].end], "print(1)");
        assert_eq!((st.lines[3].cls.quote, st.lines[3].cls.quote_end), (1, 2));
        // l'admonition va jusqu'à « après »
        let w = st.widgets.iter().find(|w| matches!(w.kind, WidgetKind::Callout { .. })).unwrap();
        assert_eq!(w.lines, 0..6);
        // un bloc de code d'une citation se ferme quand la citation s'arrête
        let st = Structure::new("> ```\n> a\nb\n");
        assert!(st.lines[1].is_code());
        assert_eq!(st.lines[2].kind, LineKind::Text);
        assert_eq!(st.code_blocks[0], 0..9);
    }

    #[test]
    fn toc_markers_and_their_options() {
        let o = |levels, local| Some(TocOptions { levels, local });
        assert_eq!(parse_toc_line("[TOC]"), o(None, false));
        assert_eq!(parse_toc_line("[[_TOC_]]"), o(None, false));
        assert_eq!(parse_toc_line("<!-- toc -->"), o(None, false));
        assert_eq!(parse_toc_line("[TOC niveaux=2 local]"), o(Some(2), true));
        assert_eq!(parse_toc_line("[[toc levels=3]]"), o(Some(3), false));
        assert_eq!(parse_toc_line("<!-- toc local=oui max=1 -->"), o(Some(1), true));
        assert_eq!(parse_toc_line("[TOC chapitre local=non]"), o(None, false));
        // une option inconnue ou une valeur invalide : du texte
        assert_eq!(parse_toc_line("[TOC couleur=bleu]"), None);
        assert_eq!(parse_toc_line("[TOC niveaux=0]"), None);
        assert_eq!(parse_toc_line("[TOC local=peut-être]"), None);
        assert_eq!(parse_toc_line("[tocs]"), None);
        let tb = |done, local, tags: &[&str]| Some(TaskBlockOptions { done, local, tags: tags.iter().map(|s| s.to_string()).collect(), people: vec![] });
        assert_eq!(parse_tasks_line("[todo @joachim @[Jean Dupont]]").unwrap().people, vec!["joachim", "jean dupont"]);
        assert_eq!(parse_tasks_line("[todo]"), tb(false, false, &[]));
        assert_eq!(parse_tasks_line("[DONE]"), tb(true, false, &[]));
        assert_eq!(parse_tasks_line("<!-- todo local #Urgent -->"), tb(false, true, &["urgent"]));
        assert_eq!(parse_tasks_line("[[done #a #b/c]]"), tb(true, false, &["a", "b/c"]));
        assert_eq!(parse_tasks_line("[todo bientôt]"), None);
        let m = parse_mention_line("[Mention local #projet @[Jean Dupont] todo]").unwrap();
        assert_eq!((m.local, m.tags, m.people, m.scope), (true, vec!["projet".to_string()], vec!["jean dupont".to_string()], MentionScope::Todo));
        assert_eq!(parse_mention_line("<!-- mentions -->").unwrap().scope, MentionScope::All);
        assert_eq!(parse_mention_line("[mention bientôt]"), None);
        assert_eq!(parse_mention_line("[todo]"), None);
        assert_eq!(parse_tasks_line("[todos]"), None);
        let st = Structure::new("# A\n\n[todo]\n\n- [ ] x\n");
        assert!(st.widgets.iter().any(|w| matches!(w.kind, WidgetKind::Tasks(_))));
    }

    #[test]
    fn classify_prefixes() {
        let c = classify("- [x] fait");
        assert_eq!(c.list.as_ref().unwrap().task, Some((2, 'x')));
        assert_eq!(classify("- [/] en cours").list.unwrap().task, Some((2, '/')));
        assert_eq!(classify("- [ab] non").list.unwrap().task, None);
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
        // une note incluse après « 3.1 » : ses titres (décalés d'un niveau sous le « ## ») continuent en 3.1.x
        let ns = st2.numbering_before(5);
        assert_eq!(ns.level(), 1);
        let inc = Structure::with_numbering("## x\n### y\n## z", &ns);
        let nos: Vec<_> = inc.lines.iter().map(|l| l.heading_no.clone().unwrap_or_default()).collect();
        assert_eq!(nos, ["3.1", "3.1.1", "3.2"]);
        // « - [ ] » : préfixe de gouttière
        let st = Structure::new("- [ ] a");
        assert_eq!(st.clamp_gutter(2), 6);
    }

    #[test]
    fn widget_blocks() {
        let t = "![chat|300](img/chat.png)\n\n```mermaid\ngraph TD\n```\n| a | b |\n|---|:-:|\n| 1 | 2 |\nfin\n> [!warning]- Attention\n> texte\n\n![[note#sec|400]]\n```rust\nfn x() {}";
        let st = Structure::new(t);
        let ks: Vec<_> = st.widgets.iter().map(|w| (w.lines.clone(), w.kind.clone())).collect();
        assert_eq!(
            ks,
            vec![
                (0..1, WidgetKind::Image { alt: "chat".into(), src: "img/chat.png".into(), width: Some(300.0), height: None }),
                (2..5, WidgetKind::Mermaid),
                (5..8, WidgetKind::Table),
                (9..11, WidgetKind::Callout { ty: "warning".into(), fold: Some('-'), title: "Attention".into() }),
                (12..13, WidgetKind::Embed { target: "note#sec".into(), size: Some("400".into()) }),
                (13..15, WidgetKind::Code { lang: "rust".into() }),
            ]
        );
        assert_eq!(st.lines[6].widget, Some(2));
        assert_eq!(st.lines[8].widget, None);
        assert_eq!(&t[st.widgets[1].range.clone()], "```mermaid\ngraph TD\n```");
        // frontmatter
        let st3 = Structure::new("---\ntitre: X\ntags: [a]\n---\n# T\n---\n");
        assert_eq!(st3.widgets[0].kind, WidgetKind::Frontmatter);
        assert_eq!(st3.widgets[0].lines, 0..4);
        assert_eq!(st3.lines[4].kind, LineKind::Heading(1));
        assert_eq!(st3.lines[5].kind, LineKind::Rule);
        // une image au milieu d'un texte n'est pas un bloc
        assert!(Structure::new("voir ![a](b.png) ici").widgets.is_empty());
    }

    #[test]
    fn mentions_and_what_they_are_not() {
        let names = |t: &str| mention_names(t);
        assert_eq!(names("Voir @joachim et @[Jean Dupont]."), vec!["joachim", "Jean Dupont"]);
        assert_eq!(names("(@léa) **@jean-luc.martin**"), vec!["léa", "jean-luc.martin"]);
        // ni adresse, ni code, ni lien, ni décorateur collé, ni chiffre, ni `\@`
        assert!(names("mail joachim@gmail.com, `@code`, [@cite](u), x@y, @2pm, \\@non, @ seul").is_empty());
        // `@[…](…)` est un lien précédé d'un @ ; `@[[note]]` un lien wiki
        assert!(names("@[texte](https://x.y) @[[note]] @[ref]: z").is_empty());
        let m = mentions_in("@[Jean Dupont : relire le chapitre 2] puis @[léa:valider] et @[Paul :]");
        let pairs: Vec<_> = m.iter().map(|m| (m.name.as_str(), m.action.as_deref())).collect();
        assert_eq!(pairs, vec![("Jean Dupont", Some("relire le chapitre 2")), ("léa", Some("valider")), ("Paul", None)]);
        assert!(mention_names("@[ : sans nom]").is_empty());
        let sp = inline_spans("à @[Jean Dupont] !");
        let m = sp.iter().find(|s| s.style == MENTION).unwrap();
        assert_eq!(m.marks, vec![4..5, 16..17]);
    }

    #[test]
    fn the_common_html_tags_are_inline_spans() {
        let t = "a <b>gras</b>, <kbd>Ctrl</kbd>+<kbd>C</kbd>, H<sub>2</sub>O, x<sup>2</sup>, <u>sous</u> <span style=\"color: #ff0000\">rouge</span> <a href=\"https://ex.com\">lien</a><br>fin <!-- caché --> `<b>code</b>` <x>inconnu</x> <b>ouvert";
        let sp = inline_spans(t);
        let got: Vec<_> = sp.iter().map(|s| (&t[s.range.clone()], s.style, s.marks.iter().map(|m| &t[m.clone()]).collect::<Vec<_>>())).collect();
        assert_eq!(
            got,
            vec![
                ("<b>gras</b>", BOLD, vec!["<b>", "</b>"]),
                ("<kbd>Ctrl</kbd>", KBD, vec!["<kbd>", "</kbd>"]),
                ("<kbd>C</kbd>", KBD, vec!["<kbd>", "</kbd>"]),
                ("<sub>2</sub>", SUB, vec!["<sub>", "</sub>"]),
                ("<sup>2</sup>", SUP, vec!["<sup>", "</sup>"]),
                ("<u>sous</u>", UNDER, vec!["<u>", "</u>"]),
                ("<span style=\"color: #ff0000\">rouge</span>", COLOR, vec!["<span style=\"color: #ff0000\">", "</span>"]),
                ("<a href=\"https://ex.com\">lien</a>", LINK, vec!["<a href=\"https://ex.com\">", "</a>"]),
                ("<br>", BR, vec!["<br>"]),
                ("<!-- caché -->", 0, vec!["<!-- caché -->"]),
                ("`<b>code</b>`", CODE, vec!["`", "`"]),
            ]
        );
        assert_eq!(sp.iter().find(|s| s.style == COLOR).unwrap().color, Some([255, 0, 0]));
        assert_eq!(sp.iter().find(|s| s.style == LINK).unwrap().url.as_deref(), Some("https://ex.com"));
        assert_eq!(css_color("Red"), Some([229, 57, 53]));
        assert_eq!(css_color("#0f0"), Some([0, 255, 0]));
        assert_eq!(css_color("rgb(1, 2, 3)"), Some([1, 2, 3]));
        let tag = parse_html_tag("<img src='a b.png' width=300 />").unwrap();
        assert_eq!((tag.name.as_str(), tag.attr("src"), tag.attr("width")), ("img", Some("a b.png"), Some("300")));
    }

    #[test]
    fn block_html_lines_images_rules_and_details() {
        let t = "<div align=\"center\">\n\n# Titre\n\n<img src=\"logo.png\" width=\"120px\" alt=\"Logo\">\n\n</div>\n\n<hr>\n\n<details>\n<summary>Plus <b>de</b> détails</summary>\n\nCaché\n\n</details>\n\n<p align=\"center\"><img src=\"b.png\"></p>\n\nfin <div>\n";
        let st = Structure::new(t);
        let line = |s: &str| st.lines.iter().position(|l| &t[l.start..l.end] == s).unwrap();
        for s in ["<div align=\"center\">", "</div>", "<details>", "<summary>Plus <b>de</b> détails</summary>", "</details>"] {
            assert!(st.lines[line(s)].html_only, "{s}");
        }
        assert!(!st.lines[line("fin <div>")].html_only);
        assert!(st.lines[line("# Titre")].centered);
        assert!(st.lines[line("<img src=\"logo.png\" width=\"120px\" alt=\"Logo\">")].centered);
        assert!(!st.lines[line("Caché")].centered);
        assert!(st.lines[line("<p align=\"center\"><img src=\"b.png\"></p>")].centered);
        assert_eq!(st.lines[line("<hr>")].kind, LineKind::Rule);
        let kinds: Vec<_> = st.widgets.iter().map(|w| (&t[w.range.clone()], w.kind.clone())).collect();
        assert!(kinds.contains(&("<img src=\"logo.png\" width=\"120px\" alt=\"Logo\">", WidgetKind::Image { alt: "Logo".into(), src: "logo.png".into(), width: Some(120.0), height: None })));
        assert!(kinds.contains(&("<p align=\"center\"><img src=\"b.png\"></p>", WidgetKind::Image { alt: String::new(), src: "b.png".into(), width: None, height: None })));
        let d = st.widgets.iter().find(|w| matches!(w.kind, WidgetKind::Callout { .. })).unwrap();
        assert_eq!(d.kind, WidgetKind::Callout { ty: "details".into(), fold: Some('-'), title: "Plus de détails".into() });
        assert_eq!(&t[d.range.clone()], "<details>\n<summary>Plus <b>de</b> détails</summary>\n\nCaché\n\n</details>");
        let open = Structure::new("<details open><summary>T</summary>\nx\n</details>\n");
        assert_eq!(open.widgets[0].kind, WidgetKind::Callout { ty: "details".into(), fold: Some('+'), title: "T".into() });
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

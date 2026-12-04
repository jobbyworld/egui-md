//! Bloc `Text` : mise en forme (layouter), décorations peintes, raccourcis d'édition.
//!
//! Principe : le texte Markdown reste *tel quel* dans le buffer ; les marqueurs (`#`, `**`, `[`…)
//! sont masqués en police ~0 hors de la ligne du curseur, sans changer le nombre de caractères,
//! donc sans casser la correspondance curseur ↔ galley.

use crate::theme::Theme;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{
    Color32, Context, FontId, Id, Key, Modifiers, Stroke, TextFormat, text_edit::TextEditState,
};
use std::sync::Arc;

const TINY: f32 = 0.5;

fn hidden(th: &Theme, active: bool, size: f32) -> TextFormat {
    if active {
        TextFormat {
            font_id: FontId::proportional(size),
            color: th.weak,
            ..Default::default()
        }
    } else {
        TextFormat {
            font_id: FontId::proportional(TINY),
            color: Color32::TRANSPARENT,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy)]
struct Base {
    size: f32,
    color: Color32,
    italic: bool,
    strike: bool,
}

impl Base {
    fn fmt(&self) -> TextFormat {
        TextFormat {
            font_id: FontId::proportional(self.size),
            color: self.color,
            italics: self.italic,
            strikethrough: if self.strike {
                Stroke::new(1.0, self.color)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        }
    }
}

/// `[texte](url)` en `s[i..]` → (fin du texte, fin du lien)
fn link_at(s: &str, i: usize) -> Option<(usize, usize)> {
    let rest = &s[i..];
    let close = rest.find("](")?;
    if rest[1..close].contains('[') {
        return None;
    }
    let end = rest[close..].find(')')? + close;
    Some((i + close, i + end + 1))
}

/// `[[cible#section|alias]]` en `s[i..]` (hors `![[…]]`, bloc d'inclusion) → fin (en octets, exclue)
fn wiki_at(s: &str, i: usize) -> Option<usize> {
    let rest = &s[i..];
    if !rest.starts_with("[[") || (i > 0 && s.as_bytes()[i - 1] == b'!') {
        return None;
    }
    let close = rest.find("]]")?;
    let inner = &rest[2..close];
    if inner.trim().is_empty() || inner.contains(['[', ']', '\n']) {
        return None;
    }
    Some(i + close + 2)
}

/// Découpe l'intérieur d'un wikilink : (cible, section, alias)
pub fn wiki_parts(inner: &str) -> (&str, Option<&str>, Option<&str>) {
    let (main, alias) = match inner.split_once('|') {
        Some((m, a)) => (m, Some(a.trim())),
        None => (inner, None),
    };
    match main.split_once('#') {
        Some((t, sec)) => (t.trim(), Some(sec.trim()), alias),
        None => (main.trim(), None, alias),
    }
}

/// Wikilink repéré dans un texte (positions en caractères).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiLink {
    /// début de `[[` et fin de `]]`
    pub start: usize,
    pub end: usize,
    pub target: String,
    pub section: Option<String>,
    pub alias: Option<String>,
}

pub fn wikilinks(text: &str) -> Vec<WikiLink> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(p) = text[i..].find("[[") {
        let at = i + p;
        if let Some(end) = wiki_at(text, at) {
            let (t, sec, al) = wiki_parts(&text[at + 2..end - 2]);
            out.push(WikiLink {
                start: text[..at].chars().count(),
                end: text[..end].chars().count(),
                target: t.to_string(),
                section: sec.map(str::to_string),
                alias: al.filter(|a| !a.is_empty()).map(str::to_string),
            });
            i = end;
        } else {
            i = at + 2;
        }
    }
    out
}

thread_local! {
    /// l'hôte sait-il si la cible d'un wikilink existe ? (positionné à chaque frame par `show`)
    static WIKI_EXISTS: std::cell::RefCell<Option<std::rc::Rc<dyn Fn(&str) -> Option<bool>>>> = const { std::cell::RefCell::new(None) };
}

pub fn set_wiki_exists(f: Option<std::rc::Rc<dyn Fn(&str) -> Option<bool>>>) {
    WIKI_EXISTS.with(|w| *w.borrow_mut() = f);
}

fn wiki_exists(target: &str) -> bool {
    WIKI_EXISTS.with(|w| w.borrow().as_ref().and_then(|f| f(target)).unwrap_or(true))
}

/// Début (en caractères) du `[[` ouvert et non fermé avant `caret`, avec la requête saisie.
pub fn open_wiki(text: &str, caret: usize) -> Option<(usize, String)> {
    let bp = byte_of(text, caret);
    let ls = text[..bp].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[ls..bp];
    let open = line.rfind("[[")?;
    let q = &line[open + 2..];
    if q.contains(['[', ']', '#', '|']) {
        return None;
    }
    // déjà fermé (`[[abc|]]` avec le curseur dedans) : pas de complétion
    let after = &text[bp..text[bp..].find('\n').map_or(text.len(), |i| bp + i)];
    if after.find("]]").is_some_and(|c| !after[..c].contains("[[")) {
        return None;
    }
    Some((text[..ls + open].chars().count(), q.to_string()))
}

/// Inline : `**gras**`, `*italique*`, `~~barré~~`, `` `code` ``, `[lien](url)`.
fn inline(job: &mut LayoutJob, s: &str, base: Base, th: &Theme, active: bool) {
    let (mut bold, mut ital, mut strike, mut code) = (false, false, base.strike, false);
    let mut buf = String::new();
    let b = s.as_bytes();
    let mut i = 0;

    macro_rules! flush {
        () => {
            if !buf.is_empty() {
                let mut f = Base {
                    italic: base.italic || ital,
                    strike,
                    color: if bold { th.strong } else { base.color },
                    ..base
                }
                .fmt();
                if code {
                    f.font_id = th.mono.clone();
                    f.background = th.code_bg;
                    f.color = th.text;
                }
                job.append(&buf, 0.0, f);
                buf.clear();
            }
        };
    }

    while i < s.len() {
        let rest = &s[i..];
        if code {
            if rest.starts_with('`') {
                flush!();
                job.append("`", 0.0, hidden(th, active, base.size));
                code = false;
                i += 1;
                continue;
            }
        } else if rest.starts_with("**") {
            flush!();
            job.append("**", 0.0, hidden(th, active, base.size));
            bold = !bold;
            i += 2;
            continue;
        } else if rest.starts_with("~~") {
            flush!();
            job.append("~~", 0.0, hidden(th, active, base.size));
            strike = !strike;
            i += 2;
            continue;
        } else if rest.starts_with('*') {
            let next_space = b.get(i + 1).is_none_or(|c| c.is_ascii_whitespace());
            let prev_space = i == 0 || b[i - 1].is_ascii_whitespace();
            if (!ital && !next_space) || (ital && !prev_space) {
                flush!();
                job.append("*", 0.0, hidden(th, active, base.size));
                ital = !ital;
                i += 1;
                continue;
            }
        } else if rest.starts_with('`') {
            flush!();
            job.append("`", 0.0, hidden(th, active, base.size));
            code = true;
            i += 1;
            continue;
        } else if rest.starts_with("[[") && wiki_at(s, i).is_some() {
            let end = wiki_at(s, i).unwrap();
            let inner = &s[i + 2..end - 2];
            let (target, _, alias) = wiki_parts(inner);
            flush!();
            let ok = wiki_exists(target);
            let color = if ok {
                th.link
            } else {
                Color32::from_rgb(214, 140, 70)
            };
            let mut f = Base { color, ..base }.fmt();
            f.underline = if ok {
                Stroke::new(1.0, color)
            } else {
                Stroke::new(1.0, color.gamma_multiply(0.6))
            };
            job.append("[[", 0.0, hidden(th, active, base.size));
            match alias.filter(|a| !a.is_empty()) {
                Some(a) => {
                    // `cible|` masqué, l'alias reste visible
                    let cut = inner.rfind('|').map_or(0, |p| p + 1);
                    let alias_start = cut + inner[cut..].len() - inner[cut..].trim_start().len();
                    job.append(&inner[..alias_start], 0.0, hidden(th, active, base.size));
                    job.append(&inner[alias_start..], 0.0, f);
                    let _ = a;
                }
                None => job.append(inner, 0.0, f),
            }
            job.append("]]", 0.0, hidden(th, active, base.size));
            i = end;
            continue;
        } else if rest.starts_with('[') {
            if let Some((text_end, link_end)) = link_at(s, i) {
                flush!();
                job.append("[", 0.0, hidden(th, active, base.size));
                let mut f = Base {
                    color: th.link,
                    ..base
                }
                .fmt();
                f.underline = Stroke::new(1.0, th.link);
                job.append(&s[i + 1..text_end], 0.0, f);
                job.append(&s[text_end..link_end], 0.0, hidden(th, active, base.size));
                i = link_end;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush!();
}

pub struct Marker {
    pub indent: usize,
    /// longueur en octets du marqueur (indent + puce + espace)
    pub len: usize,
    pub kind: MarkerKind,
}

#[derive(PartialEq, Clone, Debug)]
pub enum MarkerKind {
    Bullet(char),
    Ordered(u32, char),
    Task(char),
    Quote,
}

/// Marqueur de liste/citation en début de ligne.
pub fn marker(line: &str) -> Option<Marker> {
    let t = line.trim_start_matches(' ');
    let indent = line.len() - t.len();
    if t.starts_with('>') {
        let mut n = 0;
        let mut r = t;
        while let Some(x) = r.strip_prefix('>') {
            n += 1;
            r = x.strip_prefix(' ').unwrap_or(x);
        }
        let _ = n;
        return Some(Marker {
            indent,
            len: line.len() - r.len(),
            kind: MarkerKind::Quote,
        });
    }
    if let Some(c) = t.chars().next().filter(|c| matches!(c, '-' | '*' | '+')) {
        if t[1..].starts_with(' ') {
            let after = &t[2..];
            if after.starts_with("[ ]") || after.starts_with("[x]") || after.starts_with("[X]") {
                let sep = after[3..].starts_with(' ') as usize;
                return Some(Marker {
                    indent,
                    len: indent + 2 + 3 + sep,
                    kind: MarkerKind::Task(c),
                });
            }
            return Some(Marker {
                indent,
                len: indent + 2,
                kind: MarkerKind::Bullet(c),
            });
        }
    }
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && d < 10 {
        if let Some(sep) = t[d..].chars().next().filter(|c| matches!(c, '.' | ')')) {
            if t[d + 1..].starts_with(' ') {
                return Some(Marker {
                    indent,
                    len: indent + d + 2,
                    kind: MarkerKind::Ordered(t[..d].parse().unwrap_or(1), sep),
                });
            }
        }
    }
    None
}

fn is_hr(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

/// `lead_task` : la 1re ligne commence par `[ ] ` / `[x] ` (item de liste dont le marqueur est géré par le conteneur).
pub fn lead_task_of(text: &str) -> Option<bool> {
    if text.starts_with("[ ] ") || text.starts_with("[ ]\n") || text == "[ ]" {
        Some(false)
    } else if text.starts_with("[x] ") || text.starts_with("[X] ") || text.starts_with("[x]\n") {
        Some(true)
    } else {
        None
    }
}

pub fn layout(
    ui: &egui::Ui,
    text: &str,
    wrap: f32,
    caret_line: Option<usize>,
    th: &Theme,
    lead_task: bool,
    folded_lines: Option<&[bool]>,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let body = Base {
        size: th.base,
        color: th.text,
        italic: false,
        strike: false,
    };
    for (li, raw) in text.split_inclusive('\n').enumerate() {
        let active = Some(li) == caret_line;
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let nl = &raw[line.len()..];
        // ligne d'une section repliée : conservée dans le texte (les décalages ne changent pas), mais invisible
        if folded_lines.is_some_and(|h| h.get(li).copied().unwrap_or(false)) {
            job.append(
                raw,
                0.0,
                TextFormat {
                    font_id: FontId::proportional(TINY),
                    color: Color32::TRANSPARENT,
                    ..Default::default()
                },
            );
            continue;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if li == 0 && lead_task && line.len() >= 3 {
            let checked = !line.starts_with("[ ]");
            job.append(
                &line[..3],
                0.0,
                TextFormat {
                    font_id: FontId::proportional(th.base),
                    color: Color32::TRANSPARENT,
                    ..Default::default()
                },
            );
            let b = if checked {
                Base {
                    color: th.weak,
                    strike: true,
                    ..body
                }
            } else {
                body
            };
            inline(&mut job, &line[3..], b, th, active);
        } else if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            job.append(&line[..hashes + 1], 0.0, hidden(th, active, th.base));
            let b = Base {
                size: th.heading_size(hashes),
                color: th.strong,
                ..body
            };
            inline(&mut job, &line[hashes + 1..], b, th, active);
        } else if is_hr(line) {
            let f = if active {
                hidden(th, true, th.base)
            } else {
                TextFormat {
                    font_id: FontId::proportional(th.base),
                    color: Color32::TRANSPARENT,
                    ..Default::default()
                }
            };
            job.append(line, 0.0, f);
        } else if let Some(m) = marker(line) {
            job.append(&line[..m.indent], 0.0, body.fmt());
            let rest = &line[m.len..];
            match m.kind {
                MarkerKind::Quote => {
                    let f = if active {
                        hidden(th, true, th.base)
                    } else {
                        TextFormat {
                            font_id: FontId::proportional(th.base),
                            color: Color32::TRANSPARENT,
                            ..Default::default()
                        }
                    };
                    job.append(&line[m.indent..m.len], 0.0, f);
                    inline(
                        &mut job,
                        rest,
                        Base {
                            italic: true,
                            color: th.weak,
                            ..body
                        },
                        th,
                        active,
                    );
                }
                MarkerKind::Bullet(_) => {
                    job.append(
                        "• ",
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(th.base),
                            color: th.weak,
                            ..Default::default()
                        },
                    );
                    inline(&mut job, rest, body, th, active);
                }
                MarkerKind::Ordered(..) => {
                    job.append(
                        &line[m.indent..m.len],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(th.base),
                            color: th.weak,
                            ..Default::default()
                        },
                    );
                    inline(&mut job, rest, body, th, active);
                }
                MarkerKind::Task(_) => {
                    job.append(
                        &line[m.indent..m.indent + 2],
                        0.0,
                        hidden(th, active, th.base),
                    );
                    let checked = !line[m.indent + 2..].starts_with("[ ]");
                    // `[ ]` garde sa largeur : la case est peinte par-dessus
                    job.append(
                        &line[m.indent + 2..m.indent + 5],
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(th.base),
                            color: Color32::TRANSPARENT,
                            ..Default::default()
                        },
                    );
                    job.append(&line[m.indent + 5..m.len], 0.0, body.fmt());
                    let b = if checked {
                        Base {
                            color: th.weak,
                            strike: true,
                            ..body
                        }
                    } else {
                        body
                    };
                    inline(&mut job, rest, b, th, active);
                }
            }
        } else {
            inline(&mut job, line, body, th, active);
        }
        if !nl.is_empty() {
            job.append(nl, 0.0, body.fmt());
        }
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Deco {
    /// `[` de la case, en caractères
    Task {
        off: usize,
        checked: bool,
    },
    Hr {
        start: usize,
        end: usize,
    },
    Quote {
        start: usize,
        end: usize,
    },
}

pub fn decorations(text: &str, lead_task: bool) -> Vec<Deco> {
    let mut out = vec![];
    let mut off = 0;
    for (li, raw) in text.split_inclusive('\n').enumerate() {
        if li == 0 && lead_task {
            out.push(Deco::Task {
                off: 0,
                checked: !raw.starts_with("[ ]"),
            });
            off += raw.chars().count();
            continue;
        }
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let n = line.chars().count();
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if !((1..=6).contains(&hashes) && line[hashes..].starts_with(' ')) {
            if is_hr(line) {
                out.push(Deco::Hr {
                    start: off,
                    end: off + n,
                });
            } else if let Some(m) = marker(line) {
                match m.kind {
                    MarkerKind::Task(_) => out.push(Deco::Task {
                        off: off + line[..m.indent + 2].chars().count(),
                        checked: !line[m.indent + 2..].starts_with("[ ]"),
                    }),
                    MarkerKind::Quote => out.push(Deco::Quote {
                        start: off,
                        end: off + n,
                    }),
                    _ => {}
                }
            }
        }
        off += raw.chars().count();
    }
    out
}

/// Liens `[texte](url)` : (début, fin) du texte en caractères, url.
pub fn links(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    let mut i = 0;
    while let Some(p) = text[i..].find('[') {
        let at = i + p;
        if let Some((te, le)) = link_at(text, at) {
            let a = text[..at + 1].chars().count();
            let b = text[..te].chars().count();
            out.push((a, b, text[te + 2..le - 1].to_string()));
            i = le;
        } else {
            i = at + 1;
        }
    }
    out
}

/// Entrée en fin d'une ligne ```` ```lang ```` (ouvrante) : insère la fence fermante, curseur entre les deux.
/// Évite qu'une fence non fermée avale la suite du bloc (le titre suivant, par ex.).
/// `p` = curseur en caractères. Retourne (nouveau curseur en caractères).
pub fn auto_close_fence(buf: &mut String, p: usize) -> Option<usize> {
    let bp = byte_of(buf, p);
    let ls = buf[..bp].rfind('\n').map_or(0, |i| i + 1);
    let le = buf[bp..].find('\n').map_or(buf.len(), |i| bp + i);
    if bp != le {
        return None; // pas en fin de ligne
    }
    let line = &buf[ls..le];
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|x| *x == c).count();
    if n < 3 || (c == '`' && t[n..].contains('`')) {
        return None;
    }
    // déjà à l'intérieur d'une fence ? (nombre pair de fences avant cette ligne = on ouvre)
    let before = buf[..ls].lines().filter(|l| {
        let lt = l.trim_start_matches(' ');
        let k = lt.chars().take_while(|x| *x == c).count();
        l.len() - lt.len() <= 3 && k >= 3
    });
    if before.count() % 2 == 1 {
        return None;
    }
    let indent = &line[..line.len() - t.len()];
    let fence: String = std::iter::repeat_n(c, n).collect();
    let ins = format!("\n\n{indent}{fence}");
    buf.insert_str(le, &ins);
    Some(p + 1)
}

/// Nombre impair de lignes-fences : une fence est ouverte et pas fermée.
pub fn has_unclosed_fence(s: &str) -> bool {
    let mut open: Option<(char, usize)> = None;
    for l in s.lines() {
        let t = l.trim_start_matches(' ');
        if l.len() - t.len() > 3 {
            continue;
        }
        let Some(c) = t.chars().next().filter(|c| *c == '`' || *c == '~') else {
            continue;
        };
        let n = t.chars().take_while(|x| *x == c).count();
        if n < 3 {
            continue;
        }
        match open {
            None if !(c == '`' && t[n..].contains('`')) => open = Some((c, n)),
            Some((oc, on)) if oc == c && n >= on && t[n..].trim().is_empty() => open = None,
            _ => {}
        }
    }
    open.is_some()
}

pub fn byte_of(s: &str, ch: usize) -> usize {
    s.char_indices().nth(ch).map_or(s.len(), |(b, _)| b)
}

pub fn line_of(text: &str, ch: usize) -> usize {
    text.chars().take(ch).filter(|c| *c == '\n').count()
}

pub fn cursor(ctx: &Context, id: Id) -> Option<(usize, usize)> {
    TextEditState::load(ctx, id)?
        .cursor
        .char_range()
        .map(|r| (r.primary.index.0, r.secondary.index.0))
}

pub fn set_cursor(ctx: &Context, id: Id, primary: usize, secondary: usize) {
    let mut s = TextEditState::load(ctx, id).unwrap_or_default();
    s.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(secondary),
        CCursor::new(primary),
    )));
    s.store(ctx, id);
}

/// `marker` autour de la sélection (ou retiré s'il y est déjà).
pub fn toggle_wrap(buf: &mut String, a: usize, b: usize, m: &str) -> (usize, usize) {
    let (ba, bb) = (byte_of(buf, a), byte_of(buf, b));
    let ml = m.len();
    if ba >= ml && buf[..ba].ends_with(m) && buf[bb..].starts_with(m) {
        buf.replace_range(bb..bb + ml, "");
        buf.replace_range(ba - ml..ba, "");
        (a - m.chars().count(), b - m.chars().count())
    } else {
        buf.insert_str(bb, m);
        buf.insert_str(ba, m);
        (a + m.chars().count(), b + m.chars().count())
    }
}

/// Raccourcis avant que le `TextEdit` ne voie les touches. Retourne `true` si `buf` a changé.
pub fn handle_keys(ctx: &Context, id: Id, buf: &mut String) -> bool {
    if handle_move_keys(ctx, id, buf) {
        return true;
    }
    let Some((p, s)) = cursor(ctx, id) else {
        return false;
    };
    let (a, b) = (p.min(s), p.max(s));
    let mut changed = false;

    for (key, m) in [(Key::B, "**"), (Key::I, "*"), (Key::E, "`")] {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
            let (na, nb) = toggle_wrap(buf, a, b, m);
            set_cursor(ctx, id, nb, na);
            return true;
        }
    }

    // ligne du curseur
    let bp = byte_of(buf, p);
    let ls = buf[..bp].rfind('\n').map_or(0, |i| i + 1);
    let le = buf[bp..].find('\n').map_or(buf.len(), |i| bp + i);
    let line = buf[ls..le].to_string();

    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
        if let Some(Marker {
            indent,
            kind: MarkerKind::Task(_),
            ..
        }) = marker(&line)
        {
            let at = ls + indent + 3;
            let c = if &buf[at..at + 1] == " " { "x" } else { " " };
            buf.replace_range(at..at + 1, c);
            return true;
        }
        return false;
    }

    let enter = ctx.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none());
    if enter && a == b {
        if let Some(np) = auto_close_fence(buf, p) {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            set_cursor(ctx, id, np, np);
            return true;
        }
        if let Some(m) = marker(&line) {
            if bp - ls >= m.len {
                let empty = line[m.len..].trim().is_empty();
                ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                if empty {
                    buf.replace_range(ls..le, "");
                    set_cursor(
                        ctx,
                        id,
                        buf[..ls].chars().count(),
                        buf[..ls].chars().count(),
                    );
                } else {
                    let ind = &line[..m.indent];
                    let next = match m.kind {
                        MarkerKind::Bullet(c) => format!("{ind}{c} "),
                        MarkerKind::Task(c) => format!("{ind}{c} [ ] "),
                        MarkerKind::Ordered(n, c) => format!("{ind}{}{c} ", n + 1),
                        MarkerKind::Quote => line[..m.len].to_string(),
                    };
                    let ins = format!("\n{next}");
                    buf.insert_str(bp, &ins);
                    let np = p + ins.chars().count();
                    set_cursor(ctx, id, np, np);
                }
                return true;
            }
        }
    }

    // Tab / Maj+Tab sur une ligne de liste : indentation
    let on_list = marker(&line).is_some_and(|m| !matches!(m.kind, MarkerKind::Quote));
    if on_list {
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
            let rm = line.chars().take(2).take_while(|c| *c == ' ').count();
            if rm > 0 {
                buf.replace_range(ls..ls + rm, "");
                set_cursor(ctx, id, p.saturating_sub(rm), s.saturating_sub(rm));
                changed = true;
            }
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            buf.insert_str(ls, "  ");
            set_cursor(ctx, id, p + 2, s + 2);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers() {
        assert_eq!(marker("- a").unwrap().kind, MarkerKind::Bullet('-'));
        assert_eq!(marker("  * [x] t").unwrap().kind, MarkerKind::Task('*'));
        assert_eq!(marker("12. a").unwrap().kind, MarkerKind::Ordered(12, '.'));
        assert_eq!(marker("> > q").unwrap().len, 4);
        assert!(marker("texte").is_none());
        assert!(marker("-a").is_none());
    }

    #[test]
    fn format_ops() {
        let mut s = "un deux trois".to_string();
        assert_eq!(apply_format(&mut s, 3, 7, "b"), (5, 9));
        assert_eq!(s, "un **deux** trois");
        let mut s = "mot".to_string();
        let (a, b) = apply_format(&mut s, 0, 3, "link");
        assert_eq!(s, "[mot](url)");
        assert_eq!(&s[a..b], "url");
        let mut s = "a\nb\nc".to_string();
        apply_format(&mut s, 0, 3, "ul");
        assert_eq!(s, "- a\n- b\nc");
        apply_format(&mut s, 0, 0, "h2");
        assert_eq!(s, "## - a\n- b\nc");
        apply_format(&mut s, 0, 0, "p");
        assert_eq!(s, "- a\n- b\nc");
        // case à cocher : « - » devient « - [ ] », puis on retire
        apply_format(&mut s, 0, 7, "task");
        assert_eq!(s, "- [ ] a\n- [ ] b\nc");
        apply_format(&mut s, 0, 0, "task");
        assert_eq!(s, "a\n- [ ] b\nc");
        let mut s = "- [x] fait\nautre".to_string();
        apply_format(&mut s, 0, 12, "task");
        assert_eq!(s, "- [x] fait\n- [ ] autre");
    }

    #[test]
    fn emoji_completion() {
        assert_eq!(open_emoji("salut :smi", 10), Some((6, "smi".into())));
        assert_eq!(open_emoji("http://x", 8), None);
        assert_eq!(open_emoji("12:30", 5), None);
        assert_eq!(open_emoji("a :s", 4), None, "2 caractères minimum");
        #[cfg(feature = "emoji")]
        {
            let m = emoji_matches("smile", 8);
            assert!(m.iter().any(|(_, e)| e == "😄"), "{m:?}");
        }
    }

    #[test]
    fn slash_menu() {
        assert_eq!(open_slash("/ta", 3), Some((0, "ta".into())));
        assert_eq!(open_slash("abc\n  /h", 8), Some((6, "h".into())));
        assert_eq!(open_slash("a /b", 4), None);
        assert_eq!(open_slash("/usr/bin", 8), None);
        let m = slash_matches("tab");
        assert!(m.iter().any(|(l, _)| l == "Tableau"));
        assert!(slash_matches("zzzz").is_empty());
        assert!(slash_matches("").len() > 10);
        let mut s = "texte\n/code".to_string();
        let c = insert_snippet(
            &mut s,
            6,
            11,
            &slash_matches("code")
                .iter()
                .find(|(l, _)| l == "Bloc de code")
                .unwrap()
                .1,
        );
        assert_eq!(s, "texte\n\n```\n\n```\n");
        assert_eq!(&s[..s.char_indices().nth(c).unwrap().0], "texte\n\n```\n");
        let mut s = "/h1".to_string();
        assert_eq!(insert_snippet(&mut s, 0, 3, "# $0"), 2);
        assert_eq!(s, "# ");
    }

    #[test]
    fn move_lines_ops() {
        let mut s = "a\nbb\nccc".to_string();
        // curseur sur « bb » (caractère 3) : monte
        assert_eq!(move_lines(&mut s, 3, 3, true), Some(-2));
        assert_eq!(s, "bb\na\nccc");
        assert_eq!(move_lines(&mut s, 0, 0, true), None);
        // descend deux lignes sélectionnées (a..ccc) : impossible en bas
        let mut s = "a\nb\nc\nd".to_string();
        assert_eq!(move_lines(&mut s, 0, 3, false), Some(2));
        assert_eq!(s, "c\na\nb\nd");
        assert_eq!(move_lines(&mut s, 6, 6, false), None);
        // sélection finissant en début de ligne : ne prend pas cette ligne
        let mut s = "a\nb\nc".to_string();
        assert_eq!(move_lines(&mut s, 0, 2, false), Some(2));
        assert_eq!(s, "b\na\nc");
    }

    #[test]
    fn wikilinks_parse() {
        let t = "voir [[Note#Sec|alias]] et ![[inclus]] puis [[b]]";
        let w = wikilinks(t);
        assert_eq!(w.len(), 2);
        assert_eq!(
            (
                w[0].target.as_str(),
                w[0].section.as_deref(),
                w[0].alias.as_deref()
            ),
            ("Note", Some("Sec"), Some("alias"))
        );
        assert_eq!(w[1].target, "b");
        assert_eq!(&t[..], t);
        assert_eq!(open_wiki("a [[no", 6), Some((2, "no".into())));
        assert_eq!(open_wiki("a [[no]] x", 10), None);
        assert_eq!(open_wiki("a [[no#s", 8), None);
        assert_eq!(open_wiki("a [[Acc]] x", 7), None, "lien déjà fermé");
    }

    #[test]
    fn deco_and_links() {
        let t = "# T\n- [ ] a [l](http://x)\n> q\n---\n";
        let d = decorations(t, false);
        assert_eq!(
            d[0],
            Deco::Task {
                off: 6,
                checked: false
            }
        );
        assert!(matches!(d[1], Deco::Quote { .. }));
        assert!(matches!(d[2], Deco::Hr { .. }));
        let l = links(t);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].2, "http://x");
        let chars: Vec<char> = t.chars().collect();
        assert_eq!(chars[l[0].0], 'l');
    }

    #[test]
    fn fence_autoclose() {
        let mut s = "texte\n```rust\n## Titre\n".to_string();
        let p = "texte\n```rust".chars().count();
        let np = auto_close_fence(&mut s, p).unwrap();
        assert_eq!(s, "texte\n```rust\n\n```\n## Titre\n");
        assert_eq!(np, p + 1);
        // pas en fin de ligne / pas une fence / déjà dans une fence
        let mut t = "```rust x".to_string();
        assert!(auto_close_fence(&mut t, 3).is_none());
        let mut u = "```a\nx\n```".to_string();
        let n = u.chars().count();
        assert!(auto_close_fence(&mut u, n).is_none());
        let mut v = "a ``` b".to_string();
        assert!(auto_close_fence(&mut v, 7).is_none());
    }

    #[test]
    fn unclosed_fence_detection() {
        assert!(has_unclosed_fence("a\n```"));
        assert!(has_unclosed_fence("a\n```rust\nx\n"));
        assert!(!has_unclosed_fence("a\n```rust\nx\n```\nb"));
        assert!(!has_unclosed_fence("texte ``` inline"));
        assert!(has_unclosed_fence("````\n```\nx\n```\n"));
    }

    #[test]
    fn wrap_toggle() {
        let mut s = "abc".to_string();
        let (a, b) = toggle_wrap(&mut s, 0, 3, "**");
        assert_eq!((s.as_str(), a, b), ("**abc**", 2, 5));
        let (a, b) = toggle_wrap(&mut s, a, b, "**");
        assert_eq!((s.as_str(), a, b), ("abc", 0, 3));
    }
}

/// Opérations de la barre de format (et raccourcis) sur la sélection `[a, b)` (caractères) de `buf`.
/// Retourne la nouvelle sélection (ancre, tête) en caractères.
pub fn apply_format(buf: &mut String, a: usize, b: usize, op: &str) -> (usize, usize) {
    match op {
        "b" | "i" | "s" | "c" => {
            let m = match op {
                "b" => "**",
                "i" => "*",
                "s" => "~~",
                _ => "`",
            };
            let (na, nb) = toggle_wrap(buf, a, b, m);
            (na, nb)
        }
        "link" => {
            let (ba, bb) = (byte_of(buf, a), byte_of(buf, b));
            buf.insert_str(bb, "](url)");
            buf.insert(ba, '[');
            // sélectionne « url » pour la remplacer directement
            (b + 3, b + 6)
        }
        _ => {
            // opérations de ligne : sur toutes les lignes touchées par la sélection
            let bp = byte_of(buf, a);
            let ls = buf[..bp].rfind('\n').map_or(0, |i| i + 1);
            let be = byte_of(buf, b);
            let le = buf[be..].find('\n').map_or(buf.len(), |i| be + i);
            let lines: Vec<&str> = buf[ls..le].split('\n').collect();
            let strip = |l: &str| -> String {
                let t = l.trim_start_matches('#');
                if t.len() != l.len() && t.starts_with(' ') {
                    t[1..].to_string()
                } else {
                    l.to_string()
                }
            };
            let all = |p: &str| lines.iter().all(|l| l.starts_with(p));
            let is_task = |l: &str| {
                l.starts_with("- [ ] ") || l.starts_with("- [x] ") || l.starts_with("- [X] ")
            };
            let all_tasks = lines.iter().all(|l| is_task(l));
            let new: Vec<String> = lines
                .iter()
                .map(|l| match op {
                    "h1" => format!("# {}", strip(l)),
                    "h2" => format!("## {}", strip(l)),
                    "h3" => format!("### {}", strip(l)),
                    "p" => strip(l),
                    "task" if all_tasks => l[6..].to_string(),
                    "task" if is_task(l) => l.to_string(),
                    "task" => format!("- [ ] {}", l.strip_prefix("- ").unwrap_or(l)),
                    "ul" if all("- ") => l[2..].to_string(),
                    "ul" => format!("- {l}"),
                    "quote" if all("> ") => l[2..].to_string(),
                    "quote" => format!("> {l}"),
                    _ => l.to_string(),
                })
                .collect();
            let joined = new.join("\n");
            buf.replace_range(ls..le, &joined);
            let start = buf[..ls].chars().count();
            let end = start + joined.chars().count();
            (start, end)
        }
    }
}

/// `:requête` ouvert avant `caret` (≥ 2 caractères, déclencheur en début de mot) → (début du `:`, requête)
pub fn open_emoji(text: &str, caret: usize) -> Option<(usize, String)> {
    let bp = byte_of(text, caret);
    let ls = text[..bp].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[ls..bp];
    let colon = line.rfind(':')?;
    let q = &line[colon + 1..];
    if q.chars().count() < 2
        || !q
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'))
    {
        return None;
    }
    // pas au milieu d'un mot ou d'une URL (`http://`, `12:30`)
    if line[..colon]
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace() && !"([{\"'".contains(c))
    {
        return None;
    }
    Some((text[..ls + colon].chars().count(), q.to_string()))
}

/// Emojis dont un shortcode commence par (puis contient) `q` : (« 😄 smile », « 😄 »).
#[cfg(not(feature = "emoji"))]
pub fn emoji_matches(_q: &str, _max: usize) -> Vec<(String, String)> {
    Vec::new()
}

#[cfg(feature = "emoji")]
pub fn emoji_matches(q: &str, max: usize) -> Vec<(String, String)> {
    let q = q.to_lowercase();
    let mut pre = vec![];
    let mut inner = vec![];
    for e in emojis::iter() {
        let entry = |sc: &str| (format!("{}  :{sc}:", e.as_str()), e.as_str().to_string());
        if let Some(sc) = e.shortcodes().find(|s| s.starts_with(&q)) {
            pre.push(entry(sc));
        } else if let Some(sc) = e.shortcodes().find(|s| s.contains(&q)) {
            inner.push(entry(sc));
        }
    }
    pre.sort_by_key(|(l, _)| l.chars().count());
    pre.extend(inner);
    pre.truncate(max);
    pre
}

/// `/requête` en début de ligne (indentation permise), curseur à sa suite → (début du `/` en caractères, requête)
pub fn open_slash(text: &str, caret: usize) -> Option<(usize, String)> {
    let bp = byte_of(text, caret);
    let ls = text[..bp].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[ls..bp];
    let t = line.trim_start();
    let q = t.strip_prefix('/')?;
    if !q.chars().all(|c| c.is_alphanumeric() || c == '-') || q.chars().count() > 12 {
        return None;
    }
    let indent = line.len() - t.len();
    Some((text[..ls + indent].chars().count(), q.to_string()))
}

/// (libellé, mots-clés, snippet) ; `$0` = position du curseur ; `block` = doit commencer sur une ligne vide
const SLASH: &[(&str, &str, &str, bool)] = &[
    ("Titre 1", "h1 titre heading", "# $0", false),
    ("Titre 2", "h2 titre heading", "## $0", false),
    ("Titre 3", "h3 titre heading", "### $0", false),
    ("Liste à puces", "liste puces ul bullet", "- $0", false),
    ("Liste numérotée", "liste numerotee ol", "1. $0", false),
    ("Liste de tâches", "taches todo checkbox", "- [ ] $0", false),
    ("Citation", "citation quote", "> $0", false),
    ("Bloc de code", "code fence", "```\n$0\n```\n", true),
    (
        "Diagramme Mermaid",
        "mermaid diagramme schema",
        "```mermaid\ngraph TD\n    A[Début] --> B[Fin]$0\n```\n",
        true,
    ),
    (
        "Tableau",
        "tableau table",
        "| Colonne 1 | Colonne 2 |\n|-----------|-----------|\n| $0 |  |\n",
        true,
    ),
    (
        "Callout : note",
        "callout note admonition",
        "> [!note] $0\n> ",
        true,
    ),
    (
        "Callout : astuce",
        "callout tip astuce admonition",
        "> [!tip] $0\n> ",
        true,
    ),
    (
        "Callout : attention",
        "callout warning attention admonition",
        "> [!warning] $0\n> ",
        true,
    ),
    ("Image", "image img", "![]($0)", false),
    (
        "Inclusion de note",
        "inclusion include embed",
        "![[$0]]",
        true,
    ),
    ("Wikilink", "wikilink lien note", "[[$0]]", false),
    ("Lien", "lien link url", "[$0](https://)", false),
    ("Table des matières", "toc sommaire", "[TOC]\n", true),
    ("Séparateur", "separateur hr ligne", "---\n", true),
];

/// Commandes du menu `/` correspondant à `q`.
pub fn slash_matches(q: &str) -> Vec<(String, String)> {
    let q = q.to_lowercase();
    SLASH
        .iter()
        .filter(|(label, kw, _, _)| {
            q.is_empty()
                || kw.split(' ').any(|k| k.starts_with(&q))
                || label.to_lowercase().contains(&q)
        })
        .map(|(label, _, snip, block)| {
            (
                format!("{label}"),
                format!("{}{snip}", if *block { "\u{1}" } else { "" }),
            )
        })
        .collect()
}

/// Remplace `[start, end)` (caractères) de `buf` par un snippet ; retourne la position du curseur.
/// Un snippet « bloc » (préfixé par U+0001) est précédé d'une ligne vide si la ligne précédente n'est pas vide.
pub fn insert_snippet(buf: &mut String, start: usize, end: usize, snippet: &str) -> usize {
    let (block, snip) = match snippet.strip_prefix('\u{1}') {
        Some(s) => (true, s),
        None => (false, snippet),
    };
    let (bs, be) = (byte_of(buf, start), byte_of(buf, end));
    let prev_nonblank = block
        && bs > 0
        && buf[..bs]
            .strip_suffix('\n')
            .is_some_and(|p| p.rsplit('\n').next().is_some_and(|l| !l.trim().is_empty()));
    let lead = if prev_nonblank { "\n" } else { "" };
    let (before, after) = snip.split_once("$0").unwrap_or((snip, ""));
    let text = format!("{lead}{before}{after}");
    buf.replace_range(bs..be, &text);
    start + lead.chars().count() + before.chars().count()
}

/// Déplace les lignes touchées par la sélection `[a, b]` (caractères) d'un cran vers le haut/bas.
/// Retourne le décalage de la sélection en caractères, ou `None` si on est au bord du texte.
pub fn move_lines(buf: &mut String, a: usize, b: usize, up: bool) -> Option<isize> {
    let chars: Vec<char> = buf.chars().collect();
    let line_of_char = |c: usize| {
        chars[..c.min(chars.len())]
            .iter()
            .filter(|&&x| x == '\n')
            .count()
    };
    let la = line_of_char(a);
    let mut lb = line_of_char(b);
    // une sélection qui se termine en début de ligne ne prend pas cette ligne
    if b > a && b <= chars.len() && b > 0 && chars[b - 1] == '\n' {
        lb = lb.saturating_sub(1).max(la);
    }
    let mut lines: Vec<String> = buf.split('\n').map(str::to_string).collect();
    let delta = if up {
        if la == 0 {
            return None;
        }
        let other = lines.remove(la - 1);
        lines.insert(lb, other.clone());
        -(other.chars().count() as isize + 1)
    } else {
        if lb + 1 >= lines.len() {
            return None;
        }
        let other = lines.remove(lb + 1);
        lines.insert(la, other.clone());
        other.chars().count() as isize + 1
    };
    *buf = lines.join("\n");
    Some(delta)
}

/// Alt+↑ / Alt+↓ : réordonne les lignes de la sélection. Retourne `true` si le texte a changé.
pub fn handle_move_keys(ctx: &Context, id: Id, buf: &mut String) -> bool {
    for (key, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, key)) {
            let Some((p, s)) = cursor(ctx, id) else {
                return false;
            };
            if let Some(d) = move_lines(buf, p.min(s), p.max(s), up) {
                let shift = |c: usize| (c as isize + d).max(0) as usize;
                set_cursor(ctx, id, shift(p), shift(s));
                return true;
            }
            return false;
        }
    }
    false
}


/// Le pointeur `p` est-il sur le lien dont le texte va du caractère `a` à `e` ? L'index du caractère sous le pointeur ne
/// suffit pas : à droite de la fin d'une ligne il vaut la fin du texte, qui est aussi la fin d'un lien en bout de ligne.
/// Sur une seule ligne on compare avec le rectangle du lien ; sur plusieurs lignes on exclut la fin.
pub fn link_hit(galley: &egui::Galley, galley_pos: egui::Pos2, a: usize, e: usize, c: usize, p: egui::Pos2) -> bool {
    use egui::text::CCursor;
    if c < a || c > e {
        return false;
    }
    let r0 = galley.pos_from_cursor(CCursor::new(a));
    let r1 = galley.pos_from_cursor(CCursor::new(e));
    if (r0.min.y - r1.min.y).abs() < 1.0 {
        let rect = egui::Rect::from_min_max(galley_pos + r0.min.to_vec2(), galley_pos + r1.max.to_vec2());
        rect.expand2(egui::vec2(0.0, 1.0)).contains(p)
    } else {
        c < e
    }
}

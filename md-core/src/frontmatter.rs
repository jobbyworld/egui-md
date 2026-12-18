//! Frontmatter YAML d'une note (« Propriétés » d'Obsidian), lu et écrit **par lignes**.
//!
//! - [`read`] liste les clés de premier niveau avec leur [`Value`] et leurs lignes. Une valeur que ce modèle
//!   ne sait pas éditer (table imbriquée, bloc `|`, scalaire sur plusieurs lignes…) est [`Value::Raw`] :
//!   montrée, jamais réécrite.
//! - [`apply_with`] modifie / ajoute / supprime / renomme une clé en ne réécrivant **que les lignes de cette
//!   clé** : commentaires, lignes vides, ordre des autres clés, fins de ligne (LF/CRLF) et reste du document
//!   restent identiques octet pour octet.
//! - Le *formatter* (`fmt`) laisse l'hôte décider du texte écrit après `key:` (format de date, guillemets,
//!   casse des tags…).
//!
//! Pas de dépendance YAML : on ne lit que ce qu'on sait réécrire.

use std::fmt;

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Value {
    /// `key:` sans rien (ou `null`, `~`)
    #[default]
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// `2024-01-31`
    Date(String),
    /// `2024-01-31T10:30` (secondes et fuseau conservés tels quels)
    DateTime(String),
    /// liste de textes, en bloc (`- a`) ou en ligne (`[a, b]`)
    List(Vec<String>),
    /// non éditable ici : le texte de la valeur tel qu'écrit
    Raw(String),
}

impl Value {
    /// Texte pour un éditeur sur une ligne.
    pub fn to_text(&self) -> String {
        match self {
            Value::Empty => String::new(),
            Value::Text(s) | Value::Date(s) | Value::DateTime(s) | Value::Raw(s) => s.clone(),
            Value::Number(n) => format_number(*n),
            Value::Bool(b) => b.to_string(),
            Value::List(v) => v.join(", "),
        }
    }

    /// En liste : un texte est coupé sur les virgules, `Empty` donne une liste vide.
    pub fn to_list(&self) -> Vec<String> {
        match self {
            Value::List(v) => v.clone(),
            Value::Empty => vec![],
            Value::Text(s) => s.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
            other => vec![other.to_text()],
        }
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ListStyle {
    #[default]
    Block,
    /// `[a, b]`
    Flow,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub key: String,
    pub value: Value,
    pub style: ListStyle,
    /// la clé est déjà plus haut (Obsidian ignore la seconde)
    pub duplicate: bool,
    /// 1re ligne de la clé, comptée depuis la 1re ligne après le `---` d'ouverture
    pub line: usize,
    /// une après la dernière ligne de la clé (éléments de liste, continuation)
    pub end: usize,
    /// la clé telle qu'écrite, guillemets compris
    pub key_raw: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Frontmatter {
    pub present: bool,
    pub entries: Vec<Entry>,
    /// lignes de premier niveau qui ne sont ni clé, ni commentaire, ni vides
    pub warnings: Vec<String>,
}

impl Frontmatter {
    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key && !e.duplicate)
    }
}

/// (début du contenu, début de la ligne de fermeture) en octets, si `src` commence par un frontmatter.
fn layout(src: &str) -> Option<(usize, usize)> {
    let first = src.split_inclusive('\n').next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let inner = first.len();
    let mut pos = inner;
    for line in src[inner..].split_inclusive('\n') {
        let t = line.trim_end();
        if t == "---" || t == "..." {
            return Some((inner, pos));
        }
        pos += line.len();
    }
    None
}

/// Fin du frontmatter (ligne de fermeture incluse) ; utile pour couper « propriétés / corps ».
pub fn split(src: &str) -> (&str, &str) {
    match layout(src) {
        Some((_, close)) => {
            let end = close + src[close..].split_inclusive('\n').next().map_or(0, str::len);
            src.split_at(end)
        }
        None => ("", src),
    }
}

fn eol_of(src: &str) -> &'static str {
    if src.contains("\r\n") { "\r\n" } else { "\n" }
}

fn trim_eol(l: &str) -> &str {
    l.trim_end_matches(['\n', '\r'])
}

/// `clé:` en début de ligne → (clé, clé telle qu'écrite, octet après le `:`)
fn key_line(line: &str) -> Option<(String, String, usize)> {
    let l = trim_eol(line);
    let c = l.chars().next()?;
    if c == ' ' || c == '\t' || c == '#' {
        return None;
    }
    if c == '"' || c == '\'' {
        let mut esc = false;
        for (i, ch) in l.char_indices().skip(1) {
            if c == '"' && ch == '\\' && !esc {
                esc = true;
                continue;
            }
            if ch == c && !esc {
                let after = &l[i + 1..];
                let trimmed = after.trim_start();
                if trimmed.starts_with(':') {
                    let colon = i + 1 + (after.len() - trimmed.len());
                    return Some((unquote(&l[..=i]), l[..=i].to_string(), colon + 1));
                }
                return None;
            }
            esc = false;
        }
        return None;
    }
    if c == '-' && (l.len() == 1 || l[1..].starts_with(' ')) {
        return None; // élément de liste
    }
    let colon = l.char_indices().find(|&(i, ch)| ch == ':' && (i + 1 == l.len() || l[i + 1..].starts_with(' ') || l[i + 1..].starts_with('\t')))?.0;
    let key = l[..colon].trim_end();
    if key.is_empty() {
        return None;
    }
    Some((key.to_string(), key.to_string(), colon + 1))
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::new();
        let mut it = inner.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(o) => {
                        out.push('\\');
                        out.push(o)
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

/// Retire un commentaire ` # …` hors guillemets.
fn strip_comment(s: &str) -> &str {
    let mut q: Option<char> = None;
    let mut prev_space = true;
    for (i, c) in s.char_indices() {
        match q {
            Some(qc) if c == qc => q = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => q = Some(c),
            None if c == '#' && prev_space => return s[..i].trim_end(),
            None => {}
        }
        prev_space = c == ' ' || c == '\t';
    }
    s.trim_end()
}

/// `AAAA-MM-JJ`
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// `AAAA-MM-JJTHH:MM[...]`
pub fn is_datetime(s: &str) -> bool {
    // octets, pas de tranches de `str` : « Propriétés (…) » couperait un caractère en deux
    let b = s.as_bytes();
    b.len() >= 16
        && b[..10].is_ascii()
        && is_date(&s[..10])
        && matches!(b[10], b'T' | b' ')
        && b[13] == b':'
        && b[11..13].iter().all(|c| c.is_ascii_digit())
        && b[14..16].iter().all(|c| c.is_ascii_digit())
}

fn plain_value(s: &str) -> Value {
    match s {
        "" | "~" | "null" | "Null" | "NULL" => Value::Empty,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ if is_date(s) => Value::Date(s.to_string()),
        _ if is_datetime(s) => Value::DateTime(s.to_string()),
        _ => {
            let canonical = !s.starts_with('+') && !(s.starts_with('0') && s.len() > 1 && !s.starts_with("0.")) && !s.starts_with("-0") || s == "0";
            match s.parse::<f64>() {
                Ok(n) if canonical && n.is_finite() && s.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '.')) => Value::Number(n),
                _ => Value::Text(s.to_string()),
            }
        }
    }
}

fn split_flow(inner: &str) -> Option<Vec<String>> {
    let mut items = vec![];
    let mut cur = String::new();
    let mut q: Option<char> = None;
    for c in inner.chars() {
        match q {
            Some(qc) => {
                cur.push(c);
                if c == qc {
                    q = None;
                }
            }
            None if c == '"' || c == '\'' => {
                cur.push(c);
                q = Some(c);
            }
            None if c == ',' => {
                items.push(cur.trim().to_string());
                cur.clear();
            }
            None if c == '[' || c == '{' => return None,
            None => cur.push(c),
        }
    }
    if q.is_some() {
        return None;
    }
    if !cur.trim().is_empty() || !items.is_empty() {
        items.push(cur.trim().to_string());
    }
    Some(items.iter().map(|s| unquote(s)).filter(|s| !s.is_empty()).collect())
}

fn parse_value(rest: &str, cont: &[&str]) -> (Value, ListStyle) {
    let rest_nc = strip_comment(rest.trim());
    let cont_lines: Vec<&str> = cont.iter().map(|l| trim_eol(l)).filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect();
    let raw_text = || {
        let mut s = rest.trim().to_string();
        for l in cont {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(trim_eol(l));
        }
        Value::Raw(s)
    };
    if rest_nc.is_empty() {
        if cont_lines.is_empty() {
            return (Value::Empty, ListStyle::Block);
        }
        let mut items = vec![];
        for l in &cont_lines {
            let t = l.trim_start();
            let Some(item) = t.strip_prefix("- ").or_else(|| (t == "-").then_some("")) else { return (raw_text(), ListStyle::Block) };
            let item = strip_comment(item.trim());
            if item.starts_with('[') || item.starts_with('{') || item.starts_with('|') || item.starts_with('>') || (!item.starts_with('"') && !item.starts_with('\'') && item.contains(": ")) {
                return (raw_text(), ListStyle::Block);
            }
            items.push(unquote(item));
        }
        return (Value::List(items), ListStyle::Block);
    }
    if !cont_lines.is_empty() {
        return (raw_text(), ListStyle::Block);
    }
    if let Some(inner) = rest_nc.strip_prefix('[') {
        return match inner.strip_suffix(']').and_then(split_flow) {
            Some(items) => (Value::List(items), ListStyle::Flow),
            None => (raw_text(), ListStyle::Block),
        };
    }
    let c = rest_nc.chars().next().unwrap();
    if c == '{' || c == '|' || c == '>' || c == '&' || c == '*' || c == '!' {
        return (raw_text(), ListStyle::Block);
    }
    if c == '"' || c == '\'' {
        let ok = rest_nc.len() >= 2 && rest_nc.ends_with(c) && (c == '\'' || !rest_nc.ends_with("\\\""));
        return if ok { (Value::Text(unquote(rest_nc)), ListStyle::Block) } else { (raw_text(), ListStyle::Block) };
    }
    (plain_value(rest_nc), ListStyle::Block)
}

pub fn read(src: &str) -> Frontmatter {
    let Some((inner_start, inner_end)) = layout(src) else { return Frontmatter::default() };
    let lines: Vec<&str> = src[inner_start..inner_end].split_inclusive('\n').collect();
    let mut fm = Frontmatter { present: true, ..Default::default() };
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let Some((key, key_raw, after)) = key_line(l) else {
            let t = trim_eol(l).trim();
            if !t.is_empty() && !t.starts_with('#') && !l.starts_with(' ') && !l.starts_with('\t') {
                fm.warnings.push(format!("ligne {} ignorée : {t}", i + 2));
            }
            i += 1;
            continue;
        };
        // continuation : lignes indentées ou éléments `- ` ; les vides/commentaires en fin ne comptent pas
        let mut end = i + 1;
        let mut j = i + 1;
        while j < lines.len() {
            let t = trim_eol(lines[j]);
            if t.trim().is_empty() || t.trim_start().starts_with('#') && (t.starts_with('#')) {
                j += 1;
            } else if t.starts_with(' ') || t.starts_with('\t') || t == "-" || t.starts_with("- ") {
                j += 1;
                end = j;
            } else {
                break;
            }
        }
        let rest = &trim_eol(l)[after..];
        let (value, style) = parse_value(rest, &lines[i + 1..end]);
        let duplicate = fm.entries.iter().any(|e| e.key == key);
        fm.entries.push(Entry { key, value, style, duplicate, line: i, end, key_raw });
        i = end;
    }
    fm
}

// ---------------------------------------------------------------- écriture

#[derive(Clone, PartialEq, Debug)]
pub enum Edit {
    /// valeur d'une clé (ajoutée en fin de propriétés si absente)
    Set { key: String, value: Value },
    /// la clé et ses lignes, partout où elle est (toutes les occurrences)
    Remove { key: String },
    /// nom d'une clé (valeur inchangée) ; échoue si `to` existe déjà
    Rename { from: String, to: String },
}

#[derive(Clone, PartialEq, Debug)]
pub enum EditError {
    NoFrontmatter,
    MissingKey(String),
    KeyExists(String),
    /// `Value::Raw` est montré, pas écrit
    RawValue(String),
    InvalidKey(String),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NoFrontmatter => write!(f, "pas de propriétés"),
            EditError::MissingKey(k) => write!(f, "propriété absente : {k}"),
            EditError::KeyExists(k) => write!(f, "propriété déjà présente : {k}"),
            EditError::RawValue(k) => write!(f, "valeur non éditable : {k}"),
            EditError::InvalidKey(k) => write!(f, "nom invalide : {k:?}"),
        }
    }
}

impl std::error::Error for EditError {}

fn needs_quotes(s: &str, flow: bool) -> bool {
    if s.is_empty() || s != s.trim() {
        return true;
    }
    let first = s.chars().next().unwrap();
    if "[]{}!&*|>'\"%@`#,?:-".contains(first) && !(first == '-' && s.len() > 1 && !s[1..].starts_with(' ') && s[1..].chars().next().is_some_and(|c| c.is_ascii_digit())) && !(first == ':' || first == '?' || first == '-') {
        return true;
    }
    if (first == ':' || first == '?' || first == '-') && (s.len() == 1 || s[1..].starts_with(' ')) {
        return true;
    }
    s.contains(": ") || s.contains(" #") || s.ends_with(':') || s.contains('\n') || (flow && s.chars().any(|c| matches!(c, ',' | '[' | ']' | '{' | '}')))
}

/// Scalaire YAML ; entre guillemets quand il serait lu comme autre chose ou ambigu.
pub fn scalar(s: &str, flow: bool) -> String {
    let looks_typed = !matches!(plain_value(s), Value::Text(_));
    if needs_quotes(s, flow) || looks_typed || matches!(s.to_lowercase().as_str(), "yes" | "no" | "on" | "off" | "y" | "n") {
        let mut out = String::from('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    } else {
        s.to_string()
    }
}

fn key_text(key: &str) -> String {
    let plain = !key.is_empty() && key == key.trim() && !key.contains(": ") && !key.contains('#') && !key.ends_with(':') && !key.starts_with(['"', '\'', '[', '{', '-', '#', '&', '*', '!', '|', '>', '%', '@', '`']);
    if plain { key.to_string() } else { scalar_quoted(key) }
}

fn scalar_quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Lignes (avec `eol` final) d'une clé et de sa valeur.
fn entry_text(key_raw: &str, value: &Value, style: ListStyle, eol: &str, custom: Option<String>) -> Result<String, ()> {
    if let Some(c) = custom {
        let c = c.replace("\r\n", "\n").replace('\n', eol);
        let sep = if c.is_empty() || c.starts_with(eol) { "" } else { " " };
        return Ok(format!("{key_raw}:{sep}{c}{eol}"));
    }
    Ok(match value {
        Value::Raw(_) => return Err(()),
        Value::Empty => format!("{key_raw}:{eol}"),
        Value::Text(s) if s.is_empty() => format!("{key_raw}:{eol}"),
        Value::Text(s) => format!("{key_raw}: {}{eol}", scalar(s, false)),
        Value::Number(n) => format!("{key_raw}: {}{eol}", format_number(*n)),
        Value::Bool(b) => format!("{key_raw}: {b}{eol}"),
        Value::Date(s) | Value::DateTime(s) => format!("{key_raw}: {s}{eol}"),
        Value::List(items) if items.is_empty() => match style {
            ListStyle::Flow => format!("{key_raw}: []{eol}"),
            ListStyle::Block => format!("{key_raw}:{eol}"),
        },
        Value::List(items) => match style {
            ListStyle::Flow => format!("{key_raw}: [{}]{eol}", items.iter().map(|i| scalar(i, true)).collect::<Vec<_>>().join(", ")),
            ListStyle::Block => {
                let mut s = format!("{key_raw}:{eol}");
                for i in items {
                    s.push_str(&format!("  - {}{eol}", scalar(i, false)));
                }
                s
            }
        },
    })
}

/// Comme [`apply_with`] avec le formatage par défaut.
pub fn apply(src: &str, edits: &[Edit]) -> Result<String, EditError> {
    apply_with(src, edits, &|_, _| None)
}

/// Applique `edits` dans l'ordre. `fmt(clé, valeur)` peut donner le texte écrit après `clé:` à la place du
/// formatage par défaut (un texte qui commence par un saut de ligne s'écrit sur les lignes suivantes).
pub fn apply_with(src: &str, edits: &[Edit], fmt: &dyn Fn(&str, &Value) -> Option<String>) -> Result<String, EditError> {
    let mut text = src.to_string();
    for edit in edits {
        let (inner_start, inner_end) = layout(&text).ok_or(EditError::NoFrontmatter)?;
        let eol = eol_of(&text);
        let fm = read(&text);
        let mut starts = vec![inner_start];
        for l in text[inner_start..inner_end].split_inclusive('\n') {
            starts.push(starts.last().unwrap() + l.len());
        }
        let byte_of_line = |n: usize| starts[n.min(starts.len() - 1)];
        match edit {
            Edit::Set { key, value } => {
                if key.trim().is_empty() || key.contains('\n') {
                    return Err(EditError::InvalidKey(key.clone()));
                }
                match fm.get(key) {
                    Some(e) => {
                        let t = entry_text(&e.key_raw, value, e.style, eol, fmt(key, value)).map_err(|_| EditError::RawValue(key.clone()))?;
                        text.replace_range(byte_of_line(e.line)..byte_of_line(e.end), &t);
                    }
                    None => {
                        let style = ListStyle::Block;
                        let t = entry_text(&key_text(key), value, style, eol, fmt(key, value)).map_err(|_| EditError::RawValue(key.clone()))?;
                        let mut at = inner_end;
                        // la ligne précédente doit finir par un saut de ligne
                        let mut ins = t;
                        if at > inner_start && !text[..at].ends_with('\n') {
                            ins = format!("{eol}{ins}");
                        }
                        // avant les lignes vides/commentaires finales ? on insère juste avant la fermeture
                        if at == inner_start {
                            at = inner_start;
                        }
                        text.insert_str(at, &ins);
                    }
                }
            }
            Edit::Remove { key } => {
                let mut ranges: Vec<(usize, usize)> = fm.entries.iter().filter(|e| &e.key == key).map(|e| (byte_of_line(e.line), byte_of_line(e.end))).collect();
                if ranges.is_empty() {
                    return Err(EditError::MissingKey(key.clone()));
                }
                ranges.sort_by(|a, b| b.0.cmp(&a.0));
                for (a, b) in ranges {
                    text.replace_range(a..b, "");
                }
            }
            Edit::Rename { from, to } => {
                if to.trim().is_empty() || to.contains('\n') {
                    return Err(EditError::InvalidKey(to.clone()));
                }
                let e = fm.get(from).ok_or_else(|| EditError::MissingKey(from.clone()))?;
                if from != to && fm.entries.iter().any(|x| &x.key == to) {
                    return Err(EditError::KeyExists(to.clone()));
                }
                let a = byte_of_line(e.line);
                text.replace_range(a..a + e.key_raw.len(), &key_text(to));
            }
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\n# commentaire\ntitle: \"Mon: titre\"\ntags:\n  - a\n  - b c\nstatus: draft # fait\nrating: 4.5\ndone: false\ndue: 2024-01-31\nwhen: 2024-01-31T10:30\naliases: [x, \"y, z\"]\nempty:\nmeta:\n  k: v\n---\n\nCorps\n";

    #[test]
    fn accented_text_is_not_a_datetime() {
        // le 10e octet tombe au milieu de « é » : ne doit pas paniquer
        assert!(!is_datetime("Propriétés (frontmatter)"));
        let fm = read("---\ntitre: Propriétés (frontmatter)\n---\n");
        assert_eq!(fm.get("titre").unwrap().value, Value::Text("Propriétés (frontmatter)".into()));
    }

    #[test]
    fn reads_types() {
        let fm = read(NOTE);
        let g = |k: &str| fm.get(k).unwrap().value.clone();
        assert!(fm.present);
        assert_eq!(g("title"), Value::Text("Mon: titre".into()));
        assert_eq!(g("tags"), Value::List(vec!["a".into(), "b c".into()]));
        assert_eq!(g("status"), Value::Text("draft".into()));
        assert_eq!(g("rating"), Value::Number(4.5));
        assert_eq!(g("done"), Value::Bool(false));
        assert_eq!(g("due"), Value::Date("2024-01-31".into()));
        assert_eq!(g("when"), Value::DateTime("2024-01-31T10:30".into()));
        assert_eq!(g("aliases"), Value::List(vec!["x".into(), "y, z".into()]));
        assert_eq!(g("empty"), Value::Empty);
        assert!(matches!(g("meta"), Value::Raw(_)));
        assert_eq!(fm.get("aliases").unwrap().style, ListStyle::Flow);
        assert!(fm.warnings.is_empty());
    }

    #[test]
    fn edit_touches_only_its_lines() {
        let out = apply(NOTE, &[Edit::Set { key: "status".into(), value: Value::Text("done".into()) }]).unwrap();
        assert_eq!(out, NOTE.replace("status: draft # fait\n", "status: done\n"));
        let out = apply(NOTE, &[Edit::Set { key: "tags".into(), value: Value::List(vec!["a".into(), "z".into()]) }]).unwrap();
        assert_eq!(out, NOTE.replace("  - b c\n", "  - z\n"));
        let out = apply(NOTE, &[Edit::Set { key: "aliases".into(), value: Value::List(vec!["q".into()]) }]).unwrap();
        assert_eq!(out, NOTE.replace("[x, \"y, z\"]", "[q]"));
    }

    #[test]
    fn add_remove_rename() {
        let out = apply(NOTE, &[Edit::Set { key: "new key".into(), value: Value::Bool(true) }]).unwrap();
        assert!(out.contains("meta:\n  k: v\nnew key: true\n---\n"));
        let out = apply(NOTE, &[Edit::Remove { key: "tags".into() }]).unwrap();
        assert_eq!(out, NOTE.replace("tags:\n  - a\n  - b c\n", ""));
        let out = apply(NOTE, &[Edit::Rename { from: "status".into(), to: "state".into() }]).unwrap();
        assert_eq!(out, NOTE.replace("status:", "state:"));
        assert_eq!(apply(NOTE, &[Edit::Rename { from: "status".into(), to: "title".into() }]), Err(EditError::KeyExists("title".into())));
        assert_eq!(apply(NOTE, &[Edit::Remove { key: "nope".into() }]), Err(EditError::MissingKey("nope".into())));
        assert_eq!(apply(NOTE, &[Edit::Set { key: "meta".into(), value: Value::Raw("x".into()) }]), Err(EditError::RawValue("meta".into())));
    }

    #[test]
    fn quoting_roundtrip() {
        for s in ["simple", "a: b", "#tag", "true", "123", "2024-01-01", "- x", "  espaces ", "guillemet \"x\"", "oui #non", "", "yes"] {
            let src = apply("---\n---\n", &[Edit::Set { key: "k".into(), value: Value::Text(s.into()) }]).unwrap();
            let v = read(&src).get("k").map(|e| e.value.clone()).unwrap();
            let expect = if s.is_empty() { Value::Empty } else { Value::Text(s.into()) };
            assert_eq!(v, expect, "{s:?} -> {src:?}");
        }
    }

    #[test]
    fn crlf_and_body_untouched() {
        let src = "---\r\na: 1\r\nb: x\r\n---\r\n\r\ntexte\r\n";
        let out = apply(src, &[Edit::Set { key: "c".into(), value: Value::List(vec!["u".into(), "v".into()]) }, Edit::Set { key: "a".into(), value: Value::Number(2.0) }]).unwrap();
        assert_eq!(out, "---\r\na: 2\r\nb: x\r\nc:\r\n  - u\r\n  - v\r\n---\r\n\r\ntexte\r\n");
    }

    #[test]
    fn custom_formatter() {
        let fmt = |k: &str, v: &Value| match (k, v) {
            ("due", Value::Date(d)) => Some(format!("\"{d}\"")),
            ("tags", Value::List(l)) => Some(format!("\n  - {}", l.join("\n  - "))),
            _ => None,
        };
        let out = apply_with("---\n---\n", &[Edit::Set { key: "due".into(), value: Value::Date("2025-02-03".into()) }, Edit::Set { key: "tags".into(), value: Value::List(vec!["a".into(), "b".into()]) }], &fmt).unwrap();
        assert_eq!(out, "---\ndue: \"2025-02-03\"\ntags:\n  - a\n  - b\n---\n");
    }

    #[test]
    fn duplicates_and_warnings() {
        let fm = read("---\na: 1\na: 2\nstray\n---\n");
        assert!(fm.entries[1].duplicate);
        assert_eq!(fm.get("a").unwrap().value, Value::Number(1.0));
        assert_eq!(fm.warnings.len(), 1);
        let out = apply("---\na: 1\na: 2\n---\n", &[Edit::Remove { key: "a".into() }]).unwrap();
        assert_eq!(out, "---\n---\n");
    }

    #[test]
    fn no_frontmatter_and_split() {
        assert!(!read("# titre\n").present);
        assert_eq!(apply("# titre\n", &[Edit::Remove { key: "a".into() }]), Err(EditError::NoFrontmatter));
        let (f, b) = split(NOTE);
        assert!(f.ends_with("---\n") && b == "\nCorps\n");
        assert_eq!(split("texte"), ("", "texte"));
    }

    #[test]
    fn empty_and_inline_edge_cases() {
        let src = "---\ntags: []\nn: 007\nurl: http://x.y/z\nq: 'it''s'\n---\n";
        let fm = read(src);
        assert_eq!(fm.get("tags").unwrap().value, Value::List(vec![]));
        assert_eq!(fm.get("n").unwrap().value, Value::Text("007".into()));
        assert_eq!(fm.get("url").unwrap().value, Value::Text("http://x.y/z".into()));
        assert_eq!(fm.get("q").unwrap().value, Value::Text("it's".into()));
        let out = apply(src, &[Edit::Set { key: "tags".into(), value: Value::List(vec!["a".into()]) }]).unwrap();
        assert!(out.contains("tags: [a]\n"));
    }
}

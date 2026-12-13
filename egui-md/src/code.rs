//! Bloc `Code` : découpe fence/info/corps, coloration syntect (+ Gherkin maison).

use crate::theme::Theme;
use egui::text::LayoutJob;
use egui::{Color32, FontId, TextFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
#[cfg(feature = "syntect")]
use syntect::easy::HighlightLines;
#[cfg(feature = "syntect")]
use syntect::highlighting::{Style, ThemeSet};
#[cfg(feature = "syntect")]
use syntect::parsing::SyntaxSet;
#[cfg(feature = "syntect")]
use syntect::util::LinesWithEndings;




pub struct Highlighter {
    #[cfg(feature = "syntect")]
    ss: SyntaxSet,
    #[cfg(feature = "syntect")]
    ts: ThemeSet,
    cache: RefCell<HashMap<u64, LayoutJob>>,
}

impl Default for Highlighter {
    fn default() -> Self {
        Highlighter {
            #[cfg(feature = "syntect")]
            ss: SyntaxSet::load_defaults_newlines(),
            #[cfg(feature = "syntect")]
            ts: ThemeSet::load_defaults(),
            cache: RefCell::new(HashMap::new()),
        }
    }
}

#[cfg(feature = "syntect")]
fn col(c: syntect::highlighting::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

fn fmt(font: &FontId, color: Color32) -> TextFormat {
    TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    }
}

impl Highlighter {
    pub fn job(&self, text: &str, lang: &str, th: &Theme, wrap: f32) -> LayoutJob {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (text, lang, th.dark).hash(&mut h);
        let key = h.finish();
        let mut job = {
            let mut cache = self.cache.borrow_mut();
            if cache.len() > 512 {
                cache.clear();
            }
            cache
                .entry(key)
                .or_insert_with(|| self.build(text, lang, th))
                .clone()
        };
        job.wrap.max_width = wrap;
        job
    }

    fn build(&self, text: &str, lang: &str, th: &Theme) -> LayoutJob {
        let mut job = LayoutJob::default();
        let l = lang.to_lowercase();
        if matches!(l.as_str(), "gherkin" | "feature" | "cucumber") {
            gherkin(&mut job, text, th);
            return job;
        }
        if matches!(l.as_str(), "powershell" | "pwsh" | "ps1" | "ps" | "posh") {
            powershell(&mut job, text, th);
            return job;
        }
        #[cfg(feature = "syntect")]
        {
            let syntax = self
                .ss
                .find_syntax_by_token(&l)
                .or_else(|| self.ss.find_syntax_by_extension(&l))
                .unwrap_or_else(|| self.ss.find_syntax_plain_text());
            let theme = &self.ts.themes[if th.dark {
                "base16-ocean.dark"
            } else {
                "InspiredGitHub"
            }];
            let mut hl = HighlightLines::new(syntax, theme);
            for line in LinesWithEndings::from(text) {
                match hl.highlight_line(line, &self.ss) {
                    Ok(parts) => {
                        for (Style { foreground, .. }, s) in parts {
                            job.append(s, 0.0, fmt(&th.mono, col(foreground)));
                        }
                    }
                    Err(_) => job.append(line, 0.0, fmt(&th.mono, th.text)),
                }
            }
        }
        #[cfg(not(feature = "syntect"))]
        job.append(text, 0.0, fmt(&th.mono, th.text));
        job
    }
}

/// Coloration Gherkin (`.feature`) : syntect n'a pas cette syntaxe dans son pack par défaut.
fn gherkin(job: &mut LayoutJob, text: &str, th: &Theme) {
    let kw = Color32::from_rgb(197, 134, 192);
    let step = Color32::from_rgb(97, 175, 239);
    let tag = Color32::from_rgb(209, 154, 102);
    let string = Color32::from_rgb(152, 195, 121);
    let comment = th.weak;
    let param = Color32::from_rgb(86, 182, 194);
    // anglais et français (`# language: fr`), les plus longs d'abord
    const STRUCT: [&str; 18] = [
        "Feature",
        "Background",
        "Scenario Outline",
        "Scenario Template",
        "Scenario",
        "Examples",
        "Example",
        "Rule",
        "Fonctionnalité",
        "Contexte",
        "Plan du scénario",
        "Plan du Scénario",
        "Plan de scénario",
        "Plan de Scénario",
        "Scénario",
        "Exemples",
        "Exemple",
        "Règle",
    ];
    const STEPS: [&str; 34] = [
        "Given", "When", "Then", "And", "But", "*",
        "Étant donné que", "Étant donné qu'", "Étant données", "Étant donnés", "Étant donnée", "Étant donné",
        "Etant donné que", "Etant donné qu'", "Etant données", "Etant donnés", "Etant donnée", "Etant donné",
        "Sachant que", "Sachant qu'", "Sachant", "Soit",
        "Lorsque", "Lorsqu'", "Quand",
        "Alors", "Donc",
        "Et que", "Et qu'", "Et",
        "Mais que", "Mais qu'", "Mais", "Sinon",
    ];
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        let ind = &line[..line.len() - t.len()];
        job.append(ind, 0.0, fmt(&th.mono, th.text));
        if t.starts_with('#') {
            job.append(t, 0.0, fmt(&th.mono, comment));
        } else if t.starts_with('@') {
            job.append(t, 0.0, fmt(&th.mono, tag));
        } else if t.starts_with('|') {
            for (i, cell) in t.split_inclusive('|').enumerate() {
                job.append(
                    cell,
                    0.0,
                    fmt(&th.mono, if i % 2 == 0 { th.weak } else { th.text }),
                );
            }
        } else if let Some(k) = STRUCT
            .iter()
            .find(|k| t.strip_prefix(**k).is_some_and(|r| r.starts_with(':')))
        {
            job.append(k, 0.0, fmt(&th.mono, kw));
            job.append(&t[k.len()..], 0.0, fmt(&th.mono, th.strong));
        } else if let Some(k) = STEPS
            .iter()
            .find(|k| t.strip_prefix(**k).is_some_and(|r| k.ends_with('\'') || r.starts_with(' ')))
        {
            job.append(k, 0.0, fmt(&th.mono, step));
            gherkin_inline(job, &t[k.len()..], th, string, param);
        } else {
            job.append(t, 0.0, fmt(&th.mono, th.text));
        }
    }
}

/// Coloration PowerShell : syntect n'a pas cette syntaxe dans son pack par défaut. Commentaires (`#`, `<# #>`),
/// chaînes (avec leurs `$variables`), variables, cmdlets `Verbe-Nom`, `-Paramètres` et opérateurs, `[types]`,
/// mots-clés, nombres.
fn powershell(job: &mut LayoutJob, text: &str, th: &Theme) {
    let pick = |dark: (u8, u8, u8), light: (u8, u8, u8)| {
        let (r, g, b) = if th.dark { dark } else { light };
        Color32::from_rgb(r, g, b)
    };
    let keyword = pick((198, 120, 221), (166, 38, 164));
    let cmdlet = pick((97, 175, 239), (64, 120, 242));
    let variable = pick((224, 108, 117), (228, 86, 73));
    let string = pick((152, 195, 121), (80, 161, 79));
    let param = pick((209, 154, 102), (152, 104, 1));
    let ty = pick((229, 192, 123), (193, 132, 1));
    let comment = th.weak;
    const KEYWORDS: [&str; 30] = [
        "begin", "break", "catch", "class", "continue", "data", "do", "dynamicparam", "else", "elseif", "end", "enum",
        "exit", "filter", "finally", "for", "foreach", "function", "if", "in", "param", "process", "return", "switch",
        "throw", "trap", "try", "until", "using", "while",
    ];
    const OPERATORS: [&str; 24] = [
        "eq", "ne", "gt", "ge", "lt", "le", "like", "notlike", "match", "notmatch", "contains", "notcontains", "in",
        "notin", "replace", "and", "or", "not", "xor", "is", "isnot", "as", "split", "join",
    ];
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out: Vec<(usize, usize, Color32)> = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let rest = &text[i..];
        let start = i;
        let color;
        if rest.starts_with("<#") {
            i += rest.find("#>").map_or(rest.len(), |e| e + 2);
            color = comment;
        } else if c == b'#' {
            i += rest.find('\n').unwrap_or(rest.len());
            color = comment;
        } else if rest.starts_with("@\"") || rest.starts_with("@'") {
            let end = if c == b'@' && rest.as_bytes()[1] == b'"' { "\n\"@" } else { "\n'@" };
            i += rest.find(end).map_or(rest.len(), |e| e + 3);
            color = string;
        } else if c == b'"' {
            // jusqu'au `"` non échappé (`` ` ``) ; les `$variables` dedans gardent leur couleur
            let mut j = i + 1;
            while j < b.len() && b[j] != b'"' {
                j += if b[j] == b'`' { 2 } else { 1 };
            }
            let end = (j + 1).min(b.len());
            let mut k = i;
            while k < end {
                if b[k] == b'$' && k + 1 < end && (word(b[k + 1]) || b[k + 1] == b'{') {
                    let mut e = k + 1;
                    while e < end && (word(b[e]) || b[e] == b':') {
                        e += 1;
                    }
                    out.push((k, e.max(k + 2).min(end), variable));
                    k = e.max(k + 2);
                } else {
                    let mut e = k + 1;
                    while e < end && b[e] != b'$' {
                        e += 1;
                    }
                    out.push((k, e, string));
                    k = e;
                }
            }
            i = end;
            continue;
        } else if c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && !(b[j] == b'\'' && b.get(j + 1) != Some(&b'\'')) {
                j += if b[j] == b'\'' { 2 } else { 1 };
            }
            i = (j + 1).min(b.len());
            color = string;
        } else if c == b'$' {
            i += 1;
            if b.get(i) == Some(&b'{') {
                i += rest[1..].find('}').map_or(rest.len() - 1, |e| e + 1);
            } else {
                while i < b.len() && (word(b[i]) || b[i] == b':' || b[i] == b'?') {
                    i += 1;
                }
            }
            let name = text[start + 1..i].to_ascii_lowercase();
            color = if matches!(name.as_str(), "true" | "false" | "null") { param } else { variable };
        } else if c == b'[' && b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic()) && {
            let e = rest.find(']').unwrap_or(0);
            e > 1 && rest[1..e].bytes().all(|x| word(x) || x == b'.' || x == b'[')
        } {
            i += rest.find(']').unwrap() + 1;
            color = ty;
        } else if c == b'-' && b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic()) && (i == 0 || !word(b[i - 1])) {
            i += 1;
            while i < b.len() && (word(b[i]) || b[i] == b'-') {
                i += 1;
            }
            // `-eq`, et ses formes sensible / insensible à la casse `-ceq`, `-ieq`
            let name = text[start + 1..i].to_ascii_lowercase();
            let base = name.strip_prefix(['c', 'i']).unwrap_or(&name);
            color = if OPERATORS.contains(&name.as_str()) || OPERATORS.contains(&base) { keyword } else { param };
        } else if c.is_ascii_digit() && (i == 0 || !word(b[i - 1])) {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.') {
                i += 1;
            }
            color = param;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (word(b[i]) || b[i] == b'-' && b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic())) {
                i += 1;
            }
            let w = &text[start..i];
            color = if w.contains('-') {
                cmdlet
            } else if KEYWORDS.contains(&w.to_ascii_lowercase().as_str()) {
                keyword
            } else {
                th.text
            };
        } else {
            i += rest.chars().next().map_or(1, |ch| ch.len_utf8());
            color = th.text;
        }
        out.push((start, i, color));
    }
    // les morceaux voisins de même couleur en un seul
    let mut k = 0;
    while k < out.len() {
        let (a, mut z, col) = out[k];
        while k + 1 < out.len() && out[k + 1].2 == col && out[k + 1].0 == z {
            k += 1;
            z = out[k].1;
        }
        job.append(&text[a..z], 0.0, fmt(&th.mono, col));
        k += 1;
    }
}

/// `"chaînes"` et `<paramètres>` dans un pas.
fn gherkin_inline(job: &mut LayoutJob, s: &str, th: &Theme, string: Color32, param: Color32) {
    let mut cur = String::new();
    let mut mode: Option<(char, Color32)> = None;
    for ch in s.chars() {
        match mode {
            None if ch == '"' || ch == '<' => {
                job.append(&cur, 0.0, fmt(&th.mono, th.text));
                cur.clear();
                cur.push(ch);
                mode = Some((
                    if ch == '"' { '"' } else { '>' },
                    if ch == '"' { string } else { param },
                ));
            }
            Some((end, color)) if ch == end => {
                cur.push(ch);
                job.append(&cur, 0.0, fmt(&th.mono, color));
                cur.clear();
                mode = None;
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        let color = mode.map_or(th.text, |(_, c)| c);
        job.append(&cur, 0.0, fmt(&th.mono, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Couleur de chaque morceau `s` dans le texte coloré.
    fn color_of(job: &LayoutJob, s: &str) -> Color32 {
        let at = job.text.find(s).unwrap_or_else(|| panic!("{s}"));
        job.sections.iter().find(|x| x.byte_range.start.0 <= at && at < x.byte_range.end.0).unwrap().format.color
    }

    fn th() -> Theme {
        let ctx = egui::Context::default();
        let mut out = None;
        let mut fo = ctx.run_ui(Default::default(), |ui| out = Some(Theme::from_ui(ui)));
        fo.textures_delta.clear();
        out.unwrap()
    }

    #[test]
    fn powershell_tokens_have_their_colors() {
        let th = th();
        let text = "param([string]$Dossier = \"$env:HOME\\x\") # c\nGet-ChildItem -Path $Dossier | Where-Object { $_.Length -gt 0 }\nif ($true) { 'ok' }\n<# bloc\n#>";
        let mut job = LayoutJob::default();
        powershell(&mut job, text, &th);
        assert_eq!(job.text, text);
        let (kw, cmd, var, param) = (color_of(&job, "param("), color_of(&job, "Get-ChildItem"), color_of(&job, "$Dossier"), color_of(&job, "-Path"));
        assert_eq!(color_of(&job, "if"), kw);
        assert_eq!(color_of(&job, "-gt"), kw);
        assert_eq!(color_of(&job, "Where-Object"), cmd);
        assert_eq!(color_of(&job, "$env:HOME"), var);
        assert_ne!(param, kw);
        assert_ne!(color_of(&job, "[string]"), th.text);
        assert_eq!(color_of(&job, "# c"), th.weak);
        assert_eq!(color_of(&job, "<# bloc"), th.weak);
        assert_ne!(color_of(&job, "'ok'"), th.text);
        assert_eq!(color_of(&job, "0 }"), param);
    }

    #[test]
    fn gherkin_in_french() {
        let th = th();
        let text = "Fonctionnalité: Tags\n  Scénario: Ajouter\n    Étant donné une note\n    Lorsqu'on ajoute \"A\"\n    Alors elle a <n> tags\n    Et c'est tout\n";
        let mut job = LayoutJob::default();
        gherkin(&mut job, text, &th);
        let kw = color_of(&job, "Fonctionnalité");
        assert_eq!(color_of(&job, "Scénario"), kw);
        let step = color_of(&job, "Étant donné");
        assert_ne!(step, th.text);
        assert_eq!(color_of(&job, "Lorsqu'"), step);
        assert_eq!(color_of(&job, "Alors"), step);
        assert_eq!(color_of(&job, "Et "), step);
    }
}

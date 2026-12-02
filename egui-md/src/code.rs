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

/// Un bloc de code fencé décomposé. `compose` redonne le source.
#[derive(Debug, Clone, PartialEq)]
pub struct CodeParts {
    pub indent: String,
    pub fence: String,
    pub info: String,
    /// corps tel qu'affiché (sans le dernier saut de ligne)
    pub body: String,
    /// ligne de fermeture (avec son saut de ligne éventuel), vide si absente
    pub close: String,
    /// lignes vides après le bloc
    pub trail: String,
    /// bloc non fermé dont le dernier ligne se terminait par `\n`
    pub open_nl: bool,
}

pub fn parse(src: &str) -> Option<CodeParts> {
    let mut lines = src.split_inclusive('\n');
    let first = lines.next()?;
    let t = first.trim_start_matches(' ');
    let indent_len = first.len() - t.len();
    if indent_len > 3 {
        return None;
    }
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|x| *x == c).count();
    if n < 3 {
        return None;
    }
    let fence = c.to_string().repeat(n);
    let info = t[n..].trim().to_string();
    let mut body = String::new();
    let mut close = String::new();
    let mut trail = String::new();
    let mut closed = false;
    for l in lines {
        if closed {
            trail.push_str(l);
            continue;
        }
        let lt = l.trim_start_matches(' ');
        let run = lt.chars().take_while(|x| *x == c).count();
        if l.len() - lt.len() <= 3 && run >= n && lt[run..].trim().is_empty() {
            close = l.to_string();
            closed = true;
        } else {
            body.push_str(l);
        }
    }
    // les lignes vides après la fermeture sont dans `trail` ; la fermeture garde son `\n`
    let open_nl = close.is_empty() && body.ends_with('\n');
    let disp = body.strip_suffix('\n').unwrap_or(&body).to_string();
    Some(CodeParts {
        indent: first[..indent_len].to_string(),
        fence,
        info,
        body: disp,
        close,
        trail,
        open_nl,
    })
}

impl CodeParts {
    pub fn open_line(&self) -> String {
        format!("{}{}{}", self.indent, self.fence, self.info)
    }

    pub fn compose(&self) -> String {
        let mut s = self.open_line();
        s.push('\n');
        s.push_str(&self.body);
        if !self.body.is_empty() && !self.close.is_empty() {
            s.push('\n');
        }
        if self.close.is_empty() && self.open_nl && !self.body.is_empty() {
            s.push('\n');
        }
        s.push_str(&self.close);
        s.push_str(&self.trail);
        s
    }

    /// nombre de caractères avant le corps dans `compose()`
    pub fn body_start(&self) -> usize {
        self.open_line().chars().count() + 1
    }
}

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
    const STRUCT: [&str; 8] = [
        "Feature",
        "Background",
        "Scenario Outline",
        "Scenario Template",
        "Scenario",
        "Example",
        "Examples",
        "Rule",
    ];
    const STEPS: [&str; 6] = ["Given", "When", "Then", "And", "But", "*"];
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
            .find(|k| t.strip_prefix(**k).is_some_and(|r| r.starts_with(' ')))
        {
            job.append(k, 0.0, fmt(&th.mono, step));
            gherkin_inline(job, &t[k.len()..], th, string, param);
        } else {
            job.append(t, 0.0, fmt(&th.mono, th.text));
        }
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

    #[test]
    fn parts_roundtrip() {
        for s in [
            "```rust\nfn main() {}\n```\n\n",
            "```\n```",
            "~~~py\nx\n\ny\n~~~\n",
            "  ```js\n  a\n  ```\n",
            "```rust\nunclosed\n",
        ] {
            let p = parse(s).unwrap_or_else(|| panic!("{s:?}"));
            assert_eq!(p.compose(), s, "{s:?}");
        }
        assert!(parse("    indenté\n").is_none());
        assert_eq!(parse("```rust\nx\n```\n").unwrap().info, "rust");
    }

    #[test]
    fn longer_fence_not_closed_by_shorter() {
        let p = parse("````\n```\ninner\n```\n````\n").unwrap();
        assert_eq!(p.body, "```\ninner\n```");
    }
}

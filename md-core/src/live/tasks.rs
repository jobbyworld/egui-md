//! Tâches à la Obsidian (extension *Tasks*, champs *Dataview*) : états de case au-delà de `[ ]` / `[x]`,
//! métadonnées (dates, priorité, récurrence, identifiants) en émojis ou en champs `[clé:: valeur]`,
//! date de fin écrite en cochant, nouvelle occurrence d'une tâche récurrente.
//!
//! ```text
//! - [/] Écrire le rapport ⏫ 🛫 2026-12-01 📅 2026-12-20 #travail
//! - [ ] Arroser les plantes 🔁 every week 📅 2026-12-15
//! - [x] Payer la facture [due:: 2026-12-10] ✅ 2026-12-09
//! ```

use std::ops::Range;

use super::syntax::{LineKind, Structure};

// ---------------------------------------------------------------------------------------------
// États

/// Nature d'un état de case (celle de l'extension Tasks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusKind {
    Todo,
    InProgress,
    Done,
    Cancelled,
}

/// Un état proposé (menu de la case) : symbole entre crochets, nom, nature.
#[derive(Clone, Copy, Debug)]
pub struct StatusDef {
    pub symbol: char,
    pub name: &'static str,
    pub kind: StatusKind,
}

/// États courants (Obsidian, extension Tasks, thèmes Minimal / Things). Tout autre caractère est un état
/// « à faire » au symbole libre.
pub const STATUSES: &[StatusDef] = &[
    StatusDef { symbol: ' ', name: "À faire", kind: StatusKind::Todo },
    StatusDef { symbol: '/', name: "En cours", kind: StatusKind::InProgress },
    StatusDef { symbol: 'x', name: "Faite", kind: StatusKind::Done },
    StatusDef { symbol: '-', name: "Annulée", kind: StatusKind::Cancelled },
    StatusDef { symbol: '>', name: "Reportée", kind: StatusKind::Todo },
    StatusDef { symbol: '<', name: "Planifiée", kind: StatusKind::Todo },
    StatusDef { symbol: '?', name: "Question", kind: StatusKind::Todo },
    StatusDef { symbol: '!', name: "Importante", kind: StatusKind::Todo },
    StatusDef { symbol: '*', name: "Étoile", kind: StatusKind::Todo },
];

pub fn status_kind(c: char) -> StatusKind {
    match c {
        'x' | 'X' => StatusKind::Done,
        '-' => StatusKind::Cancelled,
        '/' => StatusKind::InProgress,
        _ => StatusKind::Todo,
    }
}

/// Caractère accepté entre les crochets d'une case : espace ou ASCII visible autre que `[` / `]`.
pub fn is_status_char(c: u8) -> bool {
    c == b' ' || (c.is_ascii_graphic() && c != b'[' && c != b']')
}

/// État après un clic sur la case : faite ou annulée → à faire, sinon → faite.
pub fn next_on_click(c: char) -> char {
    match status_kind(c) {
        StatusKind::Done | StatusKind::Cancelled => ' ',
        _ => 'x',
    }
}

// ---------------------------------------------------------------------------------------------
// Métadonnées

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    Highest,
    High,
    Medium,
    Low,
    Lowest,
}

/// Champ d'une tâche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// 📅 échéance
    Due,
    /// ⏳ prévue le
    Scheduled,
    /// 🛫 début
    Start,
    /// ➕ créée le
    Created,
    /// ✅ faite le
    Done,
    /// ❌ annulée le
    Cancelled,
    /// 🔺 ⏫ 🔼 🔽 ⏬
    Priority(Priority),
    /// 🔁 règle (`every week`, `every 2 days when done`…)
    Recurrence,
    /// 🆔 identifiant
    Id,
    /// ⛔ identifiants des tâches dont elle dépend (séparés par des virgules)
    DependsOn,
}

impl Field {
    pub fn is_date(self) -> bool {
        matches!(self, Field::Due | Field::Scheduled | Field::Start | Field::Created | Field::Done | Field::Cancelled)
    }
}

/// Une métadonnée : champ, plage (relative au texte analysé, émoji ou crochets compris), valeur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub field: Field,
    pub range: Range<usize>,
    pub value: String,
}

const EMOJIS: &[(char, Field)] = &[
    ('📅', Field::Due),
    ('📆', Field::Due),
    ('🗓', Field::Due),
    ('⏳', Field::Scheduled),
    ('⌛', Field::Scheduled),
    ('🛫', Field::Start),
    ('➕', Field::Created),
    ('✅', Field::Done),
    ('❌', Field::Cancelled),
    ('🔺', Field::Priority(Priority::Highest)),
    ('⏫', Field::Priority(Priority::High)),
    ('🔼', Field::Priority(Priority::Medium)),
    ('🔽', Field::Priority(Priority::Low)),
    ('⏬', Field::Priority(Priority::Lowest)),
    ('🔁', Field::Recurrence),
    ('🆔', Field::Id),
    ('⛔', Field::DependsOn),
];

/// Champ d'un émoji (`📅` → échéance).
pub fn emoji_field(c: char) -> Option<Field> {
    EMOJIS.iter().find(|e| e.0 == c).map(|e| e.1)
}

/// Émoji d'un champ (celui qu'écrit l'éditeur).
pub fn field_emoji(f: Field) -> char {
    EMOJIS.iter().find(|e| e.1 == f).map_or('?', |e| e.0)
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn dataview_field(key: &str, value: &str) -> Option<Field> {
    Some(match key.to_ascii_lowercase().as_str() {
        "due" => Field::Due,
        "scheduled" => Field::Scheduled,
        "start" => Field::Start,
        "created" => Field::Created,
        "completion" => Field::Done,
        "cancelled" => Field::Cancelled,
        "repeat" => Field::Recurrence,
        "id" => Field::Id,
        "dependson" => Field::DependsOn,
        "priority" => Field::Priority(match value.to_ascii_lowercase().as_str() {
            "highest" => Priority::Highest,
            "high" => Priority::High,
            "medium" => Priority::Medium,
            "low" => Priority::Low,
            "lowest" => Priority::Lowest,
            _ => return None,
        }),
        _ => return None,
    })
}

/// Métadonnées d'un texte de tâche (après la case), dans l'ordre.
pub fn parse_meta(s: &str) -> Vec<Meta> {
    let mut out = vec![];
    let mut it = s.char_indices().peekable();
    while let Some((a, c)) = it.next() {
        if let Some(field) = emoji_field(c) {
            let mut i = a + c.len_utf8();
            if s[i..].starts_with('\u{FE0F}') {
                i += 3;
            }
            let after = &s[i..];
            let ws = after.len() - after.trim_start_matches(' ').len();
            let v0 = i + ws;
            let rest = &s[v0..];
            let end = match field {
                Field::Priority(_) => Some(i),
                f if f.is_date() => is_date(rest.get(..10).unwrap_or("")).then_some(v0 + 10),
                Field::Recurrence => {
                    let stop = rest.char_indices().find(|&(_, c)| emoji_field(c).is_some() || matches!(c, '#' | '^' | '[' | '(')).map_or(rest.len(), |x| x.0);
                    let v = rest[..stop].trim_end();
                    (!v.is_empty()).then_some(v0 + v.len())
                }
                _ => {
                    let n = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | ','))).unwrap_or(rest.len());
                    let n = rest[..n].trim_end_matches(',').len();
                    (n > 0).then_some(v0 + n)
                }
            };
            if let Some(e) = end {
                let value = if matches!(field, Field::Priority(_)) { String::new() } else { s[v0..e].to_string() };
                out.push(Meta { field, range: a..e, value });
                while it.peek().is_some_and(|&(j, _)| j < e) {
                    it.next();
                }
            }
        } else if c == '[' || c == '(' {
            let close = if c == '[' { ']' } else { ')' };
            let body = &s[a + 1..];
            let Some(sep) = body.find("::") else { continue };
            let key = &body[..sep];
            if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                continue;
            }
            let Some(cl) = body[sep..].find(close) else { continue };
            let value = body[sep + 2..sep + cl].trim();
            let Some(field) = dataview_field(key, value) else { continue };
            if field.is_date() && !is_date(value) {
                continue;
            }
            let e = a + 1 + sep + cl + 1;
            let value = if matches!(field, Field::Priority(_)) { String::new() } else { value.to_string() };
            out.push(Meta { field, range: a..e, value });
            while it.peek().is_some_and(|&(j, _)| j < e) {
                it.next();
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Liste des tâches d'un texte (pour l'hôte)

/// Une tâche du texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// rang de la ligne (à partir de 0)
    pub line: usize,
    /// octets de la ligne (sans le `\n`)
    pub range: Range<usize>,
    /// octet du `[` de la case
    pub checkbox: usize,
    pub status: char,
    /// colonnes d'indentation (imbrication)
    pub indent: usize,
    /// texte sans case, métadonnées ni espaces superflus
    pub text: String,
    /// métadonnées (plages absolues dans le texte)
    pub meta: Vec<Meta>,
    /// étiquettes `#tag` (sans le `#`)
    pub tags: Vec<String>,
    /// identifiants (⛔) des tâches du texte dont elle dépend et qui ne sont ni faites ni annulées
    pub blocked_by: Vec<String>,
    /// personnes mentionnées (`@joachim`, `@[Jean Dupont]`, `@[Léa : relire]` avec son action)
    pub mentions: Vec<super::syntax::Mention>,
}

impl Task {
    pub fn kind(&self) -> StatusKind {
        status_kind(self.status)
    }
    /// Valeur d'un champ (`Field::Due` → `2026-12-20`).
    pub fn get(&self, f: Field) -> Option<&str> {
        self.meta.iter().find(|m| m.field == f).map(|m| m.value.as_str())
    }
    pub fn due(&self) -> Option<&str> {
        self.get(Field::Due)
    }
    /// Identifiants des tâches dont elle dépend (⛔ `a,b`).
    pub fn depends_on(&self) -> Vec<&str> {
        self.meta.iter().filter(|m| m.field == Field::DependsOn).flat_map(|m| m.value.split(',')).map(str::trim).filter(|s| !s.is_empty()).collect()
    }
    /// Ouverte et dépendant d'une tâche ouverte.
    pub fn is_blocked(&self) -> bool {
        !self.blocked_by.is_empty() && matches!(self.kind(), StatusKind::Todo | StatusKind::InProgress)
    }
    /// La tâche mentionne `name` (casse ignorée).
    pub fn mentions_person(&self, name: &str) -> bool {
        self.mentions.iter().any(|m| m.name.to_lowercase() == name.to_lowercase())
    }
    pub fn priority(&self) -> Option<Priority> {
        self.meta.iter().find_map(|m| if let Field::Priority(p) = m.field { Some(p) } else { None })
    }
    /// Échéance dépassée au jour `today` (`AAAA-MM-JJ`) et tâche ni faite ni annulée.
    pub fn is_overdue(&self, today: &str) -> bool {
        matches!(self.kind(), StatusKind::Todo | StatusKind::InProgress) && self.due().is_some_and(|d| d < today)
    }
}

fn tags(s: &str) -> Vec<String> {
    let mut out = vec![];
    let b = s.as_bytes();
    for (i, _) in s.match_indices('#') {
        if i > 0 && !b[i - 1].is_ascii_whitespace() {
            continue;
        }
        let r = &s[i + 1..];
        let n = r.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))).unwrap_or(r.len());
        if n > 0 && !r[..n].chars().all(|c| c.is_ascii_digit()) {
            out.push(r[..n].to_string());
        }
    }
    out
}

/// Tâches du texte (hors blocs de code et frontmatter), dans l'ordre.
pub fn tasks(text: &str, st: &Structure) -> Vec<Task> {
    let mut out = vec![];
    for (n, l) in st.lines.iter().enumerate() {
        if matches!(l.kind, LineKind::Code { .. } | LineKind::Front) {
            continue;
        }
        let Some(li) = &l.cls.list else { continue };
        let Some((at, status)) = li.task else { continue };
        let c0 = l.content();
        let body = &text[c0..l.end];
        let meta: Vec<Meta> = parse_meta(body).into_iter().map(|m| Meta { range: m.range.start + c0..m.range.end + c0, ..m }).collect();
        let mut plain = String::new();
        let mut p = c0;
        for m in &meta {
            plain.push_str(&text[p..m.range.start]);
            p = m.range.end;
        }
        plain.push_str(&text[p..l.end]);
        let text_ = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        let mentions = super::syntax::mentions_in(&text_);
        out.push(Task { line: n, range: l.start..l.end, checkbox: l.start + at, status, indent: li.indent, tags: tags(&text_), text: text_, meta, blocked_by: vec![], mentions });
    }
    let open = open_ids(&out);
    for t in &mut out {
        t.blocked_by = t.depends_on().into_iter().filter(|d| open.contains(*d)).map(str::to_string).collect();
    }
    out
}

/// Une mention dans le texte, avec sa ligne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionRef {
    pub name: String,
    /// `@[nom : action]`
    pub action: Option<String>,
    /// octets de la mention
    pub range: Range<usize>,
    /// rang de la ligne
    pub line: usize,
    /// texte de la ligne sans préfixes (liste, case, citation) ni métadonnées de tâche
    pub context: String,
    /// la ligne est une tâche : `[` de sa case et état
    pub task: Option<(usize, char)>,
    /// étiquettes `#tag` de la ligne
    pub tags: Vec<String>,
}

/// Mentions du texte (hors code, liens et lignes de blocs `[todo]` / `[mention]` / `[TOC]`), dans l'ordre.
pub fn mention_refs(text: &str, st: &Structure) -> Vec<MentionRef> {
    use super::syntax::{MENTION, WidgetKind, inline_spans};
    let mut out = vec![];
    for p in 0..st.paras.len() {
        let r = st.para_range(p);
        let mut spans: Vec<_> = inline_spans(&text[r.clone()]).into_iter().filter(|s| s.style == MENTION).collect();
        spans.sort_by_key(|s| s.range.start);
        for sp in spans {
            let range = r.start + sp.range.start..r.start + sp.range.end;
            let n = st.line_of(range.start);
            let l = &st.lines[n];
            if l.widget.is_some_and(|k| matches!(st.widgets[k].kind, WidgetKind::Tasks(_) | WidgetKind::Mentions(_) | WidgetKind::Toc(_))) {
                continue;
            }
            let m = &super::syntax::mentions_in(&text[range.clone()])[..];
            let Some(m) = m.first().cloned() else { continue };
            let task = l.cls.list.as_ref().and_then(|li| li.task).map(|(at, c)| (l.start + at, c));
            let body = &text[l.content()..l.end];
            let mut plain = String::new();
            let mut q = 0;
            if task.is_some() {
                for mm in parse_meta(body) {
                    plain.push_str(&body[q..mm.range.start]);
                    q = mm.range.end;
                }
            }
            plain.push_str(&body[q..]);
            let context = plain.split_whitespace().collect::<Vec<_>>().join(" ");
            out.push(MentionRef { name: m.name, action: m.action, range, line: n, tags: tags(&context), context, task });
        }
    }
    out
}

/// Identifiants (🆔) des tâches ni faites ni annulées.
pub fn open_ids(tasks: &[Task]) -> std::collections::HashSet<String> {
    tasks.iter().filter(|t| matches!(t.kind(), StatusKind::Todo | StatusKind::InProgress)).filter_map(|t| t.get(Field::Id)).map(str::to_string).collect()
}

// ---------------------------------------------------------------------------------------------
// Dates

/// Jours depuis le 1970-01-01 (calendrier grégorien proleptique).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// `AAAA-MM-JJ` d'un nombre de jours depuis 1970.
pub fn format_date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse_date(s: &str) -> Option<i64> {
    if !is_date(s) {
        return None;
    }
    let (y, m, d) = (s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m, d))
}

fn month_len(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Règle de récurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    Days(u32),
    /// toutes les N semaines ; jours visés (bit 0 lundi … bit 6 dimanche ; 0 : le même jour de la semaine)
    Weeks(u32, u8),
    /// tous les N mois ; jour du mois visé (`Some(0)` : le dernier ; `None` : le même jour)
    Months(u32, Option<u8>),
    Years(u32),
    /// du lundi au vendredi
    Weekday,
}

const DAY_NAMES: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn day_bit(w: &str) -> Option<u8> {
    let w = w.trim_end_matches(',');
    (w.len() >= 3).then(|| DAY_NAMES.iter().position(|d| d.starts_with(w) || *d == w.trim_end_matches('s'))).flatten().map(|i| 1 << i)
}

/// Jour de la semaine (0 lundi … 6 dimanche) d'une date en jours depuis 1970 (un jeudi).
pub fn weekday(days: i64) -> u32 {
    (days + 3).rem_euclid(7) as u32
}

/// Règle de l'extension Tasks (anglais) suivie de `when done` facultatif :
/// `every [N] day(s)` · `every weekday` · `every [N] week(s) [on Monday, Wednesday and Friday]` · `every Monday` ·
/// `every [N] month(s) [on the 15th | on the last [day]]` · `every [N] year(s)`. Autre chose : `None`.
pub fn parse_recurrence(rule: &str) -> Option<(Every, bool)> {
    let r = rule.trim().to_ascii_lowercase();
    let (r, when_done) = match r.strip_suffix("when done") {
        Some(x) => (x.trim_end().to_string(), true),
        None => (r, false),
    };
    let mut w = r.split_whitespace().filter(|w| *w != "and").peekable();
    if w.next()? != "every" {
        return None;
    }
    let mut first = w.next()?;
    if first == "weekday" {
        return w.next().is_none().then_some((Every::Weekday, when_done));
    }
    if day_bit(first).is_some() {
        let mut mask = day_bit(first)?;
        for d in w {
            mask |= day_bit(d)?;
        }
        return Some((Every::Weeks(1, mask), when_done));
    }
    let mut n = 1;
    if let Ok(k) = first.trim_end_matches(',').parse::<u32>() {
        n = k.max(1);
        first = w.next()?;
    }
    let unit = first.trim_end_matches(',');
    let unit = unit.strip_suffix('s').unwrap_or(unit);
    let on = w.next();
    if on.is_some_and(|o| o != "on") {
        return None;
    }
    let e = match unit {
        "day" if on.is_none() => Every::Days(n),
        "year" if on.is_none() => Every::Years(n),
        "week" => {
            let mut mask = 0;
            for d in w.by_ref() {
                mask |= day_bit(d)?;
            }
            if on.is_some() && mask == 0 {
                return None;
            }
            Every::Weeks(n, mask)
        }
        "month" => match on {
            None => Every::Months(n, None),
            Some(_) => {
                if w.next()? != "the" {
                    return None;
                }
                let o = w.next()?;
                let day = if o == "last" {
                    0
                } else {
                    let k: u8 = o.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok()?;
                    if !(1..=31).contains(&k) {
                        return None;
                    }
                    k
                };
                if w.next().is_some_and(|x| x != "day") {
                    return None;
                }
                Every::Months(n, Some(day))
            }
        },
        _ => return None,
    };
    w.next().is_none().then_some((e, when_done))
}

fn add_months(days: i64, k: i64, day: Option<u8>) -> i64 {
    let (y, m, d) = civil_from_days(days);
    let t = y * 12 + (m as i64 - 1) + k;
    let (ny, nm) = (t.div_euclid(12), (t.rem_euclid(12) + 1) as u32);
    let len = month_len(ny, nm);
    let d = match day {
        None => d.min(len),
        Some(0) => len,
        Some(k) => (k as u32).min(len),
    };
    days_from_civil(ny, nm, d)
}

/// Prochaine date de la règle après `days` (fin de mois ramenée au dernier jour du mois visé).
pub fn add_every(days: i64, e: Every) -> i64 {
    match e {
        Every::Days(n) => days + n as i64,
        Every::Weeks(n, 0) => days + 7 * n as i64,
        Every::Weeks(n, mask) => {
            let wd = weekday(days);
            // un jour visé plus tard dans la même semaine, sinon le premier jour visé N semaines plus loin
            if let Some(k) = (wd + 1..7).find(|k| mask & (1 << k) != 0) {
                return days + (k - wd) as i64;
            }
            let monday = days - wd as i64 + 7 * n as i64;
            monday + (0..7).find(|k| mask & (1 << k) != 0).unwrap_or(0) as i64
        }
        Every::Months(n, None) => add_months(days, n as i64, None),
        Every::Months(n, Some(day)) => {
            let (y, m, d) = civil_from_days(days);
            let target = if day == 0 { month_len(y, m) } else { (day as u32).min(month_len(y, m)) };
            if d < target { days_from_civil(y, m, target) } else { add_months(days, n as i64, Some(day)) }
        }
        Every::Years(n) => add_months(days, 12 * n as i64, None),
        Every::Weekday => {
            let mut d = days + 1;
            while weekday(d) >= 5 {
                d += 1;
            }
            d
        }
    }
}

/// Prochaine occurrence d'une ligne de tâche récurrente faite : case vide, dates de fin / d'annulation
/// retirées ; la date de référence (échéance, sinon prévue, sinon début) passe à la date suivante de la règle
/// après elle (« when done » : après aujourd'hui), les autres dates gardent leur écart avec elle. `None` : pas de
/// récurrence lisible, ou aucune date à avancer.
pub fn next_occurrence(line: &str, checkbox: usize, today: &str) -> Option<String> {
    let body0 = checkbox + 3;
    let meta = parse_meta(&line[body0..]);
    let rule = meta.iter().find(|m| m.field == Field::Recurrence)?;
    let (every, when_done) = parse_recurrence(&rule.value)?;
    let shifting = |f: Field| matches!(f, Field::Due | Field::Scheduled | Field::Start);
    let reference = [Field::Due, Field::Scheduled, Field::Start].into_iter().find_map(|f| meta.iter().find(|m| m.field == f))?;
    let base = if when_done { parse_date(today)? } else { parse_date(&reference.value)? };
    let delta = add_every(base, every) - parse_date(&reference.value)?;
    let mut out = String::new();
    out.push_str(&line[..checkbox]);
    out.push_str("[ ]");
    let mut p = body0;
    for m in &meta {
        let (a, b) = (m.range.start + body0, m.range.end + body0);
        if matches!(m.field, Field::Done | Field::Cancelled) {
            let mut s = &line[p..a];
            if s.ends_with(' ') {
                s = &s[..s.len() - 1];
            }
            out.push_str(s);
            p = b;
        } else if shifting(m.field) {
            out.push_str(&line[p..a]);
            // la date de référence suit la règle, les autres gardent leur écart avec elle
            let shifted = parse_date(&m.value)? + delta;
            let seg = &line[a..b];
            let v = seg.rfind(m.value.as_str()).unwrap_or(seg.len() - 10);
            out.push_str(&format!("{}{}{}", &seg[..v], format_date(shifted), &seg[v + 10..]));
            p = b;
        }
    }
    out.push_str(&line[p..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emojis_and_dataview_fields() {
        let s = "Rapport ⏫ 🛫 2026-12-01 📅 2026-12-20 🔁 every week when done [created:: 2026-11-30] #travail 🆔 abc ⛔ x1,y2";
        let m = parse_meta(s);
        let f: Vec<_> = m.iter().map(|m| (m.field, m.value.as_str())).collect();
        assert_eq!(
            f,
            vec![
                (Field::Priority(Priority::High), ""),
                (Field::Start, "2026-12-01"),
                (Field::Due, "2026-12-20"),
                (Field::Recurrence, "every week when done"),
                (Field::Created, "2026-11-30"),
                (Field::Id, "abc"),
                (Field::DependsOn, "x1,y2"),
            ]
        );
        assert_eq!(&s[m[2].range.clone()], "📅 2026-12-20");
        assert_eq!(&s[m[4].range.clone()], "[created:: 2026-11-30]");
        // une date mal formée n'est pas une métadonnée
        assert!(parse_meta("📅 demain").is_empty());
        assert_eq!(parse_meta("(priority:: low)")[0].field, Field::Priority(Priority::Low));
    }

    #[test]
    fn task_list() {
        let t = "# T\n\n- [/] un ⏫ 📅 2026-12-01 #a\n  - [-] deux\n\n```\n- [ ] code\n```\n- pas une tâche\n";
        let st = Structure::new(t);
        let v = tasks(t, &st);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].status, v[0].kind()), ('/', StatusKind::InProgress));
        assert_eq!(v[0].text, "un #a");
        assert_eq!(v[0].tags, vec!["a"]);
        assert_eq!(v[0].due(), Some("2026-12-01"));
        assert_eq!(v[0].priority(), Some(Priority::High));
        assert!(v[0].is_overdue("2026-12-14"));
        assert_eq!((v[1].status, v[1].indent), ('-', 2));
        let t2 = "- [ ] Relire @[Léa : chapitre 2] avec @paul\n";
        let w = tasks(t2, &Structure::new(t2));
        assert_eq!(w[0].mentions[0].action.as_deref(), Some("chapitre 2"));
        assert!(w[0].mentions_person("LÉA") && w[0].mentions_person("paul"));
        assert!(!v[1].is_overdue("2030-01-01"));
    }

    #[test]
    fn mention_references() {
        let t = "[mention @léa]\n\nRéunion avec @léa.\n\n- [/] Relire @[Léa : chapitre 2] 📅 2026-12-20 #livre\n\n`@code`\n";
        let st = Structure::new(t);
        let v = mention_refs(t, &st);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name.as_str(), v[0].line, v[0].task), ("léa", 2, None));
        assert_eq!(v[1].action.as_deref(), Some("chapitre 2"));
        assert_eq!(v[1].context, "Relire @[Léa : chapitre 2] #livre");
        assert_eq!(v[1].tags, vec!["livre"]);
        assert_eq!(v[1].task.map(|t| t.1), Some('/'));
    }

    #[test]
    fn dependencies() {
        let t = "- [ ] a 🆔 a1\n- [x] b 🆔 b1\n- [ ] c ⛔ a1,b1\n- [ ] d ⛔ b1\n";
        let v = tasks(t, &Structure::new(t));
        assert_eq!(v[2].depends_on(), vec!["a1", "b1"]);
        assert_eq!(v[2].blocked_by, vec!["a1"]);
        assert!(v[2].is_blocked());
        assert!(!v[3].is_blocked());
    }

    #[test]
    fn dates() {
        for s in ["1970-01-01", "2000-02-29", "2026-12-14", "2100-03-01"] {
            assert_eq!(format_date(parse_date(s).unwrap()), s);
        }
        let d = parse_date("2026-01-31").unwrap();
        assert_eq!(format_date(add_every(d, Every::Months(1, None))), "2026-02-28");
        assert_eq!(format_date(add_every(d, Every::Weeks(2, 0))), "2026-02-14");
        assert_eq!(parse_recurrence("every 3 days"), Some((Every::Days(3), false)));
        assert_eq!(parse_recurrence("every month when done"), Some((Every::Months(1, None), true)));
        assert_eq!(parse_recurrence("every week on Monday, Wednesday and Friday"), Some((Every::Weeks(1, 0b10101), false)));
        assert_eq!(parse_recurrence("every Tuesday"), Some((Every::Weeks(1, 0b10), false)));
        assert_eq!(parse_recurrence("every 2 weeks on sunday"), Some((Every::Weeks(2, 0b1000000), false)));
        assert_eq!(parse_recurrence("every weekday"), Some((Every::Weekday, false)));
        assert_eq!(parse_recurrence("every month on the 15th"), Some((Every::Months(1, Some(15)), false)));
        assert_eq!(parse_recurrence("every 3 months on the last day"), Some((Every::Months(3, Some(0)), false)));
        assert_eq!(parse_recurrence("every week on payday"), None);
        assert_eq!(parse_recurrence("every blue moon"), None);
        // 2026-12-14 est un lundi
        let mon = parse_date("2026-12-14").unwrap();
        assert_eq!(weekday(mon), 0);
        let f = |e| format_date(add_every(mon, e));
        assert_eq!(f(Every::Weeks(1, 0b10101)), "2026-12-16");
        assert_eq!(f(Every::Weeks(2, 0b1)), "2026-12-28");
        assert_eq!(f(Every::Weekday), "2026-12-15");
        assert_eq!(format_date(add_every(parse_date("2026-12-18").unwrap(), Every::Weekday)), "2026-12-21");
        assert_eq!(f(Every::Months(1, Some(15))), "2026-12-15");
        assert_eq!(format_date(add_every(parse_date("2026-12-15").unwrap(), Every::Months(1, Some(15)))), "2027-01-15");
        assert_eq!(f(Every::Months(1, Some(0))), "2026-12-31");
        assert_eq!(format_date(add_every(parse_date("2027-01-31").unwrap(), Every::Months(1, Some(0)))), "2027-02-28");
    }

    #[test]
    fn next_occurrences() {
        let l = "- [x] Arroser 🔁 every week ⏳ 2026-12-10 📅 2026-12-12 ✅ 2026-12-13";
        assert_eq!(next_occurrence(l, 2, "2026-12-13").unwrap(), "- [ ] Arroser 🔁 every week ⏳ 2026-12-17 📅 2026-12-19");
        let l = "- [x] Courir 🔁 every 2 days when done 📅 2026-12-01 [start:: 2026-11-30]";
        assert_eq!(next_occurrence(l, 2, "2026-12-14").unwrap(), "- [ ] Courir 🔁 every 2 days when done 📅 2026-12-16 [start:: 2026-12-15]");
        assert_eq!(next_occurrence("- [x] Sans date 🔁 every day", 2, "2026-12-14"), None);
    }
}

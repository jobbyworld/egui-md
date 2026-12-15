//! Une tâche à éditer champ par champ (une fenêtre de saisie) : relue depuis sa ligne, réécrite dans l'ordre de
//! l'extension Tasks d'Obsidian, sans perdre ce qu'elle ne connaît pas (texte, étiquettes, mentions, ancre `^id`).
//! Et la récurrence (`🔁 every 2 weeks on Monday`) construite sans syntaxe, décrite en français.

use std::ops::Range;

use super::tasks::{Every, Field, Priority, field_emoji, parse_meta, parse_recurrence};
use super::{Change, Doc, EditKind, Sel};

/// Une tâche et tous ses champs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskDraft {
    /// ce qui précède la case : indentation, citation, puce (`- `, `  * `, `1. `)
    pub prefix: String,
    /// caractère entre les crochets (` `, `/`, `x`, `-`…)
    pub status: char,
    /// le texte, étiquettes et mentions compris, sans les métadonnées
    pub text: String,
    pub priority: Option<Priority>,
    /// dates `AAAA-MM-JJ`
    pub due: Option<String>,
    pub scheduled: Option<String>,
    pub start: Option<String>,
    pub created: Option<String>,
    pub done: Option<String>,
    pub cancelled: Option<String>,
    /// règle de l'extension Tasks (`every week when done`)
    pub recurrence: Option<String>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    /// ancre de bloc en fin de ligne (` ^abc`), gardée telle quelle
    pub anchor: String,
}

impl Default for TaskDraft {
    fn default() -> Self {
        Self {
            prefix: "- ".into(),
            status: ' ',
            text: String::new(),
            priority: None,
            due: None,
            scheduled: None,
            start: None,
            created: None,
            done: None,
            cancelled: None,
            recurrence: None,
            id: None,
            depends_on: vec![],
            anchor: String::new(),
        }
    }
}

/// Longueur du préfixe d'une ligne de tâche (jusqu'au `[`), ou `None`.
fn task_prefix_len(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut i = 0;
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i < b.len() && b[i] == b'>' {
            i += 1;
            continue;
        }
        break;
    }
    match b.get(i)? {
        b'-' | b'*' | b'+' => i += 1,
        c if c.is_ascii_digit() => {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if !matches!(b.get(i)?, b'.' | b')') {
                return None;
            }
            i += 1;
        }
        _ => return None,
    }
    if b.get(i)? != &b' ' {
        return None;
    }
    while b.get(i + 1) == Some(&b' ') {
        i += 1;
    }
    i += 1;
    (b.get(i) == Some(&b'[') && b.get(i + 2) == Some(&b']') && super::tasks::is_status_char(*b.get(i + 1)?)).then_some(i)
}

impl TaskDraft {
    /// Relit une ligne de tâche (`- [ ] …`) ; `None` si ce n'en est pas une.
    pub fn parse(line: &str) -> Option<Self> {
        let p = task_prefix_len(line)?;
        let status = line.as_bytes()[p + 1] as char;
        let mut rest = &line[p + 3..];
        // ancre de bloc finale
        let mut anchor = String::new();
        if let Some(k) = rest.rfind(" ^")
            && rest[k + 2..].chars().all(|c| c.is_alphanumeric() || c == '-')
            && k + 2 < rest.len()
        {
            anchor = rest[k..].to_string();
            rest = &rest[..k];
        }
        let mut d = TaskDraft { prefix: line[..p].to_string(), status, anchor, ..Default::default() };
        let metas = parse_meta(rest);
        let mut kept = String::new();
        let mut from = 0;
        for m in &metas {
            kept.push_str(&rest[from..m.range.start]);
            kept.push(' ');
            from = m.range.end;
            let v = Some(m.value.clone());
            match m.field {
                Field::Due => d.due = v,
                Field::Scheduled => d.scheduled = v,
                Field::Start => d.start = v,
                Field::Created => d.created = v,
                Field::Done => d.done = v,
                Field::Cancelled => d.cancelled = v,
                Field::Priority(p) => d.priority = Some(p),
                Field::Recurrence => d.recurrence = v,
                Field::Id => d.id = v,
                Field::DependsOn => d.depends_on.extend(m.value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)),
            }
        }
        kept.push_str(&rest[from..]);
        d.text = kept.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(d)
    }

    /// La ligne : texte, 🆔, ⛔, priorité, 🔁, ➕, 🛫, ⏳, 📅, ❌, ✅ (l'ordre de l'extension Tasks), puis l'ancre.
    pub fn to_line(&self) -> String {
        let mut s = format!("{}[{}] {}", self.prefix, self.status, self.text.trim());
        let mut add = |f: Field, v: &str| {
            let v = v.trim();
            if !s.ends_with(' ') {
                s.push(' ');
            }
            s.push(field_emoji(f));
            if !v.is_empty() {
                s.push(' ');
                s.push_str(v);
            }
        };
        let some = |o: &Option<String>| o.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        if let Some(v) = some(&self.id) {
            add(Field::Id, &v);
        }
        let deps: Vec<&str> = self.depends_on.iter().map(|d| d.trim()).filter(|d| !d.is_empty()).collect();
        if !deps.is_empty() {
            add(Field::DependsOn, &deps.join(","));
        }
        if let Some(p) = self.priority {
            add(Field::Priority(p), "");
        }
        for (f, v) in [
            (Field::Recurrence, &self.recurrence),
            (Field::Created, &self.created),
            (Field::Start, &self.start),
            (Field::Scheduled, &self.scheduled),
            (Field::Due, &self.due),
            (Field::Cancelled, &self.cancelled),
            (Field::Done, &self.done),
        ] {
            if let Some(v) = some(v) {
                add(f, &v);
            }
        }
        let mut s = s.trim_end().to_string();
        if s.ends_with(']') && self.text.trim().is_empty() {
            s.push(' ');
        }
        s + &self.anchor
    }

    /// La date d'un champ daté.
    pub fn date(&self, f: Field) -> Option<&str> {
        match f {
            Field::Due => self.due.as_deref(),
            Field::Scheduled => self.scheduled.as_deref(),
            Field::Start => self.start.as_deref(),
            Field::Created => self.created.as_deref(),
            Field::Done => self.done.as_deref(),
            Field::Cancelled => self.cancelled.as_deref(),
            _ => None,
        }
    }

    pub fn set_date(&mut self, f: Field, v: Option<String>) {
        let slot = match f {
            Field::Due => &mut self.due,
            Field::Scheduled => &mut self.scheduled,
            Field::Start => &mut self.start,
            Field::Created => &mut self.created,
            Field::Done => &mut self.done,
            Field::Cancelled => &mut self.cancelled,
            _ => return,
        };
        *slot = v;
    }
}

/// La ligne de `p` et sa tâche, s'il y en a une.
pub fn task_at(text: &str, p: usize) -> Option<(Range<usize>, TaskDraft)> {
    let p = p.min(text.len());
    let a = text[..p].rfind('\n').map_or(0, |i| i + 1);
    let b = text[p..].find('\n').map_or(text.len(), |i| p + i);
    TaskDraft::parse(&text[a..b]).map(|d| (a..b, d))
}

/// Écrit la tâche : remplace celle de la ligne du caret ; sinon remplace la ligne vide du caret, ou va sous sa
/// ligne (une ligne de liste) ou sous son paragraphe. Le caret finit au bout du texte de la tâche.
pub fn set_task(d: &mut Doc, draft: &TaskDraft, now: f64) {
    let line = draft.to_line();
    let text_end = |start: usize| start + draft.prefix.len() + 4 + draft.text.trim().len();
    let p = d.sel.max();
    let (a, b) = (d.line_start(p), d.line_end(p));
    let here = &d.text[a..b];
    if TaskDraft::parse(here).is_some() || here.trim().is_empty() {
        let at = text_end(a).min(a + line.len());
        d.apply(vec![Change::new(a..b, line)], Some(Sel::caret(at)), EditKind::Other, now);
        return;
    }
    let in_list = here.trim_start().starts_with(['-', '*', '+']) || here.trim_start().starts_with(|c: char| c.is_ascii_digit());
    if in_list {
        let at = text_end(b + 1).min(b + 1 + line.len());
        d.apply(vec![Change::new(b..b, format!("\n{line}"))], Some(Sel::caret(at)), EditKind::Other, now);
    } else {
        super::blocks::insert_block(d, &format!("{line}$0"), now);
        let p = d.sel.max();
        let a = d.line_start(p);
        d.set_sel(Sel::caret(text_end(a).min(p)));
    }
}

/// Réécrit la tâche de la ligne qui contient l'octet `at` (rien si ce n'est pas une tâche), sans déplacer le caret
/// par rapport au texte qui l'entoure.
pub fn set_task_at(d: &mut Doc, at: usize, draft: &TaskDraft, now: f64) {
    let (a, b) = (d.line_start(at.min(d.text.len())), d.line_end(at.min(d.text.len())));
    if TaskDraft::parse(&d.text[a..b]).is_none() {
        return;
    }
    let line = draft.to_line();
    let delta = line.len() as isize - (b - a) as isize;
    let shift = |p: usize| if p > b { (p as isize + delta) as usize } else if p > a { a + (p - a).min(line.len()) } else { p };
    let sel = Sel::new(shift(d.sel.anchor), shift(d.sel.head));
    d.apply(vec![Change::new(a..b, line)], Some(sel), EditKind::Other, now);
}

/// Un identifiant 🆔 libre : six lettres et chiffres tirés de `seed`, absents de `taken`.
pub fn new_id(seed: u64, taken: &[String]) -> String {
    const ABC: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    loop {
        let mut s = String::new();
        for _ in 0..6 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            s.push(ABC[(x % ABC.len() as u64) as usize] as char);
        }
        if !taken.contains(&s) {
            return s;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Récurrence

/// Unité d'une récurrence, pour une fenêtre de saisie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatUnit {
    Day,
    /// du lundi au vendredi
    Weekday,
    Week,
    Month,
    Year,
}

/// Une récurrence en champs : « tous les `n` `unit` », les jours de la semaine, le jour du mois, « à partir de la
/// date où elle est faite ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub n: u32,
    pub unit: RepeatUnit,
    /// semaines : jours visés (bit 0 lundi … bit 6 dimanche ; 0 : le même jour)
    pub days: u8,
    /// mois : jour visé (`Some(0)` : le dernier ; `None` : le même jour)
    pub month_day: Option<u8>,
    pub when_done: bool,
}

impl Default for Repeat {
    fn default() -> Self {
        Self { n: 1, unit: RepeatUnit::Week, days: 0, month_day: None, when_done: false }
    }
}

const DAYS_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_FR: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

fn ordinal(k: u8) -> String {
    let suffix = match (k % 10, k % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{k}{suffix}")
}

fn list_fr(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} et {last}", rest.join(", ")),
    }
}

impl Repeat {
    /// Relit une règle (`every 2 weeks on Monday when done`) ; `None` si elle n'est pas comprise.
    pub fn parse(rule: &str) -> Option<Self> {
        let (every, when_done) = parse_recurrence(rule)?;
        let base = Repeat { when_done, ..Default::default() };
        Some(match every {
            Every::Days(n) => Repeat { n, unit: RepeatUnit::Day, ..base },
            Every::Weekday => Repeat { unit: RepeatUnit::Weekday, ..base },
            Every::Weeks(n, days) => Repeat { n, unit: RepeatUnit::Week, days, ..base },
            Every::Months(n, month_day) => Repeat { n, unit: RepeatUnit::Month, month_day, ..base },
            Every::Years(n) => Repeat { n, unit: RepeatUnit::Year, ..base },
        })
    }

    /// La règle de l'extension Tasks (en anglais, lisible par Obsidian).
    pub fn to_rule(&self) -> String {
        let n = self.n.max(1);
        let unit = |one: &str| if n == 1 { format!("every {one}") } else { format!("every {n} {one}s") };
        let mut r = match self.unit {
            RepeatUnit::Day => unit("day"),
            RepeatUnit::Weekday => "every weekday".into(),
            RepeatUnit::Week if self.days == 0 => unit("week"),
            RepeatUnit::Week => {
                let names: Vec<&str> = (0..7).filter(|i| self.days & (1 << i) != 0).map(|i| DAYS_EN[i]).collect();
                format!("{} on {}", unit("week"), names.join(", "))
            }
            RepeatUnit::Month => match self.month_day {
                None => unit("month"),
                Some(0) => format!("{} on the last", unit("month")),
                Some(k) => format!("{} on the {}", unit("month"), ordinal(k.min(31))),
            },
            RepeatUnit::Year => unit("year"),
        };
        if self.when_done {
            r.push_str(" when done");
        }
        r
    }

    /// En français : « Toutes les 2 semaines, le lundi et le vendredi ».
    pub fn describe(&self) -> String {
        let n = self.n.max(1);
        let each = |one: &str, many: &str, fem: bool| {
            if n == 1 {
                format!("Chaque {one}")
            } else {
                format!("{} les {n} {many}", if fem { "Toutes" } else { "Tous" })
            }
        };
        let mut s = match self.unit {
            RepeatUnit::Day => each("jour", "jours", false),
            RepeatUnit::Weekday => "Chaque jour ouvré".into(),
            RepeatUnit::Week => {
                let base = each("semaine", "semaines", true);
                if self.days == 0 {
                    base
                } else {
                    let names: Vec<String> = (0..7).filter(|i| self.days & (1 << i) != 0).map(|i| format!("le {}", DAYS_FR[i])).collect();
                    format!("{base}, {}", list_fr(&names))
                }
            }
            RepeatUnit::Month => {
                let base = each("mois", "mois", false);
                match self.month_day {
                    None => base,
                    Some(0) => format!("{base}, le dernier jour"),
                    Some(1) => format!("{base}, le 1er"),
                    Some(k) => format!("{base}, le {k}"),
                }
            }
            RepeatUnit::Year => each("année", "ans", true).replace("Toutes les", "Tous les"),
        };
        if self.when_done {
            s.push_str(", à compter du jour où elle est faite");
        }
        s
    }
}

/// Règles proposées pendant la saisie après 🔁 : (libellé français, règle), filtrées par `query`.
pub fn recurrence_suggestions(query: &str) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    let mut rules: Vec<Repeat> = vec![
        Repeat { unit: RepeatUnit::Day, ..Default::default() },
        Repeat { unit: RepeatUnit::Weekday, ..Default::default() },
        Repeat { unit: RepeatUnit::Week, ..Default::default() },
        Repeat { n: 2, unit: RepeatUnit::Week, ..Default::default() },
        Repeat { unit: RepeatUnit::Month, ..Default::default() },
        Repeat { unit: RepeatUnit::Month, month_day: Some(1), ..Default::default() },
        Repeat { unit: RepeatUnit::Month, month_day: Some(0), ..Default::default() },
        Repeat { n: 3, unit: RepeatUnit::Month, ..Default::default() },
        Repeat { unit: RepeatUnit::Year, ..Default::default() },
    ];
    for i in 0..7 {
        rules.push(Repeat { unit: RepeatUnit::Week, days: 1 << i, ..Default::default() });
    }
    // une règle tapée en entier passe en tête
    let mut out = vec![];
    if let Some(r) = Repeat::parse(&q) {
        out.push((r.describe(), r.to_rule()));
    }
    let plain = |s: &str| s.to_lowercase().replace(['é', 'è'], "e");
    let qp = plain(&q);
    for r in rules {
        let (label, rule) = (r.describe(), r.to_rule());
        // chaque mot tapé commence un mot du libellé (« chaque se » → « Chaque semaine »), ou la règle le contient
        let words: Vec<String> = plain(&label).split([' ', ',']).map(str::to_string).collect();
        let hit = qp.split_whitespace().all(|w| words.iter().any(|x| x.starts_with(w))) || rule.contains(&q);
        if hit && !out.iter().any(|(_, x)| *x == rule) {
            out.push((label, rule));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_read_and_written_back_in_the_order_of_tasks() {
        let line = "  - [/] Écrire le rapport 📅 2026-12-20 #travail ⏫ @joachim 🛫 2026-12-01 🔁 every week when done ⛔ ab1,cd2 ^r1";
        let d = TaskDraft::parse(line).unwrap();
        assert_eq!(d.prefix, "  - ");
        assert_eq!(d.status, '/');
        assert_eq!(d.text, "Écrire le rapport #travail @joachim");
        assert_eq!(d.priority, Some(Priority::High));
        assert_eq!(d.due.as_deref(), Some("2026-12-20"));
        assert_eq!(d.recurrence.as_deref(), Some("every week when done"));
        assert_eq!(d.depends_on, ["ab1", "cd2"]);
        assert_eq!(d.anchor, " ^r1");
        assert_eq!(
            d.to_line(),
            "  - [/] Écrire le rapport #travail @joachim ⛔ ab1,cd2 ⏫ 🔁 every week when done 🛫 2026-12-01 📅 2026-12-20 ^r1"
        );
        assert_eq!(TaskDraft::parse(&d.to_line()).unwrap(), d);
        assert!(TaskDraft::parse("- pas une tâche").is_none());
        assert_eq!(TaskDraft::parse("> 1. [ ] cité").unwrap().prefix, "> 1. ");
        assert_eq!(TaskDraft::default().to_line(), "- [ ] ");
    }

    #[test]
    fn a_task_is_written_where_the_caret_is() {
        let draft = TaskDraft { text: "Appeler".into(), due: Some("2026-12-18".into()), ..Default::default() };
        // une ligne vide : remplacée
        let mut d = Doc::new("Intro\n\n");
        d.set_sel(Sel::caret(6));
        set_task(&mut d, &draft, 0.0);
        assert_eq!(d.text, "Intro\n- [ ] Appeler 📅 2026-12-18\n");
        assert_eq!(d.sel.head, "Intro\n- [ ] Appeler".len());
        // la tâche du caret : remplacée
        let again = TaskDraft { priority: Some(Priority::Highest), ..draft.clone() };
        set_task(&mut d, &again, 0.0);
        assert_eq!(d.text, "Intro\n- [ ] Appeler 🔺 📅 2026-12-18\n");
        // une ligne de liste : la tâche va dessous
        let mut d = Doc::new("- courses");
        d.set_sel(Sel::caret(3));
        set_task(&mut d, &draft, 0.0);
        assert_eq!(d.text, "- courses\n- [ ] Appeler 📅 2026-12-18");
        // un paragraphe : dessous, après une ligne vide
        let mut d = Doc::new("Texte");
        set_task(&mut d, &draft, 0.0);
        assert_eq!(d.text, "Texte\n\n- [ ] Appeler 📅 2026-12-18");
        assert_eq!(d.sel.head, "Texte\n\n- [ ] Appeler".len());
    }

    #[test]
    fn a_recurrence_is_built_without_syntax() {
        let r = Repeat { n: 2, unit: RepeatUnit::Week, days: 0b10001, when_done: false, month_day: None };
        assert_eq!(r.to_rule(), "every 2 weeks on Monday, Friday");
        assert_eq!(r.describe(), "Toutes les 2 semaines, le lundi et le vendredi");
        assert_eq!(Repeat::parse(&r.to_rule()), Some(r));
        let m = Repeat { unit: RepeatUnit::Month, month_day: Some(0), when_done: true, ..Default::default() };
        assert_eq!(m.to_rule(), "every month on the last when done");
        assert_eq!(m.describe(), "Chaque mois, le dernier jour, à compter du jour où elle est faite");
        assert_eq!(Repeat::parse(&m.to_rule()), Some(m));
        let k = Repeat { unit: RepeatUnit::Month, month_day: Some(22), ..Default::default() };
        assert_eq!(k.to_rule(), "every month on the 22nd");
        assert_eq!(Repeat::parse(&k.to_rule()), Some(k));
        assert_eq!(Repeat { n: 3, unit: RepeatUnit::Year, ..Default::default() }.describe(), "Tous les 3 ans");
        assert_eq!(Repeat { unit: RepeatUnit::Year, ..Default::default() }.describe(), "Chaque année");
        let s = recurrence_suggestions("lun");
        assert_eq!(s[0].1, "every week on Monday", "{s:?}");
        assert_eq!(recurrence_suggestions("every 3 days")[0].0, "Tous les 3 jours");
        assert_eq!(recurrence_suggestions("chaque se")[0].1, "every week");
    }

    #[test]
    fn another_task_is_rewritten_without_moving_the_caret() {
        let mut d = Doc::new("- [ ] Relire\n- [ ] Publier");
        let caret = d.text.len();
        d.set_sel(Sel::caret(caret));
        let mut other = TaskDraft::parse("- [ ] Relire").unwrap();
        other.id = Some("r1".into());
        set_task_at(&mut d, 2, &other, 0.0);
        assert_eq!(d.text, "- [ ] Relire 🆔 r1\n- [ ] Publier");
        assert_eq!(d.sel.head, d.text.len());
    }

    #[test]
    fn a_new_id_is_free() {
        let a = new_id(1, &[]);
        assert_eq!(a.len(), 6);
        assert_ne!(new_id(1, std::slice::from_ref(&a)), a);
    }
}

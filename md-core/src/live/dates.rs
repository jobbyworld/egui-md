//! Dates dites par une personne, en français (et quelques mots anglais) : « demain », « vendredi », « lundi
//! prochain », « dans 3 jours », « fin mars », « 12/03 », « 15 avril 2027 »… et leur affichage (« Demain »,
//! « vendredi prochain », « 12 mars »). Les règles sont celles de `finder-dates` (finder-rs), sans chrono : une
//! date est un nombre de jours depuis le 1970-01-01 ([`super::tasks::days_from_civil`]).

use super::tasks::{civil_from_days, days_from_civil, format_date, parse_date, weekday};

pub const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
pub const WEEKDAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const WEEKDAYS_EN: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn month_len(y: i64, m: u32) -> u32 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    (next - days_from_civil(y, m, 1)) as u32
}

fn ymd(y: i64, m: u32, d: u32) -> Option<i64> {
    ((1..=12).contains(&m) && d >= 1 && d <= month_len(y, m)).then(|| days_from_civil(y, m, d))
}

fn month_number(word: &str) -> Option<u32> {
    let w = word.trim_end_matches('.');
    const SHORT: [&str; 12] = ["janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc"];
    const PLAIN: [&str; 12] = ["janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre"];
    MONTHS.iter().position(|m| *m == w).or_else(|| SHORT.iter().position(|m| *m == w)).or_else(|| PLAIN.iter().position(|m| *m == w)).map(|i| i as u32 + 1)
}

fn weekday_number(word: &str) -> Option<i64> {
    WEEKDAYS.iter().position(|d| *d == word).or_else(|| WEEKDAYS_EN.iter().position(|d| *d == word)).map(|i| i as i64)
}

/// Ajoute `k` mois au premier jour du mois de `days`.
fn month_start(days: i64, k: i64) -> i64 {
    let (y, m, _) = civil_from_days(days);
    let t = y * 12 + m as i64 - 1 + k;
    days_from_civil(t.div_euclid(12), (t.rem_euclid(12) + 1) as u32, 1)
}

fn add_months(days: i64, k: i64) -> i64 {
    let (_, _, d) = civil_from_days(days);
    let first = month_start(days, k);
    let (y, m, _) = civil_from_days(first);
    first + d.min(month_len(y, m)) as i64 - 1
}

/// La date que dit `text`, `today` étant le jour où elle est dite (jours depuis 1970). `None` : pas comprise.
pub fn parse_human_date(text: &str, today: i64) -> Option<i64> {
    let t = text.trim().to_lowercase().replace('’', "'");
    if t.is_empty() {
        return None;
    }
    numeric(&t, today).or_else(|| words(&t, today))
}

fn numeric(t: &str, today: i64) -> Option<i64> {
    if let Some(d) = parse_date(t) {
        return Some(d);
    }
    let (ty, _, _) = civil_from_days(today);
    for sep in ['/', '-', '.'] {
        let parts: Vec<&str> = t.split(sep).collect();
        if parts.len() < 2 || parts.len() > 3 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        let n: Vec<i64> = parts.iter().map(|p| p.parse().unwrap_or(-1)).collect();
        if parts.len() == 3 && parts[0].len() == 4 {
            return ymd(n[0], n[1] as u32, n[2] as u32);
        }
        let year = match parts.get(2) {
            None => ty,
            Some(y) if y.len() == 2 => 2000 + n[2],
            Some(y) if y.len() == 4 => n[2],
            _ => return None,
        };
        return ymd(year, n[1] as u32, n[0] as u32);
    }
    None
}

fn words(t: &str, today: i64) -> Option<i64> {
    let (ty, tm, _) = civil_from_days(today);
    match t {
        "aujourd'hui" | "ajd" | "today" => return Some(today),
        "demain" | "tomorrow" => return Some(today + 1),
        "après-demain" | "apres-demain" => return Some(today + 2),
        "hier" | "yesterday" => return Some(today - 1),
        "avant-hier" => return Some(today - 2),
        "fin du mois" | "fin de mois" | "fin de ce mois" | "end of month" => return Some(month_start(today, 1) - 1),
        "début du mois" | "debut du mois" | "début de mois" => return Some(month_start(today, 0)),
        "mois prochain" | "le mois prochain" | "next month" => return Some(month_start(today, 1)),
        "semaine prochaine" | "la semaine prochaine" | "next week" => return Some(today + 7 - weekday(today) as i64),
        "fin de semaine" | "fin de la semaine" => return Some(today + (4 - weekday(today) as i64).rem_euclid(7)),
        "ce week-end" | "ce weekend" | "week-end" | "weekend" => return Some(today + (5 - weekday(today) as i64).rem_euclid(7)),
        "fin de l'année" | "fin d'année" | "fin de l'an" | "end of year" => return Some(days_from_civil(ty, 12, 31)),
        "année prochaine" | "l'année prochaine" | "next year" => return Some(days_from_civil(ty + 1, 1, 1)),
        _ => {}
    }
    let ws: Vec<&str> = t.split_whitespace().collect();
    // « dans 3 jours », « dans 2 semaines », « in 3 days », « +3j », « il y a 2 jours »
    let counted = |n: &str, unit: &str, sign: i64| -> Option<i64> {
        let n: i64 = n.parse().ok()?;
        let unit = unit.trim_end_matches('s');
        Some(match unit {
            "j" | "jour" | "d" | "day" => today + sign * n,
            "sem" | "semaine" | "w" | "week" => today + sign * 7 * n,
            "moi" | "mois" | "m" | "month" => add_months(today, sign * n),
            "an" | "année" | "annee" | "a" | "y" | "year" => add_months(today, sign * 12 * n),
            _ => return None,
        })
    };
    match ws.as_slice() {
        ["dans" | "in", n, unit] => return counted(n, unit, 1),
        ["il", "y", "a", n, unit] => return counted(n, unit, -1),
        [one] if one.starts_with('+') || one.starts_with('-') => {
            let sign = if one.starts_with('+') { 1 } else { -1 };
            let body = &one[1..];
            let k = body.find(|c: char| !c.is_ascii_digit())?;
            return counted(&body[..k], &body[k..], sign);
        }
        _ => {}
    }
    // « fin mars », « début avril 2027 », « fin de mars »
    if let Some((&first, rest)) = ws.split_first()
        && matches!(first, "fin" | "début" | "debut")
    {
        let rest: Vec<String> = rest.iter().filter(|w| !matches!(**w, "de" | "du")).map(|w| w.trim_start_matches("d'").to_string()).collect();
        if let Some(m) = rest.first().and_then(|w| month_number(w)) {
            let y = rest.get(1).and_then(|y| y.parse().ok()).unwrap_or(ty);
            return if first == "fin" { ymd(y, m, month_len(y, m)) } else { ymd(y, m, 1) };
        }
    }
    // « 12 mars », « 1er avril 2027 » : sans année, la prochaine (aujourd'hui compris)
    if let [d, m, rest @ ..] = ws.as_slice()
        && let (Ok(d), Some(m)) = (d.trim_end_matches("er").parse::<u32>(), month_number(m))
    {
        return match rest {
            [] => {
                let this = ymd(ty, m, d)?;
                if this >= today { Some(this) } else { ymd(ty + 1, m, d) }
            }
            [y] => ymd(y.parse().ok()?, m, d),
            _ => None,
        };
    }
    // un mois seul : son premier jour à venir
    if let [m] = ws.as_slice()
        && let Some(m) = month_number(m)
    {
        let y = if m >= tm { ty } else { ty + 1 };
        return ymd(y, m, 1);
    }
    // un jour de la semaine : « vendredi » (le prochain, aujourd'hui compris), « lundi prochain », « lundi dernier »,
    // « next monday »
    let ws: Vec<&str> = ws.into_iter().filter(|w| !matches!(*w, "ce" | "le" | "this")).collect();
    let (day, which) = match ws.as_slice() {
        ["next", d] => (weekday_number(d)?, Some("prochain")),
        ["last", d] => (weekday_number(d)?, Some("dernier")),
        [d] => (weekday_number(d)?, None),
        [d, w] => (weekday_number(d)?, Some(*w)),
        _ => return None,
    };
    let current = weekday(today) as i64;
    let ahead = (day - current).rem_euclid(7);
    match which {
        None => Some(today + ahead),
        Some("prochain") => Some(today + if ahead == 0 { 7 } else { ahead }),
        Some("dernier" | "passé" | "precedent" | "précédent") => {
            let back = (current - day).rem_euclid(7);
            Some(today - if back == 0 { 7 } else { back })
        }
        _ => None,
    }
}

/// « 12 mars » l'année de `today`, « 12 mars 2025 » une autre année.
pub fn long_day(day: i64, today: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    let base = format!("{} {}", if d == 1 { "1er".to_string() } else { d.to_string() }, MONTHS[m as usize - 1]);
    if y == civil_from_days(today).0 { base } else { format!("{base} {y}") }
}

/// Un jour par son nom quand il est proche, sinon par sa date : « Aujourd'hui », « Demain », « Hier »,
/// « vendredi prochain », « lundi dernier », « 12 mars », « 12 mars 2025 ».
pub fn human_day(day: i64, today: i64) -> String {
    match day - today {
        0 => "Aujourd'hui".into(),
        1 => "Demain".into(),
        -1 => "Hier".into(),
        2 => "Après-demain".into(),
        -2 => "Avant-hier".into(),
        3..=6 => format!("{} prochain", WEEKDAYS[weekday(day) as usize]),
        -6..=-3 => format!("{} dernier", WEEKDAYS[weekday(day) as usize]),
        _ => long_day(day, today),
    }
}

/// Dates proposées pendant la saisie de `query` : celle qu'elle dit d'abord, puis les dates courantes dont le nom
/// commence par elle. (libellé, `AAAA-MM-JJ`), sans doublon.
pub fn date_suggestions(query: &str, today: i64) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<(String, String)> = vec![];
    let mut push = |label: String, day: i64| {
        let iso = format_date(day);
        if !out.iter().any(|(_, d)| *d == iso) {
            out.push((label, iso));
        }
    };
    if !q.is_empty()
        && let Some(d) = parse_human_date(&q, today)
    {
        push(human_day(d, today), d);
    }
    let fixed: Vec<(String, i64)> = vec![
        ("Aujourd'hui".into(), today),
        ("Demain".into(), today + 1),
        ("Après-demain".into(), today + 2),
        ("Fin de semaine".into(), today + (4 - weekday(today) as i64).rem_euclid(7)),
        ("Semaine prochaine".into(), today + 7 - weekday(today) as i64),
        ("Dans 2 semaines".into(), today + 14),
        ("Fin du mois".into(), month_start(today, 1) - 1),
        ("Mois prochain".into(), month_start(today, 1)),
    ];
    let plain = |s: &str| s.to_lowercase().replace(['é', 'è'], "e").replace('à', "a");
    let qp = plain(&q);
    for (label, d) in fixed {
        let words: Vec<String> = plain(&label).split(' ').map(str::to_string).collect();
        if qp.split_whitespace().all(|w| words.iter().any(|x| x.starts_with(w))) {
            push(label, d);
        }
    }
    for (i, name) in WEEKDAYS.iter().enumerate() {
        if !qp.is_empty() && name.starts_with(&qp) {
            let ahead = (i as i64 - weekday(today) as i64).rem_euclid(7);
            let d = today + if ahead == 0 { 7 } else { ahead };
            push(format!("{} {}", capitalize(name), long_day(d, today)), d);
        }
    }
    out
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i64, m: u32, day: u32) -> i64 {
        days_from_civil(y, m, day)
    }

    /// le mercredi 25 novembre 2026, comme les tests de finder-dates
    fn parse(t: &str) -> Option<i64> {
        parse_human_date(t, d(2026, 11, 25))
    }

    #[test]
    fn the_same_words_as_finder() {
        assert_eq!(parse("12/03/2026"), Some(d(2026, 3, 12)));
        assert_eq!(parse("12.03.26"), Some(d(2026, 3, 12)));
        assert_eq!(parse("12/03"), Some(d(2026, 3, 12)));
        assert_eq!(parse("2026-03-12"), Some(d(2026, 3, 12)));
        assert_eq!(parse("demain"), Some(d(2026, 11, 26)));
        assert_eq!(parse("Après-demain"), Some(d(2026, 11, 27)));
        assert_eq!(parse("hier"), Some(d(2026, 11, 24)));
        assert_eq!(parse("dans 3 jours"), Some(d(2026, 11, 28)));
        assert_eq!(parse("il y a 2 semaines"), Some(d(2026, 11, 11)));
        assert_eq!(parse("lundi prochain"), Some(d(2026, 11, 30)));
        assert_eq!(parse("lundi dernier"), Some(d(2026, 11, 23)));
        assert_eq!(parse("mercredi"), Some(d(2026, 11, 25)));
        assert_eq!(parse("mercredi prochain"), Some(d(2026, 12, 2)));
        assert_eq!(parse("vendredi"), Some(d(2026, 11, 27)));
        assert_eq!(parse("fin mars"), Some(d(2026, 3, 31)));
        assert_eq!(parse("fin février 2024"), Some(d(2024, 2, 29)));
        assert_eq!(parse("début avril"), Some(d(2026, 4, 1)));
        assert_eq!(parse("fin du mois"), Some(d(2026, 11, 30)));
        assert_eq!(parse("fin d'année"), Some(d(2026, 12, 31)));
        assert_eq!(parse(""), None);
        assert_eq!(parse("bonjour"), None);
        assert_eq!(parse("32/13/2026"), None);
    }

    #[test]
    fn more_ways_to_say_a_day() {
        assert_eq!(parse("12 mars"), Some(d(2027, 3, 12)), "sans année : la prochaine");
        assert_eq!(parse("1er décembre"), Some(d(2026, 12, 1)));
        assert_eq!(parse("15 avril 2028"), Some(d(2028, 4, 15)));
        assert_eq!(parse("dans 1 mois"), Some(d(2026, 12, 25)));
        assert_eq!(parse("+3j"), Some(d(2026, 11, 28)));
        assert_eq!(parse("+2w"), Some(d(2026, 12, 9)));
        assert_eq!(parse("semaine prochaine"), Some(d(2026, 11, 30)));
        assert_eq!(parse("mois prochain"), Some(d(2026, 12, 1)));
        assert_eq!(parse("tomorrow"), Some(d(2026, 11, 26)));
        assert_eq!(parse("next friday"), Some(d(2026, 11, 27)));
        assert_eq!(parse("in 2 weeks"), Some(d(2026, 12, 9)));
    }

    #[test]
    fn a_day_is_said_by_its_name_when_near() {
        let today = d(2026, 11, 25);
        assert_eq!(human_day(today + 1, today), "Demain");
        assert_eq!(human_day(d(2026, 11, 30), today), "lundi prochain");
        assert_eq!(human_day(d(2026, 12, 1), today), "mardi prochain");
        assert_eq!(human_day(d(2026, 12, 2), today), "2 décembre");
        assert_eq!(human_day(d(2027, 1, 1), today), "1er janvier 2027");
        assert_eq!(human_day(d(2027, 3, 12), today), "12 mars 2027");
    }

    #[test]
    fn suggestions_start_with_what_the_query_says() {
        let today = d(2026, 11, 25);
        let s = date_suggestions("ven", today);
        assert_eq!(s[0], ("Vendredi 27 novembre".to_string(), "2026-11-27".to_string()), "{s:?}");
        let s = date_suggestions("dans 3 jours", today);
        assert_eq!(s[0].1, "2026-11-28");
        let s = date_suggestions("dem", today);
        assert_eq!(s[0].0, "Demain");
        assert!(date_suggestions("", today).len() >= 6);
    }
}

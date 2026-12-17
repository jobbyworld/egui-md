//! Commandes d'édition Markdown, sans egui : déplacements par mot, Entrée qui continue une liste,
//! retour arrière qui retire un préfixe, indentation, cases, gras/italique.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use super::syntax::{Marker, Structure};
use super::tasks;
use super::{Change, Doc, EditKind, Sel};

/// Début du graphème (caractère perçu : lettre et ses accents combinants, émoji composé, drapeau…) qui
/// précède `p`.
pub fn prev_char(s: &str, p: usize) -> usize {
    GraphemeCursor::new(p, s.len(), true).prev_boundary(s, 0).ok().flatten().unwrap_or(0)
}

/// Fin du graphème qui commence à `p`.
pub fn next_char(s: &str, p: usize) -> usize {
    GraphemeCursor::new(p, s.len(), true).next_boundary(s, 0).ok().flatten().unwrap_or(s.len())
}

/// `p` ramené au début du graphème qui le contient (un clic ne coupe pas « é » décomposé ni un émoji).
pub fn grapheme_floor(s: &str, p: usize) -> usize {
    let mut c = GraphemeCursor::new(p, s.len(), true);
    if c.is_boundary(s, 0).unwrap_or(true) { p } else { c.prev_boundary(s, 0).ok().flatten().unwrap_or(0) }
}

/// Un graphème de mot : sa première lettre (les accents combinants suivent la lettre).
fn is_word(g: &str) -> bool {
    g.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
}

pub fn word_left(s: &str, p: usize) -> usize {
    let mut it = s[..p].grapheme_indices(true).rev().peekable();
    while let Some(&(_, g)) = it.peek() {
        if is_word(g) {
            break;
        }
        it.next();
    }
    let mut out = p;
    for (i, g) in it {
        if !is_word(g) {
            break;
        }
        out = i;
    }
    if out == p { prev_char(s, p) } else { out }
}

pub fn word_right(s: &str, p: usize) -> usize {
    let mut i = p;
    let mut seen = false;
    for g in s[p..].graphemes(true) {
        if is_word(g) {
            seen = true;
        } else if seen {
            break;
        }
        i += g.len();
    }
    i
}

/// Mot autour de `p` (double-clic).
pub fn word_at(s: &str, p: usize) -> Range<usize> {
    let p = grapheme_floor(s, p);
    let a = s[..p].grapheme_indices(true).rev().take_while(|&(_, g)| is_word(g)).last().map_or(p, |(i, _)| i);
    let b = p + s[p..].graphemes(true).take_while(|g| is_word(g)).map(str::len).sum::<usize>();
    if a == b { p..next_char(s, p) } else { a..b }
}


// ---------------------------------------------------------------------------------------------
// Commandes (le `Structure` doit correspondre au texte actuel du `Doc`)

/// ← / → d'un caractère : le caret saute les préfixes de gouttière (contenu ↔ fin de la ligne précédente).
pub fn step(text: &str, st: &Structure, p: usize, left: bool) -> usize {
    let q = if left { prev_char(text, p) } else { next_char(text, p) };
    let l = st.line(q);
    if l.has_gutter() && q >= l.start && q < l.content() {
        if left && l.start > 0 && p <= l.content() { l.start - 1 } else { l.content() }
    } else {
        q
    }
}

/// Retour arrière. En début de contenu d'une ligne à préfixe : retire le marqueur de liste (ou un niveau de citation).
pub fn backspace(d: &mut Doc, st: &Structure, word: bool, now: f64) -> bool {
    if !d.sel.is_empty() {
        d.insert("", EditKind::Other, now);
        return true;
    }
    let h = d.sel.head;
    let l = st.line(h);
    if l.has_gutter() && h == l.content() {
        let from = match &l.cls.list {
            Some(li) => l.start + li.start,
            None => l.start + l.cls.quote_end - quote_last_len(&d.text[l.start..l.content()]),
        };
        d.edit(from..h, "", EditKind::Other, now);
        return true;
    }
    if h == 0 {
        return false;
    }
    let a = if word { word_left(&d.text, h) } else { prev_char(&d.text, h) };
    d.edit(a..h, "", if word { EditKind::Other } else { EditKind::Delete }, now);
    true
}

/// Suppr.
pub fn delete_forward(d: &mut Doc, word: bool, now: f64) -> bool {
    if !d.sel.is_empty() {
        d.insert("", EditKind::Other, now);
        return true;
    }
    let h = d.sel.head;
    let e = if word { word_right(&d.text, h) } else { next_char(&d.text, h) };
    if e == h {
        return false;
    }
    d.apply(vec![Change::new(h..e, "")], Some(Sel::caret(h)), if word { EditKind::Other } else { EditKind::Delete }, now);
    true
}

/// Entrée : continue la liste / la citation (numéro suivant, case vide) ; sur un item vide, en sort.
/// `plain` (Maj+Entrée) : simple saut de ligne.
pub fn enter(d: &mut Doc, st: &Structure, plain: bool, now: f64) {
    let h = d.sel.min();
    let l = st.line(h);
    if plain || l.is_code() {
        // une ligne de code garde son préfixe de citation (bloc dans une admonition) et son indentation
        let ind: String = if l.is_code() {
            let q = &d.text[l.start..l.content()];
            let lead: String = d.text[l.content()..l.end].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            format!("{q}{lead}")
        } else {
            String::new()
        };
        d.insert(&format!("\n{ind}"), EditKind::Other, now);
        return;
    }
    if l.has_gutter() && d.text[l.content()..l.end].trim().is_empty() && h >= l.content() {
        d.edit(l.start..l.end, "", EditKind::Other, now);
        return;
    }
    let line = &d.text[l.start..l.end];
    let mut prefix = line[..l.cls.quote_end].to_string();
    if let Some(li) = &l.cls.list {
        let lead: String = line[l.cls.quote_end..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        prefix.push_str(&lead);
        match li.marker {
            Marker::Bullet(c) => prefix.push_str(&format!("{c} ")),
            Marker::Ordered(n, dl) => prefix.push_str(&format!("{}{dl} ", l.num.unwrap_or(n) + 1)),
        }
        if li.task.is_some() {
            prefix.push_str("[ ] ");
        }
    }
    if h < l.content() {
        d.sel = Sel::caret(l.content());
    }
    d.insert(&format!("\n{prefix}"), EditKind::Other, now);
}

/// Tab / Maj+Tab sur les items de liste sélectionnés : un niveau de plus (colonne du contenu de l'item
/// parent, règle CommonMark) ou de moins. Hors liste, Tab insère une tabulation.
pub fn indent(d: &mut Doc, st: &Structure, out: bool, now: f64) -> bool {
    let (first, last) = (st.line_of(d.sel.min()), st.line_of(d.sel.max()));
    let items: Vec<usize> = (first..=last).filter(|&i| st.lines[i].cls.list.is_some()).collect();
    let Some(&i0) = items.first() else {
        if !out && d.sel.is_empty() {
            d.insert("\t", EditKind::Other, now);
            return true;
        }
        return false;
    };
    let l0 = &st.lines[i0];
    let ind0 = l0.cls.list.as_ref().unwrap().indent;
    let before = &st.lines[..i0];
    let lead = |l: &super::syntax::LineInfo, text: &str| {
        let at = l.start + l.cls.quote_end;
        (at, text[at..l.end].chars().take_while(|c| *c == ' ' || *c == '\t').map(char::len_utf8).sum::<usize>())
    };
    let mut changes = vec![];
    if out {
        let target = before.iter().rev().filter_map(|p| p.cls.list.as_ref()).find(|pl| pl.indent < ind0).map_or(0, |pl| pl.indent);
        let delta = ind0 - target.min(ind0);
        if delta == 0 {
            return false;
        }
        for &i in &items {
            let (at, n) = lead(&st.lines[i], &d.text);
            if n > 0 {
                changes.push(Change::new(at..at + delta.min(n), ""));
            }
        }
    } else {
        let Some(p) = before.iter().rev().find(|p| p.cls.list.as_ref().is_some_and(|pl| pl.indent <= ind0)) else {
            return false;
        };
        let pl = p.cls.list.as_ref().unwrap();
        // colonne du contenu du parent (sans la case de tâche)
        let target = p.cls.content - p.cls.quote_end - pl.task.map_or(0, |_| 4) - (pl.start - p.cls.quote_end) + pl.indent;
        if target <= ind0 {
            return false;
        }
        let add = " ".repeat(target - ind0);
        for &i in &items {
            let (at, _) = lead(&st.lines[i], &d.text);
            changes.push(Change::new(at..at, add.clone()));
        }
    }
    d.apply(changes, None, EditKind::Other, now);
    true
}

/// Coche / décoche la case dont le `[` est à l'octet `at` (faite ou annulée → à faire, sinon → faite) ;
/// la sélection ne bouge pas. Avec `today`, suivi à la Obsidian Tasks (voir [`set_task_status`]).
pub fn toggle_task(d: &mut Doc, at: usize, today: Option<&str>, now: f64) {
    let Some(&c) = d.text.as_bytes().get(at + 1) else { return };
    set_task_status(d, at, tasks::next_on_click(c as char), today, now);
}

/// Met la case dont le `[` est à l'octet `at` dans l'état `status`. Avec `today` (`AAAA-MM-JJ`) : la tâche
/// faite reçoit `✅ today`, annulée `❌ today` (et les perd en quittant cet état) ; une tâche récurrente
/// (`🔁 every week`…) qui devient faite laisse au-dessus d'elle sa prochaine occurrence.
pub fn set_task_status(d: &mut Doc, at: usize, status: char, today: Option<&str>, now: f64) {
    use tasks::{Field, StatusKind, status_kind};
    if d.text.as_bytes().get(at) != Some(&b'[') || !d.text.is_char_boundary(at + 1) || !status.is_ascii() {
        return;
    }
    let Some(old) = d.text[at + 1..].chars().next() else { return };
    if old == status {
        return;
    }
    let (ls, le) = (d.line_start(at), d.line_end(at));
    let mut changes = vec![];
    if let Some(today) = today {
        let (ok, nk) = (status_kind(old), status_kind(status));
        if nk == StatusKind::Done && ok != StatusKind::Done
            && let Some(next) = tasks::next_occurrence(&d.text[ls..le], at - ls, today)
        {
            changes.push(Change::new(ls..ls, format!("{next}\n")));
        }
        changes.push(Change::new(at + 1..at + 1 + old.len_utf8(), status.to_string()));
        let body = at + 3;
        let line = &d.text[body..le];
        // retire les dates de fin / d'annulation qui ne valent plus (avec l'espace qui les précède)
        for m in tasks::parse_meta(line) {
            let keep = (m.field == Field::Done && nk == StatusKind::Done && ok == StatusKind::Done)
                || (m.field == Field::Cancelled && nk == StatusKind::Cancelled && ok == StatusKind::Cancelled);
            if matches!(m.field, Field::Done | Field::Cancelled) && !keep {
                let a = body + m.range.start;
                let a = if d.text[..a].ends_with(' ') && a > body { a - 1 } else { a };
                changes.push(Change::new(a..body + m.range.end, ""));
            }
        }
        let stamp = match nk {
            StatusKind::Done if ok != StatusKind::Done => Some(Field::Done),
            StatusKind::Cancelled if ok != StatusKind::Cancelled => Some(Field::Cancelled),
            _ => None,
        };
        if let Some(f) = stamp {
            // avant une ancre de bloc finale ` ^id`, sinon en fin de ligne
            let t = d.text[body..le].trim_end();
            let mut end = body + t.len();
            if let Some(k) = t.rfind(" ^")
                && !t[k + 2..].is_empty()
                && t[k + 2..].chars().all(|c| c.is_alphanumeric() || c == '-')
            {
                end = body + k;
            }
            let sp = if d.text[..end].ends_with(' ') || end == body { "" } else { " " };
            changes.push(Change::new(end..end, format!("{sp}{} {today}", tasks::field_emoji(f))));
        }
    } else {
        changes.push(Change::new(at + 1..at + 1 + old.len_utf8(), status.to_string()));
    }
    changes.sort_by_key(|c| (c.range.start, c.range.end));
    d.apply(changes, None, EditKind::Other, now);
}

/// Entoure la sélection de `m` (ou retire `m` s'il l'entoure déjà) ; la sélection reste sur le même texte.
pub fn toggle_wrap(d: &mut Doc, m: &str, now: f64) {
    let (a, b) = (d.sel.min(), d.sel.max());
    let n = m.len();
    if a >= n && d.text[..a].ends_with(m) && d.text[b..].starts_with(m) {
        d.apply(vec![Change::new(a - n..a, ""), Change::new(b..b + n, "")], Some(Sel::new(a - n, b - n)), EditKind::Other, now);
    } else {
        d.apply(vec![Change::new(a..a, m), Change::new(b..b, m)], Some(Sel::new(a + n, b + n)), EditKind::Other, now);
    }
}

/// Alt+↑ / Alt+↓ : déplace les lignes couvertes par la sélection d'une ligne vers le haut ou le bas
/// (la sélection les suit). Une sélection qui s'arrête au début d'une ligne n'emporte pas cette ligne.
pub fn move_lines(d: &mut Doc, up: bool, now: f64) -> bool {
    let (s, mut e) = (d.sel.min(), d.sel.max());
    if e > s && d.line_start(e) == e {
        e -= 1;
    }
    let (a, b) = (d.line_start(s), d.line_end(e));
    let block = d.text[a..b].to_string();
    let shift: isize;
    let change = if up {
        if a == 0 {
            return false;
        }
        let pa = d.line_start(a - 1);
        let prev = &d.text[pa..a - 1];
        shift = -(prev.len() as isize + 1);
        Change::new(pa..b, format!("{block}\n{prev}"))
    } else {
        if b >= d.text.len() {
            return false;
        }
        let nb = d.line_end(b + 1);
        let next = &d.text[b + 1..nb];
        shift = next.len() as isize + 1;
        Change::new(a..nb, format!("{next}\n{block}"))
    };
    let m = |p: usize| (p as isize + shift) as usize;
    let sel = Sel::new(m(d.sel.anchor), m(d.sel.head));
    d.apply(vec![change], Some(sel), EditKind::Other, now);
    true
}

/// Longueur du dernier `> ` d'un préfixe de citation.
fn quote_last_len(prefix: &str) -> usize {
    let t = prefix.trim_end_matches(' ');
    let spaces = prefix.len() - t.len();
    if t.ends_with('>') { 1 + spaces.min(1) } else { prefix.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, caret: usize, f: impl FnOnce(&mut Doc, &Structure)) -> String {
        let mut d = Doc::new(text);
        d.sel = Sel::caret(caret);
        let st = Structure::new(&d.text);
        f(&mut d, &st);
        d.text
    }

    #[test]
    fn words() {
        let s = "été, deux mots";
        assert_eq!(word_right(s, 0), "été".len());
        assert_eq!(word_left(s, s.len()), s.len() - 4);
        assert_eq!(word_at(s, 2), 0.."été".len());
    }

    #[test]
    fn graphemes_move_and_delete_as_one_character() {
        // « é » décomposé (e + accent combinant), émoji famille (ZWJ), drapeau (deux indicateurs régionaux)
        let e = "e\u{301}";
        let family = "👨\u{200d}👩\u{200d}👧";
        let flag = "🇫🇷";
        let s = format!("a{e}{family}{flag}b");
        let (pe, pf, pg) = (1, 1 + e.len(), 1 + e.len() + family.len());
        assert_eq!(next_char(&s, 1), pf);
        assert_eq!(next_char(&s, pf), pg);
        assert_eq!(next_char(&s, pg), pg + flag.len());
        assert_eq!(prev_char(&s, pg + flag.len()), pg);
        assert_eq!(prev_char(&s, pg), pf);
        assert_eq!(prev_char(&s, pf), pe);
        // une position au milieu d'un graphème revient à son début
        assert_eq!(grapheme_floor(&s, pe + 1), pe);
        assert_eq!(grapheme_floor(&s, pf + 4), pf);
        assert_eq!(grapheme_floor(&s, pf), pf);
        // retour arrière et suppr. retirent le graphème entier
        assert_eq!(run(&s, pg, |d, st| { backspace(d, st, false, 0.0); }), format!("a{e}{flag}b"));
        assert_eq!(run(&s, pe, |d, _| { delete_forward(d, false, 0.0); }), format!("a{family}{flag}b"));
        // un mot garde ses accents combinants
        let w = format!("caf{e} noir");
        assert_eq!(word_right(&w, 0), 3 + e.len());
        assert_eq!(word_at(&w, 2), 0..3 + e.len());
        assert_eq!(word_left(&w, 3 + e.len()), 0);
    }

    #[test]
    fn enter_in_lists() {
        assert_eq!(run("- a", 3, |d, st| enter(d, st, false, 0.0)), "- a\n- ");
        assert_eq!(run("1. a\n1. b", 9, |d, st| enter(d, st, false, 0.0)), "1. a\n1. b\n3. ");
        assert_eq!(run("- [x] a", 7, |d, st| enter(d, st, false, 0.0)), "- [x] a\n- [ ] ");
        assert_eq!(run("> q", 3, |d, st| enter(d, st, false, 0.0)), "> q\n> ");
        assert_eq!(run("- a\n- ", 6, |d, st| enter(d, st, false, 0.0)), "- a\n");
        assert_eq!(run("```\n  x\n```", 7, |d, st| enter(d, st, false, 0.0)), "```\n  x\n  \n```");
        assert_eq!(run("> ```\n>   x\n> ```", 11, |d, st| enter(d, st, false, 0.0)), "> ```\n>   x\n>   \n> ```");
    }

    #[test]
    fn backspace_removes_prefixes() {
        assert_eq!(run("- [ ] a", 6, |d, st| { backspace(d, st, false, 0.0); }), "a");
        assert_eq!(run("  - a", 4, |d, st| { backspace(d, st, false, 0.0); }), "a");
        assert_eq!(run("> > a", 4, |d, st| { backspace(d, st, false, 0.0); }), "> a");
        assert_eq!(run("a\nb", 2, |d, st| { backspace(d, st, false, 0.0); }), "ab");
    }

    #[test]
    fn indent_follows_the_parent_content_column() {
        assert_eq!(run("1. a\n1. b", 9, |d, st| { indent(d, st, false, 0.0); }), "1. a\n   1. b");
        assert_eq!(run("- a\n- b", 7, |d, st| { indent(d, st, false, 0.0); }), "- a\n  - b");
        assert_eq!(run("- a\n  - b", 9, |d, st| { indent(d, st, true, 0.0); }), "- a\n- b");
        // plusieurs items sélectionnés
        let mut d = Doc::new("- a\n- b\n- c");
        d.sel = Sel::new(5, 11);
        let st = Structure::new(&d.text);
        indent(&mut d, &st, false, 0.0);
        assert_eq!(d.text, "- a\n  - b\n  - c");
        d.undo();
        assert_eq!(d.text, "- a\n- b\n- c");
    }

    #[test]
    fn move_lines_up_and_down() {
        let mut d = Doc::new("a\nb\nc\nd");
        d.sel = Sel::new(2, 5); // « b » et « c » (la sélection finit dans « c »)
        assert!(move_lines(&mut d, true, 0.0));
        assert_eq!(d.text, "b\nc\na\nd");
        assert_eq!(d.selected(), "b\nc");
        assert!(!move_lines(&mut d, true, 0.0));
        assert!(move_lines(&mut d, false, 0.0));
        assert!(move_lines(&mut d, false, 0.0));
        assert_eq!(d.text, "a\nd\nb\nc");
        assert!(!move_lines(&mut d, false, 0.0));
        d.undo();
        assert_eq!(d.text, "a\nb\nc\nd");
        // une sélection qui s'arrête au début d'une ligne ne l'emporte pas
        let mut d = Doc::new("a\nb\nc");
        d.sel = Sel::new(0, 2);
        move_lines(&mut d, false, 0.0);
        assert_eq!(d.text, "b\na\nc");
    }

    #[test]
    fn caret_steps_over_gutter_prefixes() {
        let t = "x\n- [ ] a";
        let st = Structure::new(t);
        assert_eq!(step(t, &st, 1, false), 8);
        assert_eq!(step(t, &st, 8, true), 1);
    }

    #[test]
    fn wrap_toggle_and_task() {
        let mut d = Doc::new("un mot");
        d.sel = Sel::new(3, 6);
        toggle_wrap(&mut d, "**", 0.0);
        assert_eq!((d.text.as_str(), d.selected()), ("un **mot**", "mot"));
        toggle_wrap(&mut d, "**", 1.0);
        assert_eq!((d.text.as_str(), d.selected()), ("un mot", "mot"));
        let mut d = Doc::new("- [ ] a");
        toggle_task(&mut d, 2, None, 0.0);
        assert_eq!(d.text, "- [x] a");
    }

    #[test]
    fn task_states_done_dates_and_recurrence() {
        let t = Some("2026-12-14");
        let mut d = Doc::new("- [/] a 📅 2026-12-20 ^b1\n");
        toggle_task(&mut d, 2, t, 0.0);
        assert_eq!(d.text, "- [x] a 📅 2026-12-20 ✅ 2026-12-14 ^b1\n");
        set_task_status(&mut d, 2, '-', t, 1.0);
        assert_eq!(d.text, "- [-] a 📅 2026-12-20 ❌ 2026-12-14 ^b1\n");
        toggle_task(&mut d, 2, t, 2.0);
        assert_eq!(d.text, "- [ ] a 📅 2026-12-20 ^b1\n");
        set_task_status(&mut d, 2, '?', None, 3.0);
        assert_eq!(d.text, "- [?] a 📅 2026-12-20 ^b1\n");
        // récurrence : la prochaine occurrence au-dessus
        let mut d = Doc::new("x\n  - [ ] b 🔁 every day 📅 2026-12-14");
        toggle_task(&mut d, 6, t, 0.0);
        assert_eq!(d.text, "x\n  - [ ] b 🔁 every day 📅 2026-12-15\n  - [x] b 🔁 every day 📅 2026-12-14 ✅ 2026-12-14");
        d.undo();
        assert_eq!(d.text, "x\n  - [ ] b 🔁 every day 📅 2026-12-14");
    }
}

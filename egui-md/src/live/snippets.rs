//! Menu `/` (extraits à insérer) et complétion des émojis `:nom` : requête avant le caret, choix.
//! Positions en caractères.


pub fn byte_of(s: &str, ch: usize) -> usize {
    s.char_indices().nth(ch).map_or(s.len(), |(b, _)| b)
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
    ("Callout : Note", "callout admonition note", "> [!note] $0\n> ", true),
    ("Callout : Résumé", "callout admonition abstract summary tldr resume", "> [!abstract] $0\n> ", true),
    ("Callout : Info", "callout admonition info", "> [!info] $0\n> ", true),
    ("Callout : À faire", "callout admonition todo afaire tache", "> [!todo] $0\n> ", true),
    ("Callout : Astuce", "callout admonition tip astuce hint", "> [!tip] $0\n> ", true),
    ("Callout : Succès", "callout admonition success succes check done", "> [!success] $0\n> ", true),
    ("Callout : Question", "callout admonition question help faq", "> [!question] $0\n> ", true),
    ("Callout : Attention", "callout admonition warning caution", "> [!warning] $0\n> ", true),
    ("Callout : Échec", "callout admonition failure echec fail missing", "> [!failure] $0\n> ", true),
    ("Callout : Danger", "callout admonition danger error erreur", "> [!danger] $0\n> ", true),
    ("Callout : Bug", "callout admonition bug", "> [!bug] $0\n> ", true),
    ("Callout : Exemple", "callout admonition example", "> [!example] $0\n> ", true),
    ("Callout : Citation", "callout admonition quote cite", "> [!quote] $0\n> ", true),
    ("Image", "image img", "![]($0)", false),
    (
        "Inclusion de note",
        "inclusion include embed",
        "![[$0]]",
        true,
    ),
    ("Wikilink", "wikilink lien note", "[[$0]]", false),
    ("Lien", "lien link url", "[$0](https://)", false),
    ("Table des matières", "toc sommaire table matieres", "[TOC]\n", true),
    ("Sommaire du chapitre", "toc sommaire chapitre section local", "[TOC local niveaux=2]\n", true),
    ("Tâches à faire", "todo taches afaire liste bloc", "[todo]$0\n", true),
    ("Tâches terminées", "done taches terminees faites liste bloc", "[done]$0\n", true),
    ("Mentions", "mention mentions personnes liste bloc", "[mention]$0\n", true),
    ("Émoji", "emoji emoticone smiley", ":$0", false),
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

/// Entrée « Tâche… » du menu `/` (avec `set_task_editor`) : `\u{3}` marque l'insertion qui ouvre la fenêtre de l'hôte.
pub const TASK_ITEM: &str = "\u{3}- [ ] $0";

/// Champs proposés par `/` dans une ligne de tâche : (libellé, mots-clés, texte inséré ; `{id}` : un identifiant libre,
/// `{today}` : la date du jour).
const TASK_FIELDS: &[(&str, &str, &str)] = &[
    ("📅 Échéance", "echeance due date pour", "📅 "),
    ("⏳ Prévue le", "prevue planifiee scheduled date", "⏳ "),
    ("🛫 Début", "debut start commence date", "🛫 "),
    ("🔁 Récurrence", "recurrence repeter repeat every chaque tous", "🔁 "),
    ("🔺 Priorité la plus haute", "priorite urgente highest", "🔺 "),
    ("⏫ Priorité haute", "priorite haute high", "⏫ "),
    ("🔼 Priorité moyenne", "priorite moyenne medium", "🔼 "),
    ("🔽 Priorité basse", "priorite basse low", "🔽 "),
    ("⏬ Priorité la plus basse", "priorite lowest", "⏬ "),
    ("🆔 Identifiant", "identifiant id", "🆔 {id} "),
    ("⛔ Dépend de", "depend dependance bloquee after apres", "⛔ "),
    ("➕ Créée le", "creee created", "➕ {today} "),
];

fn plain(s: &str) -> String {
    s.to_lowercase().replace(['é', 'è', 'ê'], "e").replace('à', "a")
}

/// Une entrée de complétion : (libellé, insertion, détail).
pub type Choice = (String, String, String);

/// Complétion dans une ligne de tâche, `before` étant le texte de la ligne avant le caret (après la case) :
/// - `/mot` : les champs (📅 échéance, 🔁 récurrence, priorités…) ;
/// - après `📅` / `⏳` / `🛫` / `➕` : des dates (« demain », « vendredi », ce que dit la saisie), écrites `AAAA-MM-JJ` ;
/// - après `🔁` : des règles (« chaque semaine »…), écrites en anglais pour Obsidian ;
/// - après `⛔` : les identifiants des tâches ouvertes.
///
/// Rend l'octet (dans `before`) où commence la requête et les entrées (libellé, insertion, détail).
pub fn task_completion(before: &str, today: Option<i64>, ids: &[(String, String)], taken: &[String]) -> Option<(usize, Vec<Choice>)> {
    use md_core::live::dates::date_suggestions;
    use md_core::live::taskdraft::{new_id, recurrence_suggestions};
    use md_core::live::tasks::{Field, emoji_field, format_date};
    // `/mot` en début de mot
    if let Some(k) = before.rfind('/') {
        let q = &before[k + 1..];
        let starts_word = k == 0 || before[..k].ends_with(' ');
        if starts_word && q.chars().count() <= 12 && q.chars().all(|c| c.is_alphanumeric()) {
            let qp = plain(q);
            let seed = before.len() as u64 * 7919 + taken.len() as u64;
            let items = TASK_FIELDS
                .iter()
                .filter(|(label, kw, _)| qp.is_empty() || kw.split(' ').any(|w| w.starts_with(&qp)) || plain(label).contains(&qp))
                .filter(|(_, _, ins)| !ins.contains("{today}") || today.is_some())
                .map(|(label, _, ins)| {
                    let ins = ins.replace("{id}", &new_id(seed, taken)).replace("{today}", &today.map(format_date).unwrap_or_default());
                    (label.to_string(), ins, String::new())
                })
                .collect();
            return Some((k, items));
        }
    }
    // la dernière métadonnée avant le caret et ce qui la suit
    let (at, field) = before.char_indices().rev().find_map(|(i, c)| emoji_field(c).map(|f| (i + c.len_utf8(), f)))?;
    let mut start = at;
    if before[start..].starts_with('\u{FE0F}') {
        start += 3;
    }
    if !before[start..].starts_with(' ') {
        return None;
    }
    start += 1;
    let q = &before[start..];
    if q.chars().count() > 30 || q.starts_with(' ') {
        return None;
    }
    let done = |valid: bool| q.ends_with(' ') && valid;
    match field {
        f if f.is_date() => {
            let today = today?;
            let t = q.trim();
            if md_core::live::tasks::parse_date(t).is_some() && (q.ends_with(' ') || t.len() == 10) {
                return None;
            }
            if done(md_core::live::dates::parse_human_date(t, today).is_some()) {
                return None;
            }
            let items = date_suggestions(t, today).into_iter().map(|(label, iso)| (label, format!("{iso} "), iso)).collect();
            Some((start, items))
        }
        Field::Recurrence => {
            if done(md_core::live::taskdraft::Repeat::parse(q.trim()).is_some()) {
                return None;
            }
            let items = recurrence_suggestions(q).into_iter().map(|(label, rule)| (label, format!("{rule} "), rule)).collect();
            Some((start, items))
        }
        Field::DependsOn => {
            let k = q.rfind(',').map_or(0, |k| k + 1);
            let part = &q[k..];
            if part.contains(' ') {
                return None;
            }
            let pl = plain(part);
            let items = ids
                .iter()
                .filter(|(id, text)| pl.is_empty() || id.starts_with(&pl) || plain(text).contains(&pl))
                .map(|(id, text)| (text.clone(), id.clone(), id.clone()))
                .collect();
            Some((start + k, items))
        }
        _ => None,
    }
}

#[cfg(test)]
mod task_tests {
    use super::*;

    #[test]
    fn a_task_line_offers_its_fields_then_their_values() {
        let today = md_core::live::tasks::days_from_civil(2026, 11, 25);
        let (k, items) = task_completion("Appeler /éch", Some(today), &[], &[]).unwrap();
        assert_eq!(k, "Appeler ".len());
        assert_eq!(items[0].1, "📅 ");
        let (k, items) = task_completion("Appeler 📅 dem", Some(today), &[], &[]).unwrap();
        assert_eq!(k, "Appeler 📅 ".len());
        assert_eq!((items[0].0.as_str(), items[0].1.as_str()), ("Demain", "2026-11-26 "));
        assert!(task_completion("Appeler 📅 2026-11-26 ", Some(today), &[], &[]).is_none(), "date écrite : plus de menu");
        let (_, items) = task_completion("Arroser 🔁 chaque se", Some(today), &[], &[]).unwrap();
        assert_eq!(items[0].1, "every week ");
        assert!(task_completion("Arroser 🔁 every week ", Some(today), &[], &[]).is_none());
        let ids = vec![("ab12cd".to_string(), "Relire".to_string())];
        let (k, items) = task_completion("Publier ⛔ x1,re", Some(today), &ids, &[]).unwrap();
        assert_eq!(k, "Publier ⛔ x1,".len());
        assert_eq!(items[0].1, "ab12cd");
        assert!(task_completion("texte simple", Some(today), &[], &[]).is_none());
        assert!(task_completion("http://exemple", Some(today), &[], &[]).is_none(), "un / dans un mot n'ouvre rien");
    }
}

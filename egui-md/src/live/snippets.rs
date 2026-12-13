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

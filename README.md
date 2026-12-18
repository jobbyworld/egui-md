# egui-md

Éditeur Markdown **WYSIWYG** pour [egui](https://github.com/emilk/egui), qui fonctionne comme Typora ou le mode
« Live Preview » d'Obsidian : un seul flux de texte (la sélection traverse librement titres, paragraphes et listes),
la syntaxe s'efface du rendu sauf là où se trouve le caret, et des widgets remplacent les images, tables, schémas
et inclusions tant que le caret n'y est pas.

- `md-core` : le modèle, sans egui (`md_core::live`) — texte Markdown, sélection, transactions, annulation par
  changements inverses, structure du document, commandes d'édition. Le fichier enregistré est **exactement** le
  texte édité (aucun reformatage, diffs git propres).
- `egui-md` : le widget `MarkdownEditor`.
- `egui-md-pdf` : l'export PDF — le rendu de l'éditeur hors écran, en pages, avec couverture, table des matières,
  signets et liens (`egui_md_pdf::build`, ou `cargo run -p egui-md-pdf --example md2pdf -- note.md --sommaire`).
- `egui-md-app` : un éditeur Markdown complet sur ces crates — fichiers et récents, barre de mise en forme flottante
  (type de bloc, gras, italique, code, lien, image, citation, listes, alertes…), export PDF (`cargo run -p egui-md-app [note.md]`) ; sous Linux, `egui-md-app/install-linux.sh` l'installe dans `~/.local`
  (menu, icône, « Ouvrir avec » pour les `.md`, épinglage à la barre des tâches ; `--uninstall` pour le retirer).

## Utilisation

```rust
let mut editor = egui_md::MarkdownEditor::new("# Titre\n\nTexte\n");
editor.set_document_path("/docs/cours/index.md"); // chemins relatifs des images et inclusions
// dans la boucle egui (l'hôte appelle egui_extras::install_image_loaders pour les images) :
let out = editor.show(ui);                         // ou show_flow(ui) dans la zone de défilement de l'hôte
if out.changed { std::fs::write(path, editor.to_markdown())?; }
if let Some(url) = out.link_clicked { /* Cmd/Ctrl+clic sur un lien */ }
if let Some(note) = out.wikilink_clicked { /* Cmd/Ctrl+clic sur [[note#section]] */ }
```

Exemple complet : `cargo run -p egui-md --example demo [fichier.md]` (panneau de droite : source en direct).

## Ce que l'on voit et ce que l'on fait

| | |
|---|---|
| Texte | gras, italique, barré, `code`, `==surligné==`, liens, liens wiki `[[cible#section\|alias]]` : syntaxe visible seulement sous le caret |
| Titres | numéros de section dans la marge (`set_heading_numbers`), sections repliables (`set_fold_sections`, chevron à droite du titre ou dans la marge de gauche selon la feuille de style), sommaire flottant (`set_floating_toc`, jusqu'au niveau 3), taille du texte (`set_text_size`, 15 par défaut ; titres et code en sont des multiples) ; table des matières `[TOC]` dans le texte, avec ses options `niveaux=N` (N niveaux) et `local` (les sous-titres de la section du bloc, pour un sommaire de chapitre) : `[TOC local niveaux=2]` |
| Listes | puces, numéros recalculés (règle CommonMark, la source n'est pas réécrite), cases à cocher cliquables ; Entrée continue la liste, Tab / Maj+Tab indentent |
| Code | coloration (syntect ; Gherkin, anglais et français, et PowerShell intégrés), cadre, langage et bouton Copier, fences visibles seulement dans le bloc |
| Callouts | `> [!type]± titre` teintés, titre par défaut ; `-` repliée et `+` ouverte par défaut, un chevron à droite du titre les (dé)plie ; blocs de code dedans (`> ```lang`), colorés et encadrés ; deux rendus (feuille de style) : barre de couleur ou carte arrondie avec icône |
| Tables | grille ; clic dans une cellule pour l'éditer, Tab / Entrée, clic droit : lignes, colonnes, alignement |
| Images, Mermaid | `![alt\|400](src)` seule sur sa ligne, ```` ```mermaid ```` (rendu en arrière-plan) ; caret dedans : source + aperçu dessous ; `click A href "#Titre"` / `click A "[[Note#Titre]]"` : un clic sur le nœud rend `link_clicked` / `wikilink_clicked` ; de même les `<a href>` d’une image SVG du disque |
| Inclusions | `![[note#section]]` (titres décalés et numérotés à la suite), images, formats de l'hôte (`EmbedHost`) |
| Frontmatter | panneau « Propriétés » typé (`PropertyHost`) ; caret dedans : source YAML |
| HTML | les balises courantes des notes, dessinées sans moteur web : `<b>`, `<i>`, `<u>`, `<s>`, `<mark>`, `<code>`, `<kbd>`, `<sub>`, `<sup>`, `<a href>`, `<span style="color:…">` / `<font color>`, `<br>` (aussi dans un tableau), commentaires `<!-- -->` cachés ; en bloc : `<img src width height>` seule sur sa ligne, `<hr>`, `<div align="center">` / `<center>` / `<p align="center">` (texte et images centrés), `<details><summary>` (admonition repliable, `open` : ouverte) ; les lignes de balises seules sont cachées hors du caret, une balise inconnue reste du texte ; aucun script n'est exécuté, une `<img>` distante se charge comme une image Markdown |
| Saisie | menu `/`, émojis `:nom`, complétion `[[` (`WikiHost::suggest`), Cmd+B / Cmd+I, Alt+↑ / Alt+↓ déplacent les lignes, IME |
| Souris et caret | double clic : le mot, triple clic : la ligne ; un glisser qui suit étend la sélection par mots ou par lignes ; flèches, Retour arrière et Suppr. avancent d'un graphème (lettre et ses accents combinants, émoji composé, drapeau), un clic ne coupe jamais un graphème |
| Recherche | Cmd+F, Entrée / Cmd+G, remplacer, tout remplacer (une étape d'annulation) |
| Export | `show_static(ui) -> StaticLayout` : tout le document sans état d'édition (titres et liens positionnés) pour le PDF |

## Feuille de style et polices

`set_style_sheet(StyleSheet)` règle le rendu ; deux feuilles toutes faites, et chaque réglage est un champ public
qu'on peut changer seul :

| | `StyleSheet::default()` (d'après Rustidian) | `StyleSheet::egui_md()` (l'ancien rendu) |
|---|---|---|
| Titres | ×1,8 / 1,6 / 1,42 / 1,27 (Obsidian), H1 gras, les autres demi-gras | ×1,8 / 1,43 / 1,15 / 1,05, H1–H2 gras |
| Gras | demi-gras | gras |
| Citations (`quote`) | barre d'accent de 2 px | barre grise de 3 px |
| Admonitions (`callout`) | `CalloutLook::Card` (carte, icône), couleurs d'Obsidian | `CalloutLook::Bar`, couleurs Material |
| Frontmatter (`properties`) | `PropertiesLook::Grid` (titre repliable, icône du type, étiquettes teintées) | `PropertiesLook::Lines` |
| Chevrons de repli (`fold_side`) | `FoldSide::Left` | `FoldSide::Right` |

```rust
let mut sheet = egui_md::StyleSheet::default();
sheet.callout.look = egui_md::CalloutLook::Bar; // les admonitions à barre, le reste à l'identique
editor.set_style_sheet(sheet);
```

Le vrai gras et le vrai italique viennent des familles `egui_md::fonts::{REGULAR, ITALIC, SEMIBOLD, BOLD}` : avec la
feature `fonts` (par défaut), l'éditeur les déclare avec Inter à son premier affichage (`fonts::install`) ; un hôte
peut déclarer ses propres polices sous ces noms. `TextFonts::Host` garde la police de l'hôte (gras en couleur,
italique simulé). Le PDF embarque les mêmes polices.

## Hooks de l'hôte

| API | Rôle |
|---|---|
| `set_wikilink_host(impl WikiHost)` | `exists(cible)` (lien atténué si absente), `suggest(requête)` |
| `set_embed_host(impl EmbedHost)` | widget des inclusions `.vues`, `.base`… (reçoit un `EmbedCtx`) |
| `set_include_resolver(fn(&str) -> Option<String>)` | contenu des notes pour `![[nom]]` |
| `set_property_host(impl PropertyHost)` / `set_property_types` | types, éditeurs et format des propriétés |
| `set_numbering_start` / `numbering_end` | numérotation continuée entre documents |
| `set_max_width`, `set_default_width`, `set_align`, `set_wide_blocks` | colonne de contenu |
| `set_overflow`, `set_table_overflow`, `set_max_image_width`, `set_mermaid_theme` | débordement et rendu des widgets |
| `folded_headings` / `set_folded_headings`, `heading_count`, `toc_items`, `scroll_to_heading` | plan et sections repliées |
| `set_plain_link_click` (défaut : clic simple), `set_slash_menu`, `set_emoji_completion` | options |

## Features Cargo (`egui-md`)

`default = ["syntect", "mermaid", "emoji", "svg-text", "fonts"]` — chacune se désactive (`default-features = false`).
`fonts` embarque Inter (normal, italique, demi-gras, gras ; ~2,4 Mo, SIL OFL 1.1, `egui-md/assets/fonts/LICENSE-Inter.txt`).

## Performances (release)

20 000 lignes / 1,4 Mo : frame sans changement ≈ 15 µs, flèche ≈ 0,2 ms, frappe ≈ 3 ms (seules les lignes visibles
sont mises en page, hauteurs en cache). `cargo test -p egui-md --release --test editor perf -- --ignored --nocapture`.

## Démo web (WASM)

`demo-web/` : même éditeur dans le navigateur (tout en mémoire, sans fichiers). En local :

```bash
cargo install trunk --locked
cd demo-web && trunk serve        # http://localhost:8080
cargo run -p egui-md-demo-web     # la même démo en natif
```

## Tests

`cargo test --workspace` ; tests d'interaction et images de référence (egui_kittest) dans
`egui-md/tests/editor.rs` et `egui-md/tests/snapshots/`, à régénérer avec `UPDATE_SNAPSHOTS=1`.

Conception et état : `docs/PLAN-WYSIWYG.md`.

## Licence

MIT — voir [LICENSE](LICENSE). © 2026 ubiqus.

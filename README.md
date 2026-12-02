# egui-md

Éditeur Markdown pour [egui](https://github.com/emilk/egui) où l'on **édite directement dans le rendu** (pas de
prévisualisation côte à côte). Le document est un arbre de blocs ; chaque type de bloc a son widget.

- `md-core` : le modèle, sans dépendance à egui. Markdown → blocs → Markdown **octet pour octet** (diffs git propres),
  annulation globale, frontmatter YAML édité ligne par ligne.
- `egui-md` : le widget `MarkdownEditor`.

## Utilisation

```rust
let mut editor = egui_md::MarkdownEditor::new("# Titre\n\nTexte\n");
editor.set_document_path("/docs/cours/index.md"); // chemins relatifs, formats étendus
// dans la boucle egui (l'hôte appelle egui_extras::install_image_loaders pour les images) :
let out = editor.show(ui);
if out.changed { std::fs::write(path, editor.to_markdown())?; }
if let Some(url) = out.link_clicked { /* Cmd+clic sur un lien */ }
if let Some(note) = out.wikilink_clicked { /* Cmd+clic sur [[note#section]] */ }
```

Exemple complet : `cargo run -p egui-md --example demo [fichier.md]`.

## Blocs et fonctions

| | |
|---|---|
| Texte | marqueurs masqués hors de la ligne du curseur, liens, tâches `- [ ]` cliquables, Cmd+B/I/E |
| Code | fence + langage, coloration (syntect, Gherkin intégré) |
| Callouts | `> [!type]`, repliables, sous-blocs |
| Tables | édition par cellule, ajout/suppression ligne/colonne, alignement, Tab/Entrée |
| Image | locale/URL, SVG |
| Mermaid | rendu SVG pur Rust, dernier rendu valide conservé pendant la saisie |
| Inclusions | `![[note#section]]`, `![[note#{variable}]]` (variables du frontmatter, héritées) |
| Formats étendus | `![[vues.vues]]`, `![[x.base]]` : le widget est fourni par l'hôte (`EmbedHost`) |
| Frontmatter | panneau de propriétés typées (hôte : types, widget d'édition, formatteur) |
| `[TOC]` | table des matières numérotée et cliquable |
| Wikilinks | `[[cible#section\|alias]]`, orphelins signalés, autocomplétion `[[` (`WikiHost`) |
| Saisie | menu `/` (19 blocs), emojis `:nom`, barre de format flottante sur sélection |
| Lignes | Alt+↑ / Alt+↓ : réordonne les lignes sélectionnées (texte et code) |
| Navigation | ↑/↓ entre blocs, sélection de blocs entiers (glisser, Maj, Échap), Suppr/Cmd+C/X/V/A |
| Recherche | Cmd+F, Cmd+G, remplacer / tout remplacer (texte, code, cellules) |
| Divers | annulation globale, mode source brut (`set_source_mode`), lecture seule, virtualisation |

## Hooks de l'hôte

| API | Rôle |
|---|---|
| `set_property_host(impl PropertyHost)` | types des propriétés, widget d'édition, formatteur YAML, suggestions |
| `set_wikilink_host(impl WikiHost)` | `exists(cible)`, `suggest(requête)` |
| `set_embed_host(impl EmbedHost)` | widget des inclusions `.vues`, `.base`… ; reçoit un `EmbedCtx` (cible, section, chemin, frontmatter, variables) |
| `set_include_resolver(fn(&str) -> Option<String>)` | contenu des notes pour `![[nom]]` |
| `set_variable(nom, valeur)` | variable de contexte par défaut (le frontmatter l'emporte) |
| `set_base_dir`, `set_document_path` | chemins relatifs |
| `set_read_only`, `set_slash_menu`, `set_emoji_completion` | options |
| `set_max_width(Some(w))` | colonne de contenu centrée, largeur maximale |
| `set_overflow(Overflow::Shrink \| Scroll)` | tableaux/images/schémas/code plus larges que la colonne : réduits proportionnellement (défaut) ou défilement horizontal dans le bloc |

## Features Cargo (`egui-md`)

`default = ["syntect", "mermaid", "emoji"]` — chacune se désactive (`default-features = false`) pour alléger la
compilation : sans `syntect`, le code reste monochrome (Gherkin conservé) ; sans `mermaid`, les diagrammes restent du
texte éditable ; sans `emoji`, pas de complétion `:nom`.

## Performances (release)

Document de 246 Ko / 4 000 blocs : analyse 14 ms ; 1re frame ≈ 60 ms puis ≈ 3 ms par frame
(virtualisation : hauteurs mesurées en cache, estimées pour les blocs jamais dessinés). `cargo test -p egui-md --release --test perf -- --ignored --nocapture`.
**Compiler en release** pour les gros documents.

## Démo web (WASM)

`demo-web/` : même éditeur dans le navigateur (tout en mémoire, sans fichiers). En local :

```bash
cargo install trunk --locked
cd demo-web && trunk serve        # http://localhost:8080
cargo run -p egui-md-demo-web     # la même démo en natif
```

Publication : `.github/workflows/pages.yml` construit la démo (`trunk build --release`) et la déploie sur GitHub Pages à
chaque push sur `main` (réglages du dépôt → Pages → source « GitHub Actions »).

## Tests visuels

`cargo test -p egui-md --test snapshots` (egui_kittest, rendu wgpu) ; références dans `egui-md/tests/snapshots/`, à régénérer avec `UPDATE_SNAPSHOTS=1`. Le harnais tolère les glyphes absents de sa police minimale : l'application hôte doit fournir des polices couvrant ← ↑ ↓ × ▾ • ¶.

## Limites connues

Pas de sélection multi-cellules ni de glisser-déposer de blocs ; mermaid rendu de façon synchrone ; pas de HTML riche ;
la recherche ignore frontmatter, titres de callouts et inclusions ; IME à valider ; WASM : compile (`wasm32-unknown-unknown`), non exécuté dans un navigateur ; AccessKit : champs nommés (tests), pas de rôles riches par bloc.
Voir `docs/PLAN.md` et `docs/ANALYSE.md`.

## Export (PDF…)

`MarkdownEditor::show_static(ui) -> StaticLayout` rend le document en lecture seule, sans
virtualisation, à la largeur de l'`ui` (frontmatter masqué, callouts dépliés, pas de cadres
bruts) et renvoie la position des titres (`headings`), des liens (`links`) et la hauteur
totale. C'est le point d'entrée du crate séparé `egui-md-pdf` (rendu hors écran, découpe en pages).

## Licence

MIT — voir [LICENSE](LICENSE). © 2026 ubiqus.

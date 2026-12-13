# egui-md — Plan de réalisation

Architecture : arbre de blocs (cf. ANALYSE.md §3 bis). egui/eframe 0.38. Workspace Rust.

## Phase 0 — Spike (FAIT, validé par l'utilisateur) — `spike/`
Un bloc `Text` = un `TextEdit` + `layouter`, trois blocs, tâches.
Vérifier dans la fenêtre :
1. Hors de la ligne du curseur : `#`, `**` disparaissent (police 0,5 pt) ; sur la ligne active, ils réapparaissent en gris.
2. Le curseur reste correct (clic, flèches, Backspace) à travers les marqueurs masqués.
3. Cases `- [ ]` : peintes, cliquables, `[x]` barré/grisé, texte source modifié.
4. ↑ sur la 1re ligne visuelle d'un bloc → bloc précédent ; ↓ sur la dernière → bloc suivant (y compris avec lignes repliées).
Critère de sortie : 1–4 OK, sinon repli = marqueurs toujours visibles mais atténués (dégradé acceptable) ou moteur de texte maison pour ce bloc seulement.

## Phase 1 — `md-core` (sans egui) — EN COURS (`md-core/`)
FAIT (18 tests dont proptest : round-trip exact, édition = splice, undo restitue l'original) :
modèle `Block`/`Document`, découpeur, sous-blocs (`Callout`, `Container` citation, `Container` liste → `ListItem`) avec `rebuild_source`, `set_source(path, …, group)` (re-découpage local, id conservé), historique undo/redo avec groupage de frappes, `insert_markdown` / `delete_blocks` / `move_blocks` / `blocks_markdown`, `tasks()` + `toggle_task`, `anchors()` / `find_anchor`, titres, numéros de section, `outline()`.
Limites connues : historique par instantané de `Vec<Block>` (à optimiser si gros documents) ; titres imbriqués dans callouts non indexés ; liste simple sans bloc riche = `Text` (cases gérées par le widget Text), dans un `Container` les cases sont dans le texte des `ListItem`.

- `Block { id, kind, source, parent, children, depth, heading_path, section_number }`, `Document`.
- Découpeur : pulldown-cmark `into_offset_iter` → blocs de premier niveau ; fusion des blocs « texte pur » adjacents ; Code / Table / Mermaid / Image / Include / Frontmatter / Callout (conteneurs).
- Sérialisation = concaténation des sources ; test de round-trip octet-pour-octet sur un corpus (`ref/mdmdview/tests.md`, `test_stress.md`).
- Reparse local d'un bloc édité + re-découpage si sa nature change.
- Commandes + undo/redo global (édition de bloc, split, merge, move, delete, insert).
- Index : titres, numéros de section, ancres, tâches.
Sortie : tests unitaires + proptest round-trip.

## Phase 2 — Widgets `Text`, `Code`, navigation — LIVRÉ, À VALIDER à l'usage (`egui-md/`)
Fait : crate `egui-md` (`MarkdownEditor::show`), `Text` (titres, gras/italique/barré/code inline, liens Cmd+clic, listes, citations avec barre, règle, cases cliquables, raccourcis Cmd+B/I/E, Entrée = continuer la liste / sortir si vide, Tab/Maj+Tab, Cmd+Entrée = cocher), `Code` (fence/langage éditable, syntect, Gherkin maison, bouton copier), repli « source brut » pour les autres types (phase 3), navigation ↑↓←→ entre blocs, sélection de blocs (Maj au bord, glisser, Échap ; Suppr, Cmd+C/X/V, Cmd+A), undo/redo global (Cmd+Z / Cmd+Maj+Z), re-découpage avec report du curseur, virtualisation par hauteurs en cache, `scroll_to_block`, démo `examples/demo.rs` (plan latéral, Cmd+S).
À valider dans la démo : sélection par glisser entre blocs (conflit possible avec la sélection native du TextEdit), curseur après scission de bloc (taper ``` puis Entrée), défilement vers le curseur, performance sur gros fichier.
Reste : widgets pour blocs imbriqués (callout/conteneur, phase 3), IME/accessibilité (phase 5), glisser-déposer de blocs, barre flottante.

## Phase 3 — Blocs riches — LIVRÉ, À VALIDER à l'usage
Fait :
- Rendu **récursif** (`blocks.rs`) : `Callout` (couleur par type + alias, titre éditable, repli au clic), citation `Container` (barre), liste `Container` → `ListItem` (puce, case de tâche), chemins `path` pour éditer n'importe quel bloc imbriqué, navigation clavier sur les « feuilles ».
- `Table` (`table.rs`) : grille de cellules éditables, Tab / Maj+Tab / Entrée / ↑↓, ajout de ligne en fin de table, boutons + / − ligne / colonne, alignement, recomposition normalisée (échappement `\|`).
- `Image` (`media.rs`) : aperçu + ligne source éditable ; chemins relatifs via `set_base_dir`.
- `Mermaid` : rendu pur Rust (`mermaid-svg`, 23 types de diagrammes, thème clair/sombre), cache par contenu, erreur affichée avec dernier rendu valide grisé, édition au clic (bloc de code coloré sous l'aperçu).
- `Include` `![[note]]`, `![[note#Section]]`, `![[note#^bloc]]` : rendu en lecture seule via `set_include_resolver`, garde anti-cycle et profondeur ≤ 3.
- md-core : `set_header`, `set_source_as_text(path)`, correction de la recomposition des lignes vides finales d'une citation.
Hôte : installer `egui_extras::install_image_loaders(ctx)` (features `all_loaders`, `svg_text`).
À valider : Tab/Entrée dans la table, clic de repli des callouts, édition d'un enfant de callout / d'item, aperçu mermaid et édition, inclusion, performance avec beaucoup de diagrammes.
Reste (phase 4/5) : sélection de cellules multiples, glisser-déposer de lignes/blocs, rendu mermaid asynchrone, images collées, `Html`/`Frontmatter` en widgets dédiés.

## Phase 4 — Extras Obsidian / Typora
**Frontmatter : LIVRÉ, à valider** — `md-core/src/frontmatter.rs` (lecture par clé, édition **par lignes** : commentaires, ordre, CRLF et corps conservés ; `apply_with` + formatter ; 9 tests) et `egui-md/src/props.rs` : panneau « Propriétés » repliable (renommer, supprimer, ajouter, bascule YAML brut), éditeurs intégrés par type (texte, nombre, case, date/datetime + « auj. », tags/liste en pastilles avec suggestions, choix), valeurs complexes montrées sans être réécrites. **Hooks hôte** : trait `PropertyHost` (`type_of`, `editor` = widget de l'hôte par propriété, `format` = formatter YAML, `suggestions`, `known_keys`, `today`), `set_property_host`, `set_property_types`, `add_frontmatter`. Démo : étoiles, liste de personnes, tags en minuscules `[a, b]`.
- `Frontmatter` : **réutiliser/porter le module de pyegui** (`/Volumes/ImacData/Github/pyegui/core/src/frontmatter.rs`, cf. ANALYSE §7) : lecture par clé (yaml-rust2), édition par lignes, types `.obsidian/types.json`, + widget `note_properties` ; adapter à egui 0.38.
- Callouts `> [!type]` (repli, types personnalisés), wikilinks `[[cible#section|alias]]` (LIVRÉ : trait `WikiHost` exists/suggest, Cmd+clic → `Output::wikilink_clicked`, curseur main, autocomplétion `[[`), TOC (widget séparé + bloc `[TOC]`, options `niveaux=N` et `local` pour un sommaire de chapitre — LIVRÉ 2026-12-13), menu `/` (LIVRÉ, à valider : début de ligne, 19 commandes, `set_slash_menu`), barre de formatage, recherche/remplacer (LIVRÉ, à valider : Cmd+F, Cmd+G, surlignage, remplacer / tout remplacer en un pas d'annulation ; blocs texte, code et cellules de table), mode source brut.

## Phase 5 — Qualité & intégration (en cours : features Cargo, README, test de perf, 1re frame 510→60 ms, snapshots egui_kittest, largeur max + débordement (réduire/défiler) livrés ; noms accessibles AccessKit livrés (vérifiés dans les snapshots) ; WASM : `cargo check --target wasm32-unknown-unknown` passe (avec et sans features), non exécuté dans un navigateur ; à faire : IME)
- API publique `MarkdownEditor`, features Cargo (mermaid, syntect, math), thème dérivé d'`egui::Style`.
- IME / AZERTY / AccessKit, WASM, perf (gros fichiers), tests `egui_kittest` (snapshots), documentation + exemples.

## Risques / décisions à prendre
| Sujet | Décision attendue |
|---|---|
| Masquage de marqueurs (Phase 0) | Valider le spike ; sinon repli |
| Mermaid | Fidélité (QuickJS) vs légèreté/pure Rust ; peut être une feature |
| Listes avec blocs non-texte | Règle de promotion en `Container` |
| Licences code de référence | MIT pour mdmdview ; Ferrite à vérifier |
| Tâches imbriquées / états `[-]` | P2 |

## Inclusions conditionnelles (LIVRÉ, à valider)

- `![[note#{parcours}]]` : `{nom}` / `{nom:défaut}` remplacés par les propriétés scalaires du frontmatter (ou `set_variable` côté hôte, le frontmatter l'emporte). Les notes incluses héritent du contexte ; variable absente → message ; section absente → « aucun contenu ».
- À envisager : variables dans le texte (`{parcours}`), blocs conditionnels `{{si parcours=expert}}…`, propriétés calculées.

## Inclusions de format étendu (LIVRÉ, à valider)

- `set_embed_host(impl EmbedHost)` : `handles(ext)` + `show(ui, &EmbedCtx)` ; contexte = cible (variables substituées), extension, section, fichier du document (`set_document_path`), chemin résolu, frontmatter, variables, lecture seule, largeur, id stable. Pour `.vues` (Finder/pyegui), `.base` (Obsidian)…

## Export PDF (point d'entrée LIVRÉ, crate à écrire)

`MarkdownEditor::show_static` (lecture seule, non virtualisé, positions des titres et liens) est livré et testé.
Reste : le crate séparé `/Volumes/ImacData/Github/egui-extension/egui-md-pdf` (voir son CLAUDE.md) — rendu hors écran, découpe en pages, craft-pdf, signets/TOC/liens, CLI.

## Idées pour plus tard

- **TOC éditable** : renommer un titre directement dans la table des matières (le texte du titre est modifié dans le document), éventuellement réorganiser/promouvoir/rétrograder les sections par glisser-déposer.
- **Copier un bloc de code** (LIVRÉ 2026-12-13, `copy_button` de `live/mod.rs`) : un bouton (icône) en haut à droite d’un bloc ```` ``` ````, visible au survol, qui copie son contenu sans les fences ni la ligne de langage (`ctx.copy_text`), avec un retour bref (l’icône devient une coche). Dans l’éditeur (mode rendu) et dans `show_static` (l’aide d’une application, une note en lecture). Le clic ne doit pas mettre le curseur dans le bloc (comme les liens des diagrammes : une zone exclue de l’appui du texte). Demandé pour finder-rs (2026-12-13), pour les commandes du guide `docs/finder-mcp-test.md`.
- **Style à la Claude** (LIVRÉ 2026-12-13) : blocs de code dans un cadre arrondi avec le langage et le bouton Copier toujours visibles en haut à droite (au survol seulement dans `show_static`) ; diagrammes Mermaid dans le même cadre, centrés, avec « Agrandir » (fenêtre modale) et « Voir la source » (le caret entre dans le bloc) au survol ; panneau Propriétés sans boîte (lignes nom | valeur, pastilles discrètes, corbeille et « ajouter » au survol, trait fin dessous, repli par le chevron de la marge) ; sommaire flottant devenu une icône d'un trait par titre, l'actif en couleur, la liste au survol.
- **Actions : blocs `[todo]` / `[done]`** (idée, 2026-12-13) : comme `[TOC]`, un bloc seul sur sa ligne qui rassemble les cases à cocher du document : `[todo]` celles qui restent à faire, `[done]` celles qui sont faites. Placé en haut, il fait remonter les actions d'une longue note. Un clic sur une action va à sa ligne ; la cocher dans le bloc coche la ligne d'origine. Mêmes options que `[TOC]` : `local` (les actions de la section), et peut-être un filtre par tag (`[todo #urgent]`).
  - Syntaxe plus poussée, à la Obsidian (extension *Tasks*) : d'autres états que `[ ]` / `[x]` (`[/]` en cours, `[-]` annulée, `[>]` reportée, `[?]` question) ; des dates (📅 échéance, ⏳ prévue, 🛫 début, ➕ créée le, ✅ faite le) ; une priorité (⏫ 🔼 🔽) ; une récurrence (🔁 `every week`). La forme Dataview `[due:: 2026-12-20]` existe aussi. À décider : émojis (lisibles dans le texte, ceux d'Obsidian) ou champs.
  - Côté egui-md : reconnaître ces états et métadonnées et les afficher en pastilles (échéance en rouge si dépassée), écrire `✅ date` quand on coche (option), et donner à l'hôte la liste des actions (`tasks()` : ligne, texte, état, métadonnées) pour qu'il les indexe (voir finder-rs, `docs/notes-todo.md`).

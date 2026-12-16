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

## Export PDF (LIVRÉ 2026-12-15, crate `egui-md-pdf`)

`egui_md_pdf::build(&mut MarkdownEditor, &Options) -> Pdf` (ou `markdown_to_pdf(texte, dossier, &Options)`) : le document
dessiné par `show_static` hors écran, découpé en pages entre deux lignes (un titre ne reste jamais seul en bas de page),
écrit avec le writer de craft-pdf. Couverture, table des matières avec numéros de page et liens, signets, en-tête et pied
de page (`{title}`, `{page}`, `{pages}`), thèmes clair / sombre / impression, formats A3 A4 A5 Letter Legal et paysage ;
liens externes et `#Titre` internes. Les émojis et écritures absentes des polices d'egui viennent du fournisseur de
polices du système (`egui_system_font_provider`), embarqué dans le PDF. Repris de l'export de finder-rs
(`finder-text/src/markdown_pdf.rs`, sur `egui_commonmark`) ; `StaticHeading::height` ajouté pour les sauts de page.
Personnalisation (2026-12-15) : `Theme::{accent, heading, link}` (couleur principale, des titres via
`MarkdownEditor::set_heading_color`, des liens), `Cover::{logo, logo_height}`, et dans les barres les variables
`{chapter}` / `{section}` (le dernier titre commencé à la page), `{stem}`, `{author}`, `{date}` et toute clé du front
matter (`{client}`) ; `preview_vars` + `fill_template` pour un aperçu. egui-md-app : onglet « Personnaliser » de la
fenêtre d'export (couleurs, logo, six champs avec boutons de variables, aperçu de page), réglages gardés.
À ARBITRER — quel titre montrer dans une barre ? Aujourd'hui `{chapter}` / `{section}` = le dernier titre de
niveau 1 / 2 commencé avant la fin de la page. Options :
1. garder la distinction chapitre / section (deux niveaux) ;
2. le premier titre qui apparaît sur la page (vide si aucun) ;
3. le titre en cours : celui qui s'applique en haut de la page, hérité de la page précédente (comme un en-tête de
   livre) — un chapitre qui commence au milieu de la page ne s'affiche qu'à la suivante.
Les variables pourraient coexister (`{chapter}`, `{first}`, `{current}`) ; à décider avant de figer les noms.
Outil : `cargo run -p egui-md-pdf --example md2pdf -- note.md [--sommaire] [--couverture] [--theme dark] [--page a5]`.
Reste : finder-rs à passer sur ce crate (et retirer son `markdown_pdf.rs`) ; un bloc haut (grand tableau, bloc `[todo]`)
est coupé entre deux pages au lieu d'être découpé par ligne ; pas de saut de page forcé (`---` de page, `\newpage`).

## Application `egui-md-app` (EN COURS, 2026-12-15)

Éditeur Markdown sur egui-md, interface simple à la Typora : document centré sous un en-tête (menu ☰, nom du document et
« modifié » au centre, bouton PDF) ; barre de mise en forme flottante en bas (type de bloc ▾ — titres ⌘1…⌘6, paragraphe
⌘0, tableau, code, maths, Mermaid, alerte ▸, sommaire, blocs [todo] / [done] / [mention] avec fenêtre de réglage (aussi depuis le menu « / ») — liste, portée, étiquettes et personnes du document —, séparateur ; gras, italique, code, lien ; image, citation,
listes ▾ ; … — copier, coller, copier / coller comme ▸, supprimer formatage, surligner, barrer, supprimer le bloc,
masquer la barre ⌘\). Menu ☰ : nouveau, ouvrir, récents, enregistrer (sous), exporter en PDF (fenêtre d'options :
format, orientation, apparence, page de garde, table des matières, numéros ; rendu dans un thread), affichage (thème,
largeur, source ⌘/, numéros des titres, sommaire flottant, barre). « Enregistrer les modifications ? » avant de quitter
ou d'ouvrir ; dépôt d'un fichier sur la fenêtre ; réglages et récents gardés (eframe). Les commandes viennent de la
bibliothèque : `MarkdownEditor::run(Command)`, `block_kind()`, `md_core::live::blocks` (testés).
Reste : barre de menus native macOS (`muda`), paquet `.app` / icône, palette de commandes ⌘K, recherche dans le menu,
plusieurs onglets ou fenêtres, barre flottante sur la sélection.

**Menu contextuel, coller, déposer** (LIVRÉ 2026-12-16) :
- Clic droit dans le document, dans la bibliothèque (`set_context_menu(true)`, `live/context_menu.rs`) : annuler /
  rétablir, couper, copier, coller (`ViewportCommand::RequestPaste`), copier / coller comme ▸ (texte brut), tout
  sélectionner, mise en forme ▸, lien, image… (`set_image_picker(true)` → `Output::pick_image`), bloc ▸, supprimer le
  bloc. Le clic droit hors de la sélection y met le caret ; les cases à cocher et les tableaux gardent leur menu.
- Dans la bibliothèque aussi : `Output::pasted_image` (⌘V d'une image), `pasted_files` (URI `file://`),
  `dropped_files` (déposés sur l'éditeur), `insert_on_own_line`, et le module `attach` (enregistrer le PNG dans
  `images/`, copier une image venue d'ailleurs, écrire le lien) ; l'hôte choisit le dossier.
- Coller (⌘V et menus, `paste.rs`) : une image du presse-papiers est enregistrée en PNG dans `images/collage-<date>.png`
  à côté du document ; des fichiers copiés (gestionnaire de fichiers) deviennent `![…](…)` ou `[…](…)`, relatifs au
  dossier du document, une image venue d'ailleurs copiée dans `images/` ; « Copier l'image » d'un navigateur (l'image et
  son adresse) colle l'image. Une image va sur sa propre ligne. Document jamais enregistré : « Enregistrer sous » d'abord.
- Déposer : comme coller (un `.md` seul s'ouvre). Sous Wayland, winit 0.30 ne gère pas le glisser-déposer : `dnd.rs`
  écoute le `wl_data_device` sur la connexion de la fenêtre (fichiers, image d'un navigateur —
  `application/octet-stream;name=…` —, adresse téléchargée par `ureq`, texte). `EGUI_MD_DND_DEBUG=1` : ce que le
  compositeur envoie.
- **À FAIRE : réglages des images collées / déposées** (demandé 2026-12-16) :
  - l'emplacement par défaut (aujourd'hui `images/` à côté du document ; `assets/`, le dossier du document, un dossier
    commun du coffre…) ;
  - le comportement voulu pour une image du web : garder le lien web, toujours télécharger l'image, ou l'enregistrer à
    côté du document ;
  - document pas encore enregistré : aujourd'hui « Enregistrer sous » d'abord ; ou un dossier temporaire, puis
    déplacer les images à l'enregistrement ;
  - à l'enregistrement sous un autre dossier : déplacer (ou copier) les images et réécrire les liens, ou passer les
    liens relatifs en absolus.

## Idées pour plus tard

- **TOC éditable** : renommer un titre directement dans la table des matières (le texte du titre est modifié dans le document), éventuellement réorganiser/promouvoir/rétrograder les sections par glisser-déposer.
- **Copier un bloc de code** (LIVRÉ 2026-12-13, `copy_button` de `live/mod.rs`) : un bouton (icône) en haut à droite d’un bloc ```` ``` ````, visible au survol, qui copie son contenu sans les fences ni la ligne de langage (`ctx.copy_text`), avec un retour bref (l’icône devient une coche). Dans l’éditeur (mode rendu) et dans `show_static` (l’aide d’une application, une note en lecture). Le clic ne doit pas mettre le curseur dans le bloc (comme les liens des diagrammes : une zone exclue de l’appui du texte). Demandé pour finder-rs (2026-12-13), pour les commandes du guide `docs/finder-mcp-test.md`.
- **Style à la Claude** (LIVRÉ 2026-12-13) : blocs de code dans un cadre arrondi avec le langage et le bouton Copier toujours visibles en haut à droite (au survol seulement dans `show_static`) ; diagrammes Mermaid dans le même cadre, centrés, avec « Agrandir » (fenêtre modale) et « Voir la source » (le caret entre dans le bloc) au survol ; panneau Propriétés sans boîte (lignes nom | valeur, pastilles discrètes, corbeille et « ajouter » au survol, trait fin dessous, repli par le chevron de la marge) ; sommaire flottant devenu une icône d'un trait par titre, l'actif en couleur, la liste au survol.
- **Actions : blocs `[todo]` / `[done]`** (LIVRÉ 2026-12-14, `task_block` de `live/widgets.rs`) : un bloc seul sur sa ligne (`[todo]`, `[done]`, aussi `[[todo]]` / `<!-- todo -->`) qui rassemble les cases du document : `[todo]` celles à faire et en cours, `[done]` les faites et annulées. Cocher dans le bloc coche la ligne d'origine (avec le suivi de `set_task_tracking`) ; un clic sur le texte met le caret au bout de sa ligne. Options : `local` (la section du bloc), `#tag` (toutes requises ; `#a` retient `#a/b`) : `[todo local #urgent]`. Échéance dépassée en rouge, ⛔ si la tâche attend une tâche ouverte.
  - Syntaxe à la Obsidian (LIVRÉ 2026-12-14, `md_core::live::tasks`) : états `[ ]` `[/]` `[x]` `[-]` `[>]` `[<]` `[?]` `[!]` `[*]` (et tout caractère ASCII), chacun avec sa case ; clic droit sur la case → menu des états ; métadonnées en émojis (📅 ⏳ 🛫 ➕ ✅ ❌, 🔺 ⏫ 🔼 🔽 ⏬, 🔁, 🆔, ⛔) ou champs Dataview (`[due:: …]`, `(priority:: high)`) affichées en pastilles (échéance rouge si dépassée, orange le jour même, priorités en couleur) ; tâches faites et annulées barrées. `set_task_tracking(true)` : cocher écrit `✅ date`, annuler `❌ date` (retirées en décochant, avant une ancre ` ^id`), et une tâche `🔁 every …` cochée (`every [N] days`, `every weekday`, `every [N] weeks on Monday, Friday`, `every Tuesday`, `every [N] months on the 15th / on the last`, `every [N] years`, suivis ou non de `when done`) laisse sa prochaine occurrence au-dessus (dates avancées). `tasks()` (ligne, case, état, texte, métadonnées, tags) et `set_task_status()` pour l'hôte ; `set_today()` (date du système en UTC par défaut, aucune en WASM).
  - Dépendances (LIVRÉ 2026-12-14) : `⛔ a,b` renvoie aux tâches `🆔 a`, `🆔 b` ; tant que l'une est ouverte, la pastille ⛔ est rouge et `Task::blocked_by` la nomme.
  - Reste : récurrences rares (`every 2nd Tuesday`, `every January on the 1st`) ; tri des blocs (par échéance, priorité).
  - **Saisie d'une tâche sans syntaxe** (LIVRÉ 2026-12-15) :
    - `md_core::live::dates` : les dates dites en français (« demain », « vendredi », « lundi prochain », « dans 2 semaines », « fin mars », « 12/03 », « 15 avril 2027 », quelques mots anglais), mêmes règles que `finder-dates`, sans chrono ; `human_day` pour les montrer ; `date_suggestions`.
    - `md_core::live::taskdraft` : `TaskDraft` relit une ligne de tâche et la réécrit dans l'ordre de l'extension Tasks (texte, 🆔, ⛔, priorité, 🔁, ➕, 🛫, ⏳, 📅, ❌, ✅, ancre) sans perdre le reste ; `set_task` (remplace la tâche du caret ou l'insère), `set_task_at` (une autre ligne, le caret ne bouge pas) ; `Repeat` : la récurrence en champs (`to_rule` en anglais pour Obsidian, `describe` en français) ; `new_id`.
    - egui-md : `Command::SetTask` / `SetTaskAt`, `MarkdownEditor::task()`, `Output::request` (`Request::Task { draft, field }`, `Request::ListBlock`) ; `set_task_editor(true)` rend les pastilles cliquables (la fenêtre de l'hôte sur ce champ), ajoute « Modifier la tâche… » au clic droit d'une case et « Tâche… » au menu `/`. Dans une ligne de tâche, `/mot` propose les champs (📅, ⏳, 🛫, 🔁, priorités, 🆔, ⛔, ➕), puis après 📅 / ⏳ / 🛫 / ➕ des dates (écrites `AAAA-MM-JJ`), après 🔁 des règles, après ⛔ les identifiants des tâches ouvertes.
    - Les fenêtres sont dans egui-md (`live/task_dialog.rs`, `live/list_dialog.rs`) : avec `set_task_editor(true)` l'éditeur les ouvre et les affiche lui-même (ce qu'elles écrivent arrive dans `Output::changed`) ; `open_task_dialog()`, `open_list_block_dialog(kind)`, `is_dialog_open()` pour les menus de l'hôte.
    - egui-md-app : la fenêtre « Tâche » (texte, état, priorité, dates en mots ou au calendrier, récurrence, dépendances choisies parmi les tâches — leur 🆔 est écrit s'il manque —, identifiant, aperçu), ⇧⌘T ou menu des listes ; compacte quand elle vient d'une pastille.
  - **À FAIRE : dates « humaines » à l'affichage** (la saisie est livrée ci-dessus) (demandé 2026-12-14). Aujourd'hui une date de tâche ne se lit qu'en `AAAA-MM-JJ`. Deux sens, sur le modèle de `finder-dates` de finder-rs :
    - *l'affichage* (`human_date::human_day`) : la pastille 📅 dit « Aujourd'hui », « Demain », « Hier », « vendredi prochain », « lundi dernier », « 12 mars », « 12 mars 2025 » (le texte garde `AAAA-MM-JJ`, la forme brute revient sous le caret, comme les crochets des mentions) ; idem dans les blocs `[todo]` / `[mention]` ;
    - *la saisie* (`date_input::parse_date`) : `📅 demain`, `📅 lundi prochain`, `📅 dans 3 jours`, `📅 fin mars`, `📅 12/03` sont compris et réécrits en `AAAA-MM-JJ` (à la validation de la ligne, ou par une complétion après l'émoji), pour rester lisibles par Obsidian.
    - À décider : copier ces fonctions dans md-core (sans chrono : `days_from_civil` existe déjà) ou un trait hôte (`WikiHost::parse_date` / `format_date`) que finder-rs remplirait avec `finder-dates` ; la langue (français seul, ou les mots en table).
- **Mentions** (LIVRÉ 2026-12-14, `syntax::mentions`) : `@nom` (une lettre puis lettres, chiffres, `_`, `-`, `.`), `@[nom composé]` et `@[nom : action]`, en pastille de la couleur d'accent (crochets masqués hors du caret). Pas de conflit : le `@` doit ouvrir le mot (`jean@exemple.fr`, `\@`, `[@cite]` ne sont pas des mentions), ni dans le code ni dans un lien, et `@[…](url)`, `@[[note]]`, `@[ref]: …` restent des liens. Clic → `Output::mention_clicked` (le nom) ; `mentions()` et `Task::mentions` (nom et action) pour l'hôte ; filtre `[todo @joachim]` / `[todo @[Jean Dupont]]` ; complétion après `@` (personnes déjà mentionnées + `WikiHost::suggest_mentions`), coupée par `set_mention_completion(false)`. Obsidian n'a pas de mentions : il y garde le texte tel quel (l'équivalent Obsidian est un lien `[[@Joachim]]`).
- **Bloc `[mention]`** (LIVRÉ 2026-12-14, `mention_block` de `live/widgets.rs`, `tasks::mention_refs`) : seul sur sa ligne (`[mention]`, `[mentions]`, `[[mention]]`, `<!-- mention -->`), les mentions du document groupées par personne (ordre de première apparition, casse ignorée) ; chaque ligne montre sa case si c'est une tâche (cocher coche l'origine), l'action de `@[nom : action]` et le texte de la ligne (clic → caret sur la ligne). Filtres : `@nom` / `@[nom composé]` (l'une des personnes), `#tag` (toutes), `local`, et `tâches` / `todo` / `done` : `[mention @joachim todo]`. Les mentions écrites dans les lignes de blocs (`[todo @x]`, `[mention @x]`) ne comptent pas.

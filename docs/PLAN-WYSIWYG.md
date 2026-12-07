# egui-md — Éditeur WYSIWYG façon Typora / Obsidian (branche `feat/block-editor`)

## 1. Ce que font Typora et Obsidian (la référence à reproduire)

- **Un seul flux de texte** pour tout le document : le curseur et la sélection traversent librement titres,
  paragraphes, listes, citations, code (sélection à la souris ou Maj+flèches sur 10 paragraphes, copier/coller,
  Retour arrière qui fusionne deux paragraphes, Entrée qui coupe). Il n'y a pas de « blocs » visibles.
- **La syntaxe disparaît, sauf là où est le curseur** : `**gras**` s'affiche **gras** ; quand le curseur (ou la
  sélection) touche l'élément, les `**` réapparaissent. Idem `#` d'un titre, `[texte](url)`, `` `code` ``,
  `![](img)`, `$math$`. (Obsidian Live Preview : révélation par ligne/élément touché ; Typora : par élément inline,
  préfixe de titre au focus du bloc.)
- **Éléments remplacés par un rendu** quand le curseur n'y est pas : image, case de tâche (cliquable), règle,
  formule, Mermaid, callout, inclusion `![[…]]`. Curseur dessus (ou clic sur « < / > ») → source éditable.
- **Tables** : grille éditable cellule par cellule (exception au flux de texte dans les deux logiciels).
- **Code** : texte coloré, fences visibles seulement au focus, sélection de langage.
- **Saisie Markdown directe** : taper `## ` fait un titre, `- [ ] ` une tâche, ```` ``` ```` un bloc de code ;
  Entrée continue la liste, Entrée sur item vide en sort, Tab/Maj+Tab indente.

## 2. Pourquoi l'architecture actuelle ne suffit pas

Un `egui::TextEdit` par bloc : la sélection **s'arrête au bord du bloc** (on bascule en sélection de blocs entiers),
et les marqueurs sont « cachés » en police de 0,5 pt, pas retirés du rendu. Un `TextEdit` par paragraphe
(approche Notion) aggraverait le problème. `TextEdit` ne sait ni remplacer une plage par un widget, ni masquer une
plage réellement.

## 3. Architecture cible : un moteur d'édition maison, modèle CodeMirror 6

Obsidian = CodeMirror 6 sur **le texte Markdown complet** + *décorations*. On reproduit ce modèle en egui.

```
 Markdown (source unique, rope)  ──parse incrémental──▶  arbre syntaxique (blocs + inline, offsets)
        ▲                                                         │
        │ transactions (insert/delete, undo)                      ▼
 Entrée clavier / IME / souris  ◀──── Vue ────  décorations calculées selon la sélection
                                       │        • Hide(range)          : syntaxe masquée (largeur 0, vraiment retirée)
                                       │        • Mark(range, style)   : gras, lien, code inline…
                                       │        • Line(line, style)    : taille de titre, barre de citation, retrait
                                       │        • Replace(range, Widget): case, image, règle, math, Mermaid, table
                                       ▼
                      layout par bloc (LayoutJob → Galley, cache) + widgets egui, virtualisé
```

### 3.1 Modèle (`md-core`)
- **Source = un seul texte** (rope, crate `ropey` ou `crop`) → round-trip trivialement exact (aucun reformatage).
- **Parse incrémental** : réutiliser `pulldown-cmark` `into_offset_iter`, re-parser seulement les blocs de
  premier niveau touchés par la modification (frontières de blocs = lignes vides / fences) ; produire un index
  de blocs + spans inline avec offsets. Le découpeur actuel en blocs devient cet index (plus de `merge_text`).
- **Sélection** : `Vec<Range>` en offsets de la source (multi-curseur possible plus tard), avec ancre/tête.
- **Transactions** : liste de changements `(range, texte)` + sélection avant/après ; undo/redo par inverses,
  groupage des frappes (existant à adapter). Tout passe par là : frappe, coller, case cochée, cellule de table.
- **Commandes Markdown** (pures, testables sans egui) : continuer/sortir de liste, indenter, basculer gras,
  convertir en titre N, déplacer des lignes, input rules. Beaucoup existent déjà dans `text.rs` (`handle_keys`,
  `toggle_wrap`, `move_lines`, `apply_format`) : à porter sur le modèle global.
- Index existants conservés : titres, numérotation, ancres, tâches, frontmatter, outline, wikilinks.

### 3.2 Vue (`egui-md`) — le cœur du travail
Remplace `TextEdit` par un widget maison `MdView` :
1. **Layout** : un `Galley` par bloc de premier niveau, construit depuis la source + décorations ; plage
   masquée = absente du `LayoutJob`. Table de correspondance **offset source ↔ position dans le galley**
   (segments), seule partie délicate. Cache par (bloc, hash du texte, plage révélée, largeur).
2. **Révélation** : un élément dont la plage croise la sélection est relayouté avec sa syntaxe visible (gris).
   Seuls 1 ou 2 blocs changent de layout quand le curseur bouge → coût faible.
3. **Widgets remplacés** : réservation d'un espace dans le galley (glyphe de largeur/hauteur voulues ou bloc
   entier), puis dessin du widget egui à cette position : `Checkbox`, image (redimensionnable), Mermaid, math,
   callout (titre + repli), règle, inclusion, `EmbedHost`. Les tables restent le widget grille existant.
4. **Curseur & sélection** : dessin du caret (clignotement), sélection multi-blocs peinte ; clic, double-clic
   (mot), triple-clic (paragraphe), glisser, Maj+clic, glisser hors écran = défilement auto.
5. **Clavier** : ←→ (en sautant les plages masquées), ↑↓ avec x désiré conservé à travers les blocs, mot
   (Alt/Ctrl), ligne (Cmd/Home/End), page, document ; Retour arrière/Suppr ; Entrée ; Tab.
6. **IME** : `Event::Ime` (preedit/commit) + `ctx.output_mut(|o| o.ime = …)` avec le rectangle du caret,
   comme le fait `TextEdit` ; texte de préédition affiché souligné. Indispensable (accents morts, AZERTY, CJK).
7. **Presse-papiers** : `Event::Copy/Cut/Paste` → Markdown source de la sélection ; coller HTML → Markdown (plus
   tard) ; coller une image → hook hôte.
8. **Défilement & virtualisation** : hauteurs de blocs en cache (existant), seuls les blocs visibles sont
   layoutés ; le caret reste visible après chaque commande.
9. **Accessibilité** : nœuds AccessKit par bloc (heading + niveau, list item, checkbox) et `TextInput` sur le
   document (rôle, valeur, sélection).

### 3.3 Ce qu'on réutilise
md-core (parse, frontmatter, outline, numérotation, inclusions et variables), coloration syntect/Gherkin,
Mermaid, images/SVG, panneau de propriétés, widget de table, `EmbedHost` / `WikiHost` / `PropertyHost`,
menu `/`, emojis, recherche (devient une recherche dans la source unique — plus simple), TOC flottante,
`show_static` (export PDF), virtualisation, tests kittest.

## 4. UI (parité Typora / Obsidian)
- Titres avec numérotation optionnelle peinte (fonction existante), repli de section par flèche au survol.
- Tâches : case réelle cliquable, item barré/grisé ; listes à puces/numérotées dessinées, retraits imbriqués.
- Liens : texte stylé, Cmd+clic ouvre ; wikilinks avec autocomplétion `[[`.
- Images : aperçu, redimensionnement à la souris (`![alt|400](…)`), coller/déposer.
- Callouts, citations, règles, Mermaid, math `$…$` / `$$…$$` (feature), notes de bas de page, surlignage `==`.
- Barre flottante de format sur sélection, menu `/`, menu contextuel (couper/copier/coller/format/insérer).
- Mode source (bascule globale, existant) ; mode lecture seule ; focus mode / typewriter (Typora) en option.

## 5. Phases

| # | Contenu | Critère de sortie |
|---|---|---|
| **0** | **Spike moteur** : texte de 3 paragraphes + titre + `**gras**` ; galley avec plages masquées, mapping offset↔position, caret, clic, ←→↑↓, frappe, Retour arrière, sélection multi-paragraphes, IME | validé à la main dans la démo (AZERTY, accents) |
| **1** | Modèle : transactions, undo, sélection, parse incrémental, commandes Markdown portées | tests + proptest (édition aléatoire ⇒ source = attendu) |
| **2** | Vue complète texte : titres, listes, tâches (case), citations, inline (gras, italique, code, liens, wikilinks), révélation au curseur, presse-papiers, virtualisation | démo utilisable au quotidien sur un vrai document |
| **3** | Widgets remplacés : image, règle, callout, code coloré, Mermaid, inclusions, `EmbedHost`, table (grille) | parité avec la version actuelle |
| **4** | Ergonomie : menu `/`, input rules, barre flottante, menu contextuel, recherche, repli, TOC, frontmatter | parité Typora/Obsidian sur la liste §1 |
| **5** | Perf (20 000 lignes ≤ 3 ms/frame en release), AccessKit, WASM, snapshots, README ; retrait de l'ancien `TextEdit` par bloc | tests verts, démo web à jour |

L'ancien éditeur reste fonctionnel jusqu'à la phase 3 (nouveau widget derrière `MarkdownEditor::set_engine` ou
module séparé), pour ne jamais casser la démo.

## État

- **Phase 0 — FAIT, validée** (prototype `egui-md/src/live`, démo `cargo run -p egui-md --example live`).
- **Phase 1 — FAIT** : modèle dans `md-core/src/live` (sans egui).
  - `Doc` : texte `String` (pas de rope : `replace_range` sur 1,4 Mo ≈ 45 µs, et pulldown-cmark / la mise en
    page veulent des `&str` contigus), sélection en octets, transactions `Vec<Change>`, historique par
    changements inverses avec regroupement (frappe, effacement, composition IME), proptest « tout annuler =
    texte d'origine ».
  - `syntax` : classification des lignes, `Structure` (une passe linéaire : types de lignes, blocs de code,
    numéros de listes, unités inline), éléments inline par pulldown-cmark avec cache par unité (seule l'unité
    modifiée est réanalysée).
  - `commands` : Entrée/retour arrière/Tab (multi-lignes)/cases/gras-italique/déplacements, testés sans egui.
  - Vue : galleys construits à la demande pour les seules lignes visibles, hauteurs mesurées en cache (estimées
    sinon) ; changement de sélection = remise en page des seules lignes concernées.
  - Mesures (release, 20 000 lignes / 1,4 Mo) : frame au repos ≈ 15 µs, flèche ≈ 0,2 ms, frappe ≈ 3 ms
    (`cargo test -p egui-md --release --test live perf -- --ignored --nocapture`).

- **Phase 2 — FAIT** : liens wiki `[[cible#section|alias]]` (cible absente atténuée via `set_wiki_exists`),
  surlignage `==…==`, liens suivis au Cmd/Ctrl+clic (`LiveOutput::link_clicked` / `wikilink_clicked`),
  numéros de section peints devant les titres (`set_heading_numbers`, jamais écrits dans le texte),
  **lecture seule** (`set_read_only` : pas de caret ni de syntaxe révélée, sélection + copie, clic simple sur
  les liens, cases figées) et **rendu statique pour l'export PDF** (`show_static(ui) -> StaticLayout` : tout le
  document, non virtualisé, syntaxe masquée, positions des titres et rectangles des liens — même contrat que
  l'ancien `MarkdownEditor::show_static`, utilisé par le crate `egui-md-pdf`), **Alt+↑ / Alt+↓** : déplace les
  lignes sélectionnées (une étape d'annulation, la sélection suit).

- **Phase 3 — FAIT (1re passe)** : blocs widgets détectés dans `Structure::widgets` (code, Mermaid, image seule
  sur sa ligne `![alt|400](src)`, inclusion `![[cible|taille]]`, table GFM, callout `> [!type]± titre`).
  Hors sélection, image / Mermaid / table / inclusion **remplacent** leurs lignes ; caret dedans : la source
  réapparaît, avec l'aperçu dessous (image, Mermaid, inclusion). Code coloré (syntect, `Highlighter` partagé)
  avec le langage en haut à droite ; callouts teintés (titre par défaut si vide, repliés `-` tant que le
  caret n'y est pas). Mermaid rendu en arrière-plan (synchrone dans `show_static`). Inclusions : notes
  Markdown (résolveur, section, garde anti-cycle, rendu statique imbriqué), images, formats de l'hôte
  (`EmbedHost`). Hauteurs des widgets mesurées et gardées en cache.
  **Tables éditées cellule par cellule** (clic → champ de la cellule ; Tab / Maj+Tab, Entrée, ↑↓, Échap ;
  Tab sur la dernière cellule ajoute une ligne ; clic droit : insérer / supprimer lignes et colonnes,
  alignement ; la table est réécrite en forme normalisée, frappes rapprochées = un pas d'annulation).
  Curseur « main » au survol des cases à cocher et des liens suivables.
  **Inclusions numérotées** : titres de la note incluse décalés sous le dernier titre ouvert, numérotation
  continuée (`set_numbering_start` / `numbering_end`, `Structure::numbering_before`), titres et liens des
  inclusions remontés dans `show_static` (signets du PDF). **Frontmatter** : bloc `---…---` en tête
  rendu par le panneau « Propriétés » (cœur `props::panel` partagé avec l'ancien éditeur, `PropertyHost`,
  `set_property_types`), chaque modification réécrit ses seules lignes ; caret dedans (Cmd+↑, ↑) : source
  YAML ; masqué dans `show_static`.
  Reste : repli des callouts au clic, images collées, variables `{nom}` du frontmatter dans les inclusions.

- **Remplacement de l'ancien moteur** (seul utilisateur : `../finder-rs`, mode lecture seule abandonné) —
  API utilisée par finder-rs portée : `show` (zone de défilement + sommaire flottant) / `show_flow`,
  `set_plain_link_click`, colonne (`set_max_width`, `set_default_width`, `set_align`, `set_wide_blocks`),
  débordement (`set_overflow`, `set_table_overflow`, `set_max_image_width`), `set_mermaid_theme`, sections
  repliables (`set_fold_sections`, `folded_headings` / `set_folded_headings`, `heading_count` ; chevrons et
  numéros dans la marge ; le caret qui entre dans une section repliée la déplie), `toc_items`,
  `set_floating_toc`, `set_wikilink_host` (existence + complétion `[[`). Reste : menu `/`, émojis,
  recherche Cmd+F, puis bascule de `MarkdownEditor` et mise à jour de finder-rs.

**TODO**
- Liens wiki dans Mermaid : `[[note#section|libellé]]` dans un nœud (ex. `A["[[Note]]"]` ou syntaxe
  `click A "[[Note]]"`) rendu comme libellé cliquable ; clic (Cmd+clic en édition) → `wikilink_clicked`,
  cible absente atténuée (`set_wiki_exists`). Piste : réécrire les wikilinks en libellés avant le rendu
  `mermaid-svg`, retrouver la boîte de chaque nœud dans le SVG produit pour la zone cliquable ; dans le PDF,
  les exposer dans `StaticLayout::links`.

**Exigence permanente** : tout nouveau widget (phase 3 : images, tables, callouts, Mermaid, code coloré,
inclusions…) doit aussi se rendre en lecture seule et dans `show_static` (export PDF : pas d'état d'édition,
pas de cadre de source, hauteur exacte).

## 6. Risques

| Risque | Parade |
|---|---|
| Moteur de texte maison = beaucoup de cas (mots, bidi, IME, graphèmes) | `unicode-segmentation` ; s'inspirer du code de `TextEdit` (egui) et de CodeMirror ; spike d'abord |
| Mapping source ↔ galley avec plages masquées et widgets | segments explicites `(src_range, galley_range)` ; tests unitaires dédiés |
| Coût du relayout | layout par bloc + cache ; seuls les blocs révélés/modifiés sont refaits |
| Tables dans un flux de texte | exception assumée (comme Obsidian) : la sélection traverse la table comme un bloc atomique |

## 7. Décisions à confirmer

| Sujet | Recommandation |
|---|---|
| Règle de révélation | **Obsidian** : syntaxe visible sur l'élément inline touché par la sélection + préfixe de bloc (`#`, `>`, `- `) sur la ligne du curseur |
| Ancien moteur | conservé jusqu'à parité, puis supprimé |
| Numéros de titres | peints, jamais écrits dans le fichier |

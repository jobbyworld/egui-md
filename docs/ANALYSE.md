# egui-md — Widget Markdown d'édition inline pour egui

Objectif : un widget egui réutilisable, mode « rendu » éditable (WYSIWYG hybride à la Typora),
avec les extras Obsidian (frontmatter, admonitions, callouts…).

## 1. Fonctionnalités détaillées

Priorité : **P0** = MVP, **P1** = v1, **P2** = confort / plus tard.

### 1.1 Cœur Markdown (CommonMark + GFM)
| Fonction | Prio | Notes |
|---|---|---|
| Titres H1–H6 (ATX, setext en lecture) | P0 | |
| Paragraphes, sauts de ligne durs/doux | P0 | |
| Gras, italique, barré, code inline | P0 | |
| Liens (inline, référence, autolink), ouverture Ctrl/Cmd+clic | P0 | |
| Images (png/jpg/gif/svg/webp, locales + URL), redimensionnement | P1 | |
| Listes à puces / numérotées / imbriquées, Tab / Shift+Tab | P0 | |
| Listes de tâches `- [ ]` cliquables | P0 | |
| Citations `>` imbriquées | P0 | |
| Règle horizontale | P0 | |
| Tableaux GFM : édition cellule, ajout/suppr. ligne/colonne, alignement | P1 | |
| Notes de bas de page | P1 | |
| Échappements, entités HTML, HTML inline basique | P1 | |
| Maths `$…$` / `$$…$$` (LaTeX) | P2 | |
| Surlignage `==x==`, sub/sup, emoji `:smile:` | P2 | |

### 1.2 Édition inline (mode rendu, façon Typora)
| Fonction | Prio |
|---|---|
| Édition directement dans le rendu ; la syntaxe brute apparaît seulement dans le bloc/span où se trouve le curseur | P0 |
| Curseur, sélection (souris, clavier, multi-blocs), copier/couper/coller | P0 |
| Undo/redo global (granularité par frappe groupée) | P0 |
| Raccourcis : Ctrl+B/I/K/E, Ctrl+1..6, Ctrl+Shift+7/8/9 (listes/citation) | P0 |
| Markdown shortcuts à la frappe (`# `, `- `, `> `, ``` ``` ``, `**x**`) | P0 |
| Entrée / Backspace contextuels (continuer liste, sortir d'un bloc vide) | P0 |
| Coller HTML → Markdown, coller image (sauvegarde fichier + lien) | P1 |
| Glisser-déposer de fichiers/images, de blocs | P1 |
| Barre flottante de formatage sur sélection | P1 |
| Menu slash `/` (insertion de blocs) | P1 |
| Rechercher / remplacer (avec regex), surbrillance des résultats | P1 |
| Basculer vers le mode source (texte brut) et split source/rendu | P1 |
| Correcteur orthographique | P2 |
| Mode focus / machine à écrire | P2 |

### 1.3 Blocs de code
| Fonction | Prio |
|---|---|
| Blocs fencés avec langage, police monospace, fond distinct | P0 |
| Coloration syntaxique (syntect ou tree-sitter) | P0 |
| Édition in-place, indentation auto, Tab | P0 |
| Bouton copier, sélecteur de langage, numéros de ligne | P1 |
| Blocs indentés (4 espaces) en lecture | P1 |

### 1.4 Diagrammes (Typora / Mermaid)
| Fonction | Prio |
|---|---|
| Bloc ```` ```mermaid ```` : rendu du diagramme, clic → édition de la source avec aperçu live | P0 |
| Gestion d'erreur de syntaxe (message, dernier rendu valide conservé) | P0 |
| Cache de rendu (hash du source + thème) et rendu asynchrone | P0 |
| Thème clair/sombre synchronisé, export SVG/PNG | P1 |
| Autres : PlantUML, graphviz, flowchart.js, sequence | P2 |

### 1.5 Table des matières (TOC)
| Fonction | Prio |
|---|---|
| Extraction des titres → panneau latéral (widget séparé réutilisable) | P0 |
| Clic → scroll vers le titre ; surbrillance du titre courant au scroll | P0 |
| Bloc `[TOC]` / `[[toc]]` rendu inline dans le document | P1 |
| Repli/dépli des sections (folding) ; réorganisation par drag des titres | P2 |

### 1.6 Frontmatter (Obsidian « Properties »)
| Fonction | Prio |
|---|---|
| Détection et parsing YAML en tête de document (`---`) | P0 |
| Rendu en panneau « Propriétés » repliable, au-dessus du document | P0 |
| Édition typée : texte, nombre, booléen, date, datetime, liste/tags, liens | P1 |
| Ajout/suppression/renommage de clés, ordre conservé | P1 |
| Round-trip fidèle (commentaires et ordre YAML préservés autant que possible) | P1 |
| Support TOML (`+++`) et JSON | P2 |
| Autocomplétion de clés/valeurs à partir d'un schéma ou du vault | P2 |

### 1.7 Admonitions / Callouts
| Fonction | Prio |
|---|---|
| Syntaxe Obsidian `> [!note] Titre` (+ `-` / `+` repliable) | P0 |
| Types : note, info, tip, warning, danger, bug, example, quote, success, question, failure… + alias | P0 |
| Icône, couleur, titre éditable, contenu Markdown imbriqué | P0 |
| Repli/dépli interactif | P1 |
| Syntaxe alternative `!!! note` (MkDocs) / `:::note` (Docusaurus) | P2 |
| Types personnalisés (config : nom, icône, couleur) | P1 |

### 1.8 Extras Obsidian / Typora
| Fonction | Prio |
|---|---|
| Wikilinks `[[page]]`, `[[page\|alias]]`, `[[page#titre]]` + navigation (callback hôte) | P1 |
| Autocomplétion de wikilinks (fournisseur injecté par l'hôte) | P1 |
| Embeds `![[note]]`, `![[image.png]]` | P2 |
| Tags `#tag`, commentaires `%%…%%` | P2 |
| Liens de références, ancres de blocs `^id` | P2 |
| Export : HTML, PDF (cf. skill md-to-pdf), copie en HTML riche | P2 |

### 1.9 Intégration egui (non fonctionnel)
- API : `MarkdownEditor::new(&mut String / &mut Document).show(ui)` ; réponse avec `changed()`, curseur, titres, liens cliquables.
- Thème : dérivé de `egui::Style`, override possible (polices, tailles, couleurs callouts).
- **IME** (accents, CJK), clavier AZERTY, accessibilité (AccessKit).
- Performance : parsing incrémental, rendu par blocs virtualisé (documents > 10 000 lignes), cache de layout.
- Hôte injectable via traits : résolution d'images/liens, wikilinks, ouverture d'URL, presse-papiers.
- WASM compatible (eframe web) ; features Cargo pour alléger (mermaid, syntect, math).
- Tests : snapshots (egui_kittest), tests de round-trip Markdown→Doc→Markdown.

## 2. Crates existantes (recherche web — versions à vérifier sur crates.io)

### 2.1 Widgets egui Markdown
| Crate | Rôle | Verdict |
|---|---|---|
| [egui_commonmark](https://github.com/lampsitter/egui_commonmark) (~0.22/0.23) | **Viewer** CommonMark/GFM, backends pulldown-cmark ou comrak, syntect optionnel, images | Lecture seule. Référence pour le rendu des blocs, mais pas d'édition. |
| [egui_commonmark_extended](https://docs.rs/egui_commonmark_extended) | Fork : line-height, position des titres (TOC), features mermaid/svg_text | À étudier pour TOC + mermaid. Fork → pérennité incertaine. |
| [egui_markdown](https://docs.rs/egui_markdown) 0.1.0 | Parse → tokens → un seul widget interactif | Lecture seule, démo avec `TextEdit` séparé. Intéressant pour l'approche « un seul galley ». |
| [Ferrite](https://github.com/OlaProeis/Ferrite) | **Application** egui, édition avec *live preview* (source + aperçu) | Pas d'édition dans le rendu (correction : non WYSIWYG inline). Utile seulement pour l'infra egui (menus, recherche, thèmes). |
| [mdmdview](https://github.com/0x4D44/mdmdview) (MIT) | Viewer egui/eframe : pulldown-cmark, syntect, tables, images, mermaid via mermaid.js dans QuickJS embarqué (hors ligne) ; mode source éditable (Ctrl+R / Ctrl+E) | Pas d'édition dans le rendu ; TOC, frontmatter, admonitions non mentionnés. Référence pour l'intégration mermaid (approche QuickJS, fidélité maximale). À builder pour tester. |

**Constat : aucune crate egui n'offre d'édition Markdown inline réutilisable.** C'est le vide que comble ce projet.

### 2.2 Parsing Markdown
| Crate | + | − |
|---|---|---|
| **pulldown-cmark** | Rapide, léger, pull-parser avec **offsets source** (`into_offset_iter`) ; extensions GFM, footnotes, tables, math, metadata blocks | Pas d'AST ; pas de wikilinks/callouts natifs (récents : `ENABLE_WIKILINKS`, `ENABLE_GFM`/blockquote tags — à vérifier selon la version) |
| **comrak** | AST complet (arena), GFM strict, **wikilinks, alerts, frontmatter, math, spoiler** intégrés, formatter CommonMark (round-trip) | Plus lourd, AST à arène peu pratique en mutation |
| markdown-rs (`markdown`) | mdast, positions, extensions MDX/frontmatter/math | Moins utilisé en egui |
| tree-sitter-md | Incrémental, tolérant aux erreurs | Dépendance C ; gros investissement |

→ **Recommandation** : modèle de document **maison** (arbre de blocs + spans avec offsets source), alimenté par pulldown-cmark ou comrak pour le parsing, et sérialisé par notre propre writer pour garantir le round-trip sans reformatage.

### 2.3 Sous-systèmes
| Besoin | Crate candidate | Remarque |
|---|---|---|
| Frontmatter YAML | `serde_yaml_ng` / `serde_norway` (serde_yaml archivé) ; `yaml-rust2` ; `gray_matter` (extraction) | Pour préserver commentaires/ordre : édition textuelle ciblée, ou `saphyr` (YAML 1.2, fork actif de yaml-rust2) |
| Coloration code | `syntect` (pur Rust via `fancy-regex`, thèmes TextMate) ; `egui_extras::syntax_highlighting` (déjà en egui) ; `tree-sitter-highlight` | Commencer par syntect |
| Mermaid | [mermaid-rs-renderer](https://github.com/1jehuang/mermaid-rs-renderer) (SVG, pur Rust) ; [merman](https://docs.rs/crate/merman/latest) (parité Mermaid, exemple egui) ; `flowmaid` ; `ariel-rs` ; `ferrigura` | Jeunes, couverture partielle des types de diagrammes → prévoir fallback (bloc de code) |
| SVG → texture | `resvg` + `usvg` + `tiny-skia`, ou `egui_extras` (loader SVG) | `resvg` pour polices/texte fiables |
| Images | `egui_extras` image loaders, `image` | |
| Édition de texte de base | `egui::TextEdit` (galley, IME, curseur) ; `egui::text::LayoutJob` | Voir §3 |
| Rope / undo | `ropey`, `im` / historique maison | `ropey` pour gros documents |
| Maths | `pulldown-latex`, `latex2mathml`, `ratex`… | P2, à évaluer |
| Presse-papiers HTML→MD | `htmd`, `html2md` | P1 |
| Tests UI | `egui_kittest` | |
| Éditeur de code embarqué | `egui_code_editor` (non vérifié), `TextEdit` + layouter syntect | Un `TextEdit` multiligne avec `layouter` suffit pour les blocs de code |

## 3. Choix d'architecture clé (à trancher)

**La vraie difficulté** : `egui::TextEdit` édite *une* chaîne dans *un* widget ; le document est une suite de blocs hétérogènes (titres, tableaux, callouts, diagrammes). Trois approches :

| Approche | Principe | + | − |
|---|---|---|---|
| **A. Un `TextEdit` par bloc** | Chaque bloc = widget ; focus géré entre blocs ; syntaxe affichée si focus | Simple, IME/curseur/sélection natifs, bon pour tableaux/callouts/mermaid | Sélection **multi-blocs** et navigation clavier inter-blocs à réimplémenter ; coût par bloc |
| **B. Un seul `TextEdit` source + `layouter`** | Texte source unique, mise en forme dynamique (masquer `**`, titres plus gros) | Sélection/undo/IME gratuits, très peu de code | Pas de vrais widgets (tableaux, images, mermaid) ; hauteurs de ligne variables fragiles |
| **C. Moteur maison** | Document modèle + galleys egui + curseur/sélection/IME propres | Contrôle total, qualité Typora | Gros effort (IME, accessibilité, sélection) |

→ **Recommandation : A, avec un modèle de document unique et une couche de sélection/curseur globale** (hybride) ; démarrer en A pour livrer un MVP, isoler `Document`/`Command` (undo) du rendu pour pouvoir évoluer vers C.

## 3 bis. Architecture retenue : arbre de blocs (proposition de l'utilisateur)

Constat : mdmdview est un viewer pur (mode source brut mis à part) → il ne sert que de référence de rendu (mermaid/QuickJS, syntect, images). Aucune crate existante n'offre l'édition dans le rendu.

### Principe
Le Markdown est découpé en **blocs** ; un widget egui par type de bloc ; navigation clavier entre blocs ; la sélection qui sort d'un bloc devient une **sélection de blocs entiers**.

### Types de blocs
| Bloc | Contenu | Widget |
|---|---|---|
| `Text` | plus grande plage possible de Markdown « pur » (titres, paragraphes, listes, citations simples, hr) | éditeur de texte riche : un seul `TextEdit` + `layouter` (styles, tailles de titres), marqueurs `**`, `#`… atténués hors du curseur |
| `Code` | fence + langage | `TextEdit` monospace + syntect |
| `Table` | table GFM | grille de cellules éditables |
| `Mermaid` (et autres diagrammes) | source | rendu (SVG→texture) ; Entrée → édition de la source |
| `Image` | `![alt](src)` | image + légende/alt |
| `Include` | `![[note]]` / inclusion de fichier MD | sous-arbre de blocs d'un autre document (garde anti-cycle) |
| `Frontmatter` | YAML | panneau de propriétés typées |
| `Callout` / `Container` | admonition, citation ou item de liste contenant un bloc non-texte | conteneur avec **sous-blocs** |
| `Toc`, `Math`, `Html`… | | widgets dédiés |

### Nœud de l'arbre
`Block { id, kind, source: String (texte Markdown d'origine), range, parent, children, depth, heading_path, section_number, state (cache de parse/layout/hauteur) }`
→ `heading_path` / `section_number` alimentent TOC, numérotation, liens d'ancre, repli par section.

### Choix structurants
1. **Source de vérité = texte Markdown par bloc.** Sérialisation = concaténation des blocs → round-trip sans reformatage (diffs git propres). Un bloc édité n'est reparsé que lui-même ; s'il change de nature (on tape ```` ``` ````), il est re-découpé localement.
2. **Approche hybride** : A entre les blocs (un widget par bloc), B à l'intérieur d'un bloc `Text` (un seul `TextEdit` stylé). Cela évite d'avoir un widget par paragraphe et permet la sélection partielle sur tout le texte contigu.
3. **Deux modes d'interaction** : *curseur dans un bloc* (le widget gère caret/IME/sélection) ; *sélection de blocs* (couche globale : ensemble d'ids). Shift+↑/↓ au bord d'un bloc, ou glisser hors du bloc, bascule en sélection de blocs ; copier = sources concaténées ; Suppr / glisser / coller opèrent sur les blocs.
4. **Navigation** : ↑/↓ à la première/dernière ligne visuelle d'un bloc `Text` passe au bloc voisin ; blocs atomiques (table, mermaid, image) : focus = bloc sélectionné, Entrée = éditer, Échap = sortir.
5. **Undo/redo global** (pile de commandes sur l'arbre) ; undo natif des `TextEdit` désactivé.
6. **Virtualisation** naturelle par bloc (hauteurs en cache).

### Tâches (`- [ ]` / `- [x]`) avec case à cocher cliquable
- Reste dans le bloc `Text` (pas de sous-bloc) : le marqueur `[ ]`/`[x]` fait toujours 3 caractères, donc la correspondance curseur ↔ galley n'est pas affectée.
- Rendu : le marqueur est masqué (police minuscule/transparente) et une case est **peinte par-dessus** à la position donnée par `galley.pos_from_cursor` ; une zone `ui.interact` au même endroit capte le clic.
- Clic = on remplace `[ ]` ↔ `[x]` dans le texte source du bloc (une seule commande d'undo, `changed()` émis) ; le texte de l'item coché est grisé/barré.
- Clavier : Ctrl/Cmd+Entrée bascule la tâche sous le curseur ; Entrée en fin d'item crée `- [ ] ` ; Entrée sur item vide sort de la liste ; Tab/Shift+Tab pour l'imbrication.
- Option : tâches imbriquées (case parente cochée automatiquement quand tous les enfants le sont), états Obsidian personnalisés `[-]`, `[/]`, `[>]` (P2), compteur « 3/5 » sur l'item parent.
- Doit fonctionner aussi dans les `Callout`/`Container` (même widget `Text` en sous-bloc) et en lecture seule (hôte peut désactiver la bascule).

### Points durs à prototyper en premier
- Hit-test fiable des cases quand le texte est replié sur plusieurs lignes ou le bloc défile.
- **Masquer les marqueurs dans un `TextEdit` à layouter** : retirer des caractères casse la correspondance curseur ↔ galley ; piste : les garder mais en police minuscule/transparente (largeur ≈ 0). À valider.
- Lire dans le galley si le curseur est sur la première/dernière ligne visuelle (navigation inter-blocs).
- Listes/citations contenant du code, des tables ou des images : règle de promotion en `Container` (ex. item de liste avec bloc de code).
- Focus et IME lors du passage d'un widget à l'autre (immediate mode : un seul widget possède le focus).
- Sélection de blocs + sélection de texte ne doivent jamais coexister (états exclusifs).

## 4. Découpage en crates proposé
```
egui-md/
  md-core      # modèle de doc, parsing, sérialisation, commandes/undo (sans egui)
  md-ext       # frontmatter, callouts, wikilinks, toc (sans egui)
  egui-md      # widget MarkdownEditor, rendu, interactions
  egui-md-mermaid / -syntect / -math   # features optionnelles
  examples/    # app de démo (eframe)
```
`md-core` sans egui → testable, réutilisable (CLI, autres GUI).

## 5. Risques
1. IME / sélection multi-blocs / scroll dans egui (immediate mode) : prototyper tôt.
2. Round-trip sans altérer le source de l'utilisateur (diffs propres dans git).
3. Maturité des moteurs mermaid Rust (couverture partielle) → fallback + option WebView/JS.
4. Performance sur gros fichiers (virtualisation des blocs).
5. Licences du code de référence (Ferrite, etc.).

## 6. Prochaine étape
Valider §3 (approche A/B/C) et les priorités P0/P1, puis établir le plan : spike d'édition (2 semaines max) → md-core → rendu lecture → édition blocs → extras (frontmatter, callouts, mermaid, TOC).

---
Sources : docs.rs/egui_commonmark, docs.rs/egui_markdown, github.com/OlaProeis/Ferrite, github.com/1jehuang/mermaid-rs-renderer, docs.rs/merman, github.com/lampsitter/egui_commonmark (Backends.md), github.com/philomena-dev/comrak. Les versions et fonctionnalités exactes (surtout pulldown-cmark wikilinks/alerts, saphyr, outils de maths) sont issues de ma connaissance et restent à vérifier avant décision.

## 7. Référence locale : pyegui (frontmatter)

`/Volumes/ImacData/Github/pyegui` (crate `pyegui-core`, egui 0.37, licence MIT — vérifier le copyright avant réutilisation) contient déjà l'édition de frontmatter à la Obsidian :
- `core/src/frontmatter.rs` (978 l., 22 tests) : `split`, `read` (yaml-rust2, **une clé à la fois**, une clé invalide ne cache pas les autres), `apply(text, &[Edit])` avec `Edit::{Set, Remove, Rename}` qui **réécrit uniquement les lignes de la clé** (commentaires, ordre, CRLF/LF et corps conservés octet pour octet), `Value` (Empty/Text/Number/Bool/Date/DateTime/List/Other), styles de liste block/flow, `PropType` + `types.json` du vault (`.obsidian/types.json`), `convert`.
- `core/src/note_properties.rs` (710 l.) : bloc « Propriétés » repliable (`NotePropertiesState`, `note_properties`) → renvoie des `NoteChange` que l'appelant applique via `apply` ; s'appuie sur `property_set.rs` (éditeurs par type : texte, nombre, case, date, tags, listes).
- Aussi : `embed.rs` (`![[…]]`, `VaultIndex`, sections/blocs, anti-cycle, lecture seule), `note_view.rs` (corps avec embeds en boîtes), dépendances `egui_commonmark`, `mermaid-svg`.

Même philosophie que md-core (édition textuelle ciblée, round-trip exact). Le bloc `Frontmatter` d'egui-md peut déléguer à ce module : `Block::source` → `read` → widget → `Edit` → `apply` → `set_source`.

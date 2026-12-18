---
titre: Propriétés (frontmatter)
auteur: Joachim
description: Un panneau typé au-dessus de la note
version: 3
note: 4.5
brouillon: true
publie: false
date: 2026-12-18
modifie: 2026-12-18T14:30:00
tags: [egui, markdown, propriétés]
liens: [exemple, démo, test]
---

# Propriétés

Le bloc YAML en tête de fichier (entre deux lignes `---`) s'affiche comme un panneau **Propriétés** typé :

| Type | Exemple ci-dessus | Éditeur |
|:--|:--|:--|
| Texte | `titre`, `auteur` | champ de texte |
| Nombre | `version`, `note` | champ numérique |
| Case à cocher | `brouillon`, `publie` | case |
| Date | `date` | sélecteur de date (bouton « aujourd'hui ») |
| Date et heure | `modifie` | date et heure |
| Étiquettes | `tags` | puces avec suppression, `#` retiré |
| Liste | `liens` | liste de textes |

Placez le caret dans le panneau : la **source YAML** réapparaît. Selon la feuille de style, le panneau est une liste de lignes ou une grille repliable avec icône du type.

Le texte du fichier n'est jamais reformaté : seule la valeur modifiée change.

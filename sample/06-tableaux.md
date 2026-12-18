# Tableaux

Clic dans une cellule pour l'éditer ; `Tab` / `Entrée` passent à la cellule suivante ; **clic droit** : insérer ou supprimer des lignes et des colonnes, changer l'alignement.

## Alignements

| Gauche | Centré | Droite |
|:--|:-:|--:|
| a | b | 1 |
| ccc | ddd | 22 |
| eeeee | fffff | 333 |

## Cellules riches

| Format | Exemple | Note |
|:--|:--|:--|
| gras | **texte** | `**texte**` |
| italique | *texte* | `*texte*` |
| code | `let x = 1;` | `` `code` `` |
| barré | ~~texte~~ | `~~texte~~` |
| surligné | ==texte== | `==texte==` |
| lien | [egui](https://github.com/emilk/egui) | Cmd/Ctrl+clic |
| lien wiki | [[00-index]] | cliquable aussi |
| émoji | :rocket: :tada: | `:nom:` |

## Large

| Colonne 1 | Colonne 2 | Colonne 3 | Colonne 4 | Colonne 5 | Colonne 6 | Colonne 7 |
|---|---|---|---|---|---|---|
| Un texte assez long pour forcer la largeur | Un autre texte assez long | Encore du texte | 4 | 5 | 6 | 7 |
| a | b | c | d | e | f | g |

Un tableau trop large défile horizontalement (`set_table_overflow`).

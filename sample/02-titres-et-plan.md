# Titres, plan et sommaires

Les titres vont de `#` à `######`. Les numéros de section (marge), le repli des sections (chevron) et le sommaire flottant se règlent dans les paramètres de l'application.

[TOC]

## Niveaux de titres

### Titre de niveau 3

#### Titre de niveau 4

##### Titre de niveau 5

###### Titre de niveau 6

## Sommaires `[TOC]`

Un `[TOC]` seul liste tous les titres du document (c'est celui du dessus). Ses options :

Seulement deux niveaux — `[TOC niveaux=2]` :

[TOC niveaux=2]

## Un chapitre

Le sommaire **local** ne liste que les sous-titres de la section qui le contient — `[TOC local niveaux=2]` :

[TOC local niveaux=2]

### Premier sous-chapitre

Du texte.

#### Un détail

Encore du texte.

### Deuxième sous-chapitre

Du texte.

## Sections repliables

Avec le repli activé, un chevron à côté du titre masque tout ce qui le suit jusqu'au titre suivant de même niveau ou supérieur. Essayez sur « Un chapitre ».

## Numérotation

Avec les numéros activés, chaque titre reçoit son numéro dans la marge (1, 1.1, 1.2…) sans modifier le fichier. Une note **incluse** continue la numérotation (voir [[08-inclusions]]).

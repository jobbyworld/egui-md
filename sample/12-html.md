# HTML dans une note

egui-md dessine lui-même les balises HTML les plus courantes des notes (Obsidian, GitHub), sans moteur web. Les autres restent du texte. Placez le caret sur une ligne : ses balises réapparaissent.

## Dans le texte

Du <b>gras</b>, de l'<i>italique</i>, du <u>souligné</u>, du <s>barré</s>, du <mark>surligné</mark> et du <code>code</code>.

Raccourci : <kbd>Cmd</kbd> + <kbd>Maj</kbd> + <kbd>P</kbd>. Formules : H<sub>2</sub>O, E = mc<sup>2</sup>.

Des couleurs : <span style="color: red">rouge</span>, <span style="color:#2e7d32">vert</span>, <font color="blue">bleu</font>. Un <a href="https://github.com/emilk/egui">lien HTML</a>.

Un retour à la ligne<br>sans changer de paragraphe.<!-- ce commentaire est caché -->

| Étape | Détail |
|---|---|
| 1 | Première ligne<br>deuxième ligne |
| 2 | <b>gras</b> et <kbd>Tab</kbd> |

## En bloc

<div align="center">

### Un titre centré

Un paragraphe centré, comme dans le README d'un projet GitHub.

<img src="images/logo.svg" width="96" alt="Logo">

</div>

<hr>

<details>
<summary>Cliquer pour déplier</summary>

Le contenu replié : du **Markdown** ordinaire, des listes…

- un
- deux

</details>

<details open>
<summary>Ouvert d'emblée</summary>

Avec `open`, le bloc est déplié à l'ouverture.

</details>

Une <x-inconnue>balise inconnue</x-inconnue> reste visible telle quelle.

---
titre: Guide complet du moteur de rendu
tags: [test, sommaire, niveaux]
brouillon: true
---

# Guide complet du moteur de rendu

[TOC niveaux=2]

Ce document sert à tester le sommaire flottant sur cinq niveaux de titres. Chaque partie contient assez de texte pour que le défilement change le titre actif.

## Introduction

Le moteur affiche du Markdown en direct : la source d'une ligne n'apparaît que lorsque le curseur s'y trouve. Le reste du document est rendu comme une page finie.

### Objectifs

Le moteur doit rester rapide sur de longs documents, garder la position du curseur stable et ne jamais perdre le texte saisi.

#### Rapidité

La mise en page se fait ligne par ligne. Une ligne qui n'a pas changé garde sa hauteur mesurée, ce qui évite de tout recalculer à chaque frappe.

##### Mesure des lignes

Chaque ligne est mesurée une fois, puis estimée tant qu'elle n'est pas visible. L'estimation est corrigée dès que la ligne entre à l'écran.

##### Cache des images

Les images et les diagrammes sont rendus une seule fois, puis gardés en mémoire avec leur clé.

#### Stabilité

Le curseur reste à la même place lorsqu'un widget change de hauteur au-dessus de lui.

##### Ancrage du défilement

Le défilement est ancré sur la première ligne visible, et non sur un nombre de pixels.

### Public visé

Ce guide s'adresse aux personnes qui intègrent le moteur dans une application, et à celles qui veulent comprendre son fonctionnement.

## Installation

L'installation se fait avec Cargo. Le crate n'a pas de dépendance système.

### Prérequis

Il faut Rust 1.85 ou plus récent.

#### Sur macOS

Les outils en ligne de commande de Xcode suffisent.

##### Vérifier la version

```bash
rustc --version
cargo --version
```

#### Sur Linux

Il faut les bibliothèques de fenêtrage habituelles d'egui.

##### Debian et Ubuntu

```bash
sudo apt install libxkbcommon-dev libgtk-3-dev
```

##### Fedora

```bash
sudo dnf install libxkbcommon-devel gtk3-devel
```

### Ajouter le crate

```toml
[dependencies]
egui-md = { path = "../egui-md" }
```

## Utilisation

Dans ce chapitre :

[TOC local]

### Afficher un document

```rust
let mut editor = MarkdownEditor::default();
editor.show(ui, &mut texte);
```

#### Mode lecture seule

Le mode lecture seule affiche le document sans curseur et sans boutons d'édition.

##### Liens

Un clic sur un lien renvoie l'adresse à l'application, qui décide de l'ouvrir.

##### Sélection

Le texte reste sélectionnable pour être copié.

#### Mode statique

Le mode statique sert à l'export PDF et aux pages d'aide.

### Les widgets

| Widget | Source | Rendu |
|---|---|---|
| Tableau | lignes `\|` | grille éditable |
| Mermaid | bloc ```` ```mermaid ```` | diagramme |
| Image | `![](chemin)` | image |
| Propriétés | `---` en tête | panneau |

#### Tableaux

Les tableaux s'éditent cellule par cellule.

##### Ajouter une colonne

Un clic sur le bord droit ajoute une colonne.

##### Trier une colonne

Un clic sur l'en-tête trie les lignes.

#### Diagrammes

```mermaid
graph TD
  A[Source] --> B[Analyse]
  B --> C[Mise en page]
  C --> D[Rendu]
  C --> E[Export PDF]
```

##### Agrandir

Le bouton « Agrandir le diagramme » ouvre le diagramme en grand.

##### Voir la source

Le bouton `</>` place le curseur dans le bloc.

## Personnalisation

### Thème

Les couleurs viennent du thème d'egui : fond, texte, liens et bordures.

#### Mode sombre

Le fond des blocs est plus proche du fond de la page en mode sombre.

#### Mode clair

Les bordures sont plus marquées en mode clair.

### Polices

#### Police du texte

La police du texte suit celle de l'application.

#### Police du code

##### Taille

Le code est un peu plus petit que le texte.

##### Ligatures

Les ligatures ne sont pas activées.

## Annexes

[TOC local niveaux=1]

### Raccourcis clavier

| Raccourci | Action |
|---|---|
| ⌘B | gras |
| ⌘I | italique |
| ⌘K | lien |

### Questions fréquentes

#### Le sommaire n'apparaît pas

Il faut au moins deux titres dans le document.

#### Le diagramme ne s'affiche pas

##### Erreur de syntaxe

Le bloc affiche alors sa source avec le message d'erreur.

##### Type de diagramme non pris en charge

Seuls certains types de diagrammes Mermaid sont rendus.

### Historique

> [!note] Version
> Ce document de test a été écrit le 13 décembre 2026.

## Conclusion

Fin du document. Le dernier titre doit devenir actif quand on arrive en bas de la page.

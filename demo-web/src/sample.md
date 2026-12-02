---
title: Démo
tags: [Rust, egui]
status: en cours
due: 2025-03-01
rating: 3
done: false
owner: alice
parcours: debutant
# commentaire conservé
meta:
  k: v
---

# egui-md

[TOC]

Édition **directement** dans le *rendu*. Lien : [egui](https://egui.rs) (Cmd+clic).

## Tâches

- [ ] première tâche
- [x] tâche **faite**
  - [ ] sous-tâche

> Une citation
> sur deux lignes

---

## Callouts

> [!warning] Attention
> Un callout avec du **texte** et du code :
>
> ```rust
> let x = 1;
> ```

> [!tip]- Repliable (clic sur la flèche)
> Contenu caché au départ.

- une liste avec du code

  ```py
  print("dans un item")
  ```

- [ ] item tâche

## Table

| Nom | Rôle | Statut |
|:----|:----:|-------:|
| md-core | modèle | ok |
| egui-md | widget | en cours |

## Parcours

Contenu selon la propriété `parcours` (changez-la dans les propriétés) :

![[parcours#{parcours}]]

## Wikilinks

Voir [[Accueil]], [[note-incluse#Section B|la section B]] et [[note-fantôme]] (orphelin, en orange). Tapez `[[` pour l'autocomplétion ; Cmd+clic pour suivre.

## Image

![logo](bytes://logo.svg)

## Mermaid

```mermaid
graph TD
    A[Texte] --> B{Bloc ?}
    B -->|code| C[Code]
    B -->|table| D[Table]
    B -->|diagramme| E[Mermaid]
```

## Inclusion

![[parcours#expert]]

## Code

```gherkin
Feature: Panier
  Scenario: Ajout
    Given un panier vide
    When j'ajoute "2" articles
    Then le total est <total>
```

Fin.

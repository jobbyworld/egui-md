---
titre: Dossier d'exemples egui-md
auteur: Joachim
version: 1
brouillon: false
date: 2026-12-18
tags: [egui, markdown, exemples]
statut: [exemple, démo]
---

# Dossier d'exemples

Ce dossier illustre **toutes les possibilités de l'éditeur**. Ouvrez-le avec l'application (`cargo run -p egui-md-app sample/00-index.md`) : chaque note présente une famille de fonctions, à lire *et* à modifier. Les liens ci-dessous sont des liens wiki : **Cmd/Ctrl + clic** pour les suivre.

[TOC niveaux=2]

## Les notes

| Note | Contenu |
|:--|:--|
| [[01-texte]] | gras, italique, barré, surligné, code, liens, émojis |
| [[02-titres-et-plan]] | titres, numéros, repli, sommaires `[TOC]` |
| [[03-listes]] | puces, numéros, tâches, imbrication |
| [[04-callouts]] | les 13 types d'admonitions, repliables |
| [[05-code]] | coloration de plusieurs langages |
| [[06-tableaux]] | grille, alignement, cellules riches |
| [[07-images-et-schemas]] | images, Mermaid, SVG cliquable |
| [[08-inclusions]] | `![[note]]`, `![[note#section]]` |
| [[09-taches-obsidian]] | états, dates, récurrences, mentions, blocs filtrés |
| [[10-proprietes]] | le panneau « Propriétés » du frontmatter |
| [[11-saisie-et-raccourcis]] | menu `/`, émojis, raccourcis, recherche |
| [[12-html]] | les balises HTML courantes : texte, `<details>`, centrage, images |

> [!tip] Astuce
> Placez le caret dans un bloc (callout, tableau, image, frontmatter…) : sa **syntaxe Markdown réapparaît**. Dès que vous en sortez, le widget revient. Le fichier enregistré est exactement le texte tapé.

---

Un lien vers une note qui n'existe pas apparaît atténué : [[note-fantôme]].

---
titre: Démo WYSIWYG
tags: [egui, markdown]
brouillon: true
---

# Prototype WYSIWYG

Un **seul flux de texte** : la sélection traverse les paragraphes, les titres et les listes. La syntaxe *disparaît* sauf là où est le curseur : `code`, ~~barré~~, ==surligné==, [un lien](https://example.com) et un lien wiki [[Autre note#Section|vers une autre note]] (Cmd+clic pour les suivre).

## Listes et tâches

- premier point
- second point avec du **gras**
    - imbriqué
1. un
2. deux
- [ ] tâche à faire (clic sur la case)
- [x] tâche faite

> Une citation sur
> deux lignes, avec *style*.

---

### Code

```rust
fn main() {
    println!("bonjour");
}
```

## Widgets

> [!tip] Callout
> Le caret dans le callout fait réapparaître `> [!tip]`.

| Format | Rendu | Note |
|:--|:-:|--:|
| **gras** | oui | 1 |
| `code` | oui | 22 |

```mermaid
graph LR
  Source --> Rendu
  Rendu --> PDF
```

![[Autre note#Section]]

Accents : été, cœur, ça, naïve — essayez ^ puis e (touche morte), ou un IME.

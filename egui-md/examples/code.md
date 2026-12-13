# Coloration des blocs de code

## Python

```python
import json
from pathlib import Path

class Inventaire:
    """Compte les fichiers d'un dossier par extension."""

    def __init__(self, racine: Path, limite: int = 100):
        self.racine = racine
        self.limite = limite

    def compter(self) -> dict[str, int]:
        totaux = {}
        for f in self.racine.rglob("*"):
            if f.is_file() and len(totaux) < self.limite:
                ext = f.suffix.lower() or "(aucune)"
                totaux[ext] = totaux.get(ext, 0) + 1
        return totaux

if __name__ == "__main__":
    print(json.dumps(Inventaire(Path(".")).compter(), indent=2))  # résultat
```

## Bash

```bash
#!/usr/bin/env bash
set -euo pipefail

DOSSIER="${1:-$HOME/Documents}"
compte=0

for f in "$DOSSIER"/*.md; do
  if [[ -s "$f" ]]; then
    echo "Note : $(basename "$f") ($(wc -l < "$f") lignes)"
    ((compte++))
  fi
done

echo "Total : $compte notes" | tee -a /tmp/rapport.log
```

## PowerShell

```powershell
param(
    [string]$Dossier = "$env:USERPROFILE\Documents",
    [int]$Limite = 10
)

$fichiers = Get-ChildItem -Path $Dossier -Filter *.md -Recurse |
    Where-Object { $_.Length -gt 0 } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First $Limite

foreach ($f in $fichiers) {
    Write-Host "Note : $($f.Name) ($($f.Length) octets)" -ForegroundColor Cyan
}
# Fin du script
```

## SQL

```sql
-- Les notes les plus étiquetées
SELECT n.titre,
       COUNT(t.id) AS nb_tags,
       MAX(n.modifie_le) AS derniere_modif
FROM notes AS n
LEFT JOIN tags AS t ON t.note_id = n.id
WHERE n.brouillon = FALSE
  AND n.cree_le >= '2026-01-01'
GROUP BY n.titre
HAVING COUNT(t.id) > 2
ORDER BY nb_tags DESC
LIMIT 10;
```

## Rust

```rust
use std::collections::HashMap;

/// Compte les mots d'un texte.
#[derive(Debug, Default)]
pub struct Compteur<'a> {
    mots: HashMap<&'a str, usize>,
}

impl<'a> Compteur<'a> {
    pub fn ajouter(&mut self, texte: &'a str) -> usize {
        for mot in texte.split_whitespace() {
            *self.mots.entry(mot).or_insert(0) += 1;
        }
        self.mots.len()
    }
}

fn main() {
    let mut c = Compteur::default();
    let n = c.ajouter("un deux deux trois");
    println!("{n} mots distincts : {:?}", c);
}
```

## Gherkin

```gherkin
# language: fr
@notes @tags
Fonctionnalité: Étiqueter une note
  Pour retrouver mes notes
  En tant qu'utilisateur
  Je veux leur ajouter des tags

  Contexte:
    Étant donné une note "Réunion.md" dans le dossier "Travail"

  Scénario: Ajouter un tag
    Quand j'ajoute le tag "Projet/Alpha"
    Alors la note a 1 tag
    Et le panneau affiche "Projet/Alpha"

  Plan du scénario: Plusieurs tags
    Lorsqu'on ajoute les tags <tags>
    Alors la note a <nombre> tags

    Exemples:
      | tags          | nombre |
      | "A", "B"      | 2      |
      | "A", "B", "C" | 3      |
```

# Admonitions

> [!note]
> Une note simple, avec du **gras**, de l'*italique* et du `code`.

> [!abstract] Résumé du document
> Un titre personnalisé remplace le titre par défaut.

> [!info]
> Une information.

> [!todo]
> - [ ] une tâche à faire
> - [ ] une tâche faite

> [!tip]
> Une astuce.

> [!success]
> L'opération a réussi.

> [!question]
> Une question fréquente ?

> [!warning]
> Attention à ce point.

> [!failure]
> L'opération a échoué.

> [!danger]
> Une action irréversible.

> [!bug]
> Un défaut connu.

> [!example]
> Un exemple, avec du code :
> ```python
> def saluer(nom: str) -> str:
>     return f"bonjour {nom}"  # salutation
> ```
> Et du texte après le code.

> [!quote] Proverbe
> Qui va lentement va sûrement.

> [!tip]- Admonition repliée
> Ce texte n'apparaît que si on la déplie.

> [!note]+ Admonition dépliable, ouverte
> Un clic sur le titre la replie.

# Cases à cocher

## Sur plusieurs niveaux

- [ ] Préparer la version 1.0
  - [x] Écrire le code
    - [x] Moteur de rendu
    - [x] Sommaire flottant
    - [ ] Export PDF
      - [x] Découpe en pages
      - [ ] Signets
  - [ ] Écrire la documentation
    - [ ] Guide de démarrage
    - [x] Référence de l'API
- [x] Corriger le mode clair
  - [x] Fond des blocs de code
  - [x] Bloc TOC

## Mélangées à des listes numérotées

1. Installer
   - [ ] Rust
   - [ ] Outils Xcode
2. Configurer
   1. [x] Choisir le dossier
   2. [ ] Choisir le thème
      - [ ] Clair
      - [ ] Sombre

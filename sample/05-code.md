# Blocs de code

Coloration syntaxique (syntect), cadre, nom du langage et bouton **Copier**. Les lignes ```` ``` ```` ne sont visibles que lorsque le caret est dans le bloc.

## Rust

```rust
use std::collections::HashMap;

/// Compte les mots d'un texte.
fn compter(texte: &str) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for mot in texte.split_whitespace() {
        *m.entry(mot.to_lowercase()).or_insert(0) += 1;
    }
    m
}

fn main() {
    println!("{:?}", compter("un deux un"));
}
```

## Python

```python
from pathlib import Path

def taille(dossier: Path) -> int:
    """Taille totale des fichiers d'un dossier."""
    return sum(f.stat().st_size for f in dossier.rglob("*") if f.is_file())

print(taille(Path(".")))  # octets
```

## JavaScript

```js
const somme = (...xs) => xs.reduce((a, b) => a + b, 0);
console.log(somme(1, 2, 3)); // 6
```

## JSON, TOML, YAML

```json
{ "nom": "egui-md", "version": 1, "actif": true, "tags": ["markdown", "egui"] }
```

```toml
[package]
name = "egui-md"
edition = "2024"
```

```yaml
titre: Exemple
liste:
  - un
  - deux
```

## Shell et PowerShell

```bash
#!/usr/bin/env bash
for f in *.md; do echo "$f"; done
```

```powershell
Get-ChildItem *.md | ForEach-Object { $_.Name }
```

## SQL, HTML, CSS

```sql
SELECT titre, COUNT(*) AS n FROM notes GROUP BY titre ORDER BY n DESC;
```

```html
<p class="intro">Bonjour <strong>monde</strong></p>
```

```css
.intro { color: #2b6cb0; font-weight: 600; }
```

## Gherkin (français)

```gherkin
# language: fr
Fonctionnalité: Recherche
  Scénario: Trouver une note
    Soit un dossier contenant 3 notes
    Quand je cherche "egui"
    Alors je vois 1 résultat
```

## Sans langage, et avec `~~~`

```
texte brut, sans coloration
```

~~~text
un bloc délimité par des tildes
~~~

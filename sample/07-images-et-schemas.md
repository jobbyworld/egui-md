# Images et schémas

Une image **seule sur sa ligne** devient un widget ; le caret dedans montre la source avec l'aperçu dessous.

## Images locales

![logo](images/logo.svg)

Avec une largeur en pixels (`![alt|200](src)`) :

![logo|200](images/logo.svg)

## Image distante

![egui](https://raw.githubusercontent.com/emilk/egui/master/media/egui_icon.png)

## SVG avec liens

Une image SVG dont les `<a href>` sont cliquables (Cmd/Ctrl+clic) : le premier vise le titre « Mermaid » plus bas, le deuxième la note [[05-code]], le troisième un site web.

![schéma|480](images/schema.svg)

## Mermaid

Les diagrammes sont rendus en arrière-plan.

### Flux

```mermaid
graph LR
    Source --> Analyse
    Analyse --> Rendu
    Rendu --> Écran
    Rendu --> PDF
```

### Séquence

```mermaid
sequenceDiagram
    Utilisateur->>Éditeur: frappe du texte
    Éditeur->>Modèle: transaction
    Modèle-->>Éditeur: nouveau texte
    Éditeur-->>Utilisateur: rendu
```

### Nœuds cliquables

Un clic sur un nœud suit son lien : vers un titre (`#Titre`) ou une note (`[[note#Titre]]`).

```mermaid
graph TD
    A[Les listes] --> B[Le code]
    A --> C[Les tableaux]
    click A "[[03-listes]]"
    click B "[[05-code]]"
    click C href "[[06-tableaux]]"
```

### Diagramme de classes

```mermaid
classDiagram
    class MarkdownEditor {
        +show(ui)
        +to_markdown()
    }
    class Document
    MarkdownEditor --> Document
```

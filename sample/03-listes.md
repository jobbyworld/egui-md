# Listes

## Puces

- premier point
- second point avec du **gras**
    - imbriqué au niveau 2
        - imbriqué au niveau 3
    - retour au niveau 2
- dernier point

`Entrée` continue la liste, `Entrée` sur une puce vide la termine, `Tab` / `Maj+Tab` indentent et désindentent.

## Listes numérotées

1. un
2. deux
    1. deux point un
    2. deux point deux
3. trois

La numérotation est **recalculée** à l'affichage (règle CommonMark) : la source n'est pas réécrite.

5. commence à cinq
5. le numéro suivant est calculé
5. même si la source répète 5

## Cases à cocher

- [ ] une tâche à faire (clic sur la case)
- [x] une tâche faite
- [ ] une tâche avec des sous-tâches
    - [x] sous-tâche faite
    - [ ] sous-tâche à faire

Les états étendus (`[/]`, `[-]`, `[>]`…), les dates et les récurrences sont dans [[09-taches-obsidian]].

## Mélange

1. étape avec des puces
    - détail A
    - détail B
2. étape avec des cases
    - [ ] à cocher
3. étape avec du code

    ```bash
    echo "dans une liste"
    ```

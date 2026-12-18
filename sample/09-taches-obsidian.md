# Tâches à la Obsidian

Clic sur une case : faite ↔ à faire. **Clic droit** : choisir l'état. Cocher écrit la date de fin (✅) ; annuler écrit ❌.

## États

- [ ] À faire
- [/] En cours
- [x] Faite ✅ 2026-12-10
- [-] Annulée ❌ 2026-12-11
- [>] Reportée
- [<] Planifiée
- [?] Question
- [!] Importante
- [*] Étoile

## Dates et priorités

- [ ] Rendre le dossier 🔺 📅 2026-12-01
- [ ] Préparer la réunion ⏫ 📅 2026-12-14
- [ ] Commander les fournitures 🔼 🛫 2026-12-10 ⏳ 2026-12-16 📅 2026-12-20
- [ ] Trier les archives 🔽 ➕ 2026-11-30
- [ ] Ranger le grenier ⏬ [due:: 2027-03-01] (priority:: low)

📅 échéance · ⏳ planifiée · 🛫 début · ➕ création · ✅ fin · ❌ annulée

## Récurrences

Cocher l'une d'elles laisse sa prochaine occurrence au-dessus.

- [ ] Arroser les plantes 🔁 every 3 days 📅 2026-12-14
- [ ] Point d'équipe 🔁 every week on Monday, Thursday 📅 2026-12-15
- [ ] Rapport hebdo 🔁 every weekday ⏳ 2026-12-14
- [ ] Payer le loyer 🔁 every month on the last day 📅 2026-12-31
- [ ] Changer la brosse à dents 🔁 every 3 months when done 📅 2026-12-20
- [ ] Anniversaire de Léa 🔁 every year 📅 2027-04-02

## Dépendances

⛔ est rouge tant que la tâche attendue est ouverte : cocher « Rédiger » débloque « Relire ».

- [ ] Rédiger l'article 🆔 redac #travail
- [ ] Relire l'article ⛔ redac 🆔 relec #travail
- [ ] Publier l'article ⛔ relec #travail #urgent

## Mentions

`@nom`, `@[nom composé]` ou `@[nom : action]` ; un clic sur une mention la donne à l'application. Taper `@` propose les personnes déjà mentionnées. Une adresse comme jean@exemple.fr n'est pas une mention.

- [ ] Préparer le budget @joachim 📅 2026-12-18
- [ ] Valider la maquette @[Jean Dupont : valider les couleurs]
- [ ] Relire le contrat @[Léa Martin : relire l'article 4] @joachim

## Blocs de requête

Toutes les tâches ouvertes du dossier — `[todo]` :

[todo]

Celles de Joachim — `[todo @joachim]` :

[todo @joachim]

Les tâches `#travail` — `[todo #travail]` :

[todo #travail]

Celles de cette section — `[todo local]` :

[todo local]

- [ ] Une tâche locale 📅 2026-12-18

Toutes les mentions, par personne — `[mention]` :

[mention]

Les actions ouvertes de Léa et Jean — `[mention @[Léa Martin] @[Jean Dupont] todo]` :

[mention @[Léa Martin] @[Jean Dupont] todo]

Les tâches terminées — `[done]` :

[done]

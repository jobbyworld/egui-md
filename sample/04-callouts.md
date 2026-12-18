# Callouts (admonitions)

`> [!type] titre` ouvre un callout teinté. Sans titre, le nom du type est utilisé. Selon la feuille de style : barre de couleur ou carte arrondie avec icône.

> [!note] Note
> Une information générale.

> [!abstract] Résumé
> Aussi `summary` ou `tldr`.

> [!info] Info
> Une précision utile.

> [!todo] À faire
> Une chose à ne pas oublier.

> [!tip] Astuce
> Aussi `hint` ou `important`.

> [!success] Succès
> Aussi `check` ou `done`.

> [!question] Question
> Aussi `help` ou `faq`.

> [!warning] Attention
> Aussi `caution`.

> [!failure] Échec
> Aussi `fail` ou `missing`.

> [!danger] Danger
> Aussi `error`.

> [!bug] Bug
> Un défaut connu.

> [!example] Exemple
> Un cas concret.

> [!quote] Citation
> « Une phrase célèbre. »

## Sans titre

> [!tip]
> Le titre par défaut est celui du type.

## Repliables

`-` : repliée par défaut. `+` : ouverte par défaut. Un chevron à droite du titre les (dé)plie.

> [!faq]- Pourquoi est-ce replié ?
> Parce qu'il y a un `-` après le type.

> [!info]+ Ouvert, mais repliable
> Parce qu'il y a un `+`.

## Contenu riche

> [!example] Un callout avec tout dedans
> Du **gras**, du *italique* et un [[00-index|lien wiki]].
>
> - une liste
> - avec des puces
>
> ```rust
> fn main() {
>     println!("du code dans un callout");
> }
> ```
>
> > [!warning] Imbriqué
> > Un callout dans un callout.

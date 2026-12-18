# pooka-plugin-clock : heure, minuteurs, chronomètre, alarmes

Plugin de Pooka (Windows, macOS, Linux). Quatre sortes de cartes à côté de l'avatar, ouvertes par
le sous-menu **Horloge** de son menu :

| Carte | Ce qu'elle montre | Boutons |
|---|---|---|
| **Heure** | l'heure, et la date dessous | aucun |
| **Minuteur** | le temps qui reste, et la durée demandée | Pause / Reprendre, + 1 min, Annuler ; au bout : Arrêter, Relancer |
| **Chronomètre** | le temps écoulé (au dixième une fois arrêté), le dernier tour | Démarrer / Pause / Reprendre, Tour, Remettre à zéro |
| **Alarme** | son heure, et dans combien de temps elle sonne | Supprimer ; quand elle sonne : Arrêter, Dans 5 min |

- **Heure** : toujours affichée. Son engrenage propose de ne la montrer que depuis le menu.
- **Minuteur** : 1, 5, 10, 15, 30 min ou 1 h, ou **Autre durée…** : `5` (minutes), `1:30`, `90s`,
  `1h30`… Plusieurs minuteurs à la fois, chacun sa carte.
- **Chronomètre** : un seul. Arrêté, le × le range ; en marche, le × ne fait que cacher sa carte
  (**Horloge › Chronomètre** la rouvre).
- **Alarme** : **Nouvelle alarme…** demande l'heure (`7:30`, `7h30`, `19h`, `7:30 pm`). Elle sonne
  une fois, puis disparaît ; **Sonner tous les jours**, dans l'engrenage de sa carte, la garde. Sa
  carte ne se montre que quand on la règle et quand elle sonne ; le sous-menu **Alarme** liste les
  alarmes réglées et rouvre leur carte.

Au bout d'un minuteur ou à l'heure d'une alarme, la carte se montre et reste, l'avatar le dit, et
l'ordinateur sonne jusqu'à **Arrêter** (une minute au plus ; la carte reste ensuite, en silence).

Tout est gardé d'un lancement à l'autre (`state.json` dans le dossier de données du plugin) : un
minuteur continue de s'écouler pendant que Pooka est fermé, et sonne au retour s'il a fini
entre-temps. Une alarme manquée sonne au retour aussi, sauf une alarme de tous les jours en retard
de plus de dix minutes, qui attend le lendemain. Pooka fermé ou ordinateur en veille, rien ne
sonne : ce n'est pas un réveil.

## Activer

**Réglages › Plugins › Horloge** dans le menu de l'avatar, ou dans `config.yaml` :

```yaml
plugins:
  - name: pooka-plugin-clock
    seconds: false   # facultatif ; true : les secondes sur la carte de l'heure
    format: 24h      # facultatif ; 12h : « 2:32 PM »
    sound: true      # facultatif ; false : pas de sonnerie, la carte et la bulle seulement
```

Les trois se règlent aussi par **Réglages › Horloge**.

## La sonnerie, selon l'OS

Un son du système, répété toutes les deux secondes : pas de fichier son à livrer.

- **Windows** : `MessageBeep`, le son « Astérisque » du thème (muet si les sons du système le sont).
- **macOS** : `afplay /System/Library/Sounds/Glass.aiff`.
- **Linux** : `canberra-gtk-play -i alarm-clock-elapsed` ; sans cette commande, pas de son.

Compiler : `cargo build --release` dans `plugins/` (`-p pooka-plugin-clock` pour celui-ci seul) ;
Pooka trouve l'exe dans `plugins/target/release/`, et l'installeur le livre.

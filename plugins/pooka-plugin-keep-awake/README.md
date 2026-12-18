# pooka-plugin-keep-awake : garder l'ordinateur éveillé

Plugin de Pooka (Windows, macOS, Linux). Il empêche la mise en veille de l'ordinateur, le temps
d'un téléchargement, d'une présentation ou d'un long calcul. Le menu de l'avatar a un sous-menu
**Garder éveillé** :

- **Non**, **30 min**, **1 h**, **2 h**, **4 h** ou **Sans limite** : l'élément choisi est coché ;
- le titre dit le temps qui reste : « Garder éveillé · encore 1 h 12 min », « · sans limite » ;
- l'avatar dit quand ça commence, et quand c'est fini (en baillant) ; l'ordinateur peut alors de
  nouveau se mettre en veille.

Le choix est gardé d'un lancement à l'autre (`state.json` dans le dossier de données du plugin) :
« Sans limite » tient jusqu'à ce qu'on choisisse **Non**, même après un redémarrage de Pooka, et
une durée continue de s'écouler. Quand Pooka s'arrête, la demande au système est levée.

Seule la mise en veille automatique est empêchée : fermer le couvercle d'un portable ou choisir
« Mettre en veille » endort toujours l'ordinateur.

## Activer

**Réglages › Plugins › Garder éveillé** dans le menu de l'avatar, ou dans `config.yaml` :

```yaml
plugins:
  - name: pooka-plugin-keep-awake
    display: true    # facultatif ; false : l'écran peut s'éteindre, l'ordinateur reste éveillé
```

`display` se règle aussi par **Réglages › Garder éveillé › Écran allumé aussi**.

## Comment, selon l'OS

- **Windows** : `SetThreadExecutionState` (`ES_SYSTEM_REQUIRED`, et `ES_DISPLAY_REQUIRED` pour
  l'écran).
- **macOS** : `caffeinate -i` (`-di` pour l'écran), attaché au plugin.
- **Linux** : `systemd-inhibit --what=sleep` (`idle:sleep` pour l'écran).

Compiler : `cargo build --release` dans `plugins/` (`-p pooka-plugin-keep-awake` pour celui-ci
seul) ; Pooka trouve l'exe dans `plugins/target/release/`, et l'installeur le livre.

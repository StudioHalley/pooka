# pooka-plugin-terminal : un vrai terminal près de l'avatar

Plugin de Pooka (Windows, macOS, Linux, avec la crate `portable-pty`) : il fait tourner ton shell
dans un pseudo-terminal, et Pooka l'affiche dans une fenêtre (xterm.js) ouverte à côté de
l'avatar.

- **Terminal**, au menu de l'avatar, ouvre la fenêtre.
- Un élément `terminal:` de la section `menu:` de `config.yaml` tape sa commande dans le shell et
  ouvre la fenêtre.
- Fermer la fenêtre la cache seulement : le shell continue, on le retrouve tel quel.
- Plusieurs terminaux : le **+** de la barre en ouvre un autre, dans son onglet, avec son
  propre shell ; le × de l'onglet (ou un clic du milieu) le ferme et arrête son shell. Le premier
  reste : c'est lui qui reçoit les commandes du menu.
- Si le shell se termine (`exit`), une touche en relance un.
- Ctrl+C copie le texte sélectionné ; sans sélection, il interrompt la commande comme d'habitude.

## Modes de la fenêtre

La fenêtre a sa propre barre de titre (celle du système n'a pas de place pour eux) : on y choisit
le mode, retenu pour la suite.

- **Normal** : une fenêtre ordinaire (réduire, agrandir, double-clic sur la barre pour agrandir).
- **Mini** : petite fenêtre collée à côté de l'avatar, au-dessus des autres fenêtres et hors de la
  barre des tâches. L'avatar et elle se déplacent d'un bloc : glisser l'un emmène l'autre, et elle
  suit l'avatar quand il bouge seul (« Suivre la souris », `pooka move`).
- **Dock** : un panneau sur toute la largeur du bas de l'écran, au-dessus de la barre des tâches.
  Sous Windows, il réserve sa place (comme la barre des tâches : les fenêtres agrandies s'arrêtent
  au-dessus) ; il la rend quand on le ferme ou qu'on quitte pooka. Sa hauteur se règle en tirant
  son bord du haut. Sous macOS, il est seulement posé en bas de l'écran.

La fenêtre est dessinée par le cœur de Pooka (`app/terminal.html`, `terminal.rs`) ; ce plugin ne
fait que tenir le shell.

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
   `-p pooka-plugin-terminal` pour celui-ci seul ; toolchain MSVC sous Windows).
2. Dans `config.yaml` de Pooka :

   ```yaml
   plugins:
     - name: pooka-plugin-terminal
       shell: nu               # facultatif
       args: []                # facultatif
       cwd: C:/projets             # facultatif

   menu:
     - label: git status pooka
       terminal: git -C C:/projets/demo status
   ```

`shell` : programme du shell, cherché dans le PATH ou en chemin complet (`nu`, `pwsh`, `bash`…).
Par défaut : PowerShell sous Windows, `$SHELL` ailleurs. `cwd` : dossier de départ, par défaut le
dossier personnel.

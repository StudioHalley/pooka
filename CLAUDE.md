Consignes privées du mainteneur, s'il y en a : @local/CLAUDE.md

Nouveau personnage (SVG + expressions) : suivre `avatars/README.md`.

## Ce qui reste en anglais

L'interface est traduite (français, anglais : voir `LOCALES.md`), mais certaines choses ne le seront jamais : elles
sont en **anglais**, plus universel, dès qu'on les crée.

- Le nom de l'appli.
- La ligne de commande : commandes et options (`say`, `--title`…), et leurs valeurs fixes.
- Home Assistant : noms des entités (capteurs, appareil), leurs attributs et valeurs d'état,
  événements.
- Ce qui est de même nature : tout identifiant qu'on tape ou qu'on réutilise ailleurs (clés de
  config.yaml et de state.json, types d'événements du Journal, noms des outils MCP, noms et tags
  publiés comme les releases).

Le reste (menus, bulles, cartes, messages) est du texte d'interface : jamais écrit en dur, il va
dans les fichiers de langue (`app/locales/`, `plugins/*/locales/`), en français et en anglais. Le code,
ses commentaires et la documentation restent en français.

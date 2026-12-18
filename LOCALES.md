# Langues de Pooka

Pooka parle **français** et **anglais**. Le français est la langue d'origine des textes et la
référence ; d'autres langues s'ajoutent sans toucher au code, un fichier par programme.

## La langue affichée

- `language:` dans `config.yaml` (`fr`, `en`… ; `auto` ou absente : celle du système), ou le menu
  **Réglages › Langue** de l'avatar.
- Sans choix, Pooka suit la langue du système ; si elle n'est pas traduite, l'anglais.
- Un message qui manque dans une langue est pris en anglais, puis en français.
- Un changement s'applique tout de suite : menus, page de l'avatar et Journal suivent, et les
  plugins sont relancés dans la nouvelle langue.

## Où sont les textes

Format [Fluent](https://projectfluent.org/fluent/guide/) : `id = texte`, des variables
`{ $nom }`, des pluriels `{ $count -> [one] … *[other] … }`.

| Fichiers | Ce qu'ils traduisent |
|---|---|
| `app/locales/<langue>.ftl` | le cœur (menu, réglages, bulles, messages), la page de l'avatar (cartes, Journal, phrases au hasard) et les bulles de `pooka-mcp` pour Claude Code |
| `plugins/<plugin>/locales/<langue>.ftl` | chaque plugin : son menu, ses réglages, ses cartes et ses bulles |
| `plugins/pooka-annotate/locales/<langue>.ftl` | l'éditeur des captures (bouton « Annoter » de la carte de capture) |

La crate `i18n/` (`pooka-i18n`) charge ces fichiers pour le cœur, `pooka-mcp` et les plugins ; la
page les reçoit du cœur (`@fluent/bundle`). Le cœur passe la langue aux plugins dans `POOKA_LANG`.

## Ajouter une langue

Exemple : l'espagnol, `es`.

1. Copier `app/locales/en.ftl` en `app/locales/es.ftl` et traduire chaque texte, en gardant les
   ids et les variables. `language-name` : le nom de la langue dans la langue elle-même
   (`Español`), tel que le menu **Réglages › Langue** le montre.
2. L'ajouter à la liste `LOCALES` de `app/src-tauri/src/main.rs` et de
   `app/src-tauri/src/bin/pooka-mcp/hook.rs` :
   `("es", include_str!("../../locales/es.ftl"))`. La config de départ aussi, écrite au premier
   lancement : copier `app/locales/config.en.yaml` en `config.es.yaml`, traduire ses commentaires
   (pas les clés), et l'ajouter à `STARTER_CONFIGS` dans `main.rs`.
3. Pour chaque plugin, et pour l'éditeur des captures (`pooka-annotate`),
   `plugins/<plugin>/locales/es.ftl`, et l'ajouter à sa liste `LOCALES`
   (dans son `src/main.rs`).
4. `cargo test` dans `app/src-tauri` et dans `plugins/` : le test `langues_completes` de chaque
   programme vérifie que chaque fichier se lit, qu'il a tous les messages du français (ni plus, ni
   moins) et que chaque message appelé dans le code existe.
5. Installeur Windows : ajouter la langue à `bundle.windows.nsis.languages` dans
   `app/src-tauri/tauri.conf.json` (`"Spanish"`).

Les phrases au hasard (`phrase-1`, `phrase-2`…) se numérotent sans trou ; une langue peut en
avoir plus ou moins qu'une autre. En français, elles restent neutres en genre : le personnage
peut être Pooka, Claudette, un dragon…, et la personne devant l'écran, n'importe qui.

## Ce qui ne se traduit pas

- Ce qui reste en anglais quelle que soit la langue (voir `CLAUDE.md`) : le nom de l'appli, la
  ligne de commande, les entités de Home Assistant, les identifiants.
- Les consignes et les descriptions des outils de `pooka-mcp`, et leurs réponses : en anglais,
  pour toutes les langues. Un agent les lit, pas l'utilisateur.
- Les noms des personnages à soi : ceux des profils de `config.yaml`. Ceux de Pooka, eux, se
  traduisent (`character-<dossier>`).
- Les journaux (`logs/`) et les réponses des plugins aux appels du cœur, que personne ne voit à
  l'écran : en français.

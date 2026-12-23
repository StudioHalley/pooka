# Plugin Claude Code de Pooka

L'avatar Pooka réagit à ce que fait Claude Code. Le cœur de Pooka ne connaît pas Claude : ce plugin
traduit les hooks de Claude Code en commandes génériques (`pooka-app say`, `emote` et `ask`).

Le plugin ne contient que de la configuration (`hooks/hooks.json`, `.mcp.json`) : le travail est
fait par `pooka-mcp`, installé avec Pooka (`pooka-mcp hook` pour les hooks, `pooka-mcp` pour le
serveur MCP) et mis à jour avec lui. Ni Python ni autre dépendance.

| Événement de Claude Code | Réaction de l'avatar |
|---|---|
| Début de session | content, 2 s |
| Message envoyé à Claude | pensif, tant que Claude travaille |
| Permission demandée | surpris, carte « Autoriser Bash ? » avec [Autoriser] [Refuser] : ton clic répond à Claude |
| Claude t'attend (inactif) | endormi : « Je t'attends. » |
| Un outil échoue | triste, 3 s, sans bulle |
| Réponse terminée | joyeux : « J'ai fini ! » |
| Réponse interrompue par une erreur | étourdi : « Aïe, une erreur m'a arrêté. » |

Les hooks sont asynchrones : Claude n'attend jamais l'avatar, et une erreur du plugin n'a aucun
effet sur lui. Si Pooka n'est pas lancé, le premier événement le lance.

Seule exception, la permission : Claude Code attend ta réponse sur l'avatar pendant 25 s
(`POOKA_ASK_SECONDS`). Pendant ce temps, la question n'est pas encore affichée dans le terminal.
Sans réponse, ou si tu fermes la carte (×), Claude Code pose sa question habituelle dans le
terminal.

## Outils MCP

Le plugin déclare aussi le serveur MCP de Pooka (`pooka-mcp`) : Claude peut piloter l'avatar
lui-même.

| Outil | Effet |
|---|---|
| `get_state` | l'état de l'avatar en JSON : personnage actif et émotions qu'il sait montrer, personnages disponibles, taille, position, écrans, visibilité |
| `say` | bulle courte, avec une émotion facultative |
| `set_emotion` | change l'expression (`auto` : animation automatique) |
| `set_mood` | humeur de fond, gardée jusqu'à la suivante ; valeurs brutes du visage et bouche qui parle pour Pooka |
| `show_card` | carte d'information (titre, texte, étapes à cocher, boutons qui la ferment). Avec un `id`, c'est une carte vivante, qui reste jusqu'à ce qu'`update_card` la retire ou qu'on la ferme ; ses boutons peuvent être rapportés par `card_result` |
| `update_card` | met à jour sur place la carte vivante du même `id` : seuls les champs donnés changent (titre, texte, étapes à cocher, boutons ; de nouveaux boutons repartent à zéro, une liste vide retire les étapes ou les boutons) ; une carte que l'utilisateur a fermée le reste, sauf avec de nouveaux boutons ; `remove: true` la ferme |
| `card_result` | attend qu'on clique un bouton d'une carte vivante (`id`) et renvoie son libellé ; une seule réponse : le clic, ou la fermeture de la carte sans choix (« pas de réponse »), ou le délai écoulé (`timeout_seconds`, 60 s par défaut) |
| `urgent` (`say`, `show_card`, `update_card`, `ask`) | passe même en « Ne pas déranger », si le réglage `agent_urgent` le permet ; sans lui, bulles et cartes vont au résumé, et `ask` répond aussitôt que l'utilisateur ne veut pas être dérangé |
| `ask` | question à choix sur une carte ; renvoie le choix de l'utilisateur |
| `move` | déplace l'avatar : coin, centre, `cursor` (juste au-dessus de la souris), ou position en pixels ; `screen` : numéro d'écran (celui de `get_state`), sinon celui où il est |
| `resize` | redimensionne l'avatar : taille en pixels (`size`), ou pourcentage de l'actuelle (`percent`) ; retenue pour ce personnage, comme par « Redimensionner » |
| `set_character` | change de personnage (nom pris dans `get_state`), comme le menu « Personnage » |
| `show` / `hide` | remontre l'avatar, ou cache sa fenêtre jusqu'à `show` ; l'utilisateur le ramène aussi par « Montrer l'avatar » (systray), le raccourci du menu, ou en relançant Pooka |
| `progress` | barre de progression d'une tâche longue (`value`, ou `done`/`total`) ; l'avatar est content à la fin, triste en cas d'erreur |

## Installer

1. Installer Pooka (installeur de `npm run bundle`, voir le README à la racine) : `pooka-mcp` est
   alors dans le PATH. Redémarrer Claude Code (sous VS Code, VS Code entier) pour qu'il le voie.
2. Dans Claude Code, ajouter la marketplace de Pooka (le dépôt : `.claude-plugin/marketplace.json`
   à sa racine) puis le plugin :

   ```text
   /plugin marketplace add StudioHalley/pooka
   /plugin install pooka@pooka
   ```

   Avec une copie locale du dépôt, son chemin à la place de `StudioHalley/pooka`.

Pour l'essayer sans l'installer : `claude --plugin-dir <dépôt>/plugins/claude-code`. Pour
les outils seuls, sans les hooks (Claude Code ou un autre client MCP) :
`claude mcp add pooka -- pooka-mcp`.

## Réglages

Variables d'environnement, facultatives :

- `POOKA_APP` : chemin de pooka-app. Sinon : à côté de pooka-mcp, puis dans le PATH.
- `POOKA_PROFILE` : profil de Pooka (`-p`).
- `POOKA_ASK_SECONDS` : délai de réponse sur l'avatar pour une permission (25 s par défaut).

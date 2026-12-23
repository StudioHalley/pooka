# Pooka

[English](README.md) · **Français**

Un petit personnage qui flotte par-dessus vos fenêtres et vous tient compagnie pendant que vous
travaillez. Il cligne des yeux, suit la souris du regard, parle dans des bulles, et affiche des
cartes et des barres de progression à côté de lui. Des agents d'IA comme Claude Code le pilotent
par MCP, et des plugins lui apportent contexte et actions : Home Assistant, notifications du
système, captures d'écran, fichiers déposés sur lui, et plus encore.

![Pooka dit « Les 42 tests passent ! » à côté de trois barres de progression](docs/images/avatar-fr.png)

> **État :** en développement (0.1.x). Utilisé tous les jours sous Windows 11 par son auteur.
> macOS (Apple Silicon) fonctionne à partir des sources et rattrape son retard. Linux n'est pas
> encore pris en charge.

## Ce qu'il fait

- **Un compagnon vivant sur le bureau.** 24 personnages (Pooka, Claudette la petite robote, un dragon,
  un chat, un fantôme, un astronaute…), chacun avec 15 expressions. Il cligne des yeux, regarde
  autour de lui, suit la souris et réagit quand on double-clique dessus. Il reste au-dessus des
  fenêtres sans gêner : les clics passent partout, sauf sur le personnage lui-même.
- **Bulles, cartes et barres de progression.** Un message court dans une bulle ; une carte à
  boutons pour une question ; des cartes vivantes empilées à côté de lui pour un lecteur de
  musique, une notification ou une tâche longue.
- **Un menu qui se pilote au clavier.** Clic droit sur le personnage, ou Win+Alt+Espace depuis
  n'importe quelle appli ; quelques lettres filtrent tout le menu (`dra` trouve *Personnage ›
  Dragon*), Entrée lance.
- **Piloté par les agents.** Son serveur MCP permet à Claude Code, ou à tout client MCP, de le
  faire parler, poser une question, montrer une carte ou une barre de progression. Avec le plugin
  Claude Code, il réagit à votre session, et vous répondez aux demandes d'autorisation sur une
  carte.
- **Des plugins.** Des programmes à part, dans n'importe quel langage, qui ajoutent des éléments
  de menu, des cartes, des réglages et des sources de contexte. Voir [Plugins](#plugins).
- **Déposez des fichiers sur lui** pour les compresser en zip, convertir du Markdown en HTML ou
  des images en PDF, voir l'historique git d'un fichier, ou annoter une image.
- **Des réglages sans éditer de fichier.** Tout ce que contient `config.yaml` se change par le
  menu *Réglages*, et le fichier est relu dès qu'il change.
- **En français et en anglais.** Il suit la langue du système, ou *Réglages › Langue*.

![Les 24 personnages](docs/images/characters.png)

## Installer

**Windows 11, 64 bits** (Windows 10 devrait marcher, mais n'est pas essayé) : lancer
`Pooka_<version>_x64-setup.exe`. Il s'installe pour l'utilisateur seul, sans droits
d'administrateur, dans `%LOCALAPPDATA%\Pooka`, ajoute ce dossier au PATH de l'utilisateur, et
propose de lancer Pooka à l'ouverture de session. Pooka se tient ensuite à jour tout seul : il
cherche une nouvelle version une minute après son lancement puis toutes les 6 heures, et
l'installe, pendant que vous êtes loin de l'ordinateur si la détection de présence est activée.

**macOS, Apple Silicon :** le compiler à partir des sources (voir plus bas). `npm run bundle`
fabrique un `Pooka.app` et un `.dmg`, pas encore signés.

> Les installeurs ne sont pas encore publiés au téléchargement.

## Premiers pas

| Pour… | Faire |
|---|---|
| ouvrir le menu | clic droit sur le personnage, **Win+Alt+Espace** (**Cmd+Maj+Espace** sous macOS), ou l'icône de la zone de notification |
| trouver un élément | taper dans le menu : `dra` trouve *Personnage › Dragon* ; flèches ou molette, puis Entrée |
| le déplacer | le faire glisser |
| changer sa taille | *Redimensionner*, puis molette ou + / −, Entrée pour garder (Échap annule) |
| choisir un personnage | *Personnage* |
| l'entendre | double-cliquer dessus (ou lui faire lancer un élément du menu : *Réglages › Double-clic*) |
| traiter des fichiers | les déposer sur lui |
| changer un réglage | *Réglages* ; *Réglages › Plugins* active ou coupe chaque plugin |

## Configuration

Les réglages sont dans `config.yaml` : `%APPDATA%\pooka\` sous Windows, `~/Library/Application
Support/pooka/` sous macOS. Au premier lancement, pooka en écrit un, commenté, dans la langue de
l'interface : les plugins de capture, des fichiers déposés et du terminal y sont actifs, les autres
y figurent en exemple.

```yaml
language: auto           # fr, en… ; auto : celle du système
hotkey: Win+Alt+Space    # ouvre le menu depuis n'importe quelle appli
updates: stable          # stable, beta ou off
animations: true         # false : le personnage ne bouge pas
gravity: false           # true : petit, il tombe et se pose sur les fenêtres et la barre
walk: false              # en mode gravité, true : il se promène
teleport: false          # en mode gravité, true : il saute sur la fenêtre mise au premier plan
dnd_meetings: false      # true : « Ne pas déranger » tout seul pendant les réunions (plugin Contexte, `meeting`)
agent_urgent: true       # false : un agent ne peut pas passer outre « Ne pas déranger »
double_click: react      # ou un élément du menu, choisi dans Réglages › Double-clic
ffmpeg: C:/ffmpeg/bin    # pour enregistrer l'écran ; absent : celui du PATH

plugins:
  - name: pooka-plugin-screenshot
    print_screen: region          # la touche Impr. écran sélectionne une zone
  - name: pooka-plugin-keep-awake
  - name: pooka-plugin-ha
    url: http://homeassistant.local:8123/
    token: "…"                    # à régler par Réglages : il n'est jamais affiché
    menu: [light.bureau]

menu:                    # vos propres entrées, sous *Raccourcis*
  - label: Notepad++
    app: C:/Program Files/Notepad++/notepad++.exe
  - label: Tableau de bord
    url: http://localhost:8080
```

Le menu *Réglages* modifie ce fichier pour vous : une case pour oui / non, un sous-menu pour un
choix ou une liste, une petite carte pour un texte ou un nombre. Pooka ne réécrit que la ligne du
réglage : vos commentaires et l'ordre du fichier sont gardés. Quand le fichier change, à la main ou
par le menu, seuls les plugins dont l'entrée a changé sont relancés.

## Ligne de commande

```sh
pooka-app [-p profil]                      # lance le personnage (une seule instance)
pooka-app say [-e happy] "texte"           # bulle
pooka-app emote happy [secondes]           # expression
pooka-app mood happy smile=0.8 --talking   # humeur de fond, jusqu'à la suivante (auto : aucune)
pooka-app ask --title "Déployer ?" Oui Non # carte à boutons ; écrit la réponse
pooka-app ask --title "Nom ?" --input text # carte avec un champ (number, secret, choice, bool…)
pooka-app progress build 42%               # barre de progression (--title, --text, --done, --error)
pooka-app card --id plan --check "Lire"    # carte vivante, à étapes : --check-done, --title, --body, --remove, boutons
pooka-app move top-right                   # déplace le personnage (un coin, center, cursor, ou x,y ; --screen n)
pooka-app state                            # état de l'avatar en JSON (personnage, émotions, écrans, position)
pooka-app character cat                    # change de personnage ; pooka-app show / hide : montre ou cache l'avatar
pooka-app dnd 45m                          # « Ne pas déranger » : on, off, toggle, 45m, 2h
pooka-app --urgent say "Ça brûle"          # passe même en « Ne pas déranger »
pooka-app resize 200                       # le redimensionne : plus grand côté en pixels, ou 150% de la taille actuelle
pooka-mcp                                  # serveur MCP sur stdio, pour les agents
```

Les commandes vont au personnage qui tourne, ou le lancent.

## Claude Code et les autres agents

![Une carte demande « Autoriser Bash ? » avec les boutons Autoriser et Refuser](docs/images/permission-fr.png)

Le plugin Claude Code fait réagir le personnage à votre session : pensif pendant que Claude
travaille, content quand il a fini, triste quand un outil échoue, endormi quand Claude vous
attend. Quand Claude demande une autorisation, une carte apparaît avec *Autoriser* et *Refuser*,
et votre clic répond à Claude ; sans réponse en 25 secondes, la question revient dans le terminal.

Après avoir installé Pooka (pour que `pooka-mcp` soit dans le PATH), redémarrer Claude Code, puis :

```text
/plugin marketplace add <ce dépôt>
/plugin install pooka@pooka
```

Pour les outils seuls, sans les réactions, avec Claude Code ou tout client MCP :
`claude mcp add pooka -- pooka-mcp`. Les outils sont `get_state`, `say`, `set_emotion`, `set_mood`, `show_card`, `update_card`,
`card_result`, `ask`, `move`, `resize`, `set_character`, `show`, `hide` et `progress`. Détails : [plugins/claude-code](plugins/claude-code/README.md).

**Réglages › MCP, pour les agents IA**, au menu de l'avatar, copie ce qu'il faut coller, avec le
chemin complet de `pooka-mcp` :

| Agent | Ce qui est copié |
|---|---|
| Claude Code (plugin) | `/plugin marketplace add StudioHalley/pooka` et `/plugin install pooka@pooka` |
| Claude Code | `claude mcp add --scope user pooka -- "<pooka-mcp>"` |
| GitHub Copilot CLI | `copilot mcp add pooka -- "<pooka-mcp>"` |
| Gemini CLI | `gemini mcp add --scope user pooka "<pooka-mcp>"` |
| Codex | `codex mcp add pooka -- "<pooka-mcp>"` |
| Claude Desktop, VS Code, Cursor… | une entrée `"pooka"` (`type`, `command`), pour `mcpServers` (ou `servers` dans le `mcp.json` de VS Code) |

## Plugins

| Plugin | Ce qu'il ajoute |
|---|---|
| `pooka-plugin-screenshot` | captures de chaque écran, de la fenêtre au premier plan ou d'une zone choisie ; la touche Impr. écran ; l'enregistrement de l'écran en vidéo (Windows, avec ffmpeg) ; un éditeur pour recadrer et ajouter flèches, texte, cadres, surligneur, flou et pastilles numérotées |
| `pooka-plugin-files` | des actions pour les fichiers déposés sur le personnage : zip, Markdown en HTML, images en PDF, historique git ; avec ffmpeg, vidéos : couper, réduire, MP4, GIF, son |
| `pooka-plugin-terminal` | une fenêtre de terminal, normale, en petit à côté du personnage, ou ancrée en bas de l'écran ; plusieurs terminaux en onglets |
| `pooka-plugin-chat` | un onglet de chat par serveur dans la fenêtre du terminal, branché sur un serveur compatible OpenAI (Ollama, vLLM, LM Studio…) : discussions gardées, fichiers joints, réponse en flux ([mode d'emploi](plugins/pooka-plugin-chat/README.md)) |
| `pooka-plugin-keep-awake` | empêche l'ordinateur de se mettre en veille, de 30 minutes à 4 heures ou sans limite |
| `pooka-plugin-clock` | l'heure, des minuteurs, un chronomètre et des alarmes, chacun sur sa carte, avec sonnerie |
| `pooka-plugin-web` | des mini applis web dans des cartes à côté du personnage ; la liste se règle dans une grille |
| `pooka-plugin-ha` | Home Assistant : cartes des lecteurs média, entités dans un menu *Maison*, messages des automatisations, capteurs de présence et d'appli active pour cet ordinateur, et son contrôle (média, volume, écran) en lecteur média, sous Windows |
| `pooka-plugin-notifications` | les notifications de Windows en cartes à côté du personnage |
| `pooka-plugin-context` | des sources de contexte : la fenêtre active (avec OCR facultatif) et la présence à l'ordinateur, sans les applis exclues ni les fenêtres privées |
| `pooka-plugin-lua` | vos scripts Lua, à la Hammerspoon ou AutoHotkey : réagir aux événements, ajouter des éléments au menu et des touches globales, faire parler le personnage, piloter son menu ([mode d'emploi](plugins/pooka-plugin-lua/README.md)) |
| `claude-code` | le plugin Claude Code décrit plus haut |

Les plugins sont des processus à part qui parlent JSON-RPC sur l'entrée et la sortie standard, au
format MCP, avec une petite extension de Pooka pour les menus, les cartes et les réglages.
N'importe quel langage convient : [PLUGINS.md](PLUGINS.md) explique comment en écrire un.

## Langues

Pooka parle français et anglais : menus, bulles, cartes, phrases au hasard du personnage,
plugins. Les textes sont des fichiers [Fluent](https://projectfluent.org/), un par langue et par
programme ; ajouter une langue ne demande aucun changement de code. Voir [LOCALES.md](LOCALES.md).

## Compiler

**Windows :** Rust avec la toolchain **MSVC** (`rustup override set stable-x86_64-pc-windows-msvc`
dans `app/` et `plugins/`), Visual Studio avec les outils de génération MSVC et le SDK Windows 11,
et Node.js.

**macOS :** Xcode ou ses outils en ligne de commande (`xcode-select --install`), un Rust à jour
(`rustup update stable`), et Node.js.

```sh
cd plugins && cargo build --release    # tous les plugins Rust, dans plugins/target/release/
cd ../app && npm install
npx tauri dev                          # développement
npx tauri build --no-bundle            # app/src-tauri/target/release/pooka-app et pooka-mcp
npm run bundle                         # installeur (Windows) ou Pooka.app et .dmg (macOS)
```

Un build de développement trouve les plugins dans `plugins/target/release/`. Le personnage qui
tourne garde son exécutable et ses plugins verrouillés : le fermer avant de recompiler.

**Publier une version** (mainteneurs) : `npm run release -- <version> [--beta] [--notes "…"]` dans
`app/` fabrique l'installeur signé, commite la version, publie la release et met à jour l'annonce
que lisent les copies installées. Il faut la clé de signature des mises à jour
(`~/.pooka/updater.key`, hors du dépôt : en garder une copie, sans elle les copies installées ne
peuvent plus être mises à jour) et un jeton pour la forge.

## Dans le dépôt

| Dossier | Contenu |
|---|---|
| `app/` | le cœur : une appli [Tauri](https://tauri.app/) (Rust dans `src-tauri/`, TypeScript dans `src/`), et ses textes dans `locales/` |
| `plugins/` | les plugins, un dossier chacun avec son README, l'éditeur des captures (`pooka-annotate`) et le plugin Claude Code |
| `avatars/` | les personnages, un dossier de SVG chacun, et la recette pour en créer ([avatars/README.md](avatars/README.md)) |
| `i18n/` | la bibliothèque de traduction partagée par le cœur et les plugins |
| `docs/` | les images de cette page |

Le cœur reste petit et ne connaît aucun produit : tout ce qui touche un produit précis (Claude
Code, Home Assistant…) vit dans un plugin. Windows d'abord, puis macOS ; Linux est prévu en version
réduite.

## Licence

[MIT](LICENSE), personnages compris.

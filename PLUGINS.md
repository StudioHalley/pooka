# Écrire un plugin pour Pooka

Un plugin est un programme à part, dans le langage qu'on veut, que Pooka lance et avec qui il parle
sur l'entrée et la sortie standard. Le cœur de Pooka ne sait rien de ce que fait un plugin : il
affiche ses cartes, ses éléments de menu et ses réglages, et lui renvoie les clics. Tout ce qui
touche un produit précis (Home Assistant, Claude Code, un service OCR…) vit dans un plugin.

Les plugins livrés avec Pooka sont dans `plugins/` (en Rust) : les lire est la meilleure suite à
ce guide. La référence exacte du protocole est l'en-tête de `app/src-tauri/src/plugins.rs`.

## Le protocole en bref

- **JSON-RPC 2.0**, un message JSON par ligne, sur stdin (de Pooka vers le plugin) et stdout (du
  plugin vers Pooka). Dans le format de **MCP** : Pooka est le client, le plugin un serveur. Un
  serveur MCP existant peut donc servir de plugin, même s'il ignore tout de pooka.
- Pooka **appelle** le plugin (`initialize`, `tools/list`, puis `tools/call` de ses outils
  `pooka_*` quand on clique) : le plugin répond à chaque requête qui a un `id`.
- Le plugin **envoie** des notifications `notifications/pooka/…` quand il veut : une carte, un
  élément de menu, une bulle de l'avatar, un événement… C'est la petite extension de Pooka à MCP ;
  un plugin n'est pas obligé d'en utiliser une seule.
- Rien d'autre que du JSON sur stdout. Les messages pour soi vont sur stderr : Pooka les écrit dans
  `logs/<nom>.log`, à côté de config.yaml.

## « Ne pas déranger »

Quand l'utilisateur l'a mis (ou pendant une réunion, s'il l'a choisi), les bulles et les cartes
simples d'un plugin sont gardées pour un résumé, et ses cartes vivantes se mettent à jour sans se
montrer. Il n'y a rien à faire pour ça. Passent quand même : ce qu'un plugin envoie dans les deux
minutes après qu'on s'est servi de lui (menu, bouton, saisie, fichiers déposés), ses cartes de saisie, et ce qui porte
`urgent: true` (à côté de `kind` pour une commande, de `card` pour une carte) : une alarme, pas une
nouvelle. L'événement `avatar.dnd` (`{ on }`) dit quand il commence et finit.

## Le déclarer

Dans `config.yaml` (`%APPDATA%\pooka\` sous Windows, `~/Library/Application Support/pooka/` sous
macOS) :

```yaml
plugins:
  - name: mon-plugin
    command: python                    # facultatif, voir plus bas
    args: [D:/dev/mon-plugin/plugin.py]
    adresse: http://192.168.1.10       # tout le reste : ses réglages
    enabled: false                     # facultatif : coupé, l'entrée reste
```

Sans `command`, Pooka cherche le plugin par son nom : à côté de son exécutable (copie installée),
puis dans un dossier `plugins/<nom>/` du dépôt : `plugin.py` (lancé par Python), ou un exécutable
`<nom>` (dans le dossier, ou compilé dans `plugins/target/release/`).

Avec `plugin`, l'entrée lance un autre plugin, cherché de la même façon, sous son propre nom et
avec ses propres réglages : plusieurs entrées pour le même plugin (un connecteur de chat par
serveur, par exemple).

```yaml
plugins:
  - name: chat-ollama
    plugin: pooka-plugin-chat
    url: http://localhost:11434/v1
  - name: chat-vllm
    plugin: pooka-plugin-chat
    url: http://localhost:8000/v1
```

Avec `command`, le plugin vit où l'on veut, dans son propre dépôt par exemple : Pooka n'a pas besoin
de le connaître. Dans « Réglages › Plugins », il porte le `label` de ses réglages
(`notifications/pooka/settings`) dès qu'il a tourné, sinon son nom.

## Cycle de vie

| Moment | Ce qui se passe |
|---|---|
| Lancement | Pooka lance le programme avec ses réglages dans l'environnement (voir plus bas), puis envoie `initialize` et `tools/list`. |
| Réglages changés | Son entrée de config.yaml change, à la main ou par le menu « Réglages » : Pooka le relance, lui seul. |
| Langue changée | Tous les plugins sont relancés, dans la nouvelle langue. |
| Plantage | Pooka le relance. |
| Arrêt de Pooka | L'entrée standard du plugin se ferme : il doit quitter. Après 2 s, il est tué. |

Le plugin reçoit dans son environnement :

| Variable | Contenu |
|---|---|
| `POOKA_PLUGIN_SETTINGS` | Ses réglages en JSON : les clés de son entrée autres que `name`, `command`, `plugin`, `args`, `enabled`. Jamais sur la ligne de commande, où un jeton se verrait. |
| `POOKA_PLUGIN_DATA` | Un dossier à lui (`data/<nom>/`, à côté de config.yaml) pour garder un état d'un lancement à l'autre. |
| `POOKA_LANG` | La langue de l'interface (`fr`, `en`…), dans laquelle il écrit ses libellés, cartes et bulles. |
| `POOKA_FFMPEG` | Le chemin complet de ffmpeg : clé `ffmpeg` de config.yaml, sinon celui du PATH. Absente s'il est introuvable : ne pas proposer alors ce qui en a besoin. |

## Ce que le plugin envoie

Presque toutes sont des notifications (`{"jsonrpc": "2.0", "method": "…", "params": {…}}`, sans `id`).
Quatre sont des requêtes : avec un `id`, Pooka répond (`{"jsonrpc": "2.0", "id": …, "result": {…}}`).

| Requête | Paramètres | Réponse |
|---|---|---|
| `pooka/state` | `{}` | L'état de l'avatar, comme `pooka-app state` : personnage, taille, position, écrans, `visible`, `do_not_disturb`. |
| `pooka/menu_list` | `{}` | `{ items: [{ id, path, label, checked? }] }` : les éléments du menu de l'avatar qu'on peut choisir ; `path` : leurs libellés (`Horloge/Minuteur/5 min`). Ni les réglages, ni la mise à jour, ni Quitter, ni ceux du plugin lui-même. |
| `pooka/menu_choose` | `{ item }` | Choisit un de ces éléments, par son `id` ou son chemin : `{ chosen: true }`, ou `false` s'il n'y est pas. |
| `pooka/service` | `{ kind, request }` | Demander quelque chose au plugin qui fournit `kind` (`provides`), qui reçoit `pooka_service` : `{ provided: true, result }`, `{ provided: true, error }`, ou `{ provided: false }` si aucun ne le fournit. `ha` : Home Assistant, voir le [README du plugin](plugins/pooka-plugin-ha/README.md). |

Les notifications :

| Méthode | Paramètres | Effet |
|---|---|---|
| `notifications/pooka/settings` | `{ label, items: [{ key, label, type, help?, default?, options?, min?, max?, step?, placeholder?, columns? }] }` | Ses réglages dans le menu « Réglages ». `type` : `bool`, `choice`, `text`, `number`, `secret`, `list`, `table`. À envoyer au lancement, **avant** de vérifier ses réglages : une adresse fausse doit pouvoir se corriger par le menu. Un nouvel envoi remplace le précédent. `options` : les choix d'un `choice` ; pour une `list`, les valeurs qu'on peut cocher, `{ value, label, group? }` : « Sélectionner… » ouvre alors une fenêtre de cases à cocher, filtrée par `group` et par texte (sans `options`, « Ajouter… » demande la valeur). Une `table` est une liste de lignes (des applis, des raccourcis…) : `columns`, `[{ key, label, type?, options?, required?, default?, min?, max?, step?, placeholder?, grow? }]` (`type` : `text`, `number`, `bool` ou `choice` ; `grow` : la part de largeur d'une colonne de texte), dit ce que porte chaque ligne, et le menu ouvre une fenêtre en grille où en ajouter, en modifier, en retirer et les réordonner ; dans config.yaml, une liste de tables (`- name: …` puis ses autres colonnes). |
| `notifications/pooka/menu` | `{ items: [{ id, label, checked?, items? }] }` | Ses éléments du menu de l'avatar (remplacent les précédents). `checked` : une case ; `items` : un sous-menu. |
| `notifications/pooka/card` | `{ card: { id, title, subtitle?, body?, checklist?: [{ text, done? }], stats?: [{ value, label?, accent? }], image?, progress?, web?: { url, width?, height?, key? }, actions: [{ id, label, icon? }], sliders?: [{ id, value, min?, max?, step?, label?, unit? }], menu?: [{ id, label }], display? }, event?, open?, urgent? }` | Une carte vivante à côté de l'avatar, remplacée par une autre du même `id` ; `{ card: { id, remove: true } }` la retire. `stats` : des valeurs en gros, côte à côte, chacune avec une petite étiquette dessous (« 20,5° Actuelle », « 21° Consigne ») ; `accent` met en couleur celle qu'on règle. `checklist` : des étapes à cocher sous le texte (« Lire le code », « Écrire »…), une case cochée en couleur pour celles qui sont faites (`done`) ; une carte à étapes peut être plus haute que les autres. `sliders` : des curseurs après les boutons (de 0 à 100 par pas de 1 par défaut ; `label`, un court texte devant, 🔊, ☀… ; `unit` : la valeur s'affiche après, avec cette unité, et suit le bouton) ; relâché, un curseur appelle `pooka_action` avec sa valeur. `event` : il vient de se passer quelque chose (la carte se montre, puis s'efface après 8 s). `open` : on vient de l'ouvrir depuis le menu du plugin (elle reste jusqu'à ce qu'on la ferme). `menu` : l'engrenage de la carte, à gauche du × ; `close` y est l'action du × (sans `close`, le × cache la carte jusqu'à son prochain événement). `display` : son mode par défaut, `always`, `events` ou `hidden` (seulement ouverte depuis le menu), que l'engrenage propose de changer ; Pooka garde le choix. `image` : une adresse, ou `data:` ; `icon` : `edit`, `open`, `folder`, `copy`… `web` : une page web dans la carte (une mini appli), en `http(s)`, dans un cadre de `width` × `height` pixels (280 × 200 par défaut, bornés par la place autour de l'avatar) ; elle est chargée au premier affichage de la carte, et rechargée quand `key` change. La page est isolée du cœur ; le clavier ne lui vient que par le bouton clavier de la carte. Un site qui refuse d'être affiché dans une autre page (`X-Frame-Options`, `frame-ancestors`) laisse le cadre vide. |
| `notifications/pooka/command` | `{ kind: "say", text, emotion? }`, `{ kind: "emote", emotion, seconds }`, `{ kind: "card", title, body, choices, seconds, emotion? }`, `{ kind: "move", to, screen? }`, `{ kind: "show" }`, `{ kind: "hide" }`, `{ kind: "dnd", state }`, `{ kind: "resize", size, relative }`, `{ kind: "profile", name }` (changer de personnage), `{ kind: "progress", id, title, text?, value?, state }`, `{ kind: "mood", mood?, talking?, values?, seconds? }` | L'avatar parle (bulle), change d'expression, montre une carte simple, se déplace (`to` : `top-left`… `center`, `cursor` : juste au-dessus de la souris, ou `"x,y"` ; `screen` : le numéro de l'écran visé, à partir de 1, dont `"x,y"` part alors du coin haut gauche), se montre ou se cache (`show`, `hide`), change de taille (`size` en pixels, ou en pourcentage avec `relative: true`), montre une barre de progression, ou prend une humeur de fond (voir plus bas). Une commande illisible est écrite dans le journal du plugin. `dnd` : « Ne pas déranger », `on`, `off`, `toggle` ou une durée (`45m`, `2h`). |
| `notifications/pooka/input` | `{ id, title, body?, choices?, urgent?, field?: { type, value?, options?, min?, max?, step?, placeholder?, format? }, submit?, focus?, seconds? }` | Une carte de saisie : demander une valeur (`type` : `text`, `number`, `secret`, `choice`, `bool`), ou un intervalle : `range`, deux curseurs entre `min` et `max`, dont la valeur est `[début, fin]` ; avec `format: "time"`, des durées, en secondes. Sans `field`, des boutons (`choices`), dont le libellé cliqué est la réponse. En « Ne pas déranger » (sauf `urgent`, ou un plugin dont on vient de se servir) ou avatar caché, la réponse est `null` tout de suite. |
| `notifications/pooka/config_set` | `{ key, value }` | Écrire un réglage du plugin dans config.yaml (commentaires gardés). Le plugin l'applique lui-même : il n'est pas relancé. |
| `notifications/pooka/config_add` | `{ key, value }` | Ajouter `value` à la liste `key` de ses réglages. |
| `notifications/pooka/config_remove` | `{ key, value }` | Retirer `value` de la liste `key` de ses réglages (une liste vidée devient `[]`). |
| `notifications/pooka/hotkeys` | `{ items: [{ keys, item }] }` | Des touches globales (`PrintScreen`, `Ctrl+Shift+S`…) qui appellent son élément de menu `item`. Un `keys` qui finit par `DoubleClick` (`Super+DoubleClick`, `Ctrl+Alt+DoubleClick`…) est un geste sur l'avatar : un double-clic avec exactement ces touches enfoncées appelle `item` (avec `gesture: true`) au lieu de la réaction habituelle. `Super` : la touche Windows (Cmd sous macOS) ; Pooka empêche alors le menu Démarrer de s'ouvrir au relâché. |
| `notifications/pooka/files` | `{ items: [{ id, label, ext?, dirs?, files?, single?, inside? }] }` | Ses actions pour les fichiers déposés sur l'avatar, filtrées par extension, dossiers, nombre… |
| `notifications/pooka/run` | `{ kind, command }` | Confier une commande à un service : `terminal` la tape dans le terminal de pooka. |
| `notifications/pooka/event` | `{ type, data }` | Publier un événement de contexte (`window.focus`, `activity.away`…), visible dans le Journal et transmis aux plugins abonnés. Seulement les changements, pas de mesure en continu. |
| `notifications/pooka/subscribe` | `{ types: ["activity.*", "window.focus"] }` | Recevoir des événements des autres (`*` : tous). Pooka envoie aussitôt l'état courant, puis chaque nouvel événement. |
| `notifications/pooka/provides` | `{ kinds: ["terminal"] }` | Fournir un service à Pooka (voir `pooka_run`) ou aux autres plugins (voir `pooka_service`). |
| `notifications/pooka/uses` | `{ tools: ["ffmpeg"] }` | Dire qu'il se sert de ffmpeg (`POOKA_FFMPEG`) : Pooka le relance quand son chemin change. |
| `notifications/pooka/menu_watch` | `{ plugins: [nom…] }` | Relayer ailleurs le menu d'autres plugins (une télécommande sur le téléphone, par exemple). Pooka lui envoie aussitôt, puis à chaque changement, `notifications/pooka/menu_items` `{ plugins: [{ plugin, items }] }` : les éléments de menu de ces plugins-là, jamais ceux du cœur (Raccourcis, Réglages, Quitter…). |
| `notifications/pooka/menu_choose` | `{ plugin, item }` | Choisir un de ces éléments relayés, comme dans le menu de l'avatar ; refusé s'il ne fait pas partie de ce qui lui a été envoyé. |
| `notifications/pooka/chat_connector` | `{ label }` | Se déclarer **connecteur de chat** : il a son onglet dans la fenêtre du terminal, sous ce nom, avec ses discussions. Le cœur garde les discussions ; le plugin reçoit chacune en entier par `pooka_chat` et répond par `notifications/pooka/chat`. |
| `notifications/pooka/chat` | `{ request, delta }`, `{ request, done: true }`, `{ request, error }`, `{ show: true }` | La réponse à un `pooka_chat`, morceau par morceau, puis sa fin (`error` : un texte pour l'utilisateur, montré dans la discussion). `show` ouvre la fenêtre sur l'onglet de ce connecteur, pour une nouvelle discussion. |

Émotions : `neutral`, `happy`, `joy`, `sad`, `angry`, `surprised`, `sleepy`, `blink`, `wink`, `love`,
`dizzy`, `look_left`, `look_right`, `suspicious`, `thinking` (liste de `relay.rs`).

### L'humeur de fond (`mood`)

`emote` montre une expression quelques secondes ; `mood` règle l'état de l'avatar jusqu'à nouvel
ordre. Une expression passagère (`emote`, `say` avec `emotion`) passe par-dessus, puis l'avatar
revient à l'humeur. Seuls les champs donnés changent, ce qui permet d'envoyer l'état au fil de
l'eau :

```json
{ "kind": "mood", "mood": "happy", "talking": true }
{ "kind": "mood", "talking": false }
{ "kind": "mood", "values": { "smile": 0.8, "ear": -10 }, "seconds": 5 }
{ "kind": "mood", "mood": "auto" }
```

- `mood` : une émotion ; `auto` rend l'animation automatique et oublie le reste (valeurs et parole).
- `talking` : la bouche bouge comme s'il parlait, jusqu'à `false`. Il parle aussi, de lui-même,
  tant qu'une bulle est affichée.
- `values` : valeurs brutes du visage, par-dessus l'humeur, ramenées dans leurs bornes. Un nom
  inconnu rend la commande illisible (le journal du plugin le dit).
- `seconds` : au bout de ce délai, l'humeur s'en va (0, par défaut : jamais).

L'humeur part avec le plugin qui l'a envoyée. `talking` et `values` ne valent que pour un
personnage dessiné à partir de paramètres (Pooka) ; les autres ne prennent que `mood`.

| Valeur | Bornes | Ce qu'elle règle |
|---|---|---|
| `open` | 0 à 1 | ouverture des yeux (0 : fermés) |
| `squint` | 0 à 1 | paupières du bas qui remontent (yeux rieurs) |
| `smile` | -1 à 1 | sourire (négatif : moue) |
| `smirk` | -1 à 1 | un coin de la bouche relevé |
| `mouth` | 0 à 1 | bouche ouverte |
| `brow_up` | -30 à 60 | hauteur des sourcils, en unités du dessin |
| `brow_tilt` | -1 à 1 | angle des sourcils (positif : inquiet ; négatif : froncés) |
| `brow_asym` | -40 à 40 | le sourcil droit monte seul, en unités du dessin |
| `pupil` | 0,5 à 1,4 | taille des pupilles |
| `ear` | -20 à 15 | oreilles, en degrés (négatif : couchées) |
| `tilt` | -12 à 12 | tête penchée, en degrés |
| `tail_amp` | 0 à 20 | amplitude des battements de queue, en degrés |
| `tail_speed` | 0,3 à 8 | vitesse des battements de queue, en radians par seconde |
| `wink` | 0 à 1 | clin d'œil (l'œil droit se ferme) |
| `blush` | 0 à 1 | joues roses |
| `tear` | 0 à 1 | larme |
| `heart` | 0 à 1 | yeux en cœur |
| `cross` | 0 à 1 | yeux en croix |
| `zzz` | 0 à 1 | petits « z » du sommeil |

La même chose en ligne de commande : `pooka-app mood happy smile=0.8 --talking --seconds 5`
(`--quiet` arrête la parole), et pour les agents, l'outil MCP `set_mood`.

## Ce que Pooka appelle

Des outils MCP (`tools/call`), à déclarer dans la réponse à `tools/list` s'il s'en sert :

| Outil | Arguments | Quand |
|---|---|---|
| `pooka_menu` | `{ item, hotkey?, gesture? }` | Un de ses éléments de menu est choisi (ou sa touche globale appuyée : `hotkey: true` ; ou son geste fait sur l'avatar : `gesture: true`). |
| `pooka_action` | `{ card, action, value? }` | Un bouton d'une de ses cartes est cliqué, ou un curseur relâché (`action` : son id ; `value` : sa valeur). |
| `pooka_input` | `{ id, value }` | Une de ses cartes de saisie est validée (`value` à `null` : fermée, ou délai `seconds` écoulé). |
| `pooka_files` | `{ action, paths }` | Une de ses actions est choisie pour des fichiers déposés. |
| `pooka_run` | `{ kind, command }` | Pooka lui confie une commande d'un service qu'il fournit. |
| `pooka_service` | `{ kind, request }` | Un autre plugin demande quelque chose à un service qu'il fournit. Répondre par `structuredContent` (un objet), ou `isError: true` et un texte ; la réponse peut partir plus tard. |
| `pooka_chat` | `{ request, messages: [{ role, text, files: [{ name, type, path }] }] }` | Une discussion attend sa réponse (connecteur de chat) : toute la discussion, `role` `user` ou `assistant`, les fichiers joints par leur chemin sur ce poste. Répondre tout de suite à l'appel, puis envoyer la réponse par `notifications/pooka/chat`. Le bouton ■ envoie la notification `notifications/pooka/chat_stop` `{ request }` : abandonner la réponse. |

La réponse suit MCP : `{ "content": [{ "type": "text", "text": "…" }], "isError": false }`. Le
texte n'est vu de personne (il va au Journal) : il peut rester dans la langue du code.

Un plugin abonné reçoit aussi des notifications `notifications/pooka/event` avec l'événement entier,
`{ seq, v, time, source, type, data }`.

## Un plugin complet, en Python

Un élément « Dire bonjour » dans le menu ; le choisir fait parler l'avatar et montre une carte avec
un bouton. Le dossier `plugins/bonjour/` du dépôt avec ce `plugin.py` dedans, et
`- name: bonjour` dans config.yaml, suffisent.

```python
"""Plugin pooka d'exemple : « Dire bonjour » dans le menu de l'avatar."""
import json
import os
import sys

TEXTS = {
    "fr": {"menu": "Dire bonjour", "hello": "Bonjour, {name} !", "card": "Bonjour", "again": "Encore",
           "settings": "Bonjour", "name": "Nom", "you": "toi"},
    "en": {"menu": "Say hello", "hello": "Hello, {name}!", "card": "Hello", "again": "Again",
           "settings": "Hello", "name": "Name", "you": "you"},
}
T = TEXTS.get(os.environ.get("POOKA_LANG", "fr"), TEXTS["en"])
SETTINGS = json.loads(os.environ.get("POOKA_PLUGIN_SETTINGS") or "{}")


def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def notify(method, params):
    send({"jsonrpc": "2.0", "method": method, "params": params})


def hello():
    name = SETTINGS.get("name") or T["you"]
    notify("notifications/pooka/command", {"kind": "say", "text": T["hello"].format(name=name), "emotion": "happy"})
    notify("notifications/pooka/card", {"card": {"id": "hello", "title": T["card"], "body": T["hello"].format(name=name),
                                                 "actions": [{"id": "again", "label": T["again"]}]}, "event": True})


notify("notifications/pooka/settings", {"label": T["settings"], "items": [{"key": "name", "label": T["name"], "type": "text"}]})
notify("notifications/pooka/menu", {"items": [{"id": "hello", "label": T["menu"]}]})

for line in sys.stdin:  # se termine quand pooka ferme l'entrée
    message = json.loads(line)
    if "id" not in message:
        continue
    method, params = message.get("method"), message.get("params", {})
    if method == "initialize":
        result = {"protocolVersion": params.get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}},
                  "serverInfo": {"name": "bonjour", "version": "0.1.0"}}
    elif method == "tools/list":
        schema = {"type": "object", "properties": {}}
        result = {"tools": [{"name": "pooka_menu", "description": "Choix au menu.", "inputSchema": schema},
                            {"name": "pooka_action", "description": "Clic sur la carte.", "inputSchema": schema}]}
    elif method == "tools/call":
        hello()
        result = {"content": [{"type": "text", "text": "Bonjour dit."}], "isError": False}
    elif method == "ping":
        result = {}
    else:
        send({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32601, "message": f"inconnue : {method}"}})
        continue
    send({"jsonrpc": "2.0", "id": message["id"], "result": result})
```

## Un plugin en Rust

Comme ceux de `plugins/` : un membre de plus du workspace `plugins/Cargo.toml` (ou une crate à
part, dans son propre dépôt, qui prend `pooka-i18n` du dépôt de Pooka), la crate
`pooka-i18n` pour les textes (fichiers `locales/fr.ftl` et `locales/en.ftl`, voir `LOCALES.md`, et
le test `langues_completes`), `serde_json` pour les messages. `pooka-plugin-keep-awake` est le plus
court à lire. Pour qu'un plugin soit livré avec Pooka : la liste `PLUGINS` de
`app/scripts/bundle.mjs`, son nom affiché (`plugin-label-<nom>` dans `app/locales/*.ftl`) et une
ligne dans les configs de départ (`app/locales/config.*.yaml`).

## Bonnes manières

- **Répondre vite.** La boucle qui lit stdin ne doit pas attendre : un travail long (capture, OCR,
  conversion) se fait à côté, et son résultat arrive plus tard sur une carte.
- **Discret par défaut.** C'est le cœur qui décide de déranger : une carte avec `event: false` ne
  se montre pas, sauf si on a choisi « Toujours affichée » dans son engrenage (`display`). Une
  bulle à chaque petite chose fatigue vite.
- **Jamais de secret** dans une carte, une bulle, un événement ou le journal : un jeton se règle
  avec le type `secret`, que Pooka ne montre jamais.
- **Vie privée.** Une source de contexte s'active explicitement dans ses réglages ; ce qui en dit
  long (titres de fenêtres, applis) est coupé par défaut, avec des exclusions.
- **Langues.** Les textes vus à l'écran suivent `POOKA_LANG` ; les identifiants (types
  d'événements, clés de réglages, ids de menu) restent en anglais, quelle que soit la langue.
- **Multiplateforme.** Windows d'abord, macOS ensuite, Linux au mieux : ce qui n'existe que sur un
  système se dit dans son README.

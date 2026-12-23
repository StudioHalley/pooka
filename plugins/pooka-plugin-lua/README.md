# pooka-plugin-lua : vos scripts Lua

Plugin de Pooka (Windows d'abord ; macOS et Linux suivront). Des petits scripts en
[Lua 5.4](https://www.lua.org/manual/5.4/) réagissent à ce qui se passe et font agir le personnage,
dans l'esprit de Hammerspoon sous macOS ou d'AutoHotkey sous Windows. Lua est compilé dans le
plugin : rien à installer.

```lua
-- Quand j'ouvre Telegram, le personnage s'étonne.
on("window.focus", function(e)
  if (e.data.app or ""):find("Telegram") then
    avatar.say("Encore Telegram ?", "surprised")
  end
end)

-- Une touche globale, et un élément de menu qui peut aussi servir au double-clic.
hotkey.bind("Ctrl+Alt+K", function() avatar.emote("wink") end)
menu.add("Pause café", function()
  avatar.say("À tout de suite !", "happy")
  timer.after(15 * 60, function() avatar.say("La pause est finie.") end)
end)
```

## Activer

**Réglages › Plugins › Scripts Lua** dans le menu du personnage, ou dans `config.yaml` :

```yaml
plugins:
  - name: pooka-plugin-lua
    dir: D:/mes-scripts     # facultatif ; par défaut scripts/, à côté de config.yaml
```

Au premier lancement, le dossier est créé avec `exemple.lua`, tout en commentaires : il ne fait rien
tant qu'on ne retire pas les `--` devant un exemple.

## Comment ça tourne

- Chaque fichier `.lua` du dossier est lancé, par ordre alphabétique. Les modules partagés vont
  dans `lib/` et se chargent par `require "nom"` (`lib/nom.lua`).
- **Rechargement à chaud** : dès qu'un fichier change (ajouté, enregistré, retiré), tous les
  scripts sont relus dans un Lua tout neuf. Minuteries, éléments de menu et touches d'avant sont
  oubliés, puis redéclarés par les scripts. Le personnage dit combien de scripts sont chargés.
- **Erreurs** : le personnage les dit, avec le fichier et la ligne (« bureau.lua:3: attempt to call
  a nil value »). La même erreur n'est pas redite avant une minute. La fenêtre Journal les a toutes
  (`lua.error`). Un fichier en erreur n'empêche pas les autres de tourner.
- **Boucle sans fin** : un appel qui calcule plus de 5 secondes est arrêté par une erreur. Le temps
  passé à attendre une commande (`exec`) ou le web (`http`) ne compte pas.
- Le menu du personnage a un sous-menu **Scripts** : les éléments ajoutés par `menu.add`, puis
  **Recharger les scripts** et **Ouvrir le dossier des scripts**.
- Les scripts tournent dans un processus à part : un script qui plante ne fige jamais le
  personnage.

**Sécurité.** Ce sont des scripts de confiance, sans bac à sable : ils peuvent lancer des
commandes, lire et écrire des fichiers. Ils sont lus seulement dans votre dossier de scripts :
jamais reçus du bus, de Home Assistant, d'un agent ou d'une autre appli. N'y mettez que des
scripts que vous comprenez.

## API

### Événements

| Fonction | Ce qu'elle fait |
|---|---|
| `on(type, fn)` | appelle `fn(e)` à chaque événement de ce type. `type` : exact (`"window.focus"`), un préfixe (`"window.*"`) ou `"*"` (tous). |
| `events.last(type)` | le dernier événement reçu de ce type, ou `nil` |
| `emit(type, data)` | publie un événement (visible dans le Journal, reçu par les plugins abonnés) |

`e` est une table `{ type, source, time, seq, data }` (`time` en millisecondes depuis 1970,
`source` le plugin qui l'a publié). Au chargement, Pooka rappelle l'état courant (la fenêtre au
premier plan, la présence…) : ce rappel n'appelle pas `fn`, mais `events.last` le connaît.

Les événements qu'on peut écouter :

| Type | Source | `data` |
|---|---|---|
| `avatar.click` | Pooka | `{ ctrl, alt, shift, meta }` : un clic simple sur le personnage (il arrive 0,4 s après, pour ne pas compter le premier clic d'un double-clic) |
| `avatar.dblclick` | Pooka | `{ ctrl, alt, shift, meta }` : un double-clic (en plus de son action, Réglages › Double-clic) |
| `avatar.moved` | Pooka | `{ x, y }` : lâché après un glisser ; `avatar.move(e.data.x .. "," .. e.data.y)` l'y ramène |
| `avatar.landed` | Pooka | `{ on, fall }` : mode gravité, posé sur la barre des tâches (`on = "taskbar"`) ou une fenêtre (`"window"`) après une chute de `fall` pixels |
| `avatar.mood` | Pooka | `{ mood, previous }` : son expression a changé (pas les clignements) |
| `avatar.say` | Pooka | `{ text, emotion }` : une bulle |
| `avatar.dnd` | Pooka | `{ on }` : « Ne pas déranger » commence ou finit |
| `avatar.drop` | Pooka | des fichiers déposés sur le personnage |
| `window.focus` | plugin Contexte | `{ app, path, title?, window, … }` : la fenêtre passée au premier plan |
| `window.title` | plugin Contexte | `{ app, window, title }` : son titre a changé (réglage `titles`) |
| `window.none` | plugin Contexte | `{}` : le bureau, ou une appli exclue au premier plan |
| `activity.present` | plugin Contexte | présent ; `away_s` (durée de l'absence) seulement au retour, pas au lancement (réglage `activity`) |
| `activity.away` | plugin Contexte | `{ reason }` : `"idle"` (rien au clavier ni à la souris depuis `idle` s) ou `"locked"` (session verrouillée) |
| `meeting.start`, `meeting.change` | plugin Contexte | `{ mic, camera, apps }` : une appli se sert du micro ou de la caméra (réglage `meeting`, Windows) |
| `meeting.end` | plugin Contexte | `{ seconds }` : micro et caméra libres |
| `ha.state` | plugin Home Assistant | `{ entity, name, from, to, attributes }` : une entité du menu ou de « Autres entités suivies » change d'état |
| `voice.transcript` | plugin voice-record | `{ text, seconds }` : une dictée transcrite |
| `plugin.started`, `plugin.stopped` | Pooka | `{ name }` |
| `config.reloaded` | Pooka | config.yaml a changé |
| `update.available` | Pooka | `{ from, version, notes }` : une mise à jour |
| `lua.log`, `lua.error` | ce plugin | `log(…)` et les erreurs des scripts |

Attention aux boucles : un script qui change l'expression à chaque `avatar.mood` se relance lui-même.

Le Journal (menu **Journal**) montre tous les événements, avec leur `data` : le plus simple pour
savoir quoi écouter.

### Le personnage

| Fonction | Ce qu'elle fait |
|---|---|
| `avatar.say(texte, émotion?, options?)` | une bulle, avec une expression facultative ; `{ urgent = true }` : même en « Ne pas déranger » |
| `avatar.dnd(état)` | « Ne pas déranger » : `true`, `false`, `"toggle"`, ou une durée (`"45m"`, `"2h"`) |
| `avatar.emote(émotion, secondes?)` | une expression passagère (2 s par défaut) |
| `avatar.mood(nom_ou_valeurs, options?)` | humeur de fond : `avatar.mood("happy")`, `avatar.mood({ smile = 0.8, ear = -10 })` ; options `{ talking = true, seconds = 5 }` |
| `avatar.move(où, options?)` | `"top-left"`, `"top-right"`, `"bottom-left"`, `"bottom-right"`, `"center"`, `"cursor"` (près de la souris), ou `"x,y"` ; `{ screen = 2 }` : sur cet écran (son numéro dans `avatar.state().screens`) |
| `avatar.show()`, `avatar.hide()` | montre ou cache le personnage |
| `avatar.resize(taille)` | sa taille, en pixels (`150`) ou par rapport à l'actuelle (`"120%"`) |
| `avatar.character(nom)` | change de personnage : un `id` de `avatar.state().characters` |
| `avatar.state()` | son état, une table : `character` (`{ id, label }`), `characters`, `emotions`, `size`, `visible`, `do_not_disturb`, `position` (`{ x, y }`), `screens` (`{ index, name, primary, current, width, height… }`) |

Émotions : `neutral`, `happy`, `joy`, `sad`, `angry`, `surprised`, `sleepy`, `blink`, `wink`,
`love`, `dizzy`… (celles de la commande `pooka emote`). Valeurs de `mood` : celles de la commande
`pooka mood` (voir « L'humeur de fond » dans [PLUGINS.md](../../PLUGINS.md)).

### Questions

`avatar.ask(question, fn)` montre une question, et appelle `fn(réponse)` ; `nil` si on la ferme, si le
délai passe, en « Ne pas déranger » ou si le personnage est caché. Le script continue sans attendre :
ce qui dépend de la réponse va dans `fn`. `question` : un texte (réponse libre), ou une table :

| Champ | Ce qu'il fait |
|---|---|
| `title`, `body` | la question, et un texte dessous |
| `buttons` | des boutons, `{ "Oui", "Non" }` : la réponse est le libellé cliqué |
| `type` | sans `buttons`, ce qu'on saisit : `"text"` (par défaut), `"number"`, `"secret"`, `"bool"`, `"choice"`, `"range"` (deux curseurs : `{ début, fin }`) |
| `options` | la liste de `choice` : `{ "Bureau", { value = "s", label = "Salon" } }` |
| `value`, `min`, `max`, `step`, `placeholder`, `optional`, `format` | valeur de départ, bornes, pas, exemple grisé, vide permis, `"time"` pour des durées en secondes |
| `submit` | le libellé du bouton qui valide |
| `seconds` | délai avant de se fermer (120 ; 0 : jamais) |
| `focus` | prend le clavier tout de suite ; par défaut, seulement après un choix au menu, une touche ou un bouton |
| `urgent` | même en « Ne pas déranger » |

Une seule question à la fois : une nouvelle ferme la précédente.

### Cartes

| Fonction | Ce qu'elle fait |
|---|---|
| `card.show(carte)` | montre une carte près du personnage, ou remplace celle du même `id` ; renvoie son `id` |
| `card.update(id, champs)` | change seulement ces champs, sans rouvrir une carte fermée ; `false` si elle n'existe plus |
| `card.remove(id)` | la retire |

| Champ | Ce qu'il montre |
|---|---|
| `id` | son nom, pour la mettre à jour (sinon, celui que renvoie `card.show`) |
| `title`, `subtitle`, `body` | ses textes |
| `buttons` | `{ "Libellé", fonction }` chacun, ou `{ label = …, icon = "copy", close = true, fn = … }`. `close` ferme la carte ; un simple `"Libellé"` ne fait que ça |
| `sliders` | des curseurs : `{ label = "☀", value = 40, min = 0, max = 100, step = 1, unit = "%", fn = function(v) … end }` |
| `checklist` | des étapes : `{ { text = "Lire", done = true }, { text = "Écrire" } }` |
| `stats` | des valeurs en gros : `{ { value = "21°", label = "Salon" } }` |
| `progress` | une barre : `{ value = 0.4, text = "4 / 10" }` |
| `image`, `web` | une image (adresse `https:` ou `data:`), une page web (`{ url = …, height = 200 }`) |
| `menu` | des éléments dans son engrenage, écrits comme `buttons` |
| `on_close` | une fonction appelée quand on la ferme par son × |
| `keep` | elle reste jusqu'à ce qu'on la ferme ; par défaut, seulement si elle a quelque chose à cliquer. Sinon, elle s'efface après 8 s |
| `urgent` | même en « Ne pas déranger » |

En « Ne pas déranger », une carte à garder (`keep`) attend et se montre à la fin ; une autre est
seulement citée dans le résumé.

Un champ inconnu est une erreur (une faute de frappe se voit). Recharger les scripts retire leurs
cartes.

### Menu, touches, minuteries

| Fonction | Ce qu'elle fait |
|---|---|
| `menu.add(libellé, fn)` | un élément sous **Scripts** ; il peut aussi être choisi dans **Réglages › Double-clic** |
| `menu.choose(élément)` | choisit un élément du menu du personnage, comme un clic : son chemin (`"Horloge/Minuteur/5 min"`) ou son id ; une erreur s'il n'y est pas |
| `menu.list()` | ces éléments : une liste de `{ id, path, label, checked }` |
| `hotkey.bind(touches, fn)` | une touche globale (`"Ctrl+Alt+K"`, `"PrintScreen"`…), ou un geste sur le personnage (`"Ctrl+DoubleClick"`) |
| `timer.after(secondes, fn)` | appelle `fn` une fois ; renvoie un id |
| `timer.every(secondes, fn)` | appelle `fn` à intervalles (au moins 0,25 s) ; renvoie un id |
| `timer.at(heure, fn)` | appelle `fn` chaque jour à cette heure : `"17:30"`, `"07:05:30"`, avec des jours en anglais : `"mon-fri 08:15"`, `"sat,sun 10:00"` ; renvoie un id. PC en veille à l'heure dite : pas de rappel en retard (au-delà de 2 minutes) |
| `timer.cancel(id)` | arrête une minuterie |

L'id d'un élément de menu vient de son libellé : renommer un élément oblige à le choisir de nouveau
dans Réglages › Double-clic.

`menu.choose` atteint tout ce que les plugins mettent au menu (Horloge, Garder éveillé, captures,
Home Assistant…), les Raccourcis, « Ne pas déranger », les personnages et les expressions. Pas les
réglages, la mise à jour ni « Quitter », ni les éléments de « Scripts ». Majuscules et minuscules
comptent pareil, et ce qui suit « · » peut être omis (« Garder éveillé · encore 20 min »). Un chemin
suit la langue de Pooka, un `id` n'en change pas. Un interrupteur déjà allumé s'éteint, comme au clic :
regardez `checked`. Pendant le chargement des scripts, au lancement, les autres plugins n'ont pas forcément
encore leur menu : appelez-le plutôt depuis un événement, une touche ou une minuterie. Pour voir la
liste dans le Journal :

```lua
for _, m in ipairs(menu.list()) do log(m.path, m.id) end
```

Un script réagit à des événements ; il n'anime pas le personnage image par image (une minuterie
répétée tient au moins 0,25 s).

### Home Assistant

Par le plugin Home Assistant, qui doit être actif et réglé : pas de jeton dans le script.

| Fonction | Ce qu'elle fait |
|---|---|
| `ha.call(action, cible?, données?)` | appelle une action : `ha.call("light.turn_on", "light.bureau", { brightness_pct = 40 })`. `cible` : une entité, une liste, ou `{ area_id = "salon" }` |
| `ha.call(action, cible, données, { response = true })` | la même, pour une action qui rend quelque chose (`weather.get_forecasts`) : renvoie sa réponse |
| `ha.state(entité)` | `{ entity, name, state, attributes, last_changed }`, de n'importe quelle entité ; `nil` si elle n'existe pas. `state` est toujours un texte (`"on"`, `"21.5"`) |

Une action refusée, ou Home Assistant déconnecté, est une erreur du script (`pcall` pour la traiter).
`ha.call` attend la fin de l'action, au plus 3 secondes. Pour réagir à un changement :
`on("ha.state", …)`.

### Progression

| Fonction | Ce qu'elle fait |
|---|---|
| `progress.set(id, titre, valeur?, texte?)` | une barre de progression près du personnage, de 0 à 1 ; sans `valeur`, elle va et vient. Le même `id` la met à jour |
| `progress.done(id, texte?)` | finie : le personnage est content |
| `progress.fail(id, texte?)` | ratée : il est triste |

### Système

| Fonction | Ce qu'elle fait |
|---|---|
| `run(commande)` | lance une commande du shell (`cmd /C` sous Windows), sans attendre ni fenêtre de console |
| `exec(commande)` | lance une commande et attend sa fin : renvoie `sortie, code` |
| `open(cible)` | ouvre un fichier, un dossier ou une adresse avec l'appli par défaut |
| `terminal(commande)` | tape la commande dans le terminal de Pooka (plugin Terminal) |
| `clipboard.get()`, `clipboard.set(texte)` | le presse-papiers (texte) |
| `http.get(url, entêtes?)` | renvoie `corps, statut` (une erreur 404 n'est pas une erreur Lua : lisez le statut) |
| `http.post(url, corps, entêtes?)` | idem ; une table en `corps` part en JSON |
| `json.encode(valeur)`, `json.decode(texte)` | JSON ⇄ tables Lua (`null` devient `nil`) |
| `log(…)`, `print(…)` | une ligne dans le Journal (`lua.log`) et dans `logs/pooka-plugin-lua.log` |

Les bibliothèques standard de Lua sont là aussi (`string`, `table`, `math`, `os`, `io`…).

## Exemples

```lua
-- Basculer une lumière de Home Assistant.
hotkey.bind("Ctrl+Alt+L", function()
  ha.call("light.toggle", "light.bureau")
  avatar.emote("wink")
end)

-- Coller le presse-papiers en majuscules.
menu.add("Presse-papiers en majuscules", function()
  clipboard.set(clipboard.get():upper())
  avatar.say("C'est fait.", "happy")
end)

-- De retour à l'ordinateur après une absence (pas au lancement de Pooka).
on("activity.present", function(e)
  if e.data.away_s then avatar.say("Re-bonjour !", "joy") end
end)

-- En visio, il se fait discret ; après, il le dit.
on("meeting.start", function() avatar.mood("sleepy") end)
on("meeting.end", function(e)
  avatar.mood("auto")
  avatar.say(("Réunion finie (%d min)."):format(e.data.seconds // 60), "happy")
end)

-- En réunion : ne pas déranger, et l'ordinateur ne se met pas en veille.
on("meeting.start", function()
  avatar.dnd(true)
  menu.choose("Garder éveillé/Sans limite")
end)
on("meeting.end", function()
  avatar.dnd(false)
  menu.choose("Garder éveillé/Non")
end)

-- Un minuteur dont on choisit la durée.
menu.add("Rappelle-moi…", function()
  avatar.ask({ title = "Te rappeler quoi ?", placeholder = "Sortir le pain" }, function(what)
    if not what then return end
    avatar.ask({ title = "Dans combien de minutes ?", type = "number", value = 10, min = 1 }, function(minutes)
      if not minutes then return end
      timer.after(minutes * 60, function()
        card.show({ title = what, urgent = true, buttons = {
          "C'est fait",
          { label = "Dans 5 min", close = true, fn = function()
            timer.after(300, function() avatar.say(what, "surprised", { urgent = true }) end)
          end },
        } })
      end)
    end)
  end)
end)

-- La fin de la journée, en semaine.
timer.at("mon-fri 17:30", function() avatar.say("C'est l'heure de fermer !", "joy") end)

-- Quelqu'un sonne (binary_sensor.sonnette dans « Autres entités suivies » du plugin Home Assistant).
on("ha.state", function(e)
  if e.data.entity == "binary_sensor.sonnette" and e.data.to == "on" then
    avatar.move("center")
    avatar.say("On sonne à la porte !", "surprised")
  end
end)

-- Un clic : il fait un clin d'œil. Lancé en mode gravité de haut : « Aïe ! »
on("avatar.click", function() avatar.emote("wink") end)
on("avatar.landed", function(e)
  if e.data.fall > 300 then avatar.say("Aïe !", "dizzy") end
end)
```

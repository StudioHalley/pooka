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

Événements utiles aujourd'hui :

| Type | Source | `data` |
|---|---|---|
| `window.focus` | plugin Contexte | `{ app, title?, window, … }` : la fenêtre passée au premier plan |
| `window.title` | plugin Contexte | `{ app, window, title }` : son titre a changé |
| `window.none` | plugin Contexte | `{}` : une appli exclue est au premier plan |
| `activity.present`, `activity.away` | plugin Contexte | présence à l'ordinateur |
| `avatar.say` | Pooka | `{ text, emotion }` : une bulle |
| `avatar.drop` | Pooka | des fichiers déposés sur le personnage |
| `plugin.started`, `plugin.stopped` | Pooka | `{ name }` |
| `update.available` | Pooka | `{ from, version, notes }` : une mise à jour |

Le Journal (menu **Journal**) montre tous les événements, avec leur `data` : le plus simple pour
savoir quoi écouter.

### Le personnage

| Fonction | Ce qu'elle fait |
|---|---|
| `avatar.say(texte, émotion?)` | une bulle, avec une expression facultative |
| `avatar.emote(émotion, secondes?)` | une expression passagère (2 s par défaut) |
| `avatar.mood(nom_ou_valeurs, options?)` | humeur de fond : `avatar.mood("happy")`, `avatar.mood({ smile = 0.8, ear = -10 })` ; options `{ talking = true, seconds = 5 }` |
| `avatar.move(où)` | `"top-left"`, `"top-right"`, `"bottom-left"`, `"bottom-right"`, `"center"`, ou `"x,y"` |

Émotions : `neutral`, `happy`, `joy`, `sad`, `angry`, `surprised`, `sleepy`, `blink`, `wink`,
`love`, `dizzy`… (celles de la commande `pooka emote`). Valeurs de `mood` : celles de la commande
`pooka mood` (voir « L'humeur de fond » dans [PLUGINS.md](../../PLUGINS.md)).

### Menu, touches, minuteries

| Fonction | Ce qu'elle fait |
|---|---|
| `menu.add(libellé, fn)` | un élément sous **Scripts** ; il peut aussi être choisi dans **Réglages › Double-clic** |
| `hotkey.bind(touches, fn)` | une touche globale (`"Ctrl+Alt+K"`, `"PrintScreen"`…), ou un geste sur le personnage (`"Ctrl+DoubleClick"`) |
| `timer.after(secondes, fn)` | appelle `fn` une fois ; renvoie un id |
| `timer.every(secondes, fn)` | appelle `fn` à intervalles (au moins 0,25 s) ; renvoie un id |
| `timer.cancel(id)` | arrête une minuterie |

L'id d'un élément de menu vient de son libellé : renommer un élément oblige à le choisir de nouveau
dans Réglages › Double-clic.

Un script réagit à des événements ; il n'anime pas le personnage image par image (une minuterie
répétée tient au moins 0,25 s).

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
-- Basculer une lumière de Home Assistant par son API, et le dire.
local HA = "http://homeassistant.local:8123"
local TOKEN = "…"   -- un jeton longue durée ; ce fichier reste sur votre ordinateur
hotkey.bind("Ctrl+Alt+L", function()
  local _, status = http.post(HA .. "/api/services/light/toggle", { entity_id = "light.bureau" },
    { Authorization = "Bearer " .. TOKEN })
  if status == 200 then avatar.emote("wink") else avatar.say("Home Assistant ne répond pas", "sad") end
end)

-- Coller le presse-papiers en majuscules.
menu.add("Presse-papiers en majuscules", function()
  clipboard.set(clipboard.get():upper())
  avatar.say("C'est fait.", "happy")
end)

-- De retour à l'ordinateur après une absence.
on("activity.present", function(e)
  avatar.say("Re-bonjour !", "joy")
end)
```

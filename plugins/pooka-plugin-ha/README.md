# pooka-plugin-ha : Home Assistant sur l'avatar

Plugin de Pooka, en Rust (un seul exécutable, sans dépendance à installer). Il se connecte à
Home Assistant par son API WebSocket, depuis le PC : aucun port n'est ouvert sur le PC, et la
connexion se rétablit seule si Home Assistant redémarre.

- **Une liste d'entités**, choisies dans une fenêtre (voir plus bas), chacune sur la carte de son
  type. Les changements arrivent aussitôt.
  - **Lecteur média** (`media_player`) : pochette, titre, artiste, état, les boutons ⏮ ⏯ ⏭ et un
    curseur de volume (🔇 quand il est coupé), qui pilotent le lecteur de la carte.
  - **Lumière qui se tamise** : Allumer / Éteindre, et un curseur de luminosité ; le relâcher règle
    la lumière, le mettre à 0 l'éteint. Une lumière qui ne fait qu'allumer et éteindre n'a que le
    bouton.
  - **Thermostat** (`climate`) : le mode et ce qu'il fait (« chauffage · chauffe »), puis en gros
    la température de la pièce et la consigne (« 20,5° Actuelle · 22° Consigne »). **−** et **+**
    changent la consigne au pas du thermostat (0,5° sinon), dans ses bornes : la carte la montre
    aussitôt, et elle part à Home Assistant 0,7 s après le dernier clic (plusieurs clics, un seul
    appel) ; sans confirmation de Home Assistant dans les 20 s, la carte reprend sa consigne à lui.
    Ensuite, un bouton par autre mode (Éteindre, Chauffer, Climatiser…, ceux que le thermostat
    connaît). En mode chaud / froid (une plage), deux curseurs (🔥 et ❄) à la place de − et + ;
    éteint, rien à régler. Le menu « Maison » garde la ligne complète (« chauffage · chauffe ·
    20,5° → 22° »).
  - **Serrure** (`lock`) : Déverrouiller quand elle est verrouillée, Verrouiller sinon, et Ouvrir
    la porte si elle sait relâcher le pêne. Ce qui ouvre la porte se confirme : le premier clic
    (ou le choix au menu) montre la carte avec Confirmer et Annuler, et sans confirmation dans les
    15 s, rien ne part.
  - **Les autres** : leur état en direct et le bouton qui convient (voir le sous-menu « Maison »).
- **Notifications** : chaque PC a son action `notify.mobile_app_pooka_<pc>`, comme un
  téléphone. Une notification fait agir l'avatar comme ses outils MCP : il parle, montre une carte
  (avec des boutons qui répondent à Home Assistant), change d'expression, se déplace, change de
  taille, montre une barre de progression (voir plus bas).
- **Sous-menu « Maison »** dans le menu de l'avatar : les lecteurs en tête (« Sonos Roam · en
  pause », qui ouvre sa carte), puis les autres entités. Chacune y a son propre sous-menu :
  d'abord l'action qui convient (Allumer / Éteindre pour `light`, `switch`, `fan`,
  `input_boolean` ; Ouvrir / Fermer pour `cover` ; Lancer pour `script` et `scene` ; les modes
  d'un thermostat ; Verrouiller / Déverrouiller pour `lock`), puis son état
  (« État : allumé · 80 % »), qui ouvre sa carte. Un capteur n'a pas d'action : une seule ligne
  « Salon · 21,0 °C », qui ouvre sa carte. Le menu suit l'état en direct. Tout se fait au
  clavier : le raccourci du menu, taper « bureau », puis Entrée sur « Éteindre ».
- **Affichage des cartes** : par défaut, celle d'un lecteur se montre à chaque morceau, celle
  d'une autre entité seulement quand on l'ouvre depuis le menu ; l'engrenage de chaque carte change
  ce mode (voir plus bas).
- **Présence au PC** : un capteur `binary_sensor.pooka_<pc>_presence` dans Home Assistant, tenu à
  jour par la source « activité » de `pooka-plugin-context` (voir plus bas).
- **Contrôle du PC** (Windows) : Home Assistant pilote le PC comme un lecteur média
  (`media_player.pooka_<pc>`) : média en cours (⏯ ⏭ ⏮), volume, sourdine, écran éteint ou
  rallumé, session verrouillée (voir plus bas).
- **Appli active** : un capteur `sensor.pooka_<pc>_active_app`, l'appli au premier plan,
  d'après la source « fenêtre active » de `pooka-plugin-context` (voir plus bas).
- **Événements pour les scripts** : chaque changement d'état d'une entité suivie est publié
  (`ha.state`), pour les scripts Lua et les autres plugins (voir plus bas).

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
   `-p pooka-plugin-ha` pour celui-ci seul ; toolchain MSVC sous Windows).
2. Dans `config.yaml` de Pooka (`%APPDATA%\pooka\config.yaml` sous Windows) :

   ```yaml
   plugins:
     - name: pooka-plugin-ha
       url: http://192.168.1.10:8123/
       token: <jeton d'accès longue durée>
       menu:                              # facultatif : entités, lecteurs compris
         - media_player.salon
         - light.cuisine
         - sensor.temperature_salon
   ```

Le jeton se crée dans Home Assistant : Profil → Sécurité → Jetons d'accès longue durée, avec un
compte administrateur (l'abonnement à un événement personnalisé l'exige). Il reste dans
`config.yaml`, hors du dépôt, et n'est transmis au plugin que par une variable d'environnement.

Tous ces réglages se changent aussi au menu de l'avatar, **Réglages › Home Assistant** : il
suffit d'une entrée `- name: pooka-plugin-ha` pour y régler l'adresse et le jeton (jamais affiché),
et choisir les entités. Le plugin est relancé aussitôt.

**Entités › Sélectionner…** ouvre une fenêtre avec toutes les entités de Home Assistant, lecteurs
compris, cochées pour celles déjà choisies : on coche, on décoche, puis Enregistrer. Des pastilles filtrent
par domaine (`light`, `media_player`, `sensor`…, avec leur nombre ; « Cochés » montre la sélection), et
le champ du haut par nom ou par id, sans tenir compte des accents ni des majuscules. Les scripts
et les automatisations n'y sont pas proposés. La liste vient de Home Assistant à la connexion : tant
que le plugin n'est pas connecté, « Ajouter… » demande l'id à la main.

Avant, les lecteurs avaient leur propre liste, `media_player` : au lancement, le plugin les passe
dans `menu`, une fois, et laisse `media_player: []`.

## Événements `ha.state` : Home Assistant dans les scripts

Quand une entité du menu change d'état, le plugin publie l'événement `ha.state` :
`{ entity, name, from, to, attributes }` (`attributes` : ceux du nouvel état). Un simple
changement d'attribut (titre d'un morceau, volume) ne compte pas. Pour suivre une entité sans la
mettre au menu (capteur de porte, sonnette, lave-linge…), ajoutez-la à **Réglages › Home
Assistant › Autres entités suivies**, ou dans `config.yaml` :

```yaml
    events:
      - binary_sensor.sonnette
      - sensor.lave_linge_etat
```

Avec le plugin Scripts Lua :

```lua
on("ha.state", function(e)
  if e.data.entity == "sensor.lave_linge_etat" and e.data.to == "fini" then
    avatar.say("La lessive est finie !", "joy")
  end
end)
```

## Agir sur Home Assistant depuis un script

```lua
ha.call("light.toggle", "light.bureau")
if ha.state("sensor.salon").state == "21" then avatar.say("Il fait bon.") end
```

Le script n'a pas besoin du jeton : ce plugin fait l'appel avec le sien. Toutes les entités et
toutes les actions auxquelles ce jeton donne droit sont permises, serrures comprises, sans la
confirmation demandée sur la carte. Voir le [mode d'emploi des scripts](../pooka-plugin-lua/README.md).

Pour un autre plugin, c'est le service `ha` (requête `pooka/service`, voir
[PLUGINS.md](../../PLUGINS.md)). `request` : `{ call, target?, data?, response? }` ou `{ state: entité }`.

## Notifications : l'avatar piloté par Home Assistant

Pooka s'enregistre comme une appli compagnon (voir « Présence au PC ») qui reçoit les
notifications : Home Assistant crée l'action `notify.mobile_app_pooka_<pc>`
(`notify.mobile_app_pooka_desktop` pour « Pooka DESKTOP »). Elles arrivent par la connexion
WebSocket du plugin (le « local push » des applis compagnon) : ni serveur de push, ni port ouvert.
Rien à régler : `notify` est vrai par défaut (Réglages › Home Assistant › Notifications).

Une notification, c'est un appel des outils MCP de l'avatar :

```yaml
action: notify.mobile_app_pooka_desktop
data:
  message: La laveuse a fini son cycle.   # la bulle (say)
  title: Lessive                          # facultatif : une carte plutôt qu'une bulle
  data:
    emotion: happy           # expression : happy, joy, sad, surprised, love, thinking…
    seconds: 5               # durée de l'expression sans bulle (3 par défaut, 0 : jusqu'au suivant)
    move: bottom-right       # top-left, top-right, bottom-left, bottom-right, center, ou { x, y }
    resize: 150%             # 200 (plus grand côté, en pixels) ou 150% (de la taille actuelle)
```

- **Rien à dire** : un `message` vide n'affiche rien et applique seulement `data` (se déplacer,
  changer d'expression…). Les commandes (`message: command_…`) ne font pas parler l'avatar non
  plus : celles du PC sont exécutées (voir « Contrôle du PC »), celles des applis Android ignorées,
  et un groupe `notify` qui contient téléphones et PC marche pour les deux.
- **Carte** : avec un `title`, des `actions`, une barre ou un `tag`. Elle s'efface après 8 s, sauf
  avec des boutons ou `sticky: true` : elle reste jusqu'à ce qu'on la ferme.
- **`urgent: true`** (ou `push: { interruption-level: critical }`, comme sur iOS) : elle passe même
  en « Ne pas déranger ».
- **Boutons** (`actions`), au format des applis compagnon. Un clic ferme la carte et déclenche
  `mobile_app_notification_action` (`action`, `message`, `title`, `tag`) ; le × déclenche
  `mobile_app_notification_cleared`. Les automatisations écrites pour un téléphone marchent
  telles quelles :

  ```yaml
  - action: notify.mobile_app_pooka_desktop
    data:
      title: Garage
      message: La porte est ouverte depuis 10 min. La fermer ?
      data:
        tag: garage
        actions:
          - action: CLOSE_GARAGE
            title: Fermer
          - action: IGNORE
            title: Laisser
  - wait_for_trigger:
      - trigger: event
        event_type: mobile_app_notification_action
        event_data:
          action: CLOSE_GARAGE
    timeout: "00:10:00"
  ```

- **`tag`** : une notification du même `tag` remplace la carte ; `message: clear_notification`
  avec ce `tag` la retire.
- **Barre de progression**, comme sur Android : `progress` sur `progress_max` (100 par défaut),
  `progress_indeterminate: true`. À 100 %, la barre se termine ; avec le même `tag`, chaque envoi
  la fait avancer.

PC éteint ou Pooka arrêté, Home Assistant ne peut pas livrer la notification : l'action échoue
(« not connected to local push notifications »). Dans une automatisation qui doit continuer,
ajouter `continue_on_error: true`.

Pas encore : `behavior: textInput` (réponse tapée), `uri` d'un bouton, image.

L'ancien événement `pooka_notify` marche toujours, et fait parler tous les PC à la fois :

```yaml
action:
  - event: pooka_notify
    event_data:
      message: "La laveuse a fini son cycle."
      title: "Lessive"        # facultatif : une carte plutôt qu'une bulle
      emotion: happy          # facultatif
```

## Présence au PC

Pooka s'enregistre dans Home Assistant comme une appli compagnon (intégration `mobile_app`,
présente dans la configuration par défaut) : rien à configurer côté Home Assistant. Le même
appareil reçoit les notifications (voir plus haut). L'appareil
« Pooka <nom du PC> » apparaît sous Paramètres → Appareils et services → Mobile App, avec le
capteur « Presence » :

- `on` : quelqu'un se sert du PC ; `off` : rien au clavier ni à la souris depuis `idle` secondes
  (5 min par défaut), session verrouillée, ou Pooka arrêté ;
- attributs : `idle_s` (secondes depuis la dernière entrée), `locked`, `reason` (`idle`, `locked`
  ou `stopped`), `last_seen` (dernier signe de vie, en UTC).

Pour l'activer, la source et la destination :

```yaml
plugins:
  - name: pooka-plugin-ha
    # url, token… comme plus haut
    presence: true
    device_name: pooka Bureau     # facultatif ; « pooka <nom du PC> » par défaut
  - name: pooka-plugin-context
    activity: true
```

L'enregistrement est gardé dans `data/pooka-plugin-ha/mobile_app.json`, à côté de `config.yaml` :
un seul appareil par PC. Supprimer l'appareil dans Home Assistant le fait recréer au prochain
signe de vie. Après un échec (Home Assistant injoignable…), Pooka attend 1 min, puis 2, 4… jusqu'à
1 h avant de réessayer.

## Appli active

Le même appareil peut avoir un capteur « Active app » (`sensor.pooka_<pc>_active_app`) :

- état : le nom de l'appli au premier plan (« Visual Studio Code », « Google Chrome »…), jamais
  le titre de sa fenêtre, même si le plugin context publie les titres ; inconnu (`unknown`) sans
  fenêtre active lisible, et quand Pooka s'arrête ;
- attributs : `exe` (nom de l'exécutable, `Code.exe`), `since` (depuis quand, en UTC) ;
- une appli ne compte qu'après 2 s au premier plan : Alt+Tab, le menu Démarrer ou un passage
  éclair ailleurs ne changent rien.

Désactivé par défaut, comme chaque source : une chronologie des applis en dit long, même chez
soi. Pour l'activer (la source « fenêtre active » du plugin context marche toujours) :

```yaml
plugins:
  - name: pooka-plugin-ha
    # url, token… comme plus haut
    active_app: true
  - name: pooka-plugin-context
```

Limites : un PC coupé net laisse le dernier état (`last_seen` dit depuis quand il n'a plus donné
signe de vie). Avec Home Assistant Cloud (Nabu Casa), l'enregistrement passe aussi par Nabu Casa :
s'il est injoignable depuis Home Assistant, l'enregistrement échoue (erreur 500) et Pooka
réessaie plus tard.

## Contrôle du PC : un lecteur média dans Home Assistant

Windows seulement pour l'instant. Avec **Réglages › Home Assistant › Contrôle du PC**
(`remote_control: true`, `false` par défaut), Home Assistant pilote ce PC :

- **Média en cours** : celui du volet média de Windows (Spotify, un onglet de Chrome, VLC…) ;
  lecture, pause, suivant, précédent, arrêt ;
- **Volume** et **sourdine** de la sortie audio par défaut (celle du moment : un casque branché
  la remplace) ;
- **Écran** : l'éteindre (comme son bouton : la souris ou le clavier le rallument), le rallumer ;
- **Verrouiller** la session.

Le menu de l'avatar gagne un sous-menu **PC** : ⏯ Lecture / pause, ⏭ Suivant, ⏮ Précédent,
Volume − et + (5 % à la fois), couper / remettre le son, éteindre l'écran, verrouiller la session,
exécutés sur place. Un plugin qui relaie le menu (`menu_watch`, voir `PLUGINS.md`) peut aussi en
faire une télécommande, sur une page web du téléphone par exemple.

Le même appareil gagne un capteur « Media » (`sensor.pooka_<pc>_media`), relu chaque seconde :
état `playing`, `paused` ou `idle` (`off` quand Pooka s'arrête), attributs `media_title`,
`media_artist`, `media_album_name`, `app_name` (`Spotify`), `app_id` (le nom donné par Windows,
`Spotify.exe`), `volume_level` (de 0 à 1), `is_volume_muted`, `screen` (`on`, `off`, `dimmed`).

Les commandes arrivent comme des notifications (il faut donc `notify`, vrai par défaut), au format
des commandes de l'appli Android :

```yaml
action: notify.mobile_app_pooka_desktop
data:
  message: command_media
  data:
    media_command: play_pause   # play, pause, play_pause, next, previous, stop
```

| `message` | `data` |
| --- | --- |
| `command_media` | `media_command` : `play`, `pause`, `play_pause`, `next`, `previous`, `stop` |
| `command_volume_level` | `command` : de 0 à 100 |
| `command_volume_mute` | `command` : `true`, `false` ; sans : bascule |
| `command_screen_off`, `command_screen_on` | |
| `command_lock` | |
| `command_update_sensors` | renvoie tous les capteurs |

Sans `remote_control`, elles sont ignorées (et notées dans le journal).

### Intégration Pooka : `media_player` et bouton « Lock »

L'appli compagnon (`mobile_app`) ne crée que des capteurs. L'intégration `pooka`, dans
[`custom_components/pooka`](custom_components/pooka), ajoute à chaque PC où le contrôle est activé,
dans le même appareil :

- `media_player.pooka_<pc>` : lecture, pause, suivant…, volume, sourdine ; « éteindre » et
  « allumer » sont l'écran. État : celui du média, `off` quand l'écran est éteint et que rien ne
  joue, indisponible quand Pooka est arrêté ;
- `button.pooka_<pc>_lock` : verrouille la session.

Pour l'installer, copier le dossier `custom_components/pooka` dans `custom_components/` du dossier
de configuration de Home Assistant (partage Samba `\\<home assistant>\config`, module SSH…),
redémarrer Home Assistant, puis Paramètres → Appareils et services → Ajouter une intégration →
« Pooka ». Rien à régler : les PC sont trouvés seuls, et un PC dont le contrôle est activé plus
tard apparaît aussitôt.

## Affichage des cartes

Chaque carte, lecteur ou entité, a son mode d'affichage, choisi dans son engrenage (en haut à
droite, à gauche du ×) et gardé d'un lancement à l'autre :

- **Toujours affichée** : la carte reste à côté de l'avatar. Pour une entité : un capteur, une
  lumière… toujours sous les yeux, dès le lancement ;
- **Seulement aux événements** (par défaut pour un lecteur) : elle apparaît en fondu quand il se
  passe quelque chose, puis disparaît après 8 s (pas tant que la souris est dessus). Pour un
  lecteur : le morceau change, la lecture démarre ou s'arrête. Pour une entité : son état change
  (allumée, éteinte, ouverte…), pas un simple attribut ;
- **Ne pas afficher** (par défaut pour une entité) : elle ne vient que si on l'ouvre depuis le
  sous-menu « Maison ».

Ouverte depuis le sous-menu « Maison », une carte reste jusqu'à ce qu'on la ferme, quel que soit
son mode. Chaque lecteur y est en tête (« Sonos Roam · en pause ») ; s'il est éteint, l'avatar le
dit. Le × ferme la carte : en mode « Toujours affichée » ou « Seulement aux événements », elle
revient au prochain événement.

La carte d'un lecteur disparaît quand il est éteint, en veille ou injoignable. Erreurs et état de
la connexion dans `logs/pooka-plugin-ha.log`, à côté de `config.yaml`.

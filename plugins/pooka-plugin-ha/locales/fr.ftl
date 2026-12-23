# pooka-plugin-ha, en français (format Fluent ; voir LOCALES.md à la racine du dépôt).

## États des lecteurs média

state-playing = en lecture
state-paused = en pause
state-idle = inactif
state-buffering = chargement
state-off = éteint
state-standby = en veille
state-unavailable = indisponible
state-unknown = inconnu
player-muted = muet
player-volume = volume { $percent } %
player-no-card = { $name } est { $state } : pas de carte à montrer.

## États des entités du menu

entity-active = actif
entity-inactive = inactif
entity-on = allumé
entity-off = éteint
entity-open = ouvert
entity-opening = s'ouvre
entity-closed = fermé
entity-closing = se ferme
entity-locked = verrouillé
entity-unlocked = déverrouillé
entity-locking = se verrouille
entity-unlocking = se déverrouille
entity-jammed = bloqué
entity-home = à la maison
entity-not-home = absent
# Une lumière allumée et sa luminosité.
entity-brightness = { $state } · { $percent } %
# Séparateur des décimales d'une mesure (« 22,5 °C »).
decimal-separator = ,
entity-state-line = État : { $state }

## Thermostats

# Le mode, dans l'état de la carte.
climate-off = éteint
climate-heat = chauffage
climate-cool = climatisation
climate-heat_cool = chaud / froid
climate-auto = auto
climate-dry = déshumidification
climate-fan_only = ventilation
# Ce qu'il fait en ce moment.
climate-heating = chauffe
climate-cooling = refroidit
# Température, puis consigne : « 20,5° → 22° ».
climate-temperatures = { $current } → { $target }
# Sous les températures en gros de la carte d'un thermostat.
climate-current = Actuelle
climate-target = Consigne
# Les boutons des modes.
hvac-off = Éteindre
hvac-heat = Chauffer
hvac-cool = Climatiser
hvac-heat_cool = Chaud / froid
hvac-auto = Auto
hvac-dry = Déshumidifier
hvac-fan_only = Ventiler

## Actions et menu

action-turn-off = Éteindre
action-turn-on = Allumer
action-close = Fermer
action-open = Ouvrir
action-run = Lancer
action-lock = Verrouiller
action-unlock = Déverrouiller
# Serrure qui relâche le pêne.
action-unlatch = Ouvrir la porte
action-confirm = Confirmer
action-cancel = Annuler
confirm-unlock = Vraiment déverrouiller ?
confirm-open = Vraiment ouvrir la porte ?
menu-home = Maison

## Réglages

settings-label = Home Assistant
setting-url = Adresse
setting-url-help = Adresse de Home Assistant, vue depuis ce PC.
setting-token = Jeton d'accès
setting-token-help = Jeton d'accès longue durée : dans Home Assistant, Profil → Sécurité, avec un compte administrateur.
setting-menu = Entités
setting-menu-help = Entité du sous-menu « Maison », avec sa carte (un lecteur média a la sienne), par son id.
setting-events = Autres entités suivies
setting-events-help = Les changements d'état des entités du menu sont publiés (événement ha.state, pour les scripts Lua) ; ajoutez ici celles qui n'y sont pas : capteur de porte, sonnette, lave-linge…
setting-presence = Présence au PC
setting-active-app = Appli active
setting-device-name = Nom de l'appareil
setting-device-name-help = Nom de ce PC dans Home Assistant (appli compagnon).
setting-notify = Notifications
setting-notify-help = Recevoir les notifications de Home Assistant : action notify.mobile_app_… de cet appareil.
setting-remote-control = Contrôle du PC
setting-remote-control-help = Home Assistant pilote ce PC (média en cours, volume, écran, verrouillage), et le sous-menu « PC » en fait autant (Windows). Les commandes de Home Assistant passent par les notifications.

## Notifications de Home Assistant

notice-close = Fermer

## Sous-menu « PC » (contrôle du PC)

menu-pc = PC
pc-play-pause = ⏯ Lecture / pause
pc-next = ⏭ Suivant
pc-previous = ⏮ Précédent
pc-volume-down = 🔉 Volume −
pc-volume-up = 🔊 Volume +
pc-mute = 🔇 Couper / remettre le son
pc-screen-off = Éteindre l'écran
pc-lock = Verrouiller la session

## Demandes des scripts (service « ha »)

service-offline = Home Assistant est déconnecté
service-bad-call = action illisible « { $call } » (exemple : light.toggle)
service-bad-entity = entité illisible « { $entity } » (exemple : light.bureau)

# pooka-plugin-ha, in English (Fluent format; see LOCALES.md at the root of the repository).

## États des lecteurs média

state-playing = playing
state-paused = paused
state-idle = idle
state-buffering = buffering
state-off = off
state-standby = standby
state-unavailable = unavailable
state-unknown = unknown
player-muted = muted
player-volume = volume { $percent }%
player-no-card = { $name } is { $state }: no card to show.

## États des entités du menu

entity-active = on
entity-inactive = off
entity-on = on
entity-off = off
entity-open = open
entity-opening = opening
entity-closed = closed
entity-closing = closing
entity-locked = locked
entity-unlocked = unlocked
entity-locking = locking
entity-unlocking = unlocking
entity-jammed = jammed
entity-home = home
entity-not-home = away
# Une lumière allumée et sa luminosité.
entity-brightness = { $state } · { $percent }%
# Séparateur des décimales d'une mesure (« 22,5 °C »).
decimal-separator = .
entity-state-line = State: { $state }

## Thermostats

# The mode, in the card's state.
climate-off = off
climate-heat = heat
climate-cool = cool
climate-heat_cool = heat/cool
climate-auto = auto
climate-dry = dry
climate-fan_only = fan only
# What it is doing right now.
climate-heating = heating
climate-cooling = cooling
# Temperature, then target: "20.5° → 22°".
climate-temperatures = { $current } → { $target }
# Under the big temperatures on a thermostat card.
climate-current = Current
climate-target = Target
# The mode buttons.
hvac-off = Turn off
hvac-heat = Heat
hvac-cool = Cool
hvac-heat_cool = Heat/cool
hvac-auto = Auto
hvac-dry = Dry
hvac-fan_only = Fan only

## Actions et menu

action-turn-off = Turn off
action-turn-on = Turn on
action-close = Close
action-open = Open
action-run = Run
action-lock = Lock
action-unlock = Unlock
# A lock that releases the latch.
action-unlatch = Open the door
action-confirm = Confirm
action-cancel = Cancel
confirm-unlock = Really unlock?
confirm-open = Really open the door?
menu-home = Home

## Réglages

settings-label = Home Assistant
setting-url = Address
setting-url-help = Address of Home Assistant, as seen from this PC.
setting-token = Access token
setting-token-help = Long-lived access token: in Home Assistant, Profile → Security, with an administrator account.
setting-menu = Entities
setting-menu-help = An entity of the “Home” submenu, with its card (a media player has its own), by its id.
setting-events = Other watched entities
setting-events-help = State changes of the menu’s entities are published (ha.state event, for Lua scripts); add here those that are not in it: door sensor, doorbell, washing machine…
setting-presence = Presence at the PC
setting-active-app = Active app
setting-device-name = Device name
setting-device-name-help = Name of this PC in Home Assistant (companion app).
setting-notify = Notifications
setting-notify-help = Receive notifications from Home Assistant: this device's notify.mobile_app_… action.
setting-remote-control = PC control
setting-remote-control-help = Home Assistant controls this PC (current media, volume, screen, lock), and so does the “PC” submenu (Windows). Commands from Home Assistant come through notifications.

## Notifications from Home Assistant

notice-close = Close

## “PC” submenu (PC control)

menu-pc = PC
pc-play-pause = ⏯ Play / pause
pc-next = ⏭ Next
pc-previous = ⏮ Previous
pc-volume-down = 🔉 Volume −
pc-volume-up = 🔊 Volume +
pc-mute = 🔇 Mute / unmute
pc-screen-off = Turn off the screen
pc-lock = Lock the session

## Requests from scripts (“ha” service)

service-offline = Home Assistant is disconnected
service-bad-call = unreadable action “{ $call }” (example: light.toggle)
service-bad-entity = unreadable entity “{ $entity }” (example: light.office)

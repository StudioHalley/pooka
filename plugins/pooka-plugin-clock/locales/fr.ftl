# pooka-plugin-clock, en français (format Fluent ; voir LOCALES.md à la racine du dépôt).

## Menu de l'avatar

menu-title = Horloge
menu-clock = Heure
menu-stopwatch = Chronomètre
menu-timer = Minuteur
menu-timer-custom = Autre durée…
menu-alarm = Alarme
menu-alarm-new = Nouvelle alarme…
# Une alarme qui sonne tous les jours, par exemple « 07:30 · tous les jours ».
menu-alarm-daily = { $time } · tous les jours

## Durées

time-hours = { $n } h
time-minutes = { $n } min
time-seconds = { $n } s

## Carte de l'heure

# Par exemple « jeudi 12 novembre 2026 ».
clock-date = { $weekday } { $day } { $month } { $year }
weekday-1 = lundi
weekday-2 = mardi
weekday-3 = mercredi
weekday-4 = jeudi
weekday-5 = vendredi
weekday-6 = samedi
weekday-7 = dimanche
month-1 = janvier
month-2 = février
month-3 = mars
month-4 = avril
month-5 = mai
month-6 = juin
month-7 = juillet
month-8 = août
month-9 = septembre
month-10 = octobre
month-11 = novembre
month-12 = décembre

## Carte du minuteur

# La durée demandée, par exemple « 5 min ».
timer-of = Minuteur de { $time }
timer-paused = Minuteur de { $time } · en pause
timer-done = Terminé
timer-ended = Le minuteur de { $time } est terminé !
timer-ask = Minuteur
timer-ask-help = Une durée : 5 (minutes), 1:30, 90s, 1h30…
timer-invalid = Je n'ai pas compris cette durée.

## Carte du chronomètre

stopwatch-title = Chronomètre
stopwatch-paused = Chronomètre · en pause
# Un temps au dixième de seconde, par exemple « 00:12,4 ».
stopwatch-tenths = { $time },{ $tenths }
# Le dernier tour, par exemple « Tour 3 : 00:05,1 ».
stopwatch-lap = Tour { $number } : { $time }

## Carte d'une alarme

# Le temps qui reste, par exemple « 8 h 12 min ».
alarm-in = Alarme dans { $time }
alarm-in-daily = Alarme dans { $time } · tous les jours
alarm-ringing = Alarme
alarm-say = Il est { $time } !
alarm-ask = Alarme
alarm-ask-help = Une heure : 7:30, 7h30, 19h…
alarm-invalid = Je n'ai pas compris cette heure.
alarm-daily = Sonner tous les jours
alarm-once = Sonner une seule fois

## Boutons

action-start = Démarrer
action-pause = Pause
action-resume = Reprendre
action-add-minute = + 1 min
action-cancel = Annuler
action-stop = Arrêter
action-restart = Relancer
action-lap = Tour
action-reset = Remettre à zéro
action-close = Fermer
action-delete = Supprimer
action-snooze = Dans 5 min
action-add = Ajouter

## Réglages

settings-label = Horloge
setting-seconds = Secondes sur la carte de l'heure
setting-format = Format de l'heure
setting-format-24h = 24 heures
setting-format-12h = 12 heures (AM / PM)
setting-sound = Sonnerie
setting-sound-help = Sans cette case, un minuteur ou une alarme ne fait que se montrer, sans son.

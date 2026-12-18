# pooka-plugin-clock, in English (Fluent format; see LOCALES.md at the root of the repository).

## Avatar menu

menu-title = Clock
menu-clock = Time
menu-stopwatch = Stopwatch
menu-timer = Timer
menu-timer-custom = Other duration…
menu-alarm = Alarm
menu-alarm-new = New alarm…
# An alarm that rings every day, for example "07:30 · every day".
menu-alarm-daily = { $time } · every day

## Durations

time-hours = { $n } h
time-minutes = { $n } min
time-seconds = { $n } s

## Time card

# For example "Thursday, 12 November 2026".
clock-date = { $weekday }, { $day } { $month } { $year }
weekday-1 = Monday
weekday-2 = Tuesday
weekday-3 = Wednesday
weekday-4 = Thursday
weekday-5 = Friday
weekday-6 = Saturday
weekday-7 = Sunday
month-1 = January
month-2 = February
month-3 = March
month-4 = April
month-5 = May
month-6 = June
month-7 = July
month-8 = August
month-9 = September
month-10 = October
month-11 = November
month-12 = December

## Timer card

# The requested duration, for example "5 min".
timer-of = { $time } timer
timer-paused = { $time } timer · paused
timer-done = Done
timer-ended = The { $time } timer is done!
timer-ask = Timer
timer-ask-help = A duration: 5 (minutes), 1:30, 90s, 1h30…
timer-invalid = I didn't understand that duration.

## Stopwatch card

stopwatch-title = Stopwatch
stopwatch-paused = Stopwatch · paused
# A time to the tenth of a second, for example "00:12.4".
stopwatch-tenths = { $time }.{ $tenths }
# The last lap, for example "Lap 3: 00:05.1".
stopwatch-lap = Lap { $number }: { $time }

## Alarm card

# The time left, for example "8 h 12 min".
alarm-in = Alarm in { $time }
alarm-in-daily = Alarm in { $time } · every day
alarm-ringing = Alarm
alarm-say = It's { $time }!
alarm-ask = Alarm
alarm-ask-help = A time: 7:30, 7:30 pm, 19h…
alarm-invalid = I didn't understand that time.
alarm-daily = Ring every day
alarm-once = Ring only once

## Buttons

action-start = Start
action-pause = Pause
action-resume = Resume
action-add-minute = + 1 min
action-cancel = Cancel
action-stop = Stop
action-restart = Restart
action-lap = Lap
action-reset = Reset
action-close = Close
action-delete = Delete
action-snooze = In 5 min
action-add = Add

## Settings

settings-label = Clock
setting-seconds = Seconds on the time card
setting-format = Time format
setting-format-24h = 24 hours
setting-format-12h = 12 hours (AM / PM)
setting-sound = Ring
setting-sound-help = Without this box, a timer or an alarm only shows up, with no sound.

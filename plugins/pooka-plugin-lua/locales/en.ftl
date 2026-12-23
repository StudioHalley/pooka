# pooka-plugin-lua, in English (Fluent format; see LOCALES.md at the root of the repository).

## Avatar menu

menu-title = Scripts
menu-reload = Reload scripts
menu-open = Open the scripts folder

## Cards

# The × of a card whose script wants to know it is being closed.
card-close = Close

## Settings

settings-label = Lua scripts
setting-dir = Scripts folder
setting-dir-placeholder = scripts/, next to config.yaml
setting-dir-help = The .lua files in this folder are run, and reloaded as soon as they change. Empty: the scripts/ folder next to config.yaml.

## Avatar bubbles

# After a reload: how many scripts loaded without error.
reloaded = { $count ->
    [0] No script loaded.
    [one] One script loaded.
   *[other] { $count } scripts loaded.
}
# The error names the file and line, for example "bureau.lua:3: attempt to call a nil value".
script-error = Script error: { $error }
open-failed = Cannot open the scripts folder: { $error }

## Errors

error-api = the scripts API could not be set up: { $error }
error-read = cannot read { $file }: { $error }
error-too-long = script stopped after { $seconds } s of computing (an endless loop?)
error-delay = invalid delay: { $seconds }
# The expected format stays in English: it is what one types in the script.
error-at = timer.at: unreadable time "{ $when }" (examples: "17:30", "mon-fri 08:15", "sat,sun 10:00")
error-mood-arg = avatar.mood: a name or a table, not { $kind }
error-hotkey-taken = hotkey.bind: "{ $keys }" is already taken by a script
error-size = avatar.resize: unreadable size “{ $size }” (examples: 150, "120%")
error-menu = menu.choose: “{ $item }” is not in the menu (see menu.list)
error-no-answer = Pooka did not answer
error-key = { $function }: unknown field “{ $key }”
error-card-item = { $field }: each item is a label, or a table with its label and function
error-ask-arg = avatar.ask: a question (text or table), then a function
error-ask-type = avatar.ask: unknown type “{ $kind }” (text, number, secret, choice, bool, range)
error-ha-off = ha: the Home Assistant plugin is not running or not set up (Settings › Home Assistant)
error-json = json.decode: { $error }

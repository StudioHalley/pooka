# pooka-plugin-lua, in English (Fluent format; see LOCALES.md at the root of the repository).

## Avatar menu

menu-title = Scripts
menu-reload = Reload scripts
menu-open = Open the scripts folder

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

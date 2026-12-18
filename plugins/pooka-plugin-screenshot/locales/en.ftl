# pooka-plugin-screenshot, in English (Fluent format; see LOCALES.md at the root of the repository).

menu-capture = Screenshot
menu-window = Screenshot - window
menu-region = Screenshot - selection
settings-label = Screenshots
setting-dir = Folder
setting-dir-default = captures, next to config.yaml
setting-dir-help = Folder for the screenshots, created if needed. A relative path starts from config.yaml's folder.
card-title = Screenshot
# The first screenshot, and how many more screens.
card-more-screens = { $count ->
    [one] { $name } (+{ $count } screen)
   *[other] { $name } (+{ $count } screens)
}
action-annotate = Annotate
action-open = Open
action-folder = Folder
action-copy = Copy
capture-failed = Screenshot failed: { $error }
copy-failed = Copy failed: { $error }
copied = Screenshot copied.
no-screens = screens not found: { $error }
cannot-capture = cannot capture: { $error }
clipboard-error = clipboard: { $error }
error-in = { $what }: { $error }
region-title = pooka: select an area
annotate-failed = Cannot open the editor: { $error }
setting-print-screen = Print Screen key
setting-print-screen-help = What the Print Screen key does, from any app. On Windows 11, the Windows Snipping Tool keeps it: Pooka offers to take it away, and gives it back with “Nothing”.
print-screen-off = Nothing
print-screen-card-title = Print Screen key
print-screen-card-body = The Windows Snipping Tool keeps the Print Screen key. Take it away? This changes the Windows setting “Use the Print screen key to open screen capture”; it comes back with “Nothing” in Settings › Screenshots.
print-screen-take = Give it to Pooka
print-screen-keep = Leave it to Windows
print-screen-taken = The Print Screen key is mine now!
print-screen-failed = Windows setting not changed: { $error }
no-window = no window to capture

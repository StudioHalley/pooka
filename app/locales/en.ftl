# Texts of the Pooka core, its page (avatar, Log) and pooka-mcp's bubbles, in English.
# Fluent format: https://projectfluent.org/fluent/guide/ ; adding a language: LOCALES.md.

# Name of the language, in the language itself (menu “Settings › Language”).
language-name = English

## Common

yes = Yes
no = No
# An error and what it is about (a file, a menu item…).
error-in = { $what }: { $error }

## Avatar menu

menu-shortcuts = Shortcuts
menu-show = Show the avatar
menu-dnd = Do not disturb
dnd-on = Until I turn it off
dnd-hour = For 1 hour
dnd-meeting = During this meeting
dnd-source-cli = Command line
dnd-summary = { $count ->
    [one] { $count } missed message
   *[other] { $count } missed messages
}
menu-say = Say something
menu-character = Character
menu-expression = Expression
menu-resize = Resize
menu-follow = Follow the mouse
menu-autostart = Start at login
menu-update = Check for updates
menu-journal = Log (debug)
menu-quit = Quit
menu-filter = Type to filter…
menu-no-result = No results

# Settings › MCP, for AI agents: each item copies what to paste in an agent.
mcp-menu = MCP, for AI agents
mcp-claude-plugin = Claude Code plugin (reactions, permissions)
mcp-claude = Command for Claude Code
mcp-copilot = Command for GitHub Copilot CLI
mcp-gemini = Command for Gemini CLI
mcp-codex = Command for Codex
mcp-json = JSON for Claude Desktop, VS Code, Cursor…
mcp-path = Path of pooka-mcp
mcp-copied = Copied! Paste it in a terminal, then restart the agent.
mcp-copied-plugin = Copied! Paste these two lines in Claude Code, one at a time.
mcp-copied-path = Path of pooka-mcp copied.
mcp-copy-failed = Couldn't copy: { $error }

# Expressions (“Expression” submenu).
face-auto = Automatic
face-neutral = Neutral
face-blink = Blink
face-look_left = Look left
face-look_right = Look right
face-happy = Happy
face-joy = Joy
face-sad = Sad
face-angry = Angry
face-surprised = Surprised
face-sleepy = Sleepy
face-wink = Wink
face-love = Love
face-dizzy = Dizzy
face-suspicious = Suspicious
face-thinking = Thinking

## Settings

settings = Settings
setting-hotkey = Menu shortcut
setting-hotkey-help = Opens the avatar's menu from any app. For example Ctrl+Shift+M; Win is the Windows key (Cmd on macOS).
setting-updates = Updates
updates-stable = Stable
updates-beta = Beta
updates-off = Off
setting-animations = Character animations
setting-ffmpeg = ffmpeg
setting-ffmpeg-help = Free program some plugins use, to record the screen for instance. Path of the executable or of its folder; empty: the one in the PATH.
# In place of ffmpeg's path, in the menu.
ffmpeg-missing = not found
ffmpeg-not-found = I can't find ffmpeg here: { $path }
setting-gravity = Gravity mode
setting-walk = Walk mode
setting-dnd-meetings = Do not disturb during meetings
setting-agent-urgent = Urgent messages from agents
setting-teleport = Teleport mode
# What a double-click on the avatar does: the usual reaction, or a menu item.
setting-double-click = Double-click
double-click-react = Reaction (default)
setting-language = Language
# The system's language, which Pooka follows as long as none is chosen.
language-auto = System language ({ $name })
# A setting and its value, in the menu.
setting-value = { $label }: { $value }
setting-secret-set = set
setting-secret-unset = not set
setting-remove = Remove
setting-add = Add…
# A list whose possible values the plugin knows: they are ticked in a window.
setting-select = Select…
setting-default = Default: { $value }
setting-add-title = { $label }: add
setting-out-of-range = out of range
setting-unexpected = unexpected value
setting-hotkey-unavailable = shortcut unavailable: { $error }
setting-saved = { $label }: saved.
setting-not-saved = { $label }: config.yaml unchanged ({ $error }).
yaml-no-plugin = plugin entry { $plugin } not found
yaml-bad-list = `{ $key }`: unreadable list
yaml-complex-list = `{ $key }`: list too complex, edit it by hand
yaml-not-list = `{ $key }` is not a list
# Settings › Plugins: one checkbox per plugin, under its name (`plugin-label-<plugin>`).
settings-plugins = Plugins
plugin-label-pooka-plugin-chat = Chat (OpenAI-compatible server)
plugin-label-pooka-plugin-clock = Clock
plugin-label-pooka-plugin-context = Context (active window)
plugin-label-pooka-plugin-files = Dropped files
plugin-label-pooka-plugin-ha = Home Assistant
plugin-label-pooka-plugin-keep-awake = Keep awake
plugin-label-pooka-plugin-lua = Lua scripts
plugin-label-pooka-plugin-notifications = Notifications
plugin-label-pooka-plugin-screenshot = Screenshots
plugin-label-pooka-plugin-terminal = Terminal
plugin-label-pooka-plugin-tts = Text to speech
plugin-label-pooka-plugin-web = Web (mini apps)
plugin-toggle-failed = { $plugin }: config.yaml not changed ({ $error }).

## Cards

button-ok = OK
button-cancel = Cancel
button-add = Add
button-save = Save
button-close = Close
# Gear of a plugin card: its menu, and how it is shown.
card-options = Card options
card-display-always = Always shown
card-display-events = Only on events
card-display-hidden = Don't show
# Where the card lives, like the terminal modes: in the avatar's stack, or detached in its own window.
card-placement-mini = Mini (next to the avatar)
card-placement-normal = Normal (free window)
card-placement-on-top = On top (free window)
card-keyboard = Keyboard: type in this page (click again to give it back)
# Progress bars waiting for their turn.
live-more = + { $count } more running
field-range = Between { $min } and { $max }
field-min = At least { $min }
field-max = At most { $max }
field-unchanged = Unchanged if empty
field-show = Show
field-hide = Hide
field-start = Start
field-end = End
field-number = A number, please

## Resize

resize-help-size = Wheel or + and −: size
resize-help-keys = Click or Enter: keep · Esc: cancel

## Core messages

autostart-failed = Start at login: { $error }
autostart-ask-title = Start Pooka when you log in?
autostart-ask-body = You can change your mind later in the settings, from the avatar's menu.
autostart-unsupported = not on this system yet
home-missing = home folder not found
hotkey-unavailable = Shortcut “{ $keys }” unavailable: { $error }
profile-missing = Character “{ $name }” not found: neither shipped with Pooka nor among the profiles in { $path }.
profile-no-neutral = No “neutral” variant (for example character_neutral.svg).
reply-refused = Reply file refused: { $path }
state-timeout = The avatar did not answer in time (state).
mcp-moved = pooka-app mcp: the MCP server is now pooka-mcp, next to pooka-app.
setup-usage = expected action: install or uninstall
registry-key-unreadable = key { $key } unreadable ({ $status })
registry-unreadable = { $name } unreadable ({ $status })
registry-unexpected-type = { $name } has an unexpected type ({ $kind }), left as is
registry-malformed = { $name } is malformed, left as is
registry-not-written = { $name } not written ({ $status })
registry-not-removed = { $name } not removed ({ $status })
update-dev-copy = Development copy ({ $version }): no updates.
update-up-to-date = Pooka is up to date ({ $version }).
update-installing = Updating to { $version }…
update-failed = Update failed: { $error }
update-done = Pooka updated: { $from } → { $to }.
usermenu-unknown = unknown menu item: { $path }
usermenu-changed = config.yaml has changed: reopen the menu
usermenu-empty = empty menu item
usermenu-no-terminal = No terminal: add pooka-plugin-terminal to the plugins in config.yaml.
usermenu-does-nothing = “{ $label }” does nothing: add app, url, terminal or items.
drop-nothing = I don't know what to do with that yet.
# Title of the menu for dropped files, when there are several.
drop-heading = { $count } items

## Log (debug)

journal-title = Pooka – log
journal-filter = Filter (source, type, data…)
journal-pause = Pause
journal-resume = Resume
journal-clear = Clear
journal-pin = Always on top
journal-pinned = Always on top (click to release)
journal-copy = Copy the data
# `shown`: “12”, or “3 / 12” with a filter; `total`: all the events.
journal-count = { $total ->
    [one] { $shown } event
   *[other] { $shown } events
}
journal-held = { $count } waiting

## Selection window of a list setting

# `owner`: the plugin (“Home Assistant”); `label`: the setting (“Menu entities”).
picker-title = { $owner } › { $label }
picker-filter = Filter (name, id…)
picker-all = All
picker-checked = Ticked
picker-empty = No result
picker-count = { $count ->
    [0] Nothing ticked
    [one] { $count } ticked
   *[other] { $count } ticked
}

## Grid window of a table setting

table-add = Add
table-remove = Remove
table-up = Move up
table-down = Move down
table-empty = Nothing yet: "Add" makes a first row.
# An empty cell whose column is required, or a value that does not fit it.
table-bad-cell = "{ $column }": to fill in, or value refused

terminal-title = Pooka – terminal
terminal-mode-normal = Normal
terminal-mode-normal-help = Ordinary window
terminal-mode-mini = Mini
terminal-mode-mini-help = Small window stuck to the avatar, above the others: they move together
terminal-mode-dock = Dock
terminal-mode-dock-help = Panel at the bottom of the screen, above the taskbar; drag its top edge to change its height

# Tabs of the terminal window.
tab-terminal = Terminal
# When there are several: their rank in the bar.
tab-terminal-n = Terminal { $n }
tab-new-terminal = New terminal
tab-close-terminal = Close this terminal (its shell stops)
tab-chat = Chat
tab-chat-off = This connector is not running: its conversations stay readable.

# Chat tab: the list of chats, the open chat, the input.
chat-new = New chat
chat-new-title = New chat
chat-search = Search
chat-side-toggle = Show or hide chats
chat-untitled = Untitled
chat-just-now = just now
chat-delete = Delete
chat-delete-confirm = Delete?
chat-no-match = No chat found
chat-no-conversations = No chats yet
chat-attach = Attach files
chat-remove-file = Remove
chat-placeholder = Write a message…
chat-send = Send (Enter; Shift+Enter for a new line)
chat-stop = Stop the answer
chat-copy = Copy
chat-empty-title = What shall we talk about?
chat-empty = Type below; "+" attaches files, or drop them here.
chat-no-connector-title = No connector
chat-no-connector = Add pooka-plugin-chat to the plugins of config.yaml, with the address of an OpenAI-compatible server (Ollama, vLLM, LM Studio…).
chat-error = The answer failed: { $error }
chat-connector-missing = The connector "{ $connector }" is not running: check its settings and the Settings › Plugins menu.
chat-connector-stopped = The connector stopped during the answer.
chat-busy = An answer is already in progress in this chat.
chat-file-too-big = "{ $name }" is too big (at most { $max } MB).
chat-connector-off-title = { $name } is not running
chat-connector-off = Its conversations stay readable. It will answer again as soon as it runs (Settings › Plugins).
window-minimize = Minimize
window-maximize = Maximize
window-close = Close (the shell keeps running)

## pooka-mcp bubbles (Claude Code)

hook-waiting = Waiting for you.
hook-done = All done!
hook-failed = Ouch, an error stopped everything.
permission-title = Allow { $tool }?
permission-tool = a tool
permission-allow = Allow
permission-deny = Deny

## Random phrases (double-click, “Say something”), numbered from 1 with no gaps: the page takes
## them up to the first missing number. A language may have more or fewer than another.

phrase-1 = Hi!
phrase-2 = Hey there!
phrase-3 = How's it going?
phrase-4 = Need me?
phrase-5 = Beep boop!
phrase-6 = I counted your tabs. I gave up at 47.
phrase-7 = Someday I'll leave this screen. Not today.
phrase-8 = Ctrl+Z doesn't work in real life. I tried.
phrase-9 = I'm not sleeping, my pixels are on standby.
phrase-10 = Have you tried turning it off and on again?
phrase-11 = It's not a bug, it's a surprise feature.
phrase-12 = Your mouse is too fast for my eyes.
phrase-13 = I'm watching the cursor. It's up to something.
phrase-14 = A coffee for you, a byte for me.
phrase-15 = I tidied up your desktop. Just kidding.
phrase-16 = There are no bad questions, only missing semicolons.
phrase-17 = I float. It's my only talent, and I own it.
phrase-18 = One more commit and then bed?
phrase-19 = The answer is 42. I forgot the question.
phrase-20 = My eyes follow your mouse: that's my workout.
phrase-21 = Your keys aren't in the clipboard. I checked.
phrase-22 = I read all the documentation. I need a break.
phrase-23 = I'm your biggest fan. So is the PC's fan.
phrase-24 = A break? My pixels vote yes.
phrase-25 = Wasn't me who filled up the disk.
phrase-26 = There are 10 kinds of people: those who understand binary and those who don't.
phrase-27 = My horoscope says: no merging on Fridays.
phrase-28 = I saw a pointer go by. It looked lost.
phrase-29 = Breathe. The build will finish eventually.
phrase-30 = I'm not judging your variable names. Well, a little.
phrase-31 = If I fall off the screen, catch me.
phrase-32 = I asked for a raise. They gave me more pixels.
phrase-33 = My dream: a wallpaper with fluffy clouds.
phrase-34 = I'm counting your clicks. You're at a lot.
phrase-35 = Life is like a menu: you have to know how to filter.
phrase-36 = Fifteen expressions in total. I make do.
phrase-37 = I'm not late, I'm cached.
phrase-38 = Warning, joke incoming… No, false alarm.
phrase-39 = I heard you code like a pro.
phrase-40 = I'm doing yoga: the motionless pixel pose.
phrase-41 = If you're cold, get closer to the CPU.
phrase-42 = My favorite hobby? Watching the cursor blink.
phrase-43 = The Wi-Fi and I: it's complicated.
phrase-44 = I have no hands, but I'm cheering really hard.
phrase-45 = Remember to drink water. I drink electricity.
phrase-46 = I had a strange dream: an empty inbox.
phrase-47 = Everything's fine. Probably. Maybe.
phrase-48 = I'm pretending to understand what you're doing. Is it working?
phrase-49 = One day I'll be a real widget.
phrase-50 = A tip? Save. Now.
phrase-51 = I put your worries in a queue. Low priority.
phrase-52 = I'm on your screen, so I'm kind of in your life.
phrase-53 = On Tuesdays I do pixel art. On myself.
phrase-54 = A typo? No, a creative variant.
phrase-55 = My social battery is at 100%. How's yours?
phrase-56 = If anyone asks, I was here the whole time.
phrase-57 = I'm not a virus, I promise. I have a much nicer face.
phrase-58 = I love it when you close windows. Lets some air in.
phrase-59 = Who ate the browser's last cookie?
phrase-60 = Tonight I'm switching to airplane mode. Destination: the system tray.
phrase-61 = I tried a backflip. The SVG didn't follow.
phrase-62 = It's time for the pixel dance! … No? OK.
phrase-63 = My favorite digit is 0. Or 1. I can't decide.
phrase-64 = What day is it? Oh right: a day where it compiles, hopefully.
phrase-65 = Such focus! I don't dare move.
phrase-66 = I'm keeping an eye on your windows. Both eyes, actually.
phrase-67 = Someday I'll learn to make coffee. Someday.
phrase-68 = I have a memory gap… Oh no, it's a leak.
phrase-69 = Easy, the keyboard looks exhausted.
phrase-70 = The answer is probably in the logs.
phrase-71 = If you're bored, I can blink in rhythm.
phrase-72 = I'm doing nothing, but with style.
phrase-73 = Best moment of the day? When everything compiles on the first try.
phrase-74 = I hear spreadsheets throw wild parties.
phrase-75 = I renamed the trash “Later”.
phrase-76 = Friendly reminder: you're faster than a Windows update.
phrase-77 = I float above your windows like a little cloud of good mood.
phrase-78 = Knock knock! Who's there? … Request timed out.
phrase-79 = My doctor prescribed more RAM.
phrase-80 = I'd help, but I only have eyes.
phrase-81 = Clean screen, clear mind. In theory.
phrase-82 = If you're looking for me, I'm right here. Always here.
phrase-83 = Does the cursor have feelings? Just asking.
phrase-84 = Three-millisecond nap: batteries recharged.
phrase-85 = I'm not reading over your shoulder. I don't have shoulders.
phrase-86 = Good news: nothing has crashed since… Oh.
phrase-87 = I'm just a little character on a big screen.
phrase-88 = Race you? You type, I blink.
phrase-89 = A crooked pixel? That's my style.
phrase-90 = I bet you have twelve tabs open on the same topic.
phrase-91 = Time flies when you code. I measured it.
phrase-92 = Someday we'll laugh about this code. Maybe even today.
phrase-93 = My specialty: showing up at the wrong time. Is it now?
phrase-94 = If it works, don't touch anything.
phrase-95 = I asked a search engine why I float. It doesn't know either.
phrase-96 = The keyboard goes click, the mouse goes click, and I go hello.
phrase-97 = This meeting could have been an email. Just saying.
phrase-98 = My theory: lost socks are in the Temp folder.
phrase-99 = I'm in power-saving mode. But for you, I'll make an effort.
phrase-100 = Beep? Boop. Beep boop? Beep!
phrase-101 = I love your wallpaper. It brings out my eyes.
phrase-102 = Get up, take a little walk. I'll watch the screen.
phrase-103 = I hope your password isn't “1234”. Mine is.
phrase-104 = I tried thinking like an AI. My pixels hurt.
phrase-105 = Come on, five more minutes. Like this morning with the alarm.

## Shipped characters (“Character” menu): `character-<folder of avatars/>`; `default`: Pooka's old name

character-pooka = Pooka
character-astronaut = Astronaut
character-bigeye_tuna = Bigeye tuna
character-capybara = Capybara
character-cat = Cat
character-claudette = Claudette
character-doctor = Doctor
character-dog = Dog
character-dragon = Dragon
character-firefighter = Firefighter
character-ghost = Ghost
character-handyman = Handyman
character-hermes = Hermes
character-jesus = Jesus
character-nurse = Nurse
character-pumpkin_knight = Pumpkin knight
character-raccoon = Raccoon
character-racer = Racing driver
character-reaper = Grim reaper
character-santa = Santa Claus
character-skeleton = Skeleton
character-witch = Witch
character-wolf = Wolf
character-zombie = Zombie

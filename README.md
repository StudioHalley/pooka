# Pooka

**English** · [Français](README.fr.md)

A small character that floats above your windows and keeps you company while you work. It blinks,
follows your mouse with its eyes, talks in speech bubbles, and shows cards and progress bars next to
itself. AI agents such as Claude Code drive it through MCP, and plugins bring it context and
actions: Home Assistant, system notifications, screenshots, files dropped on it, and more.

![Pooka says "All 42 tests passed!" next to three progress bars](docs/images/avatar-en.png)

> **Status:** early development (0.1.x). Used every day on Windows 11 by its author. macOS (Apple
> Silicon) runs from source and is catching up. Linux is not supported yet.

## What it does

- **A living desktop companion.** 24 characters (Pooka, Claudette the little robot, a dragon, a cat, a ghost,
  an astronaut…), each with 15 expressions. It blinks, looks around, follows the mouse and reacts when
  you double-click it. It stays on top of your windows without getting in the way: clicks go through
  everywhere except on the character itself.
- **Bubbles, cards and progress bars.** Short messages in a speech bubble; cards with buttons for
  questions; live cards stacked next to it for a media player, a notification or a long task.
- **A keyboard-friendly menu.** Right-click the character or press Win+Alt+Space from any app, type
  a few letters to filter (`dra` finds *Character › Dragon*), press Enter.
- **Driven by agents.** Its MCP server lets Claude Code, or any MCP client, make it talk, ask a
  question, show a card or a progress bar. With the Claude Code plugin, it reacts to your session
  and you answer permission requests from a card.
- **Plugins.** Separate programs, in any language, that add menu items, cards, settings and sources
  of context. See [Plugins](#plugins).
- **Drop files on it** to zip them, turn Markdown into HTML or images into a PDF, see a file's git
  history, or annotate a picture.
- **Settings without editing files.** Everything in `config.yaml` can be changed from the
  *Settings* menu, and the file is reloaded as soon as it changes.
- **French and English.** It follows the system language, or *Settings › Language*.

![The 24 characters](docs/images/characters.png)

## Install

**Windows 11, 64-bit** (Windows 10 should work, but is not tested): run
`Pooka_<version>_x64-setup.exe`. It installs for the current user only, without administrator
rights, in `%LOCALAPPDATA%\Pooka`, adds that folder to the user's PATH, and offers to start Pooka
when you log in. Pooka then keeps itself up to date: it looks for a new version a minute after it
starts and every 6 hours, and installs it, while you are away from the computer when presence
detection is on.

**macOS, Apple Silicon:** build it from source (see below). `npm run bundle` makes a `Pooka.app`
and a `.dmg`, not signed yet.

> Installers are not published for download yet.

## Getting started

| To… | Do this |
|---|---|
| open the menu | right-click the character, press **Win+Alt+Space** (**Cmd+Shift+Space** on macOS), or click the tray icon |
| find an item | type in the menu: `dra` finds *Character › Dragon*; arrows or mouse wheel, then Enter |
| move it | drag it |
| resize it | *Resize*, then mouse wheel or + / −, Enter to keep (Esc cancels) |
| pick a character | *Character* |
| hear from it | double-click it (or make the double-click run a menu item: *Settings › Double-click*) |
| do something with files | drop them on it |
| change a setting | *Settings*; *Settings › Plugins* turns each plugin on or off |

## Configuration

Settings live in `config.yaml`: `%APPDATA%\pooka\` on Windows, `~/Library/Application
Support/pooka/` on macOS. On first launch, pooka writes a commented one in the interface language,
with the screenshot, dropped-files and terminal plugins turned on and the others listed as
examples.

```yaml
language: auto           # fr, en…; auto: the system's
hotkey: Win+Alt+Space    # opens the menu from any app
updates: stable          # stable, beta or off
animations: true         # false: the character stays still
gravity: false           # true: small, it falls and lands on windows and the taskbar
walk: false              # in gravity mode, true: it walks around
teleport: false          # in gravity mode, true: it jumps onto the window brought to the front
dnd_meetings: false      # true: “Do not disturb” by itself during meetings (Context plugin, `meeting`)
agent_urgent: true       # false: an agent cannot override “Do not disturb”
double_click: react      # or a menu item, picked in Settings › Double-click
ffmpeg: C:/ffmpeg/bin    # to record the screen; absent: the one in the PATH

plugins:
  - name: pooka-plugin-screenshot
    print_screen: region          # the Print Screen key selects an area
  - name: pooka-plugin-keep-awake
  - name: pooka-plugin-ha
    url: http://homeassistant.local:8123/
    token: "…"                    # set it from Settings: it is never displayed
    menu: [light.office]

menu:                    # your own entries, under *Shortcuts*
  - label: Notepad++
    app: C:/Program Files/Notepad++/notepad++.exe
  - label: Dashboard
    url: http://localhost:8080
```

The *Settings* menu edits this file for you: a checkbox for yes / no, a submenu for a choice or a
list, a small card for text and numbers. Pooka only rewrites the line of the setting, so your
comments and the order of the file are kept. When the file changes, by hand or from the menu, only
the plugins whose entry changed are restarted.

## Command line

```sh
pooka-app [-p profile]                     # start the character (a single instance)
pooka-app say [-e happy] "text"            # speech bubble
pooka-app emote happy [seconds]            # expression
pooka-app mood happy smile=0.8 --talking   # background mood, until the next one (auto: none)
pooka-app ask --title "Deploy?" Yes No     # card with buttons; prints the answer
pooka-app ask --title "Name?" --input text # card with a text field (number, secret, choice, bool…)
pooka-app progress build 42%               # progress bar (--title, --text, --done, --error)
pooka-app card --id plan --check "Read"    # live card with steps: --check-done, --title, --body, --remove, buttons
pooka-app move top-right                   # move the character (a corner, center, cursor, or x,y; --screen n)
pooka-app state                            # the avatar's state as JSON (character, emotions, screens, position)
pooka-app character cat                    # change the character; pooka-app show / hide: show or hide the avatar
pooka-app dnd 45m                          # “Do not disturb”: on, off, toggle, 45m, 2h
pooka-app --urgent say "Fire"              # goes through “Do not disturb”
pooka-app resize 200                       # resize it: largest side in pixels, or 150% of the current size
pooka-mcp                                  # MCP server over stdio, for agents
```

Commands go to the running character, or start it.

## Claude Code and other agents

![A card asks "Allow Bash?" with Allow and Deny buttons](docs/images/permission-en.png)

The Claude Code plugin makes the character react to your session: thinking while Claude works,
happy when it is done, sad when a tool fails, asleep when Claude waits for you. When Claude asks for
a permission, a card appears with *Allow* and *Deny*, and your click answers Claude; with no answer
within 25 seconds, the question goes back to the terminal.

After installing Pooka (so that `pooka-mcp` is on the PATH), restart Claude Code, then:

```text
/plugin marketplace add <this repository>
/plugin install pooka@pooka
```

For the tools only, without the reactions, with Claude Code or any MCP client:
`claude mcp add pooka -- pooka-mcp`. The tools are `get_state`, `say`, `set_emotion`, `set_mood`, `show_card`, `update_card`,
`card_result`, `ask`, `move`, `resize`, `set_character`, `show`, `hide` and `progress`. Details: [plugins/claude-code](plugins/claude-code/README.md) (in French).

**Settings › MCP, for AI agents**, in the avatar's menu, copies what to paste, with the full path
of `pooka-mcp`:

| Agent | What is copied |
|---|---|
| Claude Code (plugin) | `/plugin marketplace add StudioHalley/pooka` and `/plugin install pooka@pooka` |
| Claude Code | `claude mcp add --scope user pooka -- "<pooka-mcp>"` |
| GitHub Copilot CLI | `copilot mcp add pooka -- "<pooka-mcp>"` |
| Gemini CLI | `gemini mcp add --scope user pooka "<pooka-mcp>"` |
| Codex | `codex mcp add pooka -- "<pooka-mcp>"` |
| Claude Desktop, VS Code, Cursor… | a `"pooka"` entry (`type`, `command`) for `mcpServers` (or `servers` in VS Code's `mcp.json`) |

## Plugins

| Plugin | What it adds |
|---|---|
| `pooka-plugin-screenshot` | screenshots of every screen, of the front window or of a selected area; the Print Screen key; screen recording to video (Windows, with ffmpeg); an editor to crop and add arrows, text, boxes, highlights, blur and numbered steps |
| `pooka-plugin-files` | actions for files dropped on the character: zip, Markdown to HTML, images to PDF, git history; with ffmpeg, videos: cut, shrink, MP4, GIF, sound |
| `pooka-plugin-terminal` | a terminal window, normal, small next to the character, or docked at the bottom of the screen; several terminals in tabs |
| `pooka-plugin-chat` | a chat tab per server in the terminal window, connected to an OpenAI-compatible server (Ollama, vLLM, LM Studio…): saved conversations, attached files, streamed answers ([guide, in French](plugins/pooka-plugin-chat/README.md)) |
| `pooka-plugin-keep-awake` | keeps the computer from going to sleep, for 30 minutes to 4 hours or with no limit |
| `pooka-plugin-clock` | the time, timers, a stopwatch and alarms, each on its own card, with a ring |
| `pooka-plugin-web` | mini web apps in cards next to the character; the list is edited in a grid |
| `pooka-plugin-ha` | Home Assistant: media player cards, entities in a *Home* menu, messages from automations, presence and active app sensors for this computer, and its control (media, volume, screen) as a media player, on Windows |
| `pooka-plugin-notifications` | Windows notifications as cards next to the character |
| `pooka-plugin-context` | sources of context: the active window (with optional OCR) and presence at the computer, with excluded apps and private windows left out |
| `pooka-plugin-lua` | your own Lua scripts, like Hammerspoon or AutoHotkey: react to events, add menu items and global hotkeys, make the character speak, drive its menu ([guide](plugins/pooka-plugin-lua/README.md), in French) |
| `claude-code` | the Claude Code plugin described above |

Plugins are separate processes that speak JSON-RPC over stdin and stdout, in the MCP format, plus a
small Pooka extension for menus, cards and settings. Any language works:
[PLUGINS.md](PLUGINS.md) explains how to write one (in French).

## Languages

Pooka speaks French and English: menus, bubbles, cards, the character's random phrases, the
plugins. The texts are [Fluent](https://projectfluent.org/) files, one per language and per
program; adding a language needs no code change. See [LOCALES.md](LOCALES.md) (in French).

## Build from source

**Windows:** Rust with the **MSVC** toolchain (`rustup override set stable-x86_64-pc-windows-msvc`
in `app/` and `plugins/`), Visual Studio with the MSVC build tools and the Windows 11 SDK, and
Node.js.

**macOS:** Xcode or its command line tools (`xcode-select --install`), an up-to-date Rust
(`rustup update stable`), and Node.js.

```sh
cd plugins && cargo build --release    # all the Rust plugins, in plugins/target/release/
cd ../app && npm install
npx tauri dev                          # development
npx tauri build --no-bundle            # app/src-tauri/target/release/pooka-app and pooka-mcp
npm run bundle                         # installer (Windows) or Pooka.app and .dmg (macOS)
```

A development build finds the plugins in `plugins/target/release/`. A running character keeps its
executable and its plugins locked: close it before rebuilding.

**Releases** (maintainers): `npm run release -- <version> [--beta] [--notes "…"]` in `app/` builds
the signed installer, commits the version, publishes the release and updates the announcement that
installed copies read. It needs the update signing key (`~/.pooka/updater.key`, outside the
repository: keep a copy, without it installed copies can no longer be updated) and a token for the
forge.

## Repository layout

| Folder | Contents |
|---|---|
| `app/` | the core: a [Tauri](https://tauri.app/) app (Rust in `src-tauri/`, TypeScript in `src/`), and its texts in `locales/` |
| `plugins/` | the plugins, one folder each with its README, the screenshot editor (`pooka-annotate`) and the Claude Code plugin |
| `avatars/` | the characters, one folder of SVG files each, and the recipe to make new ones ([avatars/README.md](avatars/README.md), in French) |
| `i18n/` | the translation library shared by the core and the plugins |
| `docs/` | images for this page |

The core stays small and knows no product: anything tied to a specific product (Claude Code, Home
Assistant…) lives in a plugin. Windows comes first, then macOS; Linux is planned as a reduced
version.

## License

[MIT](LICENSE), characters included.

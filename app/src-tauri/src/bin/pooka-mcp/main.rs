//! `pooka-mcp [-p profil]` : serveur MCP de Pooka sur stdio (JSON-RPC, un message par ligne).
//!
//! Chaque client MCP (Claude Code, un autre agent…) lance le sien. Les outils sont relayés à
//! l'avatar ouvert, lancé au besoin, par les commandes de la ligne de commande de pooka-app
//! (`say`, `emote`, `mood`, `card`, `ask`, `move`, `resize`, `progress`) : ce serveur n'ajoute aucune logique
//! d'affichage. Aucun port n'est ouvert.
//!
//! Un petit programme console à part, plutôt que `pooka-app mcp` : une session d'agent garde son
//! serveur ouvert, et pooka-app (l'avatar) se remplace alors sans détour à une mise à jour.
//! pooka-app est cherché dans `POOKA_APP`, puis à côté de pooka-mcp, puis dans le PATH.
//!
//! `pooka-mcp hook` : les hooks de Claude Code (voir `hook`). Le profil : `-p profil`, sinon
//! `POOKA_PROFILE`.
//!
//! Les consignes, les descriptions des outils et leurs réponses sont en anglais, pour toutes les
//! langues : un agent les lit, pas l'utilisateur. Ce que voit l'utilisateur (les bulles de
//! `hook`) suit sa langue.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

#[macro_use]
#[path = "../../relay.rs"]
mod relay;
mod hook;

use relay::{ask_blocking, card_reply_path, input_value, relay, state_blocking, EMOTIONS, PARAMS};

/// Version du protocole proposée quand le client n'en demande pas.
const PROTOCOL: &str = "2025-06-18";
/// Attente de l'état : un lancement à froid de l'avatar prend 1 à 2 s.
const STATE_SECONDS: f64 = 8.0;
const POSITIONS: [&str; 5] = ["top-left", "top-right", "bottom-left", "bottom-right", "center"];

const INSTRUCTIONS: &str = "pooka is the user's avatar: a small character shown on top of their windows, \
keeping them company while they work. Its tools show something to the user without going through the \
terminal. Use them sparingly: a bubble (say) for short news, a card (show_card) for richer information, \
a bar (progress) for a long task, a question (ask) only when a decision from the user is really needed. \
A card given an id is live: show_card opens it, update_card updates it in place (a checklist shows the \
steps of a long task) and removes it at the end. When a live card has buttons (actions), card_result \
waits for the click and tells which button the user clicked. \
get_state tells the avatar's character, the emotions it can show, its screens and where it is; \
set_character, show and hide change the character or put the avatar away. \
When the user does not want to be disturbed (do_not_disturb in get_state), bubbles and cards are kept for a \
summary and ask is refused: carry on, or ask in the conversation. urgent goes through anyway: only for what \
cannot wait. \
Write in the user's language.";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let hook = args.first().is_some_and(|a| a == "hook");
    if hook {
        args.remove(0);
    }
    // `-p profil` passe devant chaque commande relayée ; sans lui, `POOKA_PROFILE`.
    let profile = std::env::var("POOKA_PROFILE").ok().filter(|p| !p.is_empty());
    let before = match profile {
        Some(profile) if args.is_empty() => vec!["-p".into(), profile],
        _ => args,
    };
    let Some(app) = pooka_app() else {
        // Un hook ne gêne jamais Claude Code : rien à dire.
        if !hook {
            eprintln!("pooka-mcp: pooka-app not found (POOKA_APP, next to pooka-mcp, or in the PATH).");
            std::process::exit(1);
        }
        return;
    };
    if hook {
        hook::run(&app, &before);
    } else {
        serve(&app, &before);
    }
}

/// pooka-app : `POOKA_APP`, puis à côté de cet exe (le vrai : un lien de `~/.local/bin` mène au
/// bundle de macOS), puis le nom seul (cherché dans le PATH).
fn pooka_app() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("POOKA_APP") {
        return Some(path.into());
    }
    let name = format!("pooka-app{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok().map(|exe| exe.canonicalize().unwrap_or(exe));
    let beside = exe.and_then(|exe| exe.parent().map(|dir| dir.join(&name)));
    beside.filter(|p| p.exists()).or_else(|| in_path(&name))
}

fn in_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|p| p.exists())
}

/// Lit les requêtes jusqu'à la fin de l'entrée. `before` : arguments à placer devant chaque
/// commande relayée (`-p profil`).
fn serve(app: &Path, before: &[String]) {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let mut calls = Vec::new();
    // Qui parle (`clientInfo`), pour le résumé de « Ne pas déranger ».
    let mut before = before.to_vec();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(e) => {
                send(&out, json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}));
                continue;
            }
        };
        // Sans id : une notification (initialized, cancelled…), qui n'attend pas de réponse.
        let Some(id) = msg.get("id").cloned() else { continue };
        let method = msg["method"].as_str().unwrap_or_default().to_string();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        if method == "initialize" {
            before.extend(client_name(&params["clientInfo"]).map(|name| format!("--source={name}")));
        }
        let (out, app, before) = (out.clone(), app.to_path_buf(), before.to_vec());
        // Une question peut attendre longtemps : chaque appel a son fil, le reste continue.
        calls.retain(|c: &std::thread::JoinHandle<()>| !c.is_finished());
        calls.push(std::thread::spawn(move || {
            let response = match method.as_str() {
                "initialize" => ok(&id, initialize(&params)),
                "ping" => ok(&id, json!({})),
                "tools/list" => ok(&id, json!({ "tools": tools() })),
                "tools/call" => ok(&id, call(&params, &app, &before)),
                _ => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("Unknown method: {method}")}}),
            };
            send(&out, response);
        }));
    }
    // Fin de l'entrée : les réponses en cours partent avant qu'on quitte.
    for c in calls {
        let _ = c.join();
    }
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn send(out: &Mutex<std::io::Stdout>, msg: Value) {
    if let Ok(mut out) = out.lock() {
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }
}

/// Nom lisible de l'agent : son titre, sinon son nom (`claude-code` : « Claude Code »).
fn client_name(info: &Value) -> Option<String> {
    if let Some(title) = info["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        return Some(title.into());
    }
    let words = info["name"].as_str()?.split(['-', '_', ' ']).filter(|w| !w.is_empty());
    let name = words.map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>()).collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

fn initialize(params: &Value) -> Value {
    let version = params["protocolVersion"].as_str().unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "pooka", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn emotions() -> Vec<&'static str> {
    EMOTIONS.to_vec()
}

fn tools() -> Value {
    let emotion = json!({
        "type": "string",
        "enum": emotions(),
        "description": "The avatar's expression; ignored if its character doesn't have it."
    });
    let choices = json!({ "type": "array", "items": { "type": "string" } });
    let urgent = json!({ "type": "boolean", "description": "true: shown even when the user does not want to be disturbed. Only for what cannot wait (something is breaking); the user may have turned this off." });
    // Étapes d'une carte à cocher : un texte, ou { text, done }.
    let checklist = json!({
        "type": "array",
        "description": "Steps to check off under the text: a string, or { \"text\": \"…\", \"done\": true }.",
        "items": { "anyOf": [
            { "type": "string" },
            { "type": "object", "properties": { "text": { "type": "string" }, "done": { "type": "boolean" } }, "required": ["text"] }
        ] }
    });
    let emotion_or_auto = [emotions(), vec!["auto"]].concat();
    // Valeurs brutes de set_mood : une propriété par paramètre, bornée.
    let values: serde_json::Map<String, Value> = PARAMS
        .iter()
        .map(|&(name, min, max, what)| (name.to_string(), json!({ "type": "number", "minimum": min, "maximum": max, "description": what })))
        .collect();
    let positions: Vec<&str> = POSITIONS.iter().copied().chain(["cursor"]).collect();
    json!([
        {
            "name": "get_state",
            "description": "Returns the avatar's state as JSON: the active character (id, label, parametric), the emotions it can show, the characters available (id, label), its size in pixels, its position (top-left corner of the avatar, screen pixels), whether it is visible, whether the user does not want to be disturbed (do_not_disturb), and the screens (index, name, primary, current, x, y, width, height, work_area, scale). Call it before using an emotion or a character you are not sure the avatar has.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "say",
            "description": "Makes the avatar say a short sentence, in a bubble that disappears by itself. To announce something without interrupting the user.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string", "description": "A short sentence (one or two lines)." }, "emotion": emotion, "urgent": urgent },
                "required": ["text"]
            }
        },
        {
            "name": "set_emotion",
            "description": "Changes the avatar's expression, without saying anything.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "emotion": { "type": "string", "enum": emotion_or_auto, "description": "Expression; “auto” brings back the automatic animation." },
                    "seconds": { "type": "number", "description": "Duration in seconds (3 by default; 0: until the next change)." }
                },
                "required": ["emotion"]
            }
        },
        {
            "name": "set_mood",
            "description": "Sets the avatar's background mood, kept until the next set_mood: a brief expression (set_emotion, say) shows over it, then the avatar comes back to it. Only the given fields change. Raw values fine-tune the face, and only apply to characters drawn from parameters (pooka); other characters only take the mood.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mood": { "type": "string", "enum": emotion_or_auto, "description": "Expression; “auto” brings back the automatic animation and drops the values and talking." },
                    "talking": { "type": "boolean", "description": "The mouth moves as if talking, until set to false." },
                    "values": { "type": "object", "properties": values, "additionalProperties": false, "description": "Raw values over the mood; values out of range are clamped." },
                    "seconds": { "type": "number", "description": "Duration in seconds (0 by default: until the next change)." }
                }
            }
        },
        {
            "name": "show_card",
            "description": "Shows an information card next to the avatar (title, text, checklist of steps, optional buttons that close it). Without an id it is a simple card that goes away after its time; with an id it is a live card, which stays until update_card removes it or the user closes it, and card_result(id) tells which button was clicked. Doesn't wait for an answer: to ask a question, use ask.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Name of a live card: a later show_card or update_card with the same id updates it in place, without opening another." },
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "checklist": checklist,
                    "actions": choices,
                    "seconds": { "type": "number", "description": "How long it stays, in seconds (30 by default; 0: until the user closes it). Ignored with an id." },
                    "emotion": emotion,
                    "urgent": urgent
                },
                "required": ["title"]
            }
        },
        {
            "name": "update_card",
            "description": "Updates in place a live card opened by show_card with the same id: only the fields given change (title, body, checklist, actions). actions replaces the buttons and starts a new wait for a click; an empty checklist or actions removes the steps or the buttons; remove: true closes the card. Once a button is clicked, the buttons are gone. A card the user closed stays closed, unless new buttons are given (show_card opens it again).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The card's identifier, as given to show_card." },
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "checklist": checklist,
                    "actions": choices,
                    "emotion": emotion,
                    "urgent": urgent,
                    "remove": { "type": "boolean", "description": "true: closes the card." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "card_result",
            "description": "Waits for the user to click one of the buttons (actions) of a live card opened by show_card with this id, and returns the label clicked. The answer is given once: a click, or the card being closed (×, or update_card with remove), ends it. Says there was no answer if the card was closed without a choice or nobody clicked in time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The card's identifier, as given to show_card." },
                    "timeout_seconds": { "type": "number", "description": "How long to wait for a click, in seconds (60 by default; 0 checks once, without waiting)." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "ask",
            "description": "Asks the user a question, on a card next to the avatar, and waits for the answer: a choice among buttons (choices), or a value typed in a field (input). Returns the choice or the value, or says there was no answer (card closed or timed out).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": { "type": "string" },
                    "urgent": urgent,
                    "details": { "type": "string" },
                    "choices": { "type": "array", "items": { "type": "string" }, "minItems": 2, "description": "Short button labels. Not needed with input." },
                    "input": {
                        "type": "object",
                        "description": "To ask for a value rather than a choice: a prefilled field, which the user confirms with Enter.",
                        "properties": {
                            "type": { "type": "string", "enum": ["text", "number", "choice", "bool"], "description": "text: free text; number: a number; choice: one value among options, in a list; bool: yes or no (answer true or false)." },
                            "value": { "type": ["string", "number", "boolean"], "description": "Current value, prefilled." },
                            "options": { "type": "array", "items": { "type": "string" }, "description": "choice: the values offered." },
                            "min": { "type": "number" },
                            "max": { "type": "number" },
                            "placeholder": { "type": "string", "description": "Example text in the empty field." }
                        },
                        "required": ["type"]
                    },
                    "timeout_seconds": { "type": "number", "description": "Time to answer, in seconds (60 by default, 120 with input)." },
                    "emotion": emotion
                },
                "required": ["question"]
            }
        },
        {
            "name": "progress",
            "description": "Shows or updates a progress bar next to the avatar, for a long task. Call again with the same id to move it forward; state done makes it disappear shortly after, error keeps it until the user closes it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The bar's identifier, the same for the whole task." },
                    "title": { "type": "string", "description": "Name of the task (the id by default)." },
                    "value": { "type": "number", "minimum": 0, "maximum": 1, "description": "Progress from 0 to 1. Without value or done/total: an indeterminate bar." },
                    "done": { "type": "number", "description": "Items done, with total, instead of value (shows “done / total”)." },
                    "total": { "type": "number" },
                    "text": { "type": "string", "description": "Short text right of the title (replaces the percentage)." },
                    "state": { "type": "string", "enum": ["running", "done", "error"], "description": "running by default." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "move",
            "description": "Moves the avatar on the screen: to a corner, to the center, near the mouse pointer (cursor), or to a position in pixels; optionally to another screen (its number from get_state).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": { "type": "string", "enum": positions, "description": "A named position within the screen's work area; “cursor” puts the avatar just above the mouse pointer." },
                    "x": { "type": "integer", "description": "Top-left corner of the avatar, in screen pixels (with y), instead of to. Relative to that screen's top-left corner when screen is given." },
                    "y": { "type": "integer" },
                    "screen": { "type": "integer", "minimum": 1, "description": "Screen number from get_state (screens[].index). Default: the screen the avatar is on." }
                }
            }
        },
        {
            "name": "resize",
            "description": "Resizes the avatar, keeping its center: a size in pixels, or a percentage of its current size. The size is kept for this character, as with the menu's Resize.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "size": { "type": "integer", "description": "Largest side of the avatar, in pixels (48 to 800, and at most the screen's work area)." },
                    "percent": { "type": "number", "description": "Instead of size: relative to the current size (50 halves it, 200 doubles it)." }
                }
            }
        },
        {
            "name": "set_character",
            "description": "Changes the avatar's character, as the Character menu does (the choice is kept). Use an id from get_state's characters.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "description": "Character id, as in get_state characters[].id." } },
                "required": ["name"]
            }
        },
        {
            "name": "show",
            "description": "Shows the avatar again after hide.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "hide",
            "description": "Hides the avatar's window until show: bubbles, cards and everything it would display stay out of sight, and ask cannot be answered. The user can also bring it back from the tray menu. Only when the user asked to put the avatar away.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

/// Arguments de `pooka-app ask` pour le champ `input` de l'outil `ask`. Pas de secret : la valeur
/// tapée arriverait dans la conversation de l'agent.
fn input_args(input: &serde_json::Map<String, Value>) -> Result<Vec<String>, String> {
    let kind = input.get("type").and_then(Value::as_str).unwrap_or("text");
    if kind == "secret" {
        return Err("No secret field over MCP: the typed value would end up in the conversation.".into());
    }
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let mut args = vec!["--input".to_string(), kind.to_string()];
    if let Some(value) = input.get("value").filter(|v| !v.is_null()) {
        args.extend(["--value".into(), text(value)]);
    }
    for key in ["min", "max"] {
        if let Some(n) = input.get(key).and_then(Value::as_f64) {
            args.extend([format!("--{key}"), n.to_string()]);
        }
    }
    if let Some(placeholder) = input.get("placeholder").and_then(Value::as_str) {
        args.extend(["--placeholder".into(), placeholder.into()]);
    }
    args.push("--".into());
    args.extend(input.get("options").and_then(Value::as_array).into_iter().flatten().map(text));
    Ok(args)
}

/// `set_mood` en arguments de `pooka-app mood` ; l'erreur, si une valeur est inconnue ou n'est pas
/// un nombre (pooka-app ignorerait la commande sans rien dire).
fn mood_args(args: &Value) -> Result<Vec<String>, String> {
    let mut cmd = vec!["mood".to_string()];
    if let Some(mood) = args["mood"].as_str() {
        cmd.push(mood.into());
    }
    for (name, value) in args["values"].as_object().into_iter().flatten() {
        if !PARAMS.iter().any(|p| p.0 == name) {
            let known: Vec<&str> = PARAMS.iter().map(|p| p.0).collect();
            return Err(format!("Unknown value “{name}”. Known values: {}.", known.join(", ")));
        }
        let Some(value) = value.as_f64() else { return Err(format!("“{name}” must be a number.")) };
        cmd.push(format!("{name}={value}"));
    }
    match args["talking"].as_bool() {
        Some(true) => cmd.push("--talking".into()),
        Some(false) => cmd.push("--quiet".into()),
        None => {}
    }
    if let Some(seconds) = args["seconds"].as_f64() {
        cmd.extend(["--seconds".into(), seconds.max(0.0).to_string()]);
    }
    Ok(cmd)
}

/// Étapes d'une carte à cocher (`checklist`), en options `--check` / `--check-done` de `pooka-app
/// card` : un texte, ou `{ text, done }`.
fn checklist_args(list: &Value, cmd: &mut Vec<String>) -> Result<(), String> {
    let Some(items) = list.as_array() else { return Err("“checklist” must be an array.".into()) };
    for item in items {
        let (text, done) = match item {
            Value::String(text) => (text.as_str(), false),
            Value::Object(o) => (o.get("text").and_then(Value::as_str).unwrap_or_default(), o.get("done").and_then(Value::as_bool).unwrap_or(false)),
            _ => ("", false),
        };
        if text.trim().is_empty() {
            return Err("Each checklist step needs a text.".into());
        }
        cmd.push(if done { "--check-done".into() } else { "--check".into() });
        cmd.push(text.into());
    }
    Ok(())
}

/// Arguments de `pooka-app card` pour `show_card` (`update` faux) et `update_card` (`update` vrai :
/// tout est facultatif, sauf l'id). Un champ absent n'est pas transmis : la carte garde sa valeur.
/// Avec un `id`, la carte est vivante : elle reste jusqu'à son retrait, le délai ne s'applique pas.
fn card_args(args: &Value, update: bool) -> Result<Vec<String>, String> {
    let id = args["id"].as_str().unwrap_or_default().trim();
    if update && id.is_empty() {
        return Err("The id is empty.".into());
    }
    let remove = args["remove"].as_bool().unwrap_or(false);
    if remove && id.is_empty() {
        return Err("“remove” needs an id.".into());
    }
    let live = !id.is_empty();
    let mut cmd = vec!["card".to_string()];
    if live {
        cmd.extend(["--id".into(), id.to_string()]);
    }
    if remove {
        cmd.push("--remove".into());
        return Ok(cmd);
    }
    if update {
        cmd.push("--update".into());
    }
    let mut fields = 0;
    for key in ["title", "body"] {
        if let Some(text) = args[key].as_str() {
            cmd.extend([format!("--{key}"), text.into()]);
            fields += 1;
        }
    }
    if !args["checklist"].is_null() {
        // Vide : les étapes sont retirées.
        cmd.extend((live && args["checklist"].as_array().is_some_and(|l| l.is_empty())).then(|| "--no-check".to_string()));
        checklist_args(&args["checklist"], &mut cmd)?;
        fields += 1;
    }
    let actions: Vec<String> = args["actions"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    if !actions.is_empty() {
        fields += 1;
    } else if live && args["actions"].is_array() {
        // Vide : les boutons sont retirés.
        cmd.push("--no-actions".into());
        fields += 1;
    }
    // Carte vivante à boutons : la réponse du clic (ou de la fermeture) passe par un fichier que
    // `card_result` attend ; une ancienne réponse (boutons précédents) ne compte plus.
    if live && !actions.is_empty() {
        let path = card_reply_path(id);
        let _ = std::fs::remove_file(&path);
        cmd.extend(["--reply".into(), path.to_string_lossy().into_owned()]);
    }
    if update && fields == 0 {
        return Err("Nothing to update: give a title, a body, a checklist, actions, or remove.".into());
    }
    if !live {
        let seconds = args["seconds"].as_f64().unwrap_or(30.0);
        cmd.extend(["--timeout".into(), seconds.to_string()]);
    }
    // Les boutons en dernier : `--` fait tout ce qui suit des libellés.
    if !actions.is_empty() {
        cmd.push("--".into());
        cmd.extend(actions);
    }
    Ok(cmd)
}

/// Arguments de `pooka-app move` : une position nommée (`cursor` compris), ou `x,y` ; `--screen n`
/// pour viser un autre écran (son numéro dans `get_state`).
fn move_args(args: &Value) -> Result<Vec<String>, String> {
    let mut cmd = match (args["to"].as_str(), args["x"].as_i64(), args["y"].as_i64()) {
        (Some(to), _, _) if POSITIONS.contains(&to) || to == "cursor" => vec!["move".to_string(), to.to_string()],
        (_, Some(x), Some(y)) => vec!["move".to_string(), format!("{x},{y}")],
        _ => return Err(format!("Expected position: to among {POSITIONS:?} or cursor, or x and y.")),
    };
    if let Some(screen) = args["screen"].as_i64() {
        if screen < 1 {
            return Err("The screen number starts at 1 (see get_state screens[].index).".into());
        }
        cmd.extend(["--screen".into(), screen.to_string()]);
    }
    Ok(cmd)
}

/// L'état de l'avatar, s'il répond.
fn state(app: &Path, before: &[String]) -> Option<Value> {
    serde_json::from_str(&state_blocking(app, before, STATE_SECONDS)?).ok()
}

/// Refuse un écran ou un personnage que l'avatar n'a pas : la commande relayée, elle, ne dit rien
/// à l'agent.
fn check_known(state: &Value, screen: Option<i64>, character: Option<&str>) -> Result<(), String> {
    let list = |key: &str, field: &str| -> Vec<Value> { state[key].as_array().into_iter().flatten().map(|v| v[field].clone()).collect() };
    let shown = |known: &[Value]| known.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect::<Vec<_>>().join(", ");
    if let Some(screen) = screen {
        let known = list("screens", "index");
        if !known.contains(&json!(screen)) {
            return Err(format!("No screen {screen}. Screens: {}.", shown(&known)));
        }
    }
    if let Some(name) = character {
        let known = list("characters", "id");
        if !known.contains(&json!(name)) {
            return Err(format!("No character “{name}”. Characters: {}.", shown(&known)));
        }
    }
    Ok(())
}

/// Résultat d'un appel d'outil : texte, et `isError` si l'outil n'a pas pu agir.
fn result(text: impl Into<String>, error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }], "isError": error })
}

fn call(params: &Value, app: &Path, before: &[String]) -> Value {
    let args = &params["arguments"];
    let s = |k: &str| args[k].as_str().unwrap_or_default().to_string();
    // Devant la commande, comme `-p profil`.
    let urgent: &[String] = if args["urgent"] == true { &["--urgent".into()] } else { &[] };
    let before = &[before, urgent].concat();
    let list = |k: &str| -> Vec<String> {
        args[k].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let with_emotion = |mut cmd: Vec<String>| {
        if let Some(e) = args["emotion"].as_str() {
            cmd.splice(1..1, ["-e".to_string(), e.to_string()]);
        }
        cmd
    };
    let command: Vec<String> = match params["name"].as_str().unwrap_or_default() {
        "get_state" => {
            // Réponse par un fichier, comme `ask` : un lancement à froid de l'avatar prend 1 à 2 s.
            return match state_blocking(app, before, STATE_SECONDS) {
                Some(text) => result(text, false),
                None => result("The avatar did not answer (is Pooka running?).", true),
            };
        }
        "set_character" => {
            let name = s("name");
            let name = name.trim();
            if name.is_empty() {
                return result("The name is empty.", true);
            }
            if let Some(Err(e)) = state(app, before).map(|s| check_known(&s, None, Some(name))) {
                return result(e, true);
            }
            vec!["character".into(), name.to_string()]
        }
        "show" => vec!["show".into()],
        "hide" => vec!["hide".into()],
        "say" if !s("text").trim().is_empty() => with_emotion(vec!["say".into(), s("text")]),
        "say" => return result("The text is empty.", true),
        "set_emotion" => vec!["emote".into(), s("emotion"), args["seconds"].as_f64().unwrap_or(3.0).to_string()],
        "set_mood" => match mood_args(args) {
            Ok(cmd) => cmd,
            Err(e) => return result(e, true),
        },
        "show_card" => match card_args(args, false) {
            Ok(cmd) => with_emotion(cmd),
            Err(e) => return result(e, true),
        },
        "update_card" => match card_args(args, true) {
            Ok(cmd) => with_emotion(cmd),
            Err(e) => return result(e, true),
        },
        "card_result" => {
            let id = s("id");
            let id = id.trim();
            if id.is_empty() {
                return result("The id is empty.", true);
            }
            let seconds = args["timeout_seconds"].as_f64().unwrap_or(60.0).clamp(0.0, 86_400.0);
            let path = card_reply_path(id);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
            loop {
                if let Ok(choice) = std::fs::read_to_string(&path) {
                    let _ = std::fs::remove_file(&path);
                    return if choice.is_empty() {
                        result("No answer: the card was closed without a choice.", false)
                    } else {
                        result(choice, false)
                    };
                }
                if std::time::Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return result("No answer: no button was clicked in time.", false);
        }
        "ask" => {
            let input = args["input"].as_object();
            let choices = list("choices");
            if input.is_none() && choices.len() < 2 {
                return result("At least two choices are needed, or a field (input).", true);
            }
            let seconds = args["timeout_seconds"].as_f64().unwrap_or(if input.is_some() { 120.0 } else { 60.0 });
            let mut ask = with_emotion(vec!["ask".into()]).split_off(1);
            ask.extend(["--title".into(), s("question"), "--body".into(), s("details"), "--timeout".into(), seconds.to_string()]);
            match input {
                Some(input) => match input_args(input) {
                    Ok(more) => ask.extend(more),
                    Err(e) => return result(e, true),
                },
                None => ask.extend(["--".to_string()].into_iter().chain(choices)),
            }
            let answer = ask_blocking(app, before, &ask, seconds);
            let answer = if input.is_some() { answer.and_then(|a| input_value(&a)) } else { answer };
            // Sans réponse : la question a-t-elle seulement été vue ?
            let state = if answer.is_none() { state(app, before) } else { None }.unwrap_or_default();
            return match answer {
                Some(answer) => result(answer, false),
                None if state["visible"] == false => result("The avatar is hidden: the user did not see the question. Ask another way.", true),
                None if state["do_not_disturb"] == true => {
                    result("The user does not want to be disturbed: no answer. Ask in the conversation, or carry on without the answer.", true)
                }
                None => result("No answer: the user closed the card or didn't answer in time.", false),
            };
        }
        "progress" if s("id").trim().is_empty() => return result("The id is empty.", true),
        "progress" => {
            let value = match (args["value"].as_f64(), args["done"].as_f64(), args["total"].as_f64()) {
                (_, Some(done), Some(total)) => format!("{done}/{total}"),
                (Some(v), _, _) => v.clamp(0.0, 1.0).to_string(),
                _ => "-".into(),
            };
            let mut cmd = vec!["progress".into(), s("id"), value];
            if let Some(title) = args["title"].as_str() {
                cmd.extend(["--title".into(), title.into()]);
            }
            if let Some(text) = args["text"].as_str() {
                cmd.extend(["--text".into(), text.into()]);
            }
            match args["state"].as_str() {
                Some("done") => cmd.push("--done".into()),
                Some("error") => cmd.push("--error".into()),
                _ => {}
            }
            cmd
        }
        "move" => match move_args(args) {
            Ok(cmd) => {
                // `cursor` va là où est la souris : l'écran donné est ignoré.
                let screen = args["screen"].as_i64().filter(|_| args["to"] != "cursor");
                if let Some(Err(e)) = screen.and_then(|_| state(app, before)).map(|s| check_known(&s, screen, None)) {
                    return result(e, true);
                }
                cmd
            }
            Err(e) => return result(e, true),
        },
        "resize" => match (args["size"].as_f64(), args["percent"].as_f64()) {
            (Some(px), _) if px > 0.0 => vec!["resize".into(), px.round().to_string()],
            (_, Some(pct)) if pct > 0.0 => vec!["resize".into(), format!("{pct}%")],
            _ => return result("Expected size: size in pixels, or percent of the current size.", true),
        },
        other => return result(format!("Unknown tool: {other}"), true),
    };
    let full: Vec<String> = before.iter().cloned().chain(command).collect();
    match relay(app, &full) {
        Ok(()) => result("Done.", false),
        Err(e) => result(format!("Avatar unreachable: {e}"), true),
    }
}

#[cfg(test)]
mod tests {
    use super::{check_known, card_args, input_args, mood_args, move_args};
    use serde_json::json;

    #[test]
    fn deplacements() {
        assert_eq!(move_args(&json!({ "to": "top-right" })).unwrap(), ["move", "top-right"]);
        assert_eq!(move_args(&json!({ "to": "cursor" })).unwrap(), ["move", "cursor"]);
        assert_eq!(move_args(&json!({ "to": "center", "screen": 2 })).unwrap(), ["move", "center", "--screen", "2"]);
        assert_eq!(move_args(&json!({ "x": 10, "y": -5, "screen": 1 })).unwrap(), ["move", "10,-5", "--screen", "1"]);
        assert_eq!(move_args(&json!({ "x": 10, "y": 20 })).unwrap(), ["move", "10,20"]);
        assert!(move_args(&json!({ "to": "center", "screen": 0 })).is_err());
        assert!(move_args(&json!({ "to": "somewhere" })).is_err());
        assert!(move_args(&json!({ "x": 10 })).is_err());
    }

    #[test]
    fn nom_de_l_agent() {
        let name = |info| super::client_name(&info);
        assert_eq!(name(json!({ "name": "claude-code", "version": "2" })).as_deref(), Some("Claude Code"));
        assert_eq!(name(json!({ "name": "x", "title": "Hermès" })).as_deref(), Some("Hermès"));
        assert_eq!([name(json!({})), name(json!({ "name": "-" }))], [None, None]);
    }

    #[test]
    fn ecran_ou_personnage_inconnu() {
        let state = json!({ "screens": [{ "index": 1 }, { "index": 2 }], "characters": [{ "id": "pooka" }, { "id": "cat" }] });
        assert!(check_known(&state, Some(2), Some("cat")).is_ok());
        assert_eq!(check_known(&state, Some(3), None).unwrap_err(), "No screen 3. Screens: 1, 2.");
        assert_eq!(check_known(&state, None, Some("licorne")).unwrap_err(), "No character “licorne”. Characters: pooka, cat.");
    }

    #[test]
    fn cartes_et_etapes() {
        let args = json!({ "title": "Plan", "body": "essai", "checklist": ["lire", { "text": "ecrire", "done": true }], "actions": ["Go"], "seconds": 15 });
        assert_eq!(
            card_args(&args, false).unwrap(),
            ["card", "--title", "Plan", "--body", "essai", "--check", "lire", "--check-done", "ecrire", "--timeout", "15", "--", "Go"]
        );
        // Carte vivante : ni délai, et seules les étapes données changent.
        let args = json!({ "id": "plan", "checklist": [{ "text": "lire", "done": true }] });
        assert_eq!(card_args(&args, true).unwrap(), ["card", "--id", "plan", "--update", "--check-done", "lire"]);
        // Listes vides : étapes et boutons retirés, sans fichier de réponse.
        assert_eq!(card_args(&json!({ "id": "plan", "checklist": [], "actions": [] }), true).unwrap(), ["card", "--id", "plan", "--update", "--no-check", "--no-actions"]);
        assert_eq!(card_args(&json!({ "title": "x", "actions": [] }), false).unwrap(), ["card", "--title", "x", "--timeout", "30"]);
        assert_eq!(card_args(&json!({ "id": "plan", "remove": true }), true).unwrap(), ["card", "--id", "plan", "--remove"]);
        assert!(card_args(&json!({ "title": "x" }), true).is_err());
        assert!(card_args(&json!({ "remove": true }), true).is_err());
        assert!(card_args(&json!({ "id": "plan", "checklist": [""] }), true).is_err());
        // Sans id : carte simple, délai par défaut.
        assert_eq!(card_args(&json!({ "title": "Salut" }), false).unwrap(), ["card", "--title", "Salut", "--timeout", "30"]);
        // Carte vivante à boutons : un fichier de réponse, le même que `card_result` attend ; pas
        // de fichier sans boutons (une mise à jour qui ne change que les étapes le garde).
        let buttons = card_args(&json!({ "id": "plan", "title": "Plan", "actions": ["Oui", "Non"] }), false).unwrap();
        let reply = crate::relay::card_reply_path("plan").to_string_lossy().into_owned();
        assert!(buttons.windows(2).any(|w| w[0] == "--reply" && w[1] == reply), "{buttons:?}");
        assert_eq!(buttons, card_args(&json!({ "id": "plan", "title": "Plan", "actions": ["Oui", "Non"] }), false).unwrap());
        assert!(!card_args(&json!({ "id": "plan", "title": "Plan" }), false).unwrap().iter().any(|a| a == "--reply"));
    }

    #[test]
    fn champ_de_l_outil_ask() {
        let input = json!({ "type": "number", "value": 300, "min": 60, "max": 3600.5, "placeholder": "secondes" });
        assert_eq!(
            input_args(input.as_object().unwrap()).unwrap(),
            ["--input", "number", "--value", "300", "--min", "60", "--max", "3600.5", "--placeholder", "secondes", "--"]
        );
        let input = json!({ "type": "choice", "value": "beta", "options": ["stable", "beta"] });
        assert_eq!(input_args(input.as_object().unwrap()).unwrap(), ["--input", "choice", "--value", "beta", "--", "stable", "beta"]);
        assert!(input_args(json!({ "type": "secret" }).as_object().unwrap()).is_err());
    }

    #[test]
    fn outil_set_mood() {
        let args = json!({ "mood": "happy", "values": { "smile": 0.8, "brow_up": 20 }, "talking": true, "seconds": 5 });
        assert_eq!(mood_args(&args).unwrap(), ["mood", "happy", "brow_up=20", "smile=0.8", "--talking", "--seconds", "5"]);
        assert_eq!(mood_args(&json!({ "talking": false })).unwrap(), ["mood", "--quiet"]);
        assert!(mood_args(&json!({ "values": { "smiel": 1 } })).unwrap_err().contains("smile"));
        assert!(mood_args(&json!({ "values": { "smile": "beaucoup" } })).is_err());
    }
}

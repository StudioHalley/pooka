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

use relay::{ask_blocking, input_value, relay, PARAMS};

/// Les expressions des personnages, telles que les outils les proposent.
macro_rules! names {
    ($($name:literal),* $(,)?) => {
        &[$($name),*]
    };
}
const EMOTIONS: &[&str] = with_emotions!(names);

/// Version du protocole proposée quand le client n'en demande pas.
const PROTOCOL: &str = "2025-06-18";
const POSITIONS: [&str; 5] = ["top-left", "top-right", "bottom-left", "bottom-right", "center"];

const INSTRUCTIONS: &str = "pooka is the user's avatar: a small character shown on top of their windows, \
keeping them company while they work. Its tools show something to the user without going through the \
terminal. Use them sparingly: a bubble (say) for short news, a card (show_card) for richer information, \
a bar (progress) for a long task, a question (ask) only when a decision from the user is really needed. \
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
    let emotion_or_auto = [emotions(), vec!["auto"]].concat();
    // Valeurs brutes de set_mood : une propriété par paramètre, bornée.
    let values: serde_json::Map<String, Value> = PARAMS
        .iter()
        .map(|&(name, min, max, what)| (name.to_string(), json!({ "type": "number", "minimum": min, "maximum": max, "description": what })))
        .collect();
    json!([
        {
            "name": "say",
            "description": "Makes the avatar say a short sentence, in a bubble that disappears by itself. To announce something without interrupting the user.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string", "description": "A short sentence (one or two lines)." }, "emotion": emotion },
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
            "description": "Shows an information card next to the avatar (title, text, optional buttons that close it). Doesn't wait for an answer: to ask a question, use ask.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "actions": choices,
                    "seconds": { "type": "number", "description": "How long it stays, in seconds (30 by default; 0: until the user closes it)." },
                    "emotion": emotion
                },
                "required": ["title"]
            }
        },
        {
            "name": "ask",
            "description": "Asks the user a question, on a card next to the avatar, and waits for the answer: a choice among buttons (choices), or a value typed in a field (input). Returns the choice or the value, or says there was no answer (card closed or timed out).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": { "type": "string" },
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
            "description": "Moves the avatar on the screen: to a corner, to the center, or to a position in pixels.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": { "type": "string", "enum": POSITIONS, "description": "A named position, within the screen's work area." },
                    "x": { "type": "integer", "description": "Top-left corner of the avatar, in screen pixels (with y), instead of to." },
                    "y": { "type": "integer" }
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

/// Résultat d'un appel d'outil : texte, et `isError` si l'outil n'a pas pu agir.
fn result(text: impl Into<String>, error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }], "isError": error })
}

fn call(params: &Value, app: &Path, before: &[String]) -> Value {
    let args = &params["arguments"];
    let s = |k: &str| args[k].as_str().unwrap_or_default().to_string();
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
        "say" if !s("text").trim().is_empty() => with_emotion(vec!["say".into(), s("text")]),
        "say" => return result("The text is empty.", true),
        "set_emotion" => vec!["emote".into(), s("emotion"), args["seconds"].as_f64().unwrap_or(3.0).to_string()],
        "set_mood" => match mood_args(args) {
            Ok(cmd) => cmd,
            Err(e) => return result(e, true),
        },
        "show_card" => {
            let seconds = args["seconds"].as_f64().unwrap_or(30.0);
            let mut cmd = with_emotion(vec!["card".into()]);
            cmd.extend(["--title".into(), s("title"), "--body".into(), s("body"), "--timeout".into(), seconds.to_string(), "--".into()]);
            cmd.extend(list("actions"));
            cmd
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
            return match if input.is_some() { answer.and_then(|a| input_value(&a)) } else { answer } {
                Some(answer) => result(answer, false),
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
        "move" => match (args["to"].as_str(), args["x"].as_i64(), args["y"].as_i64()) {
            (Some(to), _, _) if POSITIONS.contains(&to) => vec!["move".into(), to.into()],
            (_, Some(x), Some(y)) => vec!["move".into(), format!("{x},{y}")],
            _ => return result(format!("Expected position: to among {POSITIONS:?}, or x and y."), true),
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
    use super::{input_args, mood_args};
    use serde_json::json;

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

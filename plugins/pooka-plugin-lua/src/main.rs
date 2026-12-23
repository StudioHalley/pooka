//! Plugin Pooka : des scripts Lua qui réagissent aux événements et font agir l'avatar, comme
//! Hammerspoon sous macOS ou AutoHotkey sous Windows.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Les scripts
//! sont les `*.lua` du dossier de scripts (`scripts/`, à côté de config.yaml, ou le réglage
//! `dir`), lus seulement là : jamais reçus de Pooka, du bus, de Home Assistant ou d'un agent. Ce
//! sont des scripts de confiance, sans bac à sable (ils lancent des commandes, lisent des fichiers).
//!
//! Le dossier est relu dès qu'un fichier change (rechargement à chaud : un état Lua neuf, les
//! minuteries et déclarations d'avant oubliées). Une erreur est dite par l'avatar et écrite dans le
//! Journal (`lua.error`). Le menu de l'avatar a un sous-menu « Scripts » : les éléments ajoutés par
//! les scripts (`menu.add`), « Recharger les scripts », « Ouvrir le dossier des scripts ».
//!
//! Deux fils : celui-ci lit Pooka (stdin) et répond tout de suite ; l'autre fait tourner Lua (un
//! état Lua ne change pas de fil) et reçoit ce qu'il a à faire par un canal. Un script qui demande
//! quelque chose à Pooka (`avatar.state`, `menu.choose`) attend la réponse par un second canal. L'API des scripts :
//! voir `engine` et README.md.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   dir   dossier des scripts (facultatif ; `scripts/` à côté de config.yaml par défaut)

mod engine;
mod sys;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use pooka_i18n::t;
use serde_json::{json, Value};

use engine::{Ask, Engine};

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Script posé dans un dossier de scripts tout neuf : tout en commentaires, il ne fait rien.
const EXAMPLE: (&str, &str) = ("exemple.lua", include_str!("../examples/exemple.lua"));
/// Le dossier des scripts est regardé à ce rythme.
const WATCH: Duration = Duration::from_secs(1);
/// La même erreur n'est pas redite par l'avatar avant ce délai (une minuterie en erreur chaque
/// seconde ne parle pas sans arrêt ; le Journal, lui, a tout).
const QUIET: Duration = Duration::from_secs(60);

/// Attente d'une réponse de Pooka à un script.
const ANSWER: Duration = Duration::from_secs(5);

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn say(text: String, emotion: Option<&str>) {
    notify("notifications/pooka/command", json!({ "kind": "say", "text": text, "emotion": emotion }));
}

fn send_settings() {
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "dir", "label": t!("setting-dir"), "type": "text", "default": "", "placeholder": t!("setting-dir-placeholder"), "help": t!("setting-dir-help") },
    ] }));
}

/// Dossier des scripts : le réglage `dir`, sinon `scripts/` à côté de config.yaml (le dossier de
/// données du plugin est `<config>/data/pooka-plugin-lua`).
fn scripts_dir(settings: &Value, data: Option<PathBuf>) -> Option<PathBuf> {
    match settings["dir"].as_str().map(str::trim).filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => data.and_then(|d| d.parent()?.parent().map(|c| c.join("scripts"))),
    }
}

/// Crée le dossier au besoin, avec le script d'exemple dans un dossier tout neuf.
fn prepare(dir: &Path) {
    if dir.is_dir() {
        return;
    }
    if let Err(e) = std::fs::create_dir_all(dir.join("lib")) {
        eprintln!("{} : {e}", dir.display());
        return;
    }
    let _ = std::fs::write(dir.join(EXAMPLE.0), EXAMPLE.1);
}

/// Empreinte du dossier (noms, dates, tailles des `.lua`, `lib/` compris) : elle change quand un
/// script est ajouté, modifié ou retiré.
fn fingerprint(dir: &Path) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    let mut all = Vec::new();
    for folder in [dir.to_path_buf(), dir.join("lib")] {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "lua") {
                let meta = entry.metadata().ok();
                all.push((path, meta.as_ref().and_then(|m| m.modified().ok()), meta.map_or(0, |m| m.len())));
            }
        }
    }
    all.sort();
    all
}

/// Pose les questions des scripts à Pooka ; `replies` reçoit ses réponses, lues par l'autre fil.
fn asker(replies: Receiver<Value>) -> Ask {
    let next = Cell::new(0u64);
    Rc::new(move |method, params, before| {
        for (method, params) in before {
            notify(&method, params);
        }
        next.set(next.get() + 1);
        let id = next.get();
        send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let end = Instant::now() + ANSWER;
        loop {
            let reply = replies.recv_timeout(end.saturating_duration_since(Instant::now())).map_err(|_| t!("error-no-answer"))?;
            // Une réponse arrivée trop tard, à la question d'avant.
            if reply["id"] != id {
                continue;
            }
            return match reply["error"]["message"].as_str() {
                Some(e) => Err(e.to_string()),
                None => Ok(reply["result"].clone()),
            };
        }
    })
}

enum Msg {
    /// Élément choisi au menu, touche ou geste (`pooka_menu`).
    Choose(String),
    /// Bouton ou curseur d'une carte d'un script (`pooka_action`) : `{ card, action, value? }`.
    Action(Value),
    /// Réponse à une question (`pooka_input`) : `{ id, value }`.
    Answer(Value),
    /// Événement reçu de Pooka.
    Event(Value),
    Quit,
}

/// Le fil de Lua : charge les scripts, suit le dossier, les événements, les choix et les minuteries.
struct Runner {
    dir: Option<PathBuf>,
    engine: Engine,
    ask: Ask,
    seen: Vec<(PathBuf, Option<SystemTime>, u64)>,
    /// Dernière fois que l'avatar a dit chaque erreur.
    said: HashMap<String, Instant>,
}

impl Runner {
    fn new(dir: Option<PathBuf>, ask: Ask) -> Runner {
        if let Some(dir) = &dir {
            prepare(dir);
        }
        let mut runner = Runner { engine: Engine::from_sources(Vec::new(), None, ask.clone()), ask, seen: Vec::new(), said: HashMap::new(), dir };
        runner.reload();
        runner
    }

    /// Relit le dossier ; renvoie le nombre de scripts chargés sans erreur, ou `None` s'il y a eu
    /// une erreur (déjà dite : la bulle « scripts chargés » la cacherait).
    fn reload(&mut self) -> Option<usize> {
        self.seen = self.dir.as_deref().map(fingerprint).unwrap_or_default();
        self.engine.close();
        self.flush();
        self.engine = match &self.dir {
            Some(dir) => Engine::load(dir, self.ask.clone()),
            None => Engine::from_sources(Vec::new(), None, self.ask.clone()),
        };
        eprintln!("scripts chargés : {:?}", self.engine.loaded);
        let count = self.engine.loaded.len();
        (self.flush() == 0).then_some(count)
    }

    /// Envoie ce que les scripts ont demandé, et dit leurs erreurs ; renvoie leur nombre.
    fn flush(&mut self) -> usize {
        for (method, params) in self.engine.take_outbox() {
            notify(&method, params);
        }
        let errors = self.engine.take_errors();
        let count = errors.len();
        for error in errors {
            eprintln!("erreur : {error}");
            notify("notifications/pooka/event", json!({ "type": "lua.error", "data": { "error": error } }));
            let quiet = self.said.get(&error).is_some_and(|at| at.elapsed() < QUIET);
            if !quiet {
                say(t!("script-error", error = error.as_str()), Some("sad"));
                self.said.insert(error, Instant::now());
            }
        }
        count
    }

    fn choose(&mut self, item: &str) {
        match item {
            "reload" => {
                if let Some(count) = self.reload() {
                    say(t!("reloaded", count = count), Some("happy"));
                }
            }
            "open" => {
                if let Some(dir) = &self.dir {
                    if let Err(e) = sys::open(&dir.to_string_lossy()) {
                        say(t!("open-failed", error = e), Some("sad"));
                    }
                }
            }
            item => {
                if !self.engine.choose(item) {
                    eprintln!("élément inconnu : {item}");
                }
                self.flush();
            }
        }
    }

    /// Un script a changé ? On recharge, et l'avatar le dit (on vient d'enregistrer un fichier).
    fn watch(&mut self) {
        let Some(dir) = &self.dir else { return };
        if fingerprint(dir) != self.seen {
            if let Some(count) = self.reload() {
                say(t!("reloaded", count = count), Some("happy"));
            }
        }
    }

    fn run(&mut self, messages: Receiver<Msg>) {
        let mut next_watch = Instant::now() + WATCH;
        loop {
            let timers = self.engine.tick();
            self.flush();
            let wait = timers.unwrap_or(WATCH).min(next_watch.saturating_duration_since(Instant::now()));
            match messages.recv_timeout(wait) {
                Ok(Msg::Choose(item)) => self.choose(&item),
                Ok(Msg::Action(a)) => {
                    self.engine.action(a["card"].as_str().unwrap_or_default(), a["action"].as_str().unwrap_or_default(), a["value"].clone());
                    self.flush();
                }
                Ok(Msg::Answer(a)) => {
                    self.engine.answer(a["id"].as_str().unwrap_or_default(), a["value"].clone());
                    self.flush();
                }
                Ok(Msg::Event(event)) => {
                    self.engine.event(event);
                    self.flush();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            }
            if Instant::now() >= next_watch {
                self.watch();
                next_watch = Instant::now() + WATCH;
            }
        }
    }
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings();
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let dir = scripts_dir(&settings, std::env::var_os("POOKA_PLUGIN_DATA").map(PathBuf::from));
    let (to_lua, messages) = mpsc::channel();
    let (to_asker, replies) = mpsc::channel();
    let lua = std::thread::spawn(move || Runner::new(dir, asker(replies)).run(messages));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let params = &msg["params"];
        // Sans méthode : la réponse à une question d'un script.
        if msg.get("method").is_none() {
            let _ = to_asker.send(msg);
            continue;
        }
        // Une notification de Pooka : un événement suivi.
        let Some(id) = msg.get("id").cloned() else {
            if msg["method"] == "notifications/pooka/event" {
                let _ = to_lua.send(Msg::Event(params.clone()));
            }
            continue;
        };
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-lua", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [{
                "name": "pooka_menu",
                "description": "Choix dans le sous-menu « Scripts » (reload, open, script:<libellé>), ou touche d'un script (hotkey:<touches>).",
                "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } },
            }, {
                "name": "pooka_action",
                "description": "Bouton ou curseur d'une carte d'un script.",
                "inputSchema": { "type": "object", "properties": { "card": { "type": "string" }, "action": { "type": "string" }, "value": { "type": "number" } } },
            }, {
                "name": "pooka_input",
                "description": "Réponse à une question d'un script (null : aucune).",
                "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "value": {} } },
            }] }),
            "tools/call" => {
                let arguments = params["arguments"].clone();
                let _ = to_lua.send(match params["name"].as_str() {
                    Some("pooka_action") => Msg::Action(arguments),
                    Some("pooka_input") => Msg::Answer(arguments),
                    _ => Msg::Choose(arguments["item"].as_str().unwrap_or_default().to_string()),
                });
                json!({ "content": [{ "type": "text", "text": "Transmis aux scripts." }], "isError": false })
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Entrée fermée : Pooka s'est arrêté.
    drop(to_asker);
    let _ = to_lua.send(Msg::Quit);
    let _ = lua.join();
}

#[cfg(test)]
mod tests;

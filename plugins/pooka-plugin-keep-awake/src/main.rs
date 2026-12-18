//! Plugin Pooka : garder l'ordinateur éveillé (pas de mise en veille), un moment ou sans limite.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il met au
//! menu de l'avatar le sous-menu « Garder éveillé » : Non, 30 min, 1 h, 2 h, 4 h, Sans limite ; le
//! choix arrive par l'outil `pooka_menu`. Le titre du sous-menu dit le temps qui reste, et l'avatar
//! dit quand ça commence et quand c'est fini (en baillant). Comment, selon l'OS : voir `power`.
//!
//! Le choix est gardé dans `state.json` (dossier `POOKA_PLUGIN_DATA`) : relancé (langue ou réglage
//! changé), ou au lancement suivant de Pooka, le plugin reprend là où il en était, sans rien dire.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   display   l'écran reste allumé aussi (facultatif ; `true` par défaut)

mod power;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pooka_i18n::t;
use serde_json::{json, Value};

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Durées proposées au menu : (id de l'élément, minutes).
const DURATIONS: [(&str, u64); 4] = [("30m", 30), ("1h", 60), ("2h", 120), ("4h", 240)];
/// Au plus ce délai entre deux mises à jour du temps qui reste, au menu.
const TICK: Duration = Duration::from_secs(15);

/// Ce qui est demandé : rien, jusqu'à une échéance (secondes depuis 1970, et l'élément choisi),
/// ou sans limite.
#[derive(Clone, Debug, PartialEq)]
enum Awake {
    Off,
    Until { end: u64, chosen: String },
    Always,
}

impl Awake {
    /// Élément coché au menu.
    fn chosen(&self) -> &str {
        match self {
            Awake::Off => "off",
            Awake::Until { chosen, .. } => chosen,
            Awake::Always => "always",
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Awake::Off => json!({}),
            Awake::Until { end, chosen } => json!({ "until": end, "chosen": chosen }),
            Awake::Always => json!({ "always": true }),
        }
    }

    /// Relu de `state.json` à l'instant `now` : une échéance passée ne compte plus.
    fn from_json(value: &Value, now: u64) -> Self {
        if value["always"] == true {
            return Awake::Always;
        }
        match (value["until"].as_u64(), value["chosen"].as_str()) {
            (Some(end), Some(chosen)) if end > now => Awake::Until { end, chosen: chosen.into() },
            _ => Awake::Off,
        }
    }
}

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

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Une durée, arrondie à la minute supérieure : « 25 min », « 1 h », « 1 h 12 min ».
fn duration(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => t!("time-minutes", minutes = minutes),
        (hours, 0) => t!("time-hours", hours = hours),
        (hours, minutes) => t!("time-hours-minutes", hours = hours, minutes = minutes),
    }
}

/// Minutes de l'élément `id` du menu ; `None` pour Non, Sans limite ou un élément inconnu.
fn minutes_of(id: &str) -> Option<u64> {
    DURATIONS.iter().find(|(d, _)| *d == id).map(|(_, m)| *m)
}

/// Sous-menu « Garder éveillé », avec le temps qui reste dans son titre.
fn menu(awake: &Awake, now: u64) -> Value {
    let title = match awake {
        Awake::Off => t!("menu-title"),
        Awake::Until { end, .. } => t!("menu-title-left", time = duration(end.saturating_sub(now))),
        Awake::Always => t!("menu-title-always"),
    };
    let chosen = awake.chosen();
    let mut items = vec![json!({ "id": "off", "label": t!("menu-off"), "checked": chosen == "off" })];
    items.extend(DURATIONS.iter().map(|(id, minutes)| json!({ "id": id, "label": duration(minutes * 60), "checked": chosen == *id })));
    items.push(json!({ "id": "always", "label": t!("menu-always"), "checked": chosen == "always" }));
    json!({ "items": [{ "label": title, "items": items }] })
}

fn send_settings() {
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "display", "label": t!("setting-display"), "type": "bool", "default": true, "help": t!("setting-display-help") },
    ] }));
}

enum Msg {
    /// Élément choisi au menu.
    Choose(String),
    /// Pooka s'arrête : la demande au système est levée, le choix reste pour la prochaine fois.
    Quit,
}

/// Tient la demande au système. Il vit sur un seul fil, celui de `keep` (voir `power`).
struct Keeper {
    awake: Awake,
    display: bool,
    inhibitor: Option<power::Inhibitor>,
    state_file: Option<PathBuf>,
    /// Dernier menu envoyé : le temps qui reste ne change pas à chaque tour.
    sent: Option<Value>,
}

impl Keeper {
    /// Passe à `awake` : demande au système, `state.json` et menu. Renvoie faux si le système a
    /// refusé (l'avatar le dit, et rien n'est demandé).
    fn set(&mut self, awake: Awake) -> bool {
        let mut ok = true;
        if awake == Awake::Off {
            self.inhibitor = None;
        } else if self.inhibitor.is_none() {
            match power::Inhibitor::start(self.display) {
                Ok(inhibitor) => self.inhibitor = Some(inhibitor),
                Err(e) => {
                    say(t!("start-failed", error = e), Some("sad"));
                    ok = false;
                }
            }
        }
        self.awake = if ok { awake } else { Awake::Off };
        if let Some(file) = &self.state_file {
            if let Err(e) = std::fs::write(file, self.awake.to_json().to_string()) {
                eprintln!("{} : {e}", file.display());
            }
        }
        self.send_menu();
        ok
    }

    fn send_menu(&mut self) {
        let menu = menu(&self.awake, now());
        if self.sent.as_ref() != Some(&menu) {
            notify("notifications/pooka/menu", menu.clone());
            self.sent = Some(menu);
        }
    }

    /// Choix au menu, dit par l'avatar.
    fn choose(&mut self, id: &str) {
        let was_on = self.awake != Awake::Off;
        let (awake, text) = match (id, minutes_of(id)) {
            ("off", _) => (Awake::Off, was_on.then(|| t!("awake-off"))),
            ("always", _) => (Awake::Always, Some(t!("awake-always"))),
            (_, Some(minutes)) => (Awake::Until { end: now() + minutes * 60, chosen: id.into() }, Some(t!("awake-for", time = duration(minutes * 60)))),
            _ => return,
        };
        let on = awake != Awake::Off;
        if self.set(awake) {
            if let Some(text) = text {
                say(text, on.then_some("happy"));
            }
        }
    }

    /// Un tour d'horloge : l'échéance est-elle passée ? Sinon, le temps qui reste au menu.
    fn tick(&mut self) {
        match self.awake {
            Awake::Until { end, .. } if end <= now() => {
                self.set(Awake::Off);
                say(t!("awake-ended"), Some("sleepy"));
            }
            _ => self.send_menu(),
        }
    }

    /// Attente jusqu'au prochain tour ; `None` : rien à surveiller.
    fn wait(&self) -> Option<Duration> {
        match self.awake {
            Awake::Until { end, .. } => Some(Duration::from_secs(end.saturating_sub(now())).min(TICK)),
            _ => None,
        }
    }
}

/// Le fil qui tient la demande : il reprend le choix gardé, puis suit les choix du menu et
/// l'horloge jusqu'à l'arrêt de pooka.
fn keep(display: bool, state_file: Option<PathBuf>, messages: Receiver<Msg>) {
    let saved = state_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let mut keeper = Keeper { awake: Awake::Off, display, inhibitor: None, state_file, sent: None };
    keeper.set(Awake::from_json(&saved, now()));
    loop {
        let message = match keeper.wait() {
            Some(wait) => messages.recv_timeout(wait),
            None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Msg::Choose(id)) => keeper.choose(&id),
            Err(RecvTimeoutError::Timeout) => keeper.tick(),
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings();
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let display = settings["display"].as_bool().unwrap_or(true);
    let state_file = std::env::var_os("POOKA_PLUGIN_DATA").map(|d| PathBuf::from(d).join("state.json"));
    let (keeper, messages) = mpsc::channel();
    let keeping = std::thread::spawn(move || keep(display, state_file, messages));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-keep-awake", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [{
                "name": "pooka_menu",
                "description": "Choix dans le sous-menu « Garder éveillé » : off, 30m, 1h, 2h, 4h ou always.",
                "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } },
            }] }),
            "tools/call" => {
                let item = params["arguments"]["item"].as_str().unwrap_or_default();
                let (text, error) = if matches!(item, "off" | "always") || minutes_of(item).is_some() {
                    let _ = keeper.send(Msg::Choose(item.to_string()));
                    (format!("{item} choisi."), false)
                } else {
                    (format!("élément inconnu : {item}"), true)
                };
                json!({ "content": [{ "type": "text", "text": text }], "isError": error })
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Entrée fermée : Pooka s'est arrêté. La demande est levée avant de partir.
    let _ = keeper.send(Msg::Quit);
    let _ = keeping.join();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn french() {
        pooka_i18n::init(LOCALES, Some("fr"));
    }

    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn durees_a_la_minute_superieure() {
        french();
        assert_eq!(duration(25 * 60 - 30), "25 min");
        assert_eq!(duration(60 * 60), "1 h");
        assert_eq!(duration(72 * 60), "1 h 12 min");
        assert_eq!(duration(1), "1 min");
    }

    #[test]
    fn choix_garde_puis_relu() {
        let until = Awake::Until { end: 1_000, chosen: "1h".into() };
        assert_eq!(Awake::from_json(&until.to_json(), 900), until);
        assert_eq!(Awake::from_json(&until.to_json(), 1_000), Awake::Off, "échéance passée");
        assert_eq!(Awake::from_json(&Awake::Always.to_json(), 5_000), Awake::Always);
        assert_eq!(Awake::from_json(&Awake::Off.to_json(), 0), Awake::Off);
        assert_eq!(Awake::from_json(&Value::Null, 0), Awake::Off, "pas encore de state.json");
    }

    #[test]
    fn menu_avec_le_temps_qui_reste() {
        french();
        let m = menu(&Awake::Until { end: 10_000 + 72 * 60, chosen: "2h".into() }, 10_000);
        let sub = &m["items"][0];
        assert_eq!(sub["label"], "Garder éveillé · encore 1 h 12 min");
        let checked: Vec<&str> = sub["items"].as_array().unwrap().iter().filter(|i| i["checked"] == true).map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(checked, ["2h"]);
        let labels: Vec<&str> = sub["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Non", "30 min", "1 h", "2 h", "4 h", "Sans limite"]);
        assert_eq!(menu(&Awake::Off, 0)["items"][0]["label"], "Garder éveillé");
    }
}

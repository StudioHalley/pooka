//! Plugin Pooka : des mini applis web dans des cartes, à côté de l'avatar.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Chaque appli
//! de son réglage `apps` (une table : Réglages › Web › Applis web ouvre une grille où en ajouter,
//! en modifier, en retirer) a sa carte vivante, dont le champ `web` dit au cœur quelle page
//! montrer, et à quelle taille. Le plugin ne charge rien lui-même : il ne fait que décrire.
//!
//! - Sous-menu « Web » de l'avatar : une appli par élément ; la choisir ouvre sa carte
//!   (`pooka_menu`), qui reste jusqu'à ce qu'on la ferme.
//! - Engrenage d'une carte : « Recharger » (le `key` de la page change, le cœur la recharge) et
//!   « Ouvrir dans le navigateur » (`pooka_action`), puis les modes d'affichage du cœur.
//! - Une adresse sans `http://` devant en reçoit un ; autre chose que `http(s)` est laissé de
//!   côté, avec un mot dans le journal du plugin.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   apps   les applis : `name`, `url`, et, facultatifs, `width` et `height` (pixels) et `display`
//!          (`hidden`, par défaut : ouverte depuis le menu ; `always` : toujours affichée)
//! Quand ils changent, Pooka relance le plugin : rien à garder d'un lancement à l'autre.

use std::io::{BufRead, Write};

use pooka_i18n::t;
use serde_json::{json, Value};

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Taille du cadre d'une appli, en pixels : par défaut, et bornes proposées dans la grille (le
/// cœur borne encore à la place qu'il a autour de l'avatar).
const WIDTH: (u64, u64, u64) = (200, 280, 400);
const HEIGHT: (u64, u64, u64) = (60, 220, 520);

/// Une appli du réglage `apps`.
#[derive(Debug, PartialEq)]
struct App {
    /// Id de sa carte et de son élément de menu : `app-<nom en minuscules, sans signes>`.
    id: String,
    name: String,
    url: String,
    width: u64,
    height: u64,
    /// `always` ou `hidden`.
    display: &'static str,
    /// Nombre de « Recharger » : le `key` de la page.
    reloads: u64,
}

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

/// Adresse d'une appli : en `http(s)`, avec `http://` devant s'il manque (`192.168.1.10:8097`).
/// `None` : vide, ou un autre protocole (`file:`, `javascript:`…).
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let lower = text.to_lowercase();
    let known = ["http://", "https://"].iter().find(|scheme| lower.starts_with(**scheme));
    let url = match known {
        Some(scheme) if text.len() > scheme.len() => text.to_string(),
        Some(_) => return None,
        // Un autre protocole : deux-points avant le premier `/`, sans que ce soit un port.
        None if text.is_empty() || text.contains(char::is_whitespace) => return None,
        None => {
            let host = text.split('/').next().unwrap_or_default();
            match host.split_once(':') {
                Some((_, port)) if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) => return None,
                _ => format!("http://{text}"),
            }
        }
    };
    Some(url)
}

/// Nom en id : minuscules, chiffres et tirets (« Tableau de bord » → `tableau-de-bord`).
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Les applis du réglage `apps`, dans l'ordre ; les lignes sans nom ni adresse valable sont
/// laissées (dites dans `skipped`). Deux applis du même nom ont des ids distincts (`-2`, `-3`…).
fn apps(settings: &Value, skipped: &mut Vec<String>) -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    for row in settings["apps"].as_array().into_iter().flatten() {
        let name = row["name"].as_str().unwrap_or_default().trim();
        let given = row["url"].as_str().unwrap_or_default();
        let Some(url) = address(given).filter(|_| !name.is_empty()) else {
            skipped.push(format!("appli laissée de côté : « {name} », adresse « {given} »"));
            continue;
        };
        let size = |key: &str, (min, default, max): (u64, u64, u64)| row[key].as_f64().map_or(default, |n| (n.round().max(0.0) as u64).clamp(min, max));
        let base = match slug(name) {
            s if s.is_empty() => "app".to_string(),
            s => format!("app-{s}"),
        };
        let id = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| out.iter().all(|a| a.id != *id)).unwrap_or(base.clone());
        let display = if row["display"] == "always" { "always" } else { "hidden" };
        out.push(App { id, name: name.to_string(), url, width: size("width", WIDTH), height: size("height", HEIGHT), display, reloads: 0 });
    }
    out
}

/// La carte d'une appli : son nom, sa page, et « Recharger » et « Ouvrir dans le navigateur »
/// dans son engrenage.
fn card(app: &App) -> Value {
    json!({
        "id": app.id,
        "title": app.name,
        "web": { "url": app.url, "width": app.width, "height": app.height, "key": app.reloads },
        "actions": [],
        "menu": [
            { "id": "reload", "label": t!("action-reload") },
            { "id": "browser", "label": t!("action-browser") },
        ],
        "display": app.display,
    })
}

/// Sous-menu « Web » : une appli par élément ; sans appli, rien au menu.
fn menu(apps: &[App]) -> Value {
    let items: Vec<Value> = apps.iter().map(|a| json!({ "id": a.id, "label": a.name })).collect();
    if items.is_empty() {
        json!({ "items": [] })
    } else {
        json!({ "items": [{ "label": t!("menu-title"), "items": items }] })
    }
}

/// Les réglages : la table des applis, éditée dans la fenêtre en grille du cœur.
fn settings_schema() -> Value {
    let size = |key: &str, label: String, (min, default, max): (u64, u64, u64)| json!({ "key": key, "label": label, "type": "number", "min": min, "max": max, "step": 10, "default": default });
    json!({ "label": t!("settings-label"), "items": [{
        "key": "apps",
        "label": t!("setting-apps"),
        "type": "table",
        "help": t!("setting-apps-help"),
        "columns": [
            { "key": "name", "label": t!("column-name"), "type": "text", "required": true, "placeholder": t!("column-name-example") },
            { "key": "url", "label": t!("column-url"), "type": "text", "required": true, "placeholder": "http://192.168.1.10:8080/", "grow": 2 },
            size("width", t!("column-width"), WIDTH),
            size("height", t!("column-height"), HEIGHT),
            { "key": "display", "label": t!("column-display"), "type": "choice", "default": "hidden", "options": [
                { "value": "hidden", "label": t!("display-hidden") },
                { "value": "always", "label": t!("display-always") },
            ] },
        ],
    }] })
}

/// Ouvre l'adresse dans le navigateur par défaut.
fn browse(url: &str) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(url).spawn().map(|_| ())
}

/// Élément choisi au menu : la carte de l'appli, à ouvrir. `None` : appli inconnue.
fn chosen(apps: &[App], item: &str) -> Option<Value> {
    apps.iter().find(|a| a.id == item).map(|a| json!({ "card": card(a), "open": true }))
}

/// « Recharger » d'une carte : la carte avec un nouveau `key`. `None` : appli inconnue.
fn reloaded(apps: &mut [App], id: &str) -> Option<Value> {
    let app = apps.iter_mut().find(|a| a.id == id)?;
    app.reloads += 1;
    Some(json!({ "card": card(app) }))
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    notify("notifications/pooka/settings", settings_schema());
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut skipped = Vec::new();
    let mut apps = apps(&settings, &mut skipped);
    skipped.iter().for_each(|line| eprintln!("{line}"));
    for app in &apps {
        notify("notifications/pooka/card", json!({ "card": card(app) }));
    }
    notify("notifications/pooka/menu", menu(&apps));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-web", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => {
                let text = json!({ "type": "string" });
                json!({ "tools": [
                    { "name": "pooka_menu", "description": "Appli choisie dans le sous-menu « Web » : sa carte s'ouvre.",
                      "inputSchema": { "type": "object", "properties": { "item": text } } },
                    { "name": "pooka_action", "description": "Engrenage d'une carte : reload (recharger la page) ou browser (l'ouvrir dans le navigateur).",
                      "inputSchema": { "type": "object", "properties": { "card": text, "action": text } } },
                ] })
            }
            "tools/call" => {
                let args = &params["arguments"];
                let text = |key: &str| args[key].as_str().unwrap_or_default();
                let done: Result<String, String> = match (params["name"].as_str().unwrap_or_default(), text("action")) {
                    ("pooka_menu", _) => match chosen(&apps, text("item")) {
                        Some(card) => {
                            notify("notifications/pooka/card", card);
                            Ok(format!("{} ouverte.", text("item")))
                        }
                        None => Err(format!("appli inconnue : {}", text("item"))),
                    },
                    ("pooka_action", "reload") => match reloaded(&mut apps, text("card")) {
                        Some(card) => {
                            notify("notifications/pooka/card", card);
                            Ok(format!("{} rechargée.", text("card")))
                        }
                        None => Err(format!("appli inconnue : {}", text("card"))),
                    },
                    ("pooka_action", "browser") => match apps.iter().find(|a| a.id == text("card")) {
                        Some(app) => browse(&app.url).map(|_| format!("{} ouverte dans le navigateur.", app.id)).map_err(|e| e.to_string()),
                        None => Err(format!("appli inconnue : {}", text("card"))),
                    },
                    (tool, action) => Err(format!("inconnu : {tool} {action}")),
                };
                let error = done.is_err();
                json!({ "content": [{ "type": "text", "text": done.unwrap_or_else(|e| e) }], "isError": error })
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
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
    fn adresses() {
        assert_eq!(address(" http://x:8097/ ").as_deref(), Some("http://x:8097/"));
        assert_eq!(address("HTTPS://exemple.org/a?b=1").as_deref(), Some("HTTPS://exemple.org/a?b=1"));
        assert_eq!(address("192.168.1.10:8097").as_deref(), Some("http://192.168.1.10:8097"));
        assert_eq!(address("localhost:3000/tableau").as_deref(), Some("http://localhost:3000/tableau"));
        assert_eq!(address("exemple.org/a:b").as_deref(), Some("http://exemple.org/a:b"));
        for wrong in ["", "  ", "http://", "file:///c:/x.html", "javascript:alert(1)", "data:text/html,x", "deux mots", "x:"] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn noms_en_ids() {
        assert_eq!(slug("Tableau de bord"), "tableau-de-bord");
        assert_eq!(slug("  Météo (Québec) !"), "météo-québec");
        assert_eq!(slug("***"), "");
    }

    #[test]
    fn applis_des_reglages() {
        let settings = json!({ "apps": [
            { "name": " Kanban ", "url": "192.168.1.10:8097", "width": 360, "height": 9000, "display": "always" },
            { "name": "Kanban", "url": "https://k/" },
            { "name": "", "url": "http://sans-nom/" },
            { "name": "Fichier", "url": "file:///c:/x.html" },
            "pas une ligne",
            { "name": "***", "url": "http://x/", "width": 10, "display": "autre" },
        ] });
        let mut skipped = Vec::new();
        let apps = apps(&settings, &mut skipped);
        let seen: Vec<(&str, &str, &str, u64, u64, &str)> = apps.iter().map(|a| (a.id.as_str(), a.name.as_str(), a.url.as_str(), a.width, a.height, a.display)).collect();
        assert_eq!(
            seen,
            [
                ("app-kanban", "Kanban", "http://192.168.1.10:8097", 360, 520, "always"),
                ("app-kanban-2", "Kanban", "https://k/", 280, 220, "hidden"),
                ("app", "***", "http://x/", 200, 220, "hidden"),
            ]
        );
        assert_eq!(skipped.len(), 3, "{skipped:?}");
        assert!(super::apps(&json!({}), &mut skipped).is_empty());
    }

    #[test]
    fn carte_menu_et_rechargement() {
        french();
        let mut apps = apps(&json!({ "apps": [{ "name": "Kanban", "url": "http://k/" }, { "name": "Météo", "url": "http://m/", "display": "always" }] }), &mut Vec::new());
        let c = card(&apps[0]);
        assert_eq!(c["web"], json!({ "url": "http://k/", "width": 280, "height": 220, "key": 0 }));
        assert_eq!((c["id"].as_str(), c["title"].as_str(), c["display"].as_str()), (Some("app-kanban"), Some("Kanban"), Some("hidden")));
        let labels: Vec<&str> = c["menu"].as_array().unwrap().iter().map(|m| m["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Recharger", "Ouvrir dans le navigateur"]);
        assert_eq!(menu(&apps), json!({ "items": [{ "label": "Web", "items": [{ "id": "app-kanban", "label": "Kanban" }, { "id": "app-météo", "label": "Météo" }] }] }));
        assert_eq!(menu(&[]), json!({ "items": [] }));
        // Depuis le menu : ouverte ; rechargée : un nouveau `key`, sans l'ouvrir.
        let opened = chosen(&apps, "app-météo").unwrap();
        assert_eq!((opened["open"].as_bool(), opened["card"]["display"].as_str()), (Some(true), Some("always")));
        assert!(chosen(&apps, "app-inconnue").is_none());
        let again = reloaded(&mut apps, "app-kanban").unwrap();
        assert_eq!((again["card"]["web"]["key"].as_u64(), again.get("open")), (Some(1), None));
        assert!(reloaded(&mut apps, "app-inconnue").is_none());
    }

    #[test]
    fn reglage_en_table() {
        french();
        let schema = settings_schema();
        let apps = &schema["items"][0];
        assert_eq!((schema["label"].as_str(), apps["key"].as_str(), apps["type"].as_str()), (Some("Web"), Some("apps"), Some("table")));
        let columns: Vec<(&str, &str, bool)> = apps["columns"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap(), c["type"].as_str().unwrap(), c["required"] == true)).collect();
        assert_eq!(columns, [("name", "text", true), ("url", "text", true), ("width", "number", false), ("height", "number", false), ("display", "choice", false)]);
    }
}

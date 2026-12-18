//! Plugin Pooka : notifications Windows sur l'avatar (API WinRT `UserNotificationListener`).
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Chaque
//! nouvelle notification toast devient une carte vivante (appli, titre, texte). Son × (action
//! `close` du menu) la retire aussi du centre de notifications de Windows ; son engrenage propose
//! Ignorer cette appli, qui ajoute l'appli aux exceptions (`ignore` dans config.yaml) et cache
//! ses cartes.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   ignore  noms d'applis dont on n'affiche pas les notifications (facultatif)
//!
//! Les notifications déjà présentes au lancement ne sont pas montrées : seulement les nouvelles,
//! relevées toutes les 1,5 s. Au plus trois cartes à la fois sur l'avatar.
//!
//! `--probe` : essai d'accès, qui compte les notifications par appli sans afficher leur contenu.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pooka_i18n::t;
use serde_json::{json, Value};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

const POLL: Duration = Duration::from_millis(1500);
const MAX_CARDS: usize = 3;

/// Notification affichée sur l'avatar.
struct Shown {
    id: u32,
    app: String,
}

struct State {
    ignore: HashSet<String>,
    /// Cartes affichées, la plus récente à la fin.
    shown: Vec<Shown>,
}

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn remove_card(id: u32) {
    notify("notifications/pooka/card", json!({ "card": { "id": id.to_string(), "remove": true } }));
}

fn say(text: &str) {
    notify("notifications/pooka/command", json!({ "kind": "say", "text": text, "emotion": null }));
}

/// Appli et lignes de texte d'une notification.
fn read(n: &UserNotification) -> Option<(String, Vec<String>)> {
    let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).ok()?.to_string();
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok()?;
    let texts = binding.GetTextElements().ok()?.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect();
    Some((app, texts))
}

fn show(state: &mut State, id: u32, app: String, texts: &[String]) {
    let card = json!({
        "id": id.to_string(),
        "title": app,
        "subtitle": texts.first().cloned().unwrap_or_default(),
        "body": texts.get(1..).unwrap_or_default().join("\n"),
        "menu": [
            { "id": "close", "label": t!("menu-close") },
            { "id": "ignore", "label": t!("menu-ignore") },
        ],
    });
    notify("notifications/pooka/card", json!({ "card": card, "event": true }));
    state.shown.push(Shown { id, app });
    // Au-delà, la plus ancienne quitte l'avatar (elle reste dans Windows).
    while state.shown.len() > MAX_CARDS {
        remove_card(state.shown.remove(0).id);
    }
}

/// Relève les notifications et pousse les nouvelles ; retire les cartes de celles qui ont
/// disparu de Windows.
fn watch(listener: &UserNotificationListener, state: &Mutex<State>) {
    let mut known: Option<HashSet<u32>> = None;
    loop {
        let current: HashMap<u32, UserNotification> = match listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
            Ok(list) => list.into_iter().filter_map(|n| Some((n.Id().ok()?, n))).collect(),
            Err(e) => {
                eprintln!("lecture des notifications impossible : {e}");
                std::thread::sleep(POLL);
                continue;
            }
        };
        if let Some(known) = &known {
            let mut st = state.lock().unwrap();
            // Plus ancienne d'abord : leurs id croissent avec le temps.
            let mut new: Vec<&u32> = current.keys().filter(|id| !known.contains(id)).collect();
            new.sort();
            for id in new {
                if let Some((app, texts)) = read(&current[id]) {
                    if !st.ignore.contains(&app) {
                        show(&mut st, *id, app, &texts);
                    }
                }
            }
            let gone: Vec<u32> = st.shown.iter().map(|s| s.id).filter(|id| !current.contains_key(id)).collect();
            for id in gone {
                st.shown.retain(|s| s.id != id);
                remove_card(id);
            }
        }
        known = Some(current.into_keys().collect());
        std::thread::sleep(POLL);
    }
}

/// Clic sur un bouton d'une carte.
fn action(listener: &UserNotificationListener, state: &Mutex<State>, card: &str, action: &str) -> Result<String, String> {
    let id: u32 = card.parse().map_err(|_| format!("carte inconnue : {card}"))?;
    let mut st = state.lock().unwrap();
    match action {
        "close" => {
            st.shown.retain(|s| s.id != id);
            remove_card(id);
            listener.RemoveNotification(id).map_err(|e| e.to_string())?;
            Ok("Notification fermée.".into())
        }
        "ignore" => {
            let app = st.shown.iter().find(|s| s.id == id).map(|s| s.app.clone()).ok_or("carte déjà fermée")?;
            st.ignore.insert(app.clone());
            notify("notifications/pooka/config_add", json!({ "key": "ignore", "value": app }));
            let hidden: Vec<u32> = st.shown.iter().filter(|s| s.app == app).map(|s| s.id).collect();
            st.shown.retain(|s| s.app != app);
            hidden.into_iter().for_each(remove_card);
            say(&t!("ignored", app = app.as_str()));
            Ok(format!("{app} ignorée."))
        }
        other => Err(format!("action inconnue : {other}")),
    }
}

/// Répond aux requêtes de Pooka jusqu'à la fermeture de l'entrée.
fn serve(listener: &UserNotificationListener, state: &Mutex<State>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-notifications", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [{
                "name": "pooka_action",
                "description": "Clic sur un bouton d'une carte de notification.",
                "inputSchema": { "type": "object", "properties": { "card": { "type": "string" }, "action": { "type": "string" } } },
            }] }),
            "tools/call" => {
                let args = &params["arguments"];
                let done = action(listener, state, args["card"].as_str().unwrap_or_default(), args["action"].as_str().unwrap_or_default());
                let (text, error) = match done {
                    Ok(t) => (t, false),
                    Err(t) => (t, true),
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
}

fn status_name(s: UserNotificationListenerAccessStatus) -> &'static str {
    match s {
        UserNotificationListenerAccessStatus::Allowed => "autorisé",
        UserNotificationListenerAccessStatus::Denied => "refusé",
        _ => "non précisé",
    }
}

fn probe() -> windows::core::Result<()> {
    let listener = UserNotificationListener::Current()?;
    println!("état avant demande : {}", status_name(listener.GetAccessStatus()?));
    let status = listener.RequestAccessAsync()?.join()?;
    println!("réponse à RequestAccessAsync : {}", status_name(status));
    if status != UserNotificationListenerAccessStatus::Allowed {
        return Ok(());
    }
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    println!("{} notification(s) dans le centre de notifications", list.Size()?);
    for n in list {
        match read(&n) {
            Some((app, texts)) => println!("  id {} : {app} ({} ligne(s) de texte)", n.Id()?, texts.len()),
            None => println!("  id {} : illisible", n.Id()?),
        }
    }
    Ok(())
}

pub fn main() {
    pooka_i18n::init(super::LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    if std::env::args().any(|a| a == "--probe") {
        if let Err(e) = probe() {
            println!("erreur : {e} (code {:#x})", e.code().0);
        }
        return;
    }
    // Réglages proposés au menu « Réglages » de pooka.
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "ignore", "label": t!("setting-ignore"), "type": "list", "placeholder": t!("setting-ignore-placeholder"), "help": t!("setting-ignore-help") },
    ] }));
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let ignore = settings["ignore"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let state = Arc::new(Mutex::new(State { ignore, shown: Vec::new() }));
    let listener = match UserNotificationListener::Current() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("API des notifications indisponible : {e}");
            return serve_without_access(&state);
        }
    };
    let allowed = listener.RequestAccessAsync().and_then(|op| op.join()).map(|s| s == UserNotificationListenerAccessStatus::Allowed);
    if allowed != Ok(true) {
        eprintln!("accès aux notifications refusé");
        say(&t!("no-access"));
        return serve_without_access(&state);
    }
    let watcher = (listener.clone(), state.clone());
    std::thread::spawn(move || watch(&watcher.0, &watcher.1));
    serve(&listener, &state);
}

/// Sans accès : on reste en vie (sinon Pooka nous relancerait en boucle) jusqu'à la fermeture
/// de l'entrée, en répondant aux requêtes sans rien faire.
fn serve_without_access(_state: &Mutex<State>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Some(id) = serde_json::from_str::<Value>(&line).ok().and_then(|m| m.get("id").cloned()) {
            send(json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
        }
    }
}

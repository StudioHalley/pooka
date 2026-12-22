//! Plugin Pooka : un connecteur de chat compatible OpenAI. L'onglet Chat de la fenêtre du
//! terminal (dans le cœur) lui confie chaque message, avec toute la discussion ; il la passe à un
//! serveur qui parle l'API de chat d'OpenAI (`/v1/chat/completions` : Ollama, vLLM,
//! LM Studio, Hermes Agent…) et renvoie la réponse morceau par morceau.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP) :
//! - au lancement : `notifications/pooka/chat_connector` `{ label }`, et l'élément de menu qui
//!   ouvre l'onglet Chat sur ce connecteur (`notifications/pooka/chat` `{ show: true }`) ;
//! - outil `pooka_chat` `{ request, messages }` : répond tout de suite, puis envoie la réponse
//!   par `notifications/pooka/chat` `{ request, delta }` et la termine par `{ request, done }` ou
//!   `{ request, error }` ;
//! - notification `notifications/pooka/chat_stop` `{ request }` : la réponse est abandonnée.
//! Le cœur garde les discussions ; ce plugin ne garde rien.
//!
//! Pour avoir plusieurs connecteurs (Ollama et vLLM, par exemple), plusieurs entrées dans
//! `plugins:` de config.yaml, avec des noms différents et `plugin: pooka-plugin-chat`.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   label         nom du connecteur, dans l'onglet Chat et le menu (`Chat` par défaut)
//!   url           adresse de l'API, `/v1` compris (`http://hôte:11434/v1`)
//!   model         modèle demandé au serveur
//!   api_key       clé de l'API, si le serveur en demande une (secret)
//!   system        consigne système, en tête de chaque discussion (facultatif)
//!   gpu_service   service de la file gpu-fifo à détenir pendant la réponse (`ollama`) ; vide :
//!                 pas de file
//!   gpu_fifo_url  adresse Valkey de la file (secret) ; sinon `GPU_FIFO_REDIS_URL` ou
//!                 `~/.config/gpu-fifo/redis-url`

mod gpu;
mod openai;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pooka_i18n::t;
use serde_json::{json, Value};

const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// L'élément du menu : ouvrir l'onglet Chat sur ce connecteur.
const ITEM: &str = "open";
/// Attente du GPU (file et démarrage du service, chargement du modèle compris) avant de
/// renoncer : on attend une réponse, mais pas indéfiniment.
const GPU_WAIT: Duration = Duration::from_secs(180);
/// Nom de l'appelant dans la file gpu-fifo (`projet.tâche`).
const OWNER: &str = "pooka.chat";

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn tool_result(text: &str, error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": error })
}

#[derive(Clone)]
struct Settings {
    label: String,
    url: String,
    model: String,
    api_key: Option<String>,
    system: String,
    gpu_service: String,
    gpu_url: Option<String>,
}

impl Settings {
    fn from(v: &Value) -> Self {
        let text = |key: &str, default: &str| v[key].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(default).to_string();
        Settings {
            label: text("label", "Chat"),
            url: text("url", ""),
            model: text("model", ""),
            api_key: v["api_key"].as_str().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string),
            system: v["system"].as_str().unwrap_or_default().to_string(),
            gpu_service: text("gpu_service", ""),
            gpu_url: v["gpu_fifo_url"].as_str().map(str::to_string),
        }
    }

    /// Ce qui manque pour répondre, dit à l'utilisateur.
    fn missing(&self) -> Option<String> {
        if self.url.is_empty() {
            Some(t!("missing-url"))
        } else if self.model.is_empty() {
            Some(t!("missing-model"))
        } else {
            None
        }
    }
}

fn send_settings() {
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "label", "label": t!("setting-label"), "type": "text", "default": "Chat", "placeholder": "Ollama", "help": t!("setting-label-help") },
        { "key": "url", "label": t!("setting-url"), "type": "text", "placeholder": "http://localhost:11434/v1", "help": t!("setting-url-help") },
        { "key": "model", "label": t!("setting-model"), "type": "text", "placeholder": "llama3.1:8b", "help": t!("setting-model-help") },
        { "key": "api_key", "label": t!("setting-api-key"), "type": "secret", "help": t!("setting-api-key-help") },
        { "key": "system", "label": t!("setting-system"), "type": "text", "default": "", "help": t!("setting-system-help") },
        { "key": "gpu_service", "label": t!("setting-gpu-service"), "type": "text", "default": "", "placeholder": "ollama", "help": t!("setting-gpu-service-help") },
        { "key": "gpu_fifo_url", "label": t!("setting-gpu-url"), "type": "secret", "help": t!("setting-gpu-url-help") },
    ] }));
}

/// Réponses en cours : de quoi les abandonner, par requête.
type Running = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

/// Répond à une requête de Pooka, à côté de la boucle qui lit stdin.
fn answer(settings: &Settings, request: &str, turns: &[openai::Turn], cancel: &AtomicBool) -> Result<(), String> {
    if let Some(missing) = settings.missing() {
        return Err(missing);
    }
    let started = Instant::now();
    // Le GPU, seulement autour de l'appel au serveur ; rendu à la fin (`Drop`).
    let _lease = if settings.gpu_service.is_empty() {
        None
    } else {
        let url = gpu::url(settings.gpu_url.as_deref()).ok_or_else(|| t!("no-gpu-url"))?;
        match gpu::acquire(&url, &settings.gpu_service, OWNER, GPU_WAIT, cancel) {
            Ok(lease) => Some(lease),
            Err(reason) if reason == "cancelled" => return Ok(()),
            Err(reason) => return Err(t!("gpu-unavailable", reason = reason)),
        }
    };
    let server = openai::Server { url: &settings.url, model: &settings.model, api_key: settings.api_key.as_deref(), system: &settings.system };
    let mut chars = 0;
    let result = openai::stream(&server, turns, cancel, |delta| {
        chars += delta.chars().count();
        notify("notifications/pooka/chat", json!({ "request": request, "delta": delta }));
    });
    // Jamais le contenu dans le journal : seulement sa taille et sa durée.
    eprintln!("requête {request} : {chars} caractères en {:.1} s{}", started.elapsed().as_secs_f64(), if result.is_err() { ", en échec" } else { "" });
    result
}

fn start(settings: &Settings, running: &Running, args: &Value) -> Result<(), String> {
    let request = args["request"].as_str().filter(|r| !r.is_empty()).ok_or("request absent")?.to_string();
    let turns: Vec<openai::Turn> = args["messages"].as_array().ok_or("messages absent")?.iter().map(openai::Turn::from).collect();
    let cancel = Arc::new(AtomicBool::new(false));
    running.lock().unwrap().insert(request.clone(), cancel.clone());
    let (settings, running) = (settings.clone(), running.clone());
    std::thread::spawn(move || {
        let result = answer(&settings, &request, &turns, &cancel);
        running.lock().unwrap().remove(&request);
        if cancel.load(Ordering::Relaxed) {
            return; // Pooka a déjà clos la réponse
        }
        match result {
            Ok(()) => notify("notifications/pooka/chat", json!({ "request": request, "done": true })),
            Err(error) => notify("notifications/pooka/chat", json!({ "request": request, "error": error })),
        }
    });
    Ok(())
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings();
    let raw: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let settings = Settings::from(&raw);
    notify("notifications/pooka/chat_connector", json!({ "label": settings.label }));
    notify("notifications/pooka/menu", json!({ "items": [{ "id": ITEM, "label": t!("menu-open", name = settings.label.as_str()) }] }));
    if let Some(missing) = settings.missing() {
        eprintln!("{missing}");
    }
    let running: Running = Arc::default();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let params = &msg["params"];
        let Some(id) = msg.get("id").cloned() else {
            if msg["method"] == "notifications/pooka/chat_stop" {
                if let Some(cancel) = params["request"].as_str().and_then(|r| running.lock().unwrap().get(r).cloned()) {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            continue;
        };
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-chat", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [
                { "name": "pooka_menu", "description": "Ouvrir l'onglet Chat sur ce connecteur.", "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } } },
                { "name": "pooka_chat", "description": "Répondre à une discussion (la réponse arrive par notifications/pooka/chat).", "inputSchema": { "type": "object", "properties": { "request": { "type": "string" }, "messages": { "type": "array" } } } },
            ] }),
            "tools/call" => {
                let args = &params["arguments"];
                match params["name"].as_str().unwrap_or_default() {
                    "pooka_menu" if args["item"] == ITEM => {
                        notify("notifications/pooka/chat", json!({ "show": true }));
                        tool_result("Onglet Chat ouvert.", false)
                    }
                    "pooka_chat" => match start(&settings, &running, args) {
                        Ok(()) => tool_result("Réponse en cours.", false),
                        Err(e) => tool_result(&e, true),
                    },
                    other => tool_result(&format!("outil ou élément inconnu : {other}"), true),
                }
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Pooka se ferme : les réponses en cours s'arrêtent avec nous (le GPU est rendu par `Drop`
    // ou, au pire, à l'expiration de son bail).
    for cancel in running.lock().unwrap().values() {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn reglages() {
        pooka_i18n::init(LOCALES, Some("fr"));
        let s = Settings::from(&json!({}));
        assert_eq!(s.label, "Chat");
        assert!(s.api_key.is_none() && s.gpu_service.is_empty());
        assert_eq!(s.missing(), Some(t!("missing-url")));
        let s = Settings::from(&json!({ "label": "Ollama", "url": "http://h:11434/v1", "model": "llama3.1:8b", "api_key": " ", "gpu_service": "ollama" }));
        assert_eq!(s.label, "Ollama");
        assert!(s.api_key.is_none(), "une clé vide n'est pas une clé");
        assert_eq!(s.missing(), None);
    }

    #[test]
    fn reponse_sans_reglages() {
        pooka_i18n::init(LOCALES, Some("fr"));
        let cancel = AtomicBool::new(false);
        let err = answer(&Settings::from(&json!({})), "r1", &[], &cancel).unwrap_err();
        assert_eq!(err, t!("missing-url"));
    }

    #[test]
    fn file_gpu_sans_adresse() {
        // Jamais la vraie file dans les tests : sans adresse, on renonce avant tout appel.
        pooka_i18n::init(LOCALES, Some("fr"));
        std::env::remove_var("GPU_FIFO_REDIS_URL");
        std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("pooka-plugin-chat-sans-config"));
        let settings = Settings::from(&json!({ "url": "http://127.0.0.1:9/v1", "model": "m", "gpu_service": "ollama" }));
        let err = answer(&settings, "r1", &[], &AtomicBool::new(false)).unwrap_err();
        assert_eq!(err, t!("no-gpu-url"));
    }
}

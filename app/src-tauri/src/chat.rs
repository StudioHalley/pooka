//! Chat : les discussions de l'onglet Chat de la fenêtre du terminal (app/src/chat.ts), et les
//! plugins connecteurs qui répondent (un serveur compatible OpenAI, un agent…).
//!
//! Le cœur garde les discussions, un fichier JSON par discussion dans `chats/` (à côté de
//! config.yaml), et les fichiers joints dans `chats/<id>/`. Un connecteur ne garde rien : à chaque
//! message, il reçoit toute la discussion et renvoie la réponse par morceaux.
//!
//! - Le plugin se déclare connecteur : notification `notifications/pooka/chat_connector`
//!   `{ label }` (le nom de son onglet). Il le reste jusqu'à son arrêt. Chaque connecteur a son
//!   onglet, avec ses discussions.
//! - Un message à répondre : appel de son outil `pooka_chat`, `{ request, messages: [{ role, text,
//!   files: [{ name, type, path }] }] }` (`role` : `user` ou `assistant` ; `path` : le fichier joint,
//!   sur ce poste). Il répond tout de suite à l'appel, puis envoie la réponse par la notification
//!   `notifications/pooka/chat` `{ request, delta }`, morceau par morceau, et la termine par
//!   `{ request, done: true }` ou `{ request, error }` (un texte pour l'utilisateur).
//! - Réponse interrompue (bouton ■) : notification `notifications/pooka/chat_stop` `{ request }` ;
//!   ce qui arrive ensuite pour cette requête est ignoré.
//! - `notifications/pooka/chat` `{ show: true }` ouvre la fenêtre sur l'onglet Chat (l'élément de
//!   menu du connecteur), avec ce connecteur pour une nouvelle discussion.
//!
//! Vers la page : événements `chat_delta` `{ conversation, delta }`, `chat_done` `{ conversation,
//! error? }`, `chat_connectors` (la liste a changé) et `chat_show` `{ connector }`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::plugins::Host;

/// Taille au plus d'un fichier joint, en octets.
const FILE_MAX: usize = 25 * 1024 * 1024;
/// Longueur au plus du titre tiré du premier message, en caractères.
const TITLE_MAX: usize = 60;

#[derive(Serialize, Deserialize, Clone)]
pub struct Attachment {
    name: String,
    size: u64,
    #[serde(rename = "type")]
    kind: String,
    /// Nom du fichier dans le dossier de la discussion.
    file: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Message {
    id: String,
    /// `user`, `assistant` ou `error` (une réponse qui a échoué : montrée, jamais renvoyée).
    role: String,
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<Attachment>,
    time: u64,
}

#[derive(Serialize, Deserialize)]
struct Conversation {
    id: String,
    #[serde(default)]
    title: String,
    /// Le plugin qui répond.
    connector: String,
    created: u64,
    updated: u64,
    #[serde(default)]
    messages: Vec<Message>,
}

/// Une discussion dans la liste, sans ses messages.
#[derive(Serialize)]
pub struct Summary {
    id: String,
    title: String,
    connector: String,
    updated: u64,
}

impl Conversation {
    fn summary(&self) -> Summary {
        Summary { id: self.id.clone(), title: self.title.clone(), connector: self.connector.clone(), updated: self.updated }
    }
}

/// Réponse en cours.
struct Active {
    request: String,
    plugin: String,
    /// Le message de la réponse, et ce qui en est arrivé.
    answer: String,
    text: String,
}

#[derive(Default)]
pub struct Chats {
    /// Connecteurs qui tournent : plugin → nom montré.
    connectors: Mutex<BTreeMap<String, String>>,
    /// Réponses en cours, par discussion.
    active: Mutex<HashMap<String, Active>>,
    /// Connecteur demandé par `show`, pas encore pris par la page.
    show: Mutex<Option<String>>,
    next: AtomicU64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn dir() -> PathBuf {
    super::config_path().with_file_name("chats")
}

/// Un id de discussion ne sort jamais du dossier des discussions.
fn valid(id: &str) -> Result<&str, String> {
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(id)
    } else {
        Err(format!("discussion invalide : {id}"))
    }
}

fn path(id: &str) -> Result<PathBuf, String> {
    Ok(dir().join(format!("{}.json", valid(id)?)))
}

fn load(id: &str) -> Result<Conversation, String> {
    let text = std::fs::read_to_string(path(id)?).map_err(|e| e.to_string())?;
    let mut conversation: Conversation = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    // Une réponse coupée par un arrêt de Pooka, restée vide.
    conversation.messages.retain(|m| m.role != "assistant" || !m.text.is_empty());
    Ok(conversation)
}

fn save(conversation: &Conversation) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(conversation).map_err(|e| e.to_string())?;
    // Écrit à côté, puis renommé : une discussion n'est jamais à moitié écrite.
    let target = path(&conversation.id)?;
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &target)).map_err(|e| e.to_string())
}

/// Le nom d'un fichier joint, sans ce qui sortirait du dossier.
fn file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim_matches(['.', ' ']).to_string();
    if clean.is_empty() { "fichier".into() } else { clean }
}

/// Titre tiré du premier message : sa première ligne, raccourcie ; sinon le premier fichier.
fn title_of(text: &str, files: &[Attachment]) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let base = if line.is_empty() { files.first().map(|f| f.name.as_str()).unwrap_or_default() } else { line };
    if base.chars().count() > TITLE_MAX {
        format!("{}…", base.chars().take(TITLE_MAX - 1).collect::<String>().trim_end())
    } else {
        base.to_string()
    }
}

// --- Notifications des plugins ---------------------------------------------------------------

/// `notifications/pooka/chat_connector` : le plugin est un connecteur.
pub fn connector<R: Runtime>(app: &AppHandle<R>, plugin: &str, params: &Value) {
    let label = params["label"].as_str().filter(|l| !l.trim().is_empty()).unwrap_or(plugin).to_string();
    app.state::<Chats>().connectors.lock().unwrap().insert(plugin.to_string(), label);
    let _ = app.emit("chat_connectors", ());
}

/// `notifications/pooka/chat` : un morceau de réponse, sa fin, ou l'onglet à ouvrir.
pub fn notified<R: Runtime>(app: &AppHandle<R>, plugin: &str, params: &Value) {
    if params["show"].as_bool() == Some(true) {
        show(app, plugin);
    }
    let Some(request) = params["request"].as_str() else { return };
    let chats = app.state::<Chats>();
    let conversation = {
        let mut active = chats.active.lock().unwrap();
        let Some((conversation, answer)) = active.iter_mut().find(|(_, a)| a.request == request && a.plugin == plugin) else { return };
        if let Some(delta) = params["delta"].as_str().filter(|d| !d.is_empty()) {
            answer.text.push_str(delta);
            let _ = app.emit("chat_delta", json!({ "conversation": conversation, "delta": delta }));
        }
        conversation.clone()
    };
    if params["done"].as_bool() == Some(true) {
        finish(app, &conversation, None);
    } else if let Some(error) = params["error"].as_str() {
        finish(app, &conversation, Some(error.to_string()));
    }
}

/// Le plugin s'est arrêté : il n'est plus connecteur, et ses réponses en cours échouent.
pub fn gone<R: Runtime>(app: &AppHandle<R>, plugin: &str) {
    let chats = app.state::<Chats>();
    let was = chats.connectors.lock().unwrap().remove(plugin).is_some();
    let cut: Vec<String> = chats.active.lock().unwrap().iter().filter(|(_, a)| a.plugin == plugin).map(|(c, _)| c.clone()).collect();
    for conversation in cut {
        finish(app, &conversation, Some(t!("chat-connector-stopped")));
    }
    if was {
        let _ = app.emit("chat_connectors", ());
    }
}

/// Ouvre la fenêtre sur l'onglet Chat.
fn show<R: Runtime>(app: &AppHandle<R>, plugin: &str) {
    *app.state::<Chats>().show.lock().unwrap() = Some(plugin.to_string());
    super::terminal::show(app);
    let _ = app.emit("chat_show", json!({ "connector": plugin }));
}

/// Fin d'une réponse : ce qui en est arrivé est gardé, avec l'erreur s'il y en a une.
fn finish<R: Runtime>(app: &AppHandle<R>, conversation: &str, error: Option<String>) {
    let Some(active) = app.state::<Chats>().active.lock().unwrap().remove(conversation) else { return };
    match load(conversation) {
        Ok(mut c) => {
            let time = now();
            if !active.text.is_empty() {
                c.messages.push(Message { id: active.answer, role: "assistant".into(), text: active.text, attachments: vec![], time });
            }
            if let Some(error) = &error {
                c.messages.push(Message { id: format!("{}-error", time), role: "error".into(), text: error.clone(), attachments: vec![], time });
            }
            c.updated = time;
            if let Err(e) = save(&c) {
                eprintln!("chat : discussion {conversation} non enregistrée : {e}");
            }
        }
        Err(e) => eprintln!("chat : discussion {conversation} illisible : {e}"),
    }
    let _ = app.emit("chat_done", json!({ "conversation": conversation, "error": error }));
}

// --- Commandes de la page --------------------------------------------------------------------

#[derive(Serialize)]
pub struct ConnectorInfo {
    id: String,
    label: String,
}

/// Les connecteurs qui tournent, dans l'ordre de leurs entrées de config.yaml : celui de leurs
/// onglets.
#[tauri::command]
pub fn chat_connectors(chats: State<Chats>) -> Vec<ConnectorInfo> {
    let order: Vec<String> = super::load_config().ok().and_then(|c| c.plugins).unwrap_or_default().into_iter().map(|e| e.name).collect();
    let mut list: Vec<ConnectorInfo> = chats.connectors.lock().unwrap().iter().map(|(id, label)| ConnectorInfo { id: id.clone(), label: label.clone() }).collect();
    list.sort_by_key(|c| order.iter().position(|name| *name == c.id).unwrap_or(usize::MAX));
    list
}

/// Le connecteur demandé par le dernier `show`, une seule fois.
#[tauri::command]
pub fn chat_take_show(chats: State<Chats>) -> Option<String> {
    chats.show.lock().unwrap().take()
}

/// Les discussions, la plus récente d'abord.
#[tauri::command]
pub fn chat_list() -> Vec<Summary> {
    let Ok(entries) = std::fs::read_dir(dir()) else { return vec![] };
    let mut list: Vec<Summary> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string))
        .filter_map(|id| load(&id).ok())
        .map(|c| c.summary())
        .collect();
    list.sort_by(|a, b| b.updated.cmp(&a.updated));
    list
}

#[tauri::command]
pub fn chat_messages(id: String) -> Result<Vec<Message>, String> {
    Ok(load(&id)?.messages)
}

#[tauri::command]
pub fn chat_create(chats: State<Chats>, connector: String) -> Result<Summary, String> {
    let time = now();
    let id = format!("{time:x}-{:x}", chats.next.fetch_add(1, Ordering::Relaxed));
    let conversation = Conversation { id, title: String::new(), connector, created: time, updated: time, messages: vec![] };
    save(&conversation)?;
    Ok(conversation.summary())
}

/// Supprime la discussion et ses fichiers joints (la page a fait confirmer).
#[tauri::command]
pub fn chat_remove<R: Runtime>(app: AppHandle<R>, host: State<Arc<Host>>, id: String) -> Result<(), String> {
    chat_stop(app, host, id.clone());
    let file = path(&id)?;
    let _ = std::fs::remove_dir_all(dir().join(valid(&id)?));
    std::fs::remove_file(file).map_err(|e| e.to_string())
}

/// Un fichier joint, envoyé par la page.
#[derive(Deserialize)]
pub struct Upload {
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
    /// Contenu, en base64.
    data: String,
}

/// Ajoute le message de l'utilisateur et demande la réponse au connecteur de la discussion.
#[tauri::command]
pub fn chat_send(chats: State<Chats>, host: State<Arc<Host>>, id: String, text: String, files: Vec<Upload>) -> Result<(), String> {
    let mut conversation = load(&id)?;
    let plugin = conversation.connector.clone();
    if !chats.connectors.lock().unwrap().contains_key(&plugin) {
        return Err(t!("chat-connector-missing", connector = plugin));
    }
    if chats.active.lock().unwrap().contains_key(&id) {
        return Err(t!("chat-busy"));
    }
    let time = now();
    let n = chats.next.fetch_add(1, Ordering::Relaxed);
    let message = format!("{time:x}-{n:x}");
    // Les fichiers joints, à côté de la discussion.
    let folder = dir().join(valid(&id)?);
    let mut attachments = Vec::new();
    for (i, upload) in files.into_iter().enumerate() {
        let bytes = base64::engine::general_purpose::STANDARD.decode(upload.data.as_bytes()).map_err(|e| e.to_string())?;
        if bytes.len() > FILE_MAX {
            return Err(t!("chat-file-too-big", name = upload.name, max = (FILE_MAX / 1024 / 1024) as i64));
        }
        let file = format!("{message}-{i}-{}", file_name(&upload.name));
        std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join(&file), &bytes)).map_err(|e| e.to_string())?;
        attachments.push(Attachment { name: upload.name, size: bytes.len() as u64, kind: upload.kind, file });
    }
    if conversation.title.is_empty() {
        conversation.title = title_of(&text, &attachments);
    }
    conversation.messages.push(Message { id: message.clone(), role: "user".into(), text, attachments, time });
    conversation.updated = time;
    save(&conversation)?;

    let messages: Vec<Value> = conversation
        .messages
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .map(|m| {
            let files: Vec<Value> = m.attachments.iter().map(|a| json!({ "name": a.name, "type": a.kind, "path": folder.join(&a.file) })).collect();
            json!({ "role": m.role, "text": m.text, "files": files })
        })
        .collect();
    let request = format!("{id}:{n:x}");
    chats.active.lock().unwrap().insert(id, Active { request: request.clone(), plugin: plugin.clone(), answer: format!("{message}-answer"), text: String::new() });
    host.call(&plugin, "pooka_chat", json!({ "request": request, "messages": messages }));
    Ok(())
}

/// Interrompt la réponse en cours : ce qui en est arrivé reste.
#[tauri::command]
pub fn chat_stop<R: Runtime>(app: AppHandle<R>, host: State<Arc<Host>>, id: String) {
    let target = app.state::<Chats>().active.lock().unwrap().get(&id).map(|a| (a.plugin.clone(), a.request.clone()));
    if let Some((plugin, request)) = target {
        host.notify(&plugin, "notifications/pooka/chat_stop", json!({ "request": request }));
        finish(&app, &id, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_fichiers_joints() {
        assert_eq!(file_name("rapport.pdf"), "rapport.pdf");
        assert_eq!(file_name("../../secret.txt"), "secret.txt");
        assert_eq!(file_name("C:\\a\\b:c?.md"), "b_c_.md");
        assert_eq!(file_name(".."), "fichier");
    }

    #[test]
    fn ids_de_discussion() {
        assert!(valid("18f3a2b-1").is_ok());
        assert!(valid("../x").is_err());
        assert!(valid("").is_err());
    }

    #[test]
    fn titres() {
        let file = |name: &str| Attachment { name: name.into(), size: 1, kind: String::new(), file: String::new() };
        assert_eq!(title_of("\n  Bonjour\nla suite", &[]), "Bonjour");
        assert_eq!(title_of("", &[file("notes.md")]), "notes.md");
        let long = "a".repeat(100);
        assert_eq!(title_of(&long, &[]).chars().count(), TITLE_MAX);
    }
}

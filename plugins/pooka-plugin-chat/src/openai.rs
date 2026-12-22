//! L'API de chat d'OpenAI, que reprennent Ollama, vLLM, LM Studio, llama.cpp, Hermes Agent… :
//! `POST <url>/chat/completions` avec toute la discussion, réponse en flux SSE (`data: {…}` par
//! morceau, puis `data: [DONE]`).
//!
//! Fichiers joints : une image part dans le message (`image_url` en `data:`), pour les modèles qui
//! voient ; un fichier texte y est recopié ; un autre format est seulement nommé, pour que le
//! modèle sache qu'il existe sans pouvoir le lire.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use pooka_i18n::t;
use serde_json::{json, Value};

/// Connexion au serveur.
const CONNECT: Duration = Duration::from_secs(10);
/// Une réponse entière, au plus (un gros modèle peut écrire longtemps).
const ANSWER: Duration = Duration::from_secs(15 * 60);
/// Taille au plus d'un fichier texte recopié dans le message.
const TEXT_MAX: u64 = 512 * 1024;
/// Taille au plus d'une image envoyée.
const IMAGE_MAX: u64 = 20 * 1024 * 1024;

pub struct Server<'a> {
    /// Adresse de base, `/v1` compris (`http://hôte:11434/v1`).
    pub url: &'a str,
    pub model: &'a str,
    pub api_key: Option<&'a str>,
    pub system: &'a str,
}

/// Un message de la discussion, tel que Pooka l'envoie (`pooka_chat`).
pub struct Turn {
    pub role: String,
    pub text: String,
    pub files: Vec<File>,
}

pub struct File {
    pub name: String,
    pub kind: String,
    pub path: String,
}

impl Turn {
    pub fn from(v: &Value) -> Self {
        let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
        Turn {
            role: text(v, "role"),
            text: text(v, "text"),
            files: v["files"].as_array().into_iter().flatten().map(|f| File { name: text(f, "name"), kind: text(f, "type"), path: text(f, "path") }).collect(),
        }
    }
}

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
const TEXT_EXT: [&str; 40] = [
    "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "xml", "html", "htm", "css", "js", "mjs",
    "ts", "tsx", "jsx", "py", "rs", "go", "java", "kt", "c", "h", "cpp", "hpp", "cs", "sh", "bash", "ps1", "sql", "rb", "php", "ftl",
];

fn extension(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

fn image_mime(file: &File) -> Option<String> {
    if file.kind.starts_with("image/") && file.kind != "image/svg+xml" {
        return Some(file.kind.clone());
    }
    let ext = extension(&file.name);
    IMAGE_EXT.contains(&ext.as_str()).then(|| format!("image/{}", if ext == "jpg" { "jpeg" } else { &ext }))
}

fn is_text(file: &File) -> bool {
    file.kind.starts_with("text/")
        || ["application/json", "application/xml", "application/x-yaml", "application/javascript", "image/svg+xml"].contains(&file.kind.as_str())
        || TEXT_EXT.contains(&extension(&file.name).as_str())
}

/// Le contenu d'un message : du texte seul, ou des parties (texte et images).
fn content(turn: &Turn) -> Value {
    let mut text = turn.text.clone();
    let mut images = Vec::new();
    for file in &turn.files {
        let size = std::fs::metadata(&file.path).map(|m| m.len()).unwrap_or(0);
        if let Some(mime) = image_mime(file).filter(|_| size <= IMAGE_MAX) {
            match std::fs::read(&file.path) {
                Ok(bytes) => images.push(json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)) } })),
                Err(_) => text.push_str(&format!("\n\n{}", t!("file-unreadable", name = file.name.as_str()))),
            }
        } else if is_text(file) && size <= TEXT_MAX {
            match std::fs::read(&file.path).map(|b| String::from_utf8_lossy(&b).into_owned()) {
                Ok(body) => text.push_str(&format!("\n\n{}\n```\n{}\n```", t!("file-attached", name = file.name.as_str()), body.trim_end())),
                Err(_) => text.push_str(&format!("\n\n{}", t!("file-unreadable", name = file.name.as_str()))),
            }
        } else {
            text.push_str(&format!("\n\n{}", t!("file-unsupported", name = file.name.as_str())));
        }
    }
    if images.is_empty() {
        return Value::String(text);
    }
    let mut parts = vec![json!({ "type": "text", "text": text })];
    parts.extend(images);
    Value::Array(parts)
}

/// Le corps de la requête.
pub fn body(server: &Server, turns: &[Turn]) -> Value {
    let mut messages = Vec::new();
    if !server.system.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": server.system }));
    }
    for turn in turns.iter().filter(|t| t.role == "user" || t.role == "assistant") {
        let content = if turn.role == "user" { content(turn) } else { Value::String(turn.text.clone()) };
        messages.push(json!({ "role": turn.role, "content": content }));
    }
    json!({ "model": server.model, "stream": true, "messages": messages })
}

/// Le texte d'un morceau du flux, ou l'erreur qu'il porte.
fn chunk(data: &str) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(data).map_err(|_| t!("bad-answer"))?;
    if let Some(error) = v.get("error") {
        return Err(error["message"].as_str().map(str::to_string).unwrap_or_else(|| error.to_string()));
    }
    Ok(v["choices"][0]["delta"]["content"].as_str().filter(|s| !s.is_empty()).map(str::to_string))
}

/// Le message d'erreur d'une réponse refusée : `error.message` de l'API, sinon le début du corps.
fn refusal(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().or_else(|| v["error"].as_str()).or_else(|| v["detail"].as_str()).map(str::to_string))
        .unwrap_or_else(|| body.trim().chars().take(300).collect());
    if detail.is_empty() { t!("http-status", status = status as i64) } else { t!("http-error", status = status as i64, detail = detail) }
}

/// Envoie la discussion et passe chaque morceau de la réponse à `delta`. `cancel` levé : on
/// s'arrête au morceau suivant, sans erreur.
pub fn stream(server: &Server, turns: &[Turn], cancel: &AtomicBool, mut delta: impl FnMut(&str)) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(CONNECT)).timeout_global(Some(ANSWER)).http_status_as_error(false).build().into();
    let url = format!("{}/chat/completions", server.url.trim_end_matches('/'));
    let mut request = agent.post(&url).header("Accept", "text/event-stream").header("Content-Type", "application/json");
    if let Some(key) = server.api_key.filter(|k| !k.is_empty()) {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let mut response = request.send(body(server, turns).to_string()).map_err(|e| t!("unreachable", url = url.as_str(), error = e.to_string()))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        return Err(refusal(status, &text));
    }
    let streamed = response.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("event-stream"));
    let mut reader = BufReader::new(response.into_body().into_reader());
    if !streamed {
        // Un serveur qui ignore `stream` : la réponse entière, d'un bloc.
        let mut text = String::new();
        reader.read_to_string(&mut text).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&text).map_err(|_| t!("bad-answer"))?;
        if let Some(answer) = v["choices"][0]["message"]["content"].as_str() {
            delta(answer);
        }
        return Ok(());
    }
    let mut line = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        line.clear();
        if reader.read_line(&mut line).map_err(|e| t!("cut", error = e.to_string()))? == 0 {
            return Ok(());
        }
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" {
            return Ok(());
        }
        if let Some(text) = chunk(data)? {
            if !cancel.load(Ordering::Relaxed) {
                delta(&text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() {
        pooka_i18n::init(super::super::LOCALES, Some("fr"));
    }

    fn server() -> Server<'static> {
        Server { url: "http://localhost/v1", model: "m", api_key: None, system: "" }
    }

    #[test]
    fn morceaux_du_flux() {
        init();
        assert_eq!(chunk(r#"{"choices":[{"delta":{"content":"Bon"}}]}"#).unwrap().as_deref(), Some("Bon"));
        assert_eq!(chunk(r#"{"choices":[{"delta":{"role":"assistant"}}]}"#).unwrap(), None);
        assert_eq!(chunk(r#"{"error":{"message":"modèle inconnu"}}"#).unwrap_err(), "modèle inconnu");
        assert!(chunk("pas du json").is_err());
    }

    #[test]
    fn refus_du_serveur() {
        init();
        assert!(refusal(404, r#"{"error":{"message":"model \"x\" not found"}}"#).contains("model \"x\" not found"));
        assert!(refusal(502, "<html>Bad gateway</html>").contains("502"));
    }

    #[test]
    fn corps_de_la_requete() {
        init();
        let dir = std::env::temp_dir().join(format!("pooka-plugin-chat-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("notes.md");
        std::fs::write(&note, "# Titre\nTexte").unwrap();
        let image = dir.join("photo.png");
        std::fs::write(&image, [137u8, 80, 78, 71]).unwrap();
        let file = |name: &str, kind: &str, path: &Path| File { name: name.into(), kind: kind.into(), path: path.to_string_lossy().into_owned() };
        let turns = vec![
            Turn { role: "user".into(), text: "Résume".into(), files: vec![file("notes.md", "", &note), file("rapport.pdf", "application/pdf", &dir.join("absent.pdf"))] },
            Turn { role: "assistant".into(), text: "Voilà".into(), files: vec![] },
            Turn { role: "error".into(), text: "jamais renvoyée".into(), files: vec![] },
            Turn { role: "user".into(), text: "Et ça ?".into(), files: vec![file("photo.png", "image/png", &image)] },
        ];
        let mut s = server();
        s.system = "Réponds en français.";
        let body = body(&s, &turns);
        let _ = std::fs::remove_dir_all(&dir);
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(body["stream"], true);
        assert_eq!(messages.len(), 4, "système, deux de l'utilisateur, une réponse ; pas l'erreur");
        assert_eq!(messages[0]["role"], "system");
        let first = messages[1]["content"].as_str().unwrap();
        assert!(first.starts_with("Résume") && first.contains("```\n# Titre\nTexte\n```") && first.contains("rapport.pdf"));
        assert_eq!(messages[2]["content"], "Voilà");
        let parts = messages[3]["content"].as_array().unwrap();
        assert_eq!(parts[0]["text"], "Et ça ?");
        assert!(parts[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,iVBORw"));
    }
}

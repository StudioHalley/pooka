//! Plugin Pooka : que faire des fichiers et dossiers déposés sur l'avatar.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il déclare
//! ses actions (`notifications/pooka/files`, voir `files.rs` dans le cœur) ; Pooka propose, dans
//! le menu de l'avatar, celles qui s'appliquent à ce qu'on dépose, et le choix arrive par l'outil
//! `pooka_files`, `{ action, paths }` :
//! - `zip` : fichiers et dossiers en une archive, à côté du premier (voir `zipper`) ;
//! - `html` : Markdown en page HTML, à côté (voir `markdown`) ;
//! - `pdf` : images en un PDF, une page chacune, à côté de la première (voir `pdf`) ;
//! - `git` : l'historique git d'un fichier ou d'un dossier, dans le terminal de Pooka (voir `git`).
//! Rien n'est jamais écrasé : `nom-2.zip`… Une carte montre le résultat, avec Ouvrir et Dossier ;
//! un gros zip y montre sa progression. Le travail se fait à côté : le plugin répond toujours.

mod git;
mod markdown;
mod pdf;
mod zipper;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pooka_i18n::t;
use serde_json::{json, Value};

/// Carte du dernier résultat, remplacée à chaque action.
const CARD: &str = "last";
/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Une archive plus petite n'a pas besoin de barre de progression.
const PROGRESS_FROM: u64 = 20 * 1024 * 1024;
/// Intervalle entre deux nouvelles de la progression.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn say(text: &str, emotion: Option<&str>) {
    notify("notifications/pooka/command", json!({ "kind": "say", "text": text, "emotion": emotion }));
}

/// `dossier/nom.ext`, ou `nom-2.ext`… si le nom est pris.
pub fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    path
}

/// Nom d'un élément sans son extension (un dossier : son nom entier).
pub fn stem(path: &Path) -> String {
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() };
    name.map_or_else(|| "pooka".into(), |n| n.to_string_lossy().into_owned())
}

/// Dossier où va le résultat : celui de l'élément (un disque entier : lui-même).
pub fn beside(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).to_path_buf()
}

pub fn failed(what: &Path, error: impl ToString) -> String {
    t!("error-in", what = what.display().to_string(), error = error.to_string())
}

/// Ouvre un fichier avec l'appli par défaut, ou montre-le dans son dossier (`reveal`).
fn open(path: &Path, reveal: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer");
        if reveal {
            cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        } else {
            cmd.arg(path);
        }
        cmd.spawn().map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if reveal {
            cmd.arg("-R");
        }
        cmd.arg(path).spawn().map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if reveal { path.parent().unwrap_or(path) } else { path };
        std::process::Command::new("xdg-open").arg(target).spawn().map(|_| ())
    }
}

struct Plugin {
    /// Fichiers du dernier résultat.
    last: Vec<PathBuf>,
}

/// Carte du résultat : `title` (id de texte), le premier fichier, et combien d'autres.
fn show(plugin: &Mutex<Plugin>, title: &str, files: Vec<PathBuf>) {
    let Some(first) = files.first() else { return };
    let name = first.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let subtitle = if files.len() > 1 { t!("card-more", name = name, count = files.len() - 1) } else { name };
    let card = json!({
        "id": CARD,
        "title": t!(title),
        "subtitle": subtitle,
        "body": beside(first).display().to_string(),
        "actions": [
            { "id": "open", "label": t!("action-open"), "icon": "open" },
            { "id": "folder", "label": t!("action-folder"), "icon": "folder" },
        ],
    });
    notify("notifications/pooka/card", json!({ "card": card, "event": true }));
    plugin.lock().unwrap().last = files;
}

/// Carte de progression d'une archive.
fn progress(name: &str, value: f64) {
    let card = json!({ "id": CARD, "title": t!("card-zip-running"), "subtitle": name, "progress": { "value": value } });
    notify("notifications/pooka/card", json!({ "card": card, "event": true }));
}

/// Fait l'action `action` sur `paths`, à côté (le plugin continue de répondre) ; le résultat va
/// sur la carte, une erreur est dite par l'avatar.
fn start(plugin: &Arc<Mutex<Plugin>>, action: &str, paths: Vec<PathBuf>) -> Result<String, String> {
    if paths.is_empty() {
        return Err("aucun chemin".into());
    }
    if action == "git" {
        let command = git::history(&paths[0])?;
        notify("notifications/pooka/run", json!({ "kind": "terminal", "command": command }));
        return Ok(format!("Historique git dans le terminal : {command}"));
    }
    if !matches!(action, "zip" | "html" | "pdf") {
        return Err(format!("action inconnue : {action}"));
    }
    let (plugin, task) = (plugin.clone(), action.to_string());
    std::thread::spawn(move || {
        let done = match task.as_str() {
            "zip" => {
                let name = format!("{}.zip", stem(&paths[0]));
                let mut last = Instant::now();
                let mut shown = false;
                zipper::zip(&paths, |written, total| {
                    if total >= PROGRESS_FROM && (last.elapsed() >= PROGRESS_EVERY || !shown) {
                        progress(&name, written as f64 / total as f64);
                        last = Instant::now();
                        shown = true;
                    }
                })
                .map(|out| ("card-zip", vec![out]))
            }
            "html" => paths.iter().map(|p| markdown::convert(p)).collect::<Result<Vec<_>, _>>().map(|outs| ("card-html", outs)),
            _ => pdf::convert(&paths).map(|out| ("card-pdf", vec![out])),
        };
        match done {
            Ok((title, files)) => show(&plugin, title, files),
            Err(e) => {
                notify("notifications/pooka/card", json!({ "card": { "id": CARD, "remove": true } }));
                say(&t!("action-failed", error = e), Some("sad"));
            }
        }
    });
    Ok(format!("{action} en cours"))
}

/// Clic sur un bouton de la carte.
fn action(plugin: &Mutex<Plugin>, action: &str) -> Result<String, String> {
    let first = plugin.lock().unwrap().last.first().cloned().ok_or("aucun résultat")?;
    match action {
        "open" => open(&first, false).map_err(|e| e.to_string())?,
        "folder" => open(&first, true).map_err(|e| e.to_string())?,
        other => return Err(format!("action inconnue : {other}")),
    }
    Ok(format!("{} ouvert.", first.display()))
}

fn tool_result(done: Result<String, String>) -> Value {
    let (text, error) = match done {
        Ok(t) => (t, false),
        Err(t) => (t, true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": error })
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    notify("notifications/pooka/files", json!({ "items": [
        { "id": "zip", "label": t!("action-zip"), "dirs": true },
        { "id": "html", "label": t!("action-html"), "ext": markdown::EXTENSIONS },
        { "id": "pdf", "label": t!("action-pdf"), "ext": pdf::EXTENSIONS },
        { "id": "git", "label": t!("action-git"), "dirs": true, "single": true, "inside": [".git"] },
    ] }));
    let plugin = Arc::new(Mutex::new(Plugin { last: Vec::new() }));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-files", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [
                {
                    "name": "pooka_files",
                    "description": "Action choisie pour des fichiers déposés sur l'avatar.",
                    "inputSchema": { "type": "object", "properties": { "action": { "type": "string" }, "paths": { "type": "array", "items": { "type": "string" } } } },
                },
                {
                    "name": "pooka_action",
                    "description": "Clic sur un bouton de la carte du résultat.",
                    "inputSchema": { "type": "object", "properties": { "card": { "type": "string" }, "action": { "type": "string" } } },
                },
            ] }),
            "tools/call" => {
                let args = &params["arguments"];
                tool_result(match params["name"].as_str().unwrap_or_default() {
                    "pooka_files" => {
                        let paths = args["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
                        start(&plugin, args["action"].as_str().unwrap_or_default(), paths)
                    }
                    "pooka_action" => action(&plugin, args["action"].as_str().unwrap_or_default()),
                    other => Err(format!("outil inconnu : {other}")),
                })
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
    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &["card-zip", "card-html", "card-pdf"]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn noms_libres() {
        let dir = std::env::temp_dir().join(format!("pooka-files-noms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::free_path(&dir, "a", "zip"), dir.join("a.zip"));
        std::fs::write(dir.join("a.zip"), "").unwrap();
        std::fs::write(dir.join("a-2.zip"), "").unwrap();
        assert_eq!(super::free_path(&dir, "a", "zip"), dir.join("a-3.zip"));
        assert_eq!(super::stem(&dir.join("rapport.final.md")), "rapport.final");
        assert_eq!(super::stem(&dir), dir.file_name().unwrap().to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

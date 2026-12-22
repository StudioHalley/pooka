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
//! - `mp4`, `shrink`, `audio`, `gif`, `cut` : des vidéos, par ffmpeg, si Pooka l'a trouvé (voir
//!   `media`) ; `cut` demande d'abord le début et la fin sur une carte de saisie (`pooka_input`).
//! Rien n'est jamais écrasé : `nom-2.zip`… Une carte montre le résultat, avec Ouvrir et Dossier ;
//! un gros zip y montre sa progression. Le travail se fait à côté : le plugin répond toujours.

mod git;
mod markdown;
mod media;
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
    /// Vidéo dont on attend l'extrait, et sa durée.
    cutting: Option<(PathBuf, f64)>,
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
    match action {
        "mp4" => return convert(plugin, media::Task::Mp4, paths),
        "shrink" => return convert(plugin, media::Task::Shrink, paths),
        "audio" => return convert(plugin, media::Task::Audio, paths),
        "gif" => return convert(plugin, media::Task::Gif, paths),
        "cut" => return ask_cut(plugin, paths.into_iter().next().unwrap_or_default()),
        _ => {}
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

/// Travail de ffmpeg sur chaque vidéo, l'une après l'autre, avec sa carte de progression.
fn convert(plugin: &Arc<Mutex<Plugin>>, task: media::Task, paths: Vec<PathBuf>) -> Result<String, String> {
    let ffmpeg = media::ffmpeg().ok_or("ffmpeg introuvable")?;
    let plugin = plugin.clone();
    let title = match task {
        media::Task::Mp4 => "card-mp4",
        media::Task::Shrink => "card-shrink",
        media::Task::Audio => "card-audio",
        media::Task::Gif => "card-gif",
        media::Task::Cut(..) => "card-cut",
    };
    std::thread::spawn(move || {
        let job = media::Job::start();
        let count = paths.len() as f64;
        let mut done = Vec::new();
        let mut error = None;
        for (i, path) in paths.iter().enumerate() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut show = |part: f64| {
                let card = json!({
                    "id": job.id,
                    "title": t!("card-media-running"),
                    "subtitle": name,
                    "progress": { "value": (i as f64 + part) / count },
                    "actions": [{ "id": "cancel", "label": t!("action-cancel") }],
                });
                notify("notifications/pooka/card", json!({ "card": card, "event": true }));
            };
            show(0.0);
            match media::run(&ffmpeg, task, path, &job, &mut show) {
                Ok(out) => done.push(out),
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        notify("notifications/pooka/card", json!({ "card": { "id": job.id, "remove": true } }));
        // Ce qui est déjà fait reste, et se voit.
        show(&plugin, title, done);
        if let Some(e) = error.filter(|_| !job.is_cancelled()) {
            say(&t!("action-failed", error = e), Some("sad"));
        }
        job.end();
    });
    Ok("ffmpeg en cours".into())
}

/// « Couper un extrait » : demande le début et la fin.
fn ask_cut(plugin: &Arc<Mutex<Plugin>>, path: PathBuf) -> Result<String, String> {
    let ffmpeg = media::ffmpeg().ok_or("ffmpeg introuvable")?;
    let plugin = plugin.clone();
    std::thread::spawn(move || match media::probe(&ffmpeg, &path) {
        Ok(info) if info.video => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            plugin.lock().unwrap().cutting = Some((path, info.seconds));
            cut_card(&name, info.seconds, "");
        }
        Ok(_) => say(&t!("action-failed", error = media::failed(&path, t!("no-video"))), Some("sad")),
        Err(e) => say(&t!("action-failed", error = e), Some("sad")),
    });
    Ok("Extrait à choisir".into())
}

/// Deux curseurs sur la durée de la vidéo ; si elle est inconnue (ou trop courte pour un curseur),
/// un texte.
fn cut_card(name: &str, total: f64, value: &str) {
    let (body, field) = if total >= media::SHORTEST {
        let end = media::last_step(total);
        (name.to_string(), json!({ "type": "range", "format": "time", "min": 0, "max": end, "step": media::STEP, "value": [0, end] }))
    } else {
        (t!("cut-body-unknown"), json!({ "type": "text", "value": value, "placeholder": "0:10 - 0:25" }))
    };
    notify("notifications/pooka/input", json!({ "id": "cut", "title": t!("action-cut"), "body": body, "field": field, "submit": t!("cut-submit"), "focus": true }));
}

/// Réponse à la carte de l'extrait (`None` : fermée) ; illisible, elle revient.
fn cut(plugin: &Arc<Mutex<Plugin>>, value: &Value) -> Result<String, String> {
    let Some((path, total)) = plugin.lock().unwrap().cutting.take() else { return Err("aucun extrait demandé".into()) };
    if value.is_null() {
        return Ok("Extrait abandonné.".into());
    }
    let range = match value.as_array().map(Vec::as_slice) {
        Some([start, end]) => start.as_f64().zip(end.as_f64()).and_then(|(start, end)| media::between(start, end, total)),
        _ => media::range(value.as_str().unwrap_or_default(), total),
    };
    match range {
        Some((start, end)) => convert(plugin, media::Task::Cut(start, end), vec![path]),
        None => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            plugin.lock().unwrap().cutting = Some((path, total));
            cut_card(&name, total, value.as_str().unwrap_or_default());
            Err("extrait illisible".into())
        }
    }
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
    let mut items = vec![
        json!({ "id": "zip", "label": t!("action-zip"), "dirs": true }),
        json!({ "id": "html", "label": t!("action-html"), "ext": markdown::EXTENSIONS }),
        json!({ "id": "pdf", "label": t!("action-pdf"), "ext": pdf::EXTENSIONS }),
        json!({ "id": "git", "label": t!("action-git"), "dirs": true, "single": true, "inside": [".git"] }),
    ];
    if media::ffmpeg().is_some() {
        items.extend([
            json!({ "id": "cut", "label": t!("action-cut"), "ext": media::VIDEOS, "single": true }),
            json!({ "id": "shrink", "label": t!("action-shrink"), "ext": media::VIDEOS }),
            json!({ "id": "mp4", "label": t!("action-mp4"), "ext": media::TO_MP4 }),
            json!({ "id": "gif", "label": t!("action-gif"), "ext": media::VIDEOS }),
            json!({ "id": "audio", "label": t!("action-audio"), "ext": media::VIDEOS }),
        ]);
    }
    notify("notifications/pooka/files", json!({ "items": items }));
    // Relancé si le chemin de ffmpeg change : ses actions en dépendent.
    notify("notifications/pooka/uses", json!({ "tools": ["ffmpeg"] }));
    let plugin = Arc::new(Mutex::new(Plugin { last: Vec::new(), cutting: None }));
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
                    "name": "pooka_input",
                    "description": "Début et fin de l'extrait à couper (id cut).",
                    "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "value": {} } },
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
                    "pooka_input" => cut(&plugin, &args["value"]),
                    "pooka_action" if args["action"] == "cancel" => {
                        media::cancel(args["card"].as_str().unwrap_or_default());
                        Ok("Annulé.".into())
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
    // Entrée fermée : Pooka s'est arrêté.
    media::stop_all();
}

#[cfg(test)]
mod tests {
    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &["card-zip", "card-html", "card-pdf", "card-mp4", "card-shrink", "card-audio", "card-gif", "card-cut"]);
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

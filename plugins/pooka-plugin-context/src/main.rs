//! Plugin Pooka : sources de contexte « fenêtre active » (crate `active-win-pos-rs` : Windows,
//! macOS, Linux X11) et « activité » (présence au PC, voir `activity`).
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il publie des
//! événements génériques par la notification `notifications/pooka/event` `{ type, data }` ; le
//! cœur les date, y met la source et les fait circuler (fenêtre Journal, plus tard d'autres
//! destinations). Seulement les changements, pas de mesure en continu :
//! - `window.focus` : une autre fenêtre passe au premier plan. Données : `app`, `pid`, `path`
//!   (exécutable), `window` (id de la fenêtre), `x`, `y`, `width`, `height`, et `title` si permis ;
//!   `private` (vrai) pour une fenêtre de navigation privée, qui n'a jamais de titre ni d'OCR.
//! - `window.title` : le titre de la fenêtre active change (onglet du navigateur…), si permis.
//! - `window.none` : plus de fenêtre active lisible (écran verrouillé, bureau…), ou une appli
//!   exclue (`exclude`) : rien d'elle ne sort, ni son nom.
//! - `window.ocr` : texte de la fenêtre qui vient de passer au premier plan, si `ocr` est réglé.
//!   La fenêtre seule est capturée (crate `xcap`) et envoyée au service OCR (`images` en
//!   multipart). Données : `app`, `window`, `width`, `height`, `ms` (durée), `text` (blocs dans
//!   l'ordre de lecture), `result` (réponse brute), ou `error`. L'OCR est lent : il tourne à part,
//!   et seule la dernière fenêtre demandée est traitée. Les fenêtres de Pooka sont ignorées.
//! - `activity.present`, `activity.away`, `activity.ping` : présence au PC, si `activity` est
//!   réglé (voir `activity`).
//! - `meeting.start`, `meeting.change`, `meeting.end` : micro ou caméra pris (visio, appel), si
//!   `meeting` est réglé (voir `meeting`).
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   titles    publier les titres des fenêtres (facultatif ; `false` par défaut : un titre peut
//!             contenir un nom de fichier, un courriel, une page visitée…)
//!   interval  période de lecture de la fenêtre active, en millisecondes (facultatif ; 500)
//!   ocr       adresse du service OCR, par exemple http://localhost:8501/ocr (facultatif ; sans
//!             elle, pas de capture : une capture montre tout ce qu'il y a dans la fenêtre)
//!   ocr_enabled  OCR en marche (facultatif ; `true` par défaut quand `ocr` est réglé). La case
//!             « Réglages › Contexte › OCR des fenêtres » du menu de l'avatar le change : l'adresse
//!             reste pour plus tard.
//!   activity  publier la présence au PC (facultatif ; `false` par défaut : chaque source
//!             s'active explicitement)
//!   idle      secondes sans clavier ni souris avant de passer absent (facultatif ; 300)
//!   ping      secondes entre deux signes de vie `activity.ping` (facultatif ; 60)
//!   meeting   publier les réunions : micro ou caméra pris (facultatif ; `false` par défaut)
//!   exclude   applis dont rien ne sort, par leur nom ou celui de leur exécutable (facultatif) :
//!             un gestionnaire de mots de passe, une banque…

mod activity;
mod meeting;

use std::io::{BufRead, Cursor, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use active_win_pos_rs::{get_active_window, ActiveWindow};
use pooka_i18n::t;
use serde_json::{json, Value};
use xcap::image::{DynamicImage, ImageFormat};

const DEFAULT_INTERVAL: u64 = 500;
/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Laisse la fenêtre finir de se dessiner avant de la capturer.
const SETTLE: Duration = Duration::from_millis(300);
/// Un écran entier prend plus d'une minute au service OCR.
const OCR_TIMEOUT: Duration = Duration::from_secs(300);
const BOUNDARY: &str = "pooka-context-8f3b2c";

/// OCR en marche (réglage `ocr_enabled`).
static OCR_ON: AtomicBool = AtomicBool::new(false);

/// Fenêtre à capturer pour l'OCR.
struct Shot {
    app: String,
    pid: u64,
    window: String,
}

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn publish(kind: &str, data: Value) {
    notify("notifications/pooka/event", json!({ "type": kind, "data": data }));
}

/// Réglages proposés au menu « Réglages » de pooka.
fn send_settings() {
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "titles", "label": t!("setting-titles"), "type": "bool", "default": false },
        { "key": "interval", "label": t!("setting-interval"), "type": "number", "default": DEFAULT_INTERVAL, "min": 100, "step": 1,
          "help": t!("setting-interval-help") },
        { "key": "ocr", "label": t!("setting-ocr"), "type": "text", "placeholder": "http://localhost:8501/ocr", "help": t!("setting-ocr-help") },
        { "key": "ocr_enabled", "label": t!("setting-ocr-enabled"), "type": "bool", "default": true, "help": t!("setting-ocr-enabled-help") },
        { "key": "activity", "label": t!("setting-activity"), "type": "bool", "default": false },
        { "key": "idle", "label": t!("setting-idle"), "type": "number", "default": 300, "min": 10, "step": 1, "help": t!("setting-idle-help") },
        { "key": "ping", "label": t!("setting-ping"), "type": "number", "default": 60, "min": 5, "step": 1, "help": t!("setting-ping-help") },
        { "key": "meeting", "label": t!("setting-meeting"), "type": "bool", "default": false, "help": t!("setting-meeting-help") },
        { "key": "exclude", "label": t!("setting-exclude"), "type": "list", "placeholder": "KeePassXC", "help": t!("setting-exclude-help") },
    ] }));
}

fn window_data(w: &ActiveWindow, titles: bool) -> Value {
    let mut data = json!({
        "app": w.app_name,
        "pid": w.process_id,
        "path": w.process_path,
        "window": w.window_id,
        "x": w.position.x,
        "y": w.position.y,
        "width": w.position.width,
        "height": w.position.height,
    });
    if titles {
        data["title"] = w.title.clone().into();
    }
    data
}

/// Une fenêtre de Pooka lui-même (le Journal, le menu…) : pas d'OCR.
/// Appli de la liste `exclude` : son nom (`app`), ou celui de son exécutable, avec ou sans `.exe`,
/// sans tenir compte des majuscules.
fn excluded(app: &str, path: &std::path::Path, exclude: &[String]) -> bool {
    // Coupé aux deux séparateurs : `Path` ne coupe pas aux `\` hors de Windows.
    let path = path.to_string_lossy();
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let exe = name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_lowercase();
    let app = app.to_lowercase();
    exclude.iter().map(|e| e.trim().to_lowercase()).any(|e| {
        let e = e.strip_suffix(".exe").unwrap_or(&e);
        !e.is_empty() && (e == app || e == exe)
    })
}

/// Fenêtre de navigation privée, d'après son titre : Edge y met « [InPrivate] », Firefox
/// « Private Browsing » ou « Navigation privée ». Chrome ne le dit pas dans le titre. Un titre
/// ordinaire qui contient ces mots est pris pour privé : il n'est pas publié, rien de plus.
fn is_private(title: &str) -> bool {
    const MARKS: [&str; 3] = ["[inprivate]", "private browsing", "navigation privée"];
    let title = title.to_lowercase();
    MARKS.iter().any(|m| title.contains(m))
}

fn is_pooka(w: &ActiveWindow) -> bool {
    w.process_path.file_stem().is_some_and(|s| s == "pooka-app")
}

/// La fenêtre de `shot` en PNG : par son id (le nombre de `HWND(…)` sous Windows), sinon la
/// fenêtre active du même processus.
fn capture(shot: &Shot) -> Result<(u32, u32, Vec<u8>), String> {
    let id: Option<u32> = shot.window.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    let windows = xcap::Window::all().map_err(|e| e.to_string())?;
    let window = windows
        .iter()
        .find(|w| id.is_some() && w.id().ok() == id)
        .or_else(|| windows.iter().find(|w| w.pid().ok().map(u64::from) == Some(shot.pid) && w.is_focused().unwrap_or(false)))
        .ok_or("fenêtre introuvable")?;
    let img = window.capture_image().map_err(|e| format!("capture impossible : {e}"))?;
    let (width, height) = img.dimensions();
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok((width, height, png))
}

/// Envoie l'image au service OCR (`images` en multipart, comme `curl -F images=@page.png`).
fn ocr(agent: &ureq::Agent, url: &str, png: &[u8]) -> Result<Value, String> {
    let mut body = format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"images\"; filename=\"window.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    agent
        .post(url)
        .header("Content-Type", format!("multipart/form-data; boundary={BOUNDARY}"))
        .send(&body[..])
        .and_then(|mut r| r.body_mut().read_json::<Value>())
        .map_err(|e| format!("{url} : {e}"))
}

/// Le texte d'un bloc, sans son HTML : `<br>` devient une espace, les balises disparaissent.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = &rest[start..];
            break;
        };
        if rest[start..start + end].to_ascii_lowercase().starts_with("<br") {
            text.push(' ');
        }
        rest = &rest[start + end + 1..];
    }
    text.push_str(rest);
    // `&amp;` en dernier : `&amp;lt;` reste `&lt;`.
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").replace("&amp;", "&").trim().to_string()
}

/// Texte des blocs de toutes les pages, dans l'ordre de lecture.
fn ocr_text(result: &Value) -> String {
    let mut blocks: Vec<&Value> = result["pages"].as_array().into_iter().flatten().flat_map(|p| p["blocks"].as_array().into_iter().flatten()).collect();
    blocks.sort_by_key(|b| b["reading_order"].as_u64().unwrap_or(u64::MAX));
    blocks.iter().filter_map(|b| b["html"].as_str()).map(plain).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Capture et OCR des fenêtres demandées, une à la fois ; celles demandées entre-temps sont
/// sautées, sauf la dernière.
fn ocr_worker(url: String, rx: Receiver<Shot>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(OCR_TIMEOUT)).build().into();
    while let Ok(mut shot) = rx.recv() {
        std::thread::sleep(SETTLE);
        while let Ok(newer) = rx.try_recv() {
            shot = newer;
        }
        // Coupé entre-temps par le menu.
        if !OCR_ON.load(Ordering::Relaxed) {
            continue;
        }
        let started = Instant::now();
        let mut data = json!({ "app": shot.app, "window": shot.window });
        match capture(&shot).and_then(|(w, h, png)| {
            data["width"] = w.into();
            data["height"] = h.into();
            ocr(&agent, &url, &png)
        }) {
            Ok(result) => {
                data["text"] = ocr_text(&result).into();
                data["result"] = result;
            }
            Err(e) => data["error"] = e.into(),
        }
        data["ms"] = (started.elapsed().as_millis() as u64).into();
        publish("window.ocr", data);
    }
}

/// Lit la fenêtre active à chaque période et publie ce qui a changé. Une appli exclue passe pour
/// « aucune fenêtre » ; une fenêtre privée n'a ni titre ni OCR.
fn watch(titles: bool, interval: Duration, ocr: Option<Sender<Shot>>, exclude: &[String]) {
    // (id de la fenêtre, titre) de la dernière fenêtre lue ; `None` : aucune.
    let mut last: Option<(String, String)> = None;
    // Dernière publication : « aucune fenêtre » (rien de lisible, ou une appli exclue).
    let mut none = false;
    let mut first = true;
    loop {
        match get_active_window() {
            Ok(w) if excluded(&w.app_name, &w.process_path, exclude) => {
                if !none || first {
                    publish("window.none", json!({}));
                    none = true;
                }
                last = Some((w.window_id, String::new()));
            }
            Ok(w) => {
                let private = is_private(&w.title);
                let same = !none && last.as_ref().is_some_and(|(id, _)| *id == w.window_id);
                if !same {
                    let mut data = window_data(&w, titles && !private);
                    if private {
                        data["private"] = true.into();
                    }
                    publish("window.focus", data);
                    if let Some(tx) = ocr.as_ref().filter(|_| OCR_ON.load(Ordering::Relaxed) && !private && !is_pooka(&w)) {
                        let _ = tx.send(Shot { app: w.app_name.clone(), pid: w.process_id, window: w.window_id.clone() });
                    }
                } else if titles && !private && last.as_ref().is_some_and(|(_, t)| *t != w.title) {
                    publish("window.title", json!({ "app": w.app_name, "window": w.window_id, "title": w.title }));
                }
                none = false;
                last = Some((w.window_id, w.title));
            }
            Err(()) => {
                if !none || first {
                    publish("window.none", json!({}));
                    none = true;
                }
                last = None;
            }
        }
        first = false;
        std::thread::sleep(interval);
    }
}

/// Répond aux requêtes de Pooka jusqu'à la fermeture de l'entrée.
fn serve() {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-context", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [] }),
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Entrée fermée : Pooka s'est arrêté.
    std::process::exit(0);
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings();
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let titles = settings["titles"].as_bool().unwrap_or(false);
    let interval = Duration::from_millis(settings["interval"].as_u64().unwrap_or(DEFAULT_INTERVAL).max(100));
    let ocr = settings["ocr"].as_str().map(str::trim).filter(|u| !u.is_empty()).map(|url| {
        let (tx, rx) = mpsc::channel();
        let url = url.to_string();
        std::thread::spawn(move || ocr_worker(url, rx));
        tx
    });
    OCR_ON.store(ocr.is_some() && settings["ocr_enabled"].as_bool().unwrap_or(true), Ordering::Relaxed);
    if settings["activity"].as_bool().unwrap_or(false) {
        let idle = Duration::from_secs(settings["idle"].as_u64().unwrap_or(300).max(10));
        let ping = Duration::from_secs(settings["ping"].as_u64().unwrap_or(60).max(5));
        std::thread::spawn(move || activity::watch(idle, ping, publish));
    }
    let exclude: Vec<String> = settings["exclude"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    if settings["meeting"].as_bool().unwrap_or(false) {
        let exclude = exclude.clone();
        std::thread::spawn(move || meeting::watch(|app| excluded(app, std::path::Path::new(app), &exclude), publish));
    }
    std::thread::spawn(serve);
    watch(titles, interval, ocr, &exclude);
}

#[cfg(test)]
mod tests {
    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn applis_exclues() {
        let exclude = ["KeePassXC".to_string(), " Banque.exe ".to_string(), String::new()];
        let path = std::path::Path::new(r"C:\Program Files\KeePassXC\KeePassXC.exe");
        assert!(super::excluded("KeePassXC", path, &exclude));
        assert!(super::excluded("Mots de passe", path, &exclude), "par l'exécutable");
        assert!(super::excluded("banque", std::path::Path::new("banque.exe"), &exclude), "sans .exe ni majuscules");
        assert!(!super::excluded("Code", std::path::Path::new("Code.exe"), &exclude));
        assert!(!super::excluded("", std::path::Path::new(""), &exclude), "une entrée vide n'exclut rien");
    }

    #[test]
    fn navigation_privee() {
        // Titre lu pour de vrai (Edge, 2026-11-01), et ceux qu'écrit Firefox.
        assert!(super::is_private("about:blank - [InPrivate] – Microsoft\u{200b} Edge"));
        assert!(super::is_private("Nouvel onglet — Navigation privée de Mozilla Firefox"));
        assert!(super::is_private("New Tab — Mozilla Firefox Private Browsing"));
        assert!(!super::is_private("about:blank - Google Chrome"), "Chrome ne le dit pas dans le titre");
        assert!(!super::is_private("pooka - Visual Studio Code"));
    }
}

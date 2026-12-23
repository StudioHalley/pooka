//! Mises à jour silencieuses d'une copie installée (voir `setup::installed`), par le plugin updater
//! de Tauri : chaque mise à jour est signée, et la clé publique est dans tauri.conf.json.
//! - Canal : `updates` de config.yaml, `stable` (par défaut), `beta` ou `off`. Annonce de la
//!   dernière version du canal : `latest.json` ou `beta.json` de `UPDATES` (`POOKA_UPDATES_URL`
//!   le remplace, pour essayer ailleurs). Publiées par `scripts/release.mjs`.
//! - Vérifiée une minute après le lancement, puis toutes les 6 h. Une nouvelle version est
//!   téléchargée aussitôt, puis installée quand l'utilisateur est absent (dernier `activity.*` du
//!   bus, source « activité » du plugin context) ; sans cette source, tout de suite. L'installeur
//!   (NSIS, `/S /UPDATE /R`) ferme l'avatar, installe et le relance.
//! - Au retour de l'utilisateur, une bulle : « Pooka mis à jour : 0.1.0 → 0.1.1 ».
//! - Menu « Rechercher une mise à jour » : vérifie et installe tout de suite.
//! - Chaque étape va au Journal (`update.available`, `update.installing`, `update.error`).

use std::time::Duration;

use pooka_i18n::t;
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::{dnd, events, load_config, run_command, saved, setup, Command};

/// Annonces des canaux (latest.json, beta.json) : une « release » fixe du dépôt sur GitHub.
const UPDATES: &str = "https://github.com/StudioHalley/pooka/releases/download/channels";
const FIRST_CHECK: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Attente entre deux regards sur la présence de l'utilisateur.
const POLL: Duration = Duration::from_secs(30);

/// Vérifications en arrière-plan, et bulle après une mise à jour.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    announce(app);
    if !setup::installed() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            match fetch(&app) {
                Ok(Some((update, bytes))) => {
                    wait_until_away(&app);
                    if let Err(e) = install(&app, &update, &bytes) {
                        events::publish(&app, "pooka", "update.error", json!({ "version": update.version, "error": e }));
                    }
                }
                Ok(None) => {}
                Err(e) => events::publish(&app, "pooka", "update.error", json!({ "error": e })),
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// Menu « Rechercher une mise à jour » : vérifie, et installe tout de suite ; l'avatar dit ce
/// qu'il en est.
pub fn check_now<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let current = app.package_info().version.to_string();
        let say = |text: String, emotion: &str| run_command(&app, Command::Say { text, emotion: Some(emotion.into()) });
        if !setup::installed() {
            return say(t!("update-dev-copy", version = current.as_str()), "thinking");
        }
        match fetch(&app) {
            Ok(None) => say(t!("update-up-to-date", version = current.as_str()), "happy"),
            Ok(Some((update, bytes))) => {
                say(t!("update-installing", version = update.version.as_str()), "happy");
                // Le temps de lire la bulle.
                std::thread::sleep(Duration::from_secs(3));
                if let Err(e) = install(&app, &update, &bytes) {
                    say(t!("update-failed", error = e.to_string()), "sad");
                }
            }
            Err(e) => say(t!("update-failed", error = e.to_string()), "sad"),
        }
    });
}

/// Canal choisi dans config.yaml ; `None` : mises à jour coupées.
fn endpoint() -> Option<String> {
    let channel = load_config().ok().and_then(|c| c.updates).unwrap_or_default();
    let file = match channel.as_str() {
        "off" => return None,
        "beta" => "beta.json",
        _ => "latest.json",
    };
    let base = std::env::var("POOKA_UPDATES_URL").unwrap_or_else(|_| UPDATES.into());
    Some(format!("{}/{file}", base.trim_end_matches('/')))
}

/// Vérifie le canal ; une version plus récente est téléchargée (et sa signature vérifiée).
fn fetch<R: Runtime>(app: &AppHandle<R>) -> Result<Option<(Update, Vec<u8>)>, String> {
    let Some(url) = endpoint() else { return Ok(None) };
    let url = url.parse().map_err(|e| format!("{url} : {e}"))?;
    let updater = app.updater_builder().endpoints(vec![url]).and_then(|b| b.build()).map_err(|e| e.to_string())?;
    let Some(update) = tauri::async_runtime::block_on(updater.check()).map_err(|e| e.to_string())? else { return Ok(None) };
    events::publish(app, "pooka", "update.available", json!({ "from": update.current_version, "version": update.version, "notes": update.body }));
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {})).map_err(|e| e.to_string())?;
    Ok(Some((update, bytes)))
}

/// Présence au PC d'après le dernier événement de la source « activité » ; `None` sans elle.
fn present<R: Runtime>(app: &AppHandle<R>) -> Option<bool> {
    events::latest(app, "", |kind| kind.starts_with("activity.")).last().and_then(|e| e["data"]["present"].as_bool())
}

/// Attend que l'utilisateur soit absent (écran verrouillé, ou ni clavier ni souris depuis un
/// moment) ; sans source « activité », n'attend pas.
fn wait_until_away<R: Runtime>(app: &AppHandle<R>) {
    while present(app) == Some(true) {
        std::thread::sleep(POLL);
    }
}

/// Lance l'installeur. Sous Windows, il ferme l'avatar et le relance : on ne revient pas ici en
/// cas de succès. Ailleurs, l'appli remplacée est relancée.
fn install<R: Runtime>(app: &AppHandle<R>, update: &Update, bytes: &[u8]) -> Result<(), String> {
    events::publish(app, "pooka", "update.installing", json!({ "from": update.current_version, "version": update.version }));
    saved::set("updated_from", update.current_version.clone().into());
    if let Err(e) = update.install(bytes) {
        saved::set("updated_from", Value::Null);
        return Err(e.to_string());
    }
    app.restart();
}

/// Après une mise à jour : la bulle attend le retour de l'utilisateur.
fn announce<R: Runtime>(app: &AppHandle<R>) {
    let Some(from) = saved::get("updated_from").as_str().map(String::from) else { return };
    saved::set("updated_from", Value::Null);
    let current = app.package_info().version.to_string();
    if from == current {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Le temps que la page écoute, et que la source « activité » dise où en est l'utilisateur.
        std::thread::sleep(Duration::from_secs(10));
        while present(&app) == Some(false) {
            std::thread::sleep(POLL);
        }
        let origin = dnd::Origin { source: "Pooka".into(), ..Default::default() };
        dnd::receive(&app, Command::Say { text: t!("update-done", from = from.as_str(), to = current.as_str()), emotion: Some("happy".into()) }, &origin);
    });
}

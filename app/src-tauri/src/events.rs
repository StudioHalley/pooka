//! Événements de contexte : des sources (plugins, le cœur lui-même) publient, le cœur date et fait
//! circuler, sans savoir ce que deviennent les événements (voir « Contexte : sources et
//! destinations » dans le tableau).
//! - Publication par un plugin : notification `notifications/pooka/event` `{ type, data }`. Le
//!   cœur en fait `{ seq, v, time, source, type, data }` : `v` version du format, `time` en
//!   millisecondes depuis 1970, `source` le nom du plugin (un plugin ne parle qu'en son nom).
//! - Le cœur publie sous la source `pooka` (`plugin.started`, `plugin.stopped`…).
//! - Destinations : la fenêtre Journal (`debug.html`), qui montre tout, et les plugins abonnés
//!   (voir `plugins`), qui reçoivent les types qu'ils ont demandés. Les derniers `KEEP` événements
//!   sont gardés pour être rejoués : au Journal à son ouverture, et à un plugin qui s'abonne (le
//!   dernier de chaque type, voir `latest`).

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use pooka_i18n::t;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

/// Version du format des événements.
const VERSION: u32 = 1;
/// Événements gardés pour le rejeu.
const KEEP: usize = 2000;
const LABEL: &str = "debug";

#[derive(Serialize, Clone)]
pub struct Event {
    seq: u64,
    v: u32,
    time: u64,
    source: String,
    #[serde(rename = "type")]
    kind: String,
    data: Value,
}

/// Derniers événements, et le numéro du dernier.
#[derive(Default)]
pub struct Journal(Mutex<(u64, VecDeque<Event>)>);

/// Date l'événement, le garde et l'envoie aux destinations.
pub fn publish<R: Runtime>(app: &AppHandle<R>, source: &str, kind: &str, data: Value) {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let event = {
        let journal = app.state::<Journal>();
        let mut j = journal.0.lock().unwrap();
        j.0 += 1;
        let event = Event { seq: j.0, v: VERSION, time, source: source.into(), kind: kind.into(), data };
        j.1.push_back(event.clone());
        if j.1.len() > KEEP {
            j.1.pop_front();
        }
        event
    };
    if let (Some(host), Ok(value)) = (app.try_state::<Arc<super::plugins::Host>>(), serde_json::to_value(&event)) {
        host.deliver(source, kind, &value);
    }
    let _ = app.emit_to(LABEL, "event", event);
}

/// Dernier événement gardé de chaque type retenu par `keep`, hors ceux de la source `except`, dans
/// l'ordre où ils sont arrivés : l'état courant, pour un plugin qui vient de s'abonner.
pub fn latest<R: Runtime>(app: &AppHandle<R>, except: &str, keep: impl Fn(&str) -> bool) -> Vec<Value> {
    let journal = app.state::<Journal>();
    let j = journal.0.lock().unwrap();
    let mut seen = HashSet::new();
    let mut found: Vec<&Event> = j.1.iter().rev().filter(|e| e.source != except && keep(&e.kind) && seen.insert(e.kind.as_str())).collect();
    found.reverse();
    found.into_iter().filter_map(|e| serde_json::to_value(e).ok()).collect()
}

/// Ouvre la fenêtre Journal.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    super::panel::show(app, LABEL, "debug.html", &t!("journal-title"), 860.0, 420.0);
}

/// Les événements gardés, rejoués par la fenêtre à son ouverture.
#[tauri::command]
pub fn debug_replay(journal: State<Journal>) -> Vec<Event> {
    journal.0.lock().unwrap().1.iter().cloned().collect()
}

/// Oublie les événements gardés (bouton Effacer du journal).
#[tauri::command]
pub fn debug_clear(journal: State<Journal>) {
    journal.0.lock().unwrap().1.clear();
}

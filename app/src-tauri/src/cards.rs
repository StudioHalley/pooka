//! Cartes détachées : une carte vivante de plugin dans sa propre fenêtre (`card.html`,
//! cardwin.ts), au lieu de la pile à côté de l'avatar. La place se choisit dans l'engrenage de la
//! carte, comme les modes du terminal :
//! - `mini` : dans la pile de l'avatar (pas de fenêtre) ;
//! - `normal` : une fenêtre ordinaire, dans la barre des tâches, que les autres peuvent couvrir ;
//! - `on_top` : au-dessus des autres fenêtres, hors de la barre des tâches.
//!
//! La page de l'avatar (live.ts) décide quand une carte se montre ; elle demande ici sa fenêtre
//! (`card_window_show`) ou de la cacher (`card_window_hide`). La fenêtre reçoit les nouvelles
//! versions de la carte par l'événement `plugin_card`, comme l'avatar, et la dernière en s'ouvrant
//! (`card_get`). Une fenêtre sans bordure ni fond : la carte dessine les siens.
//!
//! Retenu dans state.json, `card_windows` : par `plugin/carte`, `{ mode, x, y, width, height }`,
//! la position en pixels physiques (et la taille, pour une carte web, qu'on redimensionne).
//! Étiquette d'une fenêtre : `card-` puis la clé en hexadécimal (une étiquette n'admet que
//! quelques caractères).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const SAVED: &str = "card_windows";
/// Délai avant d'écrire une place dans state.json : pas à chaque pixel d'un glisser.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Dernière version de chaque carte, par `plugin/carte` : `{ plugin, card }`.
#[derive(Default)]
pub struct Last(Mutex<HashMap<String, Value>>);

/// Places et tailles pas encore écrites, et le numéro de la dernière (voir `remember_place`).
#[derive(Default)]
pub struct Pending {
    places: Mutex<HashMap<String, (Option<(i32, i32)>, Option<(u32, u32)>)>>,
    generation: AtomicU64,
}

/// Une carte reçue d'un plugin (plugins.rs) : gardée pour une fenêtre qui s'ouvrira plus tard.
pub fn remember<R: Runtime>(app: &AppHandle<R>, plugin: &str, card: &Value) {
    let Some(id) = card["id"].as_str() else { return };
    let key = format!("{plugin}/{id}");
    let state = app.state::<Last>();
    let mut last = state.0.lock().unwrap();
    if card["remove"].as_bool().unwrap_or(false) {
        last.remove(&key);
    } else {
        last.insert(key, json!({ "plugin": plugin, "card": card }));
    }
}

fn label(key: &str) -> String {
    let hex: String = key.bytes().map(|b| format!("{b:02x}")).collect();
    format!("card-{hex}")
}

fn all() -> Value {
    Some(super::saved::get(SAVED)).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn valid(mode: &str) -> bool {
    matches!(mode, "mini" | "normal" | "on_top")
}

/// Places retenues, par `plugin/carte` (live.ts au lancement, cardwin.ts à l'ouverture).
#[tauri::command]
pub fn card_windows() -> Value {
    all()
}

/// Dernière version de la carte `card` (`plugin/carte`), pour sa fenêtre qui s'ouvre.
#[tauri::command]
pub fn card_get(last: tauri::State<Last>, card: String) -> Value {
    last.0.lock().unwrap().get(&card).cloned().unwrap_or(Value::Null)
}

/// Place choisie dans l'engrenage : retenue ; revenue dans la pile (`mini`), sa fenêtre est
/// fermée pour de bon (sa position reste, pour la prochaine fois).
#[tauri::command]
pub fn card_set_placement<R: Runtime>(app: AppHandle<R>, card: String, mode: String) {
    if !valid(&mode) {
        return;
    }
    let mut saved = all();
    if mode == "mini" {
        if let Some(entry) = saved[card.as_str()].as_object_mut() {
            entry.remove("mode");
        }
        if let Some(w) = app.get_webview_window(&label(&card)) {
            let _ = w.destroy();
            super::panel::dock_icon(&app);
        }
    } else {
        if !saved[card.as_str()].is_object() {
            saved[card.as_str()] = json!({});
        }
        saved[card.as_str()]["mode"] = mode.into();
    }
    super::saved::set(SAVED, saved);
}

/// Montre la carte dans sa fenêtre, créée au besoin à sa place retenue (sinon à côté de
/// l'avatar), dans le mode `mode` ; `web` : une carte web, qu'on redimensionne. `width` et
/// `height` : sa taille à la création, en pixels CSS (une carte web garde ensuite la sienne).
///
/// Sur un fil à part, comme `panel::show` : créer une webview depuis une commande synchrone
/// bloque l'appli sous Windows.
#[tauri::command]
pub fn card_window_show<R: Runtime>(app: AppHandle<R>, card: String, mode: String, title: String, web: bool, width: f64, height: f64) {
    if !valid(&mode) || mode == "mini" {
        return;
    }
    std::thread::spawn(move || open(&app, &card, &mode, &title, web, (width, height)));
}

/// Cache la fenêtre de la carte (fermée par le ×, ou plus à montrer) ; elle reste prête.
#[tauri::command]
pub fn card_window_hide<R: Runtime>(app: AppHandle<R>, card: String) {
    if let Some(w) = app.get_webview_window(&label(&card)) {
        let _ = w.hide();
        super::panel::dock_icon(&app);
    }
}

fn open<R: Runtime>(app: &AppHandle<R>, key: &str, mode: &str, title: &str, web: bool, (width, height): (f64, f64)) {
    let label = label(key);
    let on_top = mode == "on_top";
    let window = match app.get_webview_window(&label) {
        Some(w) => w,
        None => {
            let Ok(w) = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("card.html".into()))
                .title(title)
                .inner_size(width.clamp(120.0, 2000.0), height.clamp(40.0, 1400.0))
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(on_top)
                .skip_taskbar(on_top)
                .resizable(web)
                .focused(false)
                .visible(false)
                .build()
            else {
                return;
            };
            restore(app, key, &w);
            let (app2, key2, w2) = (app.clone(), key.to_string(), w.clone());
            w.on_window_event(move |e| match e {
                // Alt+F4, ou la barre des tâches : comme le ×.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = w2.hide();
                    let _ = app2.emit_to("avatar", "card_command", json!({ "key": key2, "command": "close" }));
                }
                WindowEvent::Moved(p) => remember_place(&app2, &key2, Some((p.x, p.y)), None),
                WindowEvent::Resized(s) if w2.is_resizable().unwrap_or(false) => remember_place(&app2, &key2, None, Some((s.width, s.height))),
                _ => {}
            });
            w
        }
    };
    let _ = window.set_title(title);
    let _ = window.set_always_on_top(on_top);
    let _ = window.set_skip_taskbar(on_top);
    let _ = window.set_resizable(web);
    let _ = window.emit_to(window.label(), "card_window_mode", json!({ "mode": mode }));
    let _ = window.show();
    super::panel::dock_icon(app);
}

/// Place et taille retenues, si la place est encore sur un écran (ramenée dans sa zone de
/// travail) ; sinon à côté de l'avatar.
fn restore<R: Runtime>(app: &AppHandle<R>, key: &str, window: &WebviewWindow<R>) {
    let saved = &all()[key];
    if let (Some(w), Some(h)) = (saved["width"].as_u64(), saved["height"].as_u64()) {
        let _ = window.set_size(PhysicalSize::new(w as u32, h as u32));
    }
    let Ok(size) = window.outer_size() else { return };
    let (w, h) = (size.width as i32, size.height as i32);
    let place = match (saved["x"].as_i64(), saved["y"].as_i64()) {
        // Un écran débranché ne perd pas la carte : son coin haut gauche (un peu dedans) doit être
        // sur un écran.
        (Some(x), Some(y)) => window.monitor_from_point(x as f64 + 20.0, y as f64 + 20.0).ok().flatten().map(|m| {
            let a = m.work_area();
            let (left, top) = (a.position.x, a.position.y);
            let (right, bottom) = (left + a.size.width as i32, top + a.size.height as i32);
            PhysicalPosition::new((x as i32).clamp(left, (right - w).max(left)), (y as i32).clamp(top, (bottom - h).max(top)))
        }),
        _ => None,
    };
    if let Some(p) = place.or_else(|| super::panel::beside(app, w as f64, h as f64)) {
        let _ = window.set_position(p);
    }
}

/// Retient la place (ou la taille) d'une fenêtre, écrite dans state.json un moment après le
/// dernier mouvement.
fn remember_place<R: Runtime>(app: &AppHandle<R>, key: &str, pos: Option<(i32, i32)>, size: Option<(u32, u32)>) {
    let pending = app.state::<Pending>();
    {
        let mut places = pending.places.lock().unwrap();
        let entry = places.entry(key.to_string()).or_default();
        if pos.is_some() {
            entry.0 = pos;
        }
        if size.is_some() {
            entry.1 = size;
        }
    }
    let generation = pending.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SAVE_DELAY);
        let pending = app.state::<Pending>();
        if pending.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let places = std::mem::take(&mut *pending.places.lock().unwrap());
        let mut saved = all();
        for (key, (pos, size)) in places {
            if !saved[key.as_str()].is_object() {
                saved[key.as_str()] = json!({});
            }
            let entry = &mut saved[key.as_str()];
            if let Some((x, y)) = pos {
                entry["x"] = x.into();
                entry["y"] = y.into();
            }
            if let Some((w, h)) = size {
                entry["width"] = w.into();
                entry["height"] = h.into();
            }
        }
        super::saved::set(SAVED, saved);
    });
}

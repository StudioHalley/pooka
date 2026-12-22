//! Fenêtre du terminal : le cœur l'affiche (xterm.js, `terminal.html`), le plugin qui fournit
//! `terminal` tient le shell (voir `plugins`).
//! - Plusieurs terminaux, un par onglet : chaque message porte le numéro du sien (`id`, 1 quand il
//!   manque). Le premier est toujours là ; la fenêtre en ouvre d'autres (`terminal_open`) et les
//!   ferme (`terminal_close`, que le plugin reçoit pour arrêter le shell).
//! - Sortie : notification `notifications/pooka/terminal` `{ id, data }` (octets en base64), gardée
//!   en mémoire (les derniers `KEEP` octets de chaque terminal) pour être rejouée à l'ouverture de
//!   la fenêtre ; `{ id, show: true }` ouvre la fenêtre près de l'avatar, sur cet onglet (sans `id` :
//!   sur le dernier terminal regardé).
//! - Entrée : les touches et la taille vont au plugin par les notifications
//!   `notifications/pooka/terminal_input` `{ id, data }` et `notifications/pooka/terminal_resize`
//!   `{ id, cols, rows }` ; un numéro qu'il ne connaît pas lui fait démarrer un shell.
//!
//! Trois modes, choisis dans la barre de titre de la fenêtre (la sienne : celle du système n'a pas
//! de place pour eux), retenus dans state.json (`terminal_mode`) :
//! - `normal` : une fenêtre ordinaire ;
//! - `mini` : petite, collée à côté de l'avatar, au-dessus des autres fenêtres et hors de la barre
//!   des tâches ; l'avatar et elle se déplacent d'un bloc (glisser l'un déplace l'autre) ;
//! - `dock` : un panneau sur toute la largeur du bas de l'écran, au-dessus de la barre des tâches.
//!   Sous Windows, il réserve sa place (`SHAppBarMessage`) : les fenêtres agrandies s'arrêtent
//!   au-dessus. Ailleurs, il est seulement posé en bas de la zone de travail. Sa hauteur se règle
//!   par son bord du haut (`terminal_dock_height` de state.json).
//!
//! Fermer la fenêtre la cache seulement (voir `panel`) : le shell continue, et le panneau du bas
//! rend sa place.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, State, WebviewWindow, WindowEvent};

use super::plugins::Host;

const LABEL: &str = "terminal";
/// Le premier terminal, toujours ouvert : celui des commandes du menu.
const MAIN: u64 = 1;
/// Sortie gardée pour le rejeu, en octets (base64 compris).
const KEEP: usize = 512 * 1024;
/// Taille de la fenêtre à sa création, en pixels CSS.
const WIDTH: f64 = 820.0;
const HEIGHT: f64 = 480.0;
/// Taille en mode mini, en pixels CSS.
const MINI_WIDTH: f64 = 560.0;
const MINI_HEIGHT: f64 = 300.0;
/// Hauteur du panneau du bas, par défaut et au moins, en pixels CSS.
const DOCK_HEIGHT: f64 = 300.0;
const DOCK_MIN: f64 = 120.0;
/// Écart toléré entre la place voulue et la place lue, en pixels physiques (arrondis).
const SLACK: i32 = 2;
/// Le panneau du bas reprend sa place quand il ne bouge plus depuis ce temps.
const DOCK_SETTLE: std::time::Duration = std::time::Duration::from_millis(400);

/// Les terminaux ouverts et leur sortie.
pub struct Output(Mutex<Terminals>);

struct Terminals {
    /// Numéro du dernier morceau de sortie, tous terminaux confondus.
    seq: u64,
    /// Sortie gardée de chaque terminal ouvert, par numéro.
    open: BTreeMap<u64, Kept>,
    /// Numéro du prochain terminal : jamais repris, pour que la fin d'un shell fermé ne s'affiche
    /// pas dans un autre.
    next: u64,
    /// Onglet demandé à l'ouverture de la fenêtre (0 : le dernier terminal regardé), que la page
    /// prend en se chargeant (`terminal_take_show`).
    show: Option<u64>,
}

/// Sortie gardée d'un terminal : morceaux numérotés, et leur taille totale.
#[derive(Default)]
struct Kept {
    chunks: VecDeque<(u64, String)>,
    size: usize,
}

impl Default for Output {
    fn default() -> Self {
        Output(Mutex::new(Terminals { seq: 0, open: BTreeMap::from([(MAIN, Kept::default())]), next: MAIN + 1, show: None }))
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Normal,
    Mini,
    Dock,
}

/// Où en est la fenêtre. Jamais gardé verrouillé pendant un appel à une fenêtre : depuis un autre
/// fil, Tauri attend le fil principal, qui peut attendre ce verrou dans un événement.
#[derive(Default)]
struct Placement {
    mode: Mode,
    /// Place (cadre compris) et taille (intérieure) en mode normal, retenues en le quittant (pixels
    /// physiques).
    normal: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>,
    /// Place donnée par Pooka en mode mini : une autre vient de l'utilisateur, qui la glisse.
    attached: Option<PhysicalPosition<i32>>,
    /// Panneau du bas posé par Pooka (enregistré auprès de Windows).
    docked: Option<Docked>,
    /// Numéro du dernier écart du panneau du bas avec sa place (voir `dock_moved`).
    straying: u64,
}

/// Place du panneau du bas, telle que posée : la fenêtre (cadre compris), et sa hauteur intérieure,
/// en pixels physiques.
#[derive(Clone, Copy)]
struct Docked {
    at: PhysicalPosition<i32>,
    height: i32,
}

pub struct Layout(Mutex<Placement>);

impl Default for Layout {
    fn default() -> Self {
        let mode = serde_json::from_value(super::saved::get("terminal_mode")).unwrap_or_default();
        Layout(Mutex::new(Placement { mode, ..Default::default() }))
    }
}

/// Notification `notifications/pooka/terminal` d'un plugin.
pub fn notified<R: Runtime>(app: &AppHandle<R>, params: &Value) {
    let id = params["id"].as_u64();
    if let Some(data) = params["data"].as_str() {
        let chunk = {
            let state = app.state::<Output>();
            let mut guard = state.0.lock().unwrap();
            let out = &mut *guard;
            // La sortie d'un terminal fermé (la fin de son shell) n'a plus d'onglet.
            out.open.get_mut(&id.unwrap_or(MAIN)).map(|kept| {
                out.seq += 1;
                let chunk = (out.seq, data.to_string());
                kept.size += data.len();
                kept.chunks.push_back(chunk.clone());
                while kept.size > KEEP {
                    let Some((_, old)) = kept.chunks.pop_front() else { break };
                    kept.size -= old.len();
                }
                (id.unwrap_or(MAIN), chunk.0, chunk.1)
            })
        };
        if let Some(chunk) = chunk {
            let _ = app.emit_to(LABEL, "term_data", chunk);
        }
    }
    if params["show"].as_bool() == Some(true) {
        let tab = id.unwrap_or(0);
        app.state::<Output>().0.lock().unwrap().show = Some(tab);
        show(app);
        let _ = app.emit_to(LABEL, "terminal_show", tab);
    }
}

/// Ouvre la fenêtre (la crée au besoin, à côté de l'avatar) dans son mode, et lui donne le focus.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    super::panel::show_with(app, LABEL, "terminal.html", &t!("terminal-title"), (WIDTH, HEIGHT), false, move |window, created| {
        if created {
            watch(&handle, window);
        }
        let mode = handle.state::<Layout>().0.lock().unwrap().mode;
        apply(&handle, window, mode, created);
    });
}

/// Suit les déplacements : l'avatar emmène le terminal mini, et l'inverse ; le panneau du bas
/// reprend sa place quand il la quitte ; il la rend quand la fenêtre se ferme. En mini et en dock,
/// le terminal est au-dessus des autres fenêtres comme l'avatar : en prenant le clavier, il
/// passerait devant lui, qui revient donc devant.
fn watch<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>) {
    let handle = app.clone();
    window.on_window_event(move |e| match e {
        WindowEvent::Moved(pos) => {
            terminal_moved(&handle, *pos);
            dock_moved(&handle);
        }
        WindowEvent::Resized(_) => dock_moved(&handle),
        WindowEvent::CloseRequested { .. } => undock(&handle),
        WindowEvent::Focused(true) if current(&handle) != Mode::Normal => {
            if let Some(avatar) = handle.get_webview_window("avatar") {
                super::keep_on_top(&avatar);
            }
        }
        _ => {}
    });
    if let Some(avatar) = app.get_webview_window("avatar") {
        let handle = app.clone();
        avatar.on_window_event(move |e| {
            if matches!(e, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                follow(&handle);
            }
        });
    }
}

fn current<R: Runtime>(app: &AppHandle<R>) -> Mode {
    app.state::<Layout>().0.lock().unwrap().mode
}

/// Met la fenêtre dans son mode. `entering` : on arrive dans ce mode (ou la fenêtre est neuve).
fn apply<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>, mode: Mode, entering: bool) {
    let k = window.scale_factor().unwrap_or(1.0);
    if mode != Mode::Normal && window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    }
    let _ = window.set_always_on_top(mode != Mode::Normal);
    // macOS : en mini et en dock, un panneau comme l'avatar, sur tous les bureaux et par-dessus
    // les applis en plein écran ; une fenêtre ordinaire en mode normal.
    super::platform::set_panel(window, mode != Mode::Normal);
    let _ = window.set_skip_taskbar(mode != Mode::Normal);
    let _ = window.set_resizable(mode != Mode::Mini);
    match mode {
        Mode::Normal if entering => {
            let normal = app.state::<Layout>().0.lock().unwrap().normal;
            match normal {
                Some((pos, size)) => {
                    let _ = window.set_size(size);
                    let _ = window.set_position(pos);
                }
                None => {
                    let size = PhysicalSize::new((WIDTH * k).round() as u32, (HEIGHT * k).round() as u32);
                    let _ = window.set_size(size);
                    if let Some(pos) = super::panel::beside(app, size.width as f64, size.height as f64) {
                        let _ = window.set_position(pos);
                    }
                }
            }
        }
        Mode::Normal => {}
        Mode::Mini => {
            let _ = window.set_size(PhysicalSize::new((MINI_WIDTH * k).round() as u32, (MINI_HEIGHT * k).round() as u32));
            attach(app, window);
        }
        Mode::Dock => {
            let height = super::saved::get("terminal_dock_height").as_f64().unwrap_or(DOCK_HEIGHT).max(DOCK_MIN);
            dock(app, window, (height * k).round() as i32);
        }
    }
}

/// Colle le terminal mini à côté de l'avatar.
fn attach<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>) {
    let k = window.scale_factor().unwrap_or(1.0);
    let Some(pos) = super::panel::beside(app, (MINI_WIDTH * k).round(), (MINI_HEIGHT * k).round()) else { return };
    app.state::<Layout>().0.lock().unwrap().attached = Some(pos);
    if window.outer_position().ok() != Some(pos) {
        let _ = window.set_position(pos);
    }
}

/// L'avatar a bougé (ou changé de taille) : le terminal mini le suit.
fn follow<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    if current(app) == Mode::Mini && window.is_visible().unwrap_or(false) {
        attach(app, &window);
    }
}

/// Le terminal a bougé. En mode mini, hors de la place que Pooka lui a donnée, c'est
/// l'utilisateur qui le glisse : l'avatar suit du même écart (puis le recolle, voir `follow`).
fn terminal_moved<R: Runtime>(app: &AppHandle<R>, pos: PhysicalPosition<i32>) {
    let state = app.state::<Layout>();
    let attached = {
        let mut layout = state.0.lock().unwrap();
        if layout.mode != Mode::Mini {
            return;
        }
        let Some(attached) = layout.attached else { return };
        if (pos.x - attached.x).abs() <= SLACK && (pos.y - attached.y).abs() <= SLACK {
            return;
        }
        layout.attached = Some(pos);
        attached
    };
    let Some(avatar) = app.get_webview_window("avatar") else { return };
    if let Ok(at) = avatar.outer_position() {
        let _ = avatar.set_position(PhysicalPosition::new(at.x + pos.x - attached.x, at.y + pos.y - attached.y));
    }
}

/// Pose le panneau du bas, haut de `height` pixels physiques, sur l'écran de la fenêtre.
fn dock<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>, height: i32) {
    let Some(monitor) = window.current_monitor().ok().flatten().or_else(|| window.primary_monitor().ok().flatten()) else { return };
    #[cfg(windows)]
    let (left, top, right, bottom) = {
        let Ok(hwnd) = window.hwnd() else { return };
        let (pos, size) = (monitor.position(), monitor.size());
        let registered = app.state::<Layout>().0.lock().unwrap().docked.is_some();
        if !registered {
            appbar::register(hwnd.0 as _);
        }
        appbar::place(hwnd.0 as _, (pos.x, pos.y, pos.x + size.width as i32, pos.y + size.height as i32), height)
    };
    #[cfg(not(windows))]
    let (left, top, right, bottom) = {
        let area = monitor.work_area();
        let (left, bottom) = (area.position.x, area.position.y + area.size.height as i32);
        (left, bottom - height, left + area.size.width as i32, bottom)
    };
    // Sous Windows, une fenêtre sans cadre garde des bords invisibles (pour la retailler) : c'est
    // l'intérieur qui doit couvrir la place.
    let (dx, dy) = match (window.outer_position(), window.inner_position()) {
        (Ok(outer), Ok(inner)) => (inner.x - outer.x, inner.y - outer.y),
        _ => (0, 0),
    };
    let at = PhysicalPosition::new(left - dx, top - dy);
    app.state::<Layout>().0.lock().unwrap().docked = Some(Docked { at, height: bottom - top });
    let _ = window.set_size(PhysicalSize::new((right - left) as u32, (bottom - top) as u32));
    let _ = window.set_position(at);
}

/// Le panneau du bas a quitté sa place : l'utilisateur tire son bord du haut, ou Windows l'a remonté
/// dans la zone de travail, d'où il est exclu (en le réaffichant, ou quand la zone change). Une fois
/// le calme revenu (plus rien depuis `DOCK_SETTLE`), il reprend sa place, à la hauteur où on l'a
/// laissé (retenue pour la suite). Pas avant : la fenêtre se battrait avec la souris.
fn dock_moved<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let (Ok(at), Ok(size)) = (window.outer_position(), window.inner_size()) else { return };
    let state = app.state::<Layout>();
    let ticket = {
        let mut layout = state.0.lock().unwrap();
        match layout.docked {
            Some(d) if layout.mode == Mode::Dock && size.height > 0 => {
                let moved = (at.x - d.at.x).abs() > SLACK || (at.y - d.at.y).abs() > SLACK;
                if !moved && (size.height as i32 - d.height).abs() <= SLACK {
                    return;
                }
                layout.straying += 1;
                layout.straying
            }
            _ => return,
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(DOCK_SETTLE);
        let state = app.state::<Layout>();
        let docked = {
            let layout = state.0.lock().unwrap();
            if layout.straying != ticket || layout.mode != Mode::Dock {
                return;
            }
            layout.docked
        };
        let (Some(docked), Ok(size)) = (docked, window.inner_size()) else { return };
        let k = window.scale_factor().unwrap_or(1.0);
        let height = (size.height as i32).max((DOCK_MIN * k).round() as i32);
        if (height - docked.height).abs() > SLACK {
            super::saved::set("terminal_dock_height", json!((height as f64 / k).round()));
        }
        dock(&app, &window, height);
    });
}

/// Le panneau du bas rend sa place (fenêtre fermée, autre mode, fin de Pooka).
pub fn undock<R: Runtime>(app: &AppHandle<R>) {
    let docked = app.state::<Layout>().0.lock().unwrap().docked.take();
    #[cfg(windows)]
    if docked.is_some() {
        if let Some(Ok(hwnd)) = app.get_webview_window(LABEL).map(|w| w.hwnd()) {
            appbar::remove(hwnd.0 as _);
        }
    }
    let _ = docked;
}

/// Le mode choisi dans la barre de titre.
#[tauri::command]
pub fn terminal_mode(layout: State<Layout>) -> Mode {
    layout.0.lock().unwrap().mode
}

/// Passe la fenêtre dans le mode `mode`, retenu pour la suite.
#[tauri::command]
pub fn terminal_set_mode<R: Runtime>(app: AppHandle<R>, mode: Mode) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let old = current(&app);
    if old == mode {
        return;
    }
    if old == Mode::Normal && !window.is_maximized().unwrap_or(false) && !window.is_minimized().unwrap_or(false) {
        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
            app.state::<Layout>().0.lock().unwrap().normal = Some((pos, size));
        }
    }
    if old == Mode::Dock {
        undock(&app);
    }
    {
        let state = app.state::<Layout>();
        let mut layout = state.0.lock().unwrap();
        layout.mode = mode;
        layout.attached = None;
    }
    super::saved::set("terminal_mode", json!(mode));
    apply(&app, &window, mode, true);
    super::panel::dock_icon(&app);
    let _ = app.emit_to(LABEL, "terminal_mode", mode);
}

/// Bouton « Fermer » de la barre de titre : la fenêtre se cache (le shell continue), le panneau du
/// bas rend sa place.
#[tauri::command]
pub fn terminal_hide<R: Runtime>(app: AppHandle<R>) {
    undock(&app);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
    super::panel::dock_icon(&app);
}

/// Les terminaux ouverts et leur sortie gardée, rejouée par la fenêtre à son ouverture.
#[tauri::command]
pub fn terminal_replay(out: State<Output>) -> Vec<(u64, Vec<(u64, String)>)> {
    out.0.lock().unwrap().open.iter().map(|(id, kept)| (*id, kept.chunks.iter().cloned().collect())).collect()
}

/// L'onglet demandé avant que la page soit prête à l'entendre (0 : le dernier terminal regardé).
#[tauri::command]
pub fn terminal_take_show(out: State<Output>) -> Option<u64> {
    out.0.lock().unwrap().show.take()
}

/// Nouvel onglet de terminal : son numéro. Le plugin démarre son shell à sa première taille.
#[tauri::command]
pub fn terminal_open(out: State<Output>) -> u64 {
    let mut out = out.0.lock().unwrap();
    let id = out.next;
    out.next += 1;
    out.open.insert(id, Kept::default());
    id
}

/// Ferme l'onglet `id` (pas le premier) : le plugin arrête son shell.
#[tauri::command]
pub fn terminal_close(out: State<Output>, host: State<Arc<Host>>, id: u64) {
    if id == MAIN || out.0.lock().unwrap().open.remove(&id).is_none() {
        return;
    }
    host.notify_provider("terminal", "notifications/pooka/terminal_close", json!({ "id": id }));
}

#[tauri::command]
pub fn terminal_input(host: State<Arc<Host>>, id: u64, data: String) {
    host.notify_provider("terminal", "notifications/pooka/terminal_input", json!({ "id": id, "data": data }));
}

#[tauri::command]
pub fn terminal_resize(host: State<Arc<Host>>, id: u64, cols: u16, rows: u16) {
    host.notify_provider("terminal", "notifications/pooka/terminal_resize", json!({ "id": id, "cols": cols, "rows": rows }));
}

/// Barre d'application de Windows : un panneau collé à un bord de l'écran, dont la place est
/// retirée de la zone de travail des autres fenêtres (comme la barre des tâches).
#[cfg(windows)]
mod appbar {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::Shell::{SHAppBarMessage, ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA};
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;

    /// Message des avis de Windows à la barre (non lus : la place est reprise à chaque ouverture).
    const CALLBACK: u32 = WM_APP + 0x50;

    fn data(hwnd: HWND) -> APPBARDATA {
        APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: CALLBACK,
            uEdge: ABE_BOTTOM,
            rc: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            lParam: 0,
        }
    }

    pub fn register(hwnd: HWND) {
        let mut d = data(hwnd);
        unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
    }

    pub fn remove(hwnd: HWND) {
        let mut d = data(hwnd);
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) };
    }

    /// Réserve le bas de l'écran `screen` (gauche, haut, droite, bas) sur `height` pixels ; renvoie
    /// la place accordée, au-dessus de la barre des tâches si elle est en bas.
    pub fn place(hwnd: HWND, screen: (i32, i32, i32, i32), height: i32) -> (i32, i32, i32, i32) {
        let (left, _, right, bottom) = screen;
        let mut d = data(hwnd);
        d.rc = RECT { left, top: bottom - height, right, bottom };
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut d) };
        // Windows remonte le bas au-dessus des autres barres : la hauteur voulue part de là.
        d.rc.top = d.rc.bottom - height;
        unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
        (d.rc.left, d.rc.top, d.rc.right, d.rc.bottom)
    }
}

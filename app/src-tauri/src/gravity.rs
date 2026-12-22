//! Mode gravité (réglage `gravity`) : lâché après un glisser, l'avatar tombe, rebondit et se pose
//! sur le haut d'une fenêtre ou sur la barre des tâches (le bas de la zone de travail) ; lancé d'un
//! geste vif, il est projeté et rebondit sur les bords de l'écran. Avec `walk`, posé, il se
//! promène de gauche à droite, avec des pauses, et fait demi-tour au bout de son appui. Dans ce
//! mode, l'avatar est petit (`SIZE`).
//!
//! Tout se fait en déplaçant la fenêtre, d'ici : Windows la bouge sans que la page soit redessinée,
//! ce qui coûte presque rien, contrairement aux animations de la page (chaque image de la fenêtre
//! transparente coûte cher en processeur). La
//! page ne fait que le pas de la marche (`gravity`, `walk` : le sens), à faible cadence.
//!
//! Les fenêtres où se poser sont connues sous Windows et macOS (`tops`) ; ailleurs, seulement la
//! barre. Une fenêtre qui bouge emporte l'avatar posé dessus ; fermée, réduite ou cachée par une
//! autre sous ses pieds, il retombe.
//!
//! Avec `teleport`, quand une autre fenêtre passe au premier plan, il s'y téléporte : il disparaît
//! (la page, événement `teleport`) et réapparaît posé sur son haut, s'il y a la place (voir `spot`).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewWindow};

/// Plus grand côté de l'avatar dans ce mode, en pixels CSS.
pub const SIZE: f32 = 96.0;

// Physique, en pixels CSS et secondes.
/// Pesanteur.
const GRAVITY: f64 = 2600.0;
/// Part de la vitesse gardée à chaque rebond sur un appui, et sur un bord de l'écran.
const BOUNCE: f64 = 0.42;
const WALL_BOUNCE: f64 = 0.5;
/// Plus lent que ça à l'arrivée, il ne rebondit plus : il est posé.
const MIN_BOUNCE: f64 = 150.0;
/// Vitesse horizontale gardée à chaque rebond (il glisse un peu moins à chaque fois).
const BOUNCE_SLIDE: f64 = 0.75;
/// Freinage d'une glissade, une fois posé.
const FRICTION: f64 = 1800.0;
/// Vitesse de lancer au plus.
const MAX_THROW: f64 = 3500.0;
/// Vitesse de la marche.
const WALK_SPEED: f64 = 40.0;
/// Durée d'une marche, puis d'une pause, au hasard entre ces bornes (millisecondes).
const WALK_MS: (u64, u64) = (5000, 14000);
const PAUSE_MS: (u64, u64) = (2000, 7000);
/// Ses pieds, en part de la hauteur du cadre de l'avatar depuis son haut : les dessins gardent
/// environ 5 % de marge (avatars/README.md).
const FEET: f64 = 0.97;
/// Le centre de l'avatar reste à cette part de sa taille des bouts de son appui (demi-tour).
const EDGE: f64 = 0.25;
/// Téléportation : la fenêtre bouge à ce moment de l'animation de la page (`teleport`, style.css),
/// quand l'avatar est invisible.
const WARP: Duration = Duration::from_millis(125);
/// Après un déplacement venu d'ailleurs (`move`, redimensionnement…), il attend que ça se calme.
const SETTLE: Duration = Duration::from_millis(400);
/// Les fenêtres où se poser sont relues au plus à ce rythme.
const TOPS_EVERY: Duration = Duration::from_millis(100);
/// Temps d'un pas de calcul quand il bouge, et quand il est posé, immobile.
const MOVING: Duration = Duration::from_millis(16);
const STILL: Duration = Duration::from_millis(120);

/// Réglages en cours (config.yaml, relus à chaud par `settings`), et retenue demandée par la page.
#[derive(Default)]
pub struct Gravity {
    pub on: AtomicBool,
    pub walk: AtomicBool,
    pub teleport: AtomicBool,
    /// La page le retient (menu ouvert, carte, curseur sur l'avatar, redimensionnement) : il ne
    /// marche pas, mais tombe encore.
    pub hold: AtomicBool,
}

/// Le mode est actif (la page en a besoin à son ouverture ; ensuite, l'événement `gravity`).
#[tauri::command]
pub fn gravity(gravity: State<Arc<Gravity>>) -> bool {
    gravity.on.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn gravity_hold(hold: bool, gravity: State<Arc<Gravity>>) {
    gravity.hold.store(hold, Ordering::Relaxed);
}

/// Un appui : le bas de la zone de travail, ou le haut d'une fenêtre.
#[derive(Clone, Copy, PartialEq)]
enum Support {
    Floor,
    Window(Top),
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Mode coupé : rien ne bouge d'ici.
    Off,
    /// Dans la main de l'utilisateur (glisser).
    Held,
    Air,
    Ground(Support),
}

/// Le haut d'une fenêtre, en pixels physiques ; `id` la suit d'une lecture à l'autre.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Top {
    pub id: isize,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

struct Body {
    phase: Phase,
    /// Position de la fenêtre (pixels physiques, avec les fractions) et vitesse (pixels physiques
    /// par seconde).
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    /// Positions qu'on vient de donner à la fenêtre : `set_position` arrive plus tard, et une
    /// autre position vue entre-temps n'est pas un déplacement venu d'ailleurs.
    ours: VecDeque<(i32, i32)>,
    settle_until: Option<Instant>,
    /// Derniers points du glisser, pour la vitesse du lancer.
    samples: VecDeque<(Instant, (i32, i32))>,
    tops: Vec<Top>,
    tops_at: Option<Instant>,
    /// Sens de la marche (-1 ou 1), marche en cours, et prochain changement (marche ↔ pause).
    dir: f64,
    walking: bool,
    switch_at: Instant,
    /// Ce que la page sait : mode actif, sens de la marche (0 : immobile).
    told: Option<(bool, i32)>,
    /// Fenêtre au premier plan vue au dernier pas (0 : aucune) ; `None` : pas encore vue.
    focus: Option<isize>,
    /// Téléportation en cours : quand bouger, où (centre de l'avatar) et sur quelle fenêtre.
    warp: Option<(Instant, f64, Top)>,
    /// Point le plus haut (y de la fenêtre) depuis qu'il est en l'air : la hauteur de la chute,
    /// publiée à l'arrivée (`avatar.landed`).
    highest: Option<f64>,
    seed: u64,
}

impl Body {
    fn new() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        Body {
            phase: Phase::Off,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            ours: VecDeque::new(),
            settle_until: None,
            samples: VecDeque::new(),
            tops: Vec::new(),
            tops_at: None,
            dir: 1.0,
            walking: false,
            switch_at: Instant::now(),
            told: None,
            focus: None,
            warp: None,
            highest: None,
            seed,
        }
    }

    /// Nombre au hasard dans [lo, hi] (xorshift : pas besoin de mieux).
    fn random(&mut self, (lo, hi): (u64, u64)) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        lo + self.seed % (hi - lo + 1)
    }
}

/// Lance la boucle du mode, pour toute la vie de l'appli ; mode coupé, elle dort.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let gravity = app.state::<Arc<Gravity>>().inner().clone();
        let mut body = Body::new();
        let mut last = Instant::now();
        loop {
            let now = Instant::now();
            let dt = now.duration_since(last).as_secs_f64().min(0.05);
            last = now;
            let wait = match app.get_webview_window("avatar") {
                Some(window) => step(&app, &window, &gravity, &mut body, dt),
                None => Duration::from_millis(500),
            };
            std::thread::sleep(wait);
        }
    });
}

/// Un pas de calcul ; renvoie le temps à attendre avant le suivant.
fn step<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>, gravity: &Gravity, body: &mut Body, dt: f64) -> Duration {
    if !gravity.on.load(Ordering::Relaxed) {
        body.phase = Phase::Off;
        body.focus = None;
        body.warp = None;
        tell(app, body, false, 0);
        return Duration::from_millis(300);
    }
    let (Ok(pos), Ok(size), Ok(k)) = (window.outer_position(), window.outer_size(), window.scale_factor()) else {
        return STILL;
    };
    let Some(area) = super::avatar_monitor(window).map(|m| m.work_area().clone()) else {
        return STILL;
    };
    let side = window.state::<super::Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size as f64 * k);
    let off = ((size.width as f64 - side) / 2.0, (size.height as f64 - side) / 2.0);
    let (al, at) = (area.position.x as f64, area.position.y as f64);
    let (ar, ab) = (al + area.size.width as f64, at + area.size.height as f64);
    let now = Instant::now();
    let here = (pos.x, pos.y);

    // Dans la main : on retient ses derniers points pour le lancer.
    if window.state::<super::Drag>().0.load(Ordering::Relaxed) {
        body.phase = Phase::Held;
        body.samples.push_back((now, here));
        while body.samples.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_millis(150)) {
            body.samples.pop_front();
        }
        body.ours.clear();
        body.warp = None;
        tell(app, body, true, 0);
        return MOVING;
    }
    if body.phase == Phase::Held {
        // Lâché : la vitesse des 100 dernières millisecondes du glisser.
        let (vx, vy) = match body.samples.iter().find(|(t, _)| now.duration_since(*t) <= Duration::from_millis(100)) {
            Some((t, p)) if now.duration_since(*t).as_secs_f64() > 0.01 => {
                let s = now.duration_since(*t).as_secs_f64();
                ((here.0 - p.0) as f64 / s, (here.1 - p.1) as f64 / s)
            }
            _ => (0.0, 0.0),
        };
        let speed = vx.hypot(vy);
        let cap = if speed > MAX_THROW * k { MAX_THROW * k / speed } else { 1.0 };
        (body.vx, body.vy) = (vx * cap, vy * cap);
        body.samples.clear();
        body.phase = Phase::Air;
        (body.x, body.y) = (here.0 as f64, here.1 as f64);
    }
    if body.phase == Phase::Off {
        body.phase = Phase::Air;
        (body.x, body.y, body.vx, body.vy) = (here.0 as f64, here.1 as f64, 0.0, 0.0);
    }
    // Déplacé d'ailleurs (`move`, redimensionnement, autre écran…) : il repart de là, une fois le
    // déplacement fini. À moins d'un point près : macOS place la fenêtre en points, et arrondit
    // une position impaire en pixels physiques sur un écran Retina ; sans cette marge, chaque pas
    // de la chute passerait pour un déplacement venu d'ailleurs (vitesse perdue, `SETTLE`).
    let slack = k.ceil() as i32 - 1;
    let near = |(x, y): (i32, i32)| (here.0 - x).abs() <= slack && (here.1 - y).abs() <= slack;
    if !near((body.x.round() as i32, body.y.round() as i32)) && !body.ours.iter().any(|&p| near(p)) {
        body.settle_until = Some(now + SETTLE);
        body.ours.clear();
        (body.x, body.y, body.vx, body.vy) = (here.0 as f64, here.1 as f64, 0.0, 0.0);
        body.phase = Phase::Air;
    }
    if body.settle_until.is_some_and(|t| now < t) {
        tell(app, body, true, 0);
        return Duration::from_millis(50);
    }
    body.settle_until = None;

    if body.tops_at.is_none_or(|t| now.duration_since(t) >= TOPS_EVERY) {
        body.tops = tops(k);
        body.tops_at = Some(now);
    }
    let feet = |y: f64| y + off.1 + side * FEET;
    let center = |x: f64| x + off.0 + side / 2.0;
    let mut walking = 0;

    // Téléportation : une autre fenêtre au premier plan. La page fait disparaître l'avatar, il
    // bouge pendant qu'il est invisible, puis il réapparaît, posé sur elle (`Ground` la suit).
    let focus = foreground(k);
    let changed = body.focus.is_some_and(|f| f != focus);
    body.focus = Some(focus);
    if changed && focus != 0 && gravity.teleport.load(Ordering::Relaxed) && !gravity.hold.load(Ordering::Relaxed) {
        let on_it = matches!(body.phase, Phase::Ground(Support::Window(t)) if t.id == focus);
        body.tops = tops(k);
        body.tops_at = Some(now);
        if let Some(i) = body.tops.iter().position(|t| t.id == focus).filter(|_| !on_it) {
            if let Some(cx) = spot(&body.tops, i, center(body.x), side, (al, at, ar, ab)) {
                body.warp = Some((now + WARP, cx, body.tops[i]));
                let _ = app.emit("teleport", ());
            }
        }
    }
    if let Some((when, cx, t)) = body.warp {
        if now < when {
            tell(app, body, true, 0);
            return when - now;
        }
        body.warp = None;
        body.x = cx - off.0 - side / 2.0;
        body.y = t.top as f64 - off.1 - side * FEET;
        (body.vx, body.vy) = (0.0, 0.0);
        body.phase = Phase::Ground(Support::Window(t));
        body.walking = false;
        body.switch_at = now + Duration::from_millis(body.random((800, 2500)));
    }

    match body.phase {
        Phase::Air => {
            body.highest = Some(body.highest.map_or(body.y, |h| h.min(body.y)));
            body.vy += GRAVITY * k * dt;
            let (mut nx, mut ny) = (body.x + body.vx * dt, body.y + body.vy * dt);
            // Bords de l'écran (zone de travail) : il rebondit.
            if nx + off.0 < al {
                nx = al - off.0;
                body.vx = body.vx.abs() * WALL_BOUNCE;
            } else if nx + off.0 + side > ar {
                nx = ar - side - off.0;
                body.vx = -body.vx.abs() * WALL_BOUNCE;
            }
            if ny + off.1 < at && body.vy < 0.0 {
                ny = at - off.1;
                body.vy = 0.0;
            }
            if body.vy >= 0.0 {
                let (from, to) = (feet(body.y), feet(ny));
                // Le premier appui croisé en descendant, sous son centre ; la barre au pire.
                let cx = center(nx);
                let mut landing = (to >= ab).then_some((ab, Support::Floor));
                for (i, t) in body.tops.iter().enumerate() {
                    let y = t.top as f64;
                    if y >= from - 1.0 && y <= to && y < ab && visible(&body.tops[..i], t, cx) && landing.is_none_or(|(best, _)| y < best) {
                        landing = Some((y, Support::Window(*t)));
                    }
                }
                if let Some((y, support)) = landing {
                    ny = y - off.1 - side * FEET;
                    if body.vy > MIN_BOUNCE * k {
                        body.vy = -body.vy * BOUNCE;
                        body.vx *= BOUNCE_SLIDE;
                    } else {
                        body.vy = 0.0;
                        body.phase = Phase::Ground(support);
                        body.walking = false;
                        // Posé : la hauteur de la chute en pixels CSS (comme la taille de l'avatar).
                        let fall = (ny - body.highest.take().unwrap_or(ny)).max(0.0) / k;
                        let on = if matches!(support, Support::Floor) { "taskbar" } else { "window" };
                        super::events::publish(app, "pooka", "avatar.landed", json!({ "on": on, "fall": fall.round() }));
                        body.switch_at = now + Duration::from_millis(body.random((800, 2500)));
                    }
                }
            }
            (body.x, body.y) = (nx, ny);
        }
        Phase::Ground(support) => {
            // L'appui d'aujourd'hui : la barre (la zone de travail a pu changer), ou la même
            // fenêtre, relue ; elle l'emporte si elle a bougé.
            let (top, left, right) = match support {
                Support::Floor => (ab, al, ar),
                Support::Window(old) => match body.tops.iter().position(|t| t.id == old.id) {
                    Some(i) => {
                        let t = body.tops[i];
                        body.x += (t.left - old.left) as f64;
                        if !visible(&body.tops[..i], &t, center(body.x)) {
                            body.phase = Phase::Air;
                            return finish(app, window, body, here, 0);
                        }
                        body.phase = Phase::Ground(Support::Window(t));
                        (t.top as f64, (t.left as f64).max(al), (t.right as f64).min(ar))
                    }
                    None => {
                        body.phase = Phase::Air;
                        return finish(app, window, body, here, 0);
                    }
                },
            };
            body.y = top - off.1 - side * FEET;
            // Glissade d'un lancer, freinée.
            if body.vx != 0.0 {
                let slow = FRICTION * k * dt;
                body.vx = if body.vx.abs() <= slow { 0.0 } else { body.vx - slow * body.vx.signum() };
                body.x += body.vx * dt;
            }
            // Marche, avec des pauses ; demi-tour au bout de l'appui.
            let (lo, hi) = (left + side * EDGE, right - side * EDGE);
            if gravity.walk.load(Ordering::Relaxed) && body.vx == 0.0 && hi > lo {
                if now >= body.switch_at {
                    body.walking = !body.walking;
                    let span = if body.walking { WALK_MS } else { PAUSE_MS };
                    body.switch_at = now + Duration::from_millis(body.random(span));
                    if body.walking && body.random((0, 2)) == 0 {
                        body.dir = -body.dir;
                    }
                }
                if body.walking && !gravity.hold.load(Ordering::Relaxed) {
                    let cx = center(body.x);
                    if (cx <= lo && body.dir < 0.0) || (cx >= hi && body.dir > 0.0) {
                        body.dir = -body.dir;
                    }
                    body.x += body.dir * WALK_SPEED * k * dt;
                    walking = body.dir as i32;
                }
            }
            // Plus d'appui sous lui (glissé au-delà du bout) : il tombe.
            let cx = center(body.x);
            if cx < left || cx > right {
                body.phase = Phase::Air;
            }
            // Bords de l'écran.
            body.x = body.x.clamp(al - off.0, ar - side - off.0);
        }
        Phase::Off | Phase::Held => {}
    }
    finish(app, window, body, here, walking)
}

/// Donne sa position à la fenêtre si elle change ; renvoie le temps avant le prochain pas.
fn finish<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>, body: &mut Body, here: (i32, i32), walking: i32) -> Duration {
    let to = (body.x.round() as i32, body.y.round() as i32);
    if to != here {
        let _ = window.set_position(tauri::PhysicalPosition::new(to.0, to.1));
        body.ours.push_back(to);
        if body.ours.len() > 8 {
            body.ours.pop_front();
        }
    }
    tell(app, body, true, walking);
    let still = matches!(body.phase, Phase::Ground(_)) && walking == 0 && body.vx == 0.0;
    if still {
        STILL
    } else {
        MOVING
    }
}

/// Dit à la page ce qui a changé : mode actif, sens de la marche (0 : immobile).
fn tell<R: Runtime>(app: &AppHandle<R>, body: &mut Body, on: bool, walking: i32) {
    if body.told != Some((on, walking)) {
        body.told = Some((on, walking));
        let _ = app.emit("gravity", json!({ "on": on, "walking": walking }));
    }
}

/// Où se poser sur le haut de `tops[i]`, pour une téléportation : le centre de l'avatar, le plus
/// près possible de `cx`, à un endroit où ce haut est visible sous ses deux pieds et son centre.
/// Rien s'il n'y a pas la place : haut sur un autre écran ou sous la barre, avatar coupé par le
/// haut de l'écran (fenêtre agrandie, plein écran), fenêtre trop étroite, haut caché.
/// `area` : la zone de travail de l'écran de l'avatar (gauche, haut, droite, bas).
fn spot(tops: &[Top], i: usize, cx: f64, side: f64, (al, at, ar, ab): (f64, f64, f64, f64)) -> Option<f64> {
    let t = &tops[i];
    let y = t.top as f64;
    if side <= 0.0 || y - side * FEET < at || y >= ab {
        return None;
    }
    let (lo, hi) = ((t.left as f64).max(al) + side * EDGE, (t.right as f64).min(ar) - side * EDGE);
    if hi < lo {
        return None;
    }
    let free = |x: f64| [x - side * EDGE, x, x + side * EDGE].iter().all(|&x| visible(&tops[..i], t, x));
    let step = side * EDGE;
    let n = ((hi - lo) / step).floor() as usize;
    std::iter::once(cx.clamp(lo, hi))
        .chain((0..=n).map(|k| lo + k as f64 * step))
        .chain(std::iter::once(hi))
        .filter(|&x| free(x))
        .min_by(|a, b| (a - cx).abs().total_cmp(&(b - cx).abs()))
}

/// La fenêtre au premier plan (0 : aucune).
#[cfg(windows)]
fn foreground(_k: f64) -> isize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}

/// macOS : la fenêtre la plus en avant de l'appli au premier plan (0 : aucune, ou Pooka). La liste
/// des fenêtres coûte ~1 ms : relue au plus au rythme de `TOPS_EVERY`, ou quand l'appli change.
#[cfg(target_os = "macos")]
fn foreground(k: f64) -> isize {
    static LAST: std::sync::Mutex<Option<(Instant, isize, isize)>> = std::sync::Mutex::new(None);
    // Hors du fil principal, sans réserve d'objets libérés : une par appel, pour ne rien y laisser.
    let pid = objc2::rc::autoreleasepool(|_| super::platform::foreground());
    if pid <= 0 || pid == std::process::id() as isize {
        return 0;
    }
    let mut last = LAST.lock().unwrap();
    if let Some((at, p, id)) = *last {
        if p == pid && at.elapsed() < TOPS_EVERY {
            return id;
        }
    }
    let id = mac::windows(k).into_iter().find(|(_, owner)| *owner as isize == pid).map_or(0, |(t, _)| t.id);
    *last = Some((Instant::now(), pid, id));
    id
}

/// Ailleurs : pas encore (pas de fenêtres où se poser non plus, voir `tops`).
#[cfg(not(any(windows, target_os = "macos")))]
fn foreground(_k: f64) -> isize {
    0
}

/// Le haut de `t` est visible au-dessus de `x` : aucune fenêtre placée devant (`above`, plus
/// haut dans l'ordre d'empilement) ne le couvre à cet endroit.
fn visible(above: &[Top], t: &Top, x: f64) -> bool {
    let (x, y) = (x.round() as i32, t.top);
    x >= t.left && x < t.right && !above.iter().any(|a| x >= a.left && x < a.right && y >= a.top && y < a.bottom)
}

/// Fenêtres où se poser, de la plus en avant à la plus en arrière : celles de la barre des tâches
/// et d'Alt+Tab (visibles, ni réduites, ni masquées par le système, ni outils), hors Pooka,
/// bureau et barre ; leur cadre visible, sans l'ombre.
#[cfg(windows)]
pub fn tops(_k: f64) -> Vec<Top> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list as *mut Vec<Top>);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return 1;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let owned = !GetWindow(hwnd, GW_OWNER).is_null();
        if ex & WS_EX_APPWINDOW == 0 && (ex & WS_EX_TOOLWINDOW != 0 || owned) || ex & WS_EX_TRANSPARENT != 0 {
            return 1;
        }
        let mut cloaked = 0u32;
        let size = std::mem::size_of::<u32>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, size) == 0 && cloaked != 0 {
            return 1;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return 1;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let size = std::mem::size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as *mut _, size) != 0 {
            GetWindowRect(hwnd, &mut r);
        }
        if r.right - r.left > 0 && r.bottom - r.top > 0 {
            list.push(Top { id: hwnd as isize, left: r.left, top: r.top, right: r.right, bottom: r.bottom });
        }
        1
    }

    let mut list: Vec<Top> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut list as *mut Vec<Top> as LPARAM) };
    list
}

/// macOS : les fenêtres ordinaires à l'écran (voir `mac::windows`). `k` : échelle de l'avatar.
#[cfg(target_os = "macos")]
pub fn tops(k: f64) -> Vec<Top> {
    mac::windows(k).into_iter().map(|(t, _)| t).collect()
}

/// Ailleurs : pas de fenêtres où se poser ; seulement la barre.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn tops(_k: f64) -> Vec<Top> {
    Vec::new()
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Top;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }
    const ON_SCREEN_ONLY: u32 = 1 << 0;
    const EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;

    /// Plus petit qu'un de ces côtés (points), ce n'est pas une fenêtre où se poser (bulles, menus
    /// d'extras…).
    const MIN_SIDE: f64 = 40.0;

    /// Fenêtres ordinaires à l'écran (niveau 0 : ni Dock, ni barre des menus, ni panneaux
    /// flottants), visibles, hors Pooka, de la plus en avant à la plus en arrière, avec le numéro
    /// du processus qui les possède. Leur cadre, de points en pixels physiques par `k` : tao
    /// compte de même, depuis le coin haut gauche de l'écran principal. L'identifiant est le
    /// numéro de fenêtre de macOS. Lire ces informations ne demande aucune permission (les titres,
    /// si, et on n'en a pas besoin).
    pub fn windows(k: f64) -> Vec<(Top, i32)> {
        objc2::rc::autoreleasepool(|_| unsafe {
            let list = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP_ELEMENTS, 0);
            if list.is_null() {
                return Vec::new();
            }
            let array = &*(list as *const AnyObject);
            let key = |name: &str| NSString::from_str(name);
            let (k_layer, k_pid, k_number, k_alpha, k_bounds) =
                (key("kCGWindowLayer"), key("kCGWindowOwnerPID"), key("kCGWindowNumber"), key("kCGWindowAlpha"), key("kCGWindowBounds"));
            let (k_x, k_y, k_w, k_h) = (key("X"), key("Y"), key("Width"), key("Height"));
            let number = |dict: &AnyObject, key: &NSString| -> Option<f64> {
                let value: *mut AnyObject = msg_send![dict, objectForKey: key];
                (!value.is_null()).then(|| msg_send![&*value, doubleValue])
            };
            let own = std::process::id() as f64;
            let count: usize = msg_send![array, count];
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let dict: *mut AnyObject = msg_send![array, objectAtIndex: i];
                let Some(dict) = dict.as_ref() else { continue };
                if number(dict, &k_layer) != Some(0.0) || number(dict, &k_alpha).is_some_and(|a| a <= 0.0) {
                    continue;
                }
                let (Some(pid), Some(id)) = (number(dict, &k_pid), number(dict, &k_number)) else { continue };
                if pid == own {
                    continue;
                }
                let bounds: *mut AnyObject = msg_send![dict, objectForKey: &*k_bounds];
                let Some(bounds) = bounds.as_ref() else { continue };
                let (Some(x), Some(y), Some(w), Some(h)) = (number(bounds, &k_x), number(bounds, &k_y), number(bounds, &k_w), number(bounds, &k_h)) else {
                    continue;
                };
                if w < MIN_SIDE || h < MIN_SIDE {
                    continue;
                }
                let px = |v: f64| (v * k).round() as i32;
                out.push((Top { id: id as isize, left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) }, pid as i32));
            }
            CFRelease(list);
            out
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(id: isize, left: i32, top: i32, right: i32, bottom: i32) -> Top {
        Top { id, left, top, right, bottom }
    }

    #[test]
    fn haut_de_fenetre_cache_par_une_autre() {
        let back = top(2, 0, 500, 1000, 900);
        let front = top(1, 400, 300, 700, 800);
        // Devant, au-dessus de x = 500 : le haut de la fenêtre de derrière est caché.
        assert!(!visible(&[front], &back, 500.0));
        assert!(visible(&[front], &back, 200.0));
        assert!(visible(&[front], &back, 800.0));
        // Hors de la fenêtre elle-même.
        assert!(!visible(&[], &back, 1200.0));
    }

    #[test]
    fn place_pour_la_teleportation() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        // Au plus près de son centre actuel, dans la fenêtre.
        let tops = [top(1, 500, 400, 1200, 900)];
        assert_eq!(spot(&tops, 0, 800.0, 96.0, area), Some(800.0));
        assert_eq!(spot(&tops, 0, 100.0, 96.0, area), Some(524.0));
        // Pas la place au-dessus : fenêtre agrandie, ou haut trop près du haut de l'écran.
        assert_eq!(spot(&[top(1, 0, 0, 1920, 1040)], 0, 800.0, 96.0, area), None);
        assert_eq!(spot(&[top(1, 500, 50, 1200, 900)], 0, 800.0, 96.0, area), None);
        // Sur un autre écran, ou trop étroite.
        assert_eq!(spot(&[top(1, 2000, 400, 2600, 900)], 0, 800.0, 96.0, area), None);
        assert_eq!(spot(&[top(1, 500, 400, 530, 900)], 0, 800.0, 96.0, area), None);
        // Haut caché à cet endroit par une fenêtre devant : à côté, là où il se voit.
        let tops = [top(2, 700, 300, 1000, 800), top(1, 500, 400, 1200, 900)];
        let x = spot(&tops, 1, 800.0, 96.0, area).unwrap();
        assert!(x - 24.0 >= 1000.0 || x + 24.0 < 700.0, "{x}");
        // Entièrement caché : nulle part.
        let tops = [top(2, 0, 0, 1920, 1040), top(1, 500, 400, 1200, 900)];
        assert_eq!(spot(&tops, 1, 800.0, 96.0, area), None);
    }
}

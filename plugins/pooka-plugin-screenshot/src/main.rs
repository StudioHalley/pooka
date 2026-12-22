//! Plugin Pooka : captures d'écran depuis le menu de l'avatar (crate `xcap` : Windows, macOS,
//! Linux).
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il ajoute au
//! menu de l'avatar :
//! - « Capture d'écran » : chaque écran est enregistré en PNG (le principal d'abord) ;
//! - « Capture d'écran - fenêtre » : la fenêtre au premier plan, seule, même cachée en partie
//!   (voir `front_window`) ;
//! - « Capture d'écran - sélection » : on encadre une zone à la souris (voir `region`).
//! - « Enregistrer l'écran » (celui de la souris) et « Enregistrer l'écran - sélection » : en
//!   vidéo, sous Windows, si Pooka a trouvé ffmpeg (voir `record`). Le menu et une carte arrêtent
//!   l'enregistrement.
//! Une carte montre ensuite la capture, avec Annoter, Ouvrir, Dossier et Copier. « Annoter » ouvre
//! l'éditeur des captures (`pooka-annotate`, exe livré à côté du plugin) ; chaque image qu'il
//! enregistre devient la dernière capture, montrée sur la carte. « Annoter » est aussi proposé pour
//! une image PNG ou JPEG déposée sur l'avatar (`notifications/pooka/files`, outil `pooka_files`).
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   dir           dossier des captures (facultatif ; relatif : à côté de config.yaml). Par
//!                 défaut, `captures` à côté de config.yaml (`%APPDATA%\pooka\captures` sous
//!                 Windows).
//!   print_screen  la touche Impr. écran, depuis n'importe quelle appli : `off` (rien, par
//!                 défaut), `capture` (« Capture d'écran »), `window` (« Capture d'écran -
//!                 fenêtre ») ou `region` (« Capture d'écran - sélection »). Sous Windows 11, l'outil Capture de Windows la garde : une carte
//!                 propose de la lui retirer, et elle lui est rendue avec `off` (voir `snipping`).
//!                 Pas sous macOS, sans touche Impr. écran.

#[cfg(windows)]
mod record;
mod region;
#[cfg(windows)]
mod snipping;

use std::io::{BufRead, BufReader, Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use pooka_i18n::t;
use serde_json::{json, Value};
use xcap::image::{imageops, DynamicImage, ImageFormat, RgbaImage};
use winit::event_loop::{EventLoop, EventLoopProxy};
use xcap::Monitor;

/// Carte de la dernière capture, remplacée à chaque capture.
const CARD: &str = "last";
/// Carte de l'enregistrement en cours.
#[cfg(windows)]
const RECORDING_CARD: &str = "recording";
/// Carte qui propose de retirer la touche Impr. écran à l'outil Capture de Windows.
#[cfg(windows)]
const PRINT_SCREEN_CARD: &str = "print-screen";
/// Touche réservée pour le réglage `print_screen`.
const PRINT_SCREEN: &str = "PrintScreen";
/// Windows prend le changement de son réglage en compte en moins d'une demi-seconde.
#[cfg(windows)]
const WINDOWS_DELAY: Duration = Duration::from_secs(1);
/// Élément du menu appelé par la touche Impr. écran (`None` : aucun).
static PRINT_SCREEN_ITEM: Mutex<Option<&'static str>> = Mutex::new(None);
/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Le menu de l'avatar s'efface en fondu : on attend qu'il ait disparu de l'écran.
const MENU_FADE: Duration = Duration::from_millis(300);
/// La fenêtre de sélection aussi, avant d'enregistrer la zone.
#[cfg(windows)]
const OVERLAY_FADE: Duration = Duration::from_millis(150);
/// À l'arrêt de Pooka, temps laissé à ffmpeg pour finir la vidéo (Pooka tue le plugin après 2 s).
#[cfg(windows)]
const RECORD_GRACE: Duration = Duration::from_millis(1800);
/// Largeur de la vignette envoyée sur la carte.
const THUMB_WIDTH: u32 = 256;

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

/// Dossier des captures : `dir` des réglages, relatif au dossier de config.yaml.
fn captures_dir(settings: &Value) -> PathBuf {
    let base = dirs::config_dir().unwrap_or_default().join("pooka");
    match settings["dir"].as_str().map(str::trim) {
        Some(dir) if !dir.is_empty() => base.join(dir),
        _ => base.join("captures"),
    }
}

/// `nom.png`, ou `nom-2.png`… si une capture de la même seconde existe déjà.
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    path
}

/// Vignette en PNG, dans une URL `data:` que la webview affiche telle quelle.
fn thumbnail(img: &RgbaImage) -> Option<String> {
    let height = (img.height() as u64 * THUMB_WIDTH as u64 / img.width().max(1) as u64).max(1) as u32;
    let small = imageops::thumbnail(img, THUMB_WIDTH, height);
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(small).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).ok()?;
    Some(data_url(&png))
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

/// Fige chaque écran, le principal d'abord, une fois le menu disparu (`fade` : on vient du menu,
/// pas d'une touche).
fn freeze(fade: bool) -> Result<Vec<region::Frozen>, String> {
    if fade {
        std::thread::sleep(MENU_FADE);
    }
    let mut monitors = Monitor::all().map_err(|e| t!("no-screens", error = e.to_string()))?;
    monitors.sort_by_key(|m| !m.is_primary().unwrap_or(false));
    monitors
        .iter()
        .map(|m| {
            let image = m.capture_image().map_err(|e| t!("cannot-capture", error = e.to_string()))?;
            Ok(region::Frozen { x: m.x().unwrap_or(0), y: m.y().unwrap_or(0), image })
        })
        .collect()
}

/// Nom d'une capture : `capture-2026-10-22_22-36-27`.
fn stamp() -> String {
    chrono::Local::now().format("capture-%Y-%m-%d_%H-%M-%S").to_string()
}

/// Enregistre `img` dans `dir` sous le nom `stem` (sans écraser) ; renvoie son chemin.
fn save(dir: &Path, stem: &str, img: &RgbaImage) -> Result<PathBuf, String> {
    let failed = |p: &Path, e: String| t!("error-in", what = p.display().to_string(), error = e);
    std::fs::create_dir_all(dir).map_err(|e| failed(dir, e.to_string()))?;
    let path = free_path(dir, stem, "png");
    img.save(&path).map_err(|e| failed(&path, e.to_string()))?;
    Ok(path)
}

/// Capture chaque écran ; renvoie les fichiers enregistrés et la vignette du premier.
fn capture(dir: &Path, fade: bool) -> Result<(Vec<PathBuf>, Option<String>), String> {
    let screens = freeze(fade)?;
    let stamp = stamp();
    let mut files = Vec::new();
    for (i, screen) in screens.iter().enumerate() {
        let stem = if screens.len() > 1 { format!("{stamp}_ecran{}", i + 1) } else { stamp.clone() };
        files.push(save(dir, &stem, &screen.image)?);
    }
    Ok((files, screens.first().and_then(|s| thumbnail(&s.image))))
}

/// La fenêtre à capturer : celle du premier plan (le menu de l'avatar rend le clavier à l'appli
/// d'avant) ; sinon, la plus haute des fenêtres visibles. Jamais une fenêtre de Pooka (avatar,
/// menu, cartes, éditeur des captures).
fn front_window() -> Result<xcap::Window, String> {
    let all = xcap::Window::all().map_err(|e| t!("cannot-capture", error = e.to_string()))?;
    // Du haut vers le bas de la pile des fenêtres.
    let mut windows: Vec<xcap::Window> = all
        .into_iter()
        .filter(|w| {
            !w.app_name().unwrap_or_default().to_lowercase().starts_with("pooka")
                && !w.is_minimized().unwrap_or(true)
                && w.width().unwrap_or(0) > 1
                && w.height().unwrap_or(0) > 1
        })
        .collect();
    if windows.is_empty() {
        return Err(t!("no-window"));
    }
    let front = windows.iter().position(|w| w.is_focused().unwrap_or(false)).unwrap_or(0);
    Ok(windows.swap_remove(front))
}

/// Capture la fenêtre au premier plan (voir `front_window`), une fois le menu disparu ; renvoie
/// le fichier enregistré et sa vignette.
fn capture_window(dir: &Path, fade: bool) -> Result<(Vec<PathBuf>, Option<String>), String> {
    if fade {
        std::thread::sleep(MENU_FADE);
    }
    let image = front_window()?.capture_image().map_err(|e| t!("cannot-capture", error = e.to_string()))?;
    let path = save(dir, &format!("{}_fenetre", stamp()), &image)?;
    Ok((vec![path], thumbnail(&image)))
}

/// Ouvre la capture avec l'appli par défaut, ou montre-la dans son dossier (`reveal`).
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

/// Copie l'image dans le presse-papier. Sous Linux, il reste servi tant que le plugin tourne.
fn copy(path: &Path) -> Result<(), String> {
    let img = xcap::image::open(path).map_err(|e| t!("error-in", what = path.display().to_string(), error = e.to_string()))?.into_rgba8();
    let data = arboard::ImageData { width: img.width() as usize, height: img.height() as usize, bytes: img.into_raw().into() };
    arboard::Clipboard::new().and_then(|mut c| c.set_image(data)).map_err(|e| t!("clipboard-error", error = e.to_string()))
}

struct Plugin {
    dir: PathBuf,
    /// Fichiers de la dernière capture.
    last: Vec<PathBuf>,
    /// Une sélection de zone est possible (il y a un affichage).
    selectable: bool,
    #[cfg(windows)]
    ffmpeg: Option<PathBuf>,
    /// Enregistrement en cours.
    #[cfg(windows)]
    recording: Option<Arc<record::Session>>,
}

impl Plugin {
    /// Choix dans le menu de l'avatar, ou sans menu ouvert (`direct` : touche Impr. écran,
    /// double-clic sur l'avatar), donc sans attendre qu'il s'efface : `capture` (tous les
    /// écrans), `window` (la fenêtre au premier plan) ou `region` (une zone, choisie dans les
    /// fenêtres de `region`, qui rendent la main à `region_done`).
    fn menu(&mut self, item: &str, direct: bool, select: Option<&EventLoopProxy<region::Select>>) -> Result<String, String> {
        match item {
            "capture" => {
                let (files, thumb) = capture(&self.dir, !direct).inspect_err(|e| say(&t!("capture-failed", error = e.as_str()), Some("sad")))?;
                self.show(files, thumb)
            }
            "window" => {
                let (files, thumb) = capture_window(&self.dir, !direct).inspect_err(|e| say(&t!("capture-failed", error = e.as_str()), Some("sad")))?;
                self.show(files, thumb)
            }
            "region" => {
                let select = select.ok_or("sélection d'une zone impossible : pas d'affichage")?;
                let frozen = freeze(!direct).inspect_err(|e| say(&t!("capture-failed", error = e.as_str()), Some("sad")))?;
                select.send_event(region::Select(frozen, region::Purpose::Capture)).map_err(|_| "sélection d'une zone impossible")?;
                Ok("Sélection d'une zone…".into())
            }
            other => Err(format!("élément inconnu : {other}")),
        }
    }

    /// Zone choisie : enregistrée, puis montrée sur la carte.
    fn region_done(&mut self, zone: RgbaImage) {
        match save(&self.dir, &format!("{}_zone", stamp()), &zone) {
            Ok(path) => {
                let _ = self.show(vec![path], thumbnail(&zone));
            }
            Err(e) => say(&t!("capture-failed", error = e), Some("sad")),
        }
    }

    /// Éléments du menu de l'avatar ; pendant un enregistrement, l'arrêter prend la place de le
    /// lancer (même id : un raccourci sur « Enregistrer l'écran » fait les deux).
    fn send_menu(&self) {
        let mut items = vec![json!({ "id": "capture", "label": t!("menu-capture") }), json!({ "id": "window", "label": t!("menu-window") })];
        if self.selectable {
            items.push(json!({ "id": "region", "label": t!("menu-region") }));
        }
        #[cfg(windows)]
        if self.recording.is_some() {
            items.insert(0, json!({ "id": "record", "label": t!("menu-record-stop") }));
        } else if self.ffmpeg.is_some() {
            items.push(json!({ "id": "record", "label": t!("menu-record") }));
            if self.selectable {
                items.push(json!({ "id": "record-region", "label": t!("menu-record-region") }));
            }
        }
        notify("notifications/pooka/menu", json!({ "items": items }));
    }

    /// Carte de la dernière capture : `files`, avec la vignette du premier.
    fn show(&mut self, files: Vec<PathBuf>, thumb: Option<String>) -> Result<String, String> {
        let first = files.first().ok_or("aucun écran")?;
        let name = first.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let subtitle = if files.len() > 1 { t!("card-more-screens", name = name, count = files.len() - 1) } else { name };
        let card = json!({
            "id": CARD,
            "title": t!("card-title"),
            "subtitle": subtitle,
            "body": first.parent().unwrap_or(&self.dir).display().to_string(),
            "image": thumb,
            "actions": [
                { "id": "annotate", "label": t!("action-annotate"), "icon": "edit" },
                { "id": "open", "label": t!("action-open"), "icon": "open" },
                { "id": "folder", "label": t!("action-folder"), "icon": "folder" },
                { "id": "copy", "label": t!("action-copy"), "icon": "copy" },
            ],
        });
        notify("notifications/pooka/card", json!({ "card": card, "event": true }));
        let text = format!("{} capture(s) dans {}", files.len(), self.dir.display());
        self.last = files;
        Ok(text)
    }

    /// Carte d'une vidéo : la même que celle des captures, sans Annoter.
    #[cfg(windows)]
    fn show_video(&mut self, path: PathBuf, seconds: u64, thumb: Option<String>) {
        let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
        let size = if bytes < 1_000_000 { t!("size-kb", size = bytes.div_ceil(1000)) } else { t!("size-mb", size = (bytes + 500_000) / 1_000_000) };
        let card = json!({
            "id": CARD,
            "title": t!("record-done-title"),
            "subtitle": path.file_name().unwrap_or_default().to_string_lossy(),
            "body": t!("record-done-body", time = clock(seconds), size = size),
            "image": thumb,
            "actions": [
                { "id": "open", "label": t!("action-open"), "icon": "open" },
                { "id": "folder", "label": t!("action-folder"), "icon": "folder" },
                { "id": "copy", "label": t!("action-copy"), "icon": "copy" },
            ],
        });
        notify("notifications/pooka/card", json!({ "card": card, "event": true }));
        self.last = vec![path];
    }

    /// Clic sur un bouton de la carte.
    fn action(&self, action: &str) -> Result<String, String> {
        let first = self.last.first().ok_or("aucune capture")?;
        match action {
            "open" => open(first, false).map_err(|e| e.to_string())?,
            "folder" => open(first, true).map_err(|e| e.to_string())?,
            "copy" if first.extension().is_some_and(|e| e == "mp4") => {
                arboard::Clipboard::new()
                    .and_then(|mut c| c.set().file_list(&[first]))
                    .map_err(|e| t!("clipboard-error", error = e.to_string()))
                    .inspect_err(|e| say(&t!("copy-failed", error = e.as_str()), Some("sad")))?;
                say(&t!("record-copied"), Some("happy"));
                return Ok(format!("{} copié dans le presse-papier.", first.display()));
            }
            "copy" => {
                copy(first).inspect_err(|e| say(&t!("copy-failed", error = e.as_str()), Some("sad")))?;
                say(&t!("copied"), Some("happy"));
                return Ok(format!("{} copiée dans le presse-papier.", first.display()));
            }
            other => return Err(format!("action inconnue : {other}")),
        }
        Ok(format!("{} ouverte.", first.display()))
    }
}

/// « Enregistrer l'écran » (`record`, l'écran où est la souris) ou « - sélection »
/// (`record-region`, la zone est d'abord choisie dans les fenêtres de `region`) ; pendant un
/// enregistrement, les deux l'arrêtent.
#[cfg(windows)]
fn record_menu(plugin: &Arc<Mutex<Plugin>>, item: &str, direct: bool, select: Option<&EventLoopProxy<region::Select>>) -> Result<String, String> {
    if let Some(session) = &plugin.lock().unwrap().recording {
        session.stop();
        return Ok("Enregistrement arrêté.".into());
    }
    let failed = |e: &String| say(&t!("record-failed", error = e.as_str()), Some("sad"));
    if plugin.lock().unwrap().ffmpeg.is_none() {
        return Err(t!("record-no-ffmpeg")).inspect_err(failed);
    }
    if item == "record-region" {
        let select = select.ok_or("sélection d'une zone impossible : pas d'affichage")?;
        let frozen = freeze(!direct).inspect_err(failed)?;
        select.send_event(region::Select(frozen, region::Purpose::Record)).map_err(|_| "sélection d'une zone impossible")?;
        return Ok("Sélection d'une zone…".into());
    }
    let (x, y) = record::cursor();
    let area = Monitor::from_point(x, y)
        .and_then(|m| Ok(region::Area { x: m.x()?, y: m.y()?, width: m.width()?, height: m.height()? }))
        .map_err(|e| t!("no-screens", error = e.to_string()))
        .inspect_err(failed)?;
    record(plugin, area, "", if direct { Duration::ZERO } else { MENU_FADE });
    Ok("Enregistrement de l'écran.".into())
}

/// Enregistre `area` après `delay`, sur un fil à part, jusqu'à ce qu'on l'arrête ; la vidéo est
/// ensuite montrée sur la carte.
#[cfg(windows)]
fn record(plugin: &Arc<Mutex<Plugin>>, area: region::Area, suffix: &str, delay: Duration) {
    let session = Arc::new(record::Session::default());
    let (dir, ffmpeg) = {
        let mut p = plugin.lock().unwrap();
        let (None, Some(ffmpeg)) = (&p.recording, p.ffmpeg.clone()) else { return };
        p.recording = Some(session.clone());
        p.send_menu();
        (p.dir.clone(), ffmpeg)
    };
    let (plugin, suffix) = (plugin.clone(), suffix.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        let path = free_path(&dir, &format!("{}{suffix}", stamp()), "mp4");
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let done = std::fs::create_dir_all(&dir).map_err(|e| t!("error-in", what = dir.display().to_string(), error = e.to_string())).and_then(|_| {
            session.run(&ffmpeg, area, &path, |seconds| {
                let card = json!({
                    "id": RECORDING_CARD,
                    "title": t!("record-card-title", time = clock(seconds)),
                    "subtitle": name,
                    "display": "always",
                    "actions": [{ "id": "stop", "label": t!("action-stop") }],
                });
                notify("notifications/pooka/card", json!({ "card": card }));
            })
        });
        notify("notifications/pooka/card", json!({ "card": { "id": RECORDING_CARD, "remove": true } }));
        let thumb = matches!(done, Ok(Some(_))).then(|| record::frame(&ffmpeg, &path)).flatten().map(|png| data_url(&png));
        let mut p = plugin.lock().unwrap();
        p.recording = None;
        p.send_menu();
        match done {
            Ok(Some(seconds)) => p.show_video(path, seconds, thumb),
            Ok(None) => {}
            Err(e) => say(&t!("record-failed", error = e), Some("sad")),
        }
    });
}

/// Une durée : `0:07`, `12:30`, `1:02:03`.
#[cfg(windows)]
fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// « Annoter » : l'éditeur s'ouvre sur `image`, sinon sur la dernière capture (l'écran principal,
/// s'il y en a plusieurs). Il écrit le chemin de chaque image enregistrée sur sa sortie : elle
/// devient la dernière capture, montrée sur la carte. Il reçoit la langue de Pooka par
/// l'environnement.
fn annotate(plugin: &Arc<Mutex<Plugin>>, image: Option<PathBuf>) -> Result<String, String> {
    let image = image.or_else(|| plugin.lock().unwrap().last.first().cloned()).ok_or("aucune capture")?;
    let editor = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(format!("pooka-annotate{}", std::env::consts::EXE_SUFFIX));
    let mut child = std::process::Command::new(&editor)
        .arg(&image)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| t!("annotate-failed", error = t!("error-in", what = editor.display().to_string(), error = e.to_string())))
        .inspect_err(|e| say(e, Some("sad")))?;
    let saved = child.stdout.take().ok_or("sortie de l'éditeur indisponible")?;
    let plugin = plugin.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(saved).lines().map_while(Result::ok) {
            let path = PathBuf::from(line.trim());
            if let Ok(image) = xcap::image::open(&path) {
                let thumb = thumbnail(&image.into_rgba8());
                let _ = plugin.lock().unwrap().show(vec![path], thumb);
            }
        }
        let _ = child.wait();
    });
    Ok(format!("Éditeur ouvert sur {}.", image.display()))
}

/// Réserve la touche Impr. écran pour l'élément `item` (`None` : aucune). Sous Windows, si
/// l'outil Capture la garde, une carte propose de la lui retirer ; sans touche, elle lui est rendue
/// si Pooka la lui avait retirée.
fn print_screen(item: Option<&'static str>) {
    *PRINT_SCREEN_ITEM.lock().unwrap() = item;
    reserve_print_screen();
    #[cfg(windows)]
    match item {
        None => {
            if let Err(e) = snipping::give_back() {
                eprintln!("touche Impr. écran non rendue à Windows : {e}");
            }
        }
        Some(_) if snipping::windows_has_key() => {
            // La page de Pooka écoute les cartes une fois chargée.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(5));
                let card = json!({
                    "id": PRINT_SCREEN_CARD,
                    "title": t!("print-screen-card-title"),
                    "body": t!("print-screen-card-body"),
                    "actions": [
                        { "id": "take", "label": t!("print-screen-take") },
                        { "id": "keep", "label": t!("print-screen-keep") },
                    ],
                });
                notify("notifications/pooka/card", json!({ "card": card, "event": true }));
            });
        }
        Some(_) => {}
    }
}

/// Demande à Pooka la touche Impr. écran pour l'élément retenu (une liste vide la rend).
fn reserve_print_screen() {
    let item = *PRINT_SCREEN_ITEM.lock().unwrap();
    let items: Vec<Value> = item.map(|item| json!({ "keys": PRINT_SCREEN, "item": item })).into_iter().collect();
    notify("notifications/pooka/hotkeys", json!({ "items": items }));
}

/// Réponse à la carte de la touche Impr. écran : `take` la retire à l'outil Capture de Windows,
/// `keep` la lui laisse (le réglage revient à « Rien », pour ne plus demander).
#[cfg(windows)]
fn print_screen_answer(action: &str) -> Result<String, String> {
    notify("notifications/pooka/card", json!({ "card": { "id": PRINT_SCREEN_CARD, "remove": true } }));
    match action {
        "take" => {
            snipping::take().inspect_err(|e| say(&t!("print-screen-failed", error = e.as_str()), Some("sad")))?;
            say(&t!("print-screen-taken"), Some("happy"));
            // Réservée pendant que Windows la gardait, la touche reste muette : Pooka la réserve
            // de nouveau, une fois le changement pris en compte.
            std::thread::spawn(|| {
                std::thread::sleep(WINDOWS_DELAY);
                reserve_print_screen();
            });
            Ok("Touche Impr. écran retirée à l'outil Capture de Windows.".into())
        }
        "keep" => {
            notify("notifications/pooka/config_set", json!({ "key": "print_screen", "value": "off" }));
            print_screen(None);
            Ok("Touche Impr. écran laissée à Windows.".into())
        }
        other => Err(format!("action inconnue : {other}")),
    }
}

fn tool_result(done: Result<String, String>) -> Value {
    let (text, error) = match done {
        Ok(t) => (t, false),
        Err(t) => (t, true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": error })
}

/// Répond aux requêtes de Pooka jusqu'à la fermeture de l'entrée, puis quitte. `select` : la
/// sélection d'une zone, si l'affichage le permet.
fn serve(plugin: &Arc<Mutex<Plugin>>, select: Option<EventLoopProxy<region::Select>>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-screenshot", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [
                {
                    "name": "pooka_menu",
                    "description": "Choix d'un élément du menu de l'avatar.",
                    "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } },
                },
                {
                    "name": "pooka_files",
                    "description": "Action choisie pour une image déposée sur l'avatar (annotate).",
                    "inputSchema": { "type": "object", "properties": { "action": { "type": "string" }, "paths": { "type": "array", "items": { "type": "string" } } } },
                },
                {
                    "name": "pooka_action",
                    "description": "Clic sur un bouton de la carte de capture.",
                    "inputSchema": { "type": "object", "properties": { "card": { "type": "string" }, "action": { "type": "string" } } },
                },
            ] }),
            "tools/call" => {
                let args = &params["arguments"];
                let action = args["action"].as_str().unwrap_or_default();
                tool_result(match params["name"].as_str().unwrap_or_default() {
                    #[cfg(windows)]
                    "pooka_action" if args["card"] == PRINT_SCREEN_CARD => print_screen_answer(action),
                    #[cfg(windows)]
                    "pooka_action" if args["card"] == RECORDING_CARD => {
                        if let Some(session) = &plugin.lock().unwrap().recording {
                            session.stop();
                        }
                        Ok("Enregistrement arrêté.".into())
                    }
                    "pooka_action" if action == "annotate" => annotate(plugin, None),
                    // Une image déposée sur l'avatar.
                    "pooka_files" if action == "annotate" => {
                        let image = args["paths"].as_array().and_then(|p| p.first()).and_then(Value::as_str).map(PathBuf::from);
                        image.ok_or_else(|| "aucune image".to_string()).and_then(|i| annotate(plugin, Some(i)))
                    }
                    "pooka_menu" => {
                        // `hotkey` (touche Impr. écran) ou `gesture` (double-clic sur l'avatar) :
                        // aucun menu ouvert.
                        let flag = |key: &str| args[key].as_bool().unwrap_or(false);
                        let item = args["item"].as_str().unwrap_or_default();
                        let direct = flag("hotkey") || flag("gesture");
                        match item {
                            #[cfg(windows)]
                            "record" | "record-region" => record_menu(plugin, item, direct, select.as_ref()),
                            _ => plugin.lock().unwrap().menu(item, direct, select.as_ref()),
                        }
                    }
                    "pooka_action" => plugin.lock().unwrap().action(action),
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
    // Entrée fermée : Pooka s'est arrêté (le fil principal, lui, attend des sélections). Une vidéo
    // en cours est d'abord finie, pour qu'elle se lise.
    #[cfg(windows)]
    {
        let session = plugin.lock().unwrap().recording.clone();
        if let Some(session) = session {
            session.stop();
            let limit = std::time::Instant::now() + RECORD_GRACE;
            while plugin.lock().unwrap().recording.is_some() && std::time::Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    std::process::exit(0);
}

fn main() {
    // Réglages proposés au menu « Réglages » de pooka.
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    // Pas de touche Impr. écran sur un clavier de Mac : pas de réglage, et la touche reste libre.
    let mut setting_items = vec![json!({ "key": "dir", "label": t!("setting-dir"), "type": "text", "default": t!("setting-dir-default"), "help": t!("setting-dir-help") })];
    if !cfg!(target_os = "macos") {
        setting_items.push(json!({ "key": "print_screen", "label": t!("setting-print-screen"), "type": "choice", "default": "off", "help": t!("setting-print-screen-help"), "options": [
            { "value": "off", "label": t!("print-screen-off") },
            { "value": "capture", "label": t!("menu-capture") },
            { "value": "window", "label": t!("menu-window") },
            { "value": "region", "label": t!("menu-region") },
        ] }));
    }
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": setting_items }));
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    // Les fenêtres de la sélection vivent dans le fil principal (exigé sous macOS) : les requêtes de
    // Pooka sont lues à côté. Sans affichage (Linux sans X11), seule la capture entière reste.
    let event_loop = EventLoop::<region::Select>::with_user_event().build().inspect_err(|e| eprintln!("sélection d'une zone indisponible : {e}")).ok();
    let plugin = Plugin {
        dir: captures_dir(&settings),
        last: Vec::new(),
        selectable: event_loop.is_some(),
        #[cfg(windows)]
        ffmpeg: record::ffmpeg(),
        #[cfg(windows)]
        recording: None,
    };
    plugin.send_menu();
    let plugin = Arc::new(Mutex::new(plugin));
    // Relancé si le chemin de ffmpeg change : ses éléments de menu en dépendent.
    #[cfg(windows)]
    notify("notifications/pooka/uses", json!({ "tools": ["ffmpeg"] }));
    // Une image déposée sur l'avatar s'annote aussi (formats que l'éditeur sait lire).
    notify("notifications/pooka/files", json!({ "items": [
        { "id": "annotate", "label": t!("action-annotate"), "ext": ["png", "jpg", "jpeg"], "single": true },
    ] }));
    // Sans sélection possible, la touche fait une capture entière.
    print_screen(match settings["print_screen"].as_str() {
        _ if cfg!(target_os = "macos") => None,
        Some("region") if event_loop.is_some() => Some("region"),
        Some("window") => Some("window"),
        Some("capture" | "region") => Some("capture"),
        _ => None,
    });
    let Some(event_loop) = event_loop else { return serve(&plugin, None) };
    let proxy = event_loop.create_proxy();
    let reader = plugin.clone();
    std::thread::spawn(move || serve(&reader, Some(proxy)));
    let done: region::Done = Box::new(move |zone| match zone {
        #[cfg(windows)]
        Some(zone) if zone.purpose == region::Purpose::Record => record(&plugin, zone.area, "_zone", OVERLAY_FADE),
        Some(zone) => plugin.lock().unwrap().region_done(zone.image),
        None => {}
    });
    if let Err(e) = event_loop.run_app(&mut region::Overlay::new(done)) {
        eprintln!("sélection d'une zone : {e}");
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn durees() {
        assert_eq!([7, 750, 3723].map(super::clock), ["0:07", "12:30", "1:02:03"]);
    }

    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

//! Enregistrement de l'écran en vidéo (MP4, H.264), par ffmpeg : il capture l'écran lui-même,
//! curseur compris, et l'encode au fil de l'eau. Windows seulement pour l'instant.
//!
//! Plusieurs chaînes (`Chain`), de la plus légère à la plus sûre : l'image reste dans la carte
//! graphique (NVIDIA, AMD), sinon le processeur encode, sinon la capture passe par GDI (plus
//! lente, mais elle marche là où l'autre est refusée : bureau à distance, écran tourné). La première
//! qui donne une image est gardée ; les suivantes ne sont essayées que si elle échoue.
//!
//! ffmpeg s'arrête proprement par un `q` sur son entrée : tué, il laisserait un MP4 illisible. Il
//! est dans un « job » de Windows, fermé avec le plugin : jamais un enregistrement orphelin.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::region::Area;

const FPS: u32 = 30;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Largeur de l'image montrée sur la carte.
const THUMB_WIDTH: u32 = 256;
/// L'encodeur H.264 des cartes graphiques refuse plus petit (NVIDIA : 145×49) ou plus grand.
const GPU_MIN: (u32, u32) = (160, 64);
const GPU_MAX: u32 = 4096;

/// ffmpeg donné par Pooka (`POOKA_FFMPEG`, absente s'il est introuvable).
pub fn ffmpeg() -> Option<PathBuf> {
    std::env::var_os("POOKA_FFMPEG").map(PathBuf::from).filter(|p| p.is_file())
}

/// Position de la souris sur le bureau, en pixels physiques.
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Chain {
    Nvidia,
    Amd,
    Software,
    Gdi,
}

const CHAINS: [Chain; 4] = [Chain::Nvidia, Chain::Amd, Chain::Software, Chain::Gdi];
/// Première chaîne à essayer : celle qui a marché la dernière fois.
static FIRST: AtomicUsize = AtomicUsize::new(0);

/// Un écran pour `ddagrab` : sa carte graphique, son numéro sur celle-ci, et son coin sur le bureau.
#[derive(Clone, Copy, Debug)]
struct Output {
    adapter: u32,
    index: u32,
    x: i32,
    y: i32,
}

/// L'écran qui contient toute la zone ; `None` s'il est tourné (`ddagrab` donnerait l'image
/// couchée).
fn output(area: Area) -> Option<Output> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    for adapter in 0.. {
        let Ok(card) = (unsafe { factory.EnumAdapters1(adapter) }) else { break };
        for index in 0.. {
            let Ok(screen) = (unsafe { card.EnumOutputs(index) }) else { break };
            let Ok(desc) = (unsafe { screen.GetDesc() }) else { continue };
            let r = desc.DesktopCoordinates;
            let inside = area.x >= r.left && area.y >= r.top && area.x + area.width as i32 <= r.right && area.y + area.height as i32 <= r.bottom;
            if inside && desc.AttachedToDesktop.as_bool() {
                let upright = matches!(desc.Rotation, DXGI_MODE_ROTATION_IDENTITY | DXGI_MODE_ROTATION_UNSPECIFIED);
                return upright.then_some(Output { adapter, index, x: r.left, y: r.top });
            }
        }
    }
    None
}

/// Le H.264 courant (4:2:0) veut des dimensions paires.
fn even(area: Area) -> Area {
    Area { width: (area.width & !1).max(2), height: (area.height & !1).max(2), ..area }
}

/// Arguments de ffmpeg pour cette chaîne, sans le fichier ; `None` si elle ne convient pas à la zone.
fn arguments(chain: Chain, area: Area, output: Option<Output>) -> Option<Vec<String>> {
    let Area { x, y, width, height } = area;
    let gpu = matches!(chain, Chain::Nvidia | Chain::Amd);
    if gpu && (width < GPU_MIN.0 || height < GPU_MIN.1 || width > GPU_MAX || height > GPU_MAX) {
        return None;
    }
    // Couleurs de la vidéo HD (BT.709), écrites dans le fichier : fidèles dans tous les lecteurs.
    let convert = "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p";
    let mut args: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(|a| a.to_string()));
    if chain == Chain::Gdi {
        let (fps, x, y, size) = (FPS.to_string(), x.to_string(), y.to_string(), format!("{width}x{height}"));
        add(&["-f", "gdigrab", "-framerate", &fps, "-draw_mouse", "1", "-offset_x", &x, "-offset_y", &y, "-video_size", &size, "-i", "desktop", "-vf", convert]);
    } else {
        let o = output?;
        let grab = format!("ddagrab=output_idx={}:framerate={FPS}:draw_mouse=1:offset_x={}:offset_y={}:video_size={width}x{height}", o.index, x - o.x, y - o.y);
        let graph = if gpu { format!("{grab}[v]") } else { format!("{grab},hwdownload,format=bgra,{convert}[v]") };
        add(&["-init_hw_device", &format!("d3d11va=d:{}", o.adapter), "-filter_hw_device", "d", "-filter_complex", &graph, "-map", "[v]"]);
    }
    match chain {
        Chain::Nvidia => add(&["-c:v", "h264_nvenc", "-cq", "23"]),
        Chain::Amd => add(&["-c:v", "h264_amf", "-rc", "cqp", "-qp_i", "22", "-qp_p", "24"]),
        Chain::Software | Chain::Gdi => {
            add(&["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
        }
    }
    // Une image complète toutes les 3 s : on se déplace vite dans la vidéo.
    add(&["-g", &(FPS * 3).to_string()]);
    Some(args)
}

/// Un enregistrement en cours, qu'on arrête d'un autre fil.
#[derive(Default)]
pub struct Session {
    stdin: Mutex<Option<ChildStdin>>,
    stopping: AtomicBool,
}

impl Session {
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.quit();
    }

    fn quit(&self) {
        if let Some(stdin) = self.stdin.lock().unwrap().as_mut() {
            let _ = stdin.write_all(b"q").and_then(|_| stdin.flush());
        }
    }

    /// Enregistre `area` dans `path` jusqu'à `stop` ; `tick` reçoit la durée, en secondes, dès
    /// la première image puis environ chaque seconde. Rend la durée, ou `None` si c'est arrêté avant
    /// la première image (aucun fichier).
    pub fn run(&self, ffmpeg: &Path, area: Area, path: &Path, mut tick: impl FnMut(u64)) -> Result<Option<u64>, String> {
        let area = even(area);
        let output = output(area);
        let first = FIRST.load(Ordering::Relaxed);
        let mut error = String::new();
        for (i, chain) in CHAINS.iter().enumerate().skip(first) {
            let Some(args) = arguments(*chain, area, output) else { continue };
            if self.stopping.load(Ordering::SeqCst) {
                return Ok(None);
            }
            let (seconds, failure) = self.encode(ffmpeg, &args, path, &mut tick)?;
            if let Some(seconds) = seconds {
                // Une petite zone saute les cartes graphiques : ça ne dit rien d'elles.
                if CHAINS[first..i].iter().all(|c| arguments(*c, area, output).is_some()) {
                    FIRST.store(i, Ordering::Relaxed);
                }
                return Ok(Some(seconds));
            }
            let _ = std::fs::remove_file(path);
            eprintln!("enregistrement par {chain:?} : {failure}");
            error = failure;
        }
        if self.stopping.load(Ordering::SeqCst) {
            return Ok(None);
        }
        Err(error)
    }

    /// Lance ffmpeg et attend sa fin : la durée enregistrée (`None` : aucune image), et sa dernière
    /// erreur.
    fn encode(&self, ffmpeg: &Path, args: &[String], path: &Path, tick: &mut impl FnMut(u64)) -> Result<(Option<u64>, String), String> {
        let mut child = Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-stats_period", "0.5", "-n"])
            .args(args)
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("{} : {e}", ffmpeg.display()))?;
        tie(&child);
        *self.stdin.lock().unwrap() = child.stdin.take();
        // `stop` venu pendant le lancement : il n'avait pas d'entrée où écrire.
        if self.stopping.load(Ordering::SeqCst) {
            self.quit();
        }
        let mut stderr = child.stderr.take();
        let errors = std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(e) = stderr.as_mut() {
                let _ = e.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).trim().to_string()
        });
        let (mut frames, mut shown, mut micros) = (0u64, None, 0u64);
        for line in child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key {
                "frame" => frames = value.trim().parse().unwrap_or(frames),
                "out_time_us" => micros = value.trim().parse().unwrap_or(micros),
                // Fin d'un relevé.
                "progress" if frames > 0 && value == "continue" && shown != Some(micros / 1_000_000) => {
                    shown = Some(micros / 1_000_000);
                    tick(micros / 1_000_000);
                }
                _ => {}
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        *self.stdin.lock().unwrap() = None;
        let errors = errors.join().unwrap_or_default();
        if !errors.is_empty() {
            eprintln!("ffmpeg : {errors}");
        }
        // Interrompu en route (écran débranché, disque plein…), ce qui précède est gardé s'il se lit.
        let kept = frames > 0 && (status.success() || frame(ffmpeg, path).is_some());
        let failure = errors.lines().next().map_or_else(|| status.to_string(), String::from);
        Ok((kept.then_some(micros / 1_000_000), failure))
    }
}

/// Première image de la vidéo, en PNG, pour la carte.
pub fn frame(ffmpeg: &Path, video: &Path) -> Option<Vec<u8>> {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-vf", &format!("scale={THUMB_WIDTH}:-2"), "-f", "image2pipe", "-c:v", "png", "pipe:1"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

/// Attache ffmpeg au plugin : Windows le ferme avec lui, même tué.
fn tie(child: &Child) {
    static JOB: OnceLock<Option<usize>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32).ok()?;
        Some(job.0 as usize)
    });
    let tied = job.is_some_and(|job| unsafe { AssignProcessToJobObject(HANDLE(job as *mut _), HANDLE(child.as_raw_handle())) }.is_ok());
    if !tied {
        eprintln!("ffmpeg non attaché au plugin");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area { x: 2000, y: 50, width: 801, height: 601 };
    const SCREEN: Option<Output> = Some(Output { adapter: 1, index: 0, x: 1920, y: 0 });

    #[test]
    fn dimensions_paires() {
        assert_eq!(even(AREA), Area { x: 2000, y: 50, width: 800, height: 600 });
        assert_eq!(even(Area { x: 0, y: 0, width: 1, height: 1 }), Area { x: 0, y: 0, width: 2, height: 2 });
    }

    #[test]
    fn position_dans_l_ecran_ou_sur_le_bureau() {
        // `ddagrab` compte depuis le coin de l'écran, GDI depuis celui du bureau.
        let args = arguments(Chain::Nvidia, even(AREA), SCREEN).unwrap().join(" ");
        assert!(args.contains("d3d11va=d:1") && args.contains("offset_x=80:offset_y=50:video_size=800x600[v]"), "{args}");
        let args = arguments(Chain::Gdi, even(AREA), None).unwrap().join(" ");
        assert!(args.contains("-offset_x 2000 -offset_y 50 -video_size 800x600"), "{args}");
    }

    #[test]
    fn chaines_qui_ne_conviennent_pas() {
        let small = Area { width: 100, height: 40, ..AREA };
        assert_eq!(arguments(Chain::Nvidia, small, SCREEN), None);
        assert!(arguments(Chain::Software, small, SCREEN).is_some());
        // Écran tourné ou introuvable : GDI seulement.
        assert_eq!(arguments(Chain::Software, AREA, None), None);
    }
}

//! Vidéos déposées, par ffmpeg (`POOKA_FFMPEG`, donné par Pooka ; sans lui, rien n'est proposé) :
//! - `mp4` : en MP4 (H.264, AAC), lu partout ; sans réencoder quand le contenu l'est déjà ;
//! - `shrink` : plus légère, le petit côté à 720 au plus (`nom-720p.mp4`) ;
//! - `audio` : le son seul, en MP3 ;
//! - `gif` : GIF animé, 12 images/s, 640 de large au plus, pour `GIF_MAX` secondes au plus ;
//! - `cut` : un extrait, de `début` à `fin` (`nom-0m10s-0m25s.mp4`), réencodé pour tomber juste.
//!
//! Un fichier raté ou annulé est effacé. Chaque travail a sa carte de progression, avec Annuler ; à
//! l'arrêt du plugin, ceux en cours sont abandonnés (`stop_all`).

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pooka_i18n::t;

use super::{beside, free_path, stem};

/// Vidéos acceptées ; `mp4` n'a pas à être converti.
pub const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "mts", "m2ts", "3gp"];
/// Ce qui se convertit en MP4 : les autres vidéos, et un GIF animé.
pub const TO_MP4: &[&str] = &["mkv", "mov", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "mts", "m2ts", "3gp", "gif"];
/// Durée la plus longue d'un GIF, en secondes : au-delà il serait énorme, et sa palette tiendrait
/// trop de mémoire.
const GIF_MAX: f64 = 30.0;
/// Pas des curseurs d'un extrait, et durée sous laquelle ils n'ont pas de sens, en secondes.
pub const STEP: f64 = 0.1;
pub const SHORTEST: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    Mp4,
    Shrink,
    Audio,
    Gif,
    /// Début et fin, en secondes.
    Cut(f64, f64),
}

/// ffmpeg donné par Pooka.
pub fn ffmpeg() -> Option<PathBuf> {
    std::env::var_os("POOKA_FFMPEG").map(PathBuf::from).filter(|p| p.is_file())
}

/// L'erreur, avec le nom du fichier seulement : elle est dite dans une bulle.
pub fn failed(what: &Path, error: impl ToString) -> String {
    t!("error-in", what = what.file_name().unwrap_or(what.as_os_str()).to_string_lossy(), error = error.to_string())
}

fn command(ffmpeg: &Path) -> Command {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW, et BELOW_NORMAL_PRIORITY_CLASS : l'ordinateur reste fluide.
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    cmd
}

/// Ce qu'on sait d'un fichier.
#[derive(Debug, Default, PartialEq)]
pub struct Info {
    /// Durée en secondes (0 : inconnue).
    pub seconds: f64,
    pub video: bool,
    pub audio: bool,
    /// Déjà en H.264 et AAC : il suffit de changer de conteneur.
    copyable: bool,
}

pub fn probe(ffmpeg: &Path, path: &Path) -> Result<Info, String> {
    // Sans sortie demandée, ffmpeg décrit le fichier puis s'arrête en erreur : c'est voulu.
    let out = command(ffmpeg).arg("-i").arg(path).output().map_err(|e| failed(ffmpeg, e))?;
    Ok(info(&String::from_utf8_lossy(&out.stderr)))
}

fn info(text: &str) -> Info {
    let seconds = text.lines().find_map(|l| l.trim().strip_prefix("Duration: ")).and_then(|l| l.split(',').next()).and_then(seconds).unwrap_or(0.0);
    // La première piste de chaque sorte, celle que `-map` prend ; une pochette n'est pas une vidéo.
    let stream = |kind: &str| text.lines().filter(|l| l.contains("Stream #") && !l.contains("(attached pic)")).find_map(|l| l.split_once(kind)).map(|(_, r)| r);
    let (video, audio) = (stream(" Video: "), stream(" Audio: "));
    Info {
        seconds,
        video: video.is_some(),
        audio: audio.is_some(),
        copyable: video.is_some_and(|v| v.starts_with("h264") && v.contains(" yuv420p")) && audio.is_none_or(|a| a.starts_with("aac")),
    }
}

/// `83`, `1:23`, `0:01:23.5` : en secondes.
pub fn seconds(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    parts.iter().enumerate().try_fold(0.0, |total, (i, part)| {
        let valid = !part.is_empty() && part.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
        let value: f64 = part.replace(',', ".").parse().ok().filter(|_| valid)?;
        (i == 0 || value < 60.0).then_some(total * 60.0 + value)
    })
}

/// `0:10 - 0:25` : début et fin d'un extrait ; sans début, depuis le début ; sans fin, jusqu'à la fin.
/// `total` : la durée de la vidéo (0 : inconnue).
pub fn range(text: &str, total: f64) -> Option<(f64, f64)> {
    let (from, to) = text.split_once(['-', '–', '—', '→'])?;
    let (from, to) = (from.trim(), to.trim());
    let start = if from.is_empty() { 0.0 } else { seconds(from)? };
    let end = if to.is_empty() { total } else { seconds(to)? };
    let end = if total > 0.0 { end.min(total) } else { end };
    (!(from.is_empty() && to.is_empty()) && end > start).then_some((start, end))
}

/// Extrait choisi par les curseurs. Au bout, il va jusqu'à la dernière image : les curseurs
/// avancent par pas, la vidéo finit rarement dessus.
pub fn between(start: f64, end: f64, total: f64) -> Option<(f64, f64)> {
    let end = if end > last_step(total) - STEP / 2.0 { total } else { end };
    (start >= 0.0 && end > start).then_some((start, end))
}

/// Dernière position des curseurs : le pas juste avant la fin.
pub fn last_step(total: f64) -> f64 {
    // Divisé, pas multiplié par 0,1 : 51 × 0,1 donne 5,1000000000000005.
    let steps = (1.0 / STEP).round();
    (total * steps).floor() / steps
}

/// La même dans un nom de fichier : `0m07s`, `1h02m03s`, `0m07.5s`.
fn mark(seconds: f64) -> String {
    let tenths = (seconds * 10.0).round() as u64;
    let (h, m, s, t) = (tenths / 36_000, tenths / 600 % 60, tenths / 10 % 60, tenths % 10);
    let hours = if h > 0 { format!("{h}h{m:02}m") } else { format!("{m}m") };
    if t > 0 { format!("{hours}{s:02}.{t}s") } else { format!("{hours}{s:02}s") }
}

/// Un travail en cours, qu'on peut annuler d'un autre fil.
#[derive(Default)]
pub struct Job {
    pub id: String,
    cancelled: AtomicBool,
    child: Mutex<Option<Child>>,
}

static JOBS: Mutex<Vec<Arc<Job>>> = Mutex::new(Vec::new());

impl Job {
    pub fn start() -> Arc<Job> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let job = Arc::new(Job { id: format!("media-{}", NEXT.fetch_add(1, Ordering::Relaxed)), ..Default::default() });
        JOBS.lock().unwrap().push(job.clone());
        job
    }

    pub fn end(&self) {
        JOBS.lock().unwrap().retain(|j| j.id != self.id);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }
}

/// Annule le travail de la carte `id` ; `false` si ce n'est pas l'une des siennes.
pub fn cancel(id: &str) -> bool {
    let job = JOBS.lock().unwrap().iter().find(|j| j.id == id).cloned();
    job.inspect(|j| j.cancel()).is_some()
}

/// Le plugin s'arrête : tout est annulé, et chaque travail a le temps d'effacer son fichier.
pub fn stop_all() {
    let jobs = JOBS.lock().unwrap().clone();
    jobs.iter().for_each(|j| j.cancel());
    for _ in 0..75 {
        if JOBS.lock().unwrap().is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Fait `task` sur `path`, à côté ; `progress` reçoit la part faite, de 0 à 1. Renvoie le fichier
/// produit.
pub fn run(ffmpeg: &Path, task: Task, path: &Path, job: &Job, progress: &mut impl FnMut(f64)) -> Result<PathBuf, String> {
    let info = probe(ffmpeg, path)?;
    let missing = if task == Task::Audio { !info.audio } else { !info.video };
    if missing {
        return Err(failed(path, if task == Task::Audio { t!("no-audio") } else { t!("no-video") }));
    }
    let seconds = if let Task::Cut(start, end) = task { end - start } else { info.seconds };
    if task == Task::Gif && seconds > GIF_MAX {
        return Err(t!("gif-too-long", max = GIF_MAX as u64));
    }
    let name = stem(path);
    let (name, ext) = match task {
        Task::Mp4 => (name, "mp4"),
        Task::Shrink => (format!("{name}-720p"), "mp4"),
        Task::Audio => (name, "mp3"),
        Task::Gif => (name, "gif"),
        Task::Cut(start, end) => (format!("{name}-{}-{}", mark(start), mark(end)), "mp4"),
    };
    let out = free_path(&beside(path), &name, ext);
    let mut done = Err(String::new());
    // Changer de conteneur prend une seconde ; si ça ne marche pas, on réencode.
    if task == Task::Mp4 && info.copyable {
        done = encode(ffmpeg, &before(task), path, &["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy", "-movflags", "+faststart"], &out, seconds, job, progress);
    }
    if done.is_err() && !job.is_cancelled() {
        done = encode(ffmpeg, &before(task), path, &arguments(task), &out, seconds, job, progress);
    }
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    if done.is_ok() && task == Task::Shrink && size(&out) >= size(path) {
        done = Err(failed(path, t!("already-small")));
    }
    if done.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    done.map(|()| out).map_err(|e| if e.is_empty() { failed(path, t!("cancelled")) } else { e })
}

/// Arguments avant l'entrée : la partie lue.
fn before(task: Task) -> Vec<String> {
    match task {
        Task::Cut(start, end) => ["-ss", &format!("{start:.3}"), "-t", &format!("{:.3}", end - start)].map(String::from).to_vec(),
        _ => Vec::new(),
    }
}

/// Arguments après l'entrée. Le H.264 courant (4:2:0) veut des dimensions paires.
fn arguments(task: Task) -> Vec<&'static str> {
    const EVEN: &str = "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p";
    // Le petit côté à 720 au plus, qu'elle soit couchée ou debout.
    const SMALL: &str = "scale='if(gt(iw,ih),-2,trunc(min(720,iw)/2)*2)':'if(gt(iw,ih),trunc(min(720,ih)/2)*2,-2)',format=yuv420p";
    const GIF: &str = "fps=12,scale='min(640,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle";
    match task {
        Task::Audio => vec!["-map", "0:a:0", "-vn", "-c:a", "libmp3lame", "-q:a", "2"],
        Task::Gif => vec!["-an", "-sn", "-vf", GIF, "-loop", "0"],
        Task::Mp4 | Task::Shrink | Task::Cut(..) => {
            let (filter, crf, sound) = if task == Task::Shrink { (SMALL, "28", "96k") } else { (EVEN, "21", "160k") };
            vec![
                "-map", "0:v:0", "-map", "0:a:0?", "-vf", filter, "-c:v", "libx264", "-preset", "fast", "-crf", crf, "-c:a", "aac", "-b:a", sound, "-movflags",
                "+faststart",
            ]
        }
    }
}

/// Lance ffmpeg jusqu'au bout ; une erreur vide : annulé.
#[allow(clippy::too_many_arguments)]
fn encode(ffmpeg: &Path, before: &[String], input: &Path, after: &[&str], out: &Path, seconds: f64, job: &Job, progress: &mut impl FnMut(f64)) -> Result<(), String> {
    let mut child = command(ffmpeg)
        .args(["-loglevel", "error", "-nostats", "-progress", "pipe:1", "-stats_period", "0.5", "-y"])
        .args(before)
        .arg("-i")
        .arg(input)
        .args(after)
        .arg(out)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(ffmpeg, e))?;
    let (stdout, mut stderr) = (child.stdout.take(), child.stderr.take());
    *job.child.lock().unwrap() = Some(child);
    // Annulé pendant le lancement.
    if job.is_cancelled() {
        job.cancel();
    }
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(e) = stderr.as_mut() {
            let _ = e.read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).into_owned()
    });
    for line in stdout.into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
        if let Some(micros) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()).filter(|_| seconds > 0.0) {
            progress((micros / 1e6 / seconds).clamp(0.0, 1.0));
        }
    }
    let status = job.child.lock().unwrap().take().map(|mut c| c.wait());
    let errors = errors.join().unwrap_or_default();
    if job.is_cancelled() {
        return Err(String::new());
    }
    match status {
        Some(Ok(status)) if status.success() => Ok(()),
        _ => {
            eprintln!("ffmpeg, {} : {}", input.display(), errors.trim());
            Err(failed(input, errors.lines().next().filter(|l| !l.trim().is_empty()).unwrap_or("ffmpeg")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durees_lues_et_ecrites() {
        assert_eq!([seconds("83"), seconds("1:23"), seconds("0:01:23.5"), seconds("1:02:03")], [Some(83.0), Some(83.0), Some(83.5), Some(3723.0)]);
        assert_eq!([seconds("1:75"), seconds("abc"), seconds(""), seconds("1::2"), seconds("N/A"), seconds("nan")], [None; 6]);
        assert_eq!([mark(7.0), mark(7.5), mark(3723.0), mark(59.96)], ["0m07s", "0m07.5s", "1h02m03s", "1m00s"]);
    }

    #[test]
    fn extraits() {
        assert_eq!(range("0:10 - 0:25", 60.0), Some((10.0, 25.0)));
        assert_eq!(range("10–25", 60.0), Some((10.0, 25.0)));
        assert_eq!(range("- 0:20", 60.0), Some((0.0, 20.0)));
        assert_eq!(range("0:30 -", 60.0), Some((30.0, 60.0)));
        // Fin au-delà de la vidéo : bornée ; durée inconnue : prise telle quelle.
        assert_eq!(range("50-90", 60.0), Some((50.0, 60.0)));
        assert_eq!(range("50-90", 0.0), Some((50.0, 90.0)));
        for bad in ["", "-", "10", "25-10", "70-80", "a-b"] {
            assert_eq!(range(bad, 60.0), None, "{bad}");
        }
    }

    #[test]
    fn extrait_par_les_curseurs() {
        assert_eq!(between(1.0, 3.0, 5.133), Some((1.0, 3.0)));
        // Au bout du rail (5,1) : jusqu'à la vraie fin.
        assert_eq!(between(1.0, 5.1, 5.133), Some((1.0, 5.133)));
        assert_eq!(between(3.0, 3.0, 5.133), None);
        assert_eq!([last_step(5.133), last_step(5.1), last_step(0.75)], [5.1, 5.1, 0.7]);
    }

    #[test]
    fn description_de_ffmpeg() {
        let text = "  Duration: 00:01:04.50, start: 0.000000, bitrate: 6181 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 1280x720\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz\n";
        assert_eq!(info(text), Info { seconds: 64.5, video: true, audio: true, copyable: true });
        assert!(!info(&text.replace("h264", "hevc")).copyable && !info(&text.replace("aac", "opus")).copyable);
        assert!(!info(&text.replace("yuv420p", "yuv444p")).copyable);
        assert_eq!(info("  Duration: N/A\n  Stream #0:0: Video: mjpeg, 300x300 (attached pic)\n"), Info::default());
    }
}

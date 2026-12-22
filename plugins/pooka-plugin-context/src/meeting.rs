//! Source « réunion » : le micro ou la caméra est utilisé par une appli (visio, appel, salon
//! vocal…). Windows tient ce registre pour ses réglages de confidentialité (l'icône du micro dans
//! la barre des tâches) : chaque appli a sa clé sous `CapabilityAccessManager\ConsentStore\
//! microphone` (ou `webcam`), et `LastUsedTimeStop` vaut 0 tant qu'elle s'en sert. Ailleurs que
//! sous Windows, la source ne publie rien.
//!
//! Événements (seulement les changements) :
//! - `meeting.start` : le micro ou la caméra est pris depuis `START_AFTER` (un micro ouvert une
//!   seconde n'est pas une réunion). Données : `mic`, `camera` (vrai ou faux), `apps` (les applis
//!   qui s'en servent : nom de l'exécutable, ou de l'appli du Store).
//! - `meeting.change` : en réunion, la caméra s'allume ou s'éteint, ou les applis changent.
//!   Mêmes données.
//! - `meeting.end` : micro et caméra libres depuis `END_AFTER`. Données : `seconds` (durée).
//!
//! Les plugins de Pooka (la dictée de voice-record) ne comptent pas, et une appli de `exclude`
//! n'est pas nommée.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Période de lecture.
pub const POLL: Duration = Duration::from_secs(2);
/// Le micro ou la caméra doit être pris depuis ce temps pour commencer une réunion…
const START_AFTER: Duration = Duration::from_secs(3);
/// … et libre depuis ce temps pour la finir (une appli qui change d'appareil le relâche un instant).
const END_AFTER: Duration = Duration::from_secs(5);

/// Ce qui est pris : micro, caméra, et les applis (triées).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Use {
    pub mic: bool,
    pub camera: bool,
    pub apps: Vec<String>,
}

impl Use {
    /// Ce que disent les listes d'applis du micro et de la caméra : sans les plugins de Pooka, et
    /// sans nommer les applis exclues.
    pub fn from_apps(mic: &[String], camera: &[String], excluded: impl Fn(&str) -> bool) -> Use {
        let ours = |app: &&String| !app.to_lowercase().starts_with("pooka");
        let mic: Vec<&String> = mic.iter().filter(ours).collect();
        let camera: Vec<&String> = camera.iter().filter(ours).collect();
        let mut apps: Vec<String> = mic.iter().chain(&camera).filter(|a| !excluded(a)).map(|a| a.to_string()).collect();
        apps.sort_by_key(|a| a.to_lowercase());
        apps.dedup();
        Use { mic: !mic.is_empty(), camera: !camera.is_empty(), apps }
    }

    fn busy(&self) -> bool {
        self.mic || self.camera
    }

    fn data(&self) -> Value {
        json!({ "mic": self.mic, "camera": self.camera, "apps": self.apps })
    }
}

/// Suit les lectures et dit quand publier.
#[derive(Default)]
pub struct Tracker {
    /// Réunion en cours : son début et ce qu'on a publié.
    meeting: Option<(Instant, Use)>,
    /// Pris depuis (avant une réunion), libre depuis (pendant).
    busy_from: Option<Instant>,
    free_from: Option<Instant>,
}

impl Tracker {
    pub fn step(&mut self, now_use: Use, now: Instant) -> Option<(&'static str, Value)> {
        match &mut self.meeting {
            None => {
                if !now_use.busy() {
                    self.busy_from = None;
                    return None;
                }
                let from = *self.busy_from.get_or_insert(now);
                if now.duration_since(from) < START_AFTER {
                    return None;
                }
                self.busy_from = None;
                let data = now_use.data();
                self.meeting = Some((from, now_use));
                Some(("meeting.start", data))
            }
            Some((started, told)) => {
                if now_use.busy() {
                    self.free_from = None;
                    if now_use == *told {
                        return None;
                    }
                    let data = now_use.data();
                    *told = now_use;
                    return Some(("meeting.change", data));
                }
                let free = *self.free_from.get_or_insert(now);
                if now.duration_since(free) < END_AFTER {
                    return None;
                }
                let seconds = free.duration_since(*started).as_secs();
                self.meeting = None;
                self.free_from = None;
                Some(("meeting.end", json!({ "seconds": seconds })))
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD,
    };

    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(parent: HKEY, path: &str) -> Option<Key> {
        let mut key = null_mut();
        (unsafe { RegOpenKeyExW(parent, wide(path).as_ptr(), 0, KEY_READ, &mut key) } == 0).then_some(Key(key))
    }

    fn subkeys(key: &Key) -> Vec<String> {
        let mut names = Vec::new();
        let mut buf = [0u16; 512];
        for i in 0.. {
            let mut len = buf.len() as u32;
            if unsafe { RegEnumKeyExW(key.0, i, buf.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut()) } != 0 {
                break;
            }
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        names
    }

    fn qword(key: &Key, sub: &str, name: &str) -> Option<u64> {
        let (mut value, mut size) = (0u64, 8u32);
        let read = unsafe {
            RegGetValueW(key.0, wide(sub).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_QWORD, null_mut(), (&mut value as *mut u64).cast(), &mut size)
        };
        (read == 0).then_some(value)
    }

    fn in_use(key: &Key, sub: &str) -> bool {
        qword(key, sub, "LastUsedTimeStop") == Some(0) && qword(key, sub, "LastUsedTimeStart").is_some_and(|t| t > 0)
    }

    /// Applis qui se servent de l'appareil (`microphone`, `webcam`) en ce moment : nom de
    /// l'exécutable (`Teams.exe`, la clé est son chemin aux `\` changés en `#`), ou de l'appli du
    /// Store (`Microsoft.WindowsCamera`, sans le suffixe de l'éditeur).
    pub fn users(device: &str) -> Vec<String> {
        let Some(store) = open(HKEY_CURRENT_USER, &format!(r"{STORE}\{device}")) else { return Vec::new() };
        let mut apps = Vec::new();
        for sub in subkeys(&store) {
            if sub == "NonPackaged" {
                let Some(desktop) = open(store.0, &sub) else { continue };
                apps.extend(subkeys(&desktop).into_iter().filter(|exe| in_use(&desktop, exe)).map(|exe| exe.rsplit('#').next().unwrap_or_default().to_string()));
            } else if in_use(&store, &sub) {
                apps.push(sub.split('_').next().unwrap_or_default().to_string());
            }
        }
        apps
    }

    pub const SUPPORTED: bool = true;
}

#[cfg(not(windows))]
mod platform {
    pub fn users(_device: &str) -> Vec<String> {
        Vec::new()
    }

    pub const SUPPORTED: bool = false;
}

/// Lit le micro et la caméra à chaque `POLL` et publie ce qui change, par `publish`.
pub fn watch(excluded: impl Fn(&str) -> bool, publish: impl Fn(&str, Value)) {
    if !platform::SUPPORTED {
        eprintln!("réunion : micro et caméra illisibles sur ce système, source arrêtée");
        return;
    }
    let mut tracker = Tracker::default();
    loop {
        let now_use = Use::from_apps(&platform::users("microphone"), &platform::users("webcam"), &excluded);
        if let Some((kind, data)) = tracker.step(now_use, Instant::now()) {
            publish(kind, data);
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn using(mic: &[&str], camera: &[&str]) -> Use {
        let list = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Use::from_apps(&list(mic), &list(camera), |a| a.eq_ignore_ascii_case("Secret.exe"))
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn applis_triees_sans_pooka_ni_exclues() {
        let u = using(&["Teams.exe", "pooka-plugin-voice-record.exe", "Secret.exe"], &["Teams.exe"]);
        assert_eq!(u, Use { mic: true, camera: true, apps: vec!["Teams.exe".into()] });
        // La dictée de Pooka seule : pas de réunion.
        assert!(!using(&["pooka-plugin-voice-record.exe"], &[]).busy());
        // Une appli exclue compte, sans être nommée.
        assert_eq!(using(&["Secret.exe"], &[]), Use { mic: true, camera: false, apps: vec![] });
    }

    #[test]
    fn debut_changement_et_fin() {
        let t0 = Instant::now();
        let mut t = Tracker::default();
        let teams = using(&["Teams.exe"], &[]);
        // Micro pris un instant : rien.
        assert!(t.step(teams.clone(), t0).is_none());
        assert!(t.step(Use::default(), t0 + secs(2)).is_none());
        // Pris assez longtemps : la réunion commence.
        assert!(t.step(teams.clone(), t0 + secs(10)).is_none());
        let (kind, data) = t.step(teams.clone(), t0 + secs(13)).unwrap();
        assert_eq!(kind, "meeting.start");
        assert_eq!(data, json!({ "mic": true, "camera": false, "apps": ["Teams.exe"] }));
        assert!(t.step(teams.clone(), t0 + secs(20)).is_none());
        // La caméra s'allume.
        let (kind, data) = t.step(using(&["Teams.exe"], &["Teams.exe"]), t0 + secs(30)).unwrap();
        assert_eq!(kind, "meeting.change");
        assert_eq!(data["camera"], true);
        // Relâché un instant (changement d'appareil) : la réunion continue.
        assert!(t.step(Use::default(), t0 + secs(40)).is_none());
        assert_eq!(t.step(using(&["Teams.exe"], &[]), t0 + secs(42)).unwrap().0, "meeting.change");
        // Libre pour de bon : fin, avec la durée jusqu'au relâchement.
        assert!(t.step(Use::default(), t0 + secs(100)).is_none());
        let (kind, data) = t.step(Use::default(), t0 + secs(106)).unwrap();
        assert_eq!(kind, "meeting.end");
        assert_eq!(data["seconds"], 90);
        assert!(t.step(Use::default(), t0 + secs(120)).is_none());
    }
}

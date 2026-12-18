//! Source « activité » : la présence au PC, d'après le temps écoulé depuis la dernière entrée
//! (clavier, souris) et le verrouillage de la session. Rien n'est enregistré des touches ni des
//! mouvements : seul compte le temps depuis la dernière entrée, que le système donne.
//!
//! Événements (seulement les changements, plus un signe de vie) :
//! - `activity.present` : présent (au lancement, ou retour). Données : `present` (vrai), `idle_s`
//!   (secondes depuis la dernière entrée), `locked`, et `away_s` (durée de l'absence) au retour.
//! - `activity.away` : absent, sans entrée depuis `idle` secondes ou session verrouillée. Données :
//!   `present` (faux), `reason` (`idle` ou `locked`), `idle_s`, `locked`.
//! - `activity.ping` : signe de vie toutes les `ping` secondes, avec l'état courant (`present`,
//!   `idle_s`, `locked`), pour qu'une destination sache que le PC est toujours là.
//!
//! Windows : `GetLastInputInfo` et l'état de la session (`WTSQuerySessionInformation`, qui ne
//! confond pas une invite UAC avec un écran verrouillé). macOS : temps depuis la dernière entrée et
//! état de la session (CoreGraphics). Ailleurs : pas encore.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Période de lecture de l'inactivité.
pub const POLL: Duration = Duration::from_secs(1);

/// État de présence suivi d'une mesure à l'autre.
pub struct Tracker {
    idle_after: Duration,
    ping: Duration,
    /// `None` avant la première mesure.
    present: Option<bool>,
    /// Moment de la dernière entrée avant l'absence en cours.
    left: Option<Instant>,
    last_sent: Option<Instant>,
}

impl Tracker {
    pub fn new(idle_after: Duration, ping: Duration) -> Self {
        Self { idle_after, ping, present: None, left: None, last_sent: None }
    }

    /// Nouvelle mesure (`idle` : temps depuis la dernière entrée) : l'événement à publier, s'il y
    /// en a un.
    pub fn step(&mut self, idle: Duration, locked: bool, now: Instant) -> Option<(&'static str, Value)> {
        let present = !locked && idle < self.idle_after;
        let idle_s = idle.as_secs();
        let event = if self.present != Some(present) {
            if present {
                let mut data = json!({ "present": true, "idle_s": idle_s, "locked": false });
                if let Some(left) = self.left.take() {
                    data["away_s"] = now.saturating_duration_since(left).as_secs().into();
                }
                ("activity.present", data)
            } else {
                self.left = Some(now.checked_sub(idle).unwrap_or(now));
                let reason = if locked { "locked" } else { "idle" };
                ("activity.away", json!({ "present": false, "reason": reason, "idle_s": idle_s, "locked": locked }))
            }
        } else if self.last_sent.is_some_and(|t| now.saturating_duration_since(t) >= self.ping) {
            ("activity.ping", json!({ "present": present, "idle_s": idle_s, "locked": locked }))
        } else {
            return None;
        };
        self.present = Some(present);
        self.last_sent = Some(now);
        Some(event)
    }
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;

    use windows_sys::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    /// Temps depuis la dernière entrée (clavier, souris) de la session.
    pub fn idle() -> Option<Duration> {
        let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        // Deux compteurs en millisecondes qui reviennent à zéro tous les 49 jours.
        Some(Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(info.dwTime).into()))
    }

    /// Session verrouillée (écran de verrouillage, ou session d'un autre utilisateur à l'écran).
    pub fn locked() -> bool {
        let mut buffer = std::ptr::null_mut();
        let mut bytes = 0;
        if unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buffer, &mut bytes) } == 0 || buffer.is_null() {
            return false;
        }
        let info = unsafe { &*(buffer as *const WTSINFOEXW) };
        let locked = info.Level == 1 && unsafe { info.Data.WTSInfoExLevel1.SessionFlags } == WTS_SESSIONSTATE_LOCK as i32;
        unsafe { WTSFreeMemory(buffer.cast()) };
        locked
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::time::Duration;

    use std::ffi::{c_char, c_void};

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
        fn CGSessionCopyCurrentDictionary() -> *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(alloc: *const c_void, s: *const c_char, encoding: u32) -> *const c_void;
        fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
        fn CFBooleanGetValue(boolean: *const c_void) -> bool;
        fn CFRelease(cf: *const c_void);
    }

    /// Temps depuis la dernière entrée (`kCGEventSourceStateHIDSystemState`, `kCGAnyInputEventType`).
    pub fn idle() -> Option<Duration> {
        let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(1, u32::MAX) };
        Some(Duration::from_secs_f64(seconds.max(0.0)))
    }

    /// Écran verrouillé (`CGSSessionScreenIsLocked`, présent seulement quand il l'est), ou session
    /// pas à l'écran (`kCGSessionOnConsoleKey` faux : un autre utilisateur a pris la main).
    pub fn locked() -> bool {
        const UTF8: u32 = 0x0800_0100;
        unsafe {
            let session = CGSessionCopyCurrentDictionary();
            if session.is_null() {
                return false;
            }
            let flag = |name: &std::ffi::CStr| {
                let key = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8);
                let value = CFDictionaryGetValue(session, key);
                CFRelease(key);
                (!value.is_null()).then(|| CFBooleanGetValue(value))
            };
            let locked = flag(c"CGSSessionScreenIsLocked") == Some(true) || flag(c"kCGSessionOnConsoleKey") == Some(false);
            CFRelease(session);
            locked
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use std::time::Duration;

    pub fn idle() -> Option<Duration> {
        None
    }

    pub fn locked() -> bool {
        false
    }
}

/// Lit l'inactivité à chaque `POLL` et publie ce qui change, par `publish`.
pub fn watch(idle_after: Duration, ping: Duration, publish: impl Fn(&str, Value)) {
    let mut tracker = Tracker::new(idle_after, ping);
    loop {
        let Some(idle) = platform::idle() else {
            eprintln!("activité : temps d'inactivité illisible sur ce système, source arrêtée");
            return;
        };
        if let Some((kind, data)) = tracker.step(idle, platform::locked(), Instant::now()) {
            publish(kind, data);
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Duration = Duration::from_secs(300);
    const PING: Duration = Duration::from_secs(60);

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn present_au_lancement_puis_signe_de_vie() {
        let t0 = Instant::now();
        let mut t = Tracker::new(IDLE, PING);
        let (kind, data) = t.step(secs(3), false, t0).unwrap();
        assert_eq!(kind, "activity.present");
        assert!(data.get("away_s").is_none());
        assert!(t.step(secs(4), false, t0 + secs(30)).is_none());
        let (kind, data) = t.step(secs(5), false, t0 + secs(60)).unwrap();
        assert_eq!(kind, "activity.ping");
        assert_eq!(data["present"], true);
    }

    #[test]
    fn absent_apres_le_delai_puis_retour() {
        let t0 = Instant::now();
        let mut t = Tracker::new(IDLE, PING);
        t.step(secs(0), false, t0);
        // Plus d'entrée depuis t0 : absent quand l'inactivité atteint le délai.
        assert_eq!(t.step(secs(299), false, t0 + secs(299)).map(|e| e.0), Some("activity.ping"));
        let (kind, data) = t.step(secs(300), false, t0 + secs(300)).unwrap();
        assert_eq!(kind, "activity.away");
        assert_eq!(data["reason"], "idle");
        // Retour 10 min plus tard : l'absence compte depuis la dernière entrée.
        let (kind, data) = t.step(secs(0), false, t0 + secs(900)).unwrap();
        assert_eq!(kind, "activity.present");
        assert_eq!(data["away_s"], 900);
    }

    #[test]
    fn verrouillage_absent_tout_de_suite() {
        let t0 = Instant::now();
        let mut t = Tracker::new(IDLE, PING);
        t.step(secs(1), false, t0);
        let (kind, data) = t.step(secs(2), true, t0 + secs(2)).unwrap();
        assert_eq!(kind, "activity.away");
        assert_eq!(data["reason"], "locked");
        assert_eq!(data["locked"], true);
        // Toujours verrouillé : signe de vie absent.
        assert_eq!(t.step(secs(62), true, t0 + secs(62)).unwrap().1["present"], false);
        assert_eq!(t.step(secs(0), false, t0 + secs(70)).unwrap().0, "activity.present");
    }
}

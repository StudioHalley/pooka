//! Le PC piloté par Home Assistant (réglage `remote_control`) : média en cours, volume, écran,
//! verrouillage. Windows seulement pour l'instant ; ailleurs, le réglage est sans effet.
//!
//! - L'état (`State`) est lu chaque seconde par un fil à part, et transmis quand il change (voir
//!   `Pc::start`) ; `companion` en fait le capteur « Media » (`sensor.pooka_<pc>_media`), que
//!   l'intégration `pooka` de Home Assistant (dossier `custom_components/pooka`) montre comme un
//!   `media_player`.
//! - Média : les contrôles de transport de Windows (SMTC), ceux du volet média de la barre des
//!   tâches : la session « en cours » de Windows (Spotify, un onglet de Chrome, VLC…), son titre,
//!   son artiste, son appli, ⏯ ⏭ ⏮. Volume : le périphérique de sortie par défaut (Core Audio),
//!   relu à chaque fois (casque branché…). Écran : allumé, éteint ou atténué, d'après la
//!   notification d'alimentation `GUID_CONSOLE_DISPLAY_STATE`.
//! - Les commandes arrivent comme des notifications (`notify.mobile_app_pooka_<pc>`), à la façon
//!   des commandes de l'appli compagnon Android (`message: command_…`, voir `parse`).

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::{json, Value};

/// Intervalle entre deux lectures de l'état.
const POLL: Duration = Duration::from_secs(1);
/// Après une commande, l'état est relu au bout de ce délai (le lecteur a le temps de réagir).
const AFTER_COMMAND: Duration = Duration::from_millis(250);

/// Ordre au lecteur en cours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    Play,
    Pause,
    PlayPause,
    Next,
    Previous,
    Stop,
}

/// Une commande de Home Assistant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Media(Media),
    /// Volume de 0 à 1.
    Volume(f64),
    /// Volume monté (positif) ou baissé de tant, de 0 à 1 ; monter remet le son, comme les
    /// touches de volume.
    VolumeStep(f64),
    /// Couper le son (`Some(true)`), le remettre, ou basculer (`None`).
    Mute(Option<bool>),
    ScreenOff,
    ScreenOn,
    Lock,
}

/// La commande d'une notification, au format des applis compagnon (`message: command_…`, les
/// paramètres dans `data`). `Ok(None)` : pas une commande du PC (une commande Android, comme
/// `command_dnd`, dans un groupe `notify`).
///
/// - `command_media`, `media_command` : `play`, `pause`, `play_pause`, `next`, `previous`, `stop` ;
/// - `command_volume_level`, `command` : de 0 à 100 ;
/// - `command_volume_mute`, `command` : `true` / `on`, `false` / `off`, `toggle` (sans : bascule) ;
/// - `command_screen_off`, `command_screen_on`, `command_lock`.
pub fn parse(message: &str, data: &Value) -> Result<Option<Command>, String> {
    let command = match message {
        "command_media" => {
            let name = data["media_command"].as_str().unwrap_or_default();
            let media = match name {
                "play" => Media::Play,
                "pause" => Media::Pause,
                "play_pause" => Media::PlayPause,
                "next" => Media::Next,
                "previous" => Media::Previous,
                "stop" => Media::Stop,
                other => return Err(format!("media_command inconnu : « {other} »")),
            };
            Command::Media(media)
        }
        "command_volume_level" => {
            let level = match &data["command"] {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            };
            let level = level.filter(|l| l.is_finite()).ok_or("command_volume_level : `command` attendu, de 0 à 100")?;
            Command::Volume((level / 100.0).clamp(0.0, 1.0))
        }
        "command_volume_mute" => {
            let mute = match &data["command"] {
                Value::Null => None,
                Value::Bool(b) => Some(*b),
                Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                    "true" | "on" => Some(true),
                    "false" | "off" => Some(false),
                    "toggle" | "" => None,
                    other => return Err(format!("command_volume_mute : « {other} » inconnu (true, false, toggle)")),
                },
                other => return Err(format!("command_volume_mute : {other} inconnu (true, false, toggle)")),
            };
            Command::Mute(mute)
        }
        "command_screen_off" => Command::ScreenOff,
        "command_screen_on" => Command::ScreenOn,
        "command_lock" => Command::Lock,
        _ => return Ok(None),
    };
    Ok(Some(command))
}

/// Ce que Home Assistant sait du PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// `playing`, `paused` ou `idle` (rien en cours, ou à l'arrêt).
    pub status: &'static str,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Appli du média en cours, comme Windows la nomme (`Spotify.exe`, `MSEdge`…).
    pub app_id: Option<String>,
    /// Volume de 0 à 1, au centième ; `None` sans périphérique de sortie.
    pub volume: Option<f64>,
    pub muted: Option<bool>,
    /// Écran : `on`, `off` ou `dimmed` ; `None` tant qu'on ne le sait pas.
    pub screen: Option<&'static str>,
}

impl State {
    /// Nom lisible de l'appli : `Spotify.exe` → `Spotify`, `Telegram.TelegramDesktop` →
    /// `TelegramDesktop`, `Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic` → `ZuneMusic`.
    pub fn app_name(&self) -> Option<String> {
        let id = self.app_id.as_deref()?;
        let name = id.rsplit('!').next().unwrap_or(id);
        let name = name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(name);
        let name = name.rsplit('.').next().unwrap_or(name);
        Some(name.to_string()).filter(|n| !n.is_empty())
    }

    /// Attributs du capteur, aux noms de ceux d'un `media_player`.
    pub fn attributes(&self) -> Value {
        json!({
            "media_title": self.title,
            "media_artist": self.artist,
            "media_album_name": self.album,
            "app_name": self.app_name(),
            "app_id": self.app_id,
            "volume_level": self.volume,
            "is_volume_muted": self.muted,
            "screen": self.screen,
        })
    }
}

/// Lien avec le fil qui lit l'état du PC et exécute les commandes.
pub struct Pc(Sender<Command>);

impl Pc {
    /// Lance le fil ; `on_change` reçoit le premier état, puis chaque changement. `None` là où le
    /// contrôle du PC n'existe pas encore (hors Windows).
    pub fn start(on_change: impl Fn(State) + Send + 'static) -> Option<Self> {
        if !cfg!(windows) {
            eprintln!("contrôle du PC (remote_control) : Windows seulement pour l'instant");
            return None;
        }
        let (tx, rx) = mpsc::channel::<Command>();
        std::thread::spawn(move || {
            let mut system = system::System::new();
            let mut last: Option<State> = None;
            loop {
                match rx.recv_timeout(POLL) {
                    Ok(command) => {
                        if let Err(e) = system.run(command) {
                            eprintln!("contrôle du PC : {command:?} : {e}");
                        }
                        std::thread::sleep(AFTER_COMMAND);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let state = system.read();
                if last.as_ref() != Some(&state) {
                    on_change(state.clone());
                    last = Some(state);
                }
            }
        });
        Some(Self(tx))
    }

    pub fn run(&self, command: Command) {
        let _ = self.0.send(command);
    }
}

#[cfg(windows)]
mod system {
    use std::sync::atomic::{AtomicU8, Ordering};

    use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
    use windows::Win32::Foundation::{HANDLE, LPARAM, WPARAM};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::Power::{PowerSettingRegisterNotification, SetThreadExecutionState, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, ES_DISPLAY_REQUIRED, POWERBROADCAST_SETTING};
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, DEVICE_NOTIFY_CALLBACK, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND};

    use super::{Command, Media, State};

    /// État de l'écran donné par Windows : 0 éteint, 1 allumé, 2 atténué ; `UNKNOWN` avant la
    /// première notification.
    static SCREEN: AtomicU8 = AtomicU8::new(UNKNOWN);
    const UNKNOWN: u8 = u8::MAX;

    /// Appelé par Windows à l'abonnement (état du moment), puis à chaque changement de l'écran.
    unsafe extern "system" fn on_display(_context: *const core::ffi::c_void, _kind: u32, setting: *const core::ffi::c_void) -> u32 {
        let setting = setting as *const POWERBROADCAST_SETTING;
        if let Some(s) = unsafe { setting.as_ref() } {
            if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength >= 1 {
                SCREEN.store(s.Data[0], Ordering::Relaxed);
            }
        }
        0
    }

    pub struct System {
        /// Sessions média de Windows ; `None` si elles ne répondent pas (nouvel essai à la lecture).
        manager: Option<Manager>,
    }

    impl System {
        pub fn new() -> Self {
            unsafe {
                // Le fil est à nous : COM en multithread, pour Core Audio comme pour WinRT.
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                // Abonnement gardé jusqu'à la fin du processus (les paramètres aussi).
                let params = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(on_display), Context: std::ptr::null_mut() }));
                let mut handle = std::ptr::null_mut();
                let status = PowerSettingRegisterNotification(&GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_CALLBACK, HANDLE(params as *mut _ as *mut _), &mut handle);
                if status.0 != 0 {
                    eprintln!("contrôle du PC : état de l'écran illisible (erreur {})", status.0);
                }
            }
            Self { manager: None }
        }

        fn manager(&mut self) -> Option<&Manager> {
            if self.manager.is_none() {
                self.manager = Manager::RequestAsync().and_then(|op| op.join()).map_err(|e| eprintln!("contrôle du PC : sessions média illisibles ({e})")).ok();
            }
            self.manager.as_ref()
        }

        /// La session média « en cours » de Windows, s'il y en a une.
        fn session(&mut self) -> Option<Session> {
            self.manager()?.GetCurrentSession().ok()
        }

        pub fn read(&mut self) -> State {
            let mut state = State { status: "idle", ..State::default() };
            if let Some(session) = self.session() {
                let text = |s: windows::core::Result<windows::core::HSTRING>| s.ok().map(|h| h.to_string_lossy().trim().to_string()).filter(|t| !t.is_empty());
                state.status = match session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) {
                    Ok(Status::Playing) => "playing",
                    Ok(Status::Paused) => "paused",
                    _ => "idle",
                };
                if let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|op| op.join()) {
                    state.title = text(props.Title());
                    state.artist = text(props.Artist());
                    state.album = text(props.AlbumTitle());
                }
                state.app_id = text(session.SourceAppUserModelId());
            }
            if let Ok(volume) = endpoint_volume() {
                unsafe {
                    state.volume = volume.GetMasterVolumeLevelScalar().ok().map(|v| (f64::from(v) * 100.0).round() / 100.0);
                    state.muted = volume.GetMute().ok().map(|m| m.as_bool());
                }
            }
            state.screen = match SCREEN.load(Ordering::Relaxed) {
                0 => Some("off"),
                1 => Some("on"),
                2 => Some("dimmed"),
                _ => None,
            };
            state
        }

        pub fn run(&mut self, command: Command) -> Result<(), String> {
            match command {
                Command::Media(media) => {
                    let session = self.session().ok_or("aucun média en cours")?;
                    let op = match media {
                        Media::Play => session.TryPlayAsync(),
                        Media::Pause => session.TryPauseAsync(),
                        Media::PlayPause => session.TryTogglePlayPauseAsync(),
                        Media::Next => session.TrySkipNextAsync(),
                        Media::Previous => session.TrySkipPreviousAsync(),
                        Media::Stop => session.TryStopAsync(),
                    };
                    let done = op.and_then(|op| op.join()).map_err(|e| e.to_string())?;
                    if !done {
                        return Err("refusé par le lecteur".into());
                    }
                }
                Command::Volume(level) => unsafe {
                    endpoint_volume()?.SetMasterVolumeLevelScalar(level as f32, std::ptr::null()).map_err(|e| e.to_string())?;
                },
                Command::VolumeStep(delta) => unsafe {
                    let volume = endpoint_volume()?;
                    let level = volume.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())?;
                    volume.SetMasterVolumeLevelScalar((level + delta as f32).clamp(0.0, 1.0), std::ptr::null()).map_err(|e| e.to_string())?;
                    if delta > 0.0 {
                        volume.SetMute(false, std::ptr::null()).map_err(|e| e.to_string())?;
                    }
                },
                Command::Mute(mute) => unsafe {
                    let volume = endpoint_volume()?;
                    let mute = match mute {
                        Some(m) => m,
                        None => !volume.GetMute().map_err(|e| e.to_string())?.as_bool(),
                    };
                    volume.SetMute(mute, std::ptr::null()).map_err(|e| e.to_string())?;
                },
                Command::ScreenOff => unsafe {
                    // Comme le bouton de l'écran : n'importe quelle entrée le rallume.
                    PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2)).map_err(|e| e.to_string())?;
                },
                Command::ScreenOn => unsafe {
                    PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(-1)).map_err(|e| e.to_string())?;
                    SetThreadExecutionState(ES_DISPLAY_REQUIRED);
                    // Un déplacement de souris nul en tout (1 px, puis retour) : Windows le compte
                    // comme une entrée et rallume l'écran.
                    let nudge = |dx: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy: 0, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } };
                    SendInput(&[nudge(1), nudge(-1)], std::mem::size_of::<INPUT>() as i32);
                },
                Command::Lock => unsafe {
                    LockWorkStation().map_err(|e| e.to_string())?;
                },
            }
            Ok(())
        }
    }

    /// Volume du périphérique de sortie par défaut, relu à chaque fois : il change quand on
    /// branche un casque.
    fn endpoint_volume() -> Result<IAudioEndpointVolume, String> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|e| format!("pas de sortie audio ({e})"))?;
            device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Command, State};

    pub struct System;

    impl System {
        pub fn new() -> Self {
            Self
        }

        pub fn read(&mut self) -> State {
            State { status: "idle", ..State::default() }
        }

        pub fn run(&mut self, _: Command) -> Result<(), String> {
            Err("Windows seulement".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes_lues() {
        let parse = |m: &str, d: Value| parse(m, &d);
        assert_eq!(parse("command_media", json!({ "media_command": "play_pause", "media_package_name": "x" })), Ok(Some(Command::Media(Media::PlayPause))));
        assert!(parse("command_media", json!({ "media_command": "rewind" })).is_err());
        assert_eq!(parse("command_volume_level", json!({ "command": 35 })), Ok(Some(Command::Volume(0.35))));
        // Un gabarit de Home Assistant donne souvent une chaîne ; hors bornes, ramené dans 0–100.
        assert_eq!(parse("command_volume_level", json!({ "command": " 120 " })), Ok(Some(Command::Volume(1.0))));
        assert!(parse("command_volume_level", json!({})).is_err());
        assert_eq!(parse("command_volume_mute", json!({ "command": true })), Ok(Some(Command::Mute(Some(true)))));
        assert_eq!(parse("command_volume_mute", json!({ "command": "off" })), Ok(Some(Command::Mute(Some(false)))));
        assert_eq!(parse("command_volume_mute", json!({})), Ok(Some(Command::Mute(None))));
        assert!(parse("command_volume_mute", json!({ "command": "peut-être" })).is_err());
        assert_eq!(parse("command_screen_off", Value::Null), Ok(Some(Command::ScreenOff)));
        assert_eq!(parse("command_lock", Value::Null), Ok(Some(Command::Lock)));
        // Une commande Android : pas pour le PC.
        assert_eq!(parse("command_dnd", json!({ "command": "alarms_only" })), Ok(None));
    }

    #[test]
    fn noms_des_applis() {
        let app = |id: &str| State { app_id: Some(id.into()), ..State::default() }.app_name();
        assert_eq!(app("Spotify.exe").as_deref(), Some("Spotify"));
        assert_eq!(app("MSEdge").as_deref(), Some("MSEdge"));
        assert_eq!(app("Telegram.TelegramDesktop").as_deref(), Some("TelegramDesktop"));
        assert_eq!(app("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic").as_deref(), Some("ZuneMusic"));
        assert_eq!(State::default().app_name(), None);
    }

    /// Lit l'état réel du PC (média, volume, écran) : `cargo test -p pooka-plugin-ha etat_reel --
    /// --ignored --nocapture`.
    #[test]
    #[ignore]
    fn etat_reel() {
        let (tx, rx) = mpsc::channel();
        let _pc = Pc::start(move |s| tx.send(s).unwrap()).expect("Windows seulement");
        let state = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        println!("{state:#?}\n{}", state.attributes());
        assert!(state.volume.is_some());
    }
}

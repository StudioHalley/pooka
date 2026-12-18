//! Le PC dans Home Assistant, comme une appli compagnon (intégration `mobile_app`, présente dans
//! la configuration par défaut de Home Assistant : rien à y configurer).
//!
//! - Pooka transmet les événements des sources auxquelles le plugin s'abonne ; ce module en tire
//!   l'état des capteurs de l'appareil et le pousse à Home Assistant :
//!   - « Presence » (`binary_sensor.pooka_<pc>_presence`), d'après la source « activité »
//!     (`activity.*`). Attributs : `idle_s`, `locked`, `reason` (absent : `idle`, `locked` ou
//!     `stopped`), `last_seen`.
//!   - « Active app » (`sensor.pooka_<pc>_active_app`), d'après la source « fenêtre active »
//!     (`window.focus`, `window.none`) : le nom de l'appli au premier plan, jamais le titre de sa
//!     fenêtre. Attributs : `exe` (nom de l'exécutable), `since`. Une appli ne compte qu'après
//!     `APP_SETTLE` au premier plan (Alt+Tab, menu Démarrer, menu de l'avatar). Inconnue
//!     (`unknown`) sans fenêtre active lisible, et après l'arrêt de pooka.
//!   - « Media » (`sensor.pooka_<pc>_media`), avec le réglage `remote_control` : d'après `pc`,
//!     le média en cours (`playing`, `paused`, `idle` ; `off` après l'arrêt de Pooka) ; attributs
//!     aux noms de ceux d'un `media_player` (`media_title`, `volume_level`…, voir
//!     `pc::State::attributes`). L'intégration `pooka` de Home Assistant en fait un `media_player`.
//! - Au premier envoi, il s'enregistre (`POST /api/mobile_app/registrations`, avec le jeton) :
//!   Home Assistant crée l'appareil « Pooka <PC> » et rend un webhook. L'id de l'appareil et le
//!   webhook sont gardés dans `mobile_app.json` (dossier `POOKA_PLUGIN_DATA`) : un seul appareil
//!   par PC, d'un lancement à l'autre.
//! - Chaque capteur est déclaré (`register_sensor`) à son premier envoi, puis tenu à jour
//!   (`update_sensor_states`, tous ensemble) par le webhook : chaque envoi porte tous les capteurs,
//!   et le ping de la source « activité » les renvoie chaque minute.
//! - Appareil supprimé dans Home Assistant : le webhook ne répond plus ; Pooka se réenregistre.
//! - Après un échec (Home Assistant injoignable, enregistrement refusé…), pas de nouvel essai avant
//!   1 min, puis 2, 4… jusqu'à 1 h : jamais de boucle sur Home Assistant.
//! - Pooka s'arrête : la présence passe à absent (`reason: stopped`), l'appli à inconnue. Un PC
//!   coupé net, lui, laisse le dernier état : `last_seen` dit depuis quand il n'a plus donné signe
//!   de vie.
//!
//! - Notifications (`notify`) : l'enregistrement dit `push_websocket_channel` ; Home Assistant crée
//!   l'action `notify.mobile_app_<appareil>`, et la session WebSocket du plugin reçoit les
//!   notifications (voir `push` dans main.rs). Un appareil enregistré sans est mis à jour
//!   (`update_registration`), une fois : `mobile_app.json` le retient (`push`). Le webhook n'est
//!   donné à la session (`Shared`) qu'une fois l'appareil prêt pour les notifications.
//! - Clic sur un bouton d'une notification : `fire_event` par le webhook, comme les applis
//!   compagnon (`mobile_app_notification_action`…), sans attendre la réponse.
//!
//! Avec Home Assistant Cloud (Nabu Casa), l'enregistrement crée aussi un « cloudhook » chez Nabu
//! Casa : s'il est injoignable, Home Assistant répond 500, et Pooka réessaie plus tard.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const FILE: &str = "mobile_app.json";
const TIMEOUT: Duration = Duration::from_secs(5);
/// Attente après un premier échec, doublée à chaque échec suivant jusqu'à `MAX_BACKOFF`.
const FIRST_BACKOFF: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(3600);
/// Un appareil tout juste enregistré s'installe après la réponse de Home Assistant : son webhook
/// répond à vide un moment. On l'essaie jusqu'à `SETTLE_TRIES` fois, à `SETTLE` d'intervalle.
const SETTLE: Duration = Duration::from_secs(2);
const SETTLE_TRIES: u32 = 6;
/// Temps au premier plan avant qu'une appli devienne l'appli active (plus court en test).
const APP_SETTLE: Duration = if cfg!(test) { Duration::from_millis(400) } else { Duration::from_secs(2) };

/// Réglages de l'appli compagnon.
pub struct Config {
    pub base: String,
    pub token: String,
    pub device_name: String,
    pub data_dir: PathBuf,
    /// Recevoir les notifications de Home Assistant (`notify.mobile_app_…`).
    pub notify: bool,
}

/// Webhook de l'appareil, quand il est prêt pour les notifications : la session WebSocket s'en
/// sert pour s'abonner à leur canal.
pub type Shared = Arc<Mutex<Option<String>>>;

enum Msg {
    Event(Value),
    /// Événement à déclencher dans Home Assistant (`event_type`, `event_data`).
    Fire(String, Value),
    /// Nouvel état du PC (média, volume, écran).
    Media(crate::pc::State),
    /// Renvoyer tous les capteurs (`command_update_sensors`).
    Refresh,
    /// Pooka s'arrête : derniers états (absent, appli inconnue), puis réponse.
    Stop(Sender<()>),
}

/// Lien avec le fil qui parle à Home Assistant.
#[derive(Clone)]
pub struct Companion(Sender<Msg>);

impl Companion {
    /// `shared` reçoit le webhook quand l'appareil est prêt pour les notifications.
    pub fn start(config: Config, shared: Shared) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || worker(&config, rx, &shared));
        Self(tx)
    }

    /// Déclenche un événement dans Home Assistant par le webhook (clic sur une notification…).
    pub fn fire(&self, event_type: &str, data: Value) {
        let _ = self.0.send(Msg::Fire(event_type.into(), data));
    }

    /// Nouvel état du PC, pour le capteur « Media ».
    pub fn media(&self, state: crate::pc::State) {
        let _ = self.0.send(Msg::Media(state));
    }

    /// Renvoie tous les capteurs à Home Assistant, comme `command_update_sensors` des applis
    /// compagnon.
    pub fn refresh(&self) {
        let _ = self.0.send(Msg::Refresh);
    }

    /// Événement reçu de Pooka (`notifications/pooka/event`).
    pub fn event(&self, event: &Value) {
        let _ = self.0.send(Msg::Event(event.clone()));
    }

    /// Derniers états avant l'arrêt ; attend au plus `TIMEOUT`.
    pub fn stop(&self) {
        let (tx, rx) = mpsc::channel();
        if self.0.send(Msg::Stop(tx)).is_ok() {
            let _ = rx.recv_timeout(TIMEOUT);
        }
    }
}

/// Enregistrement auprès de Home Assistant, gardé d'un lancement à l'autre.
struct Registration {
    /// Home Assistant auquel il se rapporte : un autre `url` demande un nouvel enregistrement.
    url: String,
    device_id: String,
    webhook_id: Option<String>,
    /// L'appareil est enregistré pour les notifications (`push_websocket_channel`).
    push: bool,
}

impl Registration {
    fn load(config: &Config) -> Self {
        let saved: Value = std::fs::read_to_string(config.data_dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let text = |k: &str| saved[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        Self {
            url: config.base.clone(),
            device_id: text("device_id").unwrap_or_else(random_id),
            webhook_id: text("webhook_id").filter(|_| text("url").as_deref() == Some(config.base.as_str())),
            push: saved["push"].as_bool().unwrap_or(false),
        }
    }

    fn save(&self, config: &Config) {
        let data = json!({ "url": self.url, "device_id": self.device_id, "webhook_id": self.webhook_id, "push": self.push });
        if let Err(e) = std::fs::create_dir_all(&config.data_dir).and_then(|_| std::fs::write(config.data_dir.join(FILE), data.to_string())) {
            eprintln!("appli compagnon : enregistrement non gardé ({e})");
        }
    }
}

/// Version du système, pour la fiche de l'appareil : Home Assistant en a besoin pour l'installer.
fn os_version() -> String {
    let (program, args): (&str, &[&str]) = match std::env::consts::OS {
        "windows" => ("cmd", &["/c", "ver"]),
        "macos" => ("sw_vers", &["-productVersion"]),
        _ => ("uname", &["-r"]),
    };
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        // Pas de fenêtre console qui s'ouvre et se ferme.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    version_number(&out)
}

/// Le numéro de version d'une sortie comme « Microsoft Windows [version 10.0.26100.1742] ».
fn version_number(out: &str) -> String {
    let number = out.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|s| s.contains('.')).unwrap_or(out.trim());
    if number.is_empty() { "inconnue".into() } else { number.to_string() }
}

/// Identifiant d'appareil aléatoire (32 chiffres hexadécimaux).
fn random_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut parts = [0u64; 2];
    for (i, part) in parts.iter_mut().enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.write_u32(std::process::id());
        h.write_usize(i);
        *part = h.finish();
    }
    format!("{:016x}{:016x}", parts[0], parts[1])
}

/// Maintenant, en millisecondes depuis 1970 (comme le `time` des événements).
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Date ISO 8601 en UTC d'un instant en millisecondes depuis 1970.
fn iso_utc(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Jours depuis 1970 → date du calendrier (algorithme de H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Un capteur de l'appareil.
trait Sensor {
    /// `unique_id` pour Home Assistant (avec le nom de l'appareil, il donne l'entité).
    fn id(&self) -> &'static str;
    /// Le capteur, pour `register_sensor` (`full`) ou `update_sensor_states`.
    fn sensor(&self, full: bool) -> Value;
}

/// Capteur « Presence » : présent, et ses attributs.
#[derive(Clone)]
struct Presence {
    present: bool,
    attributes: Value,
}

impl Presence {
    /// État tiré d'un événement `activity.*` ; `previous` garde la raison d'une absence en cours.
    fn from_event(event: &Value, previous: Option<&Presence>) -> Option<Self> {
        let kind = event["type"].as_str()?;
        if !kind.starts_with("activity.") {
            return None;
        }
        let data = &event["data"];
        let present = data["present"].as_bool()?;
        let mut attributes = json!({
            "idle_s": data["idle_s"],
            "locked": data["locked"].as_bool().unwrap_or(false),
            "last_seen": iso_utc(event["time"].as_u64().unwrap_or_default()),
        });
        if !present {
            let reason = data["reason"].as_str().map(String::from).or_else(|| previous.and_then(|p| p.attributes["reason"].as_str().map(String::from)));
            attributes["reason"] = reason.into();
        }
        Some(Self { present, attributes })
    }

    fn icon(&self) -> &'static str {
        match (self.present, self.attributes["reason"].as_str()) {
            (true, _) => "mdi:monitor-account",
            (false, Some("locked")) => "mdi:monitor-lock",
            (false, _) => "mdi:monitor-off",
        }
    }
}

impl Sensor for Presence {
    fn id(&self) -> &'static str {
        "presence"
    }

    fn sensor(&self, full: bool) -> Value {
        let mut sensor = json!({ "type": "binary_sensor", "unique_id": self.id(), "state": self.present, "icon": self.icon(), "attributes": self.attributes });
        if full {
            sensor["name"] = "Presence".into();
            sensor["device_class"] = "presence".into();
        }
        sensor
    }
}

/// Capteur « Active app » : l'appli au premier plan (`None` : inconnue), son exécutable, et
/// depuis quand (millisecondes depuis 1970).
#[derive(Clone, Debug)]
struct Foreground {
    app: Option<String>,
    exe: Option<String>,
    since: u64,
}

impl Foreground {
    /// Appli tirée d'un événement `window.focus` ou `window.none`. Le titre n'est jamais gardé.
    fn from_event(event: &Value) -> Option<Self> {
        let since = event["time"].as_u64().unwrap_or_else(now_ms);
        match event["type"].as_str()? {
            "window.focus" => {
                let data = &event["data"];
                let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
                // Dernier élément du chemin, qu'il vienne de Windows (`\`) ou d'ailleurs (`/`).
                let exe = data["path"].as_str().and_then(|p| p.rsplit(['/', '\\']).next()).filter(|n| !n.is_empty()).map(String::from);
                Some(Self { app: text(&data["app"]).or_else(|| exe.clone()), exe, since })
            }
            "window.none" => Some(Self { app: None, exe: None, since }),
            _ => None,
        }
    }

    /// Même appli, quelle que soit la fenêtre.
    fn same(&self, other: &Foreground) -> bool {
        self.app == other.app && self.exe == other.exe
    }
}

impl Sensor for Foreground {
    fn id(&self) -> &'static str {
        "active_app"
    }

    fn sensor(&self, full: bool) -> Value {
        let icon = if self.app.is_some() { "mdi:application-outline" } else { "mdi:application-off-outline" };
        let mut sensor = json!({
            "type": "sensor",
            "unique_id": self.id(),
            "state": self.app,
            "icon": icon,
            "attributes": { "exe": self.exe, "since": iso_utc(self.since) },
        });
        if full {
            sensor["name"] = "Active app".into();
        }
        sensor
    }
}

/// Capteur « Media » : le média en cours, le volume et l'écran du PC.
#[derive(Clone)]
struct MediaSensor(crate::pc::State);

impl Sensor for MediaSensor {
    fn id(&self) -> &'static str {
        "media"
    }

    fn sensor(&self, full: bool) -> Value {
        let icon = match self.0.status {
            "playing" => "mdi:play-circle-outline",
            "paused" => "mdi:pause-circle-outline",
            "off" => "mdi:monitor-off",
            _ => "mdi:monitor-speaker",
        };
        let mut sensor = json!({ "type": "sensor", "unique_id": self.id(), "state": self.0.status, "icon": icon, "attributes": self.0.attributes() });
        if full {
            sensor["name"] = "Media".into();
        }
        sensor
    }
}

/// Parle à Home Assistant : enregistrement, déclaration des capteurs, mises à jour.
struct Client<'a> {
    config: &'a Config,
    agent: ureq::Agent,
    registration: Registration,
    /// Capteurs déclarés depuis l'enregistrement (`unique_id`).
    declared: HashSet<&'static str>,
    /// Après un échec : pas de nouvel essai avant ce moment.
    retry_at: Option<Instant>,
    backoff: Duration,
}

impl Client<'_> {
    /// Fiche de l'appareil, commune à l'enregistrement et à sa mise à jour. `app_data` : le canal
    /// des notifications, si on les veut.
    fn device(&self) -> Value {
        let model = match std::env::consts::OS {
            "windows" => "PC Windows",
            "macos" => "Mac",
            "linux" => "PC Linux",
            other => other,
        };
        let app_data = if self.config.notify { json!({ "push_websocket_channel": true }) } else { json!({}) };
        json!({
            "app_version": env!("CARGO_PKG_VERSION"),
            "device_name": self.config.device_name,
            "manufacturer": "pooka",
            "model": model,
            "os_version": os_version(),
            "app_data": app_data,
        })
    }

    /// Enregistre l'appareil (`mobile_app`) et garde le webhook rendu.
    fn register(&mut self) -> Result<String, String> {
        let os = match std::env::consts::OS {
            "windows" => "Windows",
            "macos" => "macOS",
            "linux" => "Linux",
            other => other,
        };
        let mut body = self.device();
        body["device_id"] = self.registration.device_id.clone().into();
        body["app_id"] = "com.studiohalley.pooka".into();
        body["app_name"] = "pooka".into();
        body["os_name"] = os.into();
        body["supports_encryption"] = false.into();
        let url = format!("{}/api/mobile_app/registrations", self.config.base);
        let mut response = self.agent.post(&url).header("Authorization", format!("Bearer {}", self.config.token)).send_json(&body).map_err(|e| format!("{url} : {e}"))?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(format!("enregistrement refusé ({status}) : {text}"));
        }
        let webhook = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["webhook_id"].as_str().map(String::from)).ok_or_else(|| format!("réponse inattendue : {text}"))?;
        self.registration.webhook_id = Some(webhook.clone());
        self.registration.push = self.config.notify;
        self.registration.save(self.config);
        self.declared.clear();
        eprintln!("appli compagnon : appareil « {} » enregistré dans Home Assistant", self.config.device_name);
        Ok(webhook)
    }

    /// Appel du webhook ; `None` si Home Assistant ne le connaît plus (appareil supprimé).
    fn webhook(&self, webhook: &str, body: &Value) -> Result<Option<Value>, String> {
        let url = format!("{}/api/webhook/{webhook}", self.config.base);
        let mut response = self.agent.post(&url).send_json(body).map_err(|e| format!("webhook : {e}"))?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        // Webhook inconnu : 200 sans réponse ; appareil supprimé : 410.
        if status == 410 || ((200..300).contains(&status) && text.trim().is_empty()) {
            return Ok(None);
        }
        if !(200..300).contains(&status) {
            return Err(format!("webhook refusé ({status}) : {text}"));
        }
        Ok(Some(serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    /// Appel du webhook qui doit répondre. Juste après l'enregistrement (`fresh`), il est essayé
    /// le temps que l'appareil s'installe ; plus tard, un webhook muet veut dire que l'appareil a
    /// été supprimé : nouvel enregistrement au prochain essai.
    fn call(&mut self, webhook: &str, body: &Value, fresh: bool) -> Result<Value, String> {
        for i in 0..if fresh { SETTLE_TRIES } else { 1 } {
            if i > 0 {
                std::thread::sleep(SETTLE);
            }
            if let Some(answer) = self.webhook(webhook, body)? {
                return Ok(answer);
            }
        }
        if fresh {
            // Il garde ce webhook : un nouvel enregistrement serait ignoré (même appareil).
            return Err("l'appareil enregistré ne répond pas : voir Paramètres → Appareils et services → Mobile App dans Home Assistant".into());
        }
        self.registration.webhook_id = None;
        self.registration.save(self.config);
        Err("Home Assistant ne connaît plus l'appareil ; il sera enregistré de nouveau".into())
    }

    /// Pousse les capteurs, sauf pendant l'attente qui suit un échec. `may_register` : enregistrer
    /// l'appareil s'il ne l'est pas (pas à l'arrêt de Pooka).
    fn push(&mut self, sensors: &[&dyn Sensor], may_register: bool) -> Result<(), String> {
        self.guarded(|c| c.try_push(sensors, may_register))
    }

    /// Prépare l'appareil pour les notifications, sauf pendant l'attente qui suit un échec.
    fn prepare_push(&mut self) -> Result<(), String> {
        self.guarded(Self::try_prepare_push)
    }

    /// Vrai si l'appareil est enregistré pour les notifications.
    fn push_ready(&self) -> bool {
        self.registration.push && self.registration.webhook_id.is_some()
    }

    /// Enregistre l'appareil s'il ne l'est pas ; sinon, s'il l'a été sans le canal des
    /// notifications, met sa fiche à jour (Home Assistant crée alors l'action `notify`).
    fn try_prepare_push(&mut self) -> Result<(), String> {
        let Some(webhook) = self.registration.webhook_id.clone() else {
            return self.register().map(|_| ());
        };
        if !self.registration.push {
            self.call(&webhook, &json!({ "type": "update_registration", "data": self.device() }), false)?;
            self.registration.push = true;
            self.registration.save(self.config);
            eprintln!("appli compagnon : appareil « {} » prêt pour les notifications", self.config.device_name);
        }
        Ok(())
    }

    /// Déclenche un événement par le webhook. Home Assistant répond à vide, comme à un webhook
    /// inconnu : seul un 410 dit que l'appareil a été supprimé.
    fn fire(&mut self, event_type: &str, data: &Value) -> Result<(), String> {
        let webhook = self.registration.webhook_id.clone().ok_or("pas encore enregistré dans Home Assistant")?;
        let url = format!("{}/api/webhook/{webhook}", self.config.base);
        let body = json!({ "type": "fire_event", "data": { "event_type": event_type, "event_data": data } });
        let response = self.agent.post(&url).send_json(&body).map_err(|e| format!("webhook : {e}"))?;
        match response.status().as_u16() {
            200..=299 => Ok(()),
            410 => {
                self.registration.webhook_id = None;
                self.registration.save(self.config);
                Err("Home Assistant ne connaît plus l'appareil ; il sera enregistré de nouveau".into())
            }
            status => Err(format!("webhook refusé ({status})")),
        }
    }

    /// Un essai de `op`, sauf pendant l'attente qui suit un échec ; un échec allonge l'attente.
    fn guarded(&mut self, op: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<(), String> {
        if self.retry_at.is_some_and(|t| Instant::now() < t) {
            return Ok(());
        }
        match op(self) {
            Ok(()) => {
                self.retry_at = None;
                self.backoff = FIRST_BACKOFF;
                Ok(())
            }
            Err(e) => {
                self.retry_at = Some(Instant::now() + self.backoff);
                let wait = self.backoff.as_secs() / 60;
                self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                Err(format!("{e} (nouvel essai dans {wait} min)"))
            }
        }
    }

    /// Un essai : enregistre l'appareil au besoin, déclare les capteurs nouveaux (un par un), puis
    /// met les autres à jour (ensemble).
    fn try_push(&mut self, sensors: &[&dyn Sensor], may_register: bool) -> Result<(), String> {
        let (webhook, mut fresh) = match self.registration.webhook_id.clone() {
            Some(w) => (w, false),
            None if may_register => (self.register()?, true),
            None => return Err("pas encore enregistré dans Home Assistant".into()),
        };
        let (new, known): (Vec<&dyn Sensor>, Vec<&dyn Sensor>) = sensors.iter().copied().partition(|s| !self.declared.contains(s.id()));
        for sensor in new {
            self.call(&webhook, &json!({ "type": "register_sensor", "data": sensor.sensor(true) }), fresh)?;
            self.declared.insert(sensor.id());
            fresh = false;
        }
        if known.is_empty() {
            return Ok(());
        }
        let data: Vec<Value> = known.iter().map(|s| s.sensor(false)).collect();
        let answer = self.call(&webhook, &json!({ "type": "update_sensor_states", "data": data }), fresh)?;
        // Capteurs inconnus (supprimés à part) : redéclarés tout de suite.
        let lost: Vec<&dyn Sensor> = known.into_iter().filter(|s| answer[s.id()]["success"] == false).collect();
        if lost.is_empty() {
            return Ok(());
        }
        for sensor in &lost {
            self.declared.remove(sensor.id());
        }
        self.try_push(&lost, false)
    }
}

/// Les capteurs connus, pour un envoi.
fn sensors<'a>(presence: &'a Option<Presence>, app: &'a Option<Foreground>, media: &'a Option<MediaSensor>) -> Vec<&'a dyn Sensor> {
    let presence = presence.iter().map(|p| p as &dyn Sensor);
    presence.chain(app.iter().map(|a| a as &dyn Sensor)).chain(media.iter().map(|m| m as &dyn Sensor)).collect()
}

fn worker(config: &Config, rx: Receiver<Msg>, shared: &Shared) {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build().into();
    let mut client = Client { config, agent, registration: Registration::load(config), declared: HashSet::new(), retry_at: None, backoff: FIRST_BACKOFF };
    let mut presence: Option<Presence> = None;
    // L'appli envoyée, et celle qui doit encore tenir `APP_SETTLE` au premier plan.
    let mut app: Option<Foreground> = None;
    let mut pending: Option<(Foreground, Instant)> = None;
    let mut media: Option<MediaSensor> = None;
    loop {
        // Notifications : l'appareil s'y prépare dès le lancement, sans attendre un capteur.
        if config.notify && !client.push_ready() {
            if let Err(e) = client.prepare_push() {
                eprintln!("appli compagnon : {e}");
            }
        }
        let ready = client.registration.webhook_id.clone().filter(|_| config.notify && client.push_ready());
        *shared.lock().unwrap() = ready;
        // Réveil : quand l'appli en attente aura tenu au premier plan, ou au prochain essai des
        // notifications.
        let retry = client.retry_at.filter(|_| config.notify && !client.push_ready());
        let deadline = [pending.as_ref().map(|(_, at)| *at + APP_SETTLE), retry].into_iter().flatten().min();
        let first = match deadline {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(msg) => Some(msg),
                Err(_) => return,
            },
        };
        // Les événements arrivés entre-temps sont regroupés : seul le dernier état part.
        let (mut stop, mut changed) = (None, false);
        for msg in first.into_iter().chain(rx.try_iter()) {
            match msg {
                Msg::Event(event) => {
                    if let Some(p) = Presence::from_event(&event, presence.as_ref()) {
                        presence = Some(p);
                        changed = true;
                    }
                    if let Some(f) = Foreground::from_event(&event) {
                        // De retour à l'appli envoyée (après Alt+Tab…) : plus rien à attendre.
                        pending = if app.as_ref().is_some_and(|a| a.same(&f)) { None } else { Some((f, Instant::now())) };
                    }
                }
                Msg::Fire(event_type, data) => {
                    if let Err(e) = client.fire(&event_type, &data) {
                        eprintln!("appli compagnon : {event_type} non envoyé ({e})");
                    }
                }
                Msg::Media(state) => {
                    media = Some(MediaSensor(state));
                    changed = true;
                }
                Msg::Refresh => changed = true,
                Msg::Stop(reply) => stop = Some(reply),
            }
        }
        if let Some(reply) = stop {
            if let Some(p) = presence.as_mut() {
                p.present = false;
                p.attributes["reason"] = "stopped".into();
            }
            if app.is_some() {
                app = Some(Foreground { app: None, exe: None, since: now_ms() });
            }
            // Le volume et l'écran restent ce qu'ils étaient ; plus rien ne les pilote.
            if let Some(m) = media.as_mut() {
                m.0.status = "off";
            }
            let last = sensors(&presence, &app, &media);
            if !last.is_empty() {
                // À l'arrêt, un dernier envoi même pendant une attente, mais sans s'enregistrer.
                client.retry_at = None;
                if let Err(e) = client.push(&last, false) {
                    eprintln!("appli compagnon : derniers états non envoyés ({e})");
                }
            }
            let _ = reply.send(());
            return;
        }
        if pending.as_ref().is_some_and(|(_, at)| at.elapsed() >= APP_SETTLE) {
            app = pending.take().map(|(f, _)| f);
            changed = true;
        }
        if changed {
            if let Err(e) = client.push(&sensors(&presence, &app, &media), true) {
                eprintln!("appli compagnon : {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_du_systeme() {
        assert_eq!(version_number("\r\nMicrosoft Windows [version 10.0.26300.9711]\r\n"), "10.0.26300.9711");
        assert_eq!(version_number("15.6.1\n"), "15.6.1");
        assert_eq!(version_number("6.8.0-45-generic\n"), "6.8.0");
        assert_eq!(version_number(""), "inconnue");
    }

    #[test]
    fn dates_iso() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_792_811_297_910), "2026-10-24T03:08:17Z");
    }

    #[test]
    fn etat_tire_des_evenements() {
        let away = json!({ "type": "activity.away", "time": 0, "data": { "present": false, "reason": "locked", "idle_s": 3, "locked": true } });
        let s = Presence::from_event(&away, None).unwrap();
        assert!(!s.present);
        assert_eq!(s.icon(), "mdi:monitor-lock");
        // Un signe de vie pendant l'absence garde sa raison.
        let ping = json!({ "type": "activity.ping", "time": 0, "data": { "present": false, "idle_s": 63, "locked": true } });
        let p = Presence::from_event(&ping, Some(&s)).unwrap();
        assert_eq!(p.attributes["reason"], "locked");
        let back = json!({ "type": "activity.present", "time": 0, "data": { "present": true, "idle_s": 0, "locked": false, "away_s": 70 } });
        let b = Presence::from_event(&back, Some(&p)).unwrap();
        assert!(b.present && b.attributes.get("reason").is_none());
        assert_eq!(b.sensor(true)["device_class"], "presence");
        assert!(Presence::from_event(&json!({ "type": "window.focus", "data": {} }), None).is_none());
    }

    #[test]
    fn appli_tiree_des_evenements() {
        let focus = |app: &str, path: &str, window: &str| {
            json!({ "type": "window.focus", "time": 951_782_400_000u64, "data": { "app": app, "path": path, "pid": 4, "window": window, "title": "secret.docx" } })
        };
        let code = Foreground::from_event(&focus("Visual Studio Code", r"C:\Program Files\Microsoft VS Code\Code.exe", "HWND(1)")).unwrap();
        let sensor = code.sensor(true);
        assert_eq!(sensor["state"], "Visual Studio Code");
        assert_eq!(sensor["name"], "Active app");
        assert_eq!(sensor["attributes"], json!({ "exe": "Code.exe", "since": "2000-02-29T00:00:00Z" }));
        // Jamais le titre de la fenêtre.
        assert!(!sensor.to_string().contains("secret"));
        // Une autre fenêtre de la même appli ne change rien.
        let other = Foreground::from_event(&focus("Visual Studio Code", r"C:\Program Files\Microsoft VS Code\Code.exe", "HWND(2)")).unwrap();
        assert!(code.same(&other));
        // Sans nom d'appli : celui de l'exécutable.
        let unnamed = Foreground::from_event(&focus(" ", "/Applications/Safari.app/Contents/MacOS/Safari", "1")).unwrap();
        assert_eq!(unnamed.app.as_deref(), Some("Safari"));
        assert!(!code.same(&unnamed));
        // Plus de fenêtre active lisible : appli inconnue.
        let none = Foreground::from_event(&json!({ "type": "window.none", "time": 0, "data": {} })).unwrap();
        assert_eq!(none.sensor(false)["state"], Value::Null);
        assert!(none.sensor(false).get("name").is_none());
        assert!(Foreground::from_event(&json!({ "type": "activity.ping", "data": {} })).is_none());
    }

    /// Faux Home Assistant local : répond à l'enregistrement et au webhook, et passe le corps de
    /// chaque appel au test (celui d'un enregistrement dans `{ "registration": … }`). Comme le
    /// vrai, il répond à vide à `fire_event`.
    fn fake_home_assistant() -> (String, Receiver<Value>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
                        let mut length = 0;
                        loop {
                            let mut header = String::new();
                            reader.read_line(&mut header).unwrap();
                            let header = header.trim().to_ascii_lowercase();
                            if header.is_empty() {
                                break;
                            }
                            assert_ne!(header, "transfer-encoding: chunked", "corps attendu avec Content-Length");
                            if let Some(n) = header.strip_prefix("content-length:") {
                                length = n.trim().parse().unwrap();
                            }
                        }
                        let mut body = vec![0; length];
                        reader.read_exact(&mut body).unwrap();
                        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                        let answer = if path.ends_with("/registrations") {
                            json!({ "webhook_id": "w" })
                        } else if body["type"] == "update_sensor_states" {
                            let ids = body["data"].as_array().unwrap().iter().map(|s| (s["unique_id"].as_str().unwrap().to_string(), json!({ "success": true })));
                            Value::Object(ids.collect())
                        } else if body["type"] == "fire_event" {
                            Value::Null
                        } else {
                            json!({ "success": true })
                        };
                        let _ = tx.send(if path.ends_with("/registrations") { json!({ "registration": body }) } else { body });
                        let text = if answer.is_null() { String::new() } else { answer.to_string() };
                        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}", text.len()).unwrap();
                    }
                });
            }
        });
        (base, rx)
    }

    #[test]
    fn appli_envoyee_quand_elle_reste_au_premier_plan() {
        let (base, sent) = fake_home_assistant();
        let data_dir = std::env::temp_dir().join(format!("pooka-ha-test-{}", random_id()));
        let config = Config { base, token: "t".into(), device_name: "pooka test".into(), data_dir: data_dir.clone(), notify: false };
        let shared = Shared::default();
        let companion = Companion::start(config, shared.clone());
        let focus = |app: &str| json!({ "type": "window.focus", "time": now_ms(), "data": { "app": app, "path": format!(r"C:\{app}.exe") } });
        let next = || loop {
            let body = sent.recv_timeout(APP_SETTLE * 10).expect("rien envoyé à Home Assistant");
            if body.get("registration").is_none() {
                break body;
            }
            // Sans `notify`, ni canal des notifications ni webhook pour la session.
            assert_eq!(body["registration"]["app_data"], json!({}));
        };
        // Alt+Tab : seule l'appli où l'on s'arrête compte, une fois restée `APP_SETTLE`.
        companion.event(&focus("Explorateur"));
        std::thread::sleep(APP_SETTLE / 3);
        companion.event(&focus("Code"));
        let asked = Instant::now();
        let first = next();
        assert!(asked.elapsed() >= APP_SETTLE - Duration::from_millis(50));
        assert_eq!(first["type"], "register_sensor");
        assert_eq!(first["data"]["unique_id"], "active_app");
        assert_eq!(first["data"]["state"], "Code");
        // Passage éclair ailleurs, puis retour à Code : rien à envoyer.
        companion.event(&focus("Démarrer"));
        std::thread::sleep(APP_SETTLE / 3);
        companion.event(&focus("Code"));
        assert!(sent.recv_timeout(APP_SETTLE * 3).is_err());
        // Une autre appli qui reste : mise à jour.
        companion.event(&focus("Chrome"));
        let update = next();
        assert_eq!(update["type"], "update_sensor_states");
        assert_eq!(update["data"][0]["state"], "Chrome");
        // Arrêt de Pooka : appli inconnue.
        companion.stop();
        let last = next();
        assert_eq!(last["data"][0]["unique_id"], "active_app");
        assert_eq!(last["data"][0]["state"], Value::Null);
        assert!(shared.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(data_dir);
    }

    /// Le capteur « Media » : déclaré au premier état, mis à jour, renvoyé par
    /// `command_update_sensors`, et `off` à l'arrêt de Pooka (volume gardé).
    #[test]
    fn media_du_pc() {
        let (base, sent) = fake_home_assistant();
        let data_dir = std::env::temp_dir().join(format!("pooka-ha-test-{}", random_id()));
        let config = Config { base, token: "t".into(), device_name: "pooka test".into(), data_dir: data_dir.clone(), notify: false };
        let companion = Companion::start(config, Shared::default());
        let next = || loop {
            let body = sent.recv_timeout(Duration::from_secs(5)).expect("rien envoyé à Home Assistant");
            if body.get("registration").is_none() {
                break body;
            }
        };
        let state = crate::pc::State { status: "playing", title: Some("Clair de lune".into()), app_id: Some("Spotify.exe".into()), volume: Some(0.4), muted: Some(false), screen: Some("on"), ..Default::default() };
        companion.media(state.clone());
        let first = next();
        assert_eq!(first["type"], "register_sensor");
        assert_eq!(first["data"]["unique_id"], "media");
        assert_eq!(first["data"]["name"], "Media");
        assert_eq!(first["data"]["state"], "playing");
        assert_eq!(first["data"]["attributes"]["media_title"], "Clair de lune");
        assert_eq!(first["data"]["attributes"]["app_name"], "Spotify");
        assert_eq!(first["data"]["attributes"]["volume_level"], 0.4);
        companion.media(crate::pc::State { status: "paused", ..state });
        assert_eq!(next()["data"][0]["state"], "paused");
        companion.refresh();
        assert_eq!(next()["data"][0]["state"], "paused");
        companion.stop();
        let last = next();
        assert_eq!(last["data"][0]["state"], "off");
        assert_eq!(last["data"][0]["attributes"]["volume_level"], 0.4);
        let _ = std::fs::remove_dir_all(data_dir);
    }

    /// Attend que la session reçoive le webhook (appareil prêt pour les notifications).
    fn wait_ready(shared: &Shared) -> Option<String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(w) = shared.lock().unwrap().clone() {
                return Some(w);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// Avec `notify`, l'appareil s'enregistre dès le lancement, avec le canal des notifications,
    /// sans attendre un capteur ; le webhook va à la session. Un clic part par `fire_event`.
    #[test]
    fn notifications_des_le_lancement() {
        let (base, sent) = fake_home_assistant();
        let data_dir = std::env::temp_dir().join(format!("pooka-ha-test-{}", random_id()));
        let shared = Shared::default();
        let config = Config { base, token: "t".into(), device_name: "pooka test".into(), data_dir: data_dir.clone(), notify: true };
        let companion = Companion::start(config, shared.clone());
        let first = sent.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first["registration"]["app_data"], json!({ "push_websocket_channel": true }));
        assert_eq!(first["registration"]["app_id"], "com.studiohalley.pooka");
        assert_eq!(wait_ready(&shared).as_deref(), Some("w"));
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(data_dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(saved["push"], true);
        // Home Assistant répond à vide à `fire_event` : l'appareil reste connu.
        for _ in 0..2 {
            companion.fire("mobile_app_notification_action", json!({ "action": "OPEN", "message": "Garage" }));
            let fired = sent.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(fired, json!({ "type": "fire_event", "data": { "event_type": "mobile_app_notification_action", "event_data": { "action": "OPEN", "message": "Garage" } } }));
        }
        assert_eq!(shared.lock().unwrap().as_deref(), Some("w"));
        let _ = std::fs::remove_dir_all(data_dir);
    }

    /// Un appareil enregistré avant les notifications : sa fiche est mise à jour, une fois.
    #[test]
    fn appareil_mis_a_jour_pour_les_notifications() {
        let (base, sent) = fake_home_assistant();
        let data_dir = std::env::temp_dir().join(format!("pooka-ha-test-{}", random_id()));
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join(FILE), json!({ "url": base, "device_id": "d", "webhook_id": "ancien" }).to_string()).unwrap();
        let shared = Shared::default();
        let config = Config { base: base.clone(), token: "t".into(), device_name: "pooka test".into(), data_dir: data_dir.clone(), notify: true };
        let _companion = Companion::start(config, shared.clone());
        let update = sent.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(update["type"], "update_registration");
        assert_eq!(update["data"]["app_data"], json!({ "push_websocket_channel": true }));
        assert_eq!(update["data"]["device_name"], "pooka test");
        assert_eq!(wait_ready(&shared).as_deref(), Some("ancien"));
        // Relancé : plus rien à mettre à jour.
        let shared = Shared::default();
        let config = Config { base, token: "t".into(), device_name: "pooka test".into(), data_dir: data_dir.clone(), notify: true };
        let _again = Companion::start(config, shared.clone());
        assert_eq!(wait_ready(&shared).as_deref(), Some("ancien"));
        assert!(sent.recv_timeout(Duration::from_millis(300)).is_err());
        let _ = std::fs::remove_dir_all(data_dir);
    }
}

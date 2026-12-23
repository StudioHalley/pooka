//! Plugin Pooka : Home Assistant, par son API WebSocket.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP).
//! - Une seule liste d'entités (`menu`), et pour chacune la carte de son type :
//!   - lecteur (`media_player`) : pochette, titre, artiste, état, boutons ⏮ ⏯ ⏭ et curseur de
//!     volume. Un clic devient un service du lecteur de la carte ;
//!   - lumière qui se tamise (`supported_color_modes`) : Allumer / Éteindre et un curseur de
//!     luminosité (0 l'éteint) ;
//!   - thermostat (`climate`) : mode, température et consigne ; un bouton par autre mode
//!     (`hvac_modes`), un curseur de consigne (deux pour une plage, en mode chaud / froid) ;
//!   - serrure (`lock`) : Verrouiller, Déverrouiller (et Ouvrir la porte, si elle sait) ; ce qui
//!     ouvre la porte se confirme sur la carte (voir `arm`) ;
//!   - les autres : leur état, et le bouton qui convient à leur domaine.
//! - Notifications : l'action `notify.mobile_app_pooka_<pc>` de Home Assistant (appli compagnon,
//!   voir `companion`) arrive sur le canal des notifications (`mobile_app/push_notification_channel`)
//!   et fait agir l'avatar comme ses outils MCP (voir `push_messages`) : `message` (bulle),
//!   `title` (carte), et dans `data` : `emotion`, `seconds`, `move`, `resize`, `actions`
//!   (boutons, un clic renvoie `mobile_app_notification_action`), `progress`, `tag`, `sticky`.
//!   L'événement `pooka_notify` (`message`, `title`, `emotion`), plus ancien, fait parler tous
//!   les PC à la fois.
//! - Entités au menu : sous-menu « Maison » du menu de l'avatar. Chaque entité y a son sous-menu :
//!   l'action qui convient (Allumer / Éteindre, Ouvrir / Fermer, Lancer, Verrouiller, les modes
//!   d'un thermostat… selon le domaine),
//!   puis son état, qui ouvre sa carte (état en direct et même bouton). Un capteur : une ligne
//!   « nom · état ». Les lecteurs média y sont en tête (« Sonos Roam · en pause ») : le choix
//!   rouvre leur carte, même fermée par ×.
//! - Chaque carte a son mode d'affichage (`display`), que l'engrenage de la carte change : par
//!   défaut, un lecteur se montre à chaque événement (morceau, lecture qui démarre ou s'arrête),
//!   une entité seulement quand on l'ouvre depuis le menu. Ouverte depuis le menu (`open`), une
//!   carte reste jusqu'à ce qu'on la ferme. Le cœur décide ; le plugin envoie toutes les cartes.
//! - Présence au PC : capteur `binary_sensor.pooka_<pc>_presence`, tenu à jour d'après la source
//!   « activité » (événements `activity.*` auxquels le plugin s'abonne). Pooka s'enregistre comme
//!   appli compagnon (intégration `mobile_app`) : voir `companion`.
//! - Appli active : capteur `sensor.pooka_<pc>_active_app` du même appareil, d'après la source
//!   « fenêtre active » (`window.focus`, `window.none`) : le nom de l'appli, jamais le titre.
//! - Contrôle du PC (`remote_control`, Windows) : capteur `sensor.pooka_<pc>_media` (média en
//!   cours, volume, écran) et commandes reçues comme des notifications (`command_media`,
//!   `command_volume_level`, `command_screen_off`…, voir `pc`). L'intégration `pooka` de Home
//!   Assistant (`custom_components/pooka`) en fait un `media_player`. Les mêmes commandes au
//!   sous-menu « PC » (`pc:<id>`, voir `PC_MENU`), exécutées sur place.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   url           adresse de Home Assistant, par exemple http://192.168.1.10:8123/
//!   token         jeton d'accès longue durée (Profil → Sécurité dans Home Assistant)
//!   menu          entités, lecteurs compris, par exemple [light.cuisine, media_player.salon]
//!                 (facultatif ; au menu Réglages, une fenêtre où les cocher, voir `menu_options`)
//!   media_player  ancienne liste des lecteurs, à part : passée dans `menu` au lancement (voir
//!                 `migrate_players`)
//!   presence      présence au PC dans Home Assistant (facultatif ; `false` par défaut). Il faut
//!                 aussi la source : `activity: true` dans l'entrée du plugin context.
//!   active_app    appli au premier plan dans Home Assistant (facultatif ; `false` par défaut :
//!                 une chronologie des applis en dit long). La source est le plugin context.
//!   device_name   nom de l'appareil dans Home Assistant (facultatif ; « Pooka <nom du PC> »)
//!   notify        recevoir les notifications (`notify.mobile_app_…`) ; `true` par défaut
//!   remote_control Home Assistant pilote le PC : média, volume, écran (facultatif ; `false` par
//!                 défaut). Les commandes arrivent par les notifications : il faut `notify`.
//!   events        autres entités suivies, hors du menu (facultatif) : voir `ha.state`.
//!
//! Événement `ha.state` (pour les scripts Lua et les autres plugins) : une entité du menu ou de
//! `events` change d'état (pas un simple attribut). Données : `entity`, `name`, `from`, `to`,
//! `attributes` (ceux du nouvel état).
//!
//! Service `ha` (`pooka/service`, voir PLUGINS.md), pour les scripts Lua et les autres plugins, qui
//! n'ont pas besoin du jeton : `{ call, target?, data?, response? }` appelle une action de Home
//! Assistant (`light.toggle`) ; `{ state: entité }` rend l'état d'une entité, suivie ou non.
//!
//! La connexion part du PC vers Home Assistant : aucun port n'est ouvert. Elle est rétablie
//! toute seule si Home Assistant redémarre.

mod companion;
mod pc;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pooka_i18n::t;
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Le lecteur affiché n'a rien à montrer dans ces états : sa carte est retirée.
const HIDDEN: [&str; 4] = ["off", "unavailable", "unknown", "standby"];
/// Domaines qu'on ne propose pas pour le sous-menu « Maison » (voir `menu_options`).
const NOT_IN_MENU: [&str; 2] = ["automation", "script"];
/// Modes d'un thermostat, chacun avec son nom (`climate-…`) et son bouton (`hvac-…`).
const HVAC_MODES: [&str; 7] = ["off", "heat", "cool", "heat_cool", "auto", "dry", "fan_only"];
/// Services d'une serrure qui ouvrent la porte : un clic les demande, un second les confirme.
const CONFIRM: [&str; 2] = ["unlock", "open"];
/// Temps pour confirmer, après quoi la carte reprend ses boutons.
const CONFIRM_FOR: Duration = Duration::from_secs(15);
/// Consigne d'un thermostat changée par − / + : elle part à Home Assistant ce délai après le dernier
/// clic (plusieurs clics, un seul appel).
const TARGET_SETTLE: Duration = Duration::from_millis(700);
/// Partie, la consigne reste affichée jusqu'à ce que Home Assistant la confirme, au plus ce délai
/// (un thermostat sur pile peut mettre du temps à répondre).
const TARGET_HOLD: Duration = Duration::from_secs(20);
/// `supported_features` d'une serrure qui sait ouvrir la porte (pêne relâché).
const LOCK_OPEN: u64 = 1;
const SERVICES: [(&str, &str); 3] = [("previous", "media_previous_track"), ("play_pause", "media_play_pause"), ("next", "media_next_track")];
/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Attente d'un message de Home Assistant : entre deux, la session envoie les commandes en attente
/// (clics), qui partent donc au plus tard après ce délai.
const READ_TIMEOUT: Duration = Duration::from_millis(50);
const PING_EVERY: Duration = Duration::from_secs(30);
/// Abonnement au canal des notifications refusé : nouvel essai après ce délai.
const PUSH_RETRY: Duration = Duration::from_secs(60);
/// Une action demandée par un script répond quand Home Assistant l'a finie, au plus après ce délai :
/// une action longue (un script, un volet) est alors partie, sans qu'on sache comment elle finit.
const CALL_WAIT: Duration = Duration::from_secs(3);
/// Lecture d'un état par l'API REST.
const STATE_TIMEOUT: Duration = Duration::from_secs(4);
/// Notifications à boutons gardées pour leurs clics ; au-delà, la plus ancienne est oubliée.
const MAX_NOTICES: usize = 50;
/// Pas des éléments Volume − et Volume + du sous-menu « PC ».
const VOLUME_STEP: f64 = 0.05;
/// Éléments du sous-menu « PC » (avec `remote_control`) : id (`pc:<id>`), libellé.
const PC_MENU: [(&str, &str); 8] = [
    ("play_pause", "pc-play-pause"),
    ("next", "pc-next"),
    ("previous", "pc-previous"),
    ("volume_down", "pc-volume-down"),
    ("volume_up", "pc-volume-up"),
    ("mute", "pc-mute"),
    ("screen_off", "pc-screen-off"),
    ("lock", "pc-lock"),
];
/// Positions nommées de `move` (comme l'outil MCP).
const POSITIONS: [&str; 5] = ["top-left", "top-right", "bottom-left", "bottom-right", "center"];

struct Settings {
    base: String,
    token: String,
    /// Lecteurs média de la liste des entités : la carte d'un lecteur.
    players: Vec<String>,
    /// Les autres entités : la carte d'une entité.
    menu: Vec<String>,
    /// Entités hors du menu dont les changements sont publiés (`ha.state`).
    events: Vec<String>,
}

impl Settings {
    /// Entités suivies : lecteurs, menu et `events`, sans doublon.
    fn watched(&self) -> Vec<&String> {
        let mut all: Vec<&String> = Vec::new();
        for e in self.players.iter().chain(&self.menu).chain(&self.events) {
            if !all.contains(&e) {
                all.push(e);
            }
        }
        all
    }
}

/// L'événement `ha.state` d'un changement venu du déclencheur : seulement si l'état lui-même
/// change (un lecteur change d'attributs sans cesse : titre, volume…).
fn state_event(entity: &str, from: &Value, to: &Value) -> Option<Value> {
    let (old, new) = (from["state"].as_str(), to["state"].as_str()?);
    if old == Some(new) {
        return None;
    }
    let name = to["attributes"]["friendly_name"].as_str().unwrap_or(entity);
    Some(json!({ "entity": entity, "name": name, "from": old, "to": new, "attributes": to["attributes"] }))
}

/// Les entités des réglages (`menu`), lecteurs à part (voir `Settings`). L'ancienne clé
/// `media_player` compte aussi, le temps de la migration (`migrate_players`).
fn entity_lists(raw: &Value) -> (Vec<String>, Vec<String>) {
    let mut all = entities(&raw["menu"]);
    for player in entities(&raw["media_player"]) {
        if !all.contains(&player) {
            all.push(player);
        }
    }
    all.into_iter().partition(|e| e.starts_with("media_player."))
}

/// Les lecteurs de l'ancienne clé `media_player` passent dans `menu`, la liste des entités, où
/// « Sélectionner… » les coche avec les autres : ajoutés d'abord, puis retirés de l'ancienne clé,
/// pour ne rien perdre si Pooka s'arrête entre les deux.
fn migrate_players(raw: &Value) {
    let menu = entities(&raw["menu"]);
    for player in entities(&raw["media_player"]) {
        if !menu.contains(&player) {
            notify_pooka("notifications/pooka/config_add", json!({ "key": "menu", "value": player }));
        }
        notify_pooka("notifications/pooka/config_remove", json!({ "key": "media_player", "value": player }));
    }
}

/// Une entité ou une liste d'entités, dans les réglages.
fn entities(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    }
}

/// Connexion à Home Assistant. Seule la session lit et écrit sur la connexion : les clics lui
/// confient leurs commandes. (Partager la connexion sous un verrou faisait attendre un clic jusqu'à
/// 2,4 s : la lecture reprenait le verrou aussitôt rendu.)
struct Ha {
    /// Commandes à envoyer ; `None` hors connexion.
    outbox: Mutex<Option<Sender<Value>>>,
    next_id: AtomicU64,
    /// Dernier état connu des entités du menu.
    states: Mutex<HashMap<String, Value>>,
    /// Dernier sous-menu « Maison » envoyé à pooka.
    menu: Mutex<Option<Value>>,
    /// Serrures qui attendent la confirmation d'un service (voir `arm`) : le service, et depuis quand.
    armed: Mutex<HashMap<String, (String, Instant)>>,
    /// Webhook de l'appareil, quand il est prêt pour les notifications (tenu par `companion`).
    push: companion::Shared,
    /// Appli compagnon, si elle tourne : présence, appli active, clics sur les notifications.
    companion: OnceLock<companion::Companion>,
    /// Contrôle du PC, avec `remote_control` (Windows).
    pc: OnceLock<pc::Pc>,
    /// Notifications montrées en carte, par id de carte : de quoi répondre à leurs clics.
    notices: Mutex<Vec<(String, Value)>>,
    /// Consignes de thermostat réglées par − / + et pas encore confirmées (voir `nudge`).
    targets: Mutex<HashMap<String, Target>>,
    /// Actions demandées par `pooka_service` : par id du message, la requête de Pooka à qui répondre.
    calls: Mutex<HashMap<u64, (Value, Instant)>>,
}

/// Consigne choisie sur la carte d'un thermostat : affichée à la place de celle de Home Assistant
/// tant qu'il ne l'a pas confirmée.
#[derive(Clone, Copy, PartialEq)]
struct Target {
    value: f64,
    /// Dernier clic : l'appel part `TARGET_SETTLE` après.
    at: Instant,
    sent: bool,
}

impl Ha {
    fn new() -> Self {
        Ha {
            targets: Mutex::new(HashMap::new()),
            calls: Mutex::new(HashMap::new()),
            outbox: Mutex::new(None),
            next_id: AtomicU64::new(1),
            states: Mutex::new(HashMap::new()),
            menu: Mutex::new(None),
            armed: Mutex::new(HashMap::new()),
            push: Default::default(),
            companion: OnceLock::new(),
            pc: OnceLock::new(),
            notices: Mutex::new(Vec::new()),
        }
    }

    /// Confie une commande à la session ; renvoie son id. Hors connexion, elle est refusée plutôt
    /// que gardée : allumer une lumière une minute après le clic surprendrait.
    fn send(&self, mut msg: Value) -> Result<u64, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        msg["id"] = id.into();
        let outbox = self.outbox.lock().unwrap();
        let outbox = outbox.as_ref().ok_or("Home Assistant déconnecté")?;
        outbox.send(msg).map_err(|_| "Home Assistant déconnecté")?;
        Ok(id)
    }
}

/// Ce que montre la carte du lecteur, et ce qui compte comme un événement.
#[derive(Default)]
struct Player {
    card: Option<Value>,
    /// (en lecture, titre, artiste) : un changement fait apparaître la carte.
    key: Option<(bool, String, String)>,
}

fn send_pooka(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify_pooka(method: &str, params: Value) {
    send_pooka(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

/// État d'un lecteur, en clair ; un état inconnu de Pooka tel que Home Assistant le donne.
fn state_name(state: &str) -> String {
    let id = match state {
        "playing" => "state-playing",
        "paused" => "state-paused",
        "idle" => "state-idle",
        "buffering" => "state-buffering",
        "off" => "state-off",
        "standby" => "state-standby",
        "unavailable" => "state-unavailable",
        "unknown" => "state-unknown",
        other => return other.to_string(),
    };
    t!(id)
}

fn card_of(settings: &Settings, entity: &str, state: &Value) -> Value {
    let a = &state["attributes"];
    let s = state["state"].as_str().unwrap_or_default();
    let text = |k: &str| a[k].as_str().filter(|t| !t.is_empty()).map(String::from);
    let name = text("friendly_name").unwrap_or_else(|| entity.to_string());
    let mut details = vec![name.clone(), state_name(s)];
    let mut sliders = Vec::new();
    if let Some(volume) = a["volume_level"].as_f64() {
        let muted = a["is_volume_muted"].as_bool().unwrap_or(false);
        details.push(if muted { t!("player-muted") } else { t!("player-volume", percent = (volume * 100.0).round()) });
        sliders.push(json!({ "id": "volume", "value": (volume * 100.0).round(), "label": if muted { "🔇" } else { "🔊" } }));
    }
    let image = text("entity_picture").map(|p| if p.starts_with('/') { format!("{}{p}", settings.base) } else { p });
    let subtitle: Vec<String> = [text("media_artist"), text("media_album_name")].into_iter().flatten().collect();
    json!({
        "id": entity,
        "title": text("media_title").unwrap_or(name),
        "subtitle": subtitle.join(" · "),
        "body": details.join(" · "),
        "image": image,
        "actions": [
            { "id": "previous", "label": "⏮" },
            { "id": "play_pause", "label": if s == "playing" { "⏸" } else { "▶" } },
            { "id": "next", "label": "⏭" },
        ],
        "sliders": sliders,
        "display": "events",
    })
}

/// Nouvel état d'un lecteur : pousse sa carte si elle a changé, et le garde pour le menu.
fn update_player(settings: &Settings, ha: &Ha, player: &mut Player, entity: &str, state: Option<&Value>) {
    match state {
        Some(st) => ha.states.lock().unwrap().insert(entity.to_string(), st.clone()),
        None => ha.states.lock().unwrap().remove(entity),
    };
    let s = state.and_then(|st| st["state"].as_str()).unwrap_or("unavailable");
    let Some(state) = state.filter(|_| !HIDDEN.contains(&s)) else {
        if player.card.take().is_some() {
            notify_pooka("notifications/pooka/card", json!({ "card": { "id": entity, "remove": true } }));
        }
        player.key = None;
        return;
    };
    let card = card_of(settings, entity, state);
    let a = &state["attributes"];
    let key = (s == "playing", a["media_title"].as_str().unwrap_or_default().to_string(), a["media_artist"].as_str().unwrap_or_default().to_string());
    if player.card.as_ref() != Some(&card) {
        let event = player.key.as_ref() != Some(&key);
        notify_pooka("notifications/pooka/card", json!({ "card": card, "event": event }));
    }
    player.card = Some(card);
    player.key = Some(key);
}

fn domain(entity: &str) -> &str {
    entity.split('.').next().unwrap_or_default()
}

/// Un nombre avec le séparateur décimal de la langue (« 22,5 »).
fn number(value: &str) -> String {
    value.replace('.', &t!("decimal-separator"))
}

/// Nom (`climate-…`) ou bouton (`hvac-…`) d'un mode de thermostat ; un mode inconnu de Pooka tel
/// que Home Assistant le donne.
fn hvac_text(prefix: &str, mode: &str) -> String {
    if HVAC_MODES.contains(&mode) {
        t!(&format!("{prefix}-{mode}"))
    } else {
        mode.to_string()
    }
}

/// Mode d'un thermostat et ce qu'il fait : « chauffage », « chauffe ».
fn climate_mode(state: &Value) -> Vec<String> {
    let mut parts = vec![hvac_text("climate", state["state"].as_str().unwrap_or_default())];
    match state["attributes"]["hvac_action"].as_str() {
        Some("heating") => parts.push(t!("climate-heating")),
        Some("cooling") => parts.push(t!("climate-cooling")),
        _ => {}
    }
    parts
}

/// Un attribut en degrés : « 20,5° ».
fn degrees(a: &Value, key: &str) -> Option<String> {
    a[key].as_f64().map(|v| format!("{}°", number(&v.to_string())))
}

/// Consigne d'un thermostat : `temperature`, ou la plage « 19°–25° ».
fn climate_target(a: &Value) -> Option<String> {
    degrees(a, "temperature").or_else(|| Some(format!("{}–{}", degrees(a, "target_temp_low")?, degrees(a, "target_temp_high")?)))
}

/// État d'un thermostat : « chauffage · chauffe · 20,5° → 22° » (mode, ce qu'il fait, température
/// et consigne, ou plage de consignes).
fn climate_state(state: &Value) -> String {
    let a = &state["attributes"];
    let mut parts = climate_mode(state);
    match (degrees(a, "current_temperature"), climate_target(a)) {
        (Some(current), Some(target)) => parts.push(t!("climate-temperatures", current = current, target = target)),
        (current, target) => parts.extend(current.or(target)),
    }
    parts.join(" · ")
}

/// Thermostat qui suit une consigne (ni éteint ni injoignable).
fn climate_on(state: &Value) -> bool {
    !matches!(state["state"].as_str(), Some("off" | "unavailable" | "unknown") | None)
}

/// Les températures en gros sur la carte d'un thermostat : celle de la pièce, et la consigne (en
/// couleur, c'est elle qu'on règle) quand il est allumé.
fn climate_stats(state: &Value) -> Vec<Value> {
    let a = &state["attributes"];
    let mut stats: Vec<Value> = degrees(a, "current_temperature").map(|v| json!({ "value": v, "label": t!("climate-current") })).into_iter().collect();
    if climate_on(state) {
        stats.extend(climate_target(a).map(|v| json!({ "value": v, "label": t!("climate-target"), "accent": true })));
    }
    stats
}

/// Consigne après un clic sur − (`direction` -1) ou + (1), depuis `from` : au pas du thermostat
/// (`target_temp_step`, 0,5° sinon) et dans ses bornes, comme dans Home Assistant.
fn nudged(state: &Value, from: f64, direction: f64) -> f64 {
    let a = &state["attributes"];
    let step = a["target_temp_step"].as_f64().filter(|s| *s > 0.0).unwrap_or(0.5);
    let (min, max) = (a["min_temp"].as_f64().unwrap_or(7.0), a["max_temp"].as_f64().unwrap_or(35.0));
    let value = ((from + direction * step) / step).round() * step;
    (value.clamp(min, max) * 100.0).round() / 100.0
}

/// État lisible d'une entité du menu : « allumé », « 22,5 °C »…
fn entity_state(entity: &str, state: &Value) -> String {
    let s = state["state"].as_str().unwrap_or("unknown");
    let a = &state["attributes"];
    if let (Some(unit), Ok(_)) = (a["unit_of_measurement"].as_str(), s.parse::<f64>()) {
        return format!("{}\u{a0}{unit}", number(s));
    }
    if domain(entity) == "climate" && !matches!(s, "unavailable" | "unknown") {
        return climate_state(state);
    }
    let binary = entity.starts_with("binary_sensor.");
    let id = match s {
        "on" if binary => Some("entity-active"),
        "off" if binary => Some("entity-inactive"),
        "on" => Some("entity-on"),
        "off" => Some("entity-off"),
        "open" => Some("entity-open"),
        "opening" => Some("entity-opening"),
        "closed" => Some("entity-closed"),
        "closing" => Some("entity-closing"),
        "locked" => Some("entity-locked"),
        "unlocked" => Some("entity-unlocked"),
        "locking" => Some("entity-locking"),
        "unlocking" => Some("entity-unlocking"),
        "jammed" => Some("entity-jammed"),
        "home" => Some("entity-home"),
        "not_home" => Some("entity-not-home"),
        "unavailable" => Some("state-unavailable"),
        "unknown" => Some("state-unknown"),
        _ => None,
    };
    let text = id.map_or_else(|| s.to_string(), |id| t!(id));
    if let (Some(b), "on") = (a["brightness"].as_f64(), s) {
        return t!("entity-brightness", state = text, percent = (b / 2.55).round());
    }
    text
}

/// Actions qui conviennent à une entité du menu, selon son domaine et son état : (id, libellé).
/// L'id est un service du domaine, ou `hvac:<mode>` pour un thermostat (voir `service_call`).
fn entity_actions(entity: &str, state: &Value) -> Vec<(String, String)> {
    let s = state["state"].as_str().unwrap_or("unknown");
    let fixed = |list: &[(&str, &str)]| list.iter().map(|(id, label)| (id.to_string(), t!(label))).collect();
    match (domain(entity), s) {
        (_, "unavailable") => vec![],
        ("light" | "switch" | "fan" | "input_boolean", "on") => fixed(&[("turn_off", "action-turn-off")]),
        ("light" | "switch" | "fan" | "input_boolean", _) => fixed(&[("turn_on", "action-turn-on")]),
        ("cover", "open" | "opening") => fixed(&[("close_cover", "action-close")]),
        ("cover", _) => fixed(&[("open_cover", "action-open")]),
        ("script" | "scene", _) => fixed(&[("turn_on", "action-run")]),
        ("climate", "unknown") => vec![],
        // Les autres modes du thermostat, dans l'ordre de Home Assistant.
        ("climate", _) => {
            let modes = state["attributes"]["hvac_modes"].as_array().into_iter().flatten().filter_map(Value::as_str);
            modes.filter(|m| *m != s).map(|m| (format!("hvac:{m}"), hvac_text("hvac", m))).collect()
        }
        ("lock", "locked" | "unlocked" | "jammed" | "open") => {
            let mut actions: Vec<(String, String)> = match s {
                "locked" => fixed(&[("unlock", "action-unlock")]),
                "jammed" => fixed(&[("lock", "action-lock"), ("unlock", "action-unlock")]),
                _ => fixed(&[("lock", "action-lock")]),
            };
            let features = state["attributes"]["supported_features"].as_u64().unwrap_or(0);
            if features & LOCK_OPEN != 0 && s != "open" {
                actions.push(("open".into(), t!("action-unlatch")));
            }
            actions
        }
        _ => vec![],
    }
}

/// Appel de service d'une action de carte ou du menu (voir `entity_actions`).
fn service_call(entity: &str, action: &str) -> Value {
    let (service, data) = match action.split_once(':') {
        Some(("hvac", mode)) => ("set_hvac_mode", json!({ "hvac_mode": mode })),
        _ => (action, json!({})),
    };
    json!({ "type": "call_service", "domain": domain(entity), "service": service, "service_data": data, "target": { "entity_id": entity } })
}

/// Une lumière qui se tamise : un de ses modes de couleur va au-delà d'allumé / éteint (`onoff`).
/// Sans `supported_color_modes` (vieille intégration), une luminosité connue suffit.
fn dimmable(entity: &str, state: &Value) -> bool {
    let a = &state["attributes"];
    entity.starts_with("light.")
        && match a["supported_color_modes"].as_array() {
            Some(modes) => modes.iter().any(|m| m.as_str().is_some_and(|m| m != "onoff")),
            None => a["brightness"].is_number(),
        }
}

/// Curseurs de consigne d'un thermostat allumé en mode plage : `target_temp_low` (🔥, chauffer
/// jusqu'à) et `target_temp_high` (❄, refroidir à partir de), bornés comme dans Home Assistant.
/// Une consigne seule se règle par − et + (voir `climate_buttons`).
fn climate_sliders(state: &Value) -> Vec<Value> {
    let a = &state["attributes"];
    if !climate_on(state) || a["temperature"].is_number() {
        return vec![];
    }
    let (min, max) = (a["min_temp"].as_f64().unwrap_or(7.0), a["max_temp"].as_f64().unwrap_or(35.0));
    let step = a["target_temp_step"].as_f64().unwrap_or(0.5);
    let slider = |id: &str, label: &str| a[id].as_f64().map(|v| json!({ "id": id, "value": v, "min": min, "max": max, "step": step, "label": label, "unit": "°" }));
    [slider("target_temp_low", "🔥"), slider("target_temp_high", "❄")].into_iter().flatten().collect()
}

/// − et + d'un thermostat allumé qui suit une consigne seule (voir `nudge`).
fn climate_buttons(state: &Value) -> Vec<Value> {
    if !climate_on(state) || !state["attributes"]["temperature"].is_number() {
        return vec![];
    }
    vec![json!({ "id": "temp_down", "label": "−" }), json!({ "id": "temp_up", "label": "+" })]
}

/// Carte d'une entité du menu : état, les boutons qui conviennent à son domaine, le curseur de
/// luminosité d'une lumière qui se tamise (à 0 quand elle est éteinte). Un thermostat montre en
/// gros la température et la consigne, qui se règle par − et +. Par défaut, elle ne se montre que
/// si on l'ouvre depuis le menu.
fn entity_card(entity: &str, state: &Value) -> Value {
    let name = state["attributes"]["friendly_name"].as_str().unwrap_or(entity);
    let mut sliders = Vec::new();
    if dimmable(entity, state) && state["state"] != "unavailable" {
        let level = if state["state"] == "on" { (state["attributes"]["brightness"].as_f64().unwrap_or(255.0) / 2.55).round() } else { 0.0 };
        sliders.push(json!({ "id": "brightness", "value": level, "label": "☀" }));
    }
    let mut actions: Vec<Value> = entity_actions(entity, state).iter().map(|(id, label)| json!({ "id": id, "label": label })).collect();
    let mut card = json!({ "id": entity, "title": name, "subtitle": entity_state(entity, state), "display": "hidden" });
    if domain(entity) == "climate" && !matches!(state["state"].as_str(), Some("unavailable" | "unknown") | None) {
        sliders = climate_sliders(state);
        actions.splice(0..0, climate_buttons(state));
        card["subtitle"] = climate_mode(state).join(" · ").into();
        card["stats"] = climate_stats(state).into();
    }
    card["actions"] = actions.into();
    card["sliders"] = sliders.into();
    card
}

/// L'état tel que la carte le montre : la consigne choisie par − / + tant que Home Assistant ne
/// l'a pas confirmée.
fn shown_state(ha: &Ha, entity: &str, state: &Value) -> Value {
    let mut state = state.clone();
    if let Some(target) = ha.targets.lock().unwrap().get(entity) {
        state["attributes"]["temperature"] = target.value.into();
    }
    state
}

/// Clic sur − ou + d'un thermostat : la carte montre aussitôt la nouvelle consigne, qui part à Home
/// Assistant `TARGET_SETTLE` après le dernier clic. Sans confirmation de Home Assistant dans
/// `TARGET_HOLD`, la carte reprend sa consigne à lui.
fn nudge(ha: &'static Ha, entity: &str, direction: f64) -> Result<String, String> {
    let state = ha.states.lock().unwrap().get(entity).cloned().ok_or("état inconnu : Home Assistant est-il joignable ?")?;
    let from = ha.targets.lock().unwrap().get(entity).map(|t| t.value).or_else(|| state["attributes"]["temperature"].as_f64()).ok_or("pas de consigne")?;
    let value = nudged(&state, from, direction);
    let at = Instant::now();
    ha.targets.lock().unwrap().insert(entity.to_string(), Target { value, at, sent: false });
    send_card(ha, entity);
    let entity = entity.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(TARGET_SETTLE);
        let ours = |t: Option<&mut Target>| t.filter(|t| t.at == at).map(|t| t.sent = true).is_some();
        if !ours(ha.targets.lock().unwrap().get_mut(&entity)) {
            return; // un clic plus récent s'en charge
        }
        let sent = slider_call(&entity, "temperature", &json!(value), None).and_then(|call| ha.send(call));
        if let Err(e) = sent {
            eprintln!("consigne de {entity} : {e}");
            ha.targets.lock().unwrap().remove(&entity);
            send_card(ha, &entity);
            return;
        }
        std::thread::sleep(TARGET_HOLD);
        let expired = {
            let mut targets = ha.targets.lock().unwrap();
            targets.get(&entity).is_some_and(|t| t.at == at) && targets.remove(&entity).is_some()
        };
        if expired {
            send_card(ha, &entity);
        }
    });
    Ok(format!("Consigne : {value}°."))
}

/// Carte d'une serrure qui attend la confirmation de `service` (`unlock`, `open`) : Confirmer ou
/// Annuler à la place de ses boutons.
fn confirm_card(entity: &str, state: &Value, service: &str) -> Value {
    let mut card = entity_card(entity, state);
    card["body"] = if service == "open" { t!("confirm-open") } else { t!("confirm-unlock") }.into();
    card["actions"] = json!([{ "id": format!("confirm:{service}"), "label": t!("action-confirm") }, { "id": "cancel", "label": t!("action-cancel") }]);
    card
}

/// Service d'un curseur relâché : luminosité d'une lumière (de 0 à 100, 0 l'éteint), volume d'un
/// lecteur (de 0 à 100), consigne d'un thermostat (en degrés). Une consigne de la plage part avec
/// l'autre, prise dans `state` : Home Assistant veut les deux.
fn slider_call(entity: &str, slider: &str, value: &Value, state: Option<&Value>) -> Result<Value, String> {
    let value = value.as_f64().ok_or("valeur du curseur absente")?;
    let percent = value.clamp(0.0, 100.0).round();
    let (domain, service, data) = match slider {
        "brightness" if percent == 0.0 => ("light", "turn_off", json!({})),
        "brightness" => ("light", "turn_on", json!({ "brightness_pct": percent as u64 })),
        "volume" => ("media_player", "volume_set", json!({ "volume_level": percent / 100.0 })),
        "temperature" => ("climate", "set_temperature", json!({ "temperature": value })),
        "target_temp_low" | "target_temp_high" => {
            let other = if slider == "target_temp_low" { "target_temp_high" } else { "target_temp_low" };
            let kept = state.and_then(|s| s["attributes"][other].as_f64()).ok_or("autre consigne inconnue")?;
            let mut data = serde_json::Map::new();
            data.insert(slider.into(), value.into());
            data.insert(other.into(), kept.into());
            ("climate", "set_temperature", Value::Object(data))
        }
        other => return Err(format!("curseur inconnu : {other}")),
    };
    Ok(json!({ "type": "call_service", "domain": domain, "service": service, "service_data": data, "target": { "entity_id": entity } }))
}

/// Carte à envoyer pour le nouvel état d'une entité du menu, et si c'est un événement (son état a
/// changé, pas seulement un attribut) ; `None` si sa carte ne change pas.
fn entity_update(entity: &str, previous: Option<&Value>, state: &Value) -> Option<(Value, bool)> {
    let card = entity_card(entity, state);
    if previous.is_some_and(|p| entity_card(entity, p) == card) {
        return None;
    }
    Some((card, previous.is_some_and(|p| p["state"] != state["state"])))
}

/// Domaines dont l'action du menu est une bascule : allumer ou éteindre, ouvrir ou fermer.
const TOGGLES: [&str; 5] = ["light", "switch", "fan", "input_boolean", "cover"];

/// Élément du sous-menu « Maison » pour une entité. Avec des actions : un sous-menu, actions en
/// tête (id `entité/service`, pour qu'Entrée après le filtre les lance) puis l'état, qui ouvre la
/// carte. Sans action (capteur) : une ligne « nom · état » qui ouvre la carte.
///
/// Une bascule garde le même id quel que soit l'état (`entité/toggle`) ; seul son libellé suit
/// (« Allumer », « Éteindre ») : le double-clic de l'avatar ou une télécommande qui la visent
/// marchent dans les deux sens.
fn entity_item(entity: &str, state: Option<&Value>) -> Value {
    let Some(state) = state else { return json!({ "id": entity, "label": entity }) };
    let name = state["attributes"]["friendly_name"].as_str().unwrap_or(entity);
    let actions = entity_actions(entity, state);
    if actions.is_empty() {
        return json!({ "id": entity, "label": format!("{name} · {}", entity_state(entity, state)) });
    }
    let toggle = TOGGLES.contains(&domain(entity)) && actions.len() == 1;
    let mut items: Vec<Value> =
        actions.iter().map(|(action, label)| json!({ "id": format!("{entity}/{}", if toggle { "toggle" } else { action }), "label": label })).collect();
    items.push(json!({ "id": entity, "label": t!("entity-state-line", state = entity_state(entity, state)) }));
    json!({ "label": name, "items": items })
}

/// Élément du sous-menu « Maison » pour un lecteur : « nom · état », qui rouvre sa carte.
fn player_item(entity: &str, state: Option<&Value>) -> Value {
    let Some(state) = state else { return json!({ "id": entity, "label": entity }) };
    let name = state["attributes"]["friendly_name"].as_str().unwrap_or(entity);
    json!({ "id": entity, "label": format!("{name} · {}", state_name(state["state"].as_str().unwrap_or("unknown"))) })
}

/// Sous-menu « Maison » : les lecteurs, puis les entités du menu, avec les noms donnés dans Home
/// Assistant quand on les connaît. N'est renvoyé à Pooka que s'il a changé : les capteurs bougent
/// souvent.
fn send_menu(settings: &Settings, ha: &Ha) {
    let mut submenus = Vec::new();
    if !settings.players.is_empty() || !settings.menu.is_empty() {
        let items: Vec<Value> = {
            let states = ha.states.lock().unwrap();
            let players = settings.players.iter().map(|e| player_item(e, states.get(e)));
            players.chain(settings.menu.iter().map(|e| entity_item(e, states.get(e)))).collect()
        };
        submenus.push(json!({ "label": t!("menu-home"), "items": items }));
    }
    if ha.pc.get().is_some() {
        let items: Vec<Value> = PC_MENU.iter().map(|(id, label)| json!({ "id": format!("pc:{id}"), "label": t!(label) })).collect();
        submenus.push(json!({ "label": t!("menu-pc"), "items": items }));
    }
    if submenus.is_empty() {
        return;
    }
    let menu = json!({ "items": submenus });
    let mut sent = ha.menu.lock().unwrap();
    if sent.as_ref() != Some(&menu) {
        notify_pooka("notifications/pooka/menu", menu.clone());
        *sent = Some(menu);
    }
}

/// Nouvel état d'une entité du menu : sa carte suit (le cœur la montre selon son mode). Une
/// serrure qui change d'état n'attend plus de confirmation ; sinon, elle la demande toujours.
fn update_entity(ha: &Ha, entity: &str, state: &Value) {
    let previous = ha.states.lock().unwrap().insert(entity.to_string(), state.clone());
    if previous.as_ref().is_some_and(|p| p["state"] != state["state"]) {
        ha.armed.lock().unwrap().remove(entity);
    }
    // Consigne envoyée par − / + : confirmée, Home Assistant la montre lui-même.
    {
        let mut targets = ha.targets.lock().unwrap();
        let confirmed = targets.get(entity).is_some_and(|t| t.sent && state["attributes"]["temperature"].as_f64().is_some_and(|v| (v - t.value).abs() < 1e-6));
        if confirmed {
            targets.remove(entity);
        }
    }
    let (previous, state) = (previous.map(|p| shown_state(ha, entity, &p)), &shown_state(ha, entity, state));
    if let Some((card, event)) = entity_update(entity, previous.as_ref(), state) {
        let card = match ha.armed.lock().unwrap().get(entity) {
            Some((service, _)) => confirm_card(entity, state, service),
            None => card,
        };
        notify_pooka("notifications/pooka/card", json!({ "card": card, "event": event }));
    }
}

/// Premier clic sur ce qui ouvre une porte (`CONFIRM`) : la carte de la serrure s'ouvre et demande
/// confirmation (voir `confirm_card`). Sans réponse dans `CONFIRM_FOR`, elle reprend ses boutons.
fn arm(ha: &'static Ha, entity: &str, service: &str) -> Result<String, String> {
    let state = ha.states.lock().unwrap().get(entity).cloned().ok_or("état inconnu : Home Assistant est-il joignable ?")?;
    let at = Instant::now();
    ha.armed.lock().unwrap().insert(entity.to_string(), (service.to_string(), at));
    notify_pooka("notifications/pooka/card", json!({ "card": confirm_card(entity, &state, service), "open": true }));
    let entity = entity.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(CONFIRM_FOR);
        if disarm(ha, &entity, |(_, since)| *since == at).is_some() {
            send_card(ha, &entity);
        }
    });
    Ok("Confirmation demandée.".into())
}

/// Retire la demande de confirmation d'une serrure si `which` la reconnaît, et la renvoie.
fn disarm(ha: &Ha, entity: &str, which: impl Fn(&(String, Instant)) -> bool) -> Option<(String, Instant)> {
    let mut armed = ha.armed.lock().unwrap();
    if armed.get(entity).is_some_and(which) {
        armed.remove(entity)
    } else {
        None
    }
}

/// Renvoie la carte d'une entité d'après son dernier état connu.
fn send_card(ha: &Ha, entity: &str) {
    let state = ha.states.lock().unwrap().get(entity).cloned();
    if let Some(state) = state {
        notify_pooka("notifications/pooka/card", json!({ "card": entity_card(entity, &shown_state(ha, entity, &state)) }));
    }
}

/// Événement `pooka_notify` : une bulle, ou une carte s'il a un titre.
fn on_notify(data: &Value) {
    let Some(message) = data["message"].as_str().filter(|m| !m.trim().is_empty()) else { return };
    let emotion = data["emotion"].as_str();
    let command = match data["title"].as_str() {
        Some(title) => json!({ "kind": "card", "title": title, "body": message, "choices": [], "seconds": 15, "emotion": emotion }),
        None => json!({ "kind": "say", "text": message, "emotion": emotion }),
    };
    notify_pooka("notifications/pooka/command", command);
}

/// Taille de `resize` : `200` (pixels), `"150%"` (de la taille actuelle), ou comme l'outil MCP
/// `{ size }` / `{ percent }`. Renvoie (taille, relative).
fn resize_of(v: &Value) -> Option<(f64, bool)> {
    let (size, relative) = match v {
        Value::Number(n) => (n.as_f64()?, false),
        Value::String(s) => match s.trim().strip_suffix('%') {
            Some(pct) => (pct.trim().parse().ok()?, true),
            None => (s.trim().parse().ok()?, false),
        },
        Value::Object(o) => match (o.get("size").and_then(Value::as_f64), o.get("percent").and_then(Value::as_f64)) {
            (Some(px), _) => (px, false),
            (_, Some(pct)) => (pct, true),
            _ => return None,
        },
        _ => return None,
    };
    (size.is_finite() && size > 0.0).then_some((size, relative))
}

/// Place de `move` : une position nommée, `"x,y"`, ou comme l'outil MCP `{ to }` / `{ x, y }`.
fn position_of(v: &Value) -> Option<String> {
    let xy = |x: &Value, y: &Value| Some(format!("{},{}", x.as_f64()?.round(), y.as_f64()?.round()));
    match v {
        Value::String(s) => {
            let s = s.trim();
            let pair = s.split_once(',').is_some_and(|(x, y)| x.trim().parse::<i32>().is_ok() && y.trim().parse::<i32>().is_ok());
            (POSITIONS.contains(&s) || pair).then(|| s.to_string())
        }
        Value::Object(o) => match o.get("to") {
            Some(to) => position_of(to),
            None => xy(o.get("x")?, o.get("y")?),
        },
        _ => None,
    }
}

/// Barre d'une notification, à la façon des applis compagnon Android : `progress` sur
/// `progress_max` (100 par défaut), `progress_indeterminate` ; `-1` la retire.
fn progress_of(data: &Value) -> Option<Value> {
    let done = data["progress"].as_f64().filter(|p| *p >= 0.0)?;
    if data["progress_indeterminate"].as_bool().unwrap_or(false) {
        return Some(json!({ "value": null, "state": "running" }));
    }
    let max = data["progress_max"].as_f64().filter(|m| *m > 0.0).unwrap_or(100.0);
    let value = (done / max).clamp(0.0, 1.0);
    Some(json!({ "value": value, "state": if value >= 1.0 { "done" } else { "running" } }))
}

/// Ce qu'une notification de Home Assistant (`notify.mobile_app_…`) fait faire à l'avatar, comme
/// ses outils MCP : `resize`, puis `move` (la bulle part de la nouvelle place), puis `message` en
/// bulle (`say`), ou en carte (`card`) avec un `title`, des `actions`, une barre (`progress`) ou
/// un `tag` ; enfin `emotion` (avec la bulle, ou seule pour `seconds`, 3 par défaut). Un message
/// vide ou `command_…` (commande d'une appli compagnon Android, dans un groupe `notify`) ne dit
/// rien. `clear_notification` retire la carte du même `tag`.
fn push_messages(n: &Value, card: &str) -> Vec<(&'static str, Value)> {
    let data = &n["data"];
    let message = n["message"].as_str().unwrap_or_default().trim();
    if message == "clear_notification" {
        return vec![("notifications/pooka/card", json!({ "card": { "id": card, "remove": true } }))];
    }
    let command = |c: Value| ("notifications/pooka/command", c);
    let mut out = Vec::new();
    if let Some((size, relative)) = resize_of(&data["resize"]) {
        out.push(command(json!({ "kind": "resize", "size": size, "relative": relative })));
    }
    if let Some(to) = position_of(&data["move"]) {
        out.push(command(json!({ "kind": "move", "to": to })));
    }
    let emotion = data["emotion"].as_str().map(str::trim).filter(|e| !e.is_empty());
    let title = n["title"].as_str().map(str::trim).filter(|t| !t.is_empty());
    let actions: Vec<Value> = data["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let id = a["action"].as_str().filter(|id| !id.is_empty())?;
            Some(json!({ "id": format!("action:{id}"), "label": a["title"].as_str().unwrap_or(id) }))
        })
        .collect();
    let progress = progress_of(data);
    // Notification critique, comme pour les applis compagnon (iOS : `interruption-level` ; `urgent`
    // directement) : elle passe même en « Ne pas déranger ».
    let urgent = data["urgent"] == true || data["push"]["interruption-level"] == "critical";
    let silent = message.is_empty() || message.starts_with("command_");
    let mut said = false;
    if !silent {
        if title.is_some() || !actions.is_empty() || progress.is_some() || data["tag"].is_string() {
            let (head, body) = title.map_or((message, ""), |t| (t, message));
            let sticky = !actions.is_empty() || data["sticky"].as_bool().unwrap_or(false);
            let mut c = json!({ "id": card, "title": head, "body": body, "actions": actions, "menu": [{ "id": "close", "label": t!("notice-close") }] });
            if let Some(p) = progress {
                c["progress"] = p;
            }
            out.push(("notifications/pooka/card", json!({ "card": c, "event": true, "open": sticky, "urgent": urgent })));
        } else {
            out.push(command(json!({ "kind": "say", "text": message, "emotion": emotion, "urgent": urgent })));
            said = true;
        }
    }
    if let Some(emotion) = emotion.filter(|_| !said) {
        out.push(command(json!({ "kind": "emote", "emotion": emotion, "seconds": data["seconds"].as_f64().unwrap_or(3.0) })));
    }
    out
}

/// Commande d'une notification (`message: command_…`) : une commande du PC (voir `pc::parse`), si
/// `remote_control` est réglé, ou `command_update_sensors` (renvoyer les capteurs). Les autres
/// (commandes Android, dans un groupe `notify`) ne font rien.
fn run_command(ha: &Ha, n: &Value) {
    let message = n["message"].as_str().unwrap_or_default().trim();
    if !message.starts_with("command_") {
        return;
    }
    if message == "command_update_sensors" {
        if let Some(c) = ha.companion.get() {
            c.refresh();
        }
        return;
    }
    match pc::parse(message, &n["data"]) {
        Ok(None) => {}
        Err(e) => eprintln!("commande de Home Assistant refusée : {e}"),
        Ok(Some(command)) => match ha.pc.get() {
            Some(pc) => pc.run(command),
            None => eprintln!("{message} ignoré : le contrôle du PC est désactivé (remote_control)"),
        },
    }
}

/// Une notification arrive sur le canal : sa carte a l'id de son `tag` (une suivante du même
/// `tag` la remplace), sinon un id à elle. Celles qui ont une carte sont gardées pour leurs clics.
fn on_push(ha: &Ha, n: &Value) {
    run_command(ha, n);
    let card = match n["data"]["tag"].as_str().filter(|t| !t.is_empty()) {
        Some(tag) => format!("notify:{tag}"),
        None => format!("notify:{}", ha.next_id.fetch_add(1, Ordering::Relaxed)),
    };
    let messages = push_messages(n, &card);
    {
        let mut notices = ha.notices.lock().unwrap();
        notices.retain(|(c, _)| *c != card);
        if messages.iter().any(|(m, p)| *m == "notifications/pooka/card" && p["card"]["remove"] != true) {
            notices.push((card, n.clone()));
            if notices.len() > MAX_NOTICES {
                notices.remove(0);
            }
        }
    }
    for (method, params) in messages {
        notify_pooka(method, params);
    }
}

/// Données des événements renvoyés à Home Assistant pour une notification, comme les applis
/// compagnon : `message`, `title`, `tag`, et l'`action` cliquée.
fn notice_event(n: &Value, action: Option<&str>) -> Value {
    let mut data = json!({ "message": n["message"] });
    for (key, value) in [("title", &n["title"]), ("tag", &n["data"]["tag"])] {
        if !value.is_null() {
            data[key] = value.clone();
        }
    }
    if let Some(action) = action {
        data["action"] = action.into();
    }
    data
}

/// Clic sur une carte de notification : un bouton (`action:<id>`) renvoie
/// `mobile_app_notification_action`, le × (`close`) `mobile_app_notification_cleared`. La carte
/// s'en va.
fn notice_action(ha: &Ha, card: &str, action: &str) -> Result<String, String> {
    let event = match action {
        "close" => ("mobile_app_notification_cleared", None),
        a => ("mobile_app_notification_action", Some(a.strip_prefix("action:").ok_or(format!("action inconnue : {a}"))?)),
    };
    let notice = {
        let mut notices = ha.notices.lock().unwrap();
        let i = notices.iter().position(|(c, _)| c == card);
        i.map(|i| notices.remove(i).1)
    };
    notify_pooka("notifications/pooka/card", json!({ "card": { "id": card, "remove": true } }));
    let notice = notice.ok_or(format!("notification oubliée : {card}"))?;
    let companion = ha.companion.get().ok_or("appli compagnon arrêtée")?;
    companion.fire(event.0, notice_event(&notice, event.1));
    Ok("Fait.".into())
}

fn read_json(socket: &mut Socket) -> Result<Value, String> {
    let msg = socket.read().map_err(|e| e.to_string())?;
    serde_json::from_str(msg.to_text().unwrap_or_default()).map_err(|e| e.to_string())
}

/// Réponse à une demande `pooka_service`.
fn service_reply(id: Value, result: Result<Value, String>) -> Value {
    let result = match result {
        Ok(value) => json!({ "content": [], "structuredContent": value, "isError": false }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Message d'appel d'une action : `call` (`light.toggle`), `target` (une entité, une liste, ou un
/// objet comme `{ area_id }`), `data`, `response` (l'action rend quelque chose).
fn call_message(request: &Value) -> Result<Value, String> {
    let call = request["call"].as_str().unwrap_or_default();
    let (domain, service) = call.split_once('.').filter(|(d, s)| !d.is_empty() && !s.is_empty()).ok_or_else(|| t!("service-bad-call", call = call))?;
    let mut msg = json!({ "type": "call_service", "domain": domain, "service": service });
    match &request["target"] {
        Value::Null => {}
        target @ Value::Object(_) => msg["target"] = target.clone(),
        entities => msg["target"] = json!({ "entity_id": entities }),
    }
    if request["data"].is_object() {
        msg["service_data"] = request["data"].clone();
    }
    if request["response"] == true {
        msg["return_response"] = true.into();
    }
    Ok(msg)
}

/// Demande au service `ha` ; la réponse part plus tard, d'un autre fil.
fn service(settings: &'static Settings, ha: &Ha, id: Value, request: &Value) {
    if let Some(entity) = request["state"].as_str() {
        let entity = entity.to_string();
        std::thread::spawn(move || send_pooka(service_reply(id, read_state(settings, &entity))));
        return;
    }
    // Le verrou tient jusqu'à l'inscription : la réponse ne peut pas arriver avant.
    let mut calls = ha.calls.lock().unwrap();
    match call_message(request).and_then(|msg| ha.send(msg).map_err(|_| t!("service-offline"))) {
        Ok(sent) => {
            calls.insert(sent, (id, Instant::now()));
        }
        Err(e) => send_pooka(service_reply(id, Err(e))),
    }
}

/// L'état d'une entité, comme dans `ha.state` ; `null` si elle n'existe pas.
fn read_state(settings: &Settings, entity: &str) -> Result<Value, String> {
    if !entity.contains('.') || !entity.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_')) {
        return Err(t!("service-bad-entity", entity = entity));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(STATE_TIMEOUT)).http_status_as_error(false).build().into();
    let url = format!("{}/api/states/{entity}", settings.base);
    let mut reply = agent.get(&url).header("Authorization", &format!("Bearer {}", settings.token)).call().map_err(|e| {
        eprintln!("{url} : {e}");
        t!("service-offline")
    })?;
    match reply.status().as_u16() {
        200 => {
            let state: Value = reply.body_mut().read_json().map_err(|e| e.to_string())?;
            let name = state["attributes"]["friendly_name"].as_str().unwrap_or(entity);
            Ok(json!({ "entity": entity, "name": name, "state": state["state"], "attributes": state["attributes"], "last_changed": state["last_changed"] }))
        }
        404 => Ok(Value::Null),
        code => Err(format!("Home Assistant : HTTP {code}")),
    }
}

/// Réponse de Home Assistant (`result`) à une action demandée par `service` ; `false` si ce n'en
/// est pas une.
fn call_done(ha: &Ha, v: &Value) -> bool {
    let Some((id, _)) = v["id"].as_u64().and_then(|id| ha.calls.lock().unwrap().remove(&id)) else { return false };
    let result = if v["success"] == false {
        Err(format!("Home Assistant : {}", v["error"]["message"].as_str().unwrap_or("?")))
    } else {
        Ok(json!({ "done": true, "response": v["result"]["response"] }))
    };
    send_pooka(service_reply(id, result));
    true
}

/// Actions sans nouvelle depuis `wait` : parties, mais pas forcément finies. `lost` : la connexion
/// est coupée, on ne sait pas.
fn call_overdue(ha: &Ha, wait: Duration, lost: bool) {
    ha.calls.lock().unwrap().retain(|_, (id, since)| {
        let keep = since.elapsed() < wait;
        if !keep {
            send_pooka(service_reply(id.clone(), if lost { Err(t!("service-offline")) } else { Ok(json!({ "done": false })) }));
        }
        keep
    });
}

/// Ouvre la connexion WebSocket et s'authentifie.
fn connect(settings: &Settings) -> Result<Socket, String> {
    let url = if let Some(rest) = settings.base.strip_prefix("https://") {
        format!("wss://{rest}/api/websocket")
    } else {
        format!("ws://{}/api/websocket", settings.base.trim_start_matches("http://"))
    };
    let (mut socket, _) = tungstenite::connect(&url).map_err(|e| format!("{url} : {e}"))?;
    if read_json(&mut socket)?["type"] != "auth_required" {
        return Err("Home Assistant n'a pas demandé d'authentification".into());
    }
    socket.send(Message::text(json!({ "type": "auth", "access_token": settings.token }).to_string())).map_err(|e| e.to_string())?;
    let auth = read_json(&mut socket)?;
    if auth["type"] != "auth_ok" {
        return Err(format!("jeton refusé ({})", auth["message"].as_str().unwrap_or("auth_invalid")));
    }
    let tcp = match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::NativeTls(s) => s.get_ref(),
        _ => return Err("type de connexion inattendu".into()),
    };
    tcp.set_read_timeout(Some(READ_TIMEOUT)).map_err(|e| e.to_string())?;
    Ok(socket)
}

/// Une session : connexion, abonnements, puis lecture jusqu'à la coupure.
fn session(settings: &Settings, ha: &Ha) -> Result<(), String> {
    let mut socket = connect(settings)?;
    let (outbox, commands) = mpsc::channel();
    *ha.outbox.lock().unwrap() = Some(outbox);
    eprintln!("connecté à Home Assistant");
    let notify_id = ha.send(json!({ "type": "subscribe_events", "event_type": "pooka_notify" }))?;
    let mut trigger_id = None;
    let watched = settings.watched();
    if !watched.is_empty() {
        // Sans `to` ni `from`, le déclencheur suit aussi les changements d'attributs (titre, volume).
        trigger_id = Some(ha.send(json!({ "type": "subscribe_trigger", "trigger": { "platform": "state", "entity_id": watched } }))?);
    }
    // Tous les états : ceux des entités suivies, et la liste des entités pour « Sélectionner… ».
    let states_id = Some(ha.send(json!({ "type": "get_states" }))?);
    let mut players: HashMap<String, Player> = HashMap::new();
    let mut last_ping = Instant::now();
    // Canal des notifications : le webhook auquel on est abonné, et l'id de l'abonnement.
    let mut push: Option<(String, u64)> = None;
    let mut push_retry = Instant::now();
    loop {
        if last_ping.elapsed() > PING_EVERY {
            ha.send(json!({ "type": "ping" }))?;
            last_ping = Instant::now();
        }
        call_overdue(ha, CALL_WAIT, false);
        // L'appareil devient prêt pour les notifications (ou change de webhook) : abonnement.
        let webhook = ha.push.lock().unwrap().clone();
        if let Some(webhook) = webhook.filter(|w| push.as_ref().map(|(p, _)| p) != Some(w) && Instant::now() >= push_retry) {
            let id = ha.send(json!({ "type": "mobile_app/push_notification_channel", "webhook_id": webhook, "support_confirm": false }))?;
            push = Some((webhook, id));
        }
        let push_id = push.as_ref().map(|(_, id)| *id);
        for command in commands.try_iter() {
            socket.send(Message::text(command.to_string())).map_err(|e| e.to_string())?;
        }
        let msg = match socket.read() {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) => return Err("connexion fermée par Home Assistant".into()),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let Ok(v) = serde_json::from_str::<Value>(&msg) else { continue };
        let id = v["id"].as_u64();
        if v["type"] == "result" && call_done(ha, &v) {
            continue;
        }
        match v["type"].as_str() {
            Some("result") if id.is_some() && id == states_id => {
                let all = v["result"].as_array().cloned().unwrap_or_default();
                for entity in &settings.players {
                    let state = all.iter().find(|s| s["entity_id"] == entity.as_str());
                    update_player(settings, ha, players.entry(entity.clone()).or_default(), entity, state);
                }
                for state in all.iter().filter(|s| settings.menu.iter().any(|e| s["entity_id"] == e.as_str())) {
                    update_entity(ha, state["entity_id"].as_str().unwrap_or_default(), state);
                }
                send_menu(settings, ha);
                send_settings(&menu_options(settings, &all));
            }
            Some("result") if id.is_some() && id == push_id && v["success"] == false => {
                eprintln!("canal des notifications refusé : {} (nouvel essai dans 1 min)", v["error"]["message"]);
                push = None;
                push_retry = Instant::now() + PUSH_RETRY;
            }
            Some("result") if id.is_some() && id == push_id => eprintln!("notifications de Home Assistant reçues"),
            Some("result") if v["success"] == false => eprintln!("commande refusée : {}", v["error"]["message"]),
            Some("event") if id.is_some() && id == push_id => on_push(ha, &v["event"]),
            Some("event") if id.is_some() && id == trigger_id => {
                let trigger = &v["event"]["variables"]["trigger"];
                let entity = trigger["entity_id"].as_str().unwrap_or_default();
                let to = Some(&trigger["to_state"]).filter(|t| !t.is_null());
                if let Some(data) = to.and_then(|to| state_event(entity, &trigger["from_state"], to)) {
                    notify_pooka("notifications/pooka/event", json!({ "type": "ha.state", "data": data }));
                }
                if settings.players.iter().any(|p| p == entity) {
                    update_player(settings, ha, players.entry(entity.to_string()).or_default(), entity, to);
                    send_menu(settings, ha);
                }
                if let Some(to) = to.filter(|_| settings.menu.iter().any(|e| e == entity)) {
                    update_entity(ha, entity, to);
                    send_menu(settings, ha);
                }
            }
            Some("event") if id == Some(notify_id) => on_notify(&v["event"]["data"]),
            _ => {}
        }
    }
}

/// Clic sur un bouton d'une carte, ou curseur relâché (`value`) : un lecteur (la carte porte son
/// entité), ou une autre entité.
fn action(settings: &Settings, ha: &'static Ha, card: &str, action: &str, value: &Value) -> Result<String, String> {
    if card.starts_with("notify:") {
        return notice_action(ha, card, action);
    }
    if !value.is_null() && settings.menu.iter().chain(&settings.players).any(|e| e == card) {
        let state = ha.states.lock().unwrap().get(card).cloned();
        ha.send(slider_call(card, action, value, state.as_ref())?)?;
        return Ok("Fait.".into());
    }
    if settings.menu.iter().any(|e| e == card) {
        if domain(card) == "climate" && matches!(action, "temp_down" | "temp_up") {
            return nudge(ha, card, if action == "temp_up" { 1.0 } else { -1.0 });
        }
        if domain(card) == "lock" {
            if CONFIRM.contains(&action) {
                return arm(ha, card, action);
            }
            if action == "cancel" {
                disarm(ha, card, |_| true);
                send_card(ha, card);
                return Ok("Annulé.".into());
            }
            if let Some(service) = action.strip_prefix("confirm:") {
                if disarm(ha, card, |(s, since)| s == service && since.elapsed() < CONFIRM_FOR).is_none() {
                    send_card(ha, card);
                    return Err("confirmation expirée".into());
                }
                ha.send(service_call(card, service))?;
                return Ok("Fait.".into());
            }
        }
        ha.send(service_call(card, action))?;
        return Ok("Fait.".into());
    }
    if !settings.players.iter().any(|p| p == card) {
        return Err(format!("carte inconnue : {card}"));
    }
    let service = SERVICES.iter().find(|(a, _)| *a == action).map(|(_, s)| *s).ok_or(format!("action inconnue : {action}"))?;
    ha.send(json!({ "type": "call_service", "domain": "media_player", "service": service, "target": { "entity_id": card } }))?;
    Ok("Fait.".into())
}

/// Choix dans le sous-menu « Maison » : une action (`entité/service`) part vers Home Assistant ;
/// un lecteur, ou une entité seule, ouvre sa carte.
fn menu_choice(settings: &Settings, ha: &'static Ha, item: &str) -> Result<String, String> {
    if let Some(id) = item.strip_prefix("pc:") {
        return pc_menu(ha, id);
    }
    match item.split_once('/') {
        Some((entity, service)) => action(settings, ha, entity, service, &Value::Null),
        None if settings.players.iter().any(|p| p == item) => open_player(settings, ha, item),
        None => open_entity(ha, item),
    }
}

/// Choix dans le sous-menu « PC » : la commande au PC, sans passer par Home Assistant.
fn pc_menu(ha: &Ha, id: &str) -> Result<String, String> {
    use pc::{Command, Media};
    let command = match id {
        "play_pause" => Command::Media(Media::PlayPause),
        "next" => Command::Media(Media::Next),
        "previous" => Command::Media(Media::Previous),
        "volume_down" => Command::VolumeStep(-VOLUME_STEP),
        "volume_up" => Command::VolumeStep(VOLUME_STEP),
        "mute" => Command::Mute(None),
        "screen_off" => Command::ScreenOff,
        "lock" => Command::Lock,
        other => return Err(format!("élément inconnu : pc:{other}")),
    };
    ha.pc.get().ok_or("contrôle du PC désactivé (remote_control)")?.run(command);
    Ok("Fait.".into())
}

/// Ouvre la carte d'un lecteur, quel que soit son mode et même fermée par × : elle reste jusqu'à
/// ce qu'on la ferme. Éteint ou injoignable, il n'a pas de carte : l'avatar le dit.
fn open_player(settings: &Settings, ha: &Ha, entity: &str) -> Result<String, String> {
    let state = ha.states.lock().unwrap().get(entity).cloned().unwrap_or_default();
    let s = state["state"].as_str().unwrap_or("unavailable");
    if HIDDEN.contains(&s) {
        let name = state["attributes"]["friendly_name"].as_str().unwrap_or(entity);
        let text = t!("player-no-card", name = name, state = state_name(s));
        notify_pooka("notifications/pooka/command", json!({ "kind": "say", "text": text, "emotion": null }));
        return Err(text);
    }
    notify_pooka("notifications/pooka/card", json!({ "card": card_of(settings, entity, &state), "open": true }));
    Ok("Carte ouverte.".into())
}

/// Ouvre la carte d'une entité, comme celle d'un lecteur.
fn open_entity(ha: &Ha, entity: &str) -> Result<String, String> {
    let state = ha.states.lock().unwrap().get(entity).cloned().ok_or("état inconnu : Home Assistant est-il joignable ?")?;
    notify_pooka("notifications/pooka/card", json!({ "card": entity_card(entity, &shown_state(ha, entity, &state)), "open": true }));
    Ok("Carte ouverte.".into())
}

/// Répond aux requêtes de Pooka jusqu'à la fermeture de l'entrée ; transmet les événements
/// auxquels le plugin est abonné.
fn serve(settings: &'static Settings, ha: &'static Ha) {
    let companion = ha.companion.get();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if msg["method"] == "notifications/pooka/event" {
            if let Some(c) = companion {
                c.event(&msg["params"]);
            }
            continue;
        }
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-ha", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [
                {
                    "name": "pooka_action",
                    "description": "Clic sur un bouton d'une carte (lecteur média ou entité du menu), ou curseur relâché (value).",
                    "inputSchema": { "type": "object", "properties": { "card": { "type": "string" }, "action": { "type": "string" }, "value": { "type": "number" } } },
                },
                {
                    "name": "pooka_menu",
                    "description": "Choix d'une entité dans le sous-menu « Maison ».",
                    "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } },
                },
                {
                    "name": "pooka_service",
                    "description": "Service `ha` : appeler une action (call, target, data, response) ou lire un état (state).",
                    "inputSchema": { "type": "object", "properties": { "kind": { "type": "string" }, "request": { "type": "object" } } },
                },
            ] }),
            "tools/call" if params["name"] == "pooka_service" => {
                service(settings, ha, id, &params["arguments"]["request"]);
                continue;
            }
            "tools/call" => {
                let args = &params["arguments"];
                let done = match params["name"].as_str().unwrap_or_default() {
                    "pooka_menu" => menu_choice(settings, ha, args["item"].as_str().unwrap_or_default()),
                    _ => action(settings, ha, args["card"].as_str().unwrap_or_default(), args["action"].as_str().unwrap_or_default(), &args["value"]),
                };
                let (text, error) = match done {
                    Ok(t) => (t, false),
                    Err(t) => (t, true),
                };
                json!({ "content": [{ "type": "text", "text": text }], "isError": error })
            }
            "ping" => json!({}),
            other => {
                send_pooka(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send_pooka(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Entrée fermée : Pooka s'est arrêté. La présence passe à absent, l'appli à inconnue.
    if let Some(c) = companion {
        c.stop();
    }
    std::process::exit(0);
}

/// Nom de l'ordinateur : `COMPUTERNAME` sous Windows ; sous macOS, celui des Réglages (une appli
/// lancée par le Finder n'a pas `HOSTNAME`) ; sinon `HOSTNAME`, puis `hostname`.
fn computer_name() -> String {
    let output = |program: &str, args: &[&str]| {
        std::process::Command::new(program).args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
    };
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| if cfg!(target_os = "macos") { output("scutil", &["--get", "ComputerName"]) } else { None })
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| if cfg!(windows) { None } else { output("hostname", &[]) })
        .unwrap_or_else(|| "PC".into())
}

/// Appli compagnon, si `presence`, `active_app`, `remote_control` ou `notify` (vrai par défaut)
/// est réglé : abonnement aux événements des sources qu'il leur faut, et contrôle du PC.
fn start_companion(raw: &Value, settings: &Settings, ha: &Ha) -> Option<companion::Companion> {
    let notify = raw["notify"].as_bool().unwrap_or(true);
    let remote = raw["remote_control"].as_bool().unwrap_or(false);
    if remote && !notify {
        eprintln!("remote_control sans notify : les commandes de Home Assistant n'arrivent pas");
    }
    let mut types = Vec::new();
    if raw["presence"].as_bool().unwrap_or(false) {
        types.push("activity.*");
    }
    if raw["active_app"].as_bool().unwrap_or(false) {
        types.extend(["window.focus", "window.none"]);
    }
    if types.is_empty() && !notify && !remote {
        return None;
    }
    // Sans dossier de données, chaque lancement créerait un nouvel appareil dans Home Assistant.
    let Some(data_dir) = std::env::var_os("POOKA_PLUGIN_DATA").map(std::path::PathBuf::from) else {
        eprintln!("appli compagnon : pas de dossier de données (POOKA_PLUGIN_DATA), pooka est-il à jour ?");
        return None;
    };
    let pc = computer_name();
    let device_name = raw["device_name"].as_str().map(String::from).unwrap_or_else(|| format!("pooka {pc}"));
    let config = companion::Config { base: settings.base.clone(), token: settings.token.clone(), device_name, data_dir, notify };
    let companion = companion::Companion::start(config, ha.push.clone());
    if remote {
        let to = companion.clone();
        if let Some(pc) = pc::Pc::start(move |state| to.media(state)) {
            let _ = ha.pc.set(pc);
        }
    }
    if !types.is_empty() {
        notify_pooka("notifications/pooka/subscribe", json!({ "types": types }));
    }
    Some(companion)
}

/// Entités qu'on peut cocher pour le sous-menu « Maison » : toutes, groupées par domaine, sauf les
/// scripts et automatisations (à moins qu'elles y soient déjà).
fn menu_options(settings: &Settings, states: &[Value]) -> Vec<Value> {
    states
        .iter()
        .filter_map(|s| {
            let entity = s["entity_id"].as_str()?;
            let domain = entity.split('.').next().unwrap_or_default();
            if NOT_IN_MENU.contains(&domain) && !settings.menu.iter().any(|e| e == entity) {
                return None;
            }
            let label = s["attributes"]["friendly_name"].as_str().filter(|n| !n.is_empty()).unwrap_or(entity);
            Some(json!({ "value": entity, "label": label, "group": domain }))
        })
        .collect()
}

/// Réglages proposés au menu « Réglages » de Pooka, envoyés avant de vérifier les réglages : une
/// adresse ou un jeton manquant se règle par là. Renvoyés une fois connecté avec `entities` (voir
/// `menu_options`) : « Entités » se coche alors dans une fenêtre plutôt qu'à la saisie.
fn send_settings(entities: &[Value]) {
    notify_pooka("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "url", "label": t!("setting-url"), "type": "text", "placeholder": "http://192.168.1.10:8123/", "help": t!("setting-url-help") },
        { "key": "token", "label": t!("setting-token"), "type": "secret", "help": t!("setting-token-help") },
        { "key": "menu", "label": t!("setting-menu"), "type": "list", "placeholder": "light.cuisine", "help": t!("setting-menu-help"), "options": entities },
        { "key": "presence", "label": t!("setting-presence"), "type": "bool", "default": false },
        { "key": "active_app", "label": t!("setting-active-app"), "type": "bool", "default": false },
        { "key": "notify", "label": t!("setting-notify"), "type": "bool", "default": true, "help": t!("setting-notify-help") },
        { "key": "remote_control", "label": t!("setting-remote-control"), "type": "bool", "default": false, "help": t!("setting-remote-control-help") },
        { "key": "events", "label": t!("setting-events"), "type": "list", "placeholder": "binary_sensor.porte", "help": t!("setting-events-help"), "options": entities },
        { "key": "device_name", "label": t!("setting-device-name"), "type": "text", "default": format!("pooka {}", computer_name()),
          "help": t!("setting-device-name-help") },
    ] }));
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings(&[]);
    let raw: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    migrate_players(&raw);
    let (players, menu) = entity_lists(&raw);
    let settings = Settings {
        base: raw["url"].as_str().unwrap_or_default().trim_end_matches('/').to_string(),
        token: raw["token"].as_str().unwrap_or_default().to_string(),
        players,
        menu,
        events: entities(&raw["events"]),
    };
    if settings.base.is_empty() || settings.token.is_empty() {
        // On reste en vie sans rien faire (sinon Pooka nous relancerait en boucle) : Pooka nous
        // relance quand les réglages changent.
        eprintln!("Réglages incomplets : url et token sont requis (menu Réglages › Home Assistant, ou config.yaml).");
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(id) = serde_json::from_str::<Value>(&line).ok().and_then(|m| m.get("id").cloned()) {
                send_pooka(json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
            }
        }
        return;
    }
    let settings: &'static Settings = Box::leak(Box::new(settings));
    let ha: &'static Ha = Box::leak(Box::new(Ha::new()));
    if let Some(companion) = start_companion(&raw, settings, ha) {
        let _ = ha.companion.set(companion);
    }
    notify_pooka("notifications/pooka/provides", json!({ "kinds": ["ha"] }));
    // Après le contrôle du PC : son sous-menu en fait partie.
    send_menu(settings, ha);
    std::thread::spawn(move || serve(settings, ha));
    let mut delay = Duration::from_secs(2);
    loop {
        let started = Instant::now();
        if let Err(e) = session(settings, ha) {
            eprintln!("Home Assistant : {e}");
        }
        // Les commandes encore en attente sont perdues avec la file : voir `Ha::send`.
        *ha.outbox.lock().unwrap() = None;
        call_overdue(ha, Duration::ZERO, true);
        // Déconnecté : plus d'état fiable à montrer.
        for entity in settings.players.iter().chain(&settings.menu) {
            notify_pooka("notifications/pooka/card", json!({ "card": { "id": entity, "remove": true } }));
        }
        ha.states.lock().unwrap().clear();
        send_menu(settings, ha);
        delay = if started.elapsed() > Duration::from_secs(60) { Duration::from_secs(2) } else { (delay * 2).min(Duration::from_secs(60)) };
        std::thread::sleep(delay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_entite_ou_une_liste() {
        assert_eq!(entities(&json!("media_player.salon")), ["media_player.salon"]);
        assert_eq!(entities(&json!(["media_player.cuisine", "media_player.roam"])), ["media_player.cuisine", "media_player.roam"]);
        assert!(entities(&Value::Null).is_empty());
    }

    /// Un clic part tout de suite, même quand Home Assistant ne dit rien (la session attend alors en
    /// lecture) : avant, il attendait que la lecture lâche la connexion, parfois plus de 2 s.
    #[test]
    fn un_clic_part_sans_attendre() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (received, arrivals) = mpsc::channel();
        std::thread::spawn(move || {
            let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            ws.send(Message::text(json!({ "type": "auth_required" }).to_string())).unwrap();
            ws.read().unwrap();
            ws.send(Message::text(json!({ "type": "auth_ok" }).to_string())).unwrap();
            while let Ok(Message::Text(t)) = ws.read() {
                let _ = received.send((Instant::now(), t.as_str().to_string()));
            }
        });
        let settings = Box::leak(Box::new(Settings { base: format!("http://127.0.0.1:{port}"), token: "jeton".into(), players: vec![], menu: vec![], events: vec![] }));
        let ha: &'static Ha = Box::leak(Box::new(Ha::new()));
        std::thread::spawn(move || session(settings, ha));
        // Premiers messages : l'abonnement à pooka_notify, puis get_states ; la session tourne.
        for expected in ["pooka_notify", "get_states"] {
            assert!(arrivals.recv_timeout(Duration::from_secs(5)).unwrap().1.contains(expected));
        }
        for i in 0..10 {
            std::thread::sleep(Duration::from_millis(30 + 17 * i));
            let clicked = Instant::now();
            ha.send(json!({ "type": "call_service", "domain": "light", "service": "toggle" })).unwrap();
            let (at, text) = arrivals.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(text.contains("call_service"));
            assert!(at - clicked < Duration::from_millis(150), "commande partie après {:?}", at - clicked);
        }
    }

    /// Faux Home Assistant WebSocket : authentifie, puis passe chaque message reçu au test, et lui
    /// rend la connexion pour répondre.
    fn fake_websocket() -> (u16, mpsc::Receiver<Value>, mpsc::Sender<Value>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (received, arrivals) = mpsc::channel();
        let (reply, replies) = mpsc::channel::<Value>();
        std::thread::spawn(move || {
            let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            ws.send(Message::text(json!({ "type": "auth_required" }).to_string())).unwrap();
            ws.read().unwrap();
            ws.send(Message::text(json!({ "type": "auth_ok" }).to_string())).unwrap();
            ws.get_ref().set_read_timeout(Some(Duration::from_millis(20))).unwrap();
            loop {
                for r in replies.try_iter() {
                    ws.send(Message::text(r.to_string())).unwrap();
                }
                match ws.read() {
                    Ok(Message::Text(t)) => {
                        let _ = received.send(serde_json::from_str(t.as_str()).unwrap());
                    }
                    Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    _ => return,
                }
            }
        });
        (port, arrivals, reply)
    }

    /// Le webhook de l'appareil connu (prêt pour les notifications), la session s'abonne au canal ;
    /// refusé, elle ne réessaie pas tout de suite.
    #[test]
    fn abonnement_au_canal_des_notifications() {
        let (port, arrivals, reply) = fake_websocket();
        let settings = Box::leak(Box::new(Settings { base: format!("http://127.0.0.1:{port}"), token: "jeton".into(), players: vec![], menu: vec![], events: vec![] }));
        let ha: &'static Ha = Box::leak(Box::new(Ha::new()));
        *ha.push.lock().unwrap() = Some("w".into());
        std::thread::spawn(move || session(settings, ha));
        let next = || arrivals.recv_timeout(Duration::from_secs(5)).unwrap();
        let messages: Vec<Value> = (0..3).map(|_| next()).collect();
        let types: Vec<&Value> = messages.iter().map(|m| &m["type"]).collect();
        assert_eq!(types, ["subscribe_events", "get_states", "mobile_app/push_notification_channel"]);
        assert_eq!(messages[2]["webhook_id"], "w");
        // Refusé : pas de nouvel essai avant `PUSH_RETRY`.
        reply.send(json!({ "id": messages[2]["id"], "type": "result", "success": false, "error": { "message": "unauthorized" } })).unwrap();
        assert!(arrivals.recv_timeout(Duration::from_millis(400)).is_err());
    }

    /// Une notification fait agir l'avatar comme ses outils MCP.
    #[test]
    fn notification_comme_le_mcp() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let kinds = |n: Value| push_messages(&n, "notify:1").into_iter().map(|(m, p)| if m.ends_with("card") { json!("card") } else { p["kind"].clone() }).collect::<Vec<_>>();
        // Une bulle, avec son expression.
        let say = push_messages(&json!({ "message": "La laveuse a fini.", "data": { "emotion": "happy" } }), "notify:1");
        assert_eq!(say, [("notifications/pooka/command", json!({ "kind": "say", "text": "La laveuse a fini.", "emotion": "happy", "urgent": false }))]);
        // Critique, ou `urgent` : passe en « Ne pas déranger ».
        for data in [json!({ "urgent": true }), json!({ "push": { "interruption-level": "critical" } })] {
            assert_eq!(push_messages(&json!({ "message": "Fuite d'eau", "data": data }), "n")[0].1["urgent"], true);
        }
        // Taille, puis place, puis la bulle.
        assert_eq!(kinds(json!({ "message": "Coucou", "data": { "move": "bottom-right", "resize": "150%" } })), ["resize", "move", "say"]);
        // Sans message (ou une commande Android) : seulement data.
        assert_eq!(kinds(json!({ "message": "", "data": { "emotion": "sleepy", "seconds": 0 } })), ["emote"]);
        assert_eq!(push_messages(&json!({ "message": "", "data": { "emotion": "sleepy", "seconds": 0 } }), "c")[0].1["seconds"], 0.0);
        assert!(kinds(json!({ "message": "command_dnd", "data": { "command": "alarms_only" } })).is_empty());
        // Un titre : une carte, qui s'efface ; l'expression à part.
        let card = push_messages(&json!({ "message": "Cycle fini", "title": "Lessive", "data": { "emotion": "joy" } }), "notify:1");
        assert_eq!(card[0].1["card"]["title"], "Lessive");
        assert_eq!(card[0].1["card"]["body"], "Cycle fini");
        assert_eq!(card[0].1["card"]["menu"], json!([{ "id": "close", "label": "Fermer" }]));
        assert_eq!((card[0].1["event"].clone(), card[0].1["open"].clone()), (json!(true), json!(false)));
        assert_eq!(card[1].1, json!({ "kind": "emote", "emotion": "joy", "seconds": 3.0 }));
        // Des boutons : la carte reste jusqu'au clic.
        let ask = push_messages(&json!({ "message": "Ouvrir le garage ?", "data": { "actions": [{ "action": "OPEN", "title": "Ouvrir" }, { "action": "IGNORE" }] } }), "notify:1");
        assert_eq!(ask[0].1["card"]["actions"], json!([{ "id": "action:OPEN", "label": "Ouvrir" }, { "id": "action:IGNORE", "label": "IGNORE" }]));
        assert_eq!(ask[0].1["card"]["title"], "Ouvrir le garage ?");
        assert_eq!(ask[0].1["open"], true);
        // Une barre, à la façon d'Android.
        let bar = push_messages(&json!({ "message": "Impression", "data": { "tag": "3d", "progress": 30, "progress_max": 120 } }), "notify:3d");
        assert_eq!(bar[0].1["card"]["progress"], json!({ "value": 0.25, "state": "running" }));
        assert_eq!(push_messages(&json!({ "message": "clear_notification", "data": { "tag": "3d" } }), "notify:3d"), [("notifications/pooka/card", json!({ "card": { "id": "notify:3d", "remove": true } }))]);
    }

    #[test]
    fn arguments_de_move_resize_et_progress() {
        assert_eq!(resize_of(&json!(200)), Some((200.0, false)));
        assert_eq!(resize_of(&json!(" 150 % ")), Some((150.0, true)));
        assert_eq!(resize_of(&json!("120")), Some((120.0, false)));
        assert_eq!(resize_of(&json!({ "percent": 50 })), Some((50.0, true)));
        assert_eq!(resize_of(&json!(0)), None);
        assert_eq!(resize_of(&json!("grand")), None);
        assert_eq!(position_of(&json!("center")), Some("center".into()));
        assert_eq!(position_of(&json!("100, 200")), Some("100, 200".into()));
        assert_eq!(position_of(&json!({ "x": 10, "y": -20.4 })), Some("10,-20".into()));
        assert_eq!(position_of(&json!({ "to": "top-left" })), Some("top-left".into()));
        assert_eq!(position_of(&json!("ailleurs")), None);
        assert_eq!(position_of(&json!({ "x": 10 })), None);
        assert_eq!(progress_of(&json!({ "progress": 100 })), Some(json!({ "value": 1.0, "state": "done" })));
        assert_eq!(progress_of(&json!({ "progress": 0, "progress_indeterminate": true })), Some(json!({ "value": null, "state": "running" })));
        assert_eq!(progress_of(&json!({ "progress": -1 })), None);
    }

    /// Un clic renvoie à Home Assistant ce que les applis compagnon renvoient.
    #[test]
    fn evenements_d_une_notification() {
        let n = json!({ "message": "Ouvrir ?", "title": "Garage", "data": { "tag": "garage", "actions": [] } });
        assert_eq!(notice_event(&n, Some("OPEN")), json!({ "message": "Ouvrir ?", "title": "Garage", "tag": "garage", "action": "OPEN" }));
        assert_eq!(notice_event(&json!({ "message": "Salut" }), None), json!({ "message": "Salut" }));
        let ha = Ha::new();
        assert!(notice_action(&ha, "notify:x", "action:OPEN").is_err(), "notification oubliée");
    }

    #[test]
    fn action_demandee_par_un_script() {
        let call = |v| call_message(&v).unwrap();
        assert_eq!(
            call(json!({ "call": "light.turn_on", "target": "light.bureau", "data": { "brightness_pct": 40 } })),
            json!({ "type": "call_service", "domain": "light", "service": "turn_on", "target": { "entity_id": "light.bureau" }, "service_data": { "brightness_pct": 40 } })
        );
        assert_eq!(call(json!({ "call": "light.turn_off", "target": ["light.a", "light.b"] }))["target"], json!({ "entity_id": ["light.a", "light.b"] }));
        assert_eq!(call(json!({ "call": "light.turn_off", "target": { "area_id": "salon" } }))["target"], json!({ "area_id": "salon" }));
        assert_eq!(call(json!({ "call": "weather.get_forecasts", "response": true }))["return_response"], true);
        assert!(call_message(&json!({ "call": "light" })).is_err());
        assert!(read_state(&Settings { base: "http://127.0.0.1:1".into(), token: String::new(), players: vec![], menu: vec![], events: vec![] }, "light.a/../x").is_err());
    }

    /// La réponse de Home Assistant libère la demande ; sans réponse, elle finit après le délai.
    #[test]
    fn suivi_d_une_action_demandee() {
        let (port, arrivals, reply) = fake_websocket();
        let settings: &'static Settings = Box::leak(Box::new(Settings { base: format!("http://127.0.0.1:{port}"), token: "jeton".into(), players: vec![], menu: vec![], events: vec![] }));
        let ha: &'static Ha = Box::leak(Box::new(Ha::new()));
        std::thread::spawn(move || session(settings, ha));
        let next = || arrivals.recv_timeout(Duration::from_secs(5)).unwrap();
        next();
        next();
        service(settings, ha, json!(7), &json!({ "call": "light.toggle", "target": "light.a" }));
        let sent = next();
        assert_eq!(sent["service"], "toggle");
        assert_eq!(ha.calls.lock().unwrap().len(), 1);
        reply.send(json!({ "id": sent["id"], "type": "result", "success": true, "result": {} })).unwrap();
        let end = Instant::now() + Duration::from_secs(2);
        while !ha.calls.lock().unwrap().is_empty() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(ha.calls.lock().unwrap().is_empty());
        service(settings, ha, json!(8), &json!({ "call": "script.long" }));
        call_overdue(ha, Duration::from_secs(60), false);
        assert_eq!(ha.calls.lock().unwrap().len(), 1);
        call_overdue(ha, Duration::ZERO, false);
        assert!(ha.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn hors_connexion_un_clic_est_refuse() {
        assert!(Ha::new().send(json!({ "type": "ping" })).is_err());
    }

    #[test]
    fn langues_completes() {
        // Ids choisis à l'exécution (`state_name`, `entity_state`, `entity_actions`).
        let dynamic = [
            "state-playing", "state-paused", "state-idle", "state-buffering", "state-off", "state-standby", "state-unavailable", "state-unknown",
            "entity-active", "entity-inactive", "entity-on", "entity-off", "entity-open", "entity-opening", "entity-closed", "entity-closing",
            "entity-locked", "entity-unlocked", "entity-locking", "entity-unlocking", "entity-jammed", "entity-home", "entity-not-home",
            "action-turn-off", "action-turn-on", "action-close", "action-open", "action-run", "action-lock", "action-unlock", "action-unlatch",
            "climate-off", "climate-heat", "climate-cool", "climate-heat_cool", "climate-auto", "climate-dry", "climate-fan_only",
            "hvac-off", "hvac-heat", "hvac-cool", "hvac-heat_cool", "hvac-auto", "hvac-dry", "hvac-fan_only",
            "confirm-unlock", "confirm-open",
        ];
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &dynamic);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// Une carte d'entité part quand ce qu'elle montre change ; seul un changement d'état est un
    /// événement (pas la luminosité, ni un attribut qu'elle ne montre pas).
    #[test]
    fn evenements_d_une_entite() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let light = |state: &str, brightness: u64, color: &str| {
            json!({ "state": state, "attributes": { "friendly_name": "Bureau", "brightness": brightness, "color_name": color } })
        };
        let (card, event) = entity_update("light.bureau", None, &light("on", 255, "blanc")).unwrap();
        assert!(!event, "premier état connu : pas un événement");
        assert_eq!(card["display"], "hidden");
        assert!(card.get("menu").is_none(), "le × de la carte est celui du cœur");
        let on = light("on", 255, "blanc");
        assert!(entity_update("light.bureau", Some(&on), &light("on", 255, "rouge")).is_none());
        assert_eq!(entity_update("light.bureau", Some(&on), &light("on", 128, "blanc")).map(|(_, e)| e), Some(false));
        assert_eq!(entity_update("light.bureau", Some(&on), &light("off", 0, "blanc")).map(|(_, e)| e), Some(true));
    }

    /// Une seule liste d'entités ; les lecteurs de l'ancienne clé `media_player` s'y ajoutent, sans
    /// doublon, et les lecteurs sont mis à part.
    #[test]
    fn une_seule_liste_d_entites() {
        let raw = json!({ "menu": ["light.a", "media_player.cuisine"], "media_player": ["media_player.cuisine", "media_player.roam"] });
        let (players, menu) = entity_lists(&raw);
        assert_eq!(players, ["media_player.cuisine", "media_player.roam"]);
        assert_eq!(menu, ["light.a"]);
        assert_eq!(entity_lists(&json!({ "media_player": "media_player.salon" })).0, ["media_player.salon"]);
    }

    /// Une lumière qui se tamise a un curseur de luminosité, à 0 éteinte ; une simple prise, non.
    #[test]
    fn curseur_de_luminosite() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let light = |state: &str, modes: &[&str], brightness: Option<f64>| {
            json!({ "state": state, "attributes": { "friendly_name": "Bureau", "supported_color_modes": modes, "brightness": brightness } })
        };
        let slider = |entity: &str, state: &Value| entity_card(entity, state)["sliders"].clone();
        assert_eq!(slider("light.bureau", &light("on", &["brightness"], Some(127.5))), json!([{ "id": "brightness", "value": 50.0, "label": "☀" }]));
        assert_eq!(slider("light.bureau", &light("off", &["color_temp", "hs"], None))[0]["value"], 0.0);
        assert_eq!(slider("light.prise", &light("on", &["onoff"], None)), json!([]));
        assert_eq!(slider("switch.prise", &json!({ "state": "on", "attributes": { "brightness": 255 } })), json!([]));
        // Sans supported_color_modes : une luminosité connue suffit.
        assert_eq!(slider("light.vieille", &json!({ "state": "on", "attributes": { "brightness": 255 } }))[0]["value"], 100.0);
        assert_eq!(slider("light.bureau", &light("unavailable", &["brightness"], None)), json!([]));
    }

    #[test]
    fn services_des_curseurs() {
        let call = |slider: &str, value: Value| slider_call("x.y", slider, &value, None).map(|c| (c["service"].clone(), c["service_data"].clone()));
        assert_eq!(call("brightness", json!(42.4)).unwrap(), (json!("turn_on"), json!({ "brightness_pct": 42 })));
        assert_eq!(call("brightness", json!(0)).unwrap(), (json!("turn_off"), json!({})));
        assert_eq!(call("volume", json!(35)).unwrap(), (json!("volume_set"), json!({ "volume_level": 0.35 })));
        assert_eq!(call("volume", json!(250)).unwrap().1, json!({ "volume_level": 1.0 }));
        assert!(call("volume", Value::Null).is_err());
        assert!(call("couleur", json!(1)).is_err());
        assert_eq!(call("temperature", json!(21.5)).unwrap(), (json!("set_temperature"), json!({ "temperature": 21.5 })));
        // Une consigne de la plage part avec l'autre, telle que Home Assistant la connaît.
        let range = json!({ "attributes": { "target_temp_low": 19.0, "target_temp_high": 25.0 } });
        let data = slider_call("climate.salon", "target_temp_high", &json!(24), Some(&range)).unwrap()["service_data"].clone();
        assert_eq!(data, json!({ "target_temp_high": 24.0, "target_temp_low": 19.0 }));
        assert!(call("target_temp_low", json!(18)).is_err());
    }

    fn thermostat(state: &str, attributes: Value) -> Value {
        let mut a = json!({ "friendly_name": "Salon", "hvac_modes": ["off", "heat", "cool"], "min_temp": 5, "max_temp": 30, "current_temperature": 20.5 });
        a.as_object_mut().unwrap().extend(attributes.as_object().unwrap().clone());
        json!({ "state": state, "attributes": a })
    }

    /// Thermostat : mode et ce qu'il fait en sous-titre ; température et consigne en gros ; − et +
    /// pour la consigne, puis un bouton par autre mode ; deux curseurs pour une plage ; rien à
    /// régler éteint. Le menu garde l'état complet.
    #[test]
    fn carte_d_un_thermostat() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let heat = thermostat("heat", json!({ "temperature": 22, "hvac_action": "heating", "target_temp_step": 1 }));
        let card = entity_card("climate.salon", &heat);
        assert_eq!(card["subtitle"], "chauffage · chauffe");
        assert_eq!(card["stats"], json!([{ "value": "20,5°", "label": "Actuelle" }, { "value": "22°", "label": "Consigne", "accent": true }]));
        let ids: Vec<&Value> = card["actions"].as_array().unwrap().iter().map(|a| &a["id"]).collect();
        assert_eq!(ids, ["temp_down", "temp_up", "hvac:off", "hvac:cool"]);
        assert_eq!(card["sliders"], json!([]));
        assert_eq!(entity_state("climate.salon", &heat), "chauffage · chauffe · 20,5° → 22°");
        let off = entity_card("climate.salon", &thermostat("off", json!({ "temperature": null })));
        assert_eq!(off["subtitle"], "éteint");
        assert_eq!(off["stats"], json!([{ "value": "20,5°", "label": "Actuelle" }]));
        assert_eq!(off["sliders"], json!([]));
        assert_eq!(off["actions"][0]["id"], "hvac:heat");
        let range = entity_card("climate.salon", &thermostat("heat_cool", json!({ "target_temp_low": 19, "target_temp_high": 25 })));
        assert_eq!(range["stats"][1]["value"], "19°–25°");
        let ids: Vec<&Value> = range["sliders"].as_array().unwrap().iter().map(|s| &s["id"]).collect();
        assert_eq!(ids, ["target_temp_low", "target_temp_high"]);
        assert_ne!(range["actions"][0]["id"], "temp_down", "une plage se règle aux curseurs");
        let gone = entity_card("climate.salon", &thermostat("unavailable", json!({})));
        assert!(gone.get("stats").is_none() && gone["actions"] == json!([]));
        let call = service_call("climate.salon", "hvac:cool");
        assert_eq!((&call["domain"], &call["service"], &call["service_data"]), (&json!("climate"), &json!("set_hvac_mode"), &json!({ "hvac_mode": "cool" })));
    }

    /// − et + : au pas du thermostat (0,5° sinon), dans ses bornes, sans erreur d'arrondi.
    #[test]
    fn consigne_au_pas_du_thermostat() {
        let t = thermostat("heat", json!({ "temperature": 11.5 }));
        assert_eq!(nudged(&t, 11.5, 1.0), 12.0);
        assert_eq!(nudged(&t, 12.0, -1.0), 11.5);
        assert_eq!(nudged(&t, 30.0, 1.0), 30.0, "borné à max_temp");
        assert_eq!(nudged(&t, 5.0, -1.0), 5.0, "borné à min_temp");
        let fine = thermostat("heat", json!({ "target_temp_step": 0.1 }));
        assert_eq!(nudged(&fine, 21.3, 1.0), 21.4);
        let whole = thermostat("heat", json!({ "target_temp_step": 1 }));
        assert_eq!(nudged(&whole, 21.5, 1.0), 23.0, "ramené au pas : 22,5 → 23");
    }

    /// Une consigne choisie par − / + s'affiche à la place de celle de Home Assistant, jusqu'à ce
    /// qu'il la confirme.
    #[test]
    fn consigne_choisie_puis_confirmee() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let ha = Ha::new();
        let state = |target: f64| thermostat("heat", json!({ "temperature": target }));
        ha.states.lock().unwrap().insert("climate.salon".into(), state(19.0));
        ha.targets.lock().unwrap().insert("climate.salon".into(), Target { value: 21.0, at: Instant::now(), sent: true });
        assert_eq!(shown_state(&ha, "climate.salon", &state(19.0))["attributes"]["temperature"], 21.0);
        update_entity(&ha, "climate.salon", &state(19.5));
        assert!(ha.targets.lock().unwrap().contains_key("climate.salon"), "pas encore la bonne consigne");
        update_entity(&ha, "climate.salon", &state(21.0));
        assert!(ha.targets.lock().unwrap().is_empty(), "confirmée");
    }

    /// Serrure : Déverrouiller quand elle est verrouillée, Verrouiller sinon ; Ouvrir la porte si elle
    /// sait ; rien pendant qu'elle bouge. Ce qui ouvre la porte se confirme sur la carte.
    /// Au menu, une lumière se bascule par le même id, allumée comme éteinte ; un verrou garde
    /// ses actions (elles demandent une confirmation).
    #[test]
    fn bascule_au_menu() {
        let item = |entity: &str, state: &str| entity_item(entity, Some(&json!({ "state": state, "attributes": { "friendly_name": "Bureau" } })));
        for state in ["on", "off"] {
            assert_eq!(item("light.bureau", state)["items"][0]["id"], "light.bureau/toggle", "{state}");
        }
        assert_eq!(item("cover.store", "open")["items"][0]["id"], "cover.store/toggle");
        assert_eq!(item("lock.porte", "locked")["items"][0]["id"], "lock.porte/unlock");
        assert_eq!(item("light.bureau", "unavailable")["id"], "light.bureau");
    }

    #[test]
    fn carte_d_une_serrure() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let lock = |state: &str, features: u64| json!({ "state": state, "attributes": { "friendly_name": "Porte", "supported_features": features } });
        let ids = |state: &Value| entity_actions("lock.porte", state).into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(&lock("locked", 0)), ["unlock"]);
        assert_eq!(ids(&lock("unlocked", 1)), ["lock", "open"]);
        assert_eq!(ids(&lock("jammed", 0)), ["lock", "unlock"]);
        assert!(ids(&lock("unlocking", 0)).is_empty());
        assert_eq!(entity_card("lock.porte", &lock("jammed", 0))["subtitle"], "bloqué");
        let card = confirm_card("lock.porte", &lock("locked", 0), "unlock");
        assert_eq!(card["body"], "Vraiment déverrouiller ?");
        assert_eq!(card["actions"], json!([{ "id": "confirm:unlock", "label": "Confirmer" }, { "id": "cancel", "label": "Annuler" }]));
        let call = service_call("lock.porte", "unlock");
        assert_eq!((&call["domain"], &call["service"]), (&json!("lock"), &json!("unlock")));
    }

    /// Le volume d'un lecteur est un curseur (muet : 🔇), à la place des boutons 🔉 🔊.
    #[test]
    fn curseur_de_volume() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let settings = Settings { base: String::new(), token: String::new(), players: vec![], menu: vec![], events: vec![] };
        let state = json!({ "state": "playing", "attributes": { "friendly_name": "Roam", "volume_level": 0.3, "is_volume_muted": true } });
        let card = card_of(&settings, "media_player.roam", &state);
        assert_eq!(card["sliders"], json!([{ "id": "volume", "value": 30.0, "label": "🔇" }]));
        assert_eq!(card["actions"].as_array().unwrap().len(), 3);
        let silent = card_of(&settings, "media_player.tv", &json!({ "state": "playing", "attributes": {} }));
        assert_eq!(silent["sliders"], json!([]));
    }

    /// `ha.state` : seulement quand l'état change, pas pour un attribut ; entités suivies sans doublon.
    #[test]
    fn evenement_ha_state() {
        let st = |state: &str, title: &str| json!({ "state": state, "attributes": { "friendly_name": "Porte", "title": title } });
        let event = state_event("binary_sensor.porte", &st("off", ""), &st("on", "")).unwrap();
        assert_eq!(event, json!({ "entity": "binary_sensor.porte", "name": "Porte", "from": "off", "to": "on", "attributes": { "friendly_name": "Porte", "title": "" } }));
        assert_eq!(state_event("media_player.roam", &st("playing", "a"), &st("playing", "b")), None);
        // Entité qui apparaît : pas d'état d'avant.
        assert_eq!(state_event("light.a", &Value::Null, &st("on", "")).unwrap()["from"], Value::Null);
        let settings = Settings { base: String::new(), token: String::new(), players: vec!["media_player.roam".into()], menu: vec!["light.a".into()], events: vec!["light.a".into(), "binary_sensor.porte".into()] };
        assert_eq!(settings.watched(), ["media_player.roam", "light.a", "binary_sensor.porte"]);
    }

    /// Entités proposées pour le menu : nom de Home Assistant, groupe par domaine ; ni script ni
    /// automatisation, sauf déjà au menu.
    #[test]
    fn entites_proposees_pour_le_menu() {
        let state = |id: &str, name: Option<&str>| json!({ "entity_id": id, "attributes": { "friendly_name": name } });
        let all = [state("light.cuisine", Some("Cuisine")), state("sensor.temp", None), state("script.dodo", Some("Dodo")), state("automation.matin", Some("Matin")), state("script.film", Some("Film"))];
        let settings = Settings { base: String::new(), token: String::new(), players: vec![], menu: vec!["script.film".into()], events: vec![] };
        let options = menu_options(&settings, &all);
        assert_eq!(options, [
            json!({ "value": "light.cuisine", "label": "Cuisine", "group": "light" }),
            json!({ "value": "sensor.temp", "label": "sensor.temp", "group": "sensor" }),
            json!({ "value": "script.film", "label": "Film", "group": "script" }),
        ]);
    }

    #[test]
    fn lecteur_au_menu() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
        let state = json!({ "state": "paused", "attributes": { "friendly_name": "Sonos Roam" } });
        assert_eq!(player_item("media_player.sonos_roam", Some(&state)), json!({ "id": "media_player.sonos_roam", "label": "Sonos Roam · en pause" }));
        let off = json!({ "state": "off", "attributes": { "friendly_name": "Télé" } });
        assert_eq!(player_item("media_player.tele", Some(&off))["label"], "Télé · éteint");
        assert_eq!(player_item("media_player.salon", None)["label"], "media_player.salon");
    }
}

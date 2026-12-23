//! Hôte de plugins : lance les plugins de config.yaml et parle avec eux en JSON-RPC sur stdio,
//! dans le format de MCP (Pooka est le client, chaque plugin un serveur). Le cœur ne sait rien de
//! ce que fait un plugin : il affiche ses cartes et lui renvoie les clics.
//!
//! - Réglages : les clés de son entrée autres que `name`, `command` et `args`, en JSON dans la
//!   variable d'environnement `POOKA_PLUGIN_SETTINGS` (jamais sur la ligne de commande). Quand
//!   son entrée change (à la main ou par le menu « Réglages »), Pooka relance le plugin seul.
//! - Réglages proposés au menu « Réglages » : notification `notifications/pooka/settings`
//!   `{ label, items: [{ key, label, type, help?, default?, options?, min?, max?, step?,
//!   placeholder?, columns? }] }`, à envoyer au lancement, avant de vérifier ses réglages (on doit pouvoir
//!   corriger une adresse fausse par le menu) ; gardée quand le plugin s'arrête, remplacée par un
//!   nouvel envoi. `type` : `bool` (case du menu), `choice` (`options` : textes ou `{ value,
//!   label }`, un sous-menu), `text`, `number`, `secret` (une carte de saisie), `list` (liste de
//!   textes : un sous-menu pour retirer un élément ou en ajouter un ; avec `options`, `{ value,
//!   label, group? }`, une fenêtre où les cocher), `table` (liste de lignes, chacune avec les
//!   `columns` du réglage, `[{ key, label, type?, options?, required?, default?, min?, max?, step?,
//!   placeholder?, grow? }]` : une fenêtre en grille où les ajouter, modifier, retirer). Voir `settings`.
//! - Carte vivante : notification `notifications/pooka/card`, paramètres `{ card: { id, title,
//!   subtitle?, body?, stats?: [{ value, label?, accent? }], image?, progress?, web?: { url, width?, height?, key? }, actions: [{ id,
//!   label, icon? }], sliders?: [{ id, value,
//!   min?, max?, step?, label? }], menu?: [{ id, label }], display? }, event?, open? }`, ou
//!   `{ card: { id, remove: true } }` pour la retirer. `stats` : des valeurs en gros, côte à côte,
//!   avec une petite étiquette dessous (`accent` : celle qu'on règle, en couleur). `sliders` : des curseurs (voir
//!   `pooka_action` plus bas). `event` :
//!   quelque chose vient de se passer (la carte se montre, puis s'efface) ; `open` : on vient de
//!   l'ouvrir depuis le menu du plugin (elle reste jusqu'à ce qu'on la ferme). `icon` : une icône
//!   du cœur (`edit`, `open`, `folder`, `copy`… : `ICONS` de app/src/icons.ts) à la place du
//!   libellé, qui devient l'infobulle. `menu` : l'engrenage de la carte ; `close` y est l'action du
//!   ×. `display` : son mode d'affichage par défaut (`always`, `events`, `hidden`), que
//!   l'engrenage propose de changer. `web` : une page web dans la carte, en `http(s)`, isolée du
//!   cœur, rechargée quand `key` change. Voir app/src/live.ts.
//! - L'avatar agit : notification `notifications/pooka/command`, paramètres = une `Command`. Une
//!   commande illisible est écrite dans le journal du plugin. `{ kind: "mood", mood?, talking?,
//!   values?, seconds? }` : humeur de fond (voir `mood` de la ligne de commande), par exemple
//!   `{ "kind": "mood", "mood": "happy", "talking": true }` ou `{ "kind": "mood", "values":
//!   { "smile": 0.8, "ear": -10 } }` ; elle part avec le plugin (fin de la parole comprise).
//! - Réglage ajouté depuis l'avatar (une exception, par exemple) : notification
//!   `notifications/pooka/config_add` `{ key, value }`. Pooka ajoute `value` à la liste `key` de
//!   l'entrée du plugin dans config.yaml, sans toucher au reste du fichier. Son pendant,
//!   `notifications/pooka/config_remove` `{ key, value }`, retire `value` de la liste (une liste
//!   vidée devient `[]`).
//! - Réglage changé depuis l'avatar (une case du menu, par exemple) : notification
//!   `notifications/pooka/config_set` `{ key, value }`, `value` booléen, nombre ou texte. Pooka
//!   règle `key` dans l'entrée du plugin (ajoutée au besoin), en gardant le commentaire de la
//!   ligne. Le plugin applique lui-même le changement (comme pour `config_add` et `config_remove`) :
//!   Pooka ne le relance pas.
//! - Clic sur un bouton : appel de l'outil `pooka_action` du plugin, `{ card, action }` ; un
//!   curseur relâché (`sliders` de la carte), `{ card, action, value }`, `action` étant son id.
//! - Carte de saisie, pour demander une valeur : notification `notifications/pooka/input`
//!   `{ id, title, body?, field, submit?, focus?, seconds?, emotion? }`. `field` : `{ type, value?,
//!   options?, min?, max?, step?, placeholder?, set?, format? }` (voir `Field`), `type` parmi
//!   `text`, `number`, `secret`, `choice` (`options` : textes ou `{ value, label }`), `bool` et
//!   `range` (deux curseurs entre `min` et `max`, valeur `[début, fin]` ; `format: "time"` : des
//!   durées, en secondes) ; `submit` :
//!   libellé du bouton qui valide ; `focus` : le clavier vient tout de suite à la carte (quand
//!   elle répond à un choix de l'utilisateur dans le menu ; sinon, à son premier clic dans le
//!   champ) ; `seconds` : délai, 0 par défaut (jusqu'à la réponse). La réponse appelle l'outil
//!   `pooka_input` du plugin, `{ id, value }` (texte, nombre, booléen ou `[début, fin]`), `value` à `null` si la
//!   carte est fermée. Un secret n'est jamais montré : Pooka retire sa `value` (`set` dit qu'il en
//!   existe un) ; valider le champ vide le garde (réponse `null`).
//! - Éléments du menu de l'avatar : notification `notifications/pooka/menu`
//!   `{ items: [{ id, label, checked?, items? }] }` (`checked` : case à cocher ; `items` :
//!   sous-menu), qui remplace ceux du plugin (liste
//!   vide : aucun). Ils vont en
//!   tête du menu maison et du systray ; le choix d'un élément appelle l'outil `pooka_menu` du
//!   plugin, `{ item }`. Ils disparaissent avec le plugin.
//! - Menu relayé ailleurs (une télécommande sur une page web, par exemple) : notification
//!   `notifications/pooka/menu_watch` `{ plugins: [nom…] }`. Pooka envoie alors au plugin, tout de
//!   suite puis à chaque changement, `notifications/pooka/menu_items` `{ plugins: [{ plugin,
//!   items }] }` : les éléments de menu de ces plugins-là (ceux qui tournent), jamais ceux du cœur
//!   (Raccourcis, Réglages, Quitter…). `notifications/pooka/menu_choose` `{ plugin, item }` choisit
//!   un élément, comme dans le menu de l'avatar, s'il fait partie de ce qui lui est envoyé.
//! - Demander quelque chose à Pooka : requêtes `pooka/state`, `pooka/menu_list` et
//!   `pooka/menu_choose` (avec un `id`, Pooka répond), voir `query`.
//! - Demander quelque chose à un autre plugin : requête `pooka/service` `{ kind, request }`. Celui
//!   qui fournit `kind` (`provides`) reçoit l'outil `pooka_service` `{ kind, request }`, et sa
//!   réponse (`structuredContent`, ou une erreur) revient : `{ provided, result?, error? }`.
//! - Touches globales : notification `notifications/pooka/hotkeys` `{ items: [{ keys, item }] }`,
//!   qui remplace celles du plugin (liste vide : aucune). `keys` s'écrit comme `hotkey` de
//!   config.yaml (`PrintScreen`, `Ctrl+Shift+S`…). Pooka réserve chaque touche pour lui ; un appui,
//!   depuis n'importe quelle appli, appelle son outil `pooka_menu`, `{ item, hotkey: true }`. Une
//!   touche illisible ou déjà prise est dite par l'avatar. Elles sont rendues avec le plugin.
//!   Un `keys` qui finit par `DoubleClick` (`Super+DoubleClick`, `Ctrl+Alt+DoubleClick`…) est un
//!   geste sur l'avatar : un double-clic avec exactement ces touches enfoncées appelle `pooka_menu`,
//!   `{ item, gesture: true }`, au lieu de la réaction habituelle (voir `Gesture`). Un élément
//!   choisi dans Réglages › Double-clic arrive de la même façon. Avec `hotkey` ou `gesture`, aucun
//!   menu n'est ouvert : rien à attendre avant d'agir.
//! - Actions pour les fichiers déposés sur l'avatar : notification `notifications/pooka/files`
//!   `{ items: [{ id, label, ext?, dirs?, files?, single?, inside? }] }`, qui remplace celles du
//!   plugin (voir `files::Filter`). Le choix d'une action appelle l'outil `pooka_files` du plugin,
//!   `{ action, paths }`.
//! - Commande pour un service : notification `notifications/pooka/run` `{ kind, command }` (par
//!   exemple `terminal` : la commande est tapée dans le terminal de Pooka, qui s'ouvre).
//! - Événement de contexte : notification `notifications/pooka/event` `{ type, data }` (voir
//!   `events`).
//! - Abonnement aux événements (un plugin destination) : notification `notifications/pooka/subscribe`
//!   `{ types: ["activity.*", "window.focus"] }` (`*` : tous ; `x.*` : ceux qui commencent par
//!   `x.`), qui remplace ses abonnements. Pooka lui envoie aussitôt le dernier événement gardé de
//!   chaque type retenu (l'état courant), puis chaque nouvel événement, par la notification
//!   `notifications/pooka/event` avec l'événement entier `{ seq, v, time, source, type, data }`.
//!   Un plugin ne reçoit pas les siens.
//! - Dossier de données du plugin, pour garder un état d'un lancement à l'autre : variable
//!   d'environnement `POOKA_PLUGIN_DATA` (`data/<nom>/`, à côté de config.yaml, créé au besoin).
//! - Langue de l'interface : variable d'environnement `POOKA_LANG` (`fr`, `en`…), dans laquelle le
//!   plugin écrit ses libellés, cartes et bulles (crate `pooka-i18n`). Quand elle change, Pooka
//!   relance tous les plugins.
//! - ffmpeg : variable d'environnement `POOKA_FFMPEG`, son chemin complet, absente s'il est
//!   introuvable (voir `ffmpeg`). Un plugin qui s'en sert envoie `notifications/pooka/uses`
//!   `{ tools: ["ffmpeg"] }` : il est relancé quand ce chemin change dans config.yaml.
//! - Service fourni à Pooka : notification `notifications/pooka/provides` `{ kinds: ["terminal"] }`.
//!   Pooka lui confie alors ce genre de travail (un élément `terminal:` du menu de config.yaml) par
//!   l'outil `pooka_run`, `{ kind, command }`.
//! - Terminal (plugin qui fournit `terminal`) : voir `terminal`.
//! - Connecteur de chat (`notifications/pooka/chat_connector`, outil `pooka_chat`) : voir `chat`.
//! - Le plugin s'arrête quand son entrée se ferme (tué après `STOP_GRACE`) ; Pooka le relance
//!   s'il plante.
//! - Sa sortie d'erreur va dans `logs/<nom>.log`, à côté de config.yaml.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use pooka_i18n::t;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// À la fermeture de Pooka, ou à l'arrêt d'un plugin dont l'entrée a changé, temps laissé au
/// plugin pour finir (un dernier envoi) avant d'être tué.
const STOP_GRACE: Duration = Duration::from_secs(2);
/// Plugin arrêté : temps laissé à la lecture de sa sortie pour finir, avant de l'abandonner (un
/// processus qu'il a lancé peut la garder ouverte).
const READER_GRACE: Duration = Duration::from_secs(3);

/// Entrée de `plugins:` dans config.yaml.
#[derive(Deserialize, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    /// Programme à lancer ; sinon `plugins/<name>/plugin.py` ou l'exe du plugin (dans son
    /// dossier, ou compilé dans `plugins/target/release/`), cherché depuis l'exécutable.
    pub command: Option<String>,
    /// Plugin à lancer sous ce nom, cherché comme sans `command` (`pooka-plugin-chat`…) : plusieurs
    /// entrées pour le même plugin, chacune avec ses réglages (un connecteur de chat par serveur).
    pub plugin: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// `false` : plugin coupé (Réglages › Plugins) ; son entrée et ses réglages restent.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Réglages propres au plugin, transmis sans être lus.
    #[serde(flatten)]
    pub settings: BTreeMap<String, Value>,
}

/// Élément de menu fourni par un plugin ; avec `items`, un sous-menu (son `id` est alors ignoré).
#[derive(Deserialize, Serialize, Clone)]
pub struct MenuItem {
    #[serde(default)]
    pub id: String,
    pub label: String,
    /// Case à cocher, cochée ou non.
    #[serde(default)]
    pub checked: Option<bool>,
    #[serde(default)]
    pub items: Vec<MenuItem>,
}

/// Touche globale demandée par un plugin : `keys` appelle son élément de menu `item`.
#[derive(Deserialize)]
struct Hotkey {
    keys: String,
    item: String,
}

/// Touches enfoncées pendant un double-clic sur l'avatar ; `meta` : la touche Windows (Cmd sous
/// macOS), `Super` dans un geste.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gesture {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl Gesture {
    /// `Super+DoubleClick`, `Ctrl+Alt+DoubleClick`, `DoubleClick`… : `None` si ce n'est pas un geste
    /// (une touche globale), une erreur pour une touche inconnue devant `DoubleClick`.
    fn parse(keys: &str) -> Option<Result<Gesture, String>> {
        let mut parts: Vec<String> = keys.split('+').map(|k| k.trim().to_ascii_lowercase()).collect();
        if parts.pop().as_deref() != Some("doubleclick") {
            return None;
        }
        let mut gesture = Gesture::default();
        for part in parts {
            let flag = match part.as_str() {
                "ctrl" | "control" => &mut gesture.ctrl,
                "alt" | "option" => &mut gesture.alt,
                "shift" => &mut gesture.shift,
                "super" | "win" | "windows" | "meta" | "cmd" | "command" => &mut gesture.meta,
                other => return Some(Err(format!("touche inconnue dans un geste : {other}"))),
            };
            *flag = true;
        }
        Some(Ok(gesture))
    }
}

/// Carte de saisie demandée par un plugin (`notifications/pooka/input`).
#[derive(Deserialize, Serialize)]
struct InputCard {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    field: Option<super::Field>,
    /// Sans `field` : des boutons, dont le libellé cliqué est la réponse.
    #[serde(default)]
    choices: Vec<String>,
    #[serde(default)]
    submit: Option<String>,
    #[serde(default)]
    focus: bool,
    #[serde(default)]
    seconds: f64,
    #[serde(default)]
    emotion: Option<String>,
}

impl InputCard {
    fn read(params: &Value) -> Result<InputCard, String> {
        let card: InputCard = serde_json::from_value(params.clone()).map_err(|e| e.to_string())?;
        if card.field.is_none() && card.choices.is_empty() {
            return Err("ni champ (`field`), ni boutons (`choices`)".into());
        }
        Ok(card)
    }
}

/// Une demande en attente : qui la fait, l'`id` de sa requête, et qui doit répondre.
struct Asked {
    from: String,
    id: Value,
    provider: String,
}

/// Réponse d'un service (celle d'un outil MCP, `structuredContent`) → réponse à `pooka/service`.
fn service_result(msg: &Value) -> Value {
    let result = &msg["result"];
    let error = msg["error"]["message"].as_str().or_else(|| (result["isError"] == true).then(|| result["content"][0]["text"].as_str().unwrap_or_default()));
    match error {
        Some(e) => json!({ "provided": true, "error": e }),
        None => json!({ "provided": true, "result": result["structuredContent"] }),
    }
}

/// Plugin lancé : son entrée de config.yaml, et de quoi l'arrêter seul.
struct Running {
    entry: Entry,
    /// Langue reçue au lancement (`POOKA_LANG`).
    language: String,
    /// ffmpeg reçu au lancement (`POOKA_FFMPEG`).
    ffmpeg: Option<PathBuf>,
    /// Arrêt demandé (entrée changée ou retirée) : il n'est plus relancé, et ce qu'il dit encore
    /// est ignoré.
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

#[derive(Default)]
pub struct Host {
    running: Mutex<HashMap<String, Running>>,
    stdins: Mutex<HashMap<String, ChildStdin>>,
    /// Éléments de menu de chaque plugin, par nom de plugin.
    menus: Mutex<BTreeMap<String, Vec<MenuItem>>>,
    /// Réglages déclarés par chaque plugin (menu « Réglages »), gardés quand il s'arrête.
    settings: Mutex<BTreeMap<String, super::settings::Schema>>,
    /// Plugin qui fournit chaque service (`terminal`…).
    providers: Mutex<HashMap<String, String>>,
    /// Demandes d'un plugin à un service d'un autre (`pooka/service`), par l'id de la requête
    /// envoyée au second.
    asked: Mutex<HashMap<u64, Asked>>,
    /// Types d'événements auxquels chaque plugin est abonné.
    subscriptions: Mutex<HashMap<String, Vec<String>>>,
    /// Plugins qui relaient le menu (`menu_watch`) : pour chacun, les plugins dont il reçoit les
    /// éléments de menu.
    menu_watchers: Mutex<HashMap<String, Vec<String>>>,
    /// Touches globales réservées pour chaque plugin.
    hotkeys: Mutex<HashMap<String, Vec<Shortcut>>>,
    /// Gestes sur l'avatar de chaque plugin : (geste, élément de menu appelé).
    gestures: Mutex<BTreeMap<String, Vec<(Gesture, String)>>>,
    /// Actions de chaque plugin pour les fichiers déposés.
    file_actions: Mutex<BTreeMap<String, Vec<super::files::PluginAction>>>,
    /// Plugins qui se servent de ffmpeg (`notifications/pooka/uses`), gardés quand ils s'arrêtent.
    ffmpeg_users: Mutex<HashSet<String>>,
    children: Mutex<HashMap<String, Child>>,
    /// Dernière fois que l'utilisateur s'est servi de chaque plugin (voir `dnd`).
    used: Mutex<HashMap<String, Instant>>,
    next_id: AtomicU64,
    stopping: AtomicBool,
}

/// Plugins lancés, arrêtés et relancés par `Host::sync`.
#[derive(Default, Serialize)]
pub struct Changes {
    pub started: Vec<String>,
    pub stopped: Vec<String>,
    pub restarted: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.started.is_empty() && self.stopped.is_empty() && self.restarted.is_empty()
    }
}

impl Host {
    /// Fait tourner les plugins de `entries` (`plugins:` de config.yaml) : lance les nouveaux,
    /// arrête ceux qui n'y sont plus, relance ceux dont l'entrée a changé (ou qui parlent une autre
    /// langue que l'interface, ou se servent d'un ffmpeg qui n'est plus le bon) ; les autres continuent. Une entrée en double (même nom) ou coupée
    /// (`enabled: false`) est ignorée. Bloque le temps d'arrêter ceux qui partent.
    pub fn sync<R: Runtime>(self: &Arc<Self>, app: &AppHandle<R>, entries: Vec<Entry>) -> Changes {
        let mut wanted: Vec<Entry> = Vec::new();
        for entry in entries {
            if entry.enabled == Some(false) {
                continue;
            }
            if wanted.iter().any(|w| w.name == entry.name) {
                log(&entry.name, "entrée en double dans config.yaml : seule la première compte");
            } else if entry.name == super::settings::CORE {
                log(&entry.name, "nom réservé au cœur de pooka : plugin ignoré");
            } else {
                wanted.push(entry);
            }
        }
        let language = pooka_i18n::language();
        let ffmpeg = super::ffmpeg::find();
        let (stop, start): (Vec<String>, Vec<Entry>) = {
            let users = self.ffmpeg_users.lock().unwrap();
            let running = self.running.lock().unwrap();
            let changed = |e: &Entry| running.get(&e.name).is_none_or(|r| r.entry != *e || r.language != language || (r.ffmpeg != ffmpeg && users.contains(&e.name)));
            let stop = running.keys().filter(|n| wanted.iter().all(|w| w.name != **n || changed(w))).cloned().collect();
            (stop, wanted.iter().filter(|e| changed(e)).cloned().collect())
        };
        let mut changes = Changes::default();
        for name in stop {
            self.stop_one(app, &name);
            if start.iter().any(|e| e.name == name) {
                changes.restarted.push(name);
            } else {
                changes.stopped.push(name);
            }
        }
        self.settings.lock().unwrap().retain(|name, _| wanted.iter().any(|w| w.name == *name));
        for entry in start {
            if !changes.restarted.contains(&entry.name) {
                changes.started.push(entry.name.clone());
            }
            let (host, app, stop) = (self.clone(), app.clone(), Arc::new(AtomicBool::new(false)));
            let (name, flag, running, tool) = (entry.name.clone(), stop.clone(), entry.clone(), ffmpeg.clone());
            let thread = std::thread::spawn(move || host.supervise(&app, &entry, tool.as_deref(), &flag));
            self.running.lock().unwrap().insert(name, Running { entry: running, language: language.clone(), ffmpeg: ffmpeg.clone(), stop, thread });
        }
        changes
    }

    /// Arrête le plugin seul : son entrée se ferme, il est tué s'il tourne encore après
    /// `STOP_GRACE`. Ses cartes, son menu et ses services disparaissent ; ses réglages déclarés
    /// restent (pour le menu « Réglages »).
    fn stop_one<R: Runtime>(&self, app: &AppHandle<R>, name: &str) {
        let Some(running) = self.running.lock().unwrap().remove(name) else { return };
        running.stop.store(true, Ordering::Relaxed);
        self.stdins.lock().unwrap().remove(name);
        let child = self.children.lock().unwrap().remove(name);
        if let Some(mut child) = child {
            let deadline = Instant::now() + STOP_GRACE;
            while Instant::now() < deadline && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        let deadline = Instant::now() + READER_GRACE;
        while Instant::now() < deadline && !running.thread.is_finished() {
            std::thread::sleep(Duration::from_millis(50));
        }
        if running.thread.is_finished() {
            let _ = running.thread.join();
        } else {
            log(name, "sa sortie reste ouverte après son arrêt : lecture abandonnée");
        }
        self.gone(app, name);
    }

    /// Le plugin ne tourne plus : ses cartes, son menu et ses services disparaissent avec lui.
    fn gone<R: Runtime>(&self, app: &AppHandle<R>, name: &str) {
        super::events::publish(app, "pooka", "plugin.stopped", json!({ "name": name }));
        self.stdins.lock().unwrap().remove(name);
        self.providers.lock().unwrap().retain(|_, p| p != name);
        // Ceux qui attendaient sa réponse n'en auront pas.
        let lost: Vec<Asked> = {
            let mut asked = self.asked.lock().unwrap();
            let ids: Vec<u64> = asked.iter().filter(|(_, a)| a.provider == name || a.from == name).map(|(id, _)| *id).collect();
            ids.iter().filter_map(|id| asked.remove(id)).collect()
        };
        for a in lost {
            self.send(&a.from, json!({ "jsonrpc": "2.0", "id": a.id, "result": { "provided": false } }));
        }
        self.subscriptions.lock().unwrap().remove(name);
        self.menu_watchers.lock().unwrap().remove(name);
        self.drop_hotkeys(app, name);
        self.file_actions.lock().unwrap().remove(name);
        super::chat::gone(app, name);
        super::dnd::gone(app, name);
        if self.menus.lock().unwrap().remove(name).is_some() {
            super::refresh_tray(app);
            self.send_menus();
        }
        let _ = app.emit("plugin_gone", name);
    }

    /// Le plugin a changé son entrée lui-même (`config_set`, `config_add`) et applique le
    /// changement : son entrée connue suit config.yaml, sans relance.
    fn adopt(&self, name: &str) {
        let entry = super::load_config().ok().and_then(|c| c.plugins).and_then(|p| p.into_iter().find(|e| e.name == name));
        if let (Some(entry), Some(running)) = (entry, self.running.lock().unwrap().get_mut(name)) {
            running.entry = entry;
        }
    }

    /// Fait tourner le plugin, et le relance s'il s'arrête (de plus en plus lentement s'il
    /// replante aussitôt), jusqu'à la fermeture de Pooka ou l'arrêt demandé (`stop`).
    fn supervise<R: Runtime>(&self, app: &AppHandle<R>, entry: &Entry, ffmpeg: Option<&Path>, stop: &AtomicBool) {
        let stopped = || self.stopping.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed);
        let mut delay = Duration::from_secs(2);
        while !stopped() {
            let started = Instant::now();
            if let Err(e) = self.run(app, entry, ffmpeg, stop) {
                log(&entry.name, &e);
            }
            if stopped() {
                break;
            }
            delay = if started.elapsed() > Duration::from_secs(60) { Duration::from_secs(2) } else { (delay * 2).min(Duration::from_secs(60)) };
            log(&entry.name, &format!("arrêté ; relance dans {} s", delay.as_secs()));
            let until = Instant::now() + delay;
            while Instant::now() < until && !stopped() {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    fn run<R: Runtime>(&self, app: &AppHandle<R>, entry: &Entry, ffmpeg: Option<&Path>, stop: &AtomicBool) -> Result<(), String> {
        let name = &entry.name;
        let (program, args) = command_of(entry)?;
        let settings = serde_json::to_string(&entry.settings).map_err(|e| e.to_string())?;
        let data = data_dir(name);
        let _ = std::fs::create_dir_all(&data);
        let mut cmd = std::process::Command::new(&program);
        cmd.args(&args)
            .env("POOKA_PLUGIN_SETTINGS", settings)
            .env("POOKA_PLUGIN_DATA", &data)
            .env("POOKA_LANG", pooka_i18n::language())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log_file(name).map_or_else(|_| Stdio::null(), Stdio::from));
        match ffmpeg {
            Some(path) => cmd.env("POOKA_FFMPEG", path),
            None => cmd.env_remove("POOKA_FFMPEG"),
        };
        super::platform::no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("lancement de {program} impossible : {e}"))?;
        let stdout = child.stdout.take().ok_or("sortie du plugin indisponible")?;
        if let Some(stdin) = child.stdin.take() {
            self.stdins.lock().unwrap().insert(name.clone(), stdin);
        }
        self.children.lock().unwrap().insert(name.clone(), child);
        // Arrêt demandé pendant le lancement : `stop_one` n'a pas trouvé le processus, il est
        // arrêté ici.
        if stop.load(Ordering::Relaxed) {
            self.stdins.lock().unwrap().remove(name);
            let child = self.children.lock().unwrap().remove(name);
            if let Some(mut child) = child {
                let _ = child.kill();
                let _ = child.wait();
            }
            return Ok(());
        }
        self.request(name, "initialize", json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "experimental": { "pooka": {} } },
            "clientInfo": { "name": "pooka", "version": env!("CARGO_PKG_VERSION") },
        }));
        self.send(name, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        super::events::publish(app, "pooka", "plugin.started", json!({ "name": name }));
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            // Arrêt demandé : ce qu'il dit encore ne compte plus (sa relance aura son propre menu).
            if !stop.load(Ordering::Relaxed) {
                self.handle(app, name, &line);
            }
        }
        // Sortie fermée : le plugin s'est arrêté (`stop_one` s'occupe d'un arrêt demandé).
        if !stop.load(Ordering::Relaxed) {
            let child = self.children.lock().unwrap().remove(name);
            if let Some(mut child) = child {
                let _ = child.wait();
            }
            self.gone(app, name);
        }
        Ok(())
    }

    fn send(&self, plugin: &str, msg: Value) {
        if let Some(stdin) = self.stdins.lock().unwrap().get_mut(plugin) {
            let _ = writeln!(stdin, "{msg}").and_then(|_| stdin.flush());
        }
    }

    fn request(&self, plugin: &str, method: &str, params: Value) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.send(plugin, json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
    }

    /// Appel d'un outil du plugin, sans attendre sa réponse.
    pub fn call(&self, plugin: &str, tool: &str, arguments: Value) {
        self.request(plugin, "tools/call", json!({ "name": tool, "arguments": arguments }));
    }

    /// Notification au plugin.
    pub fn notify(&self, plugin: &str, method: &str, params: Value) {
        self.send(plugin, json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// L'utilisateur se sert du plugin : ce qu'il répond n'est pas retenu par « Ne pas déranger ».
    fn touch(&self, plugin: &str) {
        self.used.lock().unwrap().insert(plugin.into(), Instant::now());
    }

    pub fn recent(&self, plugin: &str) -> bool {
        self.used.lock().unwrap().get(plugin).is_some_and(|t| t.elapsed() < super::dnd::RECENT)
    }

    /// Clic sur un bouton d'une carte du plugin.
    pub fn action(&self, plugin: &str, card: &str, action: &str, value: Option<Value>) {
        self.touch(plugin);
        let mut arguments = json!({ "card": card, "action": action });
        if let Some(value) = value {
            arguments["value"] = value;
        }
        self.request(plugin, "tools/call", json!({ "name": "pooka_action", "arguments": arguments }));
    }

    /// Réponse à une carte de saisie du plugin (`null` : fermée sans réponse).
    pub fn input(&self, plugin: &str, id: &str, value: Value) {
        self.touch(plugin);
        self.request(plugin, "tools/call", json!({ "name": "pooka_input", "arguments": { "id": id, "value": value } }));
    }

    /// Choix d'un élément de menu du plugin, par l'utilisateur.
    pub fn menu(&self, plugin: &str, item: &str) {
        self.touch(plugin);
        self.choose_item(plugin, item);
    }

    /// Le même choix, par un plugin (`query`, un script Lua) : c'est l'utilisateur qui s'en sert
    /// seulement s'il vient de se servir de ce plugin-là (une touche, un élément de « Scripts »).
    pub fn menu_for(&self, from: &str, plugin: &str, item: &str) {
        if self.recent(from) {
            self.touch(plugin);
        }
        self.choose_item(plugin, item);
    }

    fn choose_item(&self, plugin: &str, item: &str) {
        self.request(plugin, "tools/call", json!({ "name": "pooka_menu", "arguments": { "item": item } }));
    }

    /// Réserve les touches globales demandées par le plugin, à la place des précédentes. Une
    /// touche illisible ou déjà prise (par une autre appli, le menu ou un autre plugin) est dite
    /// par l'avatar ; les autres sont réservées quand même.
    fn set_hotkeys<R: Runtime>(&self, app: &AppHandle<R>, plugin: &str, wanted: Vec<Hotkey>) {
        self.drop_hotkeys(app, plugin);
        let mut reserved = Vec::new();
        let mut gestures = Vec::new();
        for Hotkey { keys, item } in wanted {
            match Gesture::parse(&keys) {
                Some(Ok(gesture)) => {
                    gestures.push((gesture, item));
                    continue;
                }
                Some(Err(e)) => {
                    log(plugin, &format!("geste « {keys} » ignoré : {e}"));
                    super::run_command(app, super::Command::Say { text: t!("hotkey-unavailable", keys = keys.as_str(), error = e), emotion: Some("sad".into()) });
                    continue;
                }
                None => {}
            }
            let owner = plugin.to_string();
            let done = super::parse_keys(&keys).and_then(|shortcut| {
                app.global_shortcut()
                    .on_shortcut(shortcut, move |app, _, event| {
                        if event.state == ShortcutState::Pressed {
                            let host = app.state::<Arc<Host>>();
                            host.touch(&owner);
                            host.request(&owner, "tools/call", json!({ "name": "pooka_menu", "arguments": { "item": item, "hotkey": true } }));
                        }
                    })
                    .map(|()| shortcut)
                    .map_err(|e| e.to_string())
            });
            match done {
                Ok(shortcut) => reserved.push(shortcut),
                Err(e) => {
                    log(plugin, &format!("touche « {keys} » non réservée : {e}"));
                    super::run_command(app, super::Command::Say { text: t!("hotkey-unavailable", keys = keys.as_str(), error = e), emotion: Some("sad".into()) });
                }
            }
        }
        self.hotkeys.lock().unwrap().insert(plugin.to_string(), reserved);
        self.gestures.lock().unwrap().insert(plugin.to_string(), gestures);
    }

    /// Double-clic sur l'avatar avec les touches de `gesture` : appelle le premier plugin qui a
    /// déclaré ce geste ; `false` si aucun.
    pub fn gesture(&self, gesture: Gesture) -> bool {
        let found = self.gestures.lock().unwrap().iter().find_map(|(plugin, list)| list.iter().find(|(g, _)| *g == gesture).map(|(_, item)| (plugin.clone(), item.clone())));
        let Some((plugin, item)) = found else { return false };
        self.gesture_menu(&plugin, &item);
        true
    }

    /// Élément de menu du plugin lancé par un double-clic sur l'avatar (un geste du plugin, ou
    /// l'action choisie dans Réglages › Double-clic) : `{ item, gesture: true }`. Pas de menu
    /// ouvert, donc rien à attendre avant d'agir (une capture d'écran, par exemple).
    pub fn gesture_menu(&self, plugin: &str, item: &str) {
        self.touch(plugin);
        self.request(plugin, "tools/call", json!({ "name": "pooka_menu", "arguments": { "item": item, "gesture": true } }));
    }

    /// Rend les touches globales et les gestes du plugin.
    fn drop_hotkeys<R: Runtime>(&self, app: &AppHandle<R>, plugin: &str) {
        self.gestures.lock().unwrap().remove(plugin);
        let old = self.hotkeys.lock().unwrap().remove(plugin);
        for shortcut in old.into_iter().flatten() {
            let _ = app.global_shortcut().unregister(shortcut);
        }
    }

    /// Actions des plugins pour les fichiers déposés, par plugin.
    pub fn file_actions(&self) -> Vec<(String, Vec<super::files::PluginAction>)> {
        self.file_actions.lock().unwrap().iter().map(|(p, a)| (p.clone(), a.clone())).collect()
    }

    /// Choix d'une action du plugin pour des fichiers déposés.
    pub fn files(&self, plugin: &str, action: &str, paths: &[String]) {
        self.touch(plugin);
        self.request(plugin, "tools/call", json!({ "name": "pooka_files", "arguments": { "action": action, "paths": paths } }));
    }

    /// Confie `command` au plugin qui fournit `kind` ; `false` s'il n'y en a pas.
    pub fn delegate(&self, kind: &str, command: &str) -> bool {
        let Some(plugin) = self.providers.lock().unwrap().get(kind).cloned() else { return false };
        self.touch(&plugin);
        self.request(&plugin, "tools/call", json!({ "name": "pooka_run", "arguments": { "kind": kind, "command": command } }));
        true
    }

    /// Un plugin demande quelque chose au service `kind` d'un autre : la réponse lui revient quand
    /// elle arrive (`handle`) ; `{ provided: false }` tout de suite si personne ne le fournit.
    fn ask_service(&self, from: &str, id: Value, params: &Value) {
        let kind = params["kind"].as_str().unwrap_or_default();
        let Some(provider) = self.providers.lock().unwrap().get(kind).cloned() else {
            return self.send(from, json!({ "jsonrpc": "2.0", "id": id, "result": { "provided": false } }));
        };
        let request = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.asked.lock().unwrap().insert(request, Asked { from: from.into(), id, provider: provider.clone() });
        let arguments = json!({ "kind": kind, "request": params["request"] });
        self.send(&provider, json!({ "jsonrpc": "2.0", "id": request, "method": "tools/call", "params": { "name": "pooka_service", "arguments": arguments } }));
    }

    /// Notification au plugin qui fournit `kind` ; `false` s'il n'y en a pas.
    pub fn notify_provider(&self, kind: &str, method: &str, params: Value) -> bool {
        let Some(plugin) = self.providers.lock().unwrap().get(kind).cloned() else { return false };
        self.send(&plugin, json!({ "jsonrpc": "2.0", "method": method, "params": params }));
        true
    }

    /// Envoie un événement publié aux plugins abonnés à son type, sauf à celui qui l'a publié.
    pub fn deliver(&self, source: &str, kind: &str, event: &Value) {
        let targets: Vec<String> = self
            .subscriptions
            .lock()
            .unwrap()
            .iter()
            .filter(|(plugin, types)| *plugin != source && types.iter().any(|t| matches(t, kind)))
            .map(|(plugin, _)| plugin.clone())
            .collect();
        for plugin in targets {
            self.send(&plugin, json!({ "jsonrpc": "2.0", "method": "notifications/pooka/event", "params": event }));
        }
    }

    /// Éléments de menu des plugins, par plugin.
    pub fn menu_items(&self) -> Vec<(String, Vec<MenuItem>)> {
        self.menus.lock().unwrap().iter().map(|(p, items)| (p.clone(), items.clone())).collect()
    }

    /// Envoie aux plugins qui relaient le menu (`menu_watch`) les éléments des plugins qu'ils
    /// suivent.
    fn send_menus(&self) {
        let watchers = self.menu_watchers.lock().unwrap().clone();
        if watchers.is_empty() {
            return;
        }
        let menus = self.menus.lock().unwrap().clone();
        for (watcher, plugins) in watchers {
            let list = watched_menus(&menus, &plugins);
            self.send(&watcher, json!({ "jsonrpc": "2.0", "method": "notifications/pooka/menu_items", "params": { "plugins": list } }));
        }
    }

    /// Choix d'un élément de menu par un plugin qui relaie le menu : seulement un élément (pas un
    /// sous-menu) d'un plugin qu'il suit, tel qu'il est en ce moment.
    fn choose(&self, watcher: &str, plugin: &str, item: &str) -> Result<(), String> {
        let followed = self.menu_watchers.lock().unwrap().get(watcher).is_some_and(|ps| ps.iter().any(|p| p == plugin));
        if !followed {
            return Err(format!("menu_choose : « {plugin} » n'est pas suivi (menu_watch)"));
        }
        if !self.menus.lock().unwrap().get(plugin).is_some_and(|items| has_item(items, item)) {
            return Err(format!("menu_choose : « {item} » absent du menu de {plugin}"));
        }
        self.menu(plugin, item);
        Ok(())
    }

    /// Arrête les plugins : leur entrée se ferme (ils doivent alors quitter), et ceux qui tournent
    /// encore après `STOP_GRACE` (le temps d'un dernier envoi) sont tués.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.stdins.lock().unwrap().clear();
        let mut children: Vec<Child> = self.children.lock().unwrap().drain().map(|(_, c)| c).collect();
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline && children.iter_mut().any(|c| matches!(c.try_wait(), Ok(None))) {
            std::thread::sleep(Duration::from_millis(50));
        }
        for mut child in children {
            let _ = child.kill();
        }
    }

    fn handle<R: Runtime>(&self, app: &AppHandle<R>, plugin: &str, line: &str) {
        if let Ok(msg) = serde_json::from_str::<Value>(line) {
            // Réponse d'un service demandé par un autre plugin.
            if msg.get("method").is_none() {
                let asked = msg["id"].as_u64().and_then(|id| self.asked.lock().unwrap().remove(&id));
                if let Some(a) = asked {
                    self.send(&a.from, json!({ "jsonrpc": "2.0", "id": a.id, "result": service_result(&msg) }));
                }
                return;
            }
            if msg["method"] == "pooka/service" && msg.get("id").is_some() {
                self.ask_service(plugin, msg["id"].clone(), &msg["params"]);
                return;
            }
            // Une requête (avec un `id`) attend une réponse ; les notifications, non.
            if let (Some(id), Some(method)) = (msg.get("id"), msg["method"].as_str()) {
                let mut reply = json!({ "jsonrpc": "2.0", "id": id });
                match super::query::answer(app, plugin, method, &msg["params"]) {
                    Ok(result) => reply["result"] = result,
                    Err(e) => reply["error"] = json!({ "code": -32601, "message": e }),
                }
                self.send(plugin, reply);
                return;
            }
            if msg["method"] == "notifications/pooka/menu" {
                let items: Vec<MenuItem> = serde_json::from_value(msg["params"]["items"].clone()).unwrap_or_default();
                self.menus.lock().unwrap().insert(plugin.to_string(), items);
                super::refresh_tray(app);
                self.send_menus();
                return;
            }
            if msg["method"] == "notifications/pooka/menu_watch" {
                let plugins: Vec<String> = msg["params"]["plugins"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                self.menu_watchers.lock().unwrap().insert(plugin.to_string(), plugins);
                self.send_menus();
                return;
            }
            if msg["method"] == "notifications/pooka/menu_choose" {
                let (target, item) = (msg["params"]["plugin"].as_str().unwrap_or_default(), msg["params"]["item"].as_str().unwrap_or_default());
                if let Err(e) = self.choose(plugin, target, item) {
                    log(plugin, &e);
                }
                return;
            }
            if msg["method"] == "notifications/pooka/hotkeys" {
                match serde_json::from_value::<Vec<Hotkey>>(msg["params"]["items"].clone()) {
                    Ok(wanted) => self.set_hotkeys(app, plugin, wanted),
                    Err(e) => log(plugin, &format!("touches illisibles : {e}")),
                }
                return;
            }
            if msg["method"] == "notifications/pooka/files" {
                match serde_json::from_value::<Vec<super::files::PluginAction>>(msg["params"]["items"].clone()) {
                    Ok(actions) => {
                        self.file_actions.lock().unwrap().insert(plugin.to_string(), actions);
                    }
                    Err(e) => log(plugin, &format!("actions de fichiers illisibles : {e}")),
                }
                return;
            }
            if msg["method"] == "notifications/pooka/run" {
                let (kind, command) = (msg["params"]["kind"].as_str().unwrap_or_default(), msg["params"]["command"].as_str().unwrap_or_default());
                if !self.delegate(kind, command) {
                    log(plugin, &format!("aucun plugin ne fournit « {kind} » : commande ignorée"));
                    if kind == "terminal" {
                        super::run_command(app, super::Command::Say { text: t!("usermenu-no-terminal"), emotion: Some("sad".into()) });
                    }
                }
                return;
            }
            if msg["method"] == "notifications/pooka/provides" {
                let mut providers = self.providers.lock().unwrap();
                for kind in msg["params"]["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    providers.insert(kind.to_string(), plugin.to_string());
                }
                return;
            }
            if msg["method"] == "notifications/pooka/uses" {
                if msg["params"]["tools"].as_array().is_some_and(|tools| tools.iter().any(|t| t == "ffmpeg")) {
                    self.ffmpeg_users.lock().unwrap().insert(plugin.to_string());
                }
                return;
            }
            if msg["method"] == "notifications/pooka/subscribe" {
                let types: Vec<String> = msg["params"]["types"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                // Abonné d'abord, état courant ensuite : un événement publié entre les deux arrive en
                // double plutôt que pas du tout (`seq` permet de le reconnaître).
                self.subscriptions.lock().unwrap().insert(plugin.to_string(), types.clone());
                for event in super::events::latest(app, plugin, |kind| types.iter().any(|t| matches(t, kind))) {
                    self.send(plugin, json!({ "jsonrpc": "2.0", "method": "notifications/pooka/event", "params": event }));
                }
                return;
            }
            if msg["method"] == "notifications/pooka/settings" {
                match serde_json::from_value::<super::settings::Schema>(msg["params"].clone()) {
                    Ok(schema) => {
                        self.settings.lock().unwrap().insert(plugin.to_string(), schema);
                        super::refresh_tray(app);
                    }
                    Err(e) => log(plugin, &format!("réglages illisibles : {e}")),
                }
                return;
            }
            let method = msg["method"].as_str().unwrap_or_default();
            if matches!(method, "notifications/pooka/config_add" | "notifications/pooka/config_remove" | "notifications/pooka/config_set") {
                match config_change(plugin, &msg) {
                    Ok(()) => self.adopt(plugin),
                    Err(e) => log(plugin, &format!("config.yaml non modifié : {e}")),
                }
                return;
            }
            handle(app, plugin, &msg);
        }
    }

    /// Réglages déclarés par les plugins, par plugin.
    pub fn settings(&self) -> Vec<(String, super::settings::Schema)> {
        self.settings.lock().unwrap().iter().map(|(p, s)| (p.clone(), s.clone())).collect()
    }
}

/// Les menus des plugins `plugins` (dans cet ordre), pour `menu_items`.
fn watched_menus(menus: &BTreeMap<String, Vec<MenuItem>>, plugins: &[String]) -> Vec<Value> {
    plugins.iter().filter_map(|p| menus.get(p).map(|items| json!({ "plugin": p, "items": items }))).collect()
}

/// Vrai si `id` est un élément (pas un sous-menu) de `items`, à n'importe quelle profondeur.
fn has_item(items: &[MenuItem], id: &str) -> bool {
    items.iter().any(|i| if i.items.is_empty() { i.id == id } else { has_item(&i.items, id) })
}

/// `config_add` : ajoute `value` (texte) à la liste `key` de l'entrée du plugin ; `config_remove` :
/// l'en retire. `config_set` : règle `key` à `value` (booléen, nombre ou texte).
fn config_change(plugin: &str, msg: &Value) -> Result<(), String> {
    use super::yamledit::{self, Block};
    let params = &msg["params"];
    let key = params["key"].as_str().filter(|k| !k.is_empty()).ok_or("clé absente")?;
    if msg["method"] == "notifications/pooka/config_add" {
        let value = params["value"].as_str().ok_or("valeur absente")?;
        return yamledit::edit(|text| yamledit::add_to_list(text, Block::Plugin(plugin), key, value));
    }
    if msg["method"] == "notifications/pooka/config_remove" {
        let value = params["value"].as_str().ok_or("valeur absente")?;
        return yamledit::edit(|text| yamledit::remove_from_list(text, Block::Plugin(plugin), key, value));
    }
    let value = match &params["value"] {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => yamledit::quote(s),
        _ => return Err("valeur ni booléen, ni nombre, ni texte".into()),
    };
    yamledit::edit(|text| yamledit::set(text, Block::Plugin(plugin), key, &value))
}

fn handle<R: Runtime>(app: &AppHandle<R>, plugin: &str, msg: &Value) {
    match msg["method"].as_str() {
        Some("notifications/pooka/card") => {
            let params = &msg["params"];
            let flag = |key: &str| params[key].as_bool().unwrap_or(false);
            super::cards::remember(app, plugin, &params["card"]);
            let quiet = super::dnd::quiet_card(app, plugin, params);
            let _ = app.emit("plugin_card", json!({ "plugin": plugin, "card": params["card"], "event": flag("event") && !quiet, "open": flag("open"), "quiet": quiet }));
        }
        Some("notifications/pooka/input") => match InputCard::read(&msg["params"]) {
            Ok(mut card) => {
                // Personne pour répondre (« Ne pas déranger », avatar caché) : comme une carte
                // fermée, tout de suite.
                if super::dnd::quiet_input(app, plugin, &card.title, &card.body, msg["params"]["urgent"] == true) {
                    app.state::<Arc<Host>>().call(plugin, "pooka_input", json!({ "id": card.id, "value": null }));
                    return;
                }
                card.field = card.field.map(super::Field::masked);
                let _ = app.emit("plugin_input", json!({ "plugin": plugin, "card": card }));
            }
            Err(e) => log(plugin, &format!("carte de saisie illisible : {e}")),
        },
        Some("notifications/pooka/event") => {
            let params = &msg["params"];
            if let Some(kind) = params["type"].as_str().filter(|k| !k.is_empty()) {
                super::events::publish(app, plugin, kind, params["data"].clone());
                super::dnd::context(app, plugin, kind);
            }
        }
        Some("notifications/pooka/terminal") => super::terminal::notified(app, &msg["params"]),
        Some("notifications/pooka/chat_connector") => super::chat::connector(app, plugin, &msg["params"]),
        Some("notifications/pooka/chat") => super::chat::notified(app, plugin, &msg["params"]),
        Some("notifications/pooka/command") => match serde_json::from_value::<super::Command>(msg["params"].clone()) {
            Ok(mut cmd) => {
                if let super::Command::Mood { from, .. } = &mut cmd {
                    *from = Some(plugin.to_string());
                }
                let host = app.state::<Arc<Host>>();
                let source = super::settings::plugin_label(plugin, &host.settings());
                let urgent = msg["params"]["urgent"] == true || host.recent(plugin);
                super::dnd::receive(app, cmd, &super::dnd::Origin { source, urgent, agent: false });
            }
            Err(e) => log(plugin, &format!("commande illisible : {e}")),
        },
        // Réponses à nos requêtes et autres notifications : rien à faire.
        _ => {}
    }
}

/// Vrai si l'abonnement `pattern` retient le type d'événement `kind` : `*` (tous), `x.*` (ceux
/// qui commencent par `x.`) ou le type exact.
fn matches(pattern: &str, kind: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => (prefix.is_empty() || prefix.ends_with('.')) && kind.starts_with(prefix),
        None => pattern == kind,
    }
}

/// Programme et arguments du plugin : `command` de la config, sinon l'exécutable `<name>` (ou
/// `<plugin>`) à côté
/// de pooka-app (copie installée seulement : l'empaquetage en laisse aussi des copies à côté du
/// build de développement, qui vieilliraient), sinon, dans un dossier `plugins/<name>/` cherché
/// depuis l'exécutable (le dépôt) : `plugin.py` (lancé par Python), ou un exécutable `<name>` (à
/// la racine du dossier, ou compilé dans `target/release/`).
fn command_of(entry: &Entry) -> Result<(String, Vec<String>), String> {
    if let Some(command) = &entry.command {
        return Ok((command.clone(), entry.args.clone()));
    }
    let name = entry.plugin.as_ref().unwrap_or(&entry.name);
    let exe_name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(beside) = exe.parent().map(|d| d.join(&exe_name)).filter(|p| super::setup::installed() && p.exists()) {
        return Ok((beside.to_string_lossy().into_owned(), entry.args.clone()));
    }
    for dir in exe.ancestors().map(|d| d.join("plugins").join(name)).filter(|d| d.is_dir()) {
        let script = dir.join("plugin.py");
        if script.exists() {
            let python = if cfg!(windows) { "python" } else { "python3" };
            let args = [script.to_string_lossy().into_owned()].into_iter().chain(entry.args.iter().cloned()).collect();
            return Ok((python.into(), args));
        }
        // À côté du dossier, puis compilé par le workspace des plugins (plugins/target), puis
        // compilé seul dans son dossier.
        let workspace = dir.parent().map(|p| p.join("target").join("release").join(&exe_name));
        for program in [Some(dir.join(&exe_name)), workspace, Some(dir.join("target").join("release").join(&exe_name))].into_iter().flatten() {
            if program.exists() {
                return Ok((program.to_string_lossy().into_owned(), entry.args.clone()));
            }
        }
    }
    Err(format!("introuvable : ajoute `command` dans config.yaml, ou un dossier plugins/{name}/ (plugin.py ou {exe_name})"))
}

/// Plugins livrés avec Pooka : les exécutables `pooka-plugin-*` à côté de l'avatar (copie
/// installée), sinon les dossiers `plugins/pooka-plugin-*` du dépôt (build de développement).
pub fn available() -> Vec<String> {
    let Ok(exe) = std::env::current_exe() else { return Vec::new() };
    let names = |dir: Option<PathBuf>, folders: bool| -> Vec<String> {
        let entries = dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
        entries
            .filter(|e| e.path().is_dir() == folders)
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let name = if folders { Some(name) } else { name.strip_suffix(std::env::consts::EXE_SUFFIX).map(String::from) }?;
                // Pas les `.old` qu'une mise à jour laisse derrière elle.
                (name.starts_with("pooka-plugin-") && !name.contains('.')).then_some(name)
            })
            .collect()
    };
    let mut found = if super::setup::installed() {
        names(exe.parent().map(PathBuf::from), false)
    } else {
        names(exe.ancestors().map(|d| d.join("plugins")).find(|d| d.is_dir()), true)
    };
    found.sort();
    found
}

fn log_dir() -> PathBuf {
    super::config_path().with_file_name("logs")
}

/// Dossier de données du plugin (`POOKA_PLUGIN_DATA`).
fn data_dir(plugin: &str) -> PathBuf {
    super::config_path().with_file_name("data").join(plugin)
}

/// Journal du plugin, recréé à chaque lancement : il reçoit sa sortie d'erreur.
fn log_file(plugin: &str) -> std::io::Result<std::fs::File> {
    std::fs::create_dir_all(log_dir())?;
    std::fs::File::create(log_dir().join(format!("{plugin}.log")))
}

/// Message de l'hôte au sujet d'un plugin, ajouté à son journal.
fn log(plugin: &str, message: &str) {
    let path = log_dir().join(format!("{plugin}.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[pooka] {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::{has_item, matches, watched_menus, Gesture, InputCard, MenuItem};

    /// Menu relayé : seulement les plugins suivis, et seulement des éléments (pas un sous-menu).
    #[test]
    fn menu_relaye() {
        let items: Vec<MenuItem> = serde_json::from_value(serde_json::json!([
            { "label": "PC", "items": [{ "id": "pc/screen_off", "label": "Éteindre l'écran" }] },
            { "id": "light.bureau", "label": "Bureau", "checked": true },
        ]))
        .unwrap();
        assert!(has_item(&items, "pc/screen_off"));
        assert!(has_item(&items, "light.bureau"));
        assert!(!has_item(&items, ""), "l'id ignoré d'un sous-menu");
        assert!(!has_item(&items, "quit"));
        let menus = [("pooka-plugin-ha".to_string(), items), ("pooka-plugin-web".to_string(), Vec::new())].into_iter().collect();
        let sent = watched_menus(&menus, &["pooka-plugin-ha".into(), "absent".into()]);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["plugin"], "pooka-plugin-ha");
        assert_eq!(sent[0]["items"][1]["checked"], true);
    }

    #[test]
    fn reponse_d_un_service() {
        let read = |v| super::service_result(&v);
        assert_eq!(read(serde_json::json!({ "id": 1, "result": { "content": [], "structuredContent": { "state": "on" } } })), serde_json::json!({ "provided": true, "result": { "state": "on" } }));
        assert_eq!(read(serde_json::json!({ "id": 1, "result": { "content": [{ "text": "raté" }], "isError": true } }))["error"], "raté");
        assert_eq!(read(serde_json::json!({ "id": 1, "error": { "message": "inconnu" } }))["error"], "inconnu");
    }

    #[test]
    fn gestes_sur_l_avatar() {
        let g = |keys: &str| Gesture::parse(keys).map(|r| r.unwrap());
        assert_eq!(g("Super+DoubleClick"), Some(Gesture { meta: true, ..Default::default() }));
        assert_eq!(g("win + doubleclick"), Some(Gesture { meta: true, ..Default::default() }));
        assert_eq!(g("Ctrl+Alt+DoubleClick"), Some(Gesture { ctrl: true, alt: true, ..Default::default() }));
        assert_eq!(g("DoubleClick"), Some(Gesture::default()));
        assert_eq!(g("Ctrl+Shift+S"), None, "une touche globale, pas un geste");
        assert_eq!(g("PrintScreen"), None);
        assert!(Gesture::parse("Hyper+DoubleClick").unwrap().is_err());
    }

    #[test]
    fn carte_de_saisie_d_un_plugin() {
        let params = serde_json::json!({ "id": "token", "title": "Jeton", "field": { "type": "secret", "value": "abc123" }, "focus": true });
        let mut card: InputCard = serde_json::from_value(params).unwrap();
        card.field = card.field.map(crate::Field::masked);
        let sent = serde_json::to_string(&card).unwrap();
        assert!(!sent.contains("abc123") && sent.contains(r#""set":true"#));
        assert!(card.focus && card.seconds == 0.0);
        // Ni champ ni boutons : refusée.
        assert!(InputCard::read(&serde_json::json!({ "id": "x" })).is_err());
        assert!(InputCard::read(&serde_json::json!({ "id": "x", "choices": ["Oui"] })).is_ok());
    }

    #[test]
    fn abonnements() {
        assert!(matches("*", "activity.away"));
        assert!(matches("activity.*", "activity.away"));
        assert!(!matches("activity.*", "activityx.away"));
        assert!(!matches("activity.*", "window.focus"));
        assert!(matches("window.focus", "window.focus"));
        assert!(!matches("window.focus", "window.focus2"));
        assert!(!matches("act*", "activity.away"));
    }
}

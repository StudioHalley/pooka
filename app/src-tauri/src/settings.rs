//! Menu « Réglages » : régler Pooka et ses plugins depuis l'avatar plutôt qu'en éditant
//! config.yaml à la main ; et relecture à chaud de config.yaml.
//!
//! - Chaque plugin déclare ses réglages (`notifications/pooka/settings`, voir `plugins`) ; le cœur
//!   ajoute les siens (`core`). Le menu montre la valeur de config.yaml : une case pour un `bool`,
//!   un sous-menu pour un `choice` et pour une `list` (retirer un élément, en ajouter un), une
//!   carte de saisie pour `text`, `number` et `secret`. Une `list` qui a des `options` les propose
//!   dans une fenêtre de sélection (cases à cocher, filtres : picker.html) plutôt qu'à la saisie.
//!   Une `table` (une liste de lignes, chacune avec les `columns` du réglage : des applis web, des
//!   raccourcis…) s'édite dans une fenêtre en grille (table.html) : ajouter, modifier, retirer,
//!   réordonner ; Enregistrer la récrit d'un coup dans config.yaml.
//! - Un secret n'est jamais montré : le menu dit seulement s'il est réglé, la carte le reçoit
//!   masqué (voir `Field::masked`), et ce qu'on tape va droit dans config.yaml.
//! - Une valeur vidée retire la clé de config.yaml : le réglage reprend sa valeur par défaut.
//! - config.yaml est surveillé, modifié à la main ou par ce menu (`watch`) : les plugins dont
//!   l'entrée a changé sont relancés, seuls ; le raccourci, le menu et le personnage suivent.
//!
//! Ids du menu : `set:<plugin>:<clé>:<op>` (`<plugin>` vaut `pooka` pour le cœur), `op` parmi
//! `toggle`, `edit`, `add`, `select` (fenêtre de sélection), `table` (fenêtre en grille),
//! `pick:<n>` (n-ième option) et `remove:<n>` (n-ième élément). La carte de saisie répond par
//! `plugin_input` au plugin `pooka`, id `<plugin>:<clé>:<op>` ; la fenêtre de sélection, par
//! `picker_answer` ; la grille, par `table_answer`.

use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::yamledit::{self, Block};
use super::{plugins, Command, Config, Field, MenuEntry, Profile};

/// Le cœur, à la place d'un nom de plugin (comme source d'événements).
pub const CORE: &str = "pooka";
/// Longueur d'une valeur montrée dans le menu.
const SHOWN: usize = 40;
/// config.yaml relu au plus tard après ce délai s'il a changé.
const WATCH: Duration = Duration::from_secs(1);
/// Un fichier qui change encore après ce délai est en cours d'écriture : on attend la suite.
const SETTLE: Duration = Duration::from_millis(300);
/// Fenêtre de sélection d'une `list` (picker.html).
const PICKER: &str = "picker";
/// Fenêtre en grille d'une `table` (table.html).
const TABLE: &str = "table";

/// Réglages d'un plugin (`notifications/pooka/settings`).
#[derive(Deserialize, Clone, Default)]
pub struct Schema {
    /// Nom du plugin dans le menu ; son nom de config.yaml s'il est vide.
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub items: Vec<Setting>,
}

/// Un réglage : la clé `key` de l'entrée du plugin.
#[derive(Deserialize, Clone, Default)]
pub struct Setting {
    pub key: String,
    pub label: String,
    /// `bool`, `choice`, `list`, `table`, `text`, `number` ou `secret`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Explication, sur la carte de saisie.
    #[serde(default)]
    pub help: String,
    /// Valeur quand la clé est absente, montrée au menu.
    #[serde(default)]
    pub default: Option<Value>,
    /// `choice` : textes, ou `{ value, label }`. `list` : les valeurs qu'on peut cocher dans la
    /// fenêtre de sélection, `{ value, label, group? }` (`group` : un filtre de la fenêtre).
    #[serde(default)]
    pub options: Vec<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub placeholder: Option<String>,
    /// `table` : les colonnes de chaque ligne.
    #[serde(default)]
    pub columns: Vec<Column>,
}

/// Colonne d'une `table` : la clé `key` de chaque ligne.
#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Column {
    pub key: String,
    pub label: String,
    /// `text` (par défaut), `number`, `bool` ou `choice`.
    #[serde(rename = "type", default)]
    pub kind: String,
    /// `choice` : textes, ou `{ value, label }`.
    #[serde(default)]
    pub options: Vec<Value>,
    /// Une ligne sans cette colonne n'est pas enregistrée.
    #[serde(default)]
    pub required: bool,
    /// Valeur d'une nouvelle ligne.
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub placeholder: Option<String>,
    /// Part de la largeur d'une colonne de texte dans la grille (1 par défaut).
    #[serde(default)]
    pub grow: Option<f64>,
}

/// Réglages du cœur, en haut du fichier.
fn core() -> Schema {
    let option = |value: &str, label: String| json!({ "value": value, "label": label });
    // Chaque langue sous son propre nom ; « auto » suit celle du système.
    let names = pooka_i18n::names(super::LOCALES);
    let system = pooka_i18n::resolve(super::LOCALES, None);
    let name_of = |code: &str| names.iter().find(|(c, _)| *c == code).map(|(_, n)| n.clone()).unwrap_or_else(|| code.into());
    let mut languages = vec![option("auto", t!("language-auto", name = name_of(&system)))];
    languages.extend(names.iter().map(|(code, name)| option(code, name.clone())));
    Schema {
        label: CORE.into(),
        items: vec![
            Setting {
                key: "language".into(),
                label: t!("setting-language"),
                kind: "choice".into(),
                default: Some("auto".into()),
                options: languages,
                ..Default::default()
            },
            Setting {
                key: "hotkey".into(),
                label: t!("setting-hotkey"),
                kind: "text".into(),
                help: t!("setting-hotkey-help"),
                default: Some(super::DEFAULT_HOTKEY.into()),
                ..Default::default()
            },
            Setting {
                key: "updates".into(),
                label: t!("setting-updates"),
                kind: "choice".into(),
                default: Some("stable".into()),
                options: vec![option("stable", t!("updates-stable")), option("beta", t!("updates-beta")), option("off", t!("updates-off"))],
                ..Default::default()
            },
            Setting {
                key: "animations".into(),
                label: t!("setting-animations"),
                kind: "bool".into(),
                default: Some(true.into()),
                ..Default::default()
            },
            Setting {
                key: "ffmpeg".into(),
                label: t!("setting-ffmpeg"),
                kind: "text".into(),
                help: t!("setting-ffmpeg-help"),
                default: Some(super::ffmpeg::in_path().map_or_else(|| t!("ffmpeg-missing"), |p| p.display().to_string()).into()),
                ..Default::default()
            },
            Setting { key: "dnd_meetings".into(), label: t!("setting-dnd-meetings"), kind: "bool".into(), default: Some(false.into()), ..Default::default() },
            Setting { key: "agent_urgent".into(), label: t!("setting-agent-urgent"), kind: "bool".into(), default: Some(true.into()), ..Default::default() },
            Setting { key: "gravity".into(), label: t!("setting-gravity"), kind: "bool".into(), default: Some(false.into()), ..Default::default() },
        ]
        .into_iter()
        // La marche et la téléportation n'ont de sens qu'en mode gravité : proposées seulement
        // quand il est actif.
        .chain(super::gravity_on().then(|| Setting { key: "walk".into(), label: t!("setting-walk"), kind: "bool".into(), default: Some(false.into()), ..Default::default() }))
        .chain(super::gravity_on().then(|| Setting { key: "teleport".into(), label: t!("setting-teleport"), kind: "bool".into(), default: Some(false.into()), ..Default::default() }))
        .collect(),
    }
}

/// Valeurs de config.yaml des réglages de `owner` (le cœur ou un plugin).
fn values(config: Option<&Config>, owner: &str) -> Map<String, Value> {
    let Some(config) = config else { return Map::new() };
    if owner == CORE {
        let mut values = Map::new();
        for (key, value) in [("language", &config.language), ("hotkey", &config.hotkey), ("updates", &config.updates), ("ffmpeg", &config.ffmpeg)] {
            if let Some(value) = value {
                values.insert(key.into(), value.clone().into());
            }
        }
        for (key, value) in [("animations", config.animations), ("gravity", config.gravity), ("walk", config.walk), ("teleport", config.teleport), ("dnd_meetings", config.dnd_meetings), ("agent_urgent", config.agent_urgent)] {
            if let Some(on) = value {
                values.insert(key.into(), on.into());
            }
        }
        return values;
    }
    let entry = config.plugins.iter().flatten().find(|e| e.name == owner);
    entry.map(|e| e.settings.clone().into_iter().collect()).unwrap_or_default()
}

/// Une valeur en texte, sans guillemets.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn short(value: &str) -> String {
    if value.chars().count() <= SHOWN {
        return value.to_string();
    }
    format!("{}…", value.chars().take(SHOWN - 1).collect::<String>())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(s.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1"),
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        _ => false,
    }
}

/// Valeur et libellé d'une option de `choice`.
fn option(o: &Value) -> (String, String) {
    match o {
        Value::Object(o) => {
            let value = o.get("value").map(text).unwrap_or_default();
            (value.clone(), o.get("label").map(text).unwrap_or(value))
        }
        other => (text(other), text(other)),
    }
}

/// Valeur réglée (pas celle par défaut) : absente, nulle ou vide ne compte pas.
fn set_value<'a>(values: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    values.get(key).filter(|v| !v.is_null() && *v != "")
}

/// Éléments d'une `list` de config.yaml (une valeur seule compte pour un élément).
fn list(values: &Map<String, Value>, key: &str) -> Vec<String> {
    match set_value(values, key) {
        Some(Value::Array(items)) => items.iter().map(text).collect(),
        Some(one) => vec![text(one)],
        None => Vec::new(),
    }
}

/// Lignes d'une `table` de config.yaml (ce qui n'est pas une ligne `{ colonne: valeur }` ne compte
/// pas).
fn rows(values: &Map<String, Value>, key: &str) -> Vec<Map<String, Value>> {
    match set_value(values, key) {
        Some(Value::Array(items)) => items.iter().filter_map(|i| i.as_object().cloned()).collect(),
        _ => Vec::new(),
    }
}

/// Le sous-menu « Réglages » : ceux du cœur, puis `switches` (cases du cœur qui ne sont pas dans
/// config.yaml : suivre la souris, lancement à l'ouverture de session), puis un sous-menu par plugin.
pub fn menu<R: Runtime>(app: &AppHandle<R>, switches: Vec<MenuEntry>) -> MenuEntry {
    let config = super::load_config().ok();
    let mut items = entries(CORE, &core(), &values(config.as_ref(), CORE));
    let mut schemas = app.state::<Arc<plugins::Host>>().settings();
    items.push(plugins_menu(config.as_ref(), &schemas));
    items.extend(switches);
    for (plugin, schema) in schemas.iter_mut() {
        if schema.label.is_empty() {
            schema.label = plugin.clone();
        }
    }
    schemas.sort_by(|a, b| a.1.label.to_lowercase().cmp(&b.1.label.to_lowercase()));
    for (plugin, schema) in schemas.iter().filter(|(_, s)| !s.items.is_empty()) {
        items.push(MenuEntry::submenu(schema.label.clone(), entries(plugin, schema, &values(config.as_ref(), plugin))));
    }
    MenuEntry::submenu(t!("settings"), items)
}

fn entries(owner: &str, schema: &Schema, values: &Map<String, Value>) -> Vec<MenuEntry> {
    schema
        .items
        .iter()
        .map(|s| {
            let id = |op: &str| format!("set:{owner}:{}:{op}", s.key);
            let value = set_value(values, &s.key).or(s.default.as_ref());
            match s.kind.as_str() {
                "bool" => MenuEntry::check(id("toggle"), s.label.clone(), value.is_some_and(truthy)),
                "choice" => {
                    let current = value.map(text);
                    let options: Vec<(String, String)> = s.options.iter().map(option).collect();
                    let shown = options.iter().find(|(v, _)| Some(v) == current.as_ref()).map(|(_, l)| l.clone()).or(current.clone()).unwrap_or_else(|| "—".into());
                    let children = options.iter().enumerate().map(|(i, (v, l))| MenuEntry::check(id(&format!("pick:{i}")), l.clone(), Some(v) == current.as_ref()));
                    MenuEntry::submenu(t!("setting-value", label = s.label.as_str(), value = shown), children.collect())
                }
                "list" => {
                    let list = list(values, &s.key);
                    let mut children: Vec<MenuEntry> =
                        list.iter().enumerate().map(|(i, v)| MenuEntry::submenu(short(v), vec![MenuEntry::action(id(&format!("remove:{i}")), t!("setting-remove"))])).collect();
                    // Des options connues : on les coche dans une fenêtre ; sinon, on tape la valeur.
                    children.push(if s.options.is_empty() {
                        MenuEntry::action(id("add"), t!("setting-add"))
                    } else {
                        MenuEntry::action(id("select"), t!("setting-select"))
                    });
                    MenuEntry::submenu(format!("{} ({})", s.label, list.len()), children)
                }
                // « … » : une fenêtre s'ouvre.
                "table" => MenuEntry::action(id("table"), format!("{} ({})…", s.label, rows(values, &s.key).len())),
                // « … » : une carte de saisie s'ouvre.
                "secret" => {
                    let state = if set_value(values, &s.key).is_some() { t!("setting-secret-set") } else { t!("setting-secret-unset") };
                    MenuEntry::action(id("edit"), format!("{}…", t!("setting-value", label = s.label.as_str(), value = state)))
                }
                _ => {
                    let shown = value.map_or_else(|| "—".into(), |v| short(&text(v)));
                    MenuEntry::action(id("edit"), format!("{}…", t!("setting-value", label = s.label.as_str(), value = shown)))
                }
            }
        })
        .collect()
}

/// « Plugins » : une case par plugin livré et par plugin de config.yaml, cochée s'il tourne
/// (présent dans `plugins:`, sans `enabled: false`).
fn plugins_menu(config: Option<&Config>, schemas: &[(String, Schema)]) -> MenuEntry {
    let entries = config.and_then(|c| c.plugins.as_ref());
    let mut names = plugins::available();
    names.extend(entries.into_iter().flatten().map(|e| e.name.clone()).filter(|n| n != CORE));
    names.sort();
    names.dedup();
    let mut items: Vec<(String, MenuEntry)> = names
        .into_iter()
        .map(|name| {
            let on = entries.into_iter().flatten().any(|e| e.name == name && e.enabled != Some(false));
            let label = plugin_label(&name, schemas);
            (super::sort_key(&label), MenuEntry::check(format!("plugins:{name}"), label, on))
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    MenuEntry::submenu(t!("settings-plugins"), items.into_iter().map(|(_, item)| item).collect())
}

/// Nom d'un plugin à l'écran : `plugin-label-<nom>` pour ceux du dépôt de Pooka, sinon le `label`
/// qu'il a déclaré avec ses réglages (un plugin d'un autre dépôt, s'il a tourné depuis le
/// lancement), sinon son nom.
pub fn plugin_label(name: &str, schemas: &[(String, Schema)]) -> String {
    let key = format!("plugin-label-{name}");
    let label = t!(&key);
    if label != key {
        return label;
    }
    let declared = schemas.iter().find(|(p, s)| p == name && !s.label.is_empty());
    declared.map_or_else(|| name.to_string(), |(_, s)| s.label.clone())
}

/// Case de « Plugins » : coupe le plugin (`enabled: false` : son entrée et ses réglages restent),
/// le remet en marche, ou l'ajoute à `plugins:` ; config.yaml est relu tout de suite.
pub fn toggle_plugin<R: Runtime>(app: &AppHandle<R>, name: &str) {
    let result = super::load_config().and_then(|config| {
        let entry = config.plugins.iter().flatten().find(|e| e.name == name);
        match entry.map(|e| e.enabled != Some(false)) {
            Some(true) => yamledit::edit(|t| yamledit::set(t, Block::Plugin(name), "enabled", "false")),
            Some(false) => yamledit::edit(|t| yamledit::remove(t, Block::Plugin(name), "enabled")),
            None => yamledit::edit(|t| yamledit::add_plugin(t, name)),
        }
    });
    match result {
        Ok(()) => {
            if let Some(poke) = POKE.get() {
                let _ = poke.send(());
            }
        }
        Err(e) => super::run_command(app, Command::Say { text: t!("plugin-toggle-failed", plugin = plugin_label(name, &app.state::<Arc<plugins::Host>>().settings()), error = e), emotion: Some("sad".into()) }),
    }
}

/// Le réglage `key` de `owner`, tel que déclaré.
fn find<R: Runtime>(app: &AppHandle<R>, owner: &str, key: &str) -> Option<Setting> {
    let schema = if owner == CORE { Some(core()) } else { app.state::<Arc<plugins::Host>>().settings().into_iter().find(|(p, _)| p == owner).map(|(_, s)| s) };
    schema?.items.into_iter().find(|s| s.key == key)
}

/// `<owner>:<clé>:<op>`.
fn parse(id: &str) -> Option<(&str, &str, &str)> {
    let mut parts = id.splitn(3, ':');
    Some((parts.next()?, parts.next()?, parts.next()?))
}

fn block(owner: &str) -> Block<'_> {
    if owner == CORE { Block::Top } else { Block::Plugin(owner) }
}

/// Choix d'un élément du menu « Réglages » (`<owner>:<clé>:<op>`, sans `set:`).
pub fn choose<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let Some((owner, key, op)) = parse(id) else { return };
    let Some(s) = find(app, owner, key) else { return };
    let config = super::load_config().ok();
    let values = values(config.as_ref(), owner);
    let current = set_value(&values, key).cloned();
    let result = match op {
        "toggle" => write(owner, &s, Some(&Value::Bool(!current.as_ref().or(s.default.as_ref()).is_some_and(truthy)))),
        "edit" | "add" => return input(app, owner, &s, op, current),
        "select" => return select(app, owner, &s),
        "table" => return table(app, owner, &s),
        op => {
            if let Some(i) = op.strip_prefix("pick:").and_then(|i| i.parse::<usize>().ok()) {
                let Some((value, _)) = s.options.get(i).map(option) else { return };
                write(owner, &s, Some(&Value::String(value)))
            } else if let Some(i) = op.strip_prefix("remove:").and_then(|i| i.parse::<usize>().ok()) {
                let item = match &current {
                    Some(Value::Array(items)) => items.get(i).map(text),
                    Some(one) if i == 0 => Some(text(one)),
                    _ => None,
                };
                let Some(item) = item else { return };
                yamledit::edit(|t| yamledit::remove_from_list(t, block(owner), key, &item))
            } else {
                return;
            }
        }
    };
    done(app, &s, result, false);
}

/// Carte de saisie d'un réglage (`edit`), ou d'un élément à ajouter à une liste (`add`).
fn input<R: Runtime>(app: &AppHandle<R>, owner: &str, s: &Setting, op: &str, current: Option<Value>) {
    let adding = op == "add";
    let by_default = s.default.as_ref().map(|d| t!("setting-default", value = text(d)));
    let field = Field {
        kind: if adding { "text".into() } else { s.kind.clone() },
        value: if adding { None } else { current },
        min: s.min,
        max: s.max,
        step: s.step,
        placeholder: if adding { s.placeholder.clone() } else { s.placeholder.clone().or(by_default) },
        optional: true,
        ..Default::default()
    };
    let card = json!({
        "id": format!("{owner}:{}:{op}", s.key),
        "title": if adding { t!("setting-add-title", label = s.label.as_str()) } else { s.label.clone() },
        "body": s.help,
        "field": field.masked(),
        "submit": if adding { t!("button-add") } else { t!("button-save") },
        "focus": true,
        "seconds": 0,
    });
    let _ = app.emit("plugin_input", json!({ "plugin": CORE, "card": card }));
}

/// `list` en cours de sélection dans la fenêtre `PICKER` : (owner, clé).
static PICKING: Mutex<Option<(String, String)>> = Mutex::new(None);

/// « Sélectionner… » d'une `list` qui a des `options` : la fenêtre de sélection s'ouvre, ou se
/// recharge si elle l'était déjà (`picker_reload`).
fn select<R: Runtime>(app: &AppHandle<R>, owner: &str, s: &Setting) {
    *PICKING.lock().unwrap() = Some((owner.to_string(), s.key.clone()));
    let title = picker_title(app, owner, s);
    super::panel::show_with(app, PICKER, "picker.html", &title.clone(), (560.0, 660.0), true, move |w, created| {
        let _ = w.set_title(&title);
        if !created {
            let _ = w.emit_to(PICKER, "picker_reload", ());
        }
    });
}

/// Titre de la fenêtre de sélection : « Home Assistant › Entités au menu ».
fn picker_title<R: Runtime>(app: &AppHandle<R>, owner: &str, s: &Setting) -> String {
    let schemas = app.state::<Arc<plugins::Host>>().settings();
    let label = schemas.iter().find(|(p, _)| p == owner).map(|(_, s)| s.label.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| plugin_label(owner, &schemas));
    t!("picker-title", owner = label, label = s.label.as_str())
}

/// Ce que montre la fenêtre de sélection : les options du réglage, et les valeurs cochées (celles
/// de config.yaml, même absentes des options : on peut toujours les décocher).
#[tauri::command]
pub fn picker_data<R: Runtime>(app: AppHandle<R>) -> Value {
    let Some((owner, key)) = PICKING.lock().unwrap().clone() else { return Value::Null };
    let Some(s) = find(&app, &owner, &key) else { return Value::Null };
    let options: Vec<Value> = s
        .options
        .iter()
        .map(|o| {
            let (value, label) = option(o);
            json!({ "value": value, "label": label, "group": o.get("group").map(text).unwrap_or_default() })
        })
        .collect();
    let config = super::load_config().ok();
    json!({ "title": picker_title(&app, &owner, &s), "options": options, "selected": list(&values(config.as_ref(), &owner), &key) })
}

/// Réponse de la fenêtre de sélection : les valeurs cochées (`None` : annulée). La liste de
/// config.yaml devient celle-là d'un coup : ce qui manque est ajouté au bout, ce qui est décoché
/// retiré, le reste ne bouge pas (ni ordre, ni commentaires). La fenêtre se cache.
#[tauri::command]
pub fn picker_answer<R: Runtime>(app: AppHandle<R>, chosen: Option<Vec<String>>) {
    if let Some(w) = app.get_webview_window(PICKER) {
        let _ = w.hide();
        super::panel::dock_icon(&app);
    }
    let picking = PICKING.lock().unwrap().take();
    let (Some(chosen), Some((owner, key))) = (chosen, picking) else { return };
    let Some(s) = find(&app, &owner, &key) else { return };
    let config = super::load_config().ok();
    let current = list(&values(config.as_ref(), &owner), &key);
    let added: Vec<&String> = chosen.iter().filter(|v| !current.contains(v)).collect();
    let removed: Vec<&String> = current.iter().filter(|v| !chosen.contains(v)).collect();
    if added.is_empty() && removed.is_empty() {
        return;
    }
    let result = yamledit::edit(|text| {
        let mut text = text.to_string();
        for item in added {
            text = yamledit::add_to_list(&text, block(&owner), &key, item)?;
        }
        for item in removed {
            text = yamledit::remove_from_list(&text, block(&owner), &key, item)?;
        }
        Ok(text)
    });
    done(&app, &s, result, true);
}

/// `table` en cours d'édition dans la fenêtre `TABLE` : (owner, clé).
static EDITING: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Une `table` : la fenêtre en grille s'ouvre, ou se recharge si elle l'était déjà
/// (`table_reload`).
fn table<R: Runtime>(app: &AppHandle<R>, owner: &str, s: &Setting) {
    *EDITING.lock().unwrap() = Some((owner.to_string(), s.key.clone()));
    let title = picker_title(app, owner, s);
    super::panel::show_with(app, TABLE, "table.html", &title.clone(), (780.0, 420.0), true, move |w, created| {
        let _ = w.set_title(&title);
        if !created {
            let _ = w.emit_to(TABLE, "table_reload", ());
        }
    });
}

/// Ce que montre la fenêtre en grille : les colonnes du réglage (options d'un `choice` en
/// `{ value, label }`), son aide, et les lignes de config.yaml.
#[tauri::command]
pub fn table_data<R: Runtime>(app: AppHandle<R>) -> Value {
    let Some((owner, key)) = EDITING.lock().unwrap().clone() else { return Value::Null };
    let Some(s) = find(&app, &owner, &key) else { return Value::Null };
    let columns: Vec<Value> = s
        .columns
        .iter()
        .map(|c| {
            let options: Vec<Value> = c.options.iter().map(option).map(|(value, label)| json!({ "value": value, "label": label })).collect();
            let mut column = serde_json::to_value(c).unwrap_or_default();
            column["options"] = options.into();
            column
        })
        .collect();
    let config = super::load_config().ok();
    json!({ "title": picker_title(&app, &owner, &s), "help": s.help, "columns": columns, "rows": rows(&values(config.as_ref(), &owner), &key) })
}

/// Cellule d'une ligne en YAML ; `None` : vide, la colonne est omise. Une valeur qui ne va pas à
/// sa colonne (hors bornes, choix inconnu, colonne exigée vide) refuse l'enregistrement entier.
fn cell(column: &Column, value: Option<&Value>) -> Result<Option<String>, String> {
    let wrong = || t!("table-bad-cell", column = column.label.as_str());
    let yaml = match (column.kind.as_str(), value) {
        (_, None | Some(Value::Null)) => None,
        ("bool", Some(v)) => Some(truthy(v).to_string()),
        ("number", Some(Value::String(t))) if t.trim().is_empty() => None,
        ("number", Some(v)) => {
            let n = match v {
                Value::Number(n) => n.as_f64(),
                Value::String(t) => t.trim().parse().ok(),
                _ => None,
            };
            let n = n.filter(|n| n.is_finite() && column.min.is_none_or(|min| *n >= min) && column.max.is_none_or(|max| *n <= max)).ok_or_else(wrong)?;
            Some(if n.fract() == 0.0 { format!("{}", n as i64) } else { n.to_string() })
        }
        ("choice", Some(v)) => {
            let chosen = text(v);
            if chosen.is_empty() {
                None
            } else if column.options.iter().any(|o| option(o).0 == chosen) {
                Some(yamledit::scalar(&chosen))
            } else {
                return Err(wrong());
            }
        }
        (_, Some(v)) => Some(text(v).trim().to_string()).filter(|t| !t.is_empty()).map(|t| yamledit::scalar(&t)),
    };
    if yaml.is_none() && column.required { Err(wrong()) } else { Ok(yaml) }
}

/// Les lignes de la grille en YAML, colonne par colonne ; une ligne toute vide est laissée (une
/// case, cochée ou non, ne la remplit pas).
fn table_rows(columns: &[Column], rows: &[Map<String, Value>]) -> Result<Vec<Vec<(String, String)>>, String> {
    let mut out = Vec::new();
    for row in rows {
        let filled = |c: &Column| c.kind != "bool" && row.get(&c.key).is_some_and(|v| !v.is_null() && *v != "");
        if !columns.iter().any(filled) {
            continue;
        }
        let mut cells = Vec::new();
        for column in columns {
            if let Some(yaml) = cell(column, row.get(&column.key))? {
                cells.push((column.key.clone(), yaml));
            }
        }
        out.push(cells);
    }
    Ok(out)
}

/// Réponse de la fenêtre en grille : ses lignes (`None` : annulée), qui remplacent la table de
/// config.yaml d'un coup. La fenêtre se cache.
#[tauri::command]
pub fn table_answer<R: Runtime>(app: AppHandle<R>, rows: Option<Vec<Map<String, Value>>>) {
    if let Some(w) = app.get_webview_window(TABLE) {
        let _ = w.hide();
        super::panel::dock_icon(&app);
    }
    let editing = EDITING.lock().unwrap().take();
    let (Some(rows), Some((owner, key))) = (rows, editing) else { return };
    let Some(s) = find(&app, &owner, &key) else { return };
    let result = table_rows(&s.columns, &rows).and_then(|rows| yamledit::edit(|text| yamledit::set_table(text, block(&owner), &key, &rows)));
    done(&app, &s, result, true);
}

/// Réponse à une carte de saisie d'un réglage (`null` : fermée, ou secret laissé vide).
pub fn answer<R: Runtime>(app: &AppHandle<R>, id: &str, value: Value) {
    let Some((owner, key, op)) = parse(id) else { return };
    let Some(s) = find(app, owner, key) else { return };
    let result = match (&value, s.kind.as_str()) {
        (Value::Null, _) => return,
        (Value::String(t), _) if op == "add" => {
            let item = t.trim();
            if item.is_empty() {
                return;
            }
            yamledit::edit(|text| yamledit::add_to_list(text, block(owner), key, item))
        }
        // Vidé : la valeur par défaut.
        (Value::String(t), _) if t.trim().is_empty() => write(owner, &s, None),
        (Value::Number(n), "number") => match n.as_f64() {
            Some(x) if s.min.is_some_and(|min| x < min) || s.max.is_some_and(|max| x > max) => Err(t!("setting-out-of-range")),
            _ => write(owner, &s, Some(&value)),
        },
        (Value::String(t), "text" | "secret") => check(app, owner, key, t.trim()).and_then(|()| write(owner, &s, Some(&Value::String(t.trim().into())))),
        _ => Err(t!("setting-unexpected")),
    };
    done(app, &s, result, true);
}

/// Un raccourci se vérifie en le réservant : illisible ou pris par une autre appli, il n'est pas
/// écrit, et l'actuel reste.
fn check<R: Runtime>(app: &AppHandle<R>, owner: &str, key: &str, value: &str) -> Result<(), String> {
    if owner != CORE || key != "hotkey" {
        return Ok(());
    }
    super::register_hotkey(app, value).map_err(|e| t!("setting-hotkey-unavailable", error = e))
}

/// Écrit `value` (ou retire la clé, avec `None`) dans config.yaml.
fn write(owner: &str, s: &Setting, value: Option<&Value>) -> Result<(), String> {
    let Some(value) = value else {
        return yamledit::edit(|text| yamledit::remove(text, block(owner), &s.key));
    };
    let yaml = match value {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(t) if s.kind == "secret" => yamledit::quote(t),
        Value::String(t) => yamledit::scalar(t),
        _ => return Err(t!("setting-unexpected")),
    };
    yamledit::edit(|text| yamledit::set(text, block(owner), &s.key, &yaml))
}

/// Après une écriture : config.yaml est relu tout de suite ; une saisie est confirmée d'une
/// bulle (une case du menu se voit d'elle-même). L'erreur ne contient jamais la valeur.
fn done<R: Runtime>(app: &AppHandle<R>, s: &Setting, result: Result<(), String>, confirm: bool) {
    let said = match result {
        Ok(()) => {
            if let Some(poke) = POKE.get() {
                let _ = poke.send(());
            }
            confirm.then(|| Command::Say { text: t!("setting-saved", label = s.label.as_str()), emotion: Some("happy".into()) })
        }
        Err(e) => Some(Command::Say { text: t!("setting-not-saved", label = s.label.as_str(), error = e), emotion: Some("sad".into()) }),
    };
    if let Some(said) = said {
        super::run_command(app, said);
    }
}

/// Relit config.yaml tout de suite (après une écriture du menu « Réglages »).
static POKE: OnceLock<Sender<()>> = OnceLock::new();

/// Ce qui est en place, d'après la dernière lecture de config.yaml (les plugins, eux, sont
/// suivis par l'hôte).
struct Applied {
    hotkey: String,
    profiles: Option<BTreeMap<String, Option<Profile>>>,
    language: Option<String>,
    ffmpeg: Option<String>,
    animations: bool,
    gravity: bool,
}

impl Applied {
    fn apply<R: Runtime>(&mut self, app: &AppHandle<R>, config: Config) {
        let Config { plugins, hotkey, profiles, language, animations, gravity, walk, teleport, ffmpeg, dnd_meetings, agent_urgent, .. } = config;
        super::dnd::configure(app, dnd_meetings.unwrap_or(false), agent_urgent.unwrap_or(true));
        let animations = animations.unwrap_or(true);
        if animations != self.animations {
            let _ = app.emit("animations", animations);
            self.animations = animations;
        }
        let state = app.state::<Arc<super::gravity::Gravity>>();
        state.walk.store(walk.unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
        state.teleport.store(teleport.unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
        let gravity = gravity.unwrap_or(false);
        if gravity != self.gravity {
            self.gravity = gravity;
            super::gravity_changed(app, gravity);
        }
        // La langue avant les plugins : ceux qui l'ont reçue dans une autre sont relancés (`sync`).
        if language != self.language {
            pooka_i18n::init(super::LOCALES, language.as_deref());
            let _ = app.emit("locale", ());
            self.language = language;
        }
        // Réglé, mais introuvable : dit une fois. `sync` relance les plugins qui s'en servent.
        if ffmpeg != self.ffmpeg {
            if let Some(path) = ffmpeg.as_deref().filter(|p| !p.trim().is_empty() && super::ffmpeg::locate(Some(p)).is_none()) {
                super::run_command(app, Command::Say { text: t!("ffmpeg-not-found", path = path), emotion: Some("sad".into()) });
            }
            self.ffmpeg = ffmpeg;
        }
        let host = app.state::<Arc<plugins::Host>>().inner().clone();
        let changes = host.sync(app, plugins.unwrap_or_default());
        if !changes.is_empty() {
            super::events::publish(app, CORE, "config.reloaded", json!(changes));
        }
        let hotkey = hotkey.unwrap_or_else(|| super::DEFAULT_HOTKEY.into());
        if hotkey != self.hotkey {
            // Illisible ou pris : l'ancien reste.
            if let Err(e) = super::register_hotkey(app, &hotkey) {
                super::run_command(app, Command::Say { text: t!("hotkey-unavailable", keys = hotkey.as_str(), error = e), emotion: Some("sad".into()) });
            }
            self.hotkey = hotkey;
        }
        let current = app.state::<super::Current>().0.lock().unwrap().clone();
        let profile = |profiles: &Option<BTreeMap<String, Option<Profile>>>| profiles.as_ref().and_then(|p| p.get(&current).cloned());
        if profile(&profiles) != profile(&self.profiles) {
            super::switch_profile(app, &current);
        }
        self.profiles = profiles;
        super::refresh_tray(app);
    }
}

/// Surveille config.yaml : relu quand il change (ou tout de suite après une écriture du menu),
/// ce qui a changé est appliqué. Un fichier illisible est signalé une fois, et rien ne change.
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    let (poke, poked) = channel();
    let _ = POKE.set(poke);
    let app = app.clone();
    std::thread::spawn(move || {
        let stamp = || std::fs::metadata(super::config_path()).ok().map(|m| (m.modified().ok(), m.len()));
        let mut seen = stamp();
        let config = super::load_config();
        let mut error = config.as_ref().err().cloned();
        let config = config.unwrap_or_default();
        let mut applied = Applied {
            hotkey: config.hotkey.unwrap_or_else(|| super::DEFAULT_HOTKEY.into()),
            profiles: config.profiles,
            language: config.language,
            ffmpeg: config.ffmpeg,
            animations: config.animations.unwrap_or(true),
            gravity: config.gravity.unwrap_or(false),
        };
        loop {
            let now = poked.recv_timeout(WATCH).is_ok();
            let stamped = stamp();
            if stamped == seen && !now {
                continue;
            }
            if !now {
                std::thread::sleep(SETTLE);
                if stamp() != stamped {
                    continue;
                }
            }
            seen = stamp();
            match super::load_config() {
                Err(e) => {
                    if error.as_ref() != Some(&e) {
                        super::run_command(&app, Command::Say { text: e.clone(), emotion: Some("sad".into()) });
                    }
                    error = Some(e);
                }
                Ok(config) => {
                    error = None;
                    applied.apply(&app, config);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(key: &str, kind: &str, required: bool) -> Column {
        Column { key: key.into(), label: key.into(), kind: kind.into(), required, ..Default::default() }
    }

    #[test]
    fn lignes_d_une_table_en_yaml() {
        pooka_i18n::init(crate::LOCALES, Some("fr"));
        let mut height = column("height", "number", false);
        (height.min, height.max) = (Some(60.0), Some(520.0));
        let mut mode = column("mode", "choice", false);
        mode.options = vec![json!("a"), json!({ "value": "b", "label": "B" })];
        let columns = [column("name", "text", true), column("url", "", true), height, column("on", "bool", false), mode];
        let rows: Vec<Map<String, Value>> = serde_json::from_value(json!([
            { "name": " Kanban ", "url": "http://x:8097/", "height": 320, "on": true, "mode": "b", "inconnue": 1 },
            { "name": "", "url": "", "on": false },
            { "name": "500", "url": "a: b", "height": "", "mode": "" },
        ]))
        .unwrap();
        let cells = |row: &[(&str, &str)]| row.iter().map(|(c, v)| (c.to_string(), v.to_string())).collect::<Vec<_>>();
        let wanted = vec![
            cells(&[("name", "Kanban"), ("url", "http://x:8097/"), ("height", "320"), ("on", "true"), ("mode", "b")]),
            cells(&[("name", "\"500\""), ("url", "\"a: b\"")]),
        ];
        assert_eq!(table_rows(&columns, &rows).unwrap(), wanted, "la ligne vide est laissée, les colonnes inconnues aussi");
        // Colonne exigée vide, nombre hors bornes, choix inconnu : rien n'est enregistré.
        for wrong in [json!([{ "name": "A" }]), json!([{ "name": "A", "url": "u", "height": 20 }]), json!([{ "name": "A", "url": "u", "mode": "z" }])] {
            let rows: Vec<Map<String, Value>> = serde_json::from_value(wrong.clone()).unwrap();
            assert!(table_rows(&columns, &rows).is_err(), "{wrong}");
        }
        assert_eq!(cell(&column("n", "number", false), Some(&json!("2.5"))).unwrap().as_deref(), Some("2.5"));
    }

    #[test]
    fn table_au_menu_avec_son_nombre_de_lignes() {
        let schema = Schema { label: "Web".into(), items: vec![Setting { key: "apps".into(), label: "Applis".into(), kind: "table".into(), ..Default::default() }] };
        let values: Map<String, Value> = serde_json::from_value(json!({ "apps": [{ "name": "A" }, "pas une ligne", { "name": "B" }] })).unwrap();
        let entry = serde_json::to_value(&entries("web", &schema, &values)[0]).unwrap();
        assert_eq!((entry["id"].as_str(), entry["label"].as_str()), (Some("set:web:apps:table"), Some("Applis (2)…")));
    }
}

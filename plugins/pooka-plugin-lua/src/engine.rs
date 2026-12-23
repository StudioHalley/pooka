//! Moteur Lua : un état Lua 5.4 neuf à chaque chargement des scripts, l'API qu'ils voient, et ce
//! qu'ils ont déclaré (événements suivis, éléments de menu, touches, minuteries).
//!
//! Le moteur ne parle pas lui-même à Pooka : ce qu'il veut envoyer (bulles, menu, abonnements…)
//! s'accumule dans `outbox`, que la boucle du plugin vide après chaque appel. Les tests lisent la
//! même boîte.
//!
//! Un script ne fige pas le plugin : un appel (chargement d'un fichier, fonction appelée par un
//! événement, un menu, une touche ou une minuterie) qui dépasse `LIMIT` de calcul Lua est arrêté
//! par une erreur. Le temps passé à attendre une commande (`exec`) ou le réseau (`http`) ne compte
//! pas.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Datelike, NaiveDateTime, NaiveTime};
use mlua::serde::SerializeOptions;
use mlua::{Function, HookTriggers, Lua, LuaSerdeExt, Table, Value as LuaValue, Variadic, VmState};
use pooka_i18n::t;
use serde_json::{json, Value};

use crate::sys;

/// Calcul Lua permis à un appel avant de l'arrêter.
pub const LIMIT: Duration = Duration::from_secs(5);
/// Intervalle le plus court d'une minuterie répétée : un script réagit, il n'anime pas image par
/// image (voir docs/animation.md).
pub const MIN_EVERY: Duration = Duration::from_millis(250);
/// `timer.at` : l'heure est relue au moins à ce rythme (une mise en veille arrête l'horloge
/// d'`Instant`, pas celle du mur), et une heure manquée de plus de `LATE` (PC en veille) attend
/// le prochain jour.
const RECHECK: Duration = Duration::from_secs(20);
const LATE: chrono::TimeDelta = chrono::TimeDelta::minutes(2);
/// Préfixes des ids de menu : un élément ajouté par `menu.add`, une touche de `hotkey.bind`.
pub const SCRIPT_ITEM: &str = "script:";
pub const HOTKEY_ITEM: &str = "hotkey:";

/// Demande à Pooka et attend sa réponse : méthode, paramètres, et ce qui doit partir avant (la
/// boîte d'envoi : un état demandé juste après une commande en tient compte).
pub type Ask = Rc<dyn Fn(&str, Value, Vec<(String, Value)>) -> Result<Value, String>>;

/// Une fonction Lua gardée, et le script qui l'a donnée (pour les erreurs).
#[derive(Clone)]
struct Callback {
    script: String,
    func: Function,
}

struct Timer {
    due: Due,
    callback: Callback,
}

enum Due {
    /// `timer.after` (sans répétition) et `timer.every`.
    At(Instant, Option<Duration>),
    /// `timer.at` : prochaine fois, heure locale ; `None` : pas encore calculée (au prochain tour).
    Daily(Schedule, Option<NaiveDateTime>),
}

/// Horaire de `timer.at` : les jours permis (bit 0 : lundi) et l'heure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    days: u8,
    time: NaiveTime,
}

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

impl Schedule {
    /// `"17:30"`, `"07:05:30"`, `"mon-fri 17:30"`, `"sat,sun 10:00"`, `"fri-mon 9:00"` (jours en
    /// anglais, comme tout ce qu'on tape).
    pub fn parse(text: &str) -> Option<Schedule> {
        let mut parts = text.split_whitespace();
        let (days, time) = match (parts.next()?, parts.next(), parts.next()) {
            (time, None, _) => (0x7f, time),
            (days, Some(time), None) => (Schedule::days(days)?, time),
            _ => return None,
        };
        let time = NaiveTime::parse_from_str(time, "%H:%M").or_else(|_| NaiveTime::parse_from_str(time, "%H:%M:%S")).ok()?;
        Some(Schedule { days, time })
    }

    fn days(text: &str) -> Option<u8> {
        let day = |name: &str| DAYS.iter().position(|d| d.eq_ignore_ascii_case(name.trim()));
        let mut days = 0u8;
        for item in text.split(',') {
            let (from, to) = match item.split_once('-') {
                Some((a, b)) => (day(a)?, day(b)?),
                None => (day(item)?, day(item)?),
            };
            let mut d = from;
            loop {
                days |= 1 << d;
                if d == to {
                    break;
                }
                d = (d + 1) % 7;
            }
        }
        Some(days)
    }

    /// La première fois après `now` (exclu).
    pub fn next_after(&self, now: NaiveDateTime) -> NaiveDateTime {
        (0..=7)
            .map(|i| (now.date() + chrono::Days::new(i)).and_time(self.time))
            .find(|t| *t > now && self.days & (1 << t.weekday().num_days_from_monday()) != 0)
            .expect("au moins un jour par semaine")
    }
}

/// Une carte montrée par un script (`card.show`) : sa dernière version, et ce que ses boutons et
/// curseurs appellent, par id d'action.
struct Card {
    json: Value,
    actions: HashMap<String, Action>,
}

#[derive(Clone)]
struct Action {
    callback: Option<Callback>,
    /// La carte se ferme avec ce bouton.
    close: bool,
}

/// Ce que les scripts ont déclaré, rangé dans l'état Lua (`app_data`).
#[derive(Default)]
struct Declared {
    /// Script en cours de chargement.
    loading: String,
    handlers: Vec<(String, Callback)>,
    /// Éléments de « Scripts » : (id, libellé, fonction).
    menu: Vec<(String, String, Callback)>,
    hotkeys: Vec<(String, Callback)>,
    timers: BTreeMap<u64, Timer>,
    next_timer: u64,
    /// Dernier événement reçu de chaque type (`events.last`).
    last: HashMap<String, Value>,
    /// Barres de progression en cours : titre et dernière valeur, pour `progress.done` et `fail`.
    bars: HashMap<String, (String, Option<f64>)>,
    cards: HashMap<String, Card>,
    /// Questions posées (`avatar.ask`), en attente de réponse.
    questions: HashMap<String, Callback>,
    /// Numéro des cartes sans id et des questions.
    next_card: u64,
    /// L'utilisateur vient de choisir un élément ou d'appuyer sur une touche : une question posée
    /// maintenant peut prendre le clavier.
    chosen: bool,
    outbox: Vec<(String, Value)>,
}

impl Declared {
    fn callback(&self, func: Function) -> mlua::Result<Callback> {
        Ok(Callback { script: self.loading.clone(), func })
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.outbox.push((method.to_string(), params));
    }

    /// Un id neuf, même après un rechargement (la réponse à une question d'avant se perd).
    fn new_id(&mut self, prefix: &str) -> String {
        self.next_card += 1;
        format!("{prefix}-{}-{}", now_ms(), self.next_card)
    }

    fn remove_card(&mut self, id: &str) {
        if self.cards.remove(id).is_some() {
            self.notify("notifications/pooka/card", json!({ "card": { "id": id, "remove": true } }));
        }
    }

    fn command(&mut self, command: Value) {
        self.notify("notifications/pooka/command", command);
    }
}

/// Un motif d'abonnement retient-il ce type ? `*` : tous ; `x.*` : ceux qui commencent par `x.` ;
/// sinon le type exact (comme le cœur, voir `notifications/pooka/subscribe`).
pub fn matches(pattern: &str, kind: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => kind.starts_with(prefix),
        None => pattern == kind,
    }
}

/// Le message d'une erreur Lua, sans la pile ni l'enveloppe des fonctions Rust : sa première ligne,
/// celle qui dit le fichier et la ligne (« bureau.lua:3: attempt to call a nil value »).
pub fn short_error(error: &mlua::Error) -> String {
    match error {
        mlua::Error::CallbackError { cause, .. } => short_error(cause),
        mlua::Error::WithContext { cause, .. } => short_error(cause),
        mlua::Error::RuntimeError(text) | mlua::Error::SyntaxError { message: text, .. } => text.lines().next().unwrap_or_default().to_string(),
        other => other.to_string().lines().next().unwrap_or_default().to_string(),
    }
}

/// Les scripts chargés, prêts à réagir.
pub struct Engine {
    lua: Lua,
    deadline: Rc<Cell<Instant>>,
    ask: Ask,
    /// Fichiers chargés sans erreur.
    pub loaded: Vec<String>,
    /// Erreurs depuis le dernier `take_errors`, chacune avec son fichier.
    errors: Vec<String>,
    /// Abonnement envoyé : les événements plus anciens sont un rappel de l'état courant.
    subscribed_at: u64,
}

impl Engine {
    /// Charge les `*.lua` de `dir`, par ordre alphabétique ; `require` trouve les modules dans
    /// `dir/lib/`. Un fichier en erreur n'empêche pas les autres.
    pub fn load(dir: &Path, ask: Ask) -> Engine {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "lua")).collect();
        files.sort();
        let sources = files.iter().map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), std::fs::read_to_string(p).map_err(|e| e.to_string()))).collect();
        Engine::from_sources(sources, Some(dir), ask)
    }

    /// Charge des scripts donnés par leur nom et leur texte (ou l'erreur de lecture).
    pub fn from_sources(sources: Vec<(String, Result<String, String>)>, dir: Option<&Path>, ask: Ask) -> Engine {
        let deadline = Rc::new(Cell::new(Instant::now() + LIMIT));
        let mut engine = Engine { lua: Lua::new(), deadline, ask, loaded: Vec::new(), errors: Vec::new(), subscribed_at: 0 };
        if let Err(e) = engine.install(dir) {
            engine.errors.push(t!("error-api", error = short_error(&e)));
            return engine;
        }
        for (name, source) in sources {
            if let Err(e) = engine.run_file(&name, source) {
                engine.errors.push(e);
            } else {
                engine.loaded.push(name);
            }
        }
        engine.declare();
        engine
    }

    fn run_file(&mut self, name: &str, source: Result<String, String>) -> Result<(), String> {
        let source = source.map_err(|e| t!("error-read", file = name, error = e))?;
        self.with(|d| d.loading = name.to_string());
        self.deadline.set(Instant::now() + LIMIT);
        let result = self.lua.load(&source).set_name(format!("@{name}")).exec();
        result.map_err(|e| short_error(&e))
    }

    fn with<T>(&self, f: impl FnOnce(&mut Declared) -> T) -> T {
        f(&mut self.lua.app_data_mut::<Declared>().expect("état des scripts"))
    }

    /// Ce qu'il faut envoyer à Pooka, vidé.
    pub fn take_outbox(&mut self) -> Vec<(String, Value)> {
        self.with(|d| std::mem::take(&mut d.outbox))
    }

    /// Erreurs des scripts depuis le dernier appel.
    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    /// Après le chargement : le menu, les touches et les abonnements, à Pooka.
    fn declare(&mut self) {
        let (menu, hotkeys, types) = self.with(|d| {
            let items: Vec<Value> = d.menu.iter().map(|(id, label, _)| json!({ "id": id, "label": label })).collect();
            let keys: Vec<Value> = d.hotkeys.iter().map(|(keys, _)| json!({ "keys": keys, "item": format!("{HOTKEY_ITEM}{keys}") })).collect();
            let mut types: Vec<String> = d.handlers.iter().map(|(p, _)| p.clone()).collect();
            types.sort();
            types.dedup();
            (items, keys, types)
        });
        self.subscribed_at = now_ms();
        self.with(|d| {
            d.notify("notifications/pooka/menu", menu_json(menu));
            d.notify("notifications/pooka/hotkeys", json!({ "items": hotkeys }));
            d.notify("notifications/pooka/subscribe", json!({ "types": types }));
        });
    }

    /// Appelle une fonction gardée, avec la limite de calcul ; une erreur est rangée dans `errors`.
    fn call<A: mlua::IntoLuaMulti>(&mut self, script: &str, func: Function, args: A) {
        self.deadline.set(Instant::now() + LIMIT);
        // Une fonction donnée pendant cet appel (minuterie, bouton) est de ce script-là.
        self.with(|d| d.loading = script.to_string());
        if let Err(e) = func.call::<()>(args) {
            let message = short_error(&e);
            // L'erreur dit déjà le fichier quand elle vient du script lui-même.
            self.errors.push(if message.contains(script) { message } else { format!("{script} : {message}") });
        }
    }

    /// Un événement de Pooka (`{ seq, v, time, source, type, data }`). Un événement antérieur à
    /// l'abonnement rappelle l'état courant : gardé pour `events.last`, sans appeler personne.
    pub fn event(&mut self, event: Value) {
        let kind = event["type"].as_str().unwrap_or_default().to_string();
        let replayed = event["time"].as_u64().is_some_and(|t| t < self.subscribed_at);
        let targets: Vec<Callback> = self.with(|d| {
            d.last.insert(kind.clone(), event.clone());
            if replayed {
                return Vec::new();
            }
            d.handlers.iter().filter(|(p, _)| matches(p, &kind)).map(|(_, c)| c.clone()).collect()
        });
        if targets.is_empty() {
            return;
        }
        let Ok(table) = to_lua(&self.lua, &event) else { return };
        for c in targets {
            self.call(&c.script, c.func, table.clone());
        }
    }

    /// Élément choisi au menu, ou touche appuyée : `false` s'il n'est à personne.
    pub fn choose(&mut self, item: &str) -> bool {
        let found = self.with(|d| {
            if let Some(keys) = item.strip_prefix(HOTKEY_ITEM) {
                d.hotkeys.iter().find(|(k, _)| k == keys).map(|(_, c)| c.clone())
            } else {
                d.menu.iter().find(|(id, _, _)| id == item).map(|(_, _, c)| c.clone())
            }
        });
        let Some(c) = found else { return false };
        self.with(|d| d.chosen = true);
        self.call(&c.script, c.func, ());
        self.with(|d| d.chosen = false);
        true
    }

    /// Bouton cliqué ou curseur relâché (`value`) d'une carte d'un script.
    pub fn action(&mut self, card: &str, action: &str, value: Value) {
        let Some(found) = self.with(|d| d.cards.get(card).and_then(|c| c.actions.get(action)).cloned()) else { return };
        // Fermée d'abord : la fonction peut la montrer de nouveau.
        if found.close {
            self.with(|d| d.remove_card(card));
        }
        let Some(c) = found.callback else { return };
        let Ok(value) = to_lua(&self.lua, &value) else { return };
        self.with(|d| d.chosen = true);
        self.call(&c.script, c.func, value);
        self.with(|d| d.chosen = false);
    }

    /// Réponse à une question (`null` : fermée, délai écoulé, ou personne pour répondre).
    pub fn answer(&mut self, id: &str, value: Value) {
        let Some(c) = self.with(|d| d.questions.remove(id)) else { return };
        let answered = !value.is_null();
        let Ok(value) = to_lua(&self.lua, &value) else { return };
        self.with(|d| d.chosen = answered);
        self.call(&c.script, c.func, value);
        self.with(|d| d.chosen = false);
    }

    /// Avant un rechargement : les cartes des scripts s'en vont, plus personne ne répondrait à
    /// leurs boutons.
    pub fn close(&mut self) {
        self.with(|d| {
            for id in d.cards.keys().cloned().collect::<Vec<_>>() {
                d.remove_card(&id);
            }
        });
    }

    /// Lance les minuteries échues ; renvoie le délai jusqu'à la prochaine.
    pub fn tick(&mut self) -> Option<Duration> {
        self.tick_at(chrono::Local::now().naive_local())
    }

    /// `tick`, à cette heure locale (les tests la choisissent).
    pub fn tick_at(&mut self, local: NaiveDateTime) -> Option<Duration> {
        let now = Instant::now();
        let due: Vec<Callback> = self.with(|d| {
            let mut due = Vec::new();
            let mut done = Vec::new();
            for (id, timer) in d.timers.iter_mut() {
                match &mut timer.due {
                    Due::At(at, every) if *at <= now => {
                        due.push(timer.callback.clone());
                        match every {
                            Some(every) => *at = now + *every,
                            None => done.push(*id),
                        }
                    }
                    Due::At(..) => {}
                    Due::Daily(schedule, next) => match next {
                        Some(t) if *t <= local => {
                            if local - *t <= LATE {
                                due.push(timer.callback.clone());
                            }
                            *next = Some(schedule.next_after(local));
                        }
                        Some(_) => {}
                        None => *next = Some(schedule.next_after(local)),
                    },
                }
            }
            for id in done {
                d.timers.remove(&id);
            }
            due
        });
        for c in due {
            self.call(&c.script, c.func, ());
        }
        let now = Instant::now();
        self.with(|d| {
            d.timers
                .values()
                .map(|t| match t.due {
                    Due::At(at, _) => at.saturating_duration_since(now),
                    Due::Daily(_, Some(next)) => (next - local).to_std().unwrap_or_default().min(RECHECK),
                    Due::Daily(_, None) => Duration::ZERO,
                })
                .min()
        })
    }

    /// L'API des scripts.
    fn install(&mut self, dir: Option<&Path>) -> mlua::Result<()> {
        let lua = &self.lua;
        lua.set_app_data(Declared::default());
        let deadline = self.deadline.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(10_000), move |_, _| {
            if Instant::now() > deadline.get() {
                return Err(mlua::Error::RuntimeError(t!("error-too-long", seconds = LIMIT.as_secs())));
            }
            Ok(VmState::Continue)
        })?;
        let g = lua.globals();
        if let Some(dir) = dir {
            let lib = dir.join("lib");
            let package: Table = g.get("package")?;
            package.set("path", format!("{0}/?.lua;{0}/?/init.lua", lib.display()).replace('\\', "/"))?;
        }

        // Journal : sortie d'erreur du plugin (logs/pooka-plugin-lua.log) et fenêtre Journal.
        let log = lua.create_function(|lua, values: Variadic<LuaValue>| {
            let text = values.iter().map(|v| v.to_string()).collect::<mlua::Result<Vec<_>>>()?.join("\t");
            eprintln!("{text}");
            declared(lua).notify("notifications/pooka/event", json!({ "type": "lua.log", "data": { "text": text } }));
            Ok(())
        })?;
        g.set("print", log.clone())?;
        g.set("log", log)?;

        g.set(
            "on",
            lua.create_function(|lua, (pattern, func): (String, Function)| {
                let mut d = declared(lua);
                let callback = d.callback(func)?;
                d.handlers.push((pattern, callback));
                Ok(())
            })?,
        )?;
        g.set(
            "emit",
            lua.create_function(|lua, (kind, data): (String, Option<LuaValue>)| {
                let data: Value = data.map(|v| lua.from_value(v)).transpose()?.unwrap_or(Value::Null);
                declared(lua).notify("notifications/pooka/event", json!({ "type": kind, "data": data }));
                Ok(())
            })?,
        )?;
        let events = lua.create_table()?;
        events.set(
            "last",
            lua.create_function(|lua, kind: String| {
                let event = declared(lua).last.get(&kind).cloned();
                event.map(|e| to_lua(lua, &e)).transpose()
            })?,
        )?;
        g.set("events", events)?;

        let avatar = lua.create_table()?;
        avatar.set(
            "say",
            lua.create_function(|lua, (text, emotion, options): (String, Option<String>, Option<mlua::Table>)| {
                let mut command = json!({ "kind": "say", "text": text, "emotion": emotion });
                // Passe même en « Ne pas déranger ».
                if options.map_or(Ok(None), |o| o.get::<Option<bool>>("urgent"))?.unwrap_or(false) {
                    command["urgent"] = true.into();
                }
                declared(lua).command(command);
                Ok(())
            })?,
        )?;
        avatar.set(
            "dnd",
            lua.create_function(|lua, state: mlua::Value| {
                let state = match state {
                    mlua::Value::Boolean(on) => if on { "on" } else { "off" }.to_string(),
                    other => other.to_string()?,
                };
                declared(lua).command(json!({ "kind": "dnd", "state": state }));
                Ok(())
            })?,
        )?;
        avatar.set(
            "emote",
            lua.create_function(|lua, (emotion, seconds): (String, Option<f64>)| {
                declared(lua).command(json!({ "kind": "emote", "emotion": emotion, "seconds": seconds.unwrap_or(2.0) }));
                Ok(())
            })?,
        )?;
        avatar.set(
            "mood",
            lua.create_function(|lua, (mood, options): (LuaValue, Option<Table>)| {
                let mut command = json!({ "kind": "mood" });
                match mood {
                    LuaValue::String(name) => command["mood"] = json!(name.to_str()?.to_string()),
                    LuaValue::Table(values) => command["values"] = lua.from_value(LuaValue::Table(values))?,
                    LuaValue::Nil => {}
                    other => return Err(mlua::Error::RuntimeError(t!("error-mood-arg", kind = other.type_name()))),
                }
                if let Some(options) = options {
                    if let Some(talking) = options.get::<Option<bool>>("talking")? {
                        command["talking"] = json!(talking);
                    }
                    if let Some(seconds) = options.get::<Option<f64>>("seconds")? {
                        command["seconds"] = json!(seconds);
                    }
                }
                declared(lua).command(command);
                Ok(())
            })?,
        )?;
        avatar.set(
            "move",
            lua.create_function(|lua, (to, options): (String, Option<Table>)| {
                let mut command = json!({ "kind": "move", "to": to });
                if let Some(screen) = options.map_or(Ok(None), |o| o.get::<Option<u32>>("screen"))? {
                    command["screen"] = screen.into();
                }
                declared(lua).command(command);
                Ok(())
            })?,
        )?;
        for kind in ["show", "hide"] {
            avatar.set(
                kind,
                lua.create_function(move |lua, ()| {
                    declared(lua).command(json!({ "kind": kind }));
                    Ok(())
                })?,
            )?;
        }
        avatar.set(
            "resize",
            lua.create_function(|lua, size: LuaValue| {
                // Des pixels, ou un pourcentage de la taille actuelle (`"120%"`).
                let text = size.to_string()?;
                let (number, relative) = text.strip_suffix('%').map_or((text.as_str(), false), |n| (n, true));
                let size = number.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
                let size = size.ok_or_else(|| mlua::Error::RuntimeError(t!("error-size", size = text.as_str())))?;
                declared(lua).command(json!({ "kind": "resize", "size": size, "relative": relative }));
                Ok(())
            })?,
        )?;
        avatar.set(
            "character",
            lua.create_function(|lua, name: String| {
                declared(lua).command(json!({ "kind": "profile", "name": name }));
                Ok(())
            })?,
        )?;
        // Demander à Pooka : l'attente ne compte pas dans LIMIT.
        let query = {
            let (ask, deadline) = (self.ask.clone(), self.deadline.clone());
            move |lua: &Lua, method: &str, params: Value| -> mlua::Result<Value> {
                let before = std::mem::take(&mut declared(lua).outbox);
                let (result, waited) = timed(|| ask(method, params, before));
                deadline.set(deadline.get() + waited);
                result.map_err(mlua::Error::RuntimeError)
            }
        };
        let ask = query.clone();
        avatar.set("state", lua.create_function(move |lua, ()| to_lua(lua, &ask(lua, "pooka/state", json!({}))?))?)?;
        avatar.set("ask", lua.create_function(ask_user)?)?;
        g.set("avatar", avatar)?;

        let card = lua.create_table()?;
        card.set("show", lua.create_function(card_show)?)?;
        card.set("update", lua.create_function(card_update)?)?;
        card.set(
            "remove",
            lua.create_function(|lua, id: String| {
                declared(lua).remove_card(&id);
                Ok(())
            })?,
        )?;
        g.set("card", card)?;

        let menu = lua.create_table()?;
        menu.set(
            "add",
            lua.create_function(|lua, (label, func): (String, Function)| {
                let mut d = declared(lua);
                let id = unique_id(&d.menu.iter().map(|(id, _, _)| id.as_str()).collect::<Vec<_>>(), &label);
                let callback = d.callback(func)?;
                d.menu.push((id, label, callback));
                Ok(())
            })?,
        )?;
        let ask = query.clone();
        menu.set("list", lua.create_function(move |lua, ()| to_lua(lua, &ask(lua, "pooka/menu_list", json!({}))?["items"]))?)?;
        let choose = query.clone();
        menu.set(
            "choose",
            lua.create_function(move |lua, item: String| {
                if choose(lua, "pooka/menu_choose", json!({ "item": item }))?["chosen"] != true {
                    return Err(mlua::Error::RuntimeError(t!("error-menu", item = item.as_str())));
                }
                Ok(())
            })?,
        )?;
        g.set("menu", menu)?;

        // Home Assistant, par le plugin qui a la connexion et le jeton (`pooka/service`).
        let ha = lua.create_table()?;
        let service = {
            let query = query.clone();
            move |lua: &Lua, request: Value| -> mlua::Result<Value> {
                let reply = query(lua, "pooka/service", json!({ "kind": "ha", "request": request }))?;
                if reply["provided"] != true {
                    return Err(mlua::Error::RuntimeError(t!("error-ha-off")));
                }
                match reply["error"].as_str() {
                    Some(e) => Err(mlua::Error::RuntimeError(e.to_string())),
                    None => Ok(reply["result"].clone()),
                }
            }
        };
        let ask = service.clone();
        ha.set(
            "call",
            lua.create_function(move |lua, (call, target, data, options): (String, LuaValue, Option<Table>, Option<Table>)| {
                let mut request = json!({ "call": call });
                if !target.is_nil() {
                    request["target"] = lua.from_value(target)?;
                }
                // Une table vide n'est pas un objet : rien à envoyer.
                if let Some(data) = data.filter(|d| !d.is_empty()) {
                    request["data"] = lua.from_value(LuaValue::Table(data))?;
                }
                if options.map_or(Ok(None), |o| o.get::<Option<bool>>("response"))?.unwrap_or(false) {
                    request["response"] = true.into();
                }
                to_lua(lua, &ask(lua, request)?["response"])
            })?,
        )?;
        ha.set("state", lua.create_function(move |lua, entity: String| to_lua(lua, &service(lua, json!({ "state": entity }))?))?)?;
        g.set("ha", ha)?;

        let progress = lua.create_table()?;
        progress.set(
            "set",
            lua.create_function(|lua, (id, title, value, text): (String, String, Option<f64>, Option<String>)| {
                let mut d = declared(lua);
                d.command(json!({ "kind": "progress", "id": id, "title": title, "text": text, "value": value, "state": "running" }));
                d.bars.insert(id, (title, value));
                Ok(())
            })?,
        )?;
        for (name, state) in [("done", "done"), ("fail", "error")] {
            progress.set(
                name,
                lua.create_function(move |lua, (id, text): (String, Option<String>)| {
                    let mut d = declared(lua);
                    let (title, value) = d.bars.remove(&id).unwrap_or_else(|| (id.clone(), None));
                    let value = if state == "done" { Some(1.0) } else { value };
                    d.command(json!({ "kind": "progress", "id": id, "title": title, "text": text, "value": value, "state": state }));
                    Ok(())
                })?,
            )?;
        }
        g.set("progress", progress)?;

        let hotkey = lua.create_table()?;
        hotkey.set(
            "bind",
            lua.create_function(|lua, (keys, func): (String, Function)| {
                let mut d = declared(lua);
                if d.hotkeys.iter().any(|(k, _)| k.eq_ignore_ascii_case(&keys)) {
                    return Err(mlua::Error::RuntimeError(t!("error-hotkey-taken", keys = keys.as_str())));
                }
                let callback = d.callback(func)?;
                d.hotkeys.push((keys, callback));
                Ok(())
            })?,
        )?;
        g.set("hotkey", hotkey)?;

        let timer = lua.create_table()?;
        let add_timer = |lua: &Lua, seconds: f64, func: Function, every: bool| -> mlua::Result<u64> {
            if !seconds.is_finite() || seconds < 0.0 {
                return Err(mlua::Error::RuntimeError(t!("error-delay", seconds = seconds)));
            }
            let delay = Duration::from_secs_f64(seconds);
            let delay = if every { delay.max(MIN_EVERY) } else { delay };
            let mut d = declared(lua);
            let callback = d.callback(func)?;
            d.next_timer += 1;
            let id = d.next_timer;
            d.timers.insert(id, Timer { due: Due::At(Instant::now() + delay, every.then_some(delay)), callback });
            Ok(id)
        };
        timer.set("after", lua.create_function(move |lua, (seconds, func): (f64, Function)| add_timer(lua, seconds, func, false))?)?;
        timer.set("every", lua.create_function(move |lua, (seconds, func): (f64, Function)| add_timer(lua, seconds, func, true))?)?;
        timer.set(
            "at",
            lua.create_function(|lua, (when, func): (String, Function)| {
                let schedule = Schedule::parse(&when).ok_or_else(|| mlua::Error::RuntimeError(t!("error-at", when = when.as_str())))?;
                let mut d = declared(lua);
                let callback = d.callback(func)?;
                d.next_timer += 1;
                let id = d.next_timer;
                d.timers.insert(id, Timer { due: Due::Daily(schedule, None), callback });
                Ok(id)
            })?,
        )?;
        timer.set(
            "cancel",
            lua.create_function(|lua, id: u64| {
                declared(lua).timers.remove(&id);
                Ok(())
            })?,
        )?;
        g.set("timer", timer)?;

        // Le système : commandes, ouverture, presse-papiers, web. L'attente ne compte pas dans LIMIT.
        g.set("run", lua.create_function(|_, command: String| sys::run(&command).map_err(mlua::Error::RuntimeError))?)?;
        let deadline = self.deadline.clone();
        g.set(
            "exec",
            lua.create_function(move |_, command: String| {
                let (result, waited) = timed(|| sys::exec(&command));
                deadline.set(deadline.get() + waited);
                result.map_err(mlua::Error::RuntimeError)
            })?,
        )?;
        g.set("open", lua.create_function(|_, target: String| sys::open(&target).map_err(mlua::Error::RuntimeError))?)?;
        g.set(
            "terminal",
            lua.create_function(|lua, command: String| {
                declared(lua).notify("notifications/pooka/run", json!({ "kind": "terminal", "command": command }));
                Ok(())
            })?,
        )?;

        let clipboard = lua.create_table()?;
        clipboard.set("get", lua.create_function(|_, ()| sys::clipboard_get().map_err(mlua::Error::RuntimeError))?)?;
        clipboard.set("set", lua.create_function(|_, text: String| sys::clipboard_set(&text).map_err(mlua::Error::RuntimeError))?)?;
        g.set("clipboard", clipboard)?;

        let http = lua.create_table()?;
        let deadline = self.deadline.clone();
        http.set(
            "get",
            lua.create_function(move |_, (url, headers): (String, Option<Table>)| {
                let headers = headers_of(headers)?;
                let (result, waited) = timed(|| sys::http("GET", &url, None, &headers));
                deadline.set(deadline.get() + waited);
                result.map_err(mlua::Error::RuntimeError)
            })?,
        )?;
        let deadline = self.deadline.clone();
        http.set(
            "post",
            lua.create_function(move |lua, (url, body, headers): (String, LuaValue, Option<Table>)| {
                let mut headers = headers_of(headers)?;
                // Une table part en JSON.
                let body = match body {
                    LuaValue::Table(_) => {
                        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
                            headers.push(("Content-Type".into(), "application/json".into()));
                        }
                        lua.from_value::<Value>(body)?.to_string()
                    }
                    LuaValue::Nil => String::new(),
                    other => other.to_string()?,
                };
                let (result, waited) = timed(|| sys::http("POST", &url, Some(body), &headers));
                deadline.set(deadline.get() + waited);
                result.map_err(mlua::Error::RuntimeError)
            })?,
        )?;
        g.set("http", http)?;

        let json_table = lua.create_table()?;
        json_table.set("encode", lua.create_function(|lua, value: LuaValue| Ok(lua.from_value::<Value>(value)?.to_string()))?)?;
        json_table.set(
            "decode",
            lua.create_function(|lua, text: String| {
                let value: Value = serde_json::from_str(&text).map_err(|e| mlua::Error::RuntimeError(t!("error-json", error = e.to_string())))?;
                to_lua(lua, &value)
            })?,
        )?;
        g.set("json", json_table)?;
        Ok(())
    }
}

/// Champs d'une carte pris tels quels (voir `notifications/pooka/card` dans PLUGINS.md).
const CARD_FIELDS: [&str; 8] = ["title", "subtitle", "body", "checklist", "stats", "image", "progress", "web"];
/// Champs qui portent des fonctions, et ceux qui disent comment la montrer.
const CARD_PARTS: [&str; 4] = ["buttons", "sliders", "menu", "on_close"];
const CARD_OPTIONS: [&str; 3] = ["id", "keep", "urgent"];
/// Champs d'une question, à part `title`, `body`, `buttons` et ses options.
const FIELD_KEYS: [&str; 9] = ["type", "value", "options", "min", "max", "step", "placeholder", "optional", "format"];
const ASK_OPTIONS: [&str; 7] = ["title", "body", "buttons", "submit", "seconds", "focus", "urgent"];
/// Une question sans réponse se ferme après ce délai (`seconds`).
const ASK_SECONDS: f64 = 120.0;

/// Une clé inconnue est une faute de frappe : on la dit plutôt que de l'ignorer.
fn check_keys(function: &str, table: &Table, known: &[&[&str]]) -> mlua::Result<()> {
    for pair in table.pairs::<LuaValue, LuaValue>() {
        let key = pair?.0.to_string()?;
        if !known.iter().any(|keys| keys.contains(&key.as_str())) {
            return Err(mlua::Error::RuntimeError(t!("error-key", function = function, key = key.as_str())));
        }
    }
    Ok(())
}

/// Remplit `card` et `actions` avec les champs présents dans `table`.
fn fill_card(lua: &Lua, table: &Table, card: &mut Card) -> mlua::Result<()> {
    for key in CARD_FIELDS {
        match table.get::<LuaValue>(key)? {
            LuaValue::Nil => {}
            // `{}` est une liste vide, pas un objet.
            LuaValue::Table(t) if t.is_empty() => card.json[key] = if matches!(key, "progress" | "web") { json!({}) } else { json!([]) },
            value => card.json[key] = lua.from_value(value)?,
        }
    }
    // (champ Lua, champ de la carte, préfixe des ids)
    for (key, target, prefix) in [("buttons", "actions", "button"), ("sliders", "sliders", "slider"), ("menu", "menu", "menu")] {
        let Some(items) = table.get::<Option<Table>>(key)? else { continue };
        // `on_close` met `close` dans le menu : il reste quand le menu change.
        let mut list: Vec<Value> = card.json[target].as_array().into_iter().flatten().filter(|i| i["id"] == "close").cloned().collect();
        card.actions.retain(|id, _| !id.starts_with(&format!("{prefix}:")));
        for (i, item) in items.sequence_values::<LuaValue>().enumerate() {
            let id = format!("{prefix}:{}", i + 1);
            let (mut json, func, close) = match item? {
                LuaValue::Table(item) => {
                    // `{ "Libellé", fonction }`, ou les mêmes par leur nom.
                    let mut json = serde_json::Map::new();
                    for pair in item.pairs::<LuaValue, LuaValue>() {
                        let (k, v) = pair?;
                        if let LuaValue::String(k) = k {
                            let k = k.to_str()?.to_string();
                            if !matches!(k.as_str(), "fn" | "close" | "id") {
                                json.insert(k, lua.from_value(v)?);
                            }
                        }
                    }
                    if let Some(label) = item.get::<Option<String>>(1)? {
                        json.insert("label".into(), label.into());
                    }
                    let func = item.get::<Option<Function>>("fn")?.map_or_else(|| item.get::<Option<Function>>(2), |f| Ok(Some(f)))?;
                    (Value::Object(json), func, item.get::<Option<bool>>("close")?)
                }
                LuaValue::String(label) => (json!({ "label": label.to_str()?.to_string() }), None, None),
                _ => return Err(mlua::Error::RuntimeError(t!("error-card-item", field = key))),
            };
            if key != "sliders" && !json["label"].is_string() {
                return Err(mlua::Error::RuntimeError(t!("error-card-item", field = key)));
            }
            json["id"] = id.clone().into();
            if key == "sliders" && json["value"].is_null() {
                json["value"] = json["min"].as_f64().unwrap_or(0.0).into();
            }
            // Un bouton sans fonction sert à fermer la carte.
            let close = close.unwrap_or(func.is_none() && key != "sliders");
            let callback = func.map(|f| declared(lua).callback(f)).transpose()?;
            card.actions.insert(id, Action { callback, close });
            list.push(json);
        }
        card.json[target] = list.into();
    }
    if let Some(func) = table.get::<Option<Function>>("on_close")? {
        let callback = Some(declared(lua).callback(func)?);
        if card.actions.insert("close".into(), Action { callback, close: true }).is_none() {
            let mut menu = card.json["menu"].as_array().cloned().unwrap_or_default();
            menu.push(json!({ "id": "close", "label": t!("card-close") }));
            card.json["menu"] = menu.into();
        }
    }
    Ok(())
}

/// `card.show(carte)` : la montre (ou remplace celle du même `id`), et renvoie son id.
fn card_show(lua: &Lua, table: Table) -> mlua::Result<String> {
    check_keys("card.show", &table, &[&CARD_FIELDS, &CARD_PARTS, &CARD_OPTIONS])?;
    let id = match table.get::<Option<String>>("id")? {
        Some(id) => id,
        None => declared(lua).new_id("card"),
    };
    let mut card = Card { json: json!({ "id": id }), actions: HashMap::new() };
    fill_card(lua, &table, &mut card)?;
    // Quelque chose à cliquer : elle attend qu'on la ferme ; sinon elle s'efface après un moment.
    let keep = table.get::<Option<bool>>("keep")?.unwrap_or(!card.actions.is_empty());
    let urgent = table.get::<Option<bool>>("urgent")?.unwrap_or(false);
    let mut d = declared(lua);
    d.notify("notifications/pooka/card", json!({ "card": card.json, "event": true, "open": keep, "urgent": urgent }));
    d.cards.insert(id.clone(), card);
    Ok(id)
}

/// `card.update(id, champs)` : change ces champs-là, sans rouvrir une carte fermée. Renvoie `false`
/// si la carte n'est plus là.
fn card_update(lua: &Lua, (id, table): (String, Table)) -> mlua::Result<bool> {
    check_keys("card.update", &table, &[&CARD_FIELDS, &CARD_PARTS])?;
    // Hors de l'état le temps de lire la table (`fill_card` en a besoin).
    let Some(mut card) = declared(lua).cards.remove(&id) else { return Ok(false) };
    let result = fill_card(lua, &table, &mut card);
    let mut d = declared(lua);
    if result.is_ok() {
        d.notify("notifications/pooka/card", json!({ "card": card.json }));
    }
    d.cards.insert(id, card);
    result.map(|()| true)
}

/// `avatar.ask(question, fn)` : `fn(réponse)`, `nil` sans réponse.
fn ask_user(lua: &Lua, (question, func): (LuaValue, Function)) -> mlua::Result<()> {
    let table = match question {
        LuaValue::Table(table) => table,
        LuaValue::String(title) => {
            let table = lua.create_table()?;
            table.set("title", title)?;
            table
        }
        _ => return Err(mlua::Error::RuntimeError(t!("error-ask-arg"))),
    };
    check_keys("avatar.ask", &table, &[&FIELD_KEYS, &ASK_OPTIONS])?;
    let mut d = declared(lua);
    let mut card = json!({ "id": d.new_id("ask"), "seconds": ASK_SECONDS, "focus": d.chosen });
    drop(d);
    for key in ["title", "body", "submit", "seconds", "focus", "urgent"] {
        match table.get::<LuaValue>(key)? {
            LuaValue::Nil => {}
            value => card[key] = lua.from_value(value)?,
        }
    }
    if let Some(buttons) = table.get::<Option<Vec<String>>>("buttons")? {
        card["choices"] = buttons.into();
    } else {
        let mut field = json!({ "type": if table.contains_key("options")? { "choice" } else { "text" } });
        for key in FIELD_KEYS {
            match table.get::<LuaValue>(key)? {
                LuaValue::Nil => {}
                value => field[key] = lua.from_value(value)?,
            }
        }
        let kind = field["type"].as_str().unwrap_or_default();
        if !["text", "number", "secret", "choice", "bool", "range"].contains(&kind) {
            return Err(mlua::Error::RuntimeError(t!("error-ask-type", kind = kind)));
        }
        card["field"] = field;
    }
    let mut d = declared(lua);
    let callback = d.callback(func)?;
    d.questions.insert(card["id"].as_str().unwrap_or_default().to_string(), callback);
    d.notify("notifications/pooka/input", card);
    Ok(())
}

/// L'état des déclarations, depuis une fonction de l'API.
fn declared(lua: &Lua) -> mlua::AppDataRefMut<'_, Declared> {
    lua.app_data_mut::<Declared>().expect("état des scripts")
}

/// JSON → valeur Lua, `null` devenant `nil`.
fn to_lua(lua: &Lua, value: &Value) -> mlua::Result<LuaValue> {
    lua.to_value_with(value, SerializeOptions::new().serialize_none_to_null(false).serialize_unit_to_null(false))
}

fn headers_of(table: Option<Table>) -> mlua::Result<Vec<(String, String)>> {
    table.map(|t| t.pairs::<String, String>().collect::<mlua::Result<Vec<_>>>()).transpose().map(Option::unwrap_or_default)
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let result = f();
    (result, start.elapsed())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Id d'un élément de « Scripts », tiré de son libellé : il reste le même d'un rechargement à
/// l'autre (Réglages › Double-clic s'en souvient). Deux libellés pareils : « (2) », « (3) »…
pub fn unique_id(taken: &[&str], label: &str) -> String {
    let base = format!("{SCRIPT_ITEM}{label}");
    if !taken.contains(&base.as_str()) {
        return base;
    }
    (2..).map(|n| format!("{base} ({n})")).find(|id| !taken.contains(&id.as_str())).expect("id libre")
}

/// Le sous-menu « Scripts » : les éléments des scripts, puis « Recharger » et « Ouvrir le dossier ».
pub fn menu_json(items: Vec<Value>) -> Value {
    let mut items = items;
    items.push(json!({ "id": "reload", "label": t!("menu-reload") }));
    items.push(json!({ "id": "open", "label": t!("menu-open") }));
    json!({ "items": [{ "label": t!("menu-title"), "items": items }] })
}

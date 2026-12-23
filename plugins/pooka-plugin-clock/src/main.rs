//! Plugin Pooka : l'heure, des minuteurs, un chronomètre et des alarmes, chacun sur sa carte.
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il met au
//! menu de l'avatar le sous-menu « Horloge » : Heure, Chronomètre, Minuteur (des durées toutes
//! faites, ou une autre, demandée par une carte de saisie) et Alarme (une nouvelle, ou la carte
//! d'une alarme réglée). Les choix arrivent par `pooka_menu`, les boutons des cartes par
//! `pooka_action`, les saisies par `pooka_input`.
//!
//! Cartes vivantes (`notifications/pooka/card`) :
//!   `clock`        l'heure, et la date dessous ; toujours affichée (réglable par son engrenage)
//!   `timer-<n>`    un minuteur : le temps qui reste, Pause / Reprendre, + 1 min, Annuler
//!   `stopwatch`    le chronomètre : Démarrer / Pause, Tour, Remettre à zéro
//!   `alarm-<n>`    une alarme : son heure, dans combien de temps ; elle ne se montre qu'aux
//!                  événements (réglée, puis quand elle sonne)
//! Une carte n'est renvoyée que si elle a changé : chaque seconde tant qu'un compte tourne, sinon
//! chaque minute.
//!
//! Au bout d'un minuteur, ou à l'heure d'une alarme, la carte se montre et reste, l'avatar le dit,
//! et le système sonne (voir `sound`) jusqu'à « Arrêter », au plus `RING_SECS`.
//!
//! Tout est gardé dans `state.json` (dossier `POOKA_PLUGIN_DATA`) : relancé (langue ou réglage
//! changé), ou au lancement suivant de Pooka, le plugin reprend ses comptes. Un minuteur fini
//! entre-temps sonne au retour ; une alarme aussi, sauf une alarme de tous les jours en retard de
//! plus de `LATE`, qui attend le lendemain.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   seconds   les secondes sur la carte de l'heure (facultatif ; `false` par défaut)
//!   format    `24h` (par défaut) ou `12h`
//!   sound     la sonnerie (facultatif ; `true` par défaut)

mod sound;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone, Timelike};
use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];
/// Minuteurs proposés au menu : (id de l'élément, après `timer:`, minutes).
const PRESETS: [(&str, u64); 6] = [("1m", 1), ("5m", 5), ("10m", 10), ("15m", 15), ("30m", 30), ("1h", 60)];
/// Plus long minuteur accepté, en secondes.
const MAX_TIMER: u64 = 100 * 3600;
/// Durée de la sonnerie, en secondes ; après, la carte reste, en silence.
const RING_SECS: u64 = 60;
/// Temps entre deux coups de sonnerie, en millisecondes.
const BEEP_MS: u64 = 2000;
/// « Dans 5 min » : report d'une alarme qui sonne, en secondes.
const SNOOZE: u64 = 5 * 60;
/// Une alarme de tous les jours en retard de plus que ça (Pooka arrêté, ordinateur en veille) ne
/// sonne pas : elle attend le lendemain. En secondes.
const LATE: u64 = 10 * 60;

/// Où en est un minuteur ; les instants sont en millisecondes depuis 1970.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
enum TimerState {
    Running { end: u64 },
    Paused { left: u64 },
    Ringing { since: u64 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Timer {
    /// Le plus petit numéro libre : sa carte est `timer-<id>`.
    id: u64,
    /// Durée demandée, en secondes (« + 1 min » l'allonge).
    total: u64,
    state: TimerState,
}

/// Le chronomètre ; il existe tant que sa carte est ouverte. Durées en millisecondes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Stopwatch {
    /// Instant du dernier départ ; `None` : arrêté.
    started: Option<u64>,
    /// Temps compté avant ce départ.
    elapsed: u64,
    laps: u32,
    /// Temps total au dernier tour.
    lap_at: u64,
    last_lap: Option<u64>,
}

impl Stopwatch {
    fn total(&self, now: u64) -> u64 {
        self.elapsed + self.started.map_or(0, |s| now.saturating_sub(s))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Alarm {
    /// Le plus petit numéro libre : sa carte est `alarm-<id>`.
    id: u64,
    hour: u32,
    minute: u32,
    #[serde(default)]
    daily: bool,
    /// Prochaine sonnerie, en secondes depuis 1970.
    next: u64,
    /// Elle sonne, depuis cet instant (secondes).
    #[serde(default)]
    ringing: Option<u64>,
}

/// Ce que garde `state.json`.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct State {
    timers: Vec<Timer>,
    alarms: Vec<Alarm>,
    stopwatch: Option<Stopwatch>,
}

struct Settings {
    seconds: bool,
    twelve: bool,
    sound: bool,
}

impl Settings {
    fn from_json(value: &Value) -> Self {
        Self { seconds: value["seconds"].as_bool().unwrap_or(false), twelve: value["format"] == "12h", sound: value["sound"].as_bool().unwrap_or(true) }
    }
}

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

fn ms(now: &DateTime<Local>) -> u64 {
    now.timestamp_millis().max(0) as u64
}

/// Une heure du jour : « 14:32 », « 14:32:05 », ou « 2:32 PM » en 12 heures.
fn time_of_day(hour: u32, minute: u32, second: Option<u32>, twelve: bool) -> String {
    let seconds = second.map(|s| format!(":{s:02}")).unwrap_or_default();
    if twelve {
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02}{seconds} {half}", (hour + 11) % 12 + 1)
    } else {
        format!("{hour:02}:{minute:02}{seconds}")
    }
}

/// La date en toutes lettres : « jeudi 12 novembre 2026 ».
fn date_text(date: NaiveDate) -> String {
    let weekday = t!(&format!("weekday-{}", date.weekday().number_from_monday()));
    let month = t!(&format!("month-{}", date.month()));
    t!("clock-date", weekday = weekday, day = date.day(), month = month, year = date.year().to_string())
}

/// Un compte en chiffres : « 04:32 », « 1:04:32 ».
fn digits(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Le temps d'un chronomètre : à la seconde tant qu'il tourne, au dixième une fois arrêté.
fn elapsed_text(ms: u64, tenths: bool) -> String {
    if tenths {
        t!("stopwatch-tenths", time = digits(ms / 1000), tenths = (ms % 1000 / 100).to_string())
    } else {
        digits(ms / 1000)
    }
}

/// Une durée en mots : « 5 min », « 1 h 30 min », « 1 min 30 s ».
fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(t!("time-hours", n = h));
    }
    if m > 0 {
        parts.push(t!("time-minutes", n = m));
    }
    if s > 0 || parts.is_empty() {
        parts.push(t!("time-seconds", n = s));
    }
    parts.join(" ")
}

/// Durée tapée pour un minuteur, en secondes : « 5 » (minutes), « 1:30 », « 1:00:00 », « 90s »,
/// « 1h30 », « 2 min 30 »… `None` : illisible, nulle ou trop longue.
fn parse_duration(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let total = if text.contains(':') {
        let parts: Vec<u64> = text.split(':').map(|p| p.trim().parse().ok().filter(|n| *n <= 100_000)).collect::<Option<_>>()?;
        match parts[..] {
            [m, s] => m * 60 + s,
            [h, m, s] => h * 3600 + m * 60 + s,
            _ => return None,
        }
    } else {
        let mut total = 0;
        // Unité d'un nombre sans lettre : des minutes, puis ce qui suit l'unité d'avant (« 1h30 »).
        let mut bare = 60;
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let number = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let n: u64 = rest[..number].parse().ok().filter(|n| *n <= 100_000)?;
            rest = rest[number..].trim_start();
            let letters = rest.len() - rest.trim_start_matches(char::is_alphabetic).len();
            let unit = match &rest[..letters] {
                "" => bare,
                "h" => 3600,
                "m" | "mn" | "min" => 60,
                "s" | "sec" => 1,
                _ => return None,
            };
            total += n * unit;
            bare = if unit == 3600 { 60 } else { 1 };
            rest = rest[letters..].trim_start();
        }
        total
    };
    (1..=MAX_TIMER).contains(&total).then_some(total)
}

/// Heure tapée pour une alarme : « 7:30 », « 7h30 », « 19h », « 7 », « 0730 », « 7:30 pm ».
fn parse_time(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().to_lowercase();
    let (text, half) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
        (Some(rest), _) => (rest.trim_end(), Some(false)),
        (_, Some(rest)) => (rest.trim_end(), Some(true)),
        _ => (text.as_str(), None),
    };
    let number = |s: &str| s.trim().parse::<u32>().ok().filter(|_| s.trim().len() <= 2);
    let (hour, minute) = match text.split_once([':', 'h']) {
        Some((h, m)) if m.trim().is_empty() => (number(h)?, 0),
        Some((h, m)) => (number(h)?, number(m)?),
        // « 730 », « 0730 » : les deux derniers chiffres sont les minutes.
        None if text.len() >= 3 && text.is_char_boundary(text.len() - 2) => (number(&text[..text.len() - 2])?, number(&text[text.len() - 2..])?),
        None => (number(text)?, 0),
    };
    let hour = match half {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(pm) => hour % 12 + if pm { 12 } else { 0 },
    };
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// Prochaine fois qu'il sera `hour:minute`, après `after` : secondes depuis 1970. Une heure qui
/// n'existe pas ce jour-là (changement d'heure) est cherchée le lendemain.
fn next_at<Tz: TimeZone>(hour: u32, minute: u32, after: &DateTime<Tz>) -> u64 {
    let found = (0..3).find_map(|days| {
        let date = after.date_naive().checked_add_days(Days::new(days))?;
        let at = date.and_hms_opt(hour, minute, 0)?.and_local_timezone(after.timezone()).earliest()?;
        (at > *after).then(|| at.timestamp())
    });
    found.unwrap_or(after.timestamp() + 86_400).max(0) as u64
}

/// Le plus petit numéro que personne n'a.
fn free_id(used: impl Iterator<Item = u64>) -> u64 {
    let used: Vec<u64> = used.collect();
    (1..).find(|n| !used.contains(n)).unwrap_or(1)
}

fn action(id: &str, label: String) -> Value {
    json!({ "id": id, "label": label })
}

/// Comment une carte arrive : `event`, elle se montre un moment ; `open`, elle reste.
#[derive(Clone, Copy, Default)]
struct Flags {
    event: bool,
    open: bool,
}

const SHOW: Flags = Flags { event: true, open: false };
const OPEN: Flags = Flags { event: false, open: true };
const RING: Flags = Flags { event: true, open: true };

/// L'état du plugin, et ce qu'il a déjà dit à pooka. Il vit sur un seul fil, celui de `run`.
struct Clock {
    state: State,
    settings: Settings,
    state_file: Option<PathBuf>,
    /// Notifications à envoyer (`flush`) : (méthode, paramètres).
    out: Vec<(&'static str, Value)>,
    /// Cartes chez Pooka, par id, telles qu'envoyées.
    sent: HashMap<String, Value>,
    sent_menu: Option<Value>,
    /// Cartes à envoyer au prochain `sync` même inchangées, et comment.
    flags: HashMap<String, Flags>,
    /// Dernier coup de sonnerie (millisecondes).
    last_beep: u64,
}

impl Clock {
    fn new(state: State, settings: Settings, state_file: Option<PathBuf>) -> Self {
        Self { state, settings, state_file, out: Vec::new(), sent: HashMap::new(), sent_menu: None, flags: HashMap::new(), last_beep: 0 }
    }

    fn save(&self) {
        let Some(file) = &self.state_file else { return };
        let text = serde_json::to_string_pretty(&self.state).unwrap_or_default();
        if let Err(e) = std::fs::write(file, text) {
            eprintln!("{} : {e}", file.display());
        }
    }

    fn say(&mut self, text: String, emotion: &str) {
        self.out.push(("notifications/pooka/command", json!({ "kind": "say", "text": text, "emotion": emotion })));
    }

    fn time_text(&self, hour: u32, minute: u32) -> String {
        time_of_day(hour, minute, None, self.settings.twelve)
    }

    /// Retire une carte de chez Pooka : renvoyée ensuite, elle repart cachée (une alarme de tous
    /// les jours qu'on vient d'arrêter).
    fn forget(&mut self, id: &str) {
        if self.sent.remove(id).is_some() {
            self.out.push(("notifications/pooka/card", json!({ "card": { "id": id, "remove": true } })));
        }
    }

    // ---- Les cartes ----

    fn clock_card(&self, now: &DateTime<Local>) -> Value {
        let second = self.settings.seconds.then_some(now.second());
        json!({
            "id": "clock",
            "title": time_of_day(now.hour(), now.minute(), second, self.settings.twelve),
            "subtitle": date_text(now.date_naive()),
            "actions": [],
            "display": "always",
        })
    }

    fn timer_card(&self, timer: &Timer, now: u64) -> Value {
        let time = duration(timer.total);
        let mut card = json!({ "id": format!("timer-{}", timer.id), "display": "always" });
        match timer.state {
            TimerState::Running { end } => {
                card["title"] = digits(end.saturating_sub(now).div_ceil(1000)).into();
                card["subtitle"] = t!("timer-of", time = time).into();
                card["actions"] = json!([action("pause", t!("action-pause")), action("add", t!("action-add-minute")), action("cancel", t!("action-cancel"))]);
            }
            TimerState::Paused { left } => {
                card["title"] = digits(left.div_ceil(1000)).into();
                card["subtitle"] = t!("timer-paused", time = time).into();
                card["actions"] = json!([action("resume", t!("action-resume")), action("add", t!("action-add-minute")), action("cancel", t!("action-cancel"))]);
            }
            TimerState::Ringing { .. } => {
                card["title"] = t!("timer-done").into();
                card["subtitle"] = t!("timer-of", time = time).into();
                card["actions"] = json!([action("stop", t!("action-stop")), action("restart", t!("action-restart"))]);
                // Le × arrête la sonnerie, comme le bouton.
                card["menu"] = json!([action("close", t!("action-stop"))]);
            }
        }
        card
    }

    fn stopwatch_card(&self, watch: &Stopwatch, now: u64) -> Value {
        let total = watch.total(now);
        let running = watch.started.is_some();
        let mut card = json!({ "id": "stopwatch", "title": elapsed_text(total, !running), "display": "always" });
        if let Some(lap) = watch.last_lap {
            card["body"] = t!("stopwatch-lap", number = watch.laps, time = elapsed_text(lap, true)).into();
        }
        if running {
            card["subtitle"] = t!("stopwatch-title").into();
            card["actions"] = json!([action("pause", t!("action-pause")), action("lap", t!("action-lap"))]);
        } else {
            let mut actions = vec![action("start", if total > 0 { t!("action-resume") } else { t!("action-start") })];
            if total > 0 {
                actions.push(action("reset", t!("action-reset")));
            }
            card["subtitle"] = if total > 0 { t!("stopwatch-paused") } else { t!("stopwatch-title") }.into();
            card["actions"] = actions.into();
            // Arrêté, le × le range ; en marche, il ne fait que cacher la carte (le cœur).
            card["menu"] = json!([action("close", t!("action-close"))]);
        }
        card
    }

    fn alarm_card(&self, alarm: &Alarm, now: u64) -> Value {
        let mut card = json!({ "id": format!("alarm-{}", alarm.id), "title": self.time_text(alarm.hour, alarm.minute), "display": "events" });
        if alarm.ringing.is_some() {
            card["subtitle"] = t!("alarm-ringing").into();
            card["actions"] = json!([action("stop", t!("action-stop")), action("snooze", t!("action-snooze"))]);
            card["menu"] = json!([action("close", t!("action-stop"))]);
        } else {
            // À la minute supérieure : « dans 1 min » jusqu'au bout.
            let left = duration(alarm.next.saturating_sub(now / 1000).div_ceil(60) * 60);
            card["subtitle"] = if alarm.daily { t!("alarm-in-daily", time = left) } else { t!("alarm-in", time = left) }.into();
            card["actions"] = json!([action("delete", t!("action-delete"))]);
            card["menu"] = json!([action("repeat", if alarm.daily { t!("alarm-once") } else { t!("alarm-daily") })]);
        }
        card
    }

    fn cards(&self, now: &DateTime<Local>) -> Vec<Value> {
        let at = ms(now);
        let mut cards = vec![self.clock_card(now)];
        cards.extend(self.state.timers.iter().map(|t| self.timer_card(t, at)));
        cards.extend(self.state.stopwatch.iter().map(|w| self.stopwatch_card(w, at)));
        cards.extend(self.state.alarms.iter().map(|a| self.alarm_card(a, at)));
        cards
    }

    /// Sous-menu « Horloge » de l'avatar.
    fn menu(&self) -> Value {
        let mut timers: Vec<Value> = PRESETS.iter().map(|(id, minutes)| json!({ "id": format!("timer:{id}"), "label": duration(minutes * 60) })).collect();
        timers.push(json!({ "id": "timer:custom", "label": t!("menu-timer-custom") }));
        let mut alarms = vec![json!({ "id": "alarm:new", "label": t!("menu-alarm-new") })];
        alarms.extend(self.state.alarms.iter().map(|a| {
            let time = self.time_text(a.hour, a.minute);
            json!({ "id": format!("alarm:{}", a.id), "label": if a.daily { t!("menu-alarm-daily", time = time) } else { time } })
        }));
        json!({ "items": [{ "label": t!("menu-title"), "items": [
            { "id": "clock", "label": t!("menu-clock") },
            { "id": "stopwatch", "label": t!("menu-stopwatch") },
            { "label": t!("menu-timer"), "items": timers },
            { "label": t!("menu-alarm"), "items": alarms },
        ] }] })
    }

    /// Met Pooka à jour : les cartes qui ont changé (ou qu'on veut montrer), celles qui n'existent
    /// plus, et le menu.
    fn sync(&mut self, now: &DateTime<Local>) {
        let flags = std::mem::take(&mut self.flags);
        let cards = self.cards(now);
        let ids: Vec<String> = cards.iter().map(|c| c["id"].as_str().unwrap_or_default().to_string()).collect();
        let gone: Vec<String> = self.sent.keys().filter(|id| !ids.contains(id)).cloned().collect();
        for id in gone {
            self.forget(&id);
        }
        for (id, card) in ids.into_iter().zip(cards) {
            let flag = flags.get(&id).copied();
            if flag.is_none() && self.sent.get(&id) == Some(&card) {
                continue;
            }
            let flag = flag.unwrap_or_default();
            // Ce qui sonne passe même en « Ne pas déranger ».
            self.out.push(("notifications/pooka/card", json!({ "card": card, "event": flag.event, "open": flag.open, "urgent": flag.event && flag.open })));
            self.sent.insert(id, card);
        }
        let menu = self.menu();
        if self.sent_menu.as_ref() != Some(&menu) {
            self.out.push(("notifications/pooka/menu", menu.clone()));
            self.sent_menu = Some(menu);
        }
    }

    // ---- Ce qu'on lui demande ----

    fn start_timer(&mut self, seconds: u64, now: &DateTime<Local>) {
        let id = free_id(self.state.timers.iter().map(|t| t.id));
        self.state.timers.push(Timer { id, total: seconds, state: TimerState::Running { end: ms(now) + seconds * 1000 } });
        self.state.timers.sort_by_key(|t| t.id);
        self.flags.insert(format!("timer-{id}"), SHOW);
    }

    fn add_alarm(&mut self, hour: u32, minute: u32, now: &DateTime<Local>) {
        let id = free_id(self.state.alarms.iter().map(|a| a.id));
        self.state.alarms.push(Alarm { id, hour, minute, daily: false, next: next_at(hour, minute, now), ringing: None });
        self.state.alarms.sort_by_key(|a| a.id);
        self.flags.insert(format!("alarm-{id}"), SHOW);
    }

    /// Élément choisi dans le sous-menu « Horloge ». Faux : élément inconnu.
    fn choose(&mut self, item: &str, now: &DateTime<Local>) -> bool {
        match item.split_once(':') {
            None if item == "clock" => {
                self.flags.insert("clock".into(), OPEN);
            }
            None if item == "stopwatch" => {
                self.state.stopwatch.get_or_insert_with(Stopwatch::default);
                self.flags.insert("stopwatch".into(), OPEN);
            }
            Some(("timer", "custom")) => self.ask("timer", t!("timer-ask"), t!("timer-ask-help"), "5", t!("action-start")),
            Some(("alarm", "new")) => self.ask("alarm", t!("alarm-ask"), t!("alarm-ask-help"), "7:30", t!("action-add")),
            Some(("timer", preset)) => match PRESETS.iter().find(|(id, _)| *id == preset) {
                Some((_, minutes)) => self.start_timer(minutes * 60, now),
                None => return false,
            },
            Some(("alarm", id)) => match id.parse::<u64>().ok().filter(|id| self.state.alarms.iter().any(|a| a.id == *id)) {
                Some(id) => {
                    self.flags.insert(format!("alarm-{id}"), OPEN);
                }
                None => return false,
            },
            _ => return false,
        }
        self.save();
        true
    }

    /// Carte de saisie : la durée d'un minuteur, l'heure d'une alarme.
    fn ask(&mut self, id: &str, title: String, body: String, placeholder: &str, submit: String) {
        let field = json!({ "type": "text", "placeholder": placeholder });
        self.out.push(("notifications/pooka/input", json!({ "id": id, "title": title, "body": body, "field": field, "submit": submit, "focus": true })));
    }

    /// Réponse à une carte de saisie (`value` à `null` : fermée).
    fn input(&mut self, id: &str, value: &Value, now: &DateTime<Local>) {
        let Some(text) = value.as_str() else { return };
        match id {
            "timer" => match parse_duration(text) {
                Some(seconds) => self.start_timer(seconds, now),
                None => self.say(t!("timer-invalid"), "sad"),
            },
            "alarm" => match parse_time(text) {
                Some((hour, minute)) => self.add_alarm(hour, minute, now),
                None => self.say(t!("alarm-invalid"), "sad"),
            },
            _ => {}
        }
        self.save();
    }

    /// Bouton d'une carte (ou son ×, `close`). Faux : carte ou bouton inconnu.
    fn act(&mut self, card: &str, button: &str, now: &DateTime<Local>) -> bool {
        let at = ms(now);
        let number = |prefix: &str| card.strip_prefix(prefix).and_then(|n| n.parse::<u64>().ok());
        let done = if card == "stopwatch" {
            self.act_stopwatch(button, at)
        } else if let Some(id) = number("timer-") {
            self.act_timer(id, button, at)
        } else if let Some(id) = number("alarm-") {
            self.act_alarm(id, button, now)
        } else {
            false
        };
        if done {
            self.save();
        }
        done
    }

    fn act_stopwatch(&mut self, button: &str, now: u64) -> bool {
        let Some(watch) = self.state.stopwatch.as_mut() else { return false };
        match button {
            "start" => {
                watch.started.get_or_insert(now);
            }
            "pause" => {
                watch.elapsed = watch.total(now);
                watch.started = None;
            }
            "lap" => {
                let total = watch.total(now);
                watch.last_lap = Some(total - watch.lap_at);
                watch.lap_at = total;
                watch.laps += 1;
            }
            "reset" => *watch = Stopwatch::default(),
            "close" => self.state.stopwatch = None,
            _ => return false,
        }
        true
    }

    fn act_timer(&mut self, id: u64, button: &str, now: u64) -> bool {
        let Some(at) = self.state.timers.iter().position(|t| t.id == id) else { return false };
        let total = self.state.timers[at].total;
        let state = match (button, self.state.timers[at].state.clone()) {
            ("pause", TimerState::Running { end }) => TimerState::Paused { left: end.saturating_sub(now) },
            ("resume", TimerState::Paused { left }) => TimerState::Running { end: now + left },
            ("add", TimerState::Running { end }) => TimerState::Running { end: end + 60_000 },
            ("add", TimerState::Paused { left }) => TimerState::Paused { left: left + 60_000 },
            ("restart", _) => {
                // Elle sonnait, ouverte : elle repart comme une carte ordinaire.
                self.forget(&format!("timer-{id}"));
                TimerState::Running { end: now + total * 1000 }
            }
            ("cancel" | "stop" | "close", _) => {
                self.state.timers.remove(at);
                return true;
            }
            _ => return false,
        };
        let timer = &mut self.state.timers[at];
        timer.state = state;
        if button == "add" {
            timer.total += 60;
        }
        true
    }

    fn act_alarm(&mut self, id: u64, button: &str, now: &DateTime<Local>) -> bool {
        let Some(at) = self.state.alarms.iter().position(|a| a.id == id) else { return false };
        let alarm = &mut self.state.alarms[at];
        match (button, alarm.ringing.is_some()) {
            ("delete", _) => {
                self.state.alarms.remove(at);
                return true;
            }
            ("repeat", _) => {
                alarm.daily = !alarm.daily;
                return true;
            }
            ("stop" | "close", true) if !alarm.daily => {
                self.state.alarms.remove(at);
                return true;
            }
            ("stop" | "close", true) => alarm.next = next_at(alarm.hour, alarm.minute, now),
            ("snooze", true) => alarm.next = ms(now) / 1000 + SNOOZE,
            _ => return false,
        }
        // Elle se tait et attend sa prochaine heure, carte cachée.
        alarm.ringing = None;
        self.forget(&format!("alarm-{id}"));
        true
    }

    // ---- L'horloge ----

    /// Un tour : les minuteurs arrivés au bout et les alarmes à l'heure se mettent à sonner.
    fn tick(&mut self, now: &DateTime<Local>) {
        let at = ms(now);
        let mut said = Vec::new();
        for timer in &mut self.state.timers {
            if matches!(timer.state, TimerState::Running { end } if end <= at) {
                timer.state = TimerState::Ringing { since: at };
                self.flags.insert(format!("timer-{}", timer.id), RING);
                said.push(t!("timer-ended", time = duration(timer.total)));
            }
        }
        let twelve = self.settings.twelve;
        let mut moved = false;
        for alarm in &mut self.state.alarms {
            if alarm.ringing.is_some() || alarm.next > at / 1000 {
                continue;
            }
            if alarm.daily && at / 1000 - alarm.next > LATE {
                alarm.next = next_at(alarm.hour, alarm.minute, now);
                moved = true;
            } else {
                alarm.ringing = Some(at / 1000);
                self.flags.insert(format!("alarm-{}", alarm.id), RING);
                said.push(t!("alarm-say", time = time_of_day(alarm.hour, alarm.minute, None, twelve)));
            }
        }
        if moved || !said.is_empty() {
            self.save();
        }
        for text in said {
            self.say(text, "surprised");
        }
    }

    /// Quelque chose sonne encore (au plus `RING_SECS` après son début).
    fn ringing(&self, now: u64) -> bool {
        let recent = |since: u64| now.saturating_sub(since) < RING_SECS * 1000;
        self.state.timers.iter().any(|t| matches!(t.state, TimerState::Ringing { since } if recent(since))) || self.state.alarms.iter().any(|a| a.ringing.is_some_and(|s| recent(s * 1000)))
    }

    /// Un coup de sonnerie s'il en faut un.
    fn beep(&mut self, now: u64) {
        if self.settings.sound && self.ringing(now) && now.saturating_sub(self.last_beep) >= BEEP_MS {
            self.last_beep = now;
            sound::beep();
        }
    }

    /// Attente jusqu'au prochain tour : la seconde suivante tant qu'un compte tourne ou que ça
    /// sonne, sinon la minute suivante ; jamais après la fin d'un minuteur ou l'heure d'une alarme.
    fn wait(&self, now: u64) -> Duration {
        let counting = self.settings.seconds
            || self.ringing(now)
            || self.state.stopwatch.as_ref().is_some_and(|w| w.started.is_some())
            || self.state.timers.iter().any(|t| matches!(t.state, TimerState::Running { .. }));
        let step = if counting { 1000 } else { 60_000 };
        let ends = self.state.timers.iter().filter_map(|t| match t.state {
            TimerState::Running { end } => Some(end),
            _ => None,
        });
        let alarms = self.state.alarms.iter().filter(|a| a.ringing.is_none()).map(|a| a.next * 1000);
        let next = ends.chain(alarms).map(|at| at.saturating_sub(now)).fold(step - now % step, u64::min);
        // Un peu après l'instant visé : le tour le voit passé.
        Duration::from_millis(next + 5)
    }

    fn flush(&mut self) {
        for (method, params) in self.out.drain(..) {
            notify(method, params);
        }
    }
}

fn send_settings() {
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "seconds", "label": t!("setting-seconds"), "type": "bool", "default": false },
        { "key": "format", "label": t!("setting-format"), "type": "choice", "default": "24h", "options": [
            { "value": "24h", "label": t!("setting-format-24h") },
            { "value": "12h", "label": t!("setting-format-12h") },
        ] },
        { "key": "sound", "label": t!("setting-sound"), "type": "bool", "default": true, "help": t!("setting-sound-help") },
    ] }));
}

enum Msg {
    /// Élément choisi au menu.
    Menu(String),
    /// Bouton d'une carte.
    Action { card: String, action: String },
    /// Réponse à une carte de saisie.
    Input { id: String, value: Value },
    /// Pooka s'arrête.
    Quit,
}

/// Le fil de l'horloge : il reprend l'état gardé, puis suit les demandes et le temps qui passe
/// jusqu'à l'arrêt de pooka.
fn run(settings: Settings, state_file: Option<PathBuf>, messages: Receiver<Msg>) {
    let saved = state_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut clock = Clock::new(saved, settings, state_file);
    loop {
        let now = Local::now();
        clock.tick(&now);
        clock.sync(&now);
        clock.flush();
        clock.beep(ms(&now));
        let message = messages.recv_timeout(clock.wait(ms(&Local::now())));
        let now = Local::now();
        match message {
            Ok(Msg::Menu(item)) => {
                if !clock.choose(&item, &now) {
                    eprintln!("élément de menu inconnu : {item}");
                }
            }
            Ok(Msg::Action { card, action }) => {
                if !clock.act(&card, &action, &now) {
                    eprintln!("bouton sans effet : {action} sur {card}");
                }
            }
            Ok(Msg::Input { id, value }) => clock.input(&id, &value, &now),
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    send_settings();
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let settings = Settings::from_json(&settings);
    let state_file = std::env::var_os("POOKA_PLUGIN_DATA").map(|d| PathBuf::from(d).join("state.json"));
    let (clock, messages) = mpsc::channel();
    let running = std::thread::spawn(move || run(settings, state_file, messages));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-clock", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => {
                let text = json!({ "type": "string" });
                json!({ "tools": [
                    { "name": "pooka_menu", "description": "Choix dans le sous-menu « Horloge » : clock, stopwatch, timer:<durée>, timer:custom, alarm:new, alarm:<n>.",
                      "inputSchema": { "type": "object", "properties": { "item": text } } },
                    { "name": "pooka_action", "description": "Bouton d'une carte (timer-<n>, stopwatch, alarm-<n>).",
                      "inputSchema": { "type": "object", "properties": { "card": text, "action": text } } },
                    { "name": "pooka_input", "description": "Durée d'un minuteur (id timer) ou heure d'une alarme (id alarm).",
                      "inputSchema": { "type": "object", "properties": { "id": text, "value": {} } } },
                ] })
            }
            "tools/call" => {
                let args = &params["arguments"];
                let text = |key: &str| args[key].as_str().unwrap_or_default().to_string();
                // Le fil de l'horloge fait le travail : la réponse n'attend pas.
                let message = match params["name"].as_str().unwrap_or_default() {
                    "pooka_menu" => Some(Msg::Menu(text("item"))),
                    "pooka_action" => Some(Msg::Action { card: text("card"), action: text("action") }),
                    "pooka_input" => Some(Msg::Input { id: text("id"), value: args["value"].clone() }),
                    _ => None,
                };
                let known = message.is_some();
                if let Some(message) = message {
                    let _ = clock.send(message);
                }
                json!({ "content": [{ "type": "text", "text": if known { "Transmis à l'horloge." } else { "Outil inconnu." } }], "isError": !known })
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
    // Entrée fermée : Pooka s'est arrêté.
    let _ = clock.send(Msg::Quit);
    let _ = running.join();
}

#[cfg(test)]
mod tests;

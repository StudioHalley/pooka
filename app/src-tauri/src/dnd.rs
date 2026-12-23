//! « Ne pas déranger » : ce qui arrive de l'extérieur (ligne de commande, agents, plugins) ne surgit
//! plus, et une carte le résume à la fin.
//!
//! Le tri se fait aux deux portes d'entrée : `receive` (commandes) et `quiet_card` (cartes vivantes
//! des plugins). Ce que Pooka répond à l'utilisateur passe par `run_command` : jamais retenu.
//!
//! - Expressions, humeurs, déplacements : comme d'habitude ;
//! - bulles et cartes simples : gardées pour le résumé (pas d'événement `avatar.say` : la synthèse
//!   vocale se tait aussi) ;
//! - cartes vivantes et barres : mises à jour sans se montrer ; celles d'un agent, et celles qui
//!   restent affichées, se montrent à la fin (live.ts) ;
//! - question d'un agent (`ask`) : réponse vide tout de suite, comme une carte fermée ;
//! - un message `urgent`, et un plugin dont on vient de se servir (`RECENT`) : passent.
//!
//! Il est mis à la main (menu, `pooka-app dnd`), ou par une réunion (réglage `dnd_meetings`,
//! événements `meeting.start` / `meeting.end` d'un plugin). Seul ce qu'on a mis à la main survit à
//! un redémarrage (state.json) ; les messages retenus restent en mémoire.

use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pooka_i18n::t;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::{events, plugins, refresh_tray, run_command, saved, write_reply, Command};

/// Durée de « Pendant 1 heure », en secondes.
pub const HOUR: u64 = 3600;
/// Un plugin dont on s'est servi depuis moins longtemps répond sans être retenu.
pub const RECENT: Duration = Duration::from_secs(120);
/// Messages gardés pour le résumé, les plus anciens oubliés d'abord (mais comptés).
const KEEP: usize = 200;
/// Messages cités par le résumé, et leur longueur.
const QUOTED: usize = 5;
const QUOTE_LEN: usize = 90;
/// Rythme de la vérification de la fin de l'heure (juste aussi après une mise en veille).
const TICK: Duration = Duration::from_secs(5);

/// Ce que l'utilisateur a mis à la main.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Manual {
    #[default]
    Off,
    On,
    /// Jusqu'à cet instant, en secondes depuis 1970.
    Until(u64),
}

/// Message retenu. `key` : la carte vivante d'où il vient, qui ne compte qu'une fois.
#[derive(Debug, PartialEq)]
struct Missed {
    source: String,
    key: Option<String>,
    text: String,
}

/// L'état, sans rien de l'appli (voir les tests).
#[derive(Default)]
struct Core {
    manual: Manual,
    /// Plugin qui a signalé la réunion en cours.
    meeting: Option<String>,
    /// Arrêté à la main pendant la réunion : le mode ne revient pas avant la suivante.
    skipped: bool,
    /// Réglage `dnd_meetings`.
    meetings: bool,
    /// Réglage `agent_urgent`.
    agent_urgent: bool,
    missed: Vec<Missed>,
    /// Compte par source, dans l'ordre d'arrivée.
    counts: Vec<(String, usize)>,
}

impl Core {
    fn on(&self) -> bool {
        self.manual != Manual::Off || (self.meetings && self.meeting.is_some() && !self.skipped)
    }

    fn expire(&mut self, now: u64) {
        if matches!(self.manual, Manual::Until(end) if now >= end) {
            self.manual = Manual::Off;
        }
    }

    /// Arrêté par l'utilisateur, réunion comprise.
    fn stop(&mut self) {
        self.manual = Manual::Off;
        self.skipped = self.meeting.is_some();
    }

    fn miss(&mut self, source: &str, key: Option<String>, text: &str) {
        let text = short(text);
        if let Some(old) = self.missed.iter_mut().find(|m| key.is_some() && m.key == key && m.source == source) {
            old.text = text;
            return;
        }
        match self.counts.iter_mut().find(|(s, _)| s == source) {
            Some((_, n)) => *n += 1,
            None => self.counts.push((source.into(), 1)),
        }
        if self.missed.len() >= KEEP {
            self.missed.remove(0);
        }
        self.missed.push(Missed { source: source.into(), key, text });
    }

    /// Le résumé (titre, texte) de ce qui a été retenu, oublié ensuite ; `None` : rien.
    fn summary(&mut self) -> Option<(String, String)> {
        let (missed, counts) = (std::mem::take(&mut self.missed), std::mem::take(&mut self.counts));
        let total: usize = counts.iter().map(|(_, n)| n).sum();
        if total == 0 {
            return None;
        }
        let mut lines = vec![counts.iter().map(|(s, n)| format!("{s}\u{a0}({n})")).collect::<Vec<_>>().join(" · ")];
        lines.extend(missed.iter().skip(missed.len().saturating_sub(QUOTED)).map(|m| format!("• {}", m.text)));
        Some((t!("dnd-summary", count = total), lines.join("\n")))
    }
}

/// Le texte sur une ligne, coupé.
fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= QUOTE_LEN {
        return text;
    }
    text.chars().take(QUOTE_LEN - 1).collect::<String>() + "…"
}

/// Titre et texte d'une carte, pour le résumé.
fn title_and_body(title: &str, body: &str) -> String {
    [title.trim(), body.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" – ")
}

#[derive(Default)]
pub struct Dnd(Mutex<Core>);

/// D'où vient une commande, et si elle est urgente.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Origin {
    pub source: String,
    pub urgent: bool,
    /// Envoyée par la ligne de commande : un agent, dont l'urgence dépend du réglage.
    pub agent: bool,
}

impl Origin {
    /// Options placées avant la commande : `--urgent`, `--source=Nom` (pooka-mcp y met l'agent).
    pub fn of_args(args: &[String]) -> Self {
        let before = args.iter().take_while(|a| !super::COMMANDS.contains(&a.as_str()));
        let mut origin = Self { source: t!("dnd-source-cli"), urgent: false, agent: true };
        for a in before {
            if a == "--urgent" {
                origin.urgent = true;
            } else if let Some(name) = a.strip_prefix("--source=").map(str::trim).filter(|n| !n.is_empty()) {
                origin.source = name.chars().take(40).collect();
            }
        }
        origin
    }
}

/// Ce que demande la commande `dnd` : `on`, `off`, `toggle`, ou une durée (`60`, `60m`, `2h`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wanted {
    On,
    Off,
    Toggle,
    For(u64),
}

pub fn parse(state: &str) -> Option<Wanted> {
    match state {
        "on" => return Some(Wanted::On),
        "off" => return Some(Wanted::Off),
        "toggle" => return Some(Wanted::Toggle),
        _ => {}
    }
    let (number, unit) = match state.strip_suffix('h') {
        Some(hours) => (hours, HOUR),
        None => (state.strip_suffix('m').unwrap_or(state), 60),
    };
    let seconds = number.parse::<u64>().ok()?.checked_mul(unit)?;
    // Une semaine au plus : au-delà, c'est `on`.
    (1..=7 * 24 * HOUR).contains(&seconds).then_some(Wanted::For(seconds))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Ce qui a été mis à la main avant de quitter, et les réglages.
pub fn restore(meetings: bool, agent_urgent: bool) -> Dnd {
    let manual = match saved::get("dnd") {
        Value::Bool(true) => Manual::On,
        Value::Number(end) => end.as_u64().map_or(Manual::Off, Manual::Until),
        _ => Manual::Off,
    };
    let mut core = Core { manual, meetings, agent_urgent, ..Default::default() };
    core.expire(now());
    Dnd(Mutex::new(core))
}

impl Dnd {
    pub fn on(&self) -> bool {
        self.0.lock().unwrap().on()
    }

    /// Cases cochées du menu : jusqu'à l'arrêt, pendant une heure.
    pub fn checks(&self) -> (bool, bool) {
        let core = self.0.lock().unwrap();
        (core.manual == Manual::On, matches!(core.manual, Manual::Until(_)))
    }

    /// Vrai si la commande serait retenue : au lancement, elle doit alors passer par `receive`, pas
    /// directement par la page.
    pub fn holds(&self, cmd: &Command, origin: &Origin) -> bool {
        let core = self.0.lock().unwrap();
        core.on() && !(origin.urgent && (!origin.agent || core.agent_urgent)) && matches!(cmd, Command::Say { .. } | Command::Card { .. } | Command::Ask { .. } | Command::Progress { .. })
    }
}

/// Change l'état, puis dit ce qui en découle : le menu, la page (la lune), les plugins et les
/// scripts (`avatar.dnd`), et le résumé quand le mode s'arrête.
fn update<R: Runtime>(app: &AppHandle<R>, change: impl FnOnce(&mut Core)) {
    let state = app.state::<Dnd>();
    let (before, after, manual, on, summary) = {
        let mut core = state.0.lock().unwrap();
        let (before, was) = (core.manual, core.on());
        change(&mut core);
        core.expire(now());
        let on = core.on();
        let summary = if was && !on { core.summary() } else { None };
        (before, core.manual, core.manual, (was, on), summary)
    };
    if before != after {
        saved::set(
            "dnd",
            match manual {
                Manual::Off => Value::Null,
                Manual::On => true.into(),
                Manual::Until(end) => end.into(),
            },
        );
    }
    if before == after && on.0 == on.1 {
        return;
    }
    if on.0 == on.1 {
        return refresh_tray(app);
    }
    // La page d'abord : le menu du systray est plus long à refaire.
    let _ = app.emit("dnd", on.1);
    refresh_tray(app);
    events::publish(app, "pooka", "avatar.dnd", json!({ "on": on.1 }));
    if let Some((title, body)) = summary {
        let card = json!({ "id": "dnd", "title": title, "body": body, "full": true });
        super::cards::remember(app, "pooka", &card);
        let _ = app.emit("plugin_card", json!({ "plugin": "pooka", "card": card, "event": true, "open": true, "quiet": false }));
    }
}

/// Mis ou arrêté par l'utilisateur (menu, double-clic, ligne de commande, script).
pub fn set<R: Runtime>(app: &AppHandle<R>, wanted: Wanted) {
    update(app, |core| match wanted {
        Wanted::On => core.manual = Manual::On,
        Wanted::For(seconds) => core.manual = Manual::Until(now() + seconds),
        Wanted::Off => core.stop(),
        Wanted::Toggle if core.on() => core.stop(),
        Wanted::Toggle => core.manual = Manual::On,
    });
}

/// Élément du menu « Ne pas déranger » : un clic sur ce qui est déjà coché l'arrête.
pub fn choose<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let (always, hour) = app.state::<Dnd>().checks();
    let wanted = match id {
        "on" if !always => Wanted::On,
        "hour" if !hour => Wanted::For(HOUR),
        _ => Wanted::Off,
    };
    set(app, wanted);
}

/// Réglages relus.
pub fn configure<R: Runtime>(app: &AppHandle<R>, meetings: bool, agent_urgent: bool) {
    update(app, |core| (core.meetings, core.agent_urgent) = (meetings, agent_urgent));
}

/// Événement d'un plugin : une réunion commence ou finit.
pub fn context<R: Runtime>(app: &AppHandle<R>, plugin: &str, kind: &str) {
    match kind {
        "meeting.start" => update(app, |core| {
            core.meeting = Some(plugin.into());
            core.skipped = false;
        }),
        "meeting.end" => update(app, |core| (core.meeting, core.skipped) = (None, false)),
        _ => {}
    }
}

/// Plugin arrêté : il ne dira pas la fin de la réunion qu'il a signalée.
pub fn gone<R: Runtime>(app: &AppHandle<R>, plugin: &str) {
    update(app, |core| {
        if core.meeting.as_deref() == Some(plugin) {
            (core.meeting, core.skipped) = (None, false);
        }
    });
}

/// Surveille la fin de « Pendant 1 heure ».
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(TICK);
        update(&app, |_| {});
    });
}

/// Commande venue de l'extérieur : exécutée, ou retenue.
pub fn receive<R: Runtime>(app: &AppHandle<R>, cmd: Command, origin: &Origin) {
    let state = app.state::<Dnd>();
    if !state.holds(&cmd, origin) {
        return run_command(app, cmd);
    }
    let miss = |key: Option<String>, text: &str| state.0.lock().unwrap().miss(&origin.source, key, text);
    let answer = |reply: &Option<String>| {
        if let Some(Err(e)) = reply.as_ref().map(|r| write_reply(r, "")) {
            eprintln!("{e}");
        }
    };
    match &cmd {
        Command::Say { text, .. } => {
            if !text.trim().is_empty() {
                miss(None, text);
            }
        }
        // L'agent sait tout de suite qu'il n'aura pas de réponse, et demande autrement.
        Command::Ask { reply: reply @ Some(_), .. } => answer(reply),
        Command::Ask { title, body, .. } => miss(None, &title_and_body(title, body)),
        Command::Card { id: None, title, body, reply, .. } => {
            miss(None, &title_and_body(title.as_deref().unwrap_or_default(), body.as_deref().unwrap_or_default()));
            answer(reply);
        }
        // Carte vivante ou barre : la page la tient à jour sans la montrer.
        Command::Card { id: Some(id), title, body, remove, .. } => {
            let text = title_and_body(title.as_deref().unwrap_or_default(), body.as_deref().unwrap_or_default());
            let key = format!("card:{id}");
            // Une mise à jour sans titre (une étape cochée) garde le texte déjà noté, qui a le titre.
            let known = title.is_none() && state.0.lock().unwrap().missed.iter().any(|m| m.key.as_ref() == Some(&key));
            if !remove && !text.is_empty() && !known {
                miss(Some(key), &text);
            }
            let _ = app.emit("quiet_command", cmd.masked());
        }
        Command::Progress { id, title, text, state: progress, .. } => {
            if progress == "error" {
                miss(Some(format!("progress:{id}")), &title_and_body(title, text.as_deref().unwrap_or_default()));
            }
            let _ = app.emit("quiet_command", cmd.masked());
        }
        _ => {}
    }
}

/// Carte vivante d'un plugin (`params` de `notifications/pooka/card`) : vrai si elle ne doit pas se
/// montrer d'elle-même. Ce qu'elle annonçait va au résumé.
pub fn quiet_card<R: Runtime>(app: &AppHandle<R>, plugin: &str, params: &Value) -> bool {
    let flag = |key: &str| params[key].as_bool().unwrap_or(false);
    let state = app.state::<Dnd>();
    if flag("urgent") || !state.on() {
        return false;
    }
    let host = app.state::<std::sync::Arc<plugins::Host>>();
    let card = &params["card"];
    let progress = card["progress"].is_object();
    let announces = flag("event") || flag("open");
    if !(announces || progress) || host.recent(plugin) {
        return false;
    }
    let text = |key: &str| card[key].as_str().unwrap_or_default().to_string();
    let told = title_and_body(&text("title"), &text("body"));
    let removed = card["remove"].as_bool().unwrap_or(false);
    if !told.is_empty() && !removed && if progress { card["progress"]["state"] == "error" } else { announces } {
        let source = super::settings::plugin_label(plugin, &host.settings());
        state.0.lock().unwrap().miss(&source, Some(text("id")), &told);
    }
    true
}

/// Question d'un plugin (`notifications/pooka/input`) : vrai si elle ne doit pas se montrer, parce
/// que l'avatar est caché ou en « Ne pas déranger » (elle va alors au résumé).
pub fn quiet_input<R: Runtime>(app: &AppHandle<R>, plugin: &str, title: &str, body: &str, urgent: bool) -> bool {
    if !app.state::<super::Visible>().0.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    let state = app.state::<Dnd>();
    let host = app.state::<std::sync::Arc<plugins::Host>>();
    if urgent || !state.on() || host.recent(plugin) {
        return false;
    }
    let source = super::settings::plugin_label(plugin, &host.settings());
    state.0.lock().unwrap().miss(&source, None, &title_and_body(title, body));
    true
}

/// Pour la page, à son chargement.
#[tauri::command]
pub fn dnd(state: tauri::State<Dnd>) -> bool {
    state.on()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn durees() {
        assert_eq!([parse("on"), parse("off"), parse("toggle")], [Some(Wanted::On), Some(Wanted::Off), Some(Wanted::Toggle)]);
        assert_eq!([parse("45"), parse("45m"), parse("2h")], [Some(Wanted::For(2700)), Some(Wanted::For(2700)), Some(Wanted::For(7200))]);
        for wrong in ["", "0", "-5", "h", "demain", "9999h", "99999999999999999999"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn origine() {
        let o = Origin::of_args(&["pooka-app".into(), "--source=Claude Code".into(), "--urgent".into(), "say".into(), "--source=x".into()]);
        assert_eq!((o.source.as_str(), o.urgent, o.agent), ("Claude Code", true, true));
        // Après la commande, c'est du texte.
        assert!(!Origin::of_args(&args("pooka-app say --urgent")).urgent);
    }

    #[test]
    fn main_et_reunion() {
        let mut c = Core { meetings: true, ..Default::default() };
        assert!(!c.on());
        c.meeting = Some("contexte".into());
        assert!(c.on());
        // Mis à la main pendant la réunion : reste après elle.
        c.manual = Manual::On;
        c.meeting = None;
        assert!(c.on());
        c.stop();
        assert!(!c.on() && !c.skipped);
        // Arrêté pendant la réunion : ne revient pas avant la suivante.
        c.meeting = Some("contexte".into());
        c.stop();
        assert!(!c.on() && c.skipped);
        // Réglage coupé : une réunion ne change rien.
        let c = Core { meeting: Some("contexte".into()), ..Default::default() };
        assert!(!c.on());
    }

    #[test]
    fn une_heure() {
        let mut c = Core { manual: Manual::Until(1000), ..Default::default() };
        c.expire(999);
        assert!(c.on());
        c.expire(1000);
        assert_eq!((c.on(), c.manual), (false, Manual::Off));
    }

    #[test]
    fn resume() {
        pooka_i18n::init(crate::LOCALES, Some("fr"));
        let mut c = Core::default();
        assert_eq!(c.summary(), None);
        for i in 0..6 {
            c.miss("Claude Code", None, &format!("message\n {i}"));
        }
        // Une carte mise à jour ne compte qu'une fois, avec son dernier texte.
        c.miss("Maison", Some("light".into()), "Salon – allumé");
        c.miss("Maison", Some("light".into()), "Salon – éteint");
        let (title, body) = c.summary().unwrap();
        assert!(title.contains('7'), "{title}");
        assert_eq!(body, "Claude Code\u{a0}(6) · Maison\u{a0}(1)\n• message 2\n• message 3\n• message 4\n• message 5\n• Salon – éteint");
        assert_eq!(c.summary(), None, "dit une seule fois");
        // Les plus anciens sont oubliés, pas décomptés.
        (0..KEEP + 10).for_each(|i| c.miss("x", None, &i.to_string()));
        assert_eq!(c.missed.len(), KEEP);
        assert!(c.summary().unwrap().1.starts_with(&format!("x\u{a0}({})", KEEP + 10)));
    }

    #[test]
    fn retenue() {
        let say = Command::Say { text: "x".into(), emotion: None };
        let emote = Command::Emote { emotion: "joy".into(), seconds: 1.0 };
        let agent = |urgent| Origin { source: "a".into(), urgent, agent: true };
        let dnd = |manual, agent_urgent| Dnd(Mutex::new(Core { manual, agent_urgent, ..Default::default() }));
        assert!(!dnd(Manual::Off, true).holds(&say, &agent(false)));
        let on = dnd(Manual::On, true);
        assert!(on.holds(&say, &agent(false)) && !on.holds(&emote, &agent(false)) && !on.holds(&say, &agent(true)));
        // Urgence refusée aux agents, pas aux plugins (l'alarme de l'Horloge).
        let strict = dnd(Manual::On, false);
        assert!(strict.holds(&say, &agent(true)));
        assert!(!strict.holds(&say, &Origin { source: "p".into(), urgent: true, agent: false }));
    }
}

//! Essai Tauri de Pooka : avatar transparent, toujours au premier plan, qu'on traverse au clic
//! hors de ses pixels visibles.
//! - Rust : profil et avatar (config.yaml), position du curseur, clic à travers, systray, menu,
//!   commandes `say` et `emote` (voir `Command`) relayées à l'instance déjà lancée
//! - webview (`app/src`) : affichage, animation, regard, bulle, carte
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, Submenu};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewWindow};

#[macro_use]
mod relay;
mod cards;
mod chat;
mod dnd;
mod dragdrop;
mod events;
mod ffmpeg;
mod files;
mod gravity;
mod mcp_setup;
mod panel;
mod plugins;
mod query;
mod settings;
mod setup;
mod terminal;
mod update;
mod usermenu;
mod yamledit;

/// Personnage par défaut, intégré à l'exe (`FACES`).
const DEFAULT_PROFILE: &str = "pooka";
/// Son ancien nom (l'ancien personnage par défaut, jusqu'à la 0.1.21) : encore compris, comme alias de `DEFAULT_PROFILE`
/// (config.yaml, state.json, commande `profile` d'un agent).
const OLD_DEFAULT_PROFILE: &str = "default";
const DEFAULT_SIZE: f32 = 300.0;
/// Bornes du plus grand côté de l'avatar, en pixels CSS ; au plus aussi la zone de travail de son
/// écran (voir `resize_start`).
const MIN_SIZE: f32 = 48.0;
const MAX_SIZE: f32 = 800.0;
/// Place gardée de chaque côté de l'avatar, en pixels CSS, pour y poser la bulle, les cartes et le
/// menu : 360 de large pour une carte de 332 (style.css) et son écart avec l'avatar.
const AROUND: (f64, f64) = (360.0, 220.0);
/// Sous cette taille, la fenêtre ne rapetisse plus (960 × 680, tauri.conf.json) : redimensionner un
/// petit avatar ne la change pas.
const BASE_SIZE: f32 = 240.0;
const TRAY_ID: &str = "main";

macro_rules! faces {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../../../avatars/pooka/pooka_", $name, ".svg")))),*]
    };
}

/// Expressions de Pooka, le personnage intégré ; un dossier de variantes utilise les mêmes noms.
const FACES: &[(&str, &str)] = with_emotions!(faces);

/// Version paramétrique de Pooka (`write_rig` de avatars/avatar_gen.py) : la webview l'anime à partir
/// d'un état numérique (app/src/puppet/), au lieu de changer de variante.
const POOKA_RIG: &str = include_str!("../../../avatars/pooka/pooka_rig.svg");

/// Avatars livrés : les dossiers de `avatars/`, compilés dans l'exe par build.rs (`BUILTIN`).
mod builtin {
    include!(concat!(env!("OUT_DIR"), "/avatars.rs"));
}

/// Expression d'une variante d'après le nom de son fichier (`dragon_happy` → `happy`).
fn expression_of(stem: &str) -> Option<&'static str> {
    FACES.iter().map(|(n, _)| *n).find(|n| stem == *n || stem.ends_with(&format!("_{n}")))
}

/// Config de départ, écrite au premier lancement dans la langue de l'interface (voir
/// `write_starter_config`), l'anglaise pour une autre langue.
const STARTER_CONFIGS: &[(&str, &str)] = &[("fr", include_str!("../../locales/config.fr.yaml")), ("en", include_str!("../../locales/config.en.yaml"))];

/// Langues du cœur, de sa page et de pooka-mcp (voir `pooka_i18n` et LOCALES.md). La langue :
/// `language` de config.yaml, sinon celle du système ; les plugins la reçoivent dans `POOKA_LANG`.
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../../locales/fr.ftl")), ("en", include_str!("../../locales/en.ftl"))];

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Config {
    profiles: Option<BTreeMap<String, Option<Profile>>>,
    /// Plugins lancés par l'hôte de plugins (voir `plugins`).
    plugins: Option<Vec<plugins::Entry>>,
    /// Raccourci global qui ouvre le menu (voir `register_hotkey`).
    hotkey: Option<String>,
    /// Menu de l'utilisateur, « Raccourcis » en tête du menu de l'avatar (voir `usermenu`).
    menu: Option<Vec<usermenu::Item>>,
    /// Actions à soi pour les fichiers déposés sur l'avatar (voir `files`).
    files: Option<Vec<files::ConfigAction>>,
    /// Canal des mises à jour : `stable` (par défaut), `beta` ou `off` (voir `update`).
    updates: Option<String>,
    /// Langue de l'interface : `fr`, `en`… ; absente ou `auto` : celle du système.
    language: Option<String>,
    /// Le personnage bouge (respiration, saut, parties animées…) ; absente : oui.
    animations: Option<bool>,
    /// Mode gravité : il tombe, rebondit et se pose sur les fenêtres et la barre (voir `gravity`).
    gravity: Option<bool>,
    /// En mode gravité, il se promène, posé.
    walk: Option<bool>,
    /// En mode gravité, il se téléporte sur la fenêtre qui passe au premier plan.
    teleport: Option<bool>,
    /// Double-clic sur l'avatar : l'id d'un élément du menu (`plugin:pooka-plugin-ha:light.bureau`,
    /// `user:0`…, voir `double_click_menu`) ; absente ou `react` : la réaction habituelle.
    double_click: Option<String>,
    /// ffmpeg (l'exécutable ou son dossier), pour les plugins ; absent : celui du PATH (voir `ffmpeg`).
    ffmpeg: Option<String>,
    /// « Ne pas déranger » tout seul pendant les réunions (voir `dnd`) ; absente : non.
    dnd_meetings: Option<bool>,
    /// Un agent peut passer outre avec un message urgent ; absente : oui.
    agent_urgent: Option<bool>,
}

#[derive(Deserialize, Default, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Profile {
    /// Fichier SVG ou dossier de variantes ; `None` : Pooka intégré.
    svg: Option<PathBuf>,
    size: Option<f32>,
    follow: Option<bool>,
}

/// Avatar envoyé à la webview : source SVG de chaque expression disponible, et sa version
/// paramétrique s'il en a une (Pooka), que la webview montre à la place des variantes.
#[derive(Serialize, Clone)]
struct Avatar {
    profile: String,
    faces: BTreeMap<String, String>,
    rig: Option<String>,
    follow: bool,
    size: f32,
}

/// Commande de la ligne de commande, exécutée par la webview :
/// - `pooka-app say [-e émotion] texte…` : bulle, avec une émotion le temps de la bulle ;
/// - `pooka-app emote émotion [secondes]` : émotion seule (3 s par défaut ; 0 : jusqu'à la suivante,
///   `emote auto` rend l'animation automatique) ;
/// - `pooka-app ask [-e émotion] [--title t] [--body b] [--timeout s] choix…` : carte à boutons ;
///   écrit le choix sur la sortie standard (code 0), ou rien si on ferme la carte ou que le délai
///   expire (code 1). Voir `ask_and_wait`. Avec `--input type` (voir `Field`), une carte de saisie :
///   `--value v` (valeur actuelle), `--min`, `--max`, `--step`, `--placeholder`, `--submit`
///   (libellé du bouton qui valide), `--focus` (le clavier vient tout de suite à la carte) ; les
///   arguments restants sont les valeurs proposées par `choice`. Elle écrit la valeur saisie ;
/// - `pooka-app card [mêmes options] [--id id] [--check texte] [--check-done texte] [--remove]
///   [--reply fichier] [actions…]` : carte d'information, sans attendre de réponse (ses boutons la
///   ferment). Avec `--id`, c'est une carte vivante : un appel suivant avec le même `id` la met à
///   jour sur place, sans en ouvrir une autre ; `--title` et `--body` absents gardent leur texte,
///   `--check` ajoute une étape à cocher (ou `--check-done`, déjà cochée) et `--remove` retire la
///   carte. La carte reste alors jusqu'à `--remove` ou sa fermeture (le délai ne s'applique pas).
///   `--no-check` et `--no-actions` vident les étapes et les boutons. `--update` : une carte que
///   l'utilisateur a fermée le reste, sauf si on lui donne de nouveaux boutons.
///   Avec `--reply fichier`, le bouton cliqué y est écrit à la fermeture (rien sans choix), comme
///   la réponse d'`ask` : pooka-mcp s'en sert pour `card_result` ;
/// - `pooka-app move [position] [--screen n]` : déplace l'avatar (`top-left`, `top-right`,
///   `bottom-left`, `bottom-right`, `center`, `cursor` : juste au-dessus du curseur, ou `x,y` :
///   coin haut gauche de l'avatar, en pixels de l'écran). `--screen n` : l'écran visé, son numéro
///   dans `state` (celui de l'avatar par défaut ; `x,y` sont alors ceux de cet écran ; `cursor`
///   l'ignore). Exécutée par Rust, pas la webview ;
/// - `pooka-app state [--reply fichier]` : l'état de l'avatar en JSON (personnage, émotions qu'il
///   sait montrer, personnages disponibles, taille, position, écrans, visibilité), écrit sur la
///   sortie standard (voir `state_and_wait`), ou dans le fichier `--reply` pour pooka-mcp.
///   Exécutée par Rust, pas la webview ;
/// - `pooka-app show` / `pooka-app hide` : montre ou cache la fenêtre de l'avatar. Exécutées par
///   Rust, pas la webview ;
/// - `pooka-app character nom` : change de personnage, comme le menu « Personnage ». Exécutée par
///   Rust, pas la webview ;
/// - `pooka-app dnd on|off|toggle|60m|2h` : « Ne pas déranger » (voir `dnd`). Exécutée par Rust ;
/// - avant n'importe quelle commande, `--urgent` la montre même en « Ne pas déranger », et
///   `--source=Nom` dit qui parle, pour le résumé : `pooka-app --source=Sauvegarde --urgent say …` ;
/// - `pooka-app resize taille` : redimensionne l'avatar, `200` (plus grand côté, en pixels CSS) ou
///   `150%` (de la taille actuelle), dans les bornes de « Redimensionner », et retient la taille
///   pour ce personnage comme lui. Exécutée par Rust, pas la webview ;
/// - `pooka-app progress id valeur [--title t] [--text x] [--done | --error]` : barre de
///   progression (carte vivante compacte, voir live.ts), mise à jour à chaque appel avec le même
///   `id`. `valeur` : `0.42`, `42%`, `128/300`, ou `-` (indéterminée). `--done` la fait
///   disparaître peu après ; `--error` la garde jusqu'à ce qu'on la ferme ;
/// - `pooka-app mood [humeur] [nom=valeur…] [--talking | --quiet] [--seconds s]` : humeur de fond,
///   gardée jusqu'à la suivante (ou `s` secondes) ; une expression passagère (`emote`, `say -e`)
///   passe par-dessus, puis l'avatar y revient. `humeur` : une expression, ou `auto` pour rendre
///   l'animation automatique (et oublier valeurs et parole). `nom=valeur` : valeurs brutes de
///   l'avatar paramétrique (`relay::PARAMS`, bornées), par-dessus l'humeur ; ignorées par un
///   personnage en images. `--talking` : la bouche bouge comme s'il parlait, jusqu'à `--quiet`.
///   Ce qui n'est pas donné ne change pas.
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Command {
    Say { text: String, emotion: Option<String> },
    Emote { emotion: String, seconds: f64 },
    Ask {
        title: String,
        body: String,
        choices: Vec<String>,
        seconds: f64,
        emotion: Option<String>,
        reply: Option<String>,
        input: Option<Field>,
        submit: Option<String>,
        #[serde(default)]
        focus: bool,
    },
    /// Carte simple (`title` / `body` vides : chaîne vide), ou carte vivante quand `id` est donné :
    /// un appel suivant avec le même `id` la met à jour sur place. `None` : champ absent, gardé tel
    /// quel (titre, texte, étapes, boutons).
    Card {
        #[serde(default)]
        id: Option<String>,
        title: Option<String>,
        body: Option<String>,
        choices: Option<Vec<String>>,
        seconds: f64,
        emotion: Option<String>,
        #[serde(default)]
        checklist: Option<Vec<Step>>,
        /// Retire la carte `id`.
        #[serde(default)]
        remove: bool,
        /// Mise à jour : une carte fermée par l'utilisateur n'est pas rouverte (sauf nouveaux boutons).
        #[serde(default)]
        update: bool,
        /// Fichier où écrire le bouton cliqué (ou rien à la fermeture sans choix) : voir
        /// `relay::card_reply_path` et l'outil `card_result` de pooka-mcp.
        #[serde(default)]
        reply: Option<String>,
    },
    /// `screen` : l'écran visé, son numéro dans `state` (1, 2… ; la zone de travail de cet écran) ;
    /// sans lui, celui où se trouve l'avatar.
    Move {
        to: String,
        #[serde(default)]
        screen: Option<u32>,
    },
    /// L'état de l'avatar en JSON (`pooka-app state`), écrit dans `reply` (celui d'`ask`).
    State {
        #[serde(default)]
        reply: Option<String>,
    },
    /// Cache la fenêtre de l'avatar ; `Show` la remontre.
    Hide,
    Show,
    /// « Ne pas déranger » : `on`, `off`, `toggle`, ou une durée (`60m`, `2h`), voir `dnd`.
    Dnd { state: String },
    Resize { size: f32, relative: bool },
    /// Change de personnage (profil de config.yaml), comme le menu « Personnage ». Un nom
    /// inconnu laisse l'avatar tel quel (il dit l'erreur).
    Profile { name: String },
    Progress { id: String, title: String, text: Option<String>, value: Option<f64>, state: String },
    Mood {
        mood: Option<String>,
        talking: Option<bool>,
        #[serde(default)]
        values: Values,
        /// 0 : jusqu'à la suivante.
        #[serde(default)]
        seconds: f64,
        /// Plugin qui l'a envoyée, rempli par Pooka : son humeur part avec lui.
        #[serde(default, skip_deserializing)]
        from: Option<String>,
    },
}

/// Étape à cocher d'une carte vivante (`checklist`) : son texte, et la case déjà cochée.
#[derive(Serialize, Deserialize, Clone)]
struct Step {
    text: String,
    #[serde(default)]
    done: bool,
}

/// Valeurs brutes de `mood`, ramenées dans leurs bornes. Un nom absent de `relay::PARAMS` rend
/// la commande illisible (le journal du plugin le dit) : une faute de frappe ne passe pas
/// inaperçue. Un dictionnaire, équivalent d'un `Dictionary<string, double>`.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(try_from = "BTreeMap<String, f64>")]
struct Values(BTreeMap<String, f64>);

impl TryFrom<BTreeMap<String, f64>> for Values {
    type Error = String;

    fn try_from(map: BTreeMap<String, f64>) -> Result<Self, String> {
        map.into_iter()
            .map(|(name, value)| match relay::PARAMS.iter().find(|p| p.0 == name) {
                Some(&(_, min, max, _)) if value.is_finite() => Ok((name, value.clamp(min, max))),
                Some(_) => Err(format!("valeur non finie pour « {name} »")),
                None => Err(format!("valeur inconnue « {name} »")),
            })
            .collect::<Result<_, _>>()
            .map(Values)
    }
}

impl Command {
    /// Telle que la page la reçoit : sans la valeur d'un champ secret.
    fn masked(mut self) -> Self {
        if let Command::Ask { input: Some(field), .. } = &mut self {
            *field = std::mem::take(field).masked();
        }
        self
    }
}

/// Champ d'une carte de saisie (`ask --input`, ou carte de saisie d'un plugin) : `kind` parmi
/// `text`, `number`, `secret`, `choice` et `bool` (un autre vaut `text`). `value` : la valeur
/// actuelle, préremplie.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Field {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    value: Option<serde_json::Value>,
    /// `choice` : les valeurs proposées, en texte ou `{ value, label }`.
    #[serde(default)]
    options: Vec<serde_json::Value>,
    #[serde(default)]
    min: Option<f64>,
    #[serde(default)]
    max: Option<f64>,
    #[serde(default)]
    step: Option<f64>,
    #[serde(default)]
    placeholder: Option<String>,
    /// `secret` : une valeur existe déjà. Jamais montrée ; un champ laissé vide la garde.
    #[serde(default)]
    set: bool,
    /// Le champ peut rester vide (`number` répond alors `""`) : la valeur par défaut.
    #[serde(default)]
    optional: bool,
    /// `range` (deux curseurs, `value` : `[début, fin]`) : `time` montre des durées, en secondes.
    #[serde(default)]
    format: Option<String>,
}

impl Field {
    /// Un secret n'arrive jamais à la page : seulement le fait qu'il existe.
    fn masked(mut self) -> Self {
        if self.kind == "secret" {
            self.set |= self.value.take().is_some_and(|v| !v.is_null() && v != "");
        }
        self
    }
}

const ASK_SECONDS: f64 = 30.0;
/// Délai par défaut d'une carte de saisie : le temps de taper.
const INPUT_SECONDS: f64 = 120.0;
const COMMANDS: [&str; 13] = ["dnd", "say", "emote", "ask", "card", "move", "resize", "progress", "mood", "state", "show", "hide", "character"];

/// Taille de `resize` : en pixels (`200`) ou en pourcentage de la taille actuelle (`150%`, renvoie
/// `true`). `None` si illisible ou pas plus grande que zéro.
fn parse_size(raw: &str) -> Option<(f32, bool)> {
    let (number, relative) = raw.strip_suffix('%').map_or((raw, false), |pct| (pct, true));
    let size: f32 = number.trim().parse().ok()?;
    (size.is_finite() && size > 0.0).then_some((size, relative))
}

/// Valeur de `progress` : fraction (`0.42`), pourcentage (`42%`), compte (`128/300`, qui donne
/// aussi le texte « 128 / 300 ») ou `-` (indéterminée). `None` si illisible.
fn parse_progress(raw: &str) -> Option<(Option<f64>, Option<String>)> {
    if raw == "-" {
        return Some((None, None));
    }
    if let Some(pct) = raw.strip_suffix('%') {
        return Some((Some(pct.trim().parse::<f64>().ok()? / 100.0), None));
    }
    if let Some((done, total)) = raw.split_once('/') {
        let (done, total) = (done.trim(), total.trim());
        let (d, t) = (done.parse::<f64>().ok()?, total.parse::<f64>().ok()?);
        return Some((Some(if t > 0.0 { d / t } else { 0.0 }), Some(format!("{done} / {total}"))));
    }
    Some((Some(raw.parse().ok()?), None))
}

/// Lit la commande dans les arguments (le premier est l'exécutable, et `-p profil` peut précéder).
fn parse_command(args: &[String]) -> Option<Command> {
    let i = args.iter().position(|a| COMMANDS.contains(&a.as_str()))?;
    let rest = &args[i + 1..];
    match args[i].as_str() {
        "say" => {
            let (emotion, words) = match rest {
                [flag, e, words @ ..] if flag == "-e" || flag == "--emotion" => (Some(e.clone()), words),
                _ => (None, rest),
            };
            Some(Command::Say { text: words.join(" "), emotion })
        }
        "emote" => {
            let emotion = rest.first()?.clone();
            let seconds = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
            Some(Command::Emote { emotion, seconds })
        }
        "move" => {
            let (mut to, mut screen) = (None, None);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--screen" => screen = Some(it.next()?.parse().ok()?),
                    position if to.is_none() => to = Some(position.to_string()),
                    _ => return None,
                }
            }
            Some(Command::Move { to: to?, screen })
        }
        "state" => {
            let (mut reply, mut it) = (None, rest.iter());
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--reply" => reply = Some(it.next()?.clone()),
                    _ => return None,
                }
            }
            Some(Command::State { reply })
        }
        "show" => rest.is_empty().then_some(Command::Show),
        "hide" => rest.is_empty().then_some(Command::Hide),
        "dnd" => Some(Command::Dnd { state: rest.first().filter(|s| rest.len() == 1 && dnd::parse(s).is_some())?.clone() }),
        "character" => Some(Command::Profile { name: rest.first()?.clone() }),
        "resize" => parse_size(rest.first()?).map(|(size, relative)| Command::Resize { size, relative }),
        "progress" => {
            let mut it = rest.iter();
            let id = it.next()?.clone();
            let (value, mut text) = parse_progress(it.next()?)?;
            let (mut title, mut state) = (id.clone(), "running".to_string());
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--title" => title = it.next()?.clone(),
                    "--text" => text = Some(it.next()?.clone()),
                    "--done" => state = "done".into(),
                    "--error" => state = "error".into(),
                    _ => return None,
                }
            }
            Some(Command::Progress { id, title, text, value, state })
        }
        "mood" => {
            let (mut mood, mut talking, mut values, mut seconds) = (None, None, BTreeMap::new(), 0.0);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--talking" => talking = Some(true),
                    "--quiet" => talking = Some(false),
                    "--seconds" => seconds = it.next()?.parse().ok().filter(|s: &f64| s.is_finite() && *s >= 0.0)?,
                    pair if pair.contains('=') => {
                        let (name, value) = pair.split_once('=')?;
                        values.insert(name.trim().to_string(), value.trim().parse().ok()?);
                    }
                    name if mood.is_none() && !name.starts_with('-') => mood = Some(name.to_string()),
                    _ => return None,
                }
            }
            let values = Values::try_from(values).ok()?;
            Some(Command::Mood { mood, talking, values, seconds, from: None })
        }
        kind => {
            let (mut title, mut body, mut choices) = (None, None, Vec::new());
            let (mut seconds, mut emotion, mut reply) = (None, None, None);
            let (mut input, mut field, mut submit, mut focus) = (None, Field::default(), None, false);
            let (mut id, mut checklist, mut remove) = (None, None, false);
            let (mut update, mut no_actions) = (false, false);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--title" => title = Some(it.next()?.clone()),
                    "--body" => body = Some(it.next()?.clone()),
                    "--timeout" => seconds = Some(it.next()?.parse().ok()?),
                    "-e" | "--emotion" => emotion = Some(it.next()?.clone()),
                    "--reply" => reply = Some(it.next()?.clone()),
                    "--input" => input = Some(it.next()?.clone()),
                    "--value" => field.value = Some(it.next()?.clone().into()),
                    "--min" => field.min = Some(it.next()?.parse().ok()?),
                    "--max" => field.max = Some(it.next()?.parse().ok()?),
                    "--step" => field.step = Some(it.next()?.parse().ok()?),
                    "--placeholder" => field.placeholder = Some(it.next()?.clone()),
                    "--submit" => submit = Some(it.next()?.clone()),
                    "--focus" => focus = true,
                    // Carte vivante : `--check` est libre (`--step` est le pas d'un champ nombre).
                    "--id" => id = Some(it.next()?.clone()),
                    "--check" => checklist.get_or_insert_with(Vec::new).push(Step { text: it.next()?.clone(), done: false }),
                    "--check-done" => checklist.get_or_insert_with(Vec::new).push(Step { text: it.next()?.clone(), done: true }),
                    "--no-check" => checklist = Some(Vec::new()),
                    "--no-actions" => no_actions = true,
                    "--update" => update = true,
                    "--remove" => remove = true,
                    "--" => choices.extend(it.by_ref().cloned()),
                    _ => choices.push(a.clone()),
                }
            }
            if kind == "card" {
                let id = id.filter(|i| !i.trim().is_empty());
                if remove && id.is_none() {
                    return None;
                }
                // Sans `id`, carte simple : titre et texte vides par défaut, boutons comme avant.
                let (title, body) = match id {
                    Some(_) => (title, body),
                    None => (Some(title.unwrap_or_default()), Some(body.unwrap_or_default())),
                };
                // Avec `id`, des boutons non donnés gardent ceux de la carte.
                let choices = if id.is_some() && choices.is_empty() && !no_actions { None } else { Some(choices) };
                return Some(Command::Card { id, title, body, choices, seconds: seconds.unwrap_or(ASK_SECONDS), emotion, checklist, remove, update, reply });
            }
            let seconds = seconds.unwrap_or(if input.is_some() { INPUT_SECONDS } else { ASK_SECONDS });
            // Carte de saisie : les arguments restants sont les valeurs proposées (`choice`).
            let input = input.map(|kind| Field { kind, options: choices.drain(..).map(Into::into).collect(), ..field });
            if choices.is_empty() && input.is_none() {
                choices = vec![t!("yes"), t!("no")];
            }
            Some(Command::Ask { title: title.unwrap_or_default(), body: body.unwrap_or_default(), choices, seconds, emotion, reply, input, submit, focus })
        }
    }
}

/// `pooka-app ask …` lancé par l'appelant (sans `--reply`) : pose la question (relayée à l'avatar
/// par ce même exe), écrit le choix. Renvoie le code de sortie, ou `None` s'il ne s'agit pas d'une
/// question posée par l'appelant.
fn ask_and_wait(args: &[String]) -> Option<i32> {
    let Some(Command::Ask { seconds, reply: None, input, .. }) = parse_command(args) else { return None };
    let i = args.iter().position(|a| a == "ask")?;
    let exe = std::env::current_exe().ok()?;
    let answer = relay::ask_blocking(&exe, &args[1..i], &args[i + 1..], seconds);
    match if input.is_some() { answer.and_then(|a| relay::input_value(&a)) } else { answer } {
        Some(choice) => {
            println!("{choice}");
            Some(0)
        }
        None => Some(1),
    }
}

/// Écran sous le centre de la fenêtre, donc sous l'avatar, qui y est centré (voir style.css).
fn avatar_monitor<R: Runtime>(window: &WebviewWindow<R>) -> Option<tauri::Monitor> {
    let (p, size) = (window.outer_position().ok()?, window.outer_size().ok()?);
    let (x, y) = (p.x as f64 + size.width as f64 / 2.0, p.y as f64 + size.height as f64 / 2.0);
    window.monitor_from_point(x, y).ok().flatten().or_else(|| window.current_monitor().ok().flatten())
}

/// Zone de travail de l'écran de l'avatar (sans la barre des tâches), en pixels CSS relatifs à la
/// fenêtre : gauche, haut, droite, bas. La webview y garde la bulle, les cartes et le menu.
#[tauri::command]
fn work_area(window: WebviewWindow) -> Option<[f64; 4]> {
    let monitor = avatar_monitor(&window)?;
    let (p, k) = (window.inner_position().ok()?, window.scale_factor().ok()?);
    let a = monitor.work_area();
    let (left, top) = ((a.position.x - p.x) as f64 / k, (a.position.y - p.y) as f64 / k);
    Some([left, top, left + a.size.width as f64 / k, top + a.size.height as f64 / k])
}

/// Déplace l'avatar en glissant (environ 0,3 s) vers une position de `Command::Move`, dans la zone
/// de travail de l'écran visé (sans la barre des tâches) : celui de `screen` (numéro de `state`),
/// celui du curseur pour `cursor`, sinon celui de l'avatar. C'est l'avatar, centré dans la
/// fenêtre, qui va au coin : le reste de la fenêtre, transparent, déborde de l'écran.
fn move_avatar<R: Runtime>(window: &WebviewWindow<R>, to: &str, screen: Option<u32>) {
    let (Ok(size), Ok(from), Ok(k)) = (window.outer_size(), window.outer_position(), window.scale_factor()) else {
        return;
    };
    // `cursor` va là où est le curseur, quel que soit `screen`.
    let screen = if to == "cursor" { None } else { screen };
    let cursor = window.cursor_position().ok().filter(|_| to == "cursor");
    let monitors = window.available_monitors().unwrap_or_default();
    let monitor = match screen {
        Some(n) if n >= 1 => monitors.into_iter().nth((n - 1) as usize),
        Some(_) => None,
        None => match cursor {
            Some(c) => window.monitor_from_point(c.x, c.y).ok().flatten().or_else(|| avatar_monitor(window)),
            None => avatar_monitor(window),
        },
    };
    let Some(monitor) = monitor else { return };
    let area = monitor.work_area();
    let (ax, ay) = (area.position.x, area.position.y);
    let (aw, ah) = (area.size.width as i32, area.size.height as i32);
    let css = window.state::<Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size as f64);
    let scale = monitor.scale_factor();
    let (side, (ox, oy)) = landing((size.width, size.height), css, k, scale);
    let (w, h) = (side, side);
    // Garde une valeur dans [lo, hi] ; un écran plus petit que l'avatar le colle en haut à gauche.
    let fit = |v: i32, lo: i32, hi: i32| if hi <= lo { lo } else { v.clamp(lo, hi) };
    let avatar = match to {
        "top-left" => (ax, ay),
        "top-right" => (ax + aw - w, ay),
        "bottom-left" => (ax, ay + ah - h),
        "bottom-right" => (ax + aw - w, ay + ah - h),
        "center" => (ax + (aw - w) / 2, ay + (ah - h) / 2),
        // Juste au-dessus du curseur, centré sur lui, à quelques pixels (ou sous lui, s'il n'y a
        // pas la place au-dessus) ; l'avatar reste entier dans la zone de travail.
        "cursor" => match cursor {
            Some(c) => {
                let gap = (12.0 * scale).round() as i32;
                let x = fit(c.x.round() as i32 - w / 2, ax, ax + aw - w);
                let above = c.y.round() as i32 - h - gap;
                let y = if above >= ay { above } else { fit(c.y.round() as i32 + gap, ay, ay + ah - h) };
                (x, fit(y, ay, ay + ah - h))
            }
            None => return,
        },
        xy => match xy.split_once(',').map(|(x, y)| (x.trim().parse::<i32>(), y.trim().parse::<i32>())) {
            // Avec `--screen`, à partir du coin de cet écran (barre des tâches comprise).
            Some((Ok(x), Ok(y))) if screen.is_some() => (monitor.position().x + x, monitor.position().y + y),
            Some((Ok(x), Ok(y))) => (x, y),
            _ => return,
        },
    };
    let target = (avatar.0 - ox, avatar.1 - oy);
    let window = window.clone();
    std::thread::spawn(move || {
        const STEPS: i32 = 15;
        for i in 1..=STEPS {
            // Départ rapide, arrivée en douceur.
            let t = 1.0 - (1.0 - i as f64 / STEPS as f64).powi(3);
            let x = from.x + ((target.0 - from.x) as f64 * t).round() as i32;
            let y = from.y + ((target.1 - from.y) as f64 * t).round() as i32;
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
            std::thread::sleep(Duration::from_millis(20));
        }
        // Arrivé sur un écran d'une autre échelle, le système redimensionne la fenêtre et peut la
        // décaler : elle est replacée une fois le changement fait.
        if scale != k {
            std::thread::sleep(Duration::from_millis(100));
            let _ = window.set_position(tauri::PhysicalPosition::new(target.0, target.1));
        }
    });
}

/// Côté de l'avatar et sa place dans la fenêtre (il y est centré), en pixels de l'écran d'arrivée :
/// la fenêtre, de taille `window` à l'échelle `from`, y prendra l'échelle `to`.
fn landing(window: (u32, u32), css: f64, from: f64, to: f64) -> (i32, (i32, i32)) {
    let side = (css * to).round() as i32;
    let there = |v: u32| (v as f64 * to / from).round() as i32;
    (side, ((there(window.0) - side) / 2, (there(window.1) - side) / 2))
}

/// Délai d'attente de l'état de l'avatar (`pooka-app state`) : un lancement à froid prend une
/// seconde ou deux.
const STATE_SECONDS: f64 = 8.0;

/// `pooka-app state` lancé par l'appelant (sans `--reply`) : demande l'état à l'avatar (relayé par
/// ce même exe) et l'écrit sur la sortie standard. Renvoie le code de sortie, ou `None` si ce
/// n'est pas un `state` posé par l'appelant.
fn state_and_wait(args: &[String]) -> Option<i32> {
    if !matches!(parse_command(args), Some(Command::State { reply: None })) {
        return None;
    }
    let i = args.iter().position(|a| a == "state")?;
    let exe = std::env::current_exe().ok()?;
    match relay::state_blocking(&exe, &args[1..i], STATE_SECONDS) {
        Some(text) => {
            println!("{text}");
            Some(0)
        }
        None => {
            eprintln!("{}", t!("state-timeout"));
            Some(1)
        }
    }
}

/// Commande `move` : déplace l'avatar vers `to`, dans la zone de travail de l'écran visé.
fn move_command<R: Runtime>(app: &AppHandle<R>, to: &str, screen: Option<u32>) {
    if let Some(window) = app.get_webview_window("avatar") {
        move_avatar(&window, to, screen);
    }
}

/// Glisser de l'avatar en cours.
#[derive(Default)]
struct Drag(Arc<AtomicBool>);

/// Glisser de l'avatar, mené ici plutôt que par le glisser natif (`startDragging`) : celui de
/// Windows empêche le haut de la fenêtre de passer au-dessus de l'écran, et l'avatar, centré dans
/// une grande fenêtre transparente, ne pouvait pas monter jusqu'en haut. La fenêtre suit le
/// curseur ; l'avatar reste entier sur l'écran sous le curseur. Fin : `drag_end` (bouton relâché
/// dans la webview), ou bouton relâché (lu directement sous Windows et macOS).
#[tauri::command]
fn drag_start(window: WebviewWindow, drag: State<Drag>) {
    let on = drag.0.clone();
    if on.swap(true, Ordering::Relaxed) {
        return;
    }
    let (Ok(c0), Ok(p0)) = (window.cursor_position(), window.outer_position()) else {
        on.store(false, Ordering::Relaxed);
        return;
    };
    std::thread::spawn(move || {
        let mut last = (p0.x, p0.y);
        while on.load(Ordering::Relaxed) && platform::primary_button_down() {
            if let Ok(c) = window.cursor_position() {
                let pos = (p0.x + (c.x - c0.x).round() as i32, p0.y + (c.y - c0.y).round() as i32);
                let pos = keep_on_screen(&window, pos, (c.x, c.y));
                if pos != last {
                    last = pos;
                    let _ = window.set_position(tauri::PhysicalPosition::new(pos.0, pos.1));
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        on.store(false, Ordering::Relaxed);
        // La webview redevient traversable hors de l'avatar, même si le relâchement lui a échappé.
        let _ = window.emit("drag_end", ());
        if last != (p0.x, p0.y) {
            if let Some((x, y)) = avatar_place(&window) {
                events::publish(window.app_handle(), "pooka", "avatar.moved", serde_json::json!({ "x": x, "y": y }));
            }
        }
    });
}

/// Coin haut gauche de l'avatar (centré dans la fenêtre), en pixels de l'écran : la forme `x,y`
/// de `move`.
fn avatar_place<R: Runtime>(window: &WebviewWindow<R>) -> Option<(i32, i32)> {
    let (size, pos, k) = (window.outer_size().ok()?, window.outer_position().ok()?, window.scale_factor().ok()?);
    let side = window.state::<Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size as f64 * k).round() as i32;
    Some((pos.x + (size.width as i32 - side) / 2, pos.y + (size.height as i32 - side) / 2))
}

#[tauri::command]
fn drag_end(drag: State<Drag>) {
    drag.0.store(false, Ordering::Relaxed);
}

/// Position de la fenêtre corrigée pour que l'avatar, centré dedans, reste entier sur l'écran
/// sous le curseur (barre des tâches comprise).
fn keep_on_screen<R: Runtime>(window: &WebviewWindow<R>, (x, y): (i32, i32), (cx, cy): (f64, f64)) -> (i32, i32) {
    let (Ok(size), Ok(k), Ok(Some(monitor))) = (window.outer_size(), window.scale_factor(), window.monitor_from_point(cx, cy)) else {
        return (x, y);
    };
    let side = window.state::<Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size as f64 * k).round() as i32;
    let (ox, oy) = ((size.width as i32 - side) / 2, (size.height as i32 - side) / 2);
    let (mx, my) = (monitor.position().x, monitor.position().y);
    let (mw, mh) = (monitor.size().width as i32, monitor.size().height as i32);
    ((x + ox).clamp(mx, (mx + mw - side).max(mx)) - ox, (y + oy).clamp(my, (my + mh - side).max(my)) - oy)
}

/// Ajuste la fenêtre à la taille de l'avatar (`Loaded`) : la place autour (`AROUND`), sans
/// rapetisser sous `BASE_SIZE`, le même centre, et l'avatar entier sur son écran.
fn fit_window<R: Runtime>(window: &WebviewWindow<R>) {
    let size = window.state::<Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size);
    let (Ok(k), Ok(pos), Ok(old)) = (window.scale_factor(), window.outer_position(), window.outer_size()) else {
        return;
    };
    let side = size.max(BASE_SIZE) as f64;
    let wanted = tauri::LogicalSize::new(side + 2.0 * AROUND.0, side + 2.0 * AROUND.1).to_physical::<u32>(k);
    let new = if wanted == old {
        old
    } else {
        let _ = window.set_size(wanted);
        window.outer_size().unwrap_or(wanted)
    };
    // Demi-différence arrondie vers zéro : agrandir puis rapetisser d'autant ramène la fenêtre au
    // même endroit, sans dérive d'un demi-pixel à chaque cran.
    let half = |old: u32, new: u32| ((old as f64 - new as f64) / 2.0).trunc() as i32;
    let at = (pos.x + half(old.width, new.width), pos.y + half(old.height, new.height));
    let center = (pos.x as f64 + old.width as f64 / 2.0, pos.y as f64 + old.height as f64 / 2.0);
    let at = keep_on_screen(window, at, center);
    if at != (pos.x, pos.y) {
        let _ = window.set_position(tauri::PhysicalPosition::new(at.0, at.1));
    }
}

/// Nouvelle taille de l'avatar, bornée ; la fenêtre suit. Renvoie le personnage et sa taille.
fn resize_avatar<R: Runtime>(window: &WebviewWindow<R>, size: f32) -> Option<(String, f32)> {
    let resized = window.state::<Loaded>().0.lock().unwrap().as_mut().ok().map(|a| {
        a.size = size.clamp(MIN_SIZE, MAX_SIZE);
        (a.profile.clone(), a.size)
    });
    fit_window(window);
    resized
}

/// Début de « Redimensionner » : l'avatar prend le clavier (+, −, Entrée, Échap), s'il ne l'a pas
/// déjà (menu maison fermé par ce choix, voir `close_menu`), et la molette partout sous Windows.
/// Renvoie les bornes de la taille, la zone de travail de son écran comprise.
#[tauri::command]
fn resize_start(window: WebviewWindow, before: State<MenuFocus>) -> [f32; 2] {
    take_keyboard(&window, &before);
    let target = window.clone();
    platform::grab_wheel(move |delta| {
        let _ = target.emit("resize_wheel", delta);
    });
    size_limits(&window)
}

/// Bornes de la taille de l'avatar : `MIN_SIZE`, et `MAX_SIZE` au plus la zone de travail de son
/// écran.
fn size_limits<R: Runtime>(window: &WebviewWindow<R>) -> [f32; 2] {
    let k = window.scale_factor().unwrap_or(1.0);
    let max = avatar_monitor(window).map_or(MAX_SIZE, |m| {
        let area = m.work_area().size;
        MAX_SIZE.min((area.width.min(area.height) as f64 / k) as f32)
    });
    [MIN_SIZE, max]
}

/// Taille de l'avatar pendant « Redimensionner ».
#[tauri::command]
fn set_avatar_size(window: WebviewWindow, size: f32) {
    resize_avatar(&window, size);
}

/// Fin de « Redimensionner » : le clavier revient à l'appli d'avant. `size` : la taille gardée,
/// retenue pour ce personnage (`sizes` de state.json) ; `None` : rien à retenir (la page a remis
/// l'ancienne, ou un autre personnage est arrivé entre-temps).
#[tauri::command]
fn resize_end(window: WebviewWindow, before: State<MenuFocus>, size: Option<f32>) {
    platform::release_wheel();
    let _ = window.set_focusable(false);
    platform::restore(*before.0.lock().unwrap());
    keep_on_top(&window);
    if let Some((profile, size)) = size.and_then(|s| resize_avatar(&window, s)) {
        remember_size(&profile, size);
    }
}

/// Taille retenue pour ce personnage (`sizes` de state.json), reprise au lancement. En mode
/// gravité, une taille choisie ne dure que jusqu'au prochain chargement : rien n'est retenu.
fn remember_size(profile: &str, size: f32) {
    if gravity_on() {
        return;
    }
    let mut sizes = saved::get("sizes");
    if !sizes.is_object() {
        sizes = serde_json::Value::Object(Default::default());
    }
    sizes[profile] = (size.round() as u32).into();
    saved::set("sizes", sizes);
}

/// `resize` de la ligne de commande : la taille demandée (pixels, ou pourcentage de l'actuelle),
/// dans les bornes de « Redimensionner » et retenue comme par lui ; la page suit (`avatar_size`).
/// Le centre de l'avatar ne bouge pas, sauf pour qu'il reste entier sur l'écran.
fn resize_command<R: Runtime>(window: &WebviewWindow<R>, size: f32, relative: bool) {
    let Some(current) = window.state::<Loaded>().0.lock().unwrap().as_ref().ok().map(|a| a.size) else {
        return;
    };
    let [min, max] = size_limits(window);
    let wanted = if relative { current * size / 100.0 } else { size };
    if let Some((profile, size)) = resize_avatar(window, wanted.clamp(min, max).round()) {
        remember_size(&profile, size);
        let _ = window.emit("avatar_size", size);
    }
}

/// Exécute une commande reçue par l'instance : `move`, `resize`, `state`, `show`/`hide` et
/// `character` ici, le reste dans la webview.
fn run_command<R: Runtime>(app: &AppHandle<R>, cmd: Command) {
    match cmd {
        Command::Move { to, screen } => move_command(app, &to, screen),
        Command::Resize { size, relative } => {
            if let Some(window) = app.get_webview_window("avatar") {
                resize_command(&window, size, relative);
            }
        }
        Command::State { reply } => {
            if let Some(reply) = reply {
                if let Err(e) = write_reply(&reply, &state_json(app).to_string()) {
                    eprintln!("{e}");
                }
            }
        }
        Command::Show => set_visible(app, true),
        Command::Hide => set_visible(app, false),
        Command::Dnd { state } => {
            if let Some(wanted) = dnd::parse(&state) {
                dnd::set(app, wanted);
            }
        }
        Command::Profile { name } => switch_profile(app, &name),
        // Avatar caché : personne ne verrait la question. Réponse vide tout de suite, comme une
        // carte fermée, plutôt que de faire attendre l'appelant jusqu'au bout du délai.
        Command::Ask { reply: Some(reply), .. } if !app.state::<Visible>().0.load(Ordering::Relaxed) => {
            if let Err(e) = write_reply(&reply, "") {
                eprintln!("{e}");
            }
        }
        cmd => {
            // Une bulle est aussi un événement : un plugin (la synthèse vocale) peut la lire.
            if let Command::Say { text, emotion } = &cmd {
                events::publish(app, "pooka", "avatar.say", serde_json::json!({ "text": text, "emotion": emotion }));
            }
            let _ = app.emit("command", cmd.masked());
        }
    }
}

/// Avatar affiché (ou l'erreur de config, affichée par la webview). Change avec le menu
/// « Personnage ».
struct Loaded(Mutex<Result<Avatar, String>>);
/// Commande reçue au lancement, en attendant que la webview soit prête.
struct Pending(std::sync::Mutex<Option<Command>>);
/// Les yeux suivent la souris (case « Réglages › Suivre la souris »).
struct Follow(AtomicBool);
/// La fenêtre de l'avatar est montrée (`hide` la cache, `show` la remontre).
struct Visible(AtomicBool);

/// Personnage affiché (profil de config.yaml), même si son chargement a échoué.
struct Current(Mutex<String>);

/// Choix faits dans le menu, gardés d'un lancement à l'autre dans `state.json`, à côté de
/// config.yaml (qui, lui, reste au soin de l'utilisateur).
mod saved {
    use serde_json::Value;

    fn path() -> std::path::PathBuf {
        super::config_path().with_file_name("state.json")
    }

    fn read() -> Value {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn get(key: &str) -> Value {
        read()[key].clone()
    }

    pub fn set(key: &str, value: Value) {
        let mut state = read();
        if !state.is_object() {
            state = Value::Object(Default::default());
        }
        state[key] = value;
        let _ = std::fs::write(path(), format!("{state:#}
"));
    }
}

/// Même fichier que l'appli Win32 : `%APPDATA%\pooka\config.yaml`, `~/Library/Application Support/pooka/…`.
fn config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("pooka").join("config.yaml")
}

/// Premier lancement : sans config.yaml, Pooka en écrit un, commenté, où les plugins qui marchent
/// sans réglage sont actifs et les autres en exemple (`STARTER_CONFIGS`). Un fichier vide, lui,
/// reste tel quel.
fn write_starter_config() {
    let path = config_path();
    if path.exists() {
        return;
    }
    let language = pooka_i18n::language();
    let starter = |code: &str| STARTER_CONFIGS.iter().find(|(c, _)| *c == code).map(|(_, text)| *text);
    let text = starter(&language).or_else(|| starter("en")).unwrap_or_default();
    let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text));
    if let Err(e) = written {
        eprintln!("{}", t!("error-in", what = path.display().to_string(), error = e.to_string()));
    }
}

fn load_config() -> Result<Config, String> {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => serde_yaml::from_str(&text).map_err(|e| t!("error-in", what = path.display().to_string(), error = e.to_string())),
        _ => Ok(Config::default()),
    }
}

/// D'où viennent les variantes d'un personnage.
enum Source {
    /// Pooka, le personnage intégré : `pooka` (ou `default`), ou un profil sans `svg`.
    Pooka,
    /// Un avatar livré (`builtin`).
    Builtin(&'static [(&'static str, &'static str)]),
    /// `svg` d'un profil de config.yaml : un dossier de variantes, ou un seul fichier SVG.
    Svg(PathBuf),
}

/// Personnage `name` : un profil de config.yaml (il l'emporte sur un avatar livré du même nom),
/// sinon Pooka (`pooka`, ou son ancien nom `default`) ou un avatar livré.
fn find_profile(name: &str) -> Result<(Source, Profile), String> {
    let path = config_path();
    let cfg = load_config()?;
    // Pooka reprend le profil de son ancien nom (`default:` de la config de départ : taille, suivi
    // de la souris) s'il n'a pas le sien.
    let own = |n: &str| cfg.profiles.as_ref().and_then(|p| p.get(n));
    let key = if name == DEFAULT_PROFILE && own(name).is_none() { OLD_DEFAULT_PROFILE } else { name };
    if let Some(p) = own(key) {
        let mut profile = p.clone().unwrap_or_default();
        let source = match profile.svg.take() {
            Some(svg) => Source::Svg(path.parent().map_or(svg.clone(), |dir| dir.join(&svg))),
            None => Source::Pooka,
        };
        return Ok((source, profile));
    }
    if name == DEFAULT_PROFILE || name == OLD_DEFAULT_PROFILE {
        return Ok((Source::Pooka, Profile::default()));
    }
    match builtin::BUILTIN.iter().find(|(id, _)| *id == name) {
        Some((_, files)) => Ok((Source::Builtin(files), Profile::default())),
        None => Err(t!("profile-missing", name = name, path = path.display().to_string())),
    }
}

/// Variantes d'un personnage, nommées comme `FACES` ; un SVG seul est l'image au repos (fixe).
fn load_faces(source: &Source) -> Result<BTreeMap<String, String>, String> {
    let failed = |p: &Path, e: std::io::Error| t!("error-in", what = p.display().to_string(), error = e.to_string());
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| failed(p, e));
    let mut faces = BTreeMap::new();
    match source {
        Source::Pooka => faces.extend(FACES.iter().map(|(n, s)| (n.to_string(), s.to_string()))),
        Source::Builtin(files) => faces.extend(files.iter().filter_map(|(stem, svg)| expression_of(stem).map(|n| (n.to_string(), svg.to_string())))),
        Source::Svg(dir) if dir.is_dir() => {
            for entry in std::fs::read_dir(dir).map_err(|e| failed(dir, e))? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
                    continue;
                }
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if let Some(n) = expression_of(&stem) {
                    faces.insert(n.to_string(), read(&path)?);
                }
            }
        }
        Source::Svg(file) => {
            faces.insert("neutral".into(), read(file)?);
        }
    }
    if !faces.contains_key("neutral") {
        return Err(t!("profile-no-neutral"));
    }
    Ok(faces)
}

/// Version paramétrique du personnage (`<nom>_rig.svg`, voir avatars/README.md), s'il en a une :
/// l'avatar l'anime, et garde les variantes pour l'aperçu du menu et en repli.
fn load_rig(source: &Source) -> Option<String> {
    match source {
        Source::Pooka => Some(POOKA_RIG.to_string()),
        Source::Builtin(files) => files.iter().find(|(stem, _)| stem.ends_with("_rig")).map(|(_, svg)| svg.to_string()),
        Source::Svg(dir) if dir.is_dir() => std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("_rig")) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
            .and_then(|p| std::fs::read_to_string(p).ok()),
        Source::Svg(_) => None,
    }
}

/// Taille : celle choisie par « Redimensionner » (`sizes` de state.json), sinon `size` du profil ;
/// en mode gravité, toujours `gravity::SIZE`.
fn load_avatar_of(profile: &str) -> Result<Avatar, String> {
    let (source, p) = find_profile(profile)?;
    // L'ancien nom du personnage par défaut devient le nouveau (menu, state.json), sauf pour un
    // profil `default` qui montre autre chose (`svg`).
    let profile = if profile == OLD_DEFAULT_PROFILE && matches!(source, Source::Pooka) { DEFAULT_PROFILE } else { profile };
    let chosen = saved::get("sizes")[profile].as_f64().map(|s| s as f32);
    let size = if gravity_on() { gravity::SIZE } else { chosen.or(p.size).unwrap_or(DEFAULT_SIZE).clamp(MIN_SIZE, MAX_SIZE) };
    Ok(Avatar { profile: profile.to_string(), faces: load_faces(&source)?, rig: load_rig(&source), follow: p.follow.unwrap_or(true), size })
}

/// Mode gravité, d'après config.yaml.
fn gravity_on() -> bool {
    load_config().ok().and_then(|c| c.gravity).unwrap_or(false)
}

/// Le mode gravité vient de changer : le personnage reprend la taille qui va avec (sans changer de
/// personnage), et la boucle du mode suit.
fn gravity_changed<R: Runtime>(app: &AppHandle<R>, on: bool) {
    app.state::<Arc<gravity::Gravity>>().on.store(on, Ordering::Relaxed);
    let current = app.state::<Current>().0.lock().unwrap().clone();
    let Ok(size) = load_avatar_of(&current).map(|a| a.size) else { return };
    if let Some(window) = app.get_webview_window("avatar") {
        if resize_avatar(&window, size).is_some() {
            let _ = window.emit("avatar_size", size);
        }
    }
}

/// `-p profil` sur la ligne de commande.
fn profile_arg() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "-p" || a == "--profile").and_then(|i| args.get(i + 1).cloned())
}

/// Personnage au lancement : `-p`, sinon le dernier choisi dans le menu s'il se charge encore,
/// sinon Pooka.
fn initial_avatar() -> (String, Result<Avatar, String>) {
    if let Some(profile) = profile_arg() {
        let loaded = load_avatar_of(&profile);
        return (loaded.as_ref().map_or(profile, |a| a.profile.clone()), loaded);
    }
    if let Some(profile) = saved::get("profile").as_str() {
        if let Ok(avatar) = load_avatar_of(profile) {
            return (avatar.profile.clone(), Ok(avatar));
        }
    }
    (DEFAULT_PROFILE.to_string(), load_avatar_of(DEFAULT_PROFILE))
}

/// Personnages du menu « Personnage », `(id, libellé)` : Pooka, les avatars livrés (dans
/// l'ordre de leur nom traduit), puis les profils de config.yaml qui ne sont ni l'un ni l'autre.
fn characters() -> Vec<(String, String)> {
    let mut builtins: Vec<(String, String)> = builtin::BUILTIN.iter().map(|(id, _)| (id.to_string(), character_label(id))).collect();
    builtins.sort_by_key(|(_, label)| sort_key(label));
    let mut own: Vec<String> = load_config().ok().and_then(|c| c.profiles).map(|p| p.into_keys().collect()).unwrap_or_default();
    own.retain(|n| n != DEFAULT_PROFILE && n != OLD_DEFAULT_PROFILE && builtins.iter().all(|(id, _)| id != n));
    let mut list = vec![(DEFAULT_PROFILE.to_string(), character_label(DEFAULT_PROFILE))];
    list.extend(builtins);
    list.extend(own.into_iter().map(|n| (n.clone(), n)));
    list
}

/// Clé de tri d'un libellé de menu : sans casse ni accents (« Père Noël » avant « Pilote »).
fn sort_key(label: &str) -> String {
    label
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

/// Nom d'un personnage à l'écran : traduit pour Pooka et les avatars livrés
/// (`character-<id>`), sinon celui de son profil.
fn character_label(id: &str) -> String {
    if id == DEFAULT_PROFILE || builtin::BUILTIN.iter().any(|(b, _)| *b == id) {
        t!(&format!("character-{id}"))
    } else {
        id.to_string()
    }
}

/// Change de personnage à chaud (menu « Personnage ») et s'en souvient.
fn switch_profile<R: Runtime>(app: &AppHandle<R>, profile: &str) {
    match load_avatar_of(profile) {
        Ok(avatar) => {
            let profile = avatar.profile.clone();
            let profile = profile.as_str();
            app.state::<Follow>().0.store(avatar.follow, Ordering::Relaxed);
            *app.state::<Loaded>().0.lock().unwrap() = Ok(avatar.clone());
            *app.state::<Current>().0.lock().unwrap() = profile.to_string();
            saved::set("profile", profile.into());
            if let Some(window) = app.get_webview_window("avatar") {
                fit_window(&window);
            }
            let _ = app.emit("avatar", avatar);
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_tooltip(Some(format!("pooka – {}", character_label(profile))));
            }
            refresh_tray(app);
        }
        Err(e) => run_command(app, Command::Say { text: e, emotion: Some("sad".into()) }),
    }
}

#[tauri::command]
fn load_avatar(loaded: State<Loaded>) -> Result<Avatar, String> {
    loaded.0.lock().unwrap().clone()
}

/// Variante au repos d'un personnage, pour son aperçu dans le menu « Personnage ».
#[tauri::command]
fn preview_profile(profile: String) -> Result<String, String> {
    let (source, _) = find_profile(&profile)?;
    load_faces(&source)?.remove("neutral").ok_or_else(|| t!("profile-no-neutral"))
}

/// Langue de la page : son code, et les sources Fluent à consulter dans l'ordre (elle, puis
/// celles de repli). Envoyée de nouveau (`locale`) quand la langue change.
#[tauri::command]
fn locale() -> serde_json::Value {
    let language = pooka_i18n::language();
    serde_json::json!({ "language": language, "sources": pooka_i18n::chain(LOCALES, &language) })
}

/// Réglage `animations` de config.yaml, à l'ouverture de la page ; relu à chaud (événement
/// `animations`, voir `settings`). Un config.yaml illisible ne coupe rien.
#[tauri::command]
fn animations() -> bool {
    load_config().ok().and_then(|c| c.animations).unwrap_or(true)
}

/// Modes d'affichage choisis dans l'engrenage des cartes des plugins (voir live.ts), par
/// `plugin/carte` : `always`, `events` ou `hidden`.
#[tauri::command]
fn card_displays() -> serde_json::Value {
    Some(saved::get("card_display")).filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}))
}

#[tauri::command]
fn set_card_display(card: String, display: String) {
    if !matches!(display.as_str(), "always" | "events" | "hidden") {
        return;
    }
    let mut all = card_displays();
    all[card.as_str()] = display.into();
    saved::set("card_display", all);
}

/// Clic sur un bouton d'une carte de plugin, ou curseur relâché (`value`) : renvoyé au plugin.
#[tauri::command]
fn plugin_action(host: State<Arc<plugins::Host>>, plugin: String, card: String, action: String, value: Option<serde_json::Value>) {
    host.action(&plugin, &card, &action, value);
}

/// Ce qu'a fait un double-clic sur l'avatar (`avatar_gesture`), pour la page.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum GestureDone {
    /// Rien : la réaction habituelle de la page.
    None,
    /// Un élément du cœur (raccourci, expression…) : l'avatar fait un petit saut.
    Jump,
    /// Un élément de plugin : pas de saut. Le plugin montre lui-même ce qu'il fait, et il peut
    /// capturer l'écran tout de suite (l'avatar serait figé en plein saut sur la capture).
    Plugin,
}

/// Double-clic sur l'avatar, avec ces touches enfoncées. Sans touche, l'action choisie
/// (`double_click` de config.yaml), si elle est encore au menu (un plugin arrêté emporte ses
/// éléments) ; sinon un plugin qui a déclaré ce geste dans ses `hotkeys` (`Super+DoubleClick`…).
#[tauri::command]
fn avatar_gesture<R: Runtime>(app: AppHandle<R>, host: State<Arc<plugins::Host>>, ctrl: bool, alt: bool, shift: bool, meta: bool) -> GestureDone {
    let meta = meta || platform::win_key_down();
    events::publish(&app, "pooka", "avatar.dblclick", serde_json::json!({ "ctrl": ctrl, "alt": alt, "shift": shift, "meta": meta }));
    if !(ctrl || alt || shift || meta) {
        let chosen = load_config().ok().and_then(|c| c.double_click).filter(|id| id != DOUBLE_CLICK_REACT);
        if let Some(id) = chosen.filter(|id| action_ids(&menu_model(&app)).contains(id)) {
            // Un élément de plugin part comme un geste, pas comme un choix dans le menu : le
            // plugin sait alors qu'il n'a pas à attendre qu'un menu s'efface.
            if let Some((plugin, item)) = id.strip_prefix("plugin:").and_then(|rest| rest.split_once(':')) {
                host.gesture_menu(plugin, item);
                return GestureDone::Plugin;
            }
            on_menu(&app, &id);
            return GestureDone::Jump;
        }
    }
    if host.gesture(plugins::Gesture { ctrl, alt, shift, meta }) { GestureDone::Plugin } else { GestureDone::None }
}

/// Valeur de `double_click` pour la réaction habituelle (une expression, une phrase).
const DOUBLE_CLICK_REACT: &str = "react";

/// Un élément du menu peut-il servir au double-clic ? Ce qu'on lance (raccourcis, éléments des
/// plugins, « Fais-moi parler », une expression, le Journal), pas ce qui règle Pooka ou le ferme.
fn double_clickable(id: &str) -> bool {
    ["user:", "plugin:", "face:", "dnd:"].iter().any(|p| id.starts_with(p)) || matches!(id, "say" | "debug")
}

/// Ids des actions du menu qui peuvent servir au double-clic.
fn action_ids(menu: &[MenuEntry]) -> Vec<String> {
    menu.iter()
        .flat_map(|e| {
            let mut ids: Vec<String> = e.id.iter().filter(|id| e.children.is_empty() && double_clickable(id)).cloned().collect();
            ids.extend(action_ids(&e.children));
            ids
        })
        .collect()
}

/// Sous-menu « Double-clic » des Réglages : la réaction habituelle, puis les actions du menu, rangées
/// comme dans le menu (ids `dblclick:<id>`), celle qui est choisie cochée.
fn double_click_menu(menu: &[MenuEntry], chosen: &str) -> MenuEntry {
    fn walk(menu: &[MenuEntry], chosen: &str) -> Vec<MenuEntry> {
        menu.iter()
            .filter_map(|e| match &e.id {
                Some(id) if e.children.is_empty() => double_clickable(id).then(|| MenuEntry::check(format!("dblclick:{id}"), e.label.clone(), id == chosen)),
                _ => Some(walk(&e.children, chosen)).filter(|c| !c.is_empty()).map(|c| MenuEntry::submenu(e.label.clone(), c)),
            })
            .collect()
    }
    let mut items = vec![MenuEntry::check(format!("dblclick:{DOUBLE_CLICK_REACT}"), t!("double-click-react"), chosen == DOUBLE_CLICK_REACT)];
    items.extend(walk(menu, chosen));
    // Le libellé de l'action choisie, cherché dans tout le menu ; absente (plugin arrêté) : son id.
    fn label_of(menu: &[MenuEntry], chosen: &str) -> Option<String> {
        menu.iter().find_map(|e| if e.id.as_deref() == Some(chosen) { Some(e.label.clone()) } else { label_of(&e.children, chosen) })
    }
    let shown = if chosen == DOUBLE_CLICK_REACT { t!("double-click-react") } else { label_of(menu, chosen).unwrap_or_else(|| chosen.to_string()) };
    MenuEntry::submenu(t!("setting-value", label = t!("setting-double-click"), value = shown), items)
}

/// Garde l'action du double-clic dans config.yaml (la réaction habituelle : la clé est retirée).
fn set_double_click<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let result = if id == DOUBLE_CLICK_REACT {
        yamledit::edit(|text| yamledit::remove(text, yamledit::Block::Top, "double_click"))
    } else {
        yamledit::edit(|text| yamledit::set(text, yamledit::Block::Top, "double_click", &yamledit::scalar(id)))
    };
    match result {
        Ok(()) => refresh_tray(app),
        Err(e) => run_command(app, Command::Say { text: t!("setting-not-saved", label = t!("setting-double-click"), error = e), emotion: Some("sad".into()) }),
    }
}

/// Clic simple sur l'avatar (la page attend de savoir que ce n'est pas un double-clic), publié
/// pour les scripts et les plugins : il ne fait rien d'autre.
#[tauri::command]
fn avatar_click<R: Runtime>(app: AppHandle<R>, ctrl: bool, alt: bool, shift: bool, meta: bool) {
    let meta = meta || platform::win_key_down();
    events::publish(&app, "pooka", "avatar.click", serde_json::json!({ "ctrl": ctrl, "alt": alt, "shift": shift, "meta": meta }));
}

/// L'expression montrée a changé (la page ne dit ni les clignements ni les regards de côté, ni
/// l'aperçu du menu « Expression »).
#[tauri::command]
fn avatar_mood<R: Runtime>(app: AppHandle<R>, mood: String, previous: String) {
    events::publish(&app, "pooka", "avatar.mood", serde_json::json!({ "mood": mood, "previous": previous }));
}

/// Appui sur l'avatar (bouton gauche) : avec la touche Windows enfoncée, le menu Démarrer ne
/// s'ouvrira pas à son relâché (voir `platform::super_click`).
#[tauri::command]
fn avatar_press(meta: bool) {
    if meta || platform::win_key_down() {
        platform::super_click();
    }
}

/// Réponse à la carte de saisie d'un plugin (`None` : fermée sans réponse) : renvoyée au plugin,
/// ou au menu « Réglages » (plugin `pooka`).
#[tauri::command]
fn plugin_input<R: Runtime>(app: AppHandle<R>, host: State<Arc<plugins::Host>>, plugin: String, id: String, value: Option<serde_json::Value>) {
    if plugin == settings::CORE {
        settings::answer(&app, &id, value.unwrap_or_default());
    } else {
        host.input(&plugin, &id, value.unwrap_or_default());
    }
}

#[tauri::command]
fn take_pending(pending: State<Pending>) -> Option<Command> {
    pending.0.lock().ok()?.take().map(Command::masked)
}

/// Réponse à une carte `ask` : écrite dans son fichier de réponse (vide si la carte a été fermée).
/// Une carte de saisie y écrit `{"value": …}` (voir `relay::input_value`).
#[tauri::command]
fn answer(reply: String, choice: String, value: Option<serde_json::Value>) -> Result<(), String> {
    let text = match value {
        Some(value) => serde_json::json!({ "value": value }).to_string(),
        None => choice,
    };
    write_reply(&reply, &text)
}

/// Écrit un fichier de réponse (`--reply` d'`ask`, d'une carte à boutons ou de `state`). Seuls les
/// fichiers `pooka-ask-*` du dossier temporaire sont acceptés. Écrit à côté puis renomme :
/// l'appelant ne lit jamais une réponse à moitié écrite.
fn write_reply(reply: &str, text: &str) -> Result<(), String> {
    let path = PathBuf::from(reply);
    let name_ok = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(relay::REPLY_PREFIX));
    let dir_ok = match (path.parent().map(std::fs::canonicalize), std::fs::canonicalize(std::env::temp_dir())) {
        (Some(Ok(dir)), Ok(temp)) => dir == temp,
        _ => false,
    };
    if !name_ok || !dir_ok {
        return Err(t!("reply-refused", path = reply));
    }
    let partial = path.with_extension("part");
    std::fs::write(&partial, text).and_then(|_| std::fs::rename(&partial, &path)).map_err(|e| e.to_string())
}

/// Cache ou remontre la fenêtre de l'avatar (`hide`, `show`) ; au retour, elle repasse devant les
/// autres fenêtres comme au lancement. Caché, l'utilisateur le ramène par « Montrer l'avatar »
/// (systray), le raccourci du menu, ou en relançant Pooka.
fn set_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) {
    if app.state::<Visible>().0.swap(visible, Ordering::Relaxed) == visible {
        return;
    }
    if let Some(window) = app.get_webview_window("avatar") {
        if visible {
            let _ = window.show();
            keep_on_top(&window);
        } else {
            let _ = window.hide();
        }
    }
    refresh_tray(app);
}

/// État de l'avatar (`pooka-app state`, outil `get_state` de pooka-mcp) : personnage actif et
/// émotions qu'il sait montrer, personnages disponibles, taille, position, écrans, visibilité.
fn state_json<R: Runtime>(app: &AppHandle<R>) -> serde_json::Value {
    let loaded = app.state::<Loaded>().0.lock().unwrap().clone();
    let visible = app.state::<Visible>().0.load(Ordering::Relaxed);
    let mut out = serde_json::Map::new();
    match &loaded {
        Ok(av) => {
            // Une version paramétrique sait les 15 humeurs ; un personnage en images, celles de ses variantes.
            let emotions: Vec<&str> = if av.rig.is_some() { relay::EMOTIONS.to_vec() } else { av.faces.keys().map(String::as_str).collect() };
            out.insert("character".into(), serde_json::json!({ "id": av.profile, "label": character_label(&av.profile), "parametric": av.rig.is_some() }));
            out.insert("emotions".into(), serde_json::json!(emotions));
            out.insert("size".into(), serde_json::json!(av.size));
        }
        Err(e) => {
            out.insert("error".into(), serde_json::json!(e));
        }
    }
    out.insert("characters".into(), serde_json::json!(characters().into_iter().map(|(id, label)| serde_json::json!({ "id": id, "label": label })).collect::<Vec<_>>()));
    out.insert("visible".into(), serde_json::json!(visible));
    out.insert("do_not_disturb".into(), app.state::<dnd::Dnd>().on().into());
    if let Some(window) = app.get_webview_window("avatar") {
        // Position de l'avatar (son coin haut gauche, pixels de l'écran) : il est centré dans la
        // fenêtre, qui déborde autour de lui.
        let k = window.scale_factor().unwrap_or(1.0);
        if let (Ok(p), Ok(size)) = (window.outer_position(), window.outer_size()) {
            let side = loaded.as_ref().map_or(0.0, |a| a.size as f64 * k).round() as i32;
            let x = p.x + (size.width as i32 - side) / 2;
            let y = p.y + (size.height as i32 - side) / 2;
            out.insert("position".into(), serde_json::json!({ "x": x, "y": y }));
        }
        let id_of = |m: &tauri::Monitor| (m.position().x, m.position().y, m.size().width, m.size().height);
        let primary = window.primary_monitor().ok().flatten().map(|m| id_of(&m));
        let current = avatar_monitor(&window).map(|m| id_of(&m));
        let screens: Vec<serde_json::Value> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let a = m.work_area();
                serde_json::json!({
                    "index": i + 1,
                    "name": m.name().cloned().unwrap_or_default(),
                    "primary": primary == Some(id_of(m)),
                    "current": current == Some(id_of(m)),
                    "x": m.position().x, "y": m.position().y,
                    "width": m.size().width, "height": m.size().height,
                    "work_area": { "x": a.position.x, "y": a.position.y, "width": a.size.width, "height": a.size.height },
                    "scale": m.scale_factor(),
                })
            })
            .collect();
        out.insert("screens".into(), serde_json::json!(screens));
    }
    serde_json::Value::Object(out)
}

#[tauri::command]
fn set_click_through(window: WebviewWindow, ignore: bool) -> Result<(), String> {
    window.set_ignore_cursor_events(ignore).map_err(|e| e.to_string())
}

/// Remet l'avatar au-dessus des autres fenêtres : après un passage du clavier à l'avatar puis à une
/// autre fenêtre, Windows le laisse parfois derrière malgré son style « toujours au-dessus ». Sous
/// macOS, `set_always_on_top` le remet au niveau flottant : `platform::everywhere` le remonte.
pub(crate) fn keep_on_top<R: tauri::Runtime>(window: &WebviewWindow<R>) {
    let _ = window.set_always_on_top(false);
    let _ = window.set_always_on_top(true);
    platform::everywhere(window);
}

/// Fenêtre au premier plan quand l'avatar a pris le clavier (menu maison, « Redimensionner »,
/// carte de saisie), pour la lui rendre ensuite.
struct MenuFocus(Mutex<isize>);

/// Le clavier vient à l'avatar, s'il ne l'a pas déjà : on retient la fenêtre qui l'avait (pas
/// l'avatar lui-même, quand le menu s'ouvre pendant une saisie).
fn take_keyboard(window: &WebviewWindow, before: &MenuFocus) {
    if !platform::has_keyboard(window) {
        *before.0.lock().unwrap() = platform::foreground();
        let _ = window.set_focusable(true);
        platform::focus(window);
    }
}

/// Carte de saisie : le clavier vient à l'avatar le temps de la saisie (clic dans le champ, ou
/// carte qui répond à un choix de l'utilisateur).
#[tauri::command]
fn input_focus(window: WebviewWindow, before: State<MenuFocus>) {
    take_keyboard(&window, &before);
}

/// La page a perdu le focus pendant une saisie. Ce peut être la perte de focus du menu qui se
/// ferme, arrivée après que la carte a repris le clavier : on le garde alors. Sinon (clic dans
/// une autre fenêtre), l'avatar ne prend plus le clavier jusqu'au prochain clic dans le champ.
/// Renvoie vrai si l'avatar a encore le clavier.
#[tauri::command]
fn input_blur(window: WebviewWindow) -> bool {
    let kept = platform::has_keyboard(&window);
    if !kept {
        let _ = window.set_focusable(false);
        keep_on_top(&window);
    }
    kept
}

/// Fin de la saisie : le clavier revient à la fenêtre d'avant, si l'avatar l'a encore ; un clic
/// ailleurs l'a déjà donné à une autre.
#[tauri::command]
fn input_end(window: WebviewWindow, before: State<MenuFocus>) {
    let kept = platform::has_keyboard(&window);
    let _ = window.set_focusable(false);
    if kept {
        platform::restore(*before.0.lock().unwrap());
    }
    keep_on_top(&window);
}

/// Ouverture du menu maison (clic droit) : sa description, et le focus clavier pour le filtre.
#[tauri::command]
fn open_menu(window: WebviewWindow, before: State<MenuFocus>) -> Vec<MenuEntry> {
    menu_opening(&window, &before);
    menu_model(window.app_handle())
}

/// Ouverture du même menu pour des fichiers déposés : leurs actions (voir `files`).
#[tauri::command]
fn open_drop_menu(window: WebviewWindow, before: State<MenuFocus>, dropped: State<files::Dropped>) -> files::DropMenu {
    menu_opening(&window, &before);
    files::menu(&dropped)
}

/// Le menu prend le clavier (pour son filtre), et la molette partout.
fn menu_opening(window: &WebviewWindow, before: &MenuFocus) {
    take_keyboard(window, before);
    let target = window.clone();
    platform::grab_wheel(move |delta| {
        let _ = target.emit("menu_wheel", delta);
    });
}

/// Fermeture du menu maison : le focus revient à l'appli d'avant, puis l'élément choisi s'exécute.
#[tauri::command]
fn close_menu(window: WebviewWindow, before: State<MenuFocus>, id: Option<String>) {
    platform::release_wheel();
    // « Redimensionner » garde le clavier ; il le rendra lui-même (`resize_end`).
    if id.as_deref() != Some("resize") {
        let _ = window.set_focusable(false);
        platform::restore(*before.0.lock().unwrap());
        keep_on_top(&window);
    }
    if let Some(id) = id {
        on_menu(window.app_handle(), &id);
    }
}

/// Les seuls bouts propres à un OS (Windows, macOS) ; ailleurs, ils ne font rien.
mod platform {
    /// Fenêtre au premier plan, pour la lui rendre après le menu contextuel.
    #[cfg(windows)]
    pub fn foreground() -> isize {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
    }

    #[cfg(windows)]
    pub fn restore(window: isize) {
        if window != 0 {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(window as _) };
        }
    }

    /// macOS : l'appli au premier plan, par son numéro de processus.
    #[cfg(target_os = "macos")]
    pub fn foreground() -> isize {
        objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier() as isize)
    }

    #[cfg(target_os = "macos")]
    pub fn restore(pid: isize) {
        use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
        if pid <= 0 || pid == std::process::id() as isize {
            return;
        }
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
            #[allow(deprecated)]
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn foreground() -> isize {
        0
    }

    /// La fenêtre a le clavier, lu à la source : l'état de tao (`is_focused`) ne suit qu'au
    /// message suivant, et un clavier rendu juste avant (fermeture du menu) y paraît encore.
    #[cfg(windows)]
    pub fn has_keyboard<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> bool {
        window.hwnd().is_ok_and(|hwnd| hwnd.0 as isize == foreground())
    }

    #[cfg(not(windows))]
    pub fn has_keyboard<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> bool {
        window.is_focused().unwrap_or(false)
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn restore(_window: isize) {}

    /// macOS ramène sous la barre des menus une fenêtre qui monte trop haut (`constrainFrameRect`),
    /// même sans bordure : l'avatar, centré dans une grande fenêtre transparente, ne pourrait pas
    /// aller en haut de l'écran. La classe des fenêtres de tao reçoit sa propre
    /// `constrainFrameRect:toScreen:` : le cadre demandé est gardé pour une fenêtre sans barre de
    /// titre (l'avatar), les autres (terminal, Journal) gardent celle d'AppKit. Pas de sous-classe :
    /// tao appelle `super` d'après `[self superclass]`, qui tournerait en rond.
    #[cfg(target_os = "macos")]
    pub fn free_position<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
        use objc2::{ffi, msg_send, sel};
        use objc2_foundation::NSRect;

        type Constrain = unsafe extern "C-unwind" fn(&AnyObject, Sel, NSRect, *mut AnyObject) -> NSRect;
        /// `constrainFrameRect:toScreen:` d'AppKit (NSWindow).
        static APPKIT: std::sync::OnceLock<Constrain> = std::sync::OnceLock::new();

        unsafe extern "C-unwind" fn constrain(this: &AnyObject, cmd: Sel, frame: NSRect, screen: *mut AnyObject) -> NSRect {
            const TITLED: usize = 1;
            let mask: usize = msg_send![this, styleMask];
            match APPKIT.get() {
                Some(appkit) if mask & TITLED != 0 => appkit(this, cmd, frame, screen),
                _ => frame,
            }
        }

        let Ok(ns_window) = window.ns_window() else { return };
        let sel = sel!(constrainFrameRect:toScreen:);
        unsafe {
            let class: &AnyClass = (*ns_window.cast::<AnyObject>()).class();
            let Some(appkit) = AnyClass::get(c"NSWindow").and_then(|c| c.instance_method(sel)) else { return };
            let Some(original) = ffi::method_getImplementation(appkit) else { return };
            let _ = APPKIT.set(std::mem::transmute::<Imp, Constrain>(original));
            let types = ffi::method_getTypeEncoding(appkit);
            let ours: Imp = std::mem::transmute::<Constrain, Imp>(constrain);
            ffi::class_addMethod(class as *const AnyClass as *mut AnyClass, sel, ours, types);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn free_position<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

    /// macOS : l'avatar sur tous les bureaux et par-dessus les applis en plein écran. Une fenêtre
    /// ordinaire (`NSWindow`) n'entre pas dans l'espace d'une autre appli en plein écran, quels que
    /// soient son niveau et ses réglages : seul un panneau non activant le peut (comme Spotlight).
    /// La fenêtre de l'avatar change donc de classe une fois, pour `PookaAvatarPanel`, sous-classe
    /// de `NSPanel` (pas de celle de tao, dont `sendEvent:` appelle `super` d'après
    /// `[self superclass]` et tournerait en rond) :
    /// - la variable `focusable` de la classe de tao, que son `set_focusable` écrit, et
    ///   `canBecomeKeyWindow` qui la lit comme chez tao : le filtre du menu maison peut prendre le
    ///   clavier, sans activer l'appli (`NonactivatingPanel`). Sans elle, `set_focusable` plante ;
    /// - `constrainFrameRect:toScreen:` garde le cadre demandé (voir `free_position`) ;
    /// - affichée seulement ici, la première fois (créée cachée : voir plus bas) ;
    /// - remise devant à chaque changement d'espace (`pookaSpaceChanged:`) ;
    /// - pas cachée quand l'appli passe en arrière-plan (`hidesOnDeactivate`, vrai par défaut pour
    ///   un panneau).
    /// Puis `CanJoinAllSpaces` (tous les bureaux), `FullScreenAuxiliary` (plein écran),
    /// `Stationary` (immobile pendant Mission Control), `IgnoresCycle` (hors de Cmd+`), et le
    /// niveau de la barre d'état. Rappelée après chaque `set_always_on_top`, qui remet le niveau
    /// flottant.
    #[cfg(target_os = "macos")]
    pub fn everywhere<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
        use objc2::{ffi, msg_send, sel};
        use objc2_foundation::NSRect;

        const CAN_JOIN_ALL_SPACES: usize = 1 << 0;
        const STATIONARY: usize = 1 << 4;
        const IGNORES_CYCLE: usize = 1 << 6;
        const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
        const NONACTIVATING_PANEL: usize = 1 << 7;
        /// `NSStatusWindowLevel`.
        const STATUS: isize = 25;

        extern "C-unwind" fn focusable(this: &AnyObject, _: Sel) -> Bool {
            match this.class().instance_variable(c"focusable") {
                Some(ivar) => unsafe { *ivar.load::<Bool>(this) },
                None => Bool::NO,
            }
        }
        extern "C-unwind" fn no(_: &AnyObject, _: Sel) -> Bool {
            Bool::NO
        }
        extern "C-unwind" fn keep(_: &AnyObject, _: Sel, frame: NSRect, _: *mut AnyObject) -> NSRect {
            frame
        }
        extern "C-unwind" fn space_changed(this: &AnyObject, _: Sel, _: *mut AnyObject) {
            // Pas une fenêtre cachée (terminal fermé) : elle réapparaîtrait. `isVisible` reste
            // vrai pour une fenêtre affichée sur un autre espace.
            let visible: bool = unsafe { msg_send![this, isVisible] };
            if visible {
                let _: () = unsafe { msg_send![this, orderFrontRegardless] };
            }
        }
        static PANEL: std::sync::OnceLock<Option<&'static AnyClass>> = std::sync::OnceLock::new();
        let panel = PANEL.get_or_init(|| {
            let (window, panel) = (AnyClass::get(c"NSWindow")?, AnyClass::get(c"NSPanel")?);
            // L'objet garde la taille d'une fenêtre de tao : un panneau plus grand déborderait.
            if panel.instance_size() != window.instance_size() {
                return None;
            }
            let mut builder = ClassBuilder::new(c"PookaAvatarPanel", panel)?;
            builder.add_ivar::<Bool>(c"focusable");
            unsafe {
                builder.add_method(sel!(canBecomeKeyWindow), focusable as extern "C-unwind" fn(_, _) -> _);
                builder.add_method(sel!(canBecomeMainWindow), no as extern "C-unwind" fn(_, _) -> _);
                builder.add_method(sel!(constrainFrameRect:toScreen:), keep as extern "C-unwind" fn(_, _, _, _) -> _);
                builder.add_method(sel!(pookaSpaceChanged:), space_changed as extern "C-unwind" fn(_, _, _));
            }
            Some(builder.register())
        });

        let Ok(ns_window) = window.ns_window() else { return };
        unsafe {
            let object = ns_window.cast::<AnyObject>();
            let ns_window = &*object;
            let mut first = false;
            if let Some(panel) = panel {
                if !std::ptr::eq(ns_window.class(), *panel) {
                    first = true;
                    ORIGINAL.lock().unwrap().insert(object as usize, ns_window.class());
                    ffi::object_setClass(object, *panel);
                    let mask: usize = msg_send![ns_window, styleMask];
                    let _: () = msg_send![ns_window, setStyleMask: mask | NONACTIVATING_PANEL];
                    let _: () = msg_send![ns_window, setHidesOnDeactivate: false];
                    let _: () = msg_send![ns_window, setFloatingPanel: true];
                    // En glissant vers l'espace d'une appli déjà en plein écran, macOS n'y emmène
                    // pas le panneau : il revient devant à chaque changement d'espace.
                    if let Some(workspace) = AnyClass::get(c"NSWorkspace") {
                        let shared: *mut AnyObject = msg_send![workspace, sharedWorkspace];
                        let center: *mut AnyObject = msg_send![shared, notificationCenter];
                        let name = objc2_foundation::NSString::from_str("NSWorkspaceActiveSpaceDidChangeNotification");
                        let _: () = msg_send![center, addObserver: ns_window, selector: sel!(pookaSpaceChanged:), name: &*name, object: std::ptr::null::<AnyObject>()];
                    }
                }
            }
            let behavior: usize = msg_send![ns_window, collectionBehavior];
            let behavior = behavior | CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY;
            let _: () = msg_send![ns_window, setCollectionBehavior: behavior];
            let _: () = msg_send![ns_window, setLevel: STATUS];
            // Les espaces d'une fenêtre (dont ceux des applis déjà en plein écran) se décident à
            // son premier affichage : sous macOS, l'avatar est créé caché (tauri.macos.conf.json)
            // et ne s'affiche qu'ici, une fois panneau. Le cacher puis le remontrer après coup
            // laisserait la webview vide.
            let visible: bool = msg_send![ns_window, isVisible];
            if first && !visible {
                let _: () = msg_send![ns_window, orderFrontRegardless];
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn everywhere<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

    /// Classe d'origine (celle de tao) des fenêtres devenues panneaux, par adresse de fenêtre :
    /// `ordinary` la leur rend.
    #[cfg(target_os = "macos")]
    static ORIGINAL: std::sync::Mutex<std::collections::BTreeMap<usize, &'static objc2::runtime::AnyClass>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

    /// macOS : défait `everywhere`, pour une fenêtre qui redevient ordinaire (le terminal repassé
    /// en mode normal) : sa classe d'origine, ni non activante ni sur tous les bureaux, niveau
    /// normal. Ne plus écouter les changements d'espace d'abord : la classe de tao n'a pas
    /// `pookaSpaceChanged:`, la notification suivante planterait.
    #[cfg(target_os = "macos")]
    pub fn ordinary<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        use objc2::runtime::AnyObject;
        use objc2::{ffi, msg_send};
        const CAN_JOIN_ALL_SPACES: usize = 1 << 0;
        const STATIONARY: usize = 1 << 4;
        const IGNORES_CYCLE: usize = 1 << 6;
        const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
        const NONACTIVATING_PANEL: usize = 1 << 7;

        let Ok(ns_window) = window.ns_window() else { return };
        let object = ns_window.cast::<AnyObject>();
        let Some(class) = ORIGINAL.lock().unwrap().remove(&(object as usize)) else { return };
        unsafe {
            let ns_window = &*object;
            if let Some(workspace) = objc2::runtime::AnyClass::get(c"NSWorkspace") {
                let shared: *mut AnyObject = msg_send![workspace, sharedWorkspace];
                let center: *mut AnyObject = msg_send![shared, notificationCenter];
                let _: () = msg_send![center, removeObserver: ns_window];
            }
            let _: () = msg_send![ns_window, setFloatingPanel: false];
            let mask: usize = msg_send![ns_window, styleMask];
            let _: () = msg_send![ns_window, setStyleMask: mask & !NONACTIVATING_PANEL];
            ffi::object_setClass(object, class);
            let behavior: usize = msg_send![ns_window, collectionBehavior];
            let _: () = msg_send![ns_window, setCollectionBehavior: behavior & !(CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY)];
            let _: () = msg_send![ns_window, setLevel: 0isize];
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn ordinary<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

    /// `everywhere` (`on`) ou `ordinary`, depuis n'importe quel fil : sur le fil principal, comme
    /// tout appel à AppKit, et en attendant la fin, pour que la fenêtre soit déjà un panneau à son
    /// premier affichage (voir `everywhere`).
    pub fn set_panel<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, on: bool) {
        #[cfg(target_os = "macos")]
        {
            let apply = move |w: &tauri::WebviewWindow<R>| if on { everywhere(w) } else { ordinary(w) };
            if objc2::MainThreadMarker::new().is_some() {
                apply(window);
                return;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let target = window.clone();
            if window
                .run_on_main_thread(move || {
                    apply(&target);
                    let _ = tx.send(());
                })
                .is_ok()
            {
                let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (window, on);
    }

    /// La fenêtre est un panneau d'`everywhere` (toujours faux hors de macOS).
    pub fn is_panel<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) -> bool {
        #[cfg(target_os = "macos")]
        if let Ok(ns_window) = _window.ns_window() {
            return ORIGINAL.lock().unwrap().contains_key(&(ns_window as usize));
        }
        false
    }

    /// Le clavier à l'avatar. macOS : le panneau devient la fenêtre clé sans activer Pooka
    /// (`set_focus` de tao active l'appli, ce qui ramènerait macOS hors d'une appli en plein
    /// écran) ; l'appli au premier plan le reste.
    #[cfg(target_os = "macos")]
    pub fn focus<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        let target = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Ok(ns_window) = target.ns_window() {
                let ns_window = unsafe { &*ns_window.cast::<objc2::runtime::AnyObject>() };
                let _: () = unsafe { objc2::msg_send![ns_window, makeKeyWindow] };
            }
        });
    }

    #[cfg(not(target_os = "macos"))]
    pub fn focus<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
        let _ = window.set_focus();
    }

    /// Bouton principal de la souris enfoncé (le gauche, ou le droit si les boutons sont
    /// inversés) : arrête un glisser dont le relâchement aurait échappé à la webview.
    #[cfg(windows)]
    pub fn primary_button_down() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
        let key = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
        unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 }
    }

    /// macOS : bouton gauche, lu par CoreGraphics (`kCGEventSourceStateCombinedSessionState`,
    /// `kCGMouseButtonLeft`).
    #[cfg(target_os = "macos")]
    pub fn primary_button_down() -> bool {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
        }
        unsafe { CGEventSourceButtonState(0, 0) }
    }

    /// Ailleurs, seul le relâchement vu par la webview (`drag_end`) arrête le glisser.
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn primary_button_down() -> bool {
        true
    }

    #[cfg(windows)]
    mod wheel {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::Mutex;
        use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        type OnWheel = Box<dyn Fn(i16) + Send>;
        static ON_WHEEL: Mutex<Option<OnWheel>> = Mutex::new(None);
        /// Fil qui tient le crochet (0 : aucun).
        static THREAD: AtomicU32 = AtomicU32::new(0);

        unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if code == HC_ACTION as i32 && wp as u32 == WM_MOUSEWHEEL {
                let delta = ((*(lp as *const MSLLHOOKSTRUCT)).mouseData >> 16) as u16 as i16;
                if let Some(on) = ON_WHEEL.lock().unwrap().as_ref() {
                    on(delta);
                }
                return 1;
            }
            CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
        }

        pub fn grab(on: impl Fn(i16) + Send + 'static) {
            release();
            *ON_WHEEL.lock().unwrap() = Some(Box::new(on));
            let (ready, started) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                let mut msg: MSG = std::mem::zeroed();
                // Crée la file de messages du fil avant d'annoncer qu'on peut l'arrêter.
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let handle = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), std::ptr::null_mut(), 0);
                let _ = ready.send(GetCurrentThreadId());
                // Un crochet bas niveau est appelé dans la boucle de messages du fil qui l'a posé.
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(handle);
            });
            // Attendre le fil : une fermeture juste après l'ouverture doit pouvoir l'arrêter.
            THREAD.store(started.recv().unwrap_or(0), Ordering::SeqCst);
        }

        pub fn release() {
            let thread = THREAD.swap(0, Ordering::SeqCst);
            if thread != 0 {
                unsafe { PostThreadMessageW(thread, WM_QUIT, 0, 0) };
            }
            *ON_WHEEL.lock().unwrap() = None;
        }
    }

    /// Molette captée partout tant que le menu maison est ouvert : la fenêtre laisse passer la
    /// souris hors de l'avatar, et la molette irait sinon à la fenêtre sous le curseur.
    #[cfg(windows)]
    pub use wheel::{grab as grab_wheel, release as release_wheel};

    #[cfg(not(windows))]
    pub fn grab_wheel(_on: impl Fn(i16) + Send + 'static) {}

    #[cfg(not(windows))]
    pub fn release_wheel() {}

    /// Pas de fenêtre console pour un programme lancé (un plugin en Python, par exemple).
    #[cfg(windows)]
    pub fn no_window(cmd: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(not(windows))]
    pub fn no_window(_cmd: &mut std::process::Command) {}

    /// Clic sur l'avatar avec la touche Windows enfoncée (Super+double-clic, voir
    /// `plugins::Gesture`) : relâchée sans autre touche entre-temps, elle ouvrirait le menu
    /// Démarrer (un clic ne compte pas). Comme AutoHotkey : un crochet clavier bas niveau retient ce
    /// relâché et le rejoue précédé d'une touche sans effet (`vkE8`, non attribuée) ; Windows voit
    /// alors une combinaison, pas la touche seule. Le crochet n'est posé qu'au premier clic de ce
    /// genre, puis reste.
    #[cfg(windows)]
    pub use start_menu::clicked as super_click;

    #[cfg(not(windows))]
    pub fn super_click() {}

    /// La touche Windows est enfoncée, lu à la source (sans se fier au `metaKey` de la webview).
    #[cfg(windows)]
    pub fn win_key_down() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
        unsafe { (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000 != 0) || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000 != 0) }
    }

    #[cfg(not(windows))]
    pub fn win_key_down() -> bool {
        false
    }

    #[cfg(windows)]
    mod start_menu {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Once;
        use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LWIN, VK_RWIN};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        /// L'avatar a été cliqué depuis l'appui sur la touche Windows.
        static CLICKED: AtomicBool = AtomicBool::new(false);
        static HOOK: Once = Once::new();
        /// La touche sans effet d'AutoHotkey (`#MenuMaskKey`).
        const MASK: u16 = 0xE8;

        fn key(vk: u16, flags: u32) -> INPUT {
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
        }

        unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if code == HC_ACTION as i32 {
                let kb = &*(lp as *const KBDLLHOOKSTRUCT);
                let vk = kb.vkCode as u16;
                // Les touches qu'on rejoue soi-même (injectées) passent telles quelles.
                if (vk == VK_LWIN || vk == VK_RWIN) && kb.flags & LLKHF_INJECTED == 0 {
                    match wp as u32 {
                        WM_KEYDOWN | WM_SYSKEYDOWN => {}
                        WM_KEYUP | WM_SYSKEYUP if CLICKED.swap(false, Ordering::SeqCst) => {
                            let inputs = [key(MASK, 0), key(MASK, KEYEVENTF_KEYUP), key(vk, KEYEVENTF_KEYUP)];
                            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                            return 1; // ce relâché-ci est remplacé par celui qu'on vient de rejouer
                        }
                        _ => {}
                    }
                }
            }
            CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
        }

        /// Un clic sur l'avatar, la touche Windows enfoncée : son relâché sera masqué.
        pub fn clicked() {
            HOOK.call_once(|| {
                let (ready, started) = std::sync::mpsc::channel();
                std::thread::spawn(move || unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), std::ptr::null_mut(), 0);
                    let _ = ready.send(());
                    // Un crochet bas niveau est appelé dans la boucle de messages du fil qui l'a posé.
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                });
                // Le crochet doit être là avant que la touche soit relâchée.
                let _ = started.recv();
            });
            CLICKED.store(true, Ordering::SeqCst);
        }
    }

    /// macOS : une appli lancée par le Finder, le Dock ou launchd (ouverture de session) reçoit un
    /// PATH minimal (`/usr/bin:/bin:/usr/sbin:/sbin`) : ni Homebrew, ni `nu`, ni `~/.cargo/bin`.
    /// On prend celui du shell de l'utilisateur, en shell de connexion interactif (il lit son
    /// profil et son rc, comme un Terminal), placé devant le nôtre, pour Pooka et tout ce qu'il
    /// lance (plugins, menu, commandes). Lancé depuis un terminal (`TERM` présent), on a déjà le
    /// bon PATH : rien à faire. Un shell qui ne répond pas dans `LOGIN_SHELL_WAIT` est abandonné.
    #[cfg(target_os = "macos")]
    pub fn login_path() {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        const LOGIN_SHELL_WAIT: Duration = Duration::from_secs(3);
        if std::env::var_os("TERM").is_some() {
            return;
        }
        let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into());
        // `env` plutôt que `echo $PATH` : un programme, que tout shell lance (zsh, bash, fish, nu).
        let child = Command::new(&shell).args(["-l", "-i", "-c", "/usr/bin/env"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let Ok(mut child) = child else { return };
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if start.elapsed() < LOGIN_SHELL_WAIT => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    eprintln!("PATH du shell de connexion ({shell}) : pas de réponse");
                    return;
                }
            }
        }
        let mut out = String::new();
        let _ = child.stdout.take().map(|mut s| s.read_to_string(&mut out));
        // Le dernier `PATH=` : ce qu'un rc aurait affiché avant ne compte pas.
        let Some(login) = out.lines().filter_map(|l| l.strip_prefix("PATH=")).last() else { return };
        let current = std::env::var("PATH").unwrap_or_default();
        let path = merge_path(login, &current);
        if path != current {
            std::env::set_var("PATH", path);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn login_path() {}

    /// Les dossiers de `first`, puis ceux de `then` qui n'y sont pas, sans doublon ni vide.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn merge_path(first: &str, then: &str) -> String {
        let mut seen = std::collections::HashSet::new();
        first.split(':').chain(then.split(':')).filter(|d| !d.is_empty() && seen.insert(*d)).collect::<Vec<_>>().join(":")
    }
}

/// Élément du menu de l'avatar : action (`id`), case à cocher (`checked`), ou sous-menu
/// (`children`). Une seule description sert au menu maison (webview, clic droit) et au menu
/// natif du systray ; les ids vont à `on_menu`.
#[derive(Serialize, Clone)]
struct MenuEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<MenuEntry>,
}

impl MenuEntry {
    fn action(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: Some(id.into()), label: label.into(), checked: None, children: Vec::new() }
    }

    fn check(id: impl Into<String>, label: impl Into<String>, checked: bool) -> Self {
        Self { checked: Some(checked), ..Self::action(id, label) }
    }

    fn submenu(label: impl Into<String>, children: Vec<MenuEntry>) -> Self {
        Self { id: None, label: label.into(), checked: None, children }
    }
}

/// Le menu de l'avatar, les éléments les plus utiles d'abord (le menu maison n'en montre que 4) :
/// « Raccourcis » en tête (section `menu:` de config.yaml, ids `user:…`), puis les éléments des
/// plugins (ids `plugin:<plugin>:<élément>`). Ce qu'on règle une fois pour toutes va dans
/// « Réglages ».
fn menu_model<R: Runtime>(app: &AppHandle<R>) -> Vec<MenuEntry> {
    let follow = app.state::<Follow>().0.load(Ordering::Relaxed);
    let faces: Vec<String> = match &*app.state::<Loaded>().0.lock().unwrap() {
        Ok(a) => FACES.iter().map(|(n, _)| n.to_string()).filter(|n| a.faces.contains_key(n)).collect(),
        Err(_) => Vec::new(),
    };
    let current = app.state::<Current>().0.lock().unwrap().clone();
    let shortcuts = usermenu::entries(&load_config().ok().and_then(|c| c.menu).unwrap_or_default());
    let mut menu = Vec::new();
    if !app.state::<Visible>().0.load(Ordering::Relaxed) {
        menu.push(MenuEntry::action("show", t!("menu-show")));
    }
    if !shortcuts.is_empty() {
        menu.push(MenuEntry::submenu(t!("menu-shortcuts"), shortcuts));
    }
    fn plugin_entries(plugin: &str, items: Vec<plugins::MenuItem>) -> Vec<MenuEntry> {
        items
            .into_iter()
            .map(|i| match (i.items.is_empty(), i.checked) {
                (true, Some(checked)) => MenuEntry::check(format!("plugin:{plugin}:{}", i.id), i.label, checked),
                (true, None) => MenuEntry::action(format!("plugin:{plugin}:{}", i.id), i.label),
                (false, _) => MenuEntry::submenu(i.label, plugin_entries(plugin, i.items)),
            })
            .collect()
    }
    let host = app.state::<Arc<plugins::Host>>();
    menu.extend(host.menu_items().into_iter().flat_map(|(plugin, items)| plugin_entries(&plugin, items)));
    let (always, hour) = app.state::<dnd::Dnd>().checks();
    let mut quiet = vec![MenuEntry::check("dnd:on", t!("dnd-on"), always), MenuEntry::check("dnd:hour", t!("dnd-hour"), hour)];
    // Mis par une réunion : rien n'est coché, il faut pouvoir l'arrêter.
    if app.state::<dnd::Dnd>().on() && !always && !hour {
        quiet.push(MenuEntry::check("dnd:off", t!("dnd-meeting"), true));
    }
    menu.extend([
        MenuEntry::submenu(t!("menu-dnd"), quiet),
        MenuEntry::action("say", t!("menu-say")),
        MenuEntry::submenu(t!("menu-character"), characters().into_iter().map(|(id, label)| MenuEntry::check(format!("profile:{id}"), label, id == current)).collect()),
    ]);
    if faces.len() > 1 {
        // Libellés `face-<expression>` ; l'id garde le nom de l'expression.
        let mut items = vec![MenuEntry::action("face:auto", t!("face-auto"))];
        items.extend(faces.iter().map(|n| MenuEntry::action(format!("face:{n}"), t!(&format!("face-{n}")))));
        menu.push(MenuEntry::submenu(t!("menu-expression"), items));
    }
    // En mode gravité, la taille est fixe (`gravity::SIZE`).
    if app.state::<Loaded>().0.lock().unwrap().is_ok() && !app.state::<Arc<gravity::Gravity>>().on.load(Ordering::Relaxed) {
        menu.push(MenuEntry::action("resize", t!("menu-resize")));
    }
    let double_click = load_config().ok().and_then(|c| c.double_click).unwrap_or_else(|| DOUBLE_CLICK_REACT.into());
    let switches = vec![
        double_click_menu(&menu, &double_click),
        MenuEntry::check("follow", t!("menu-follow"), follow),
        MenuEntry::check("autostart", t!("menu-autostart"), setup::autostart()),
        mcp_setup::menu(),
    ];
    menu.extend([
        settings::menu(app, switches),
        MenuEntry::action("update", t!("menu-update")),
        MenuEntry::action("debug", t!("menu-journal")),
        MenuEntry::action("quit", t!("menu-quit")),
    ]);
    menu
}

fn native_items<R: Runtime>(app: &AppHandle<R>, entries: &[MenuEntry]) -> tauri::Result<Vec<Box<dyn IsMenuItem<R>>>> {
    entries
        .iter()
        .map(|e| -> tauri::Result<Box<dyn IsMenuItem<R>>> {
            let id = e.id.clone().unwrap_or_default();
            Ok(if !e.children.is_empty() {
                let children = native_items(app, &e.children)?;
                let refs: Vec<&dyn IsMenuItem<R>> = children.iter().map(|c| c.as_ref()).collect();
                Box::new(Submenu::with_items(app, &e.label, true, &refs)?)
            } else if let Some(checked) = e.checked {
                Box::new(CheckMenuItem::with_id(app, id, &e.label, true, checked, None::<&str>)?)
            } else {
                Box::new(MenuItem::with_id(app, id, &e.label, true, None::<&str>)?)
            })
        })
        .collect()
}

/// Menu natif du systray, tiré de `menu_model`.
fn build_menu<R: Runtime>(app: &AppHandle<R>, model: &[MenuEntry]) -> tauri::Result<Menu<R>> {
    let items = native_items(app, model)?;
    let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|i| i.as_ref()).collect();
    Menu::with_items(app, &refs)
}

fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "quit" => app.exit(0),
        "show" => set_visible(app, true),
        "follow" => {
            let on = !app.state::<Follow>().0.fetch_xor(true, Ordering::Relaxed);
            let _ = app.emit("follow", on);
            refresh_tray(app);
        }
        "autostart" => {
            if let Err(e) = setup::set_autostart(!setup::autostart()) {
                run_command(app, Command::Say { text: t!("autostart-failed", error = e), emotion: Some("sad".into()) });
            }
            // Réglé à la main : la question du premier lancement n'a plus lieu d'être.
            saved::set("autostart_asked", true.into());
            refresh_tray(app);
        }
        "update" => update::check_now(app),
        "debug" => events::show(app),
        id if id.starts_with("dnd:") => dnd::choose(app, &id["dnd:".len()..]),
        id if id.starts_with("profile:") => switch_profile(app, &id["profile:".len()..]),
        id if id.starts_with("dblclick:") => set_double_click(app, &id["dblclick:".len()..]),
        id if id.starts_with("user:") => usermenu::run(app, &id["user:".len()..]),
        id if id.starts_with("files:") => files::run(app, &id["files:".len()..]),
        id if id.starts_with("mcp:") => mcp_setup::copy(app, &id["mcp:".len()..]),
        id if id.starts_with("set:") => settings::choose(app, &id["set:".len()..]),
        id if id.starts_with("plugins:") => settings::toggle_plugin(app, &id["plugins:".len()..]),
        id if id.starts_with("plugin:") => {
            if let Some((plugin, item)) = id["plugin:".len()..].split_once(':') {
                app.state::<Arc<plugins::Host>>().menu(plugin, item);
            }
        }
        _ => {
            let _ = app.emit("menu", id);
        }
    }
}

/// Raccourci global par défaut qui ouvre le menu de l'avatar. macOS : Cmd+Option+Espace (l'équivalent
/// de Win+Alt+Espace) ouvre la recherche du Finder.
const DEFAULT_HOTKEY: &str = if cfg!(target_os = "macos") { "Cmd+Shift+Space" } else { "Win+Alt+Space" };

/// Raccourci du menu réservé en ce moment (vide : aucun).
static HOTKEY: Mutex<String> = Mutex::new(String::new());

/// Raccourci en noms lisibles (`Win+Alt+Space`, `Ctrl+Shift+M`, `PrintScreen`…), `Win` désignant
/// la touche Windows (Cmd sous macOS).
fn parse_keys(keys: &str) -> Result<tauri_plugin_global_shortcut::Shortcut, String> {
    let spec: Vec<String> = keys
        .split('+')
        .map(|k| match k.trim().to_ascii_lowercase().as_str() {
            "win" | "windows" => "super".to_string(),
            other => other.to_string(),
        })
        .collect();
    spec.join("+").parse::<tauri_plugin_global_shortcut::Shortcut>().map_err(|e| e.to_string())
}

/// Réserve le raccourci global du menu, à la place du précédent : `hotkey` de config.yaml (voir
/// `parse_keys`). La webview ouvre le menu (ou le ferme s'il l'est déjà). Illisible ou pris par
/// une autre appli : le précédent reste. Les touches des plugins (`plugins::Host::hotkeys`) n'y
/// sont pour rien.
fn register_hotkey<R: Runtime>(app: &AppHandle<R>, wanted: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
    let reserve = |shortcut: Shortcut| {
        app.global_shortcut()
            .on_shortcut(shortcut, |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    set_visible(app, true);
                    let _ = app.emit("hotkey_menu", ());
                }
            })
            .map_err(|e| e.to_string())
    };
    let shortcut = parse_keys(wanted)?;
    let mut current = HOTKEY.lock().unwrap();
    let old = parse_keys(&current).ok();
    if let Some(old) = old {
        let _ = app.global_shortcut().unregister(old);
    }
    match reserve(shortcut) {
        Ok(()) => {
            *current = wanted.to_string();
            Ok(())
        }
        Err(e) => {
            if let Some(old) = old {
                let _ = reserve(old);
            }
            Err(e)
        }
    }
}

/// Délai de réponse à la question du premier lancement ; sans réponse, elle revient au suivant.
const AUTOSTART_ASK_SECONDS: f64 = 120.0;

/// Premier lancement d'une copie installée : l'avatar propose de se lancer à l'ouverture de
/// session (carte Oui / Non). La réponse revient par un fichier, comme pour `ask` ; fermer la carte
/// vaut non. Posée une fois ; la case du menu reste pour changer d'avis.
fn ask_autostart<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        // La page écoute les commandes une fois chargée.
        std::thread::sleep(Duration::from_secs(5));
        let reply = std::env::temp_dir().join(format!("{}{}-autostart.txt", relay::REPLY_PREFIX, std::process::id()));
        let _ = std::fs::remove_file(&reply);
        let yes = t!("yes");
        run_command(
            &app,
            Command::Ask {
                title: t!("autostart-ask-title"),
                body: t!("autostart-ask-body"),
                choices: vec![yes.clone(), t!("no")],
                seconds: AUTOSTART_ASK_SECONDS,
                emotion: Some("happy".into()),
                reply: Some(reply.to_string_lossy().into_owned()),
                input: None,
                submit: None,
                focus: false,
            },
        );
        let deadline = std::time::Instant::now() + Duration::from_secs_f64(AUTOSTART_ASK_SECONDS + 5.0);
        while std::time::Instant::now() < deadline {
            if let Ok(choice) = std::fs::read_to_string(&reply) {
                let _ = std::fs::remove_file(&reply);
                saved::set("autostart_asked", true.into());
                if choice == yes {
                    if let Err(e) = setup::set_autostart(true) {
                        run_command(&app, Command::Say { text: t!("autostart-failed", error = e), emotion: Some("sad".into()) });
                    }
                    refresh_tray(&app);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Le menu du systray a changé. Le refaire coûte cher (plus d'une demi-seconde sur le fil principal
/// avec 500 éléments, l'avatar figé pendant ce temps) et ne sert que si on y va : il est refait au
/// survol de son icône (`renew_tray`). Une fois aussi après le lancement, quand les plugins ont donné
/// leurs éléments, pour qui l'ouvre au clavier. Linux ne signale pas le survol : tout de suite.
fn refresh_tray<R: Runtime>(app: &AppHandle<R>) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if ASKED.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TRAY_SETTLE);
        if cfg!(target_os = "linux") {
            ASKED.store(false, Ordering::Relaxed);
        }
        // Sur le fil principal : d'un autre, chaque élément du menu y ferait un aller-retour.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || renew_tray(&handle));
    });
}

/// Le temps que les plugins donnent leurs menus, au lancement ; ailleurs que sous Linux, seul le
/// premier appel de `refresh_tray` compte.
const TRAY_SETTLE: Duration = if cfg!(target_os = "linux") { Duration::from_millis(200) } else { Duration::from_secs(8) };

/// Refait le menu du systray s'il a changé depuis la dernière fois. Sur le fil principal.
fn renew_tray<R: Runtime>(app: &AppHandle<R>) {
    static SHOWN: Mutex<String> = Mutex::new(String::new());
    let model = menu_model(app);
    let text = serde_json::to_string(&model).unwrap_or_default();
    if *SHOWN.lock().unwrap() == text {
        return;
    }
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_menu(app, &model)) {
        if tray.set_menu(Some(menu)).is_ok() {
            *SHOWN.lock().unwrap() = text;
        }
    }
}

/// Envoie à la webview la position du curseur relative à la fenêtre (pixels CSS), quand elle change.
fn watch_cursor<R: Runtime>(window: WebviewWindow<R>) {
    std::thread::spawn(move || {
        let mut last = (f64::NAN, f64::NAN);
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let (Ok(c), Ok(p), Ok(k)) = (window.cursor_position(), window.inner_position(), window.scale_factor()) else {
                continue;
            };
            let pos = ((c.x - p.x as f64) / k, (c.y - p.y as f64) / k);
            if pos != last {
                last = pos;
                let _ = window.emit("cursor", pos);
            }
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // La langue d'abord : l'installeur (`setup`) et la ligne de commande parlent aussi.
    pooka_i18n::init(LOCALES, load_config().ok().and_then(|c| c.language).as_deref());
    // Installeur Windows : `pooka-app setup install|uninstall` (voir `setup`).
    if args.get(1).map(String::as_str) == Some("setup") {
        std::process::exit(setup::run(args.get(2).map(String::as_str)));
    }
    // L'ancien serveur MCP (`mcp` comme commande, pas dans le texte d'un `say`) est un exe à part :
    // les sessions des agents ne gardent plus l'avatar ouvert, qui se remplace sans détour.
    if let Some(i) = args.iter().position(|a| a == "mcp" || COMMANDS.contains(&a.as_str())) {
        if args[i] == "mcp" {
            eprintln!("{}", t!("mcp-moved"));
            std::process::exit(2);
        }
    }
    if let Some(code) = ask_and_wait(&args) {
        std::process::exit(code);
    }
    if let Some(code) = state_and_wait(&args) {
        std::process::exit(code);
    }
    write_starter_config();
    let (profile, loaded) = initial_avatar();
    // Une commande de lancement exécutée par Rust (`move`, `resize`, `state`, `show`/`hide`,
    // `character`) attend la fenêtre ; les autres, la webview.
    let config = load_config().unwrap_or_default();
    let quiet = dnd::restore(config.dnd_meetings.unwrap_or(false), config.agent_urgent.unwrap_or(true));
    let origin = dnd::Origin::of_args(&args);
    let (native, pending) = match parse_command(&args) {
        Some(cmd @ (Command::Move { .. } | Command::Resize { .. } | Command::State { .. } | Command::Show | Command::Hide | Command::Dnd { .. } | Command::Profile { .. })) => {
            (Some(cmd), None)
        }
        // Retenue par « Ne pas déranger », gardé de la dernière fois : `receive` s'en charge.
        Some(cmd) if quiet.holds(&cmd, &origin) => (Some(cmd), None),
        cmd => (None, cmd),
    };
    let follow = loaded.as_ref().map_or(true, |a| a.follow);
    let host = Arc::new(plugins::Host::default());
    let stopper = host.clone();
    let builder = tauri::Builder::default();
    // macOS : pas de premier plan pris au lancement ; l'appli d'avant garde le clavier.
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    builder
        // Deuxième lancement : sa commande est exécutée par l'instance déjà ouverte.
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(cmd) = parse_command(&args) {
                dnd::receive(app, cmd, &dnd::Origin::of_args(&args));
            } else if args.len() <= 1 {
                // Relancé à la main : on cherche l'avatar.
                set_visible(app, true);
            }
        }))
        .manage(Loaded(Mutex::new(loaded)))
        .manage(Current(Mutex::new(profile.clone())))
        .manage(Follow(AtomicBool::new(follow)))
        .manage(Visible(AtomicBool::new(true)))
        .manage(quiet)
        .manage(Pending(std::sync::Mutex::new(pending)))
        .manage(MenuFocus(Mutex::new(0)))
        .manage(terminal::Output::default())
        .manage(chat::Chats::default())
        .manage(terminal::Layout::default())
        .manage(files::Dropped::default())
        .manage(events::Journal::default())
        .manage(cards::Last::default())
        .manage(cards::Pending::default())
        .manage(Drag::default())
        .manage(Arc::new(gravity::Gravity {
            on: AtomicBool::new(gravity_on()),
            walk: AtomicBool::new(load_config().ok().and_then(|c| c.walk).unwrap_or(false)),
            teleport: AtomicBool::new(load_config().ok().and_then(|c| c.teleport).unwrap_or(false)),
            ..Default::default()
        }))
        .manage(host.clone())
        .invoke_handler(tauri::generate_handler![
            load_avatar,
            preview_profile,
            locale,
            animations,
            dnd::dnd,
            gravity::gravity,
            gravity::gravity_hold,
            dragdrop::avatar_drop,
            dragdrop::drag_paths,
            take_pending,
            answer,
            set_click_through,
            open_menu,
            open_drop_menu,
            close_menu,
            card_displays,
            set_card_display,
            cards::card_windows,
            cards::card_get,
            cards::card_set_placement,
            cards::card_window_show,
            cards::card_window_hide,
            plugin_action,
            plugin_input,
            avatar_gesture,
            avatar_press,
            avatar_click,
            avatar_mood,
            input_focus,
            input_blur,
            input_end,
            work_area,
            drag_start,
            drag_end,
            resize_start,
            set_avatar_size,
            resize_end,
            terminal::terminal_replay,
            terminal::terminal_take_show,
            terminal::terminal_open,
            terminal::terminal_close,
            terminal::terminal_mode,
            terminal::terminal_set_mode,
            terminal::terminal_hide,
            terminal::terminal_input,
            terminal::terminal_resize,
            chat::chat_connectors,
            chat::chat_take_show,
            chat::chat_list,
            chat::chat_messages,
            chat::chat_create,
            chat::chat_remove,
            chat::chat_send,
            chat::chat_stop,
            events::debug_replay,
            events::debug_clear,
            settings::picker_data,
            settings::picker_answer,
            settings::table_data,
            settings::table_answer
        ])
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .setup(move |app| {
            // macOS : appli d'arrière-plan, sans icône dans le Dock ni menu d'appli (`skipTaskbar`
            // n'y fait rien).
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            // Le PATH de l'utilisateur, avant de lancer le moindre plugin.
            platform::login_path();
            // Les exe renommés par la dernière mise à jour, s'ils ne tournent plus.
            setup::sweep();
            if setup::installed() {
                setup::link_commands();
            }
            if setup::installed() && !saved::get("autostart_asked").as_bool().unwrap_or(false) {
                ask_autostart(app.handle().clone());
            }
            update::start(app.handle());
            let menu = build_menu(app.handle(), &menu_model(app.handle()))?;
            let mut tray = TrayIconBuilder::with_id(TRAY_ID).tooltip(format!("pooka – {}", character_label(&profile))).menu(&menu).on_tray_icon_event(|tray, event| {
                // L'icône est survolée : son menu va peut-être s'ouvrir.
                if matches!(event, TrayIconEvent::Enter { .. }) {
                    renew_tray(tray.app_handle());
                }
            });
            // macOS : une image modèle (silhouette de Pooka, `icons/tray-template.png`), que la barre
            // des menus peint en noir ou en blanc selon le thème, comme ses autres icônes.
            #[cfg(target_os = "macos")]
            if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png")) {
                tray = tray.icon(icon).icon_as_template(true);
            }
            #[cfg(not(target_os = "macos"))]
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            if let Some(window) = app.get_webview_window("avatar") {
                platform::free_position(&window);
                platform::everywhere(&window);
                fit_window(&window);
                dragdrop::watch(&window);
                watch_cursor(window);
            }
            gravity::start(app.handle());
            dnd::watch(app.handle());
            let wanted = load_config().ok().and_then(|c| c.hotkey).unwrap_or_else(|| DEFAULT_HOTKEY.into());
            if let Err(e) = register_hotkey(app.handle(), &wanted) {
                // La webview n'écoute pas encore : le message attend avec la commande de lancement.
                let state = app.state::<Pending>();
                let mut pending = state.0.lock().unwrap();
                if pending.is_none() {
                    *pending = Some(Command::Say { text: t!("hotkey-unavailable", keys = wanted.as_str(), error = e), emotion: Some("sad".into()) });
                }
            }
            if let Some(cmd) = native {
                dnd::receive(app.handle(), cmd, &origin);
            }
            // Une config illisible a déjà été signalée par l'avatar : on lance alors sans plugin
            // (ils démarrent quand elle est corrigée, voir `settings::watch`).
            if let Some(entries) = load_config().ok().and_then(|c| c.plugins) {
                host.sync(app.handle(), entries);
            }
            settings::watch(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("pooka : démarrage de Tauri impossible")
        .run(move |app, event| {
            if let tauri::RunEvent::Exit = event {
                // Le panneau du bas rend sa place aux autres fenêtres.
                terminal::undock(app);
                stopper.stop();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{parse_command, parse_progress, parse_size, relay, Command, Field};

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    /// Les tests qui lisent des textes les veulent en français.
    fn fr() {
        pooka_i18n::init(super::LOCALES, Some("fr"));
    }

    /// Chaque langue a tous les messages, et chaque message appelé (cœur, page, pooka-mcp)
    /// existe ; les ids composés (`face-…`, `phrase-1`) sont ajoutés à la main.
    #[test]
    fn langues_completes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut used = pooka_i18n::ids_in(&root.join("src"));
        used.extend(pooka_i18n::ids_in(&root.join("../src")));
        used.extend(super::FACES.iter().map(|(n, _)| format!("face-{n}")));
        used.extend(["phrase-1".into(), "language-name".into(), format!("character-{}", super::DEFAULT_PROFILE)]);
        used.extend(super::builtin::BUILTIN.iter().map(|(id, _)| format!("character-{id}")));
        // Chaque plugin du dépôt a son nom dans « Réglages › Plugins ».
        let plugins = std::fs::read_dir(root.join("../../plugins")).expect("plugins/");
        used.extend(plugins.flatten().filter_map(|e| e.file_name().to_str().filter(|n| n.starts_with("pooka-plugin-")).map(|n| format!("plugin-label-{n}"))));
        let problems = pooka_i18n::check(super::LOCALES, &used);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// Les configs de départ se lisent, dans chaque langue de l'interface, et activent les mêmes
    /// plugins.
    #[test]
    fn configs_de_depart() {
        let plugins = |text: &str| -> Vec<String> {
            let config: super::Config = serde_yaml::from_str(text).expect("config de départ illisible");
            config.plugins.unwrap_or_default().into_iter().map(|e| e.name).collect()
        };
        for (code, _) in super::LOCALES {
            let (_, text) = super::STARTER_CONFIGS.iter().find(|(c, _)| c == code).unwrap_or_else(|| panic!("pas de config.{code}.yaml"));
            assert_eq!(plugins(text), ["pooka-plugin-screenshot", "pooka-plugin-files", "pooka-plugin-terminal"], "config.{code}.yaml");
        }
    }

    #[test]
    fn tri_sans_accents() {
        let mut labels = ["Pompier", "Père Noël", "Pilote de course", "Écureuil", "Zombie", "chat"];
        labels.sort_by_key(|l| super::sort_key(l));
        assert_eq!(labels, ["chat", "Écureuil", "Père Noël", "Pilote de course", "Pompier", "Zombie"]);
    }

    #[test]
    fn path_fusionne() {
        assert_eq!(super::platform::merge_path("/opt/homebrew/bin:/usr/bin:/bin", "/usr/bin:/bin:/usr/sbin:/sbin"), "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin");
        assert_eq!(super::platform::merge_path("", "/usr/bin::/bin"), "/usr/bin:/bin");
    }

    /// Chaque avatar livré a ses 15 expressions, et ses yeux suivent la souris.
    #[test]
    fn avatars_livres() {
        assert!(super::builtin::BUILTIN.len() >= 20);
        for (id, files) in super::builtin::BUILTIN {
            let faces = super::load_faces(&super::Source::Builtin(files)).expect(id);
            assert_eq!(faces.len(), super::FACES.len(), "{id}");
            assert!(faces["neutral"].contains(r#"<g id="eye-left">"#) && faces["neutral"].contains(r#"<g id="eye-right">"#), "{id}");
        }
        // Pooka est intégré à part (`FACES`) ; les autres sont livrés.
        assert!(super::builtin::BUILTIN.iter().all(|(id, _)| *id != super::DEFAULT_PROFILE));
        assert!(super::builtin::BUILTIN.iter().any(|(id, _)| *id == "dragon"));
    }

    /// Ce que la webview anime (app/src/puppet/puppet.ts) est dans une version paramétrique.
    fn rig_complet(id: &str, rig: &str, parts: &[&str]) {
        assert!(rig.contains("data-rig=") && !rig.contains("<!--eyes-->") && !rig.contains("<!--mouth-->") && !rig.contains("<!--brows-->"), "{id}");
        assert!(!rig.contains("anim-tail\"") && !rig.contains("data-face-only"), "{id}");
        assert!(rig.contains(r#"<g id="eye-left">"#) && rig.contains(r#"<g id="eye-right">"#), "{id}");
        let communes = ["head", "look", "body", "ball", "iris", "lids-left", "lids-right", "mouth", "mouth-line", "heart", "cross", "blush", "tear", "zzz"];
        for part in communes.iter().chain(parts) {
            assert!(rig.contains(&format!(r#"data-part="{part}""#)), "{id} : {part}");
        }
        // Chaque partie qui pivote dit autour de quoi.
        let pivots = rig.matches("data-pivot=").count();
        let swings = ["head", "ear", "tail"].iter().map(|p| rig.matches(&format!(r#"data-part="{p}""#)).count()).sum::<usize>();
        assert_eq!(pivots, swings, "{id}");
    }

    #[test]
    fn pooka_parametrique() {
        rig_complet("pooka", super::POOKA_RIG, &["ear", "tail", "pupil", "brow-left", "brow-right", "dimple", "tongue"]);
    }

    /// Tous les personnages livrés ont leur version paramétrique.
    #[test]
    fn personnages_parametriques() {
        for (id, files) in super::builtin::BUILTIN {
            let rig = files.iter().find(|(stem, _)| stem.ends_with("_rig")).map(|(_, svg)| *svg);
            rig_complet(id, rig.unwrap_or_else(|| panic!("{id} : pas de version paramétrique")), &[]);
        }
    }

    /// Le double-clic propose ce qu'on lance, rangé comme dans le menu ; jamais ce qui règle Pooka.
    #[test]
    fn double_clic_au_choix() {
        use super::MenuEntry;
        fr();
        let menu = vec![
            MenuEntry::submenu("Raccourcis", vec![MenuEntry::action("user:0", "Bloc-notes")]),
            MenuEntry::submenu("Home Assistant", vec![MenuEntry::check("plugin:ha:light.bureau", "Bureau", false)]),
            MenuEntry::action("say", "Dire"),
            MenuEntry::submenu("Personnage", vec![MenuEntry::check("profile:dog", "Chien", false)]),
            MenuEntry::submenu("Réglages", vec![MenuEntry::check("follow", "Suivre", true), MenuEntry::check("set:pooka:gravity:toggle", "Gravité", false)]),
            MenuEntry::action("quit", "Quitter"),
        ];
        assert_eq!(super::action_ids(&menu), ["user:0", "plugin:ha:light.bureau", "say"]);
        let sub = super::double_click_menu(&menu, "plugin:ha:light.bureau");
        assert!(sub.label.contains("Bureau"), "{}", sub.label);
        let ids = |e: &MenuEntry| e.children.iter().map(|c| c.id.clone().unwrap_or_else(|| c.label.clone())).collect::<Vec<_>>();
        assert_eq!(ids(&sub), ["dblclick:react", "Raccourcis", "Home Assistant", "dblclick:say"]);
        assert_eq!(sub.children[2].children[0].checked, Some(true));
        assert_eq!(sub.children[0].checked, Some(false));
        // Choisie mais absente du menu (plugin arrêté) : son id, pour qu'on la reconnaisse.
        assert!(super::double_click_menu(&menu, "plugin:parti:x").label.contains("plugin:parti:x"));
    }

    #[test]
    fn humeur_en_ligne_de_commande() {
        let Some(Command::Mood { mood, talking, values, seconds, from: None }) =
            parse_command(&args("pooka-app mood happy smile=0.8 ear=-99 --talking --seconds 5"))
        else {
            panic!("humeur attendue");
        };
        assert_eq!((mood.as_deref(), talking, seconds), (Some("happy"), Some(true), 5.0));
        // Hors bornes : ramenée dans les bornes.
        assert_eq!(values.0, std::collections::BTreeMap::from([("ear".to_string(), -20.0), ("smile".to_string(), 0.8)]));
        let Some(Command::Mood { mood: None, talking: Some(false), values, seconds, .. }) = parse_command(&args("pooka-app mood --quiet")) else {
            panic!("humeur attendue");
        };
        assert!(values.0.is_empty() && seconds == 0.0);
        for wrong in ["mood smiel=1", "mood smile=abc", "mood smile=NaN", "mood happy sad", "mood --seconds -1"] {
            assert!(parse_command(&args(&format!("pooka-app {wrong}"))).is_none(), "{wrong}");
        }
    }

    #[test]
    fn humeur_d_un_plugin() {
        let cmd: Command = serde_json::from_value(serde_json::json!({ "kind": "mood", "mood": "joy", "values": { "brow_up": 70 }, "from": "faux" })).unwrap();
        // `from` est rempli par Pooka, jamais par le plugin.
        let Command::Mood { values, from: None, talking: None, seconds, .. } = &cmd else { panic!() };
        assert_eq!((values.0["brow_up"], *seconds), (60.0, 0.0));
        let sent = serde_json::to_value(cmd).unwrap();
        assert_eq!(sent["values"], serde_json::json!({ "brow_up": 60.0 }));
        let err = serde_json::from_value::<Command>(serde_json::json!({ "kind": "mood", "values": { "smiel": 1 } })).err().unwrap();
        assert!(err.to_string().contains("smiel"), "{err}");
    }

    /// Les valeurs de `mood` sont celles que dessine le front, avec les mêmes bornes.
    #[test]
    fn valeurs_comme_le_front() {
        let ts = include_str!("../../src/puppet/moods.ts");
        let start = ts.find("export const RANGES").unwrap();
        let block = &ts[start..start + ts[start..].find("};").unwrap()];
        let mut front: Vec<(String, f64, f64)> = Vec::new();
        for line in block.lines().filter(|l| l.contains(": [")) {
            let (name, range) = line.trim().split_once(": [").unwrap();
            let (min, max) = range.trim_end_matches("],").split_once(", ").unwrap();
            // camelCase du front, snake_case du protocole.
            let snake: String = name.chars().flat_map(|c| if c.is_uppercase() { vec!['_', c.to_ascii_lowercase()] } else { vec![c] }).collect();
            front.push((snake, min.parse().unwrap(), max.parse().unwrap()));
        }
        let back: Vec<(String, f64, f64)> = relay::PARAMS.iter().map(|&(n, min, max, _)| (n.to_string(), min, max)).collect();
        assert_eq!(front, back);
    }

    #[test]
    fn carte_vivante_avec_id() {
        let Some(Command::Card { id, title, body, choices, checklist, remove, .. }) = parse_command(&args(
            "pooka-app card --id plan --title Plan --body essai --check lire --check-done ecrire --check tester -- Go",
        )) else {
            panic!("carte attendue");
        };
        assert_eq!(id.as_deref(), Some("plan"));
        assert_eq!((title.as_deref(), body.as_deref()), (Some("Plan"), Some("essai")));
        assert_eq!(choices, Some(vec!["Go".to_string()]));
        let steps: Vec<(String, bool)> = checklist.unwrap().into_iter().map(|s| (s.text, s.done)).collect();
        assert_eq!(steps, [("lire".to_string(), false), ("ecrire".to_string(), true), ("tester".to_string(), false)]);
        assert!(!remove);
        // Mise à jour partielle : seules les étapes données changent.
        let Some(Command::Card { title, body, choices, checklist, .. }) = parse_command(&args("pooka-app card --id plan --check-done lire")) else {
            panic!("carte attendue");
        };
        assert!(title.is_none() && body.is_none() && choices.is_none());
        assert_eq!(checklist.unwrap().len(), 1);
        // Fichier de réponse des boutons : passé tel quel.
        let Some(Command::Card { reply, .. }) = parse_command(&args("pooka-app card --id plan --reply C:/tmp/r.txt -- Oui Non")) else {
            panic!("carte attendue");
        };
        assert_eq!(reply.as_deref(), Some("C:/tmp/r.txt"));
        // Étapes et boutons vidés (à distinguer de « pas donnés »).
        let Some(Command::Card { choices, checklist, update, .. }) = parse_command(&args("pooka-app card --id plan --update --no-check --no-actions")) else {
            panic!("carte attendue");
        };
        assert!(update && choices.is_some_and(|c| c.is_empty()) && checklist.is_some_and(|c| c.is_empty()));
        // Retrait, et refus sans id.
        let Some(Command::Card { id, remove, .. }) = parse_command(&args("pooka-app card --id plan --remove")) else { panic!("retrait attendu") };
        assert!(remove && id.as_deref() == Some("plan"));
        assert!(parse_command(&args("pooka-app card --remove")).is_none());
        // Sans id : carte simple, comme avant (titre et texte vides par défaut, pas de boutons).
        let Some(Command::Card { id, title, body, choices, checklist, remove, seconds, .. }) = parse_command(&args("pooka-app card --title Salut")) else {
            panic!("carte attendue");
        };
        assert!(id.is_none() && !remove && checklist.is_none());
        assert_eq!((title.as_deref(), body.as_deref()), (Some("Salut"), Some("")));
        assert_eq!(choices, Some(Vec::<String>::new()));
        assert_eq!(seconds, super::ASK_SECONDS);
    }

    /// Le fichier de réponse d'une carte vivante : sous le préfixe d'`ask` (la vérification
    /// d'`answer` exige le dossier temporaire), court, et différent pour deux ids voisins.
    #[test]
    fn fichiers_de_reponse_des_cartes() {
        let name = |id: &str| relay::card_reply_path(id).file_name().unwrap().to_string_lossy().into_owned();
        assert!(relay::card_reply_path("plan").starts_with(std::env::temp_dir()));
        for id in ["plan", "a b/c", "éé", &"x".repeat(80)] {
            assert!(name(id).starts_with("pooka-ask-card-") && name(id).ends_with(".txt"), "{}", name(id));
        }
        assert_ne!(name("plan"), name("plan2"));
        assert!(name(&"x".repeat(80)).len() < 70, "{}", name(&"x".repeat(80)));
    }

    #[test]
    fn introspection_et_placement() {
        // move : `--screen` avant ou après la position, `cursor`, `x,y`.
        let Some(Command::Move { to, screen }) = parse_command(&args("pooka-app move center --screen 2")) else { panic!() };
        assert_eq!((to.as_str(), screen), ("center", Some(2)));
        let Some(Command::Move { to, screen }) = parse_command(&args("pooka-app move --screen 1 top-left")) else { panic!() };
        assert_eq!((to.as_str(), screen), ("top-left", Some(1)));
        let Some(Command::Move { to, screen }) = parse_command(&args("pooka-app move cursor")) else { panic!() };
        assert_eq!((to.as_str(), screen), ("cursor", None));
        let Some(Command::Move { to, screen }) = parse_command(&args("pooka-app move 100,200 --screen 2")) else { panic!() };
        assert_eq!((to.as_str(), screen), ("100,200", Some(2)));
        for wrong in ["move", "move center --screen", "move center --screen abc", "move center extra"] {
            assert!(parse_command(&args(&format!("pooka-app {wrong}"))).is_none(), "{wrong}");
        }
        // state (--reply : celui de pooka-mcp), show, hide, character.
        assert!(matches!(parse_command(&args("pooka-app state")), Some(Command::State { reply: None })));
        let Some(Command::State { reply }) = parse_command(&args("pooka-app state --reply C:/tmp/r.txt")) else { panic!() };
        assert_eq!(reply.as_deref(), Some("C:/tmp/r.txt"));
        assert!(matches!(parse_command(&args("pooka-app show")), Some(Command::Show)));
        assert!(matches!(parse_command(&args("pooka-app hide")), Some(Command::Hide)));
        assert!(parse_command(&args("pooka-app show now")).is_none());
        let Some(Command::Profile { name }) = parse_command(&args("pooka-app character cat")) else { panic!() };
        assert_eq!(name, "cat");
    }

    #[test]
    fn arrivee_sur_un_autre_ecran() {
        // Même échelle : l'avatar (200) centré dans sa fenêtre (1000 × 700).
        assert_eq!(super::landing((1000, 700), 200.0, 1.0, 1.0), (200, (400, 250)));
        // De 100 % à 150 %, et retour : tout grandit ou rapetisse d'autant.
        assert_eq!(super::landing((1000, 700), 200.0, 1.0, 1.5), (300, (600, 375)));
        assert_eq!(super::landing((1500, 1050), 200.0, 1.5, 1.0), (200, (400, 250)));
    }

    /// Les émotions de `state` sont celles de `FACES` (les 15 expressions des personnages).
    #[test]
    fn emotions_de_state() {
        let faces: Vec<&str> = super::FACES.iter().map(|(n, _)| *n).collect();
        assert_eq!(relay::EMOTIONS, faces.as_slice());
    }

    #[test]
    fn carte_de_saisie_en_ligne_de_commande() {
        fr();
        let Some(Command::Ask { input: Some(field), choices, seconds, focus, submit, .. }) =
            parse_command(&args("pooka-app ask --input choice --value beta --submit Enregistrer --focus -- stable beta off"))
        else {
            panic!("carte de saisie attendue");
        };
        assert_eq!(field.kind, "choice");
        assert_eq!(field.value, Some("beta".into()));
        assert_eq!(field.options, vec!["stable", "beta", "off"]);
        assert!(choices.is_empty() && focus && submit.as_deref() == Some("Enregistrer"));
        assert_eq!(seconds, super::INPUT_SECONDS);
        let Some(Command::Ask { input: Some(field), .. }) = parse_command(&args("pooka-app ask --input number --min 1 --max 10 --step 0.5")) else {
            panic!("carte de saisie attendue");
        };
        assert_eq!((field.min, field.max, field.step), (Some(1.0), Some(10.0), Some(0.5)));
        // Sans --input : les boutons Oui / Non, comme avant.
        let Some(Command::Ask { input: None, choices, .. }) = parse_command(&args("pooka-app ask --title Q")) else { panic!() };
        assert_eq!(choices, vec!["Oui", "Non"]);
    }

    #[test]
    fn un_secret_n_arrive_jamais_a_la_page() {
        let secret = |value: Option<serde_json::Value>| Field { kind: "secret".into(), value, ..Default::default() }.masked();
        let shown = secret(Some("jeton".into()));
        assert!(shown.value.is_none() && shown.set);
        assert!(!secret(Some("".into())).set && !secret(None).set);
        let text = Field { kind: "text".into(), value: Some("MAISON".into()), ..Default::default() }.masked();
        assert_eq!(text.value, Some("MAISON".into()));
        let cmd = parse_command(&args("pooka-app ask --input secret --value jeton")).unwrap().masked();
        assert!(!serde_json::to_string(&cmd).unwrap().contains("jeton"));
    }

    #[test]
    fn valeur_saisie_dans_la_reponse() {
        assert_eq!(relay::input_value(r#"{"value":"abc"}"#).as_deref(), Some("abc"));
        assert_eq!(relay::input_value(r#"{"value":""}"#).as_deref(), Some(""));
        assert_eq!(relay::input_value(r#"{"value":42.5}"#).as_deref(), Some("42.5"));
        assert_eq!(relay::input_value(r#"{"value":false}"#).as_deref(), Some("false"));
        assert_eq!(relay::input_value(r#"{"value":null}"#), None);
        assert_eq!(relay::input_value("Oui"), None);
    }

    #[test]
    fn valeurs_de_progress() {
        assert_eq!(parse_progress("0.25"), Some((Some(0.25), None)));
        assert_eq!(parse_progress("42%"), Some((Some(0.42), None)));
        assert_eq!(parse_progress("30/120"), Some((Some(0.25), Some("30 / 120".into()))));
        assert_eq!(parse_progress("-"), Some((None, None)));
        assert_eq!(parse_progress("abc"), None);
    }

    #[test]
    fn tailles_de_resize() {
        assert_eq!(parse_size("200"), Some((200.0, false)));
        assert_eq!(parse_size("150%"), Some((150.0, true)));
        assert_eq!(parse_size("62.5 %"), Some((62.5, true)));
        assert_eq!(parse_size("0"), None);
        assert_eq!(parse_size("-20"), None);
        assert_eq!(parse_size("grand"), None);
        assert!(matches!(parse_command(&args("pooka-app -p dragon resize 50%")), Some(Command::Resize { size: 50.0, relative: true })));
        assert!(parse_command(&args("pooka-app resize")).is_none());
    }
}

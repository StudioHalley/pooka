//! Menu des fichiers déposés sur l'avatar : on y dépose des fichiers ou des dossiers, et le menu
//! de l'avatar (le même, avec une autre liste) propose ce qu'on peut en faire. Le cœur ne sait
//! rien faire lui-même : les actions viennent des plugins et de config.yaml, et chacune dit à quoi
//! elle s'applique (`Filter`). Seules celles qui acceptent tout le dépôt sont proposées.
//!
//! - Actions d'un plugin : notification `notifications/pooka/files` `{ items: [{ id, label, ext?,
//!   dirs?, files?, single?, inside? }] }`, qui remplace celles du plugin (voir `Filter`). Le choix
//!   appelle son outil `pooka_files`, `{ action, paths }`. Elles disparaissent avec le plugin.
//! - Actions à soi : section `files:` de config.yaml, comme le menu « Raccourcis » (`app` et
//!   `args`, ou `terminal`), avec les mêmes filtres. Dans `args` et `terminal`, `{path}` devient le
//!   premier chemin, `{paths}` tous, `{dir}` le dossier du premier ; sans aucun des trois, les
//!   chemins s'ajoutent à la fin des `args`. Au terminal, chaque chemin est entre apostrophes
//!   (PowerShell, nushell, bash et zsh les prennent tels quels) ; une apostrophe dans un chemin
//!   est doublée, comme le veut PowerShell.
//!
//! ```yaml
//! files:
//!   - label: Ouvrir dans VS Code
//!     app: code
//!     dirs: true
//!   - label: Lignes du fichier
//!     terminal: (Get-Content {path}).Count
//!     single: true
//! ```
//!
//! Ids `files:<n>` : n-ième action du dernier menu, gardée avec les chemins (`Dropped`) jusqu'au
//! dépôt suivant.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pooka_i18n::t;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::{Command, MenuEntry};

fn yes() -> bool {
    true
}

/// À quoi s'applique une action. Tous les éléments déposés doivent convenir.
#[derive(Deserialize, Clone, Debug)]
pub struct Filter {
    /// Extensions acceptées, sans point (`png`, `md`…) ; vide : toutes. Les dossiers n'en ont pas.
    #[serde(default)]
    pub ext: Vec<String>,
    /// Accepte les dossiers.
    #[serde(default)]
    pub dirs: bool,
    /// Accepte les fichiers.
    #[serde(default = "yes")]
    pub files: bool,
    /// Un seul élément à la fois.
    #[serde(default)]
    pub single: bool,
    /// Chaque élément contient l'un de ces noms (un dossier), ou est sous un dossier qui le contient
    /// (`.git` : dans un dépôt, ou le dépôt lui-même).
    #[serde(default)]
    pub inside: Vec<String>,
}

impl Filter {
    pub fn accepts(&self, paths: &[PathBuf]) -> bool {
        !paths.is_empty() && !(self.single && paths.len() > 1) && paths.iter().all(|p| self.accepts_one(p))
    }

    fn accepts_one(&self, path: &Path) -> bool {
        let kind_ok = if path.is_dir() {
            self.dirs
        } else {
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            self.files && (self.ext.is_empty() || self.ext.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext)))
        };
        kind_ok && (self.inside.is_empty() || path.ancestors().any(|dir| self.inside.iter().any(|m| dir.join(m).exists())))
    }
}

/// Action déclarée par un plugin.
#[derive(Deserialize, Clone, Debug)]
pub struct PluginAction {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub filter: Filter,
}

/// Action de la section `files:` de config.yaml.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ConfigAction {
    label: String,
    app: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    terminal: Option<String>,
    // Les filtres, un à un : `deny_unknown_fields` ne va pas avec `flatten`.
    #[serde(default)]
    ext: Vec<String>,
    #[serde(default)]
    dirs: bool,
    #[serde(default = "yes")]
    files: bool,
    #[serde(default)]
    single: bool,
    #[serde(default)]
    inside: Vec<String>,
}

impl ConfigAction {
    fn filter(&self) -> Filter {
        Filter { ext: self.ext.clone(), dirs: self.dirs, files: self.files, single: self.single, inside: self.inside.clone() }
    }
}

/// Ce que fait une action proposée.
#[derive(Clone)]
enum Choice {
    Plugin { plugin: String, id: String },
    Config(ConfigAction),
}

/// Le dernier dépôt : ses chemins, et les actions proposées dans le menu.
#[derive(Default)]
pub struct Dropped(Mutex<(Vec<PathBuf>, Vec<(String, Choice)>)>);

/// Titre et éléments du menu des fichiers.
#[derive(Serialize)]
pub struct DropMenu {
    heading: String,
    entries: Vec<MenuEntry>,
}

/// Des fichiers ou des dossiers ont été déposés : les actions qui s'appliquent sont retenues, et
/// la page ouvre le menu (`drop_menu`, puis `open_drop_menu`). Aucune : l'avatar le dit.
pub fn dropped<R: Runtime>(app: &AppHandle<R>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let mut choices: Vec<(String, Choice)> = Vec::new();
    let host = app.state::<Arc<super::plugins::Host>>();
    for (plugin, actions) in host.file_actions() {
        for action in actions.into_iter().filter(|a| a.filter.accepts(&paths)) {
            choices.push((action.label, Choice::Plugin { plugin: plugin.clone(), id: action.id }));
        }
    }
    let config = super::load_config().ok().and_then(|c| c.files).unwrap_or_default();
    for action in config.into_iter().filter(|a| a.filter().accepts(&paths)) {
        choices.push((action.label.clone(), Choice::Config(action)));
    }
    if choices.is_empty() {
        super::run_command(app, Command::Say { text: t!("drop-nothing"), emotion: Some("thinking".into()) });
        return;
    }
    *app.state::<Dropped>().0.lock().unwrap() = (paths, choices);
    let _ = app.emit("drop_menu", ());
}

/// Le menu des fichiers déposés : leur nom (ou leur nombre) en titre, et les actions.
pub fn menu(dropped: &Dropped) -> DropMenu {
    let (paths, choices) = &*dropped.0.lock().unwrap();
    let heading = match paths.as_slice() {
        [one] => one.file_name().map_or_else(|| one.display().to_string(), |n| n.to_string_lossy().into_owned()),
        many => t!("drop-heading", count = many.len()),
    };
    let entries = choices.iter().enumerate().map(|(i, (label, _))| MenuEntry::action(format!("files:{i}"), label.clone())).collect();
    DropMenu { heading, entries }
}

/// Exécute l'action `files:<n>` du dernier menu ; une erreur est dite par l'avatar.
pub fn run<R: Runtime>(app: &AppHandle<R>, index: &str) {
    let state = app.state::<Dropped>();
    let found = {
        let (paths, choices) = &*state.0.lock().unwrap();
        index.parse::<usize>().ok().and_then(|i| choices.get(i)).map(|(label, choice)| (paths.clone(), label.clone(), choice.clone()))
    };
    let Some((paths, label, choice)) = found else { return };
    let done = match choice {
        Choice::Plugin { plugin, id } => {
            let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            app.state::<Arc<super::plugins::Host>>().files(&plugin, &id, &paths);
            Ok(())
        }
        Choice::Config(action) => run_config(app, &action, &paths),
    };
    if let Err(e) = done {
        super::run_command(app, Command::Say { text: t!("error-in", what = label.as_str(), error = e), emotion: Some("sad".into()) });
    }
}

fn run_config<R: Runtime>(app: &AppHandle<R>, action: &ConfigAction, paths: &[PathBuf]) -> Result<(), String> {
    if let Some(program) = &action.app {
        super::usermenu::launch(program, &fill_args(&action.args, paths)).map_err(|e| e.to_string())
    } else if let Some(command) = &action.terminal {
        let host = app.state::<Arc<super::plugins::Host>>();
        if host.delegate("terminal", &fill_command(command, paths)) {
            Ok(())
        } else {
            Err(t!("usermenu-no-terminal"))
        }
    } else {
        Err(t!("usermenu-does-nothing", label = action.label.as_str()))
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn first_dir(paths: &[PathBuf]) -> String {
    paths.first().and_then(|p| p.parent()).map(text).unwrap_or_default()
}

/// Arguments d'un programme : `{path}`, `{dir}` remplacés ; un argument `{paths}` devient un
/// argument par chemin ; sans aucun des trois, les chemins à la fin.
fn fill_args(args: &[String], paths: &[PathBuf]) -> Vec<String> {
    let placed = args.iter().any(|a| a.contains("{path}") || a.contains("{paths}") || a.contains("{dir}"));
    let mut out = Vec::new();
    for arg in args {
        if arg == "{paths}" {
            out.extend(paths.iter().map(|p| text(p)));
        } else {
            let first = paths.first().map(|p| text(p)).unwrap_or_default();
            out.push(arg.replace("{paths}", &paths.iter().map(|p| text(p)).collect::<Vec<_>>().join(" ")).replace("{path}", &first).replace("{dir}", &first_dir(paths)));
        }
    }
    if !placed {
        out.extend(paths.iter().map(|p| text(p)));
    }
    out
}

/// Entre apostrophes, comme les prennent PowerShell, nushell, bash et zsh. Une apostrophe dedans
/// est doublée sous Windows, à la façon de PowerShell (son shell par défaut) ; ailleurs, où c'est
/// `$SHELL`, elle sort des apostrophes, à la façon de sh (`'l'\''été'`).
fn quote(s: &str) -> String {
    let inner = if cfg!(windows) { "''" } else { r"'\''" };
    format!("'{}'", s.replace('\'', inner))
}

/// Commande pour le terminal : chaque chemin entre apostrophes.
fn fill_command(command: &str, paths: &[PathBuf]) -> String {
    let all = paths.iter().map(|p| quote(&text(p))).collect::<Vec<_>>().join(" ");
    let first = paths.first().map(|p| quote(&text(p))).unwrap_or_default();
    command.replace("{paths}", &all).replace("{path}", &first).replace("{dir}", &quote(&first_dir(paths)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(json: &str) -> Filter {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn filtres() {
        let dir = std::env::temp_dir().join(format!("pooka-files-{}", std::process::id()));
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        let (md, png, outside) = (repo.join("src").join("Lisez-moi.MD"), repo.join("a.png"), dir.join("b.png"));
        for f in [&md, &png, &outside] {
            std::fs::write(f, "x").unwrap();
        }
        let src = repo.join("src");

        // Par défaut : tous les fichiers, pas les dossiers.
        let any = filter("{}");
        assert!(any.accepts(&[md.clone(), png.clone()]));
        assert!(!any.accepts(&[src.clone()]));
        assert!(!any.accepts(&[]));
        // Extensions, sans tenir compte de la casse ni du point.
        let markdown = filter(r#"{ "ext": ["md", ".markdown"] }"#);
        assert!(markdown.accepts(&[md.clone()]));
        assert!(!markdown.accepts(&[md.clone(), png.clone()]));
        // Dossiers seulement, un seul à la fois.
        let folder = filter(r#"{ "dirs": true, "files": false, "single": true }"#);
        assert!(folder.accepts(&[src.clone()]));
        assert!(!folder.accepts(&[src.clone(), repo.clone()]));
        assert!(!folder.accepts(&[md.clone()]));
        // Dans un dépôt git.
        let git = filter(r#"{ "dirs": true, "inside": [".git"] }"#);
        assert!(git.accepts(&[md.clone(), src.clone(), png.clone(), repo.clone()]));
        assert!(!git.accepts(&[outside.clone()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chemins_dans_les_commandes() {
        // Chemins de l'OS qui compile le test : `{dir}` en prend le dossier.
        let (a, d, dir) = if cfg!(windows) { (r"C:\a b\c.md", r"C:\l'été\d.md", r"C:\a b") } else { ("/a b/c.md", "/l'été/d.md", "/a b") };
        let paths = vec![PathBuf::from(a), PathBuf::from(d)];
        let quoted = if cfg!(windows) { r"'C:\l''été\d.md'" } else { r"'/l'\''été/d.md'" };
        assert_eq!(fill_command("code {path}", &paths), format!("code '{a}'"));
        assert_eq!(fill_command("ls {dir}; wc {paths}", &paths), format!("ls '{dir}'; wc '{a}' {quoted}"));
        assert_eq!(fill_args(&[], &paths), vec![a.to_string(), d.to_string()]);
        assert_eq!(fill_args(&["-g".into(), "{paths}".into(), "--wait".into()], &paths), vec!["-g", a, d, "--wait"]);
        assert_eq!(fill_args(&["--cwd={dir}".into()], &paths), vec![format!("--cwd={dir}")]);
    }
}

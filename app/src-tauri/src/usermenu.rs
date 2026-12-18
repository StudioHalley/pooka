//! Menu de l'utilisateur : section `menu:` de config.yaml, sous-menu « Raccourcis » en tête du menu
//! de l'avatar et du systray. Chaque élément fait une chose, ou ouvre un sous-menu (`items`, sur
//! autant de niveaux qu'on veut) :
//! - `app` (et `args`) : lance un programme, un document ou un raccourci. Sous macOS : une URL ou
//!   un chemin qui existe par `open`, un programme du PATH directement (`code`), sinon un nom
//!   d'appli par `open -a` (`Safari`, `Visual Studio Code`) ;
//! - `url` : ouvre une adresse dans le navigateur par défaut ;
//! - `terminal` : tape la commande dans le terminal (le plugin qui fournit `terminal`).
//!
//! ```yaml
//! menu:
//!   - label: Notepad++
//!     app: C:/Program Files/Notepad++/notepad++.exe   # macOS : app: Safari
//!   - label: Dev
//!     items:
//!       - label: git pull Pooka
//!         terminal: git -C ~/projets/demo pull
//!   - label: Dashboard
//!     url: http://192.168.1.10:8087
//! ```
//!
//! Ids `user:<indices>` (`user:1.0` : premier élément du deuxième), relus dans config.yaml au moment
//! du choix : le fichier peut changer entre-temps sans relancer pooka.

use pooka_i18n::t;
use serde::Deserialize;
use tauri::{AppHandle, Manager, Runtime};

use super::{Command, MenuEntry};

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Item {
    label: String,
    app: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    url: Option<String>,
    terminal: Option<String>,
    #[serde(default)]
    items: Vec<Item>,
}

/// Éléments du sous-menu « Raccourcis », tirés de la section `menu:`.
pub fn entries(items: &[Item]) -> Vec<MenuEntry> {
    fn walk(items: &[Item], path: &str) -> Vec<MenuEntry> {
        items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let id = if path.is_empty() { i.to_string() } else { format!("{path}.{i}") };
                if item.items.is_empty() {
                    MenuEntry::action(format!("user:{id}"), item.label.clone())
                } else {
                    MenuEntry::submenu(item.label.clone(), walk(&item.items, &id))
                }
            })
            .collect()
    }
    walk(items, "")
}

/// Exécute l'élément `user:<indices>` ; une erreur est dite par l'avatar.
pub fn run<R: Runtime>(app: &AppHandle<R>, path: &str) {
    if let Err(e) = try_run(app, path) {
        super::run_command(app, Command::Say { text: e, emotion: Some("sad".into()) });
    }
}

fn try_run<R: Runtime>(app: &AppHandle<R>, path: &str) -> Result<(), String> {
    let config = super::load_config()?;
    let mut items = config.menu.unwrap_or_default();
    let mut item = None;
    for i in path.split('.') {
        let i: usize = i.parse().map_err(|_| t!("usermenu-unknown", path = path))?;
        let next = items.get(i).cloned().ok_or_else(|| t!("usermenu-changed"))?;
        items = next.items.clone();
        item = Some(next);
    }
    let item = item.ok_or_else(|| t!("usermenu-empty"))?;
    if let Some(program) = &item.app {
        let failed = |e: std::io::Error| t!("error-in", what = item.label.as_str(), error = e.to_string());
        launch(program, &item.args).map_err(failed)
    } else if let Some(url) = &item.url {
        launch(url, &[]).map_err(|e| t!("error-in", what = item.label.as_str(), error = e.to_string()))
    } else if let Some(command) = &item.terminal {
        let host = app.state::<std::sync::Arc<super::plugins::Host>>();
        if host.delegate("terminal", command) {
            Ok(())
        } else {
            Err(t!("usermenu-no-terminal"))
        }
    } else {
        Err(t!("usermenu-does-nothing", label = item.label.as_str()))
    }
}

/// Lance un programme, un document, un raccourci ou une adresse, comme un double-clic.
#[cfg(windows)]
pub fn launch(target: &str, args: &[String]) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    // `start` trouve aussi ce que le PATH seul ne trouve pas (`code`, raccourcis, documents, URL).
    let quote = |s: &str| if s.contains(' ') && !s.starts_with('"') { format!("\"{s}\"") } else { s.to_string() };
    let line = std::iter::once(quote(target)).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ");
    let mut cmd = std::process::Command::new("cmd");
    cmd.raw_arg(format!("/C start \"\" {line}"));
    super::platform::no_window(&mut cmd);
    cmd.spawn().map(|_| ())
}

#[cfg(target_os = "macos")]
pub fn launch(target: &str, args: &[String]) -> std::io::Result<()> {
    let path = std::path::Path::new(target);
    // Un programme du PATH (`code`, `nu`…) : lancé tel quel, sans passer par Terminal.
    if !target.contains('/') && !target.contains("://") {
        if let Some(program) = in_path(target) {
            return std::process::Command::new(program).args(args).spawn().map(|_| ());
        }
    }
    let mut cmd = std::process::Command::new("open");
    // Ni URL ni chemin qui existe : un nom d'appli (« Safari »).
    if !target.contains("://") && !path.exists() {
        cmd.arg("-a");
    }
    cmd.arg(target);
    if !args.is_empty() {
        cmd.arg("--args").args(args);
    }
    cmd.spawn().map(|_| ())
}

/// Le fichier exécutable `name` du premier dossier du PATH qui en a un.
#[cfg(target_os = "macos")]
fn in_path(name: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn launch(target: &str, args: &[String]) -> std::io::Result<()> {
    if target.contains("://") {
        return std::process::Command::new("xdg-open").arg(target).spawn().map(|_| ());
    }
    std::process::Command::new(target).args(args).spawn().map(|_| ())
}

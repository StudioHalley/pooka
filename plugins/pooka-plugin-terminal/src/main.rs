//! Plugin Pooka : le shell du terminal de l'avatar (pseudo-terminal, crate `portable-pty` :
//! ConPTY sous Windows, PTY ailleurs).
//!
//! Lancé par l'hôte de plugins de Pooka (JSON-RPC sur stdio, dans le format de MCP). Il annonce
//! qu'il fournit `terminal` : le cœur affiche la fenêtre (xterm.js) et lui relaie touches et taille ;
//! lui fait tourner le shell et renvoie sa sortie (voir terminal.rs dans le cœur).
//! - « Terminal » au menu de l'avatar ouvre la fenêtre ;
//! - un élément `terminal:` du menu de config.yaml y tape sa commande (outil `pooka_run`).
//!
//! Plusieurs terminaux, un par onglet de la fenêtre : chacun a son numéro (`id` des notifications,
//! 1 quand il manque) et son shell. Le premier démarre avec le plugin et reçoit les commandes du
//! menu ; un autre démarre quand le cœur lui envoie sa taille ou une touche, et s'arrête sur
//! `notifications/pooka/terminal_close`. Si un shell se termine (`exit`), une touche en relance un.
//!
//! Réglages (entrée `plugins:` de config.yaml, reçus dans POOKA_PLUGIN_SETTINGS) :
//!   shell  programme du shell (facultatif : `nu`, `pwsh`, chemin complet…) ; par défaut
//!          PowerShell sous Windows, `$SHELL` ailleurs
//!   args   arguments du shell (facultatif)
//!   cwd    dossier de départ (facultatif ; par défaut le dossier personnel)

use std::collections::BTreeMap;
use std::io::{BufRead, Read, Write};
use std::sync::{Arc, Mutex};

use base64::Engine;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use pooka_i18n::t;
use serde_json::{json, Value};

fn send(msg: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}").and_then(|_| out.flush());
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

/// Le premier terminal : celui des commandes du menu, et celui d'un message sans numéro.
const MAIN: u64 = 1;

/// Octets de sortie du terminal `id` vers sa fenêtre.
fn output(id: u64, bytes: &[u8]) {
    notify("notifications/pooka/terminal", json!({ "id": id, "data": base64::engine::general_purpose::STANDARD.encode(bytes) }));
}

/// Ligne de message de Pooka dans le terminal `id` (en gris), hors du shell.
fn message(id: u64, text: &str) {
    output(id, format!("\r\n\x1b[90m[pooka] {text}\x1b[0m\r\n").as_bytes());
}

/// Ouvre la fenêtre, sur l'onglet du terminal `id` (sans numéro : sur le dernier terminal ouvert).
fn show(id: Option<u64>) {
    notify("notifications/pooka/terminal", json!({ "id": id, "show": true }));
}

struct Settings {
    shell: Option<String>,
    args: Vec<String>,
    cwd: Option<String>,
}

struct Session {
    /// Numéro du shell : la fin d'un ancien shell ne doit pas fermer le suivant.
    generation: u64,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

struct Terminal {
    id: u64,
    settings: Arc<Settings>,
    session: Mutex<Option<Session>>,
    size: Mutex<PtySize>,
    generation: Mutex<u64>,
}

impl Terminal {
    fn command(&self) -> CommandBuilder {
        let mut cmd = match &self.settings.shell {
            Some(shell) => CommandBuilder::new(shell),
            None if cfg!(windows) => CommandBuilder::new("powershell.exe"),
            None => CommandBuilder::new_default_prog(),
        };
        cmd.args(&self.settings.args);
        if let Some(dir) = self.settings.cwd.clone().or_else(|| dirs::home_dir().map(|d| d.to_string_lossy().into_owned())) {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd
    }

    /// Démarre un shell, s'il n'y en a pas déjà un.
    fn ensure(self: &Arc<Self>) -> Result<(), String> {
        let mut session = self.session.lock().unwrap();
        if session.is_some() {
            return Ok(());
        }
        let size = *self.size.lock().unwrap();
        let pair = native_pty_system().openpty(size).map_err(|e| e.to_string())?;
        let shell = self.settings.shell.clone().unwrap_or_else(|| t!("default-shell"));
        let mut child = pair.slave.spawn_command(self.command()).map_err(|e| t!("shell-failed", shell = shell, error = e.to_string()))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let id = self.id;
        let generation = {
            let mut g = self.generation.lock().unwrap();
            *g += 1;
            *g
        };
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                output(id, &buf[..n]);
            }
        });
        let killer = child.clone_killer();
        let this = self.clone();
        std::thread::spawn(move || {
            let status = child.wait();
            let mut session = this.session.lock().unwrap();
            if session.as_ref().is_some_and(|s| s.generation == generation) {
                // Fermer le pseudo-terminal termine la lecture de sa sortie.
                *session = None;
                let code = status.map(|s| s.exit_code()).unwrap_or(1);
                message(this.id, &t!("shell-ended", code = code));
            }
        });
        *session = Some(Session { generation, master: pair.master, writer, killer });
        Ok(())
    }

    /// Touches de la fenêtre ; relance le shell s'il s'était terminé.
    fn input(self: &Arc<Self>, data: &str) {
        let restarting = self.session.lock().unwrap().is_none();
        if let Err(e) = self.ensure() {
            message(self.id, &e);
            return;
        }
        if restarting {
            return;
        }
        if let Some(s) = self.session.lock().unwrap().as_mut() {
            let _ = s.writer.write_all(data.as_bytes()).and_then(|_| s.writer.flush());
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        let size = PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 };
        *self.size.lock().unwrap() = size;
        if let Some(s) = self.session.lock().unwrap().as_ref() {
            let _ = s.master.resize(size);
        }
    }

    /// Commande du menu : tapée dans le shell, fenêtre ouverte.
    fn run(self: &Arc<Self>, command: &str) -> Result<String, String> {
        self.ensure()?;
        show(Some(self.id));
        let mut session = self.session.lock().unwrap();
        let s = session.as_mut().ok_or("shell indisponible")?;
        s.writer.write_all(format!("{command}\r").as_bytes()).and_then(|_| s.writer.flush()).map_err(|e| e.to_string())?;
        Ok(format!("« {command} » envoyée au terminal."))
    }

    fn stop(&self) {
        if let Some(mut s) = self.session.lock().unwrap().take() {
            let _ = s.killer.kill();
        }
    }
}

/// Les terminaux ouverts, par numéro.
struct Shells {
    settings: Arc<Settings>,
    list: Mutex<BTreeMap<u64, Arc<Terminal>>>,
}

impl Shells {
    /// Le terminal `id`, et s'il vient d'être créé (sans shell encore). Un numéro inconnu en crée un :
    /// le cœur ouvre ainsi un onglet, et après une relance du plugin, ses onglets retrouvent un shell.
    fn get(&self, id: u64) -> (Arc<Terminal>, bool) {
        let mut list = self.list.lock().unwrap();
        if let Some(term) = list.get(&id) {
            return (term.clone(), false);
        }
        let term = Arc::new(Terminal {
            id,
            settings: self.settings.clone(),
            session: Mutex::new(None),
            size: Mutex::new(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 }),
            generation: Mutex::new(0),
        });
        list.insert(id, term.clone());
        (term, true)
    }

    /// Ferme l'onglet `id` : son shell s'arrête.
    fn close(&self, id: u64) {
        let term = self.list.lock().unwrap().remove(&id);
        if let Some(term) = term {
            term.stop();
        }
    }

    fn stop(&self) {
        let list = std::mem::take(&mut *self.list.lock().unwrap());
        for term in list.values() {
            term.stop();
        }
    }
}

fn tool_result(done: Result<String, String>) -> Value {
    let (text, error) = match done {
        Ok(t) => (t, false),
        Err(t) => (t, true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": error })
}

/// Répond aux requêtes de Pooka jusqu'à la fermeture de l'entrée.
fn serve(shells: &Shells) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let params = &msg["params"];
        let method = msg["method"].as_str().unwrap_or_default();
        let Some(id) = msg.get("id").cloned() else {
            // Notifications du cœur : touches et taille d'un onglet, fermeture d'un onglet.
            let term = params["id"].as_u64().unwrap_or(MAIN);
            match method {
                "notifications/pooka/terminal_input" => shells.get(term).0.input(params["data"].as_str().unwrap_or_default()),
                "notifications/pooka/terminal_resize" => {
                    let (term, created) = shells.get(term);
                    term.resize(params["cols"].as_u64().unwrap_or(80) as u16, params["rows"].as_u64().unwrap_or(24) as u16);
                    // Un nouvel onglet : son shell démarre à sa taille.
                    if created {
                        if let Err(e) = term.ensure() {
                            message(term.id, &e);
                        }
                    }
                }
                "notifications/pooka/terminal_close" => shells.close(term),
                _ => {}
            }
            continue;
        };
        let result = match method {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pooka-plugin-terminal", "version": env!("CARGO_PKG_VERSION") },
            }),
            "tools/list" => json!({ "tools": [
                {
                    "name": "pooka_menu",
                    "description": "Choix d'un élément du menu de l'avatar.",
                    "inputSchema": { "type": "object", "properties": { "item": { "type": "string" } } },
                },
                {
                    "name": "pooka_run",
                    "description": "Tape une commande dans le terminal et l'ouvre.",
                    "inputSchema": { "type": "object", "properties": { "kind": { "type": "string" }, "command": { "type": "string" } } },
                },
            ] }),
            "tools/call" => {
                let args = &params["arguments"];
                let main = shells.get(MAIN).0;
                tool_result(match params["name"].as_str().unwrap_or_default() {
                    "pooka_menu" => main.ensure().map(|_| {
                        show(None);
                        "Terminal ouvert.".into()
                    }),
                    "pooka_run" => main.run(args["command"].as_str().unwrap_or_default()),
                    other => Err(format!("outil inconnu : {other}")),
                })
            }
            "ping" => json!({}),
            other => {
                send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Méthode inconnue : {other}") } }));
                continue;
            }
        };
        send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }
}

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    // Réglages proposés au menu « Réglages » de pooka. Les changer relance le plugin, donc le shell.
    let shell = if cfg!(windows) { "PowerShell" } else { "$SHELL" };
    notify("notifications/pooka/settings", json!({ "label": t!("settings-label"), "items": [
        { "key": "shell", "label": t!("setting-shell"), "type": "text", "default": shell, "placeholder": "nu, pwsh, bash…", "help": t!("setting-shell-help") },
        { "key": "args", "label": t!("setting-args"), "type": "list", "placeholder": "-NoLogo", "help": t!("setting-args-help") },
        { "key": "cwd", "label": t!("setting-cwd"), "type": "text", "default": t!("setting-cwd-default") },
    ] }));
    let settings: Value = std::env::var("POOKA_PLUGIN_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let text = |k: &str| settings[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let settings = Arc::new(Settings {
        shell: text("shell"),
        args: settings["args"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
        cwd: text("cwd"),
    });
    let shells = Shells { settings, list: Mutex::new(BTreeMap::new()) };
    notify("notifications/pooka/provides", json!({ "kinds": ["terminal"] }));
    notify("notifications/pooka/menu", json!({ "items": [{ "id": "open", "label": t!("menu-terminal") }] }));
    if let Err(e) = shells.get(MAIN).0.ensure() {
        eprintln!("{e}");
        message(MAIN, &t!("check-shell", error = e));
    }
    serve(&shells);
    shells.stop();
}

#[cfg(test)]
mod tests {
    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

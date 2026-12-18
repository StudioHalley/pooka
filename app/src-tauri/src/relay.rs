//! Commandes relayées à l'avatar : `pooka-app say …` relancé avec ses arguments est exécuté par
//! l'instance ouverte ; s'il n'y en a pas, il devient l'avatar. Partagé par `pooka-app` et
//! `pooka-mcp` (qui l'inclut par `#[path]`) : entre eux, le contrat est la ligne de commande de
//! `pooka-app`.

use std::path::Path;
use std::time::Duration;

/// Préfixe des fichiers de réponse de `ask`, dans le dossier temporaire.
pub const REPLY_PREFIX: &str = "pooka-ask-";

/// Les expressions des personnages, passées à la macro `$then` : une seule liste pour les
/// variantes de Pooka, le personnage intégré (`FACES` de pooka-app) et les outils de pooka-mcp.
macro_rules! with_emotions {
    ($then:ident) => {
        $then![
            "neutral", "happy", "joy", "sad", "angry", "surprised", "sleepy", "blink", "wink", "love", "dizzy",
            "look_left", "look_right", "suspicious", "thinking",
        ]
    };
}

/// Relance `app` avec ces arguments (sans l'exécutable), sans attendre, détaché de nous : s'il
/// devient l'avatar, il survit à la fin de l'appelant (un hook de Claude Code, par exemple).
pub fn relay(app: &Path, args: &[String]) -> std::io::Result<()> {
    // L'instance lancée peut rester ouverte : elle ne doit pas garder notre sortie standard, que
    // l'appelant lit jusqu'à la fin.
    keep_std_handles();
    let mut command = std::process::Command::new(app);
    command.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    detach(&mut command);
    command.spawn().map(|_| ())
}

/// Sans console ni groupe de processus en commun avec nous.
#[cfg(windows)]
fn detach(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(unix)]
fn detach(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(any(windows, unix)))]
fn detach(_command: &mut std::process::Command) {}

/// Pose une question à l'avatar et attend le choix ; `None` si la carte est fermée ou le délai
/// écoulé. `before` : arguments placés avant `ask` (`-p profil`), `ask` : ceux qui suivent.
/// La réponse revient par un fichier `pooka-ask-*` du dossier temporaire ; celle d'une carte de
/// saisie se lit avec `input_value`.
pub fn ask_blocking(app: &Path, before: &[String], ask: &[String], seconds: f64) -> Option<String> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let reply = std::env::temp_dir().join(format!("{REPLY_PREFIX}{}-{nanos}.txt", std::process::id()));
    let args: Vec<String> = before
        .iter()
        .cloned()
        .chain(["ask".to_string(), "--reply".to_string(), reply.to_string_lossy().into_owned()])
        .chain(ask.iter().cloned())
        .collect();
    relay(app, &args).ok()?;
    // Marge pour le lancement à froid de l'avatar.
    let deadline = std::time::Instant::now() + Duration::from_secs_f64(seconds + 5.0);
    while std::time::Instant::now() < deadline {
        if let Ok(choice) = std::fs::read_to_string(&reply) {
            let _ = std::fs::remove_file(&reply);
            return Some(choice).filter(|c| !c.is_empty());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// Valeur saisie dans la réponse d'une carte de saisie (`ask --input`), `{"value": …}`, en texte
/// (`true`, `42`…). `None` sans valeur.
pub fn input_value(reply: &str) -> Option<String> {
    match serde_json::from_str::<serde_json::Value>(reply).ok()?.get("value")? {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Null => None,
        value => Some(value.to_string()),
    }
}

/// Nos handles d'entrée et de sortie ne passent pas aux processus qu'on lance : sous Windows,
/// `Command` transmet tous les handles héritables, même avec des `Stdio::null()`.
#[cfg(windows)]
fn keep_std_handles() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for std in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe { SetHandleInformation(GetStdHandle(std), HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(not(windows))]
fn keep_std_handles() {}

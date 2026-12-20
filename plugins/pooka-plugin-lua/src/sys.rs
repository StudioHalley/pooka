//! Ce que les scripts demandent au système : lancer une commande, ouvrir un fichier ou une adresse,
//! le presse-papiers, le web.

use std::process::{Command, Stdio};
use std::time::Duration;

/// Attente la plus longue d'une requête web.
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

/// La commande, passée au shell du système (`cmd /C` sous Windows, `sh -c` ailleurs), sans
/// fenêtre de console.
fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// CREATE_NO_WINDOW : pas de console qui clignote.
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").raw_arg(command).creation_flags(NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(command);
        cmd
    }
}

/// `run(cmd)` : lance la commande et n'attend pas.
pub fn run(command: &str) -> Result<(), String> {
    shell(command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| format!("run : {e}"))
}

/// `exec(cmd)` : lance la commande et attend sa fin ; renvoie sa sortie et son code de retour.
pub fn exec(command: &str) -> Result<(String, i32), String> {
    let out = shell(command).stdin(Stdio::null()).output().map_err(|e| format!("exec : {e}"))?;
    Ok((String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code().unwrap_or(-1)))
}

/// `open(cible)` : un fichier, un dossier ou une adresse, avec l'appli par défaut.
pub fn open(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        // `start "" "cible"` : la cible peut avoir des espaces.
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").raw_arg(format!("start \"\" \"{target}\"")).creation_flags(0x0800_0000);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut cmd = Command::new("open");
        cmd.arg(target);
        cmd
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(target);
        cmd
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| format!("open : {e}"))
}

pub fn clipboard_get() -> Result<String, String> {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).map_err(|e| format!("clipboard.get : {e}"))
}

pub fn clipboard_set(text: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| format!("clipboard.set : {e}"))
}

/// `http.get` / `http.post` : le corps de la réponse et son statut (une erreur 404 n'est pas une
/// erreur Lua : le script lit le statut). Le réseau en panne, lui, en est une.
pub fn http(method: &str, url: &str, body: Option<String>, headers: &[(String, String)]) -> Result<(String, u16), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(HTTP_TIMEOUT)).http_status_as_error(false).build().into();
    let fail = |e: ureq::Error| format!("http : {e}");
    let mut response = match method {
        "POST" => {
            let mut request = agent.post(url);
            for (k, v) in headers {
                request = request.header(k, v);
            }
            request.send(body.unwrap_or_default()).map_err(fail)?
        }
        _ => {
            let mut request = agent.get(url);
            for (k, v) in headers {
                request = request.header(k, v);
            }
            request.call().map_err(fail)?
        }
    };
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(fail)?;
    Ok((text, status))
}

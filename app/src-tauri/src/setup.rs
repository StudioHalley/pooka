//! pooka-app installé dans le système de l'utilisateur.
//! - `pooka-app setup install` et `setup uninstall`, lancés par l'installeur Windows (crochets
//!   NSIS, `windows/hooks.nsh`) : le dossier de Pooka dans le PATH de l'utilisateur (pour
//!   `pooka-app say …` et `pooka-mcp` dans un terminal, un script ou le plugin Claude Code), puis
//!   retiré, avec le lancement à l'ouverture de session. Le PATH est lu et réécrit ici plutôt que
//!   dans le script NSIS, dont les chaînes s'arrêtent à 1024 caractères : un long PATH y serait
//!   tronqué.
//! - Lancement à l'ouverture de session (`autostart`, `set_autostart`) : la valeur `pooka` de
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` sous Windows, le LaunchAgent
//!   `~/Library/LaunchAgents/com.studiohalley.pooka.plist` sous macOS. Proposé par l'avatar au premier
//!   lancement d'une copie installée (`installed`), réglé ensuite par le menu.
//! - Ménage des exe renommés par une mise à jour (`sweep`).
//! - macOS : `pooka-app` et `pooka-mcp` dans le PATH sans installeur (`link_commands`).

use std::path::{Path, PathBuf};

/// Code de sortie de `pooka-app setup <action>`.
pub fn run(action: Option<&str>) -> i32 {
    let Some(dir) = install_dir() else { return 1 };
    let dir = dir.to_string_lossy().into_owned();
    let done = match action {
        Some("install") => platform::change_path(|path| with_entry(path, &dir)),
        Some("uninstall") => {
            let path = platform::change_path(|path| without_entry(path, &dir));
            let autostart = platform::set_autostart(None);
            path.and(autostart)
        }
        _ => Err(pooka_i18n::t!("setup-usage")),
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("pooka-app setup : {e}");
            1
        }
    }
}

fn install_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Copie installée (par l'installeur Windows, ou un `Pooka.app` sur macOS), pas un build de
/// développement : seule elle propose le lancement à l'ouverture de session.
pub fn installed() -> bool {
    if cfg!(windows) {
        install_dir().is_some_and(|dir| dir.join("uninstall.exe").exists())
    } else if cfg!(target_os = "macos") {
        std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"))
    } else {
        false
    }
}

/// Pooka se lance à l'ouverture de session.
pub fn autostart() -> bool {
    platform::autostart()
}

/// Lance ce pooka-app à l'ouverture de session, ou plus du tout.
pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    platform::set_autostart(on.then_some(exe.as_path()))
}

/// Ménage au lancement : les exe qu'une mise à jour a renommés en `<nom>.exe.old` parce qu'ils
/// tournaient encore (voir `windows/hooks.nsh`). Ceux qui tournent toujours restent pour la fois
/// suivante.
pub fn sweep() {
    let Some(dir) = install_dir() else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.to_string_lossy().to_ascii_lowercase().ends_with(".exe.old") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Commandes livrées dans `Pooka.app`, à taper dans un terminal ou lancées par le plugin Claude Code.
#[cfg(target_os = "macos")]
const COMMANDS: [&str; 2] = ["pooka-app", "pooka-mcp"];

/// macOS : une copie installée (`Pooka.app`) met dans `~/.local/bin` (créé au besoin, dans le PATH
/// des shells courants) un lien vers chacune de ses commandes, refait à chaque lancement : il suit
/// l'appli quand elle change de place. Un fichier qui n'est pas un lien n'est jamais remplacé.
#[cfg(target_os = "macos")]
pub fn link_commands() {
    let (Some(dir), Some(home)) = (install_dir(), dirs::home_dir()) else { return };
    let bin = home.join(".local/bin");
    if std::fs::create_dir_all(&bin).is_err() {
        return;
    }
    for name in COMMANDS {
        let (target, link) = (dir.join(name), bin.join(name));
        if !target.exists() {
            continue;
        }
        match std::fs::symlink_metadata(&link) {
            Ok(meta) if !meta.file_type().is_symlink() => continue,
            Ok(_) if std::fs::read_link(&link).is_ok_and(|t| t == target) => continue,
            Ok(_) => {
                let _ = std::fs::remove_file(&link);
            }
            Err(_) => {}
        }
        if let Err(e) = std::os::unix::fs::symlink(&target, &link) {
            eprintln!("{} : {e}", link.display());
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn link_commands() {}

/// Même dossier, sans tenir compte des majuscules ni d'une barre finale.
fn same_dir(a: &str, b: &str) -> bool {
    let trim = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_string();
    trim(a).eq_ignore_ascii_case(&trim(b))
}

/// `path` avec `dir` à la fin ; `None` s'il y est déjà.
fn with_entry(path: &str, dir: &str) -> Option<String> {
    if path.split(';').any(|e| same_dir(e, dir)) {
        return None;
    }
    let path = path.trim_end_matches(';');
    Some(if path.is_empty() { dir.to_string() } else { format!("{path};{dir}") })
}

/// `path` sans `dir`, les autres entrées intactes ; `None` s'il n'y était pas.
fn without_entry(path: &str, dir: &str) -> Option<String> {
    let entries: Vec<&str> = path.split(';').collect();
    let kept: Vec<&str> = entries.iter().copied().filter(|e| !same_dir(e, dir)).collect();
    (kept.len() != entries.len()).then(|| kept.join(";"))
}

#[cfg(windows)]
mod platform {
    use std::path::Path;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ,
        REG_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

    const ENVIRONMENT: &str = "Environment";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "pooka";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Clé du registre de l'utilisateur, ouverte en lecture et en écriture.
    struct Key(HKEY);

    impl Key {
        fn open(subkey: &str) -> Result<Self, String> {
            let mut key: HKEY = std::ptr::null_mut();
            let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, KEY_READ | KEY_WRITE, &mut key) };
            if status != ERROR_SUCCESS {
                return Err(pooka_i18n::t!("registry-key-unreadable", key = subkey, status = status));
            }
            Ok(Self(key))
        }

        /// Valeur texte (`REG_SZ`, `REG_EXPAND_SZ`) et son type ; `None` si elle n'existe pas.
        fn get(&self, name: &str) -> Result<Option<(String, u32)>, String> {
            let name_w = wide(name);
            let (mut kind, mut size) = (0u32, 0u32);
            let status = unsafe { RegQueryValueExW(self.0, name_w.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut size) };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if status != ERROR_SUCCESS {
                return Err(pooka_i18n::t!("registry-unreadable", name = name, status = status));
            }
            if kind != REG_SZ && kind != REG_EXPAND_SZ {
                return Err(pooka_i18n::t!("registry-unexpected-type", name = name, kind = kind));
            }
            let mut buffer = vec![0u16; size as usize / 2 + 1];
            let mut bytes = (buffer.len() * 2) as u32;
            let status = unsafe { RegQueryValueExW(self.0, name_w.as_ptr(), std::ptr::null(), &mut kind, buffer.as_mut_ptr().cast(), &mut bytes) };
            if status != ERROR_SUCCESS {
                return Err(pooka_i18n::t!("registry-unreadable", name = name, status = status));
            }
            let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            // Strict : une valeur mal formée n'est pas réécrite à peu près.
            let text = String::from_utf16(&buffer[..len]).map_err(|_| pooka_i18n::t!("registry-malformed", name = name))?;
            Ok(Some((text, kind)))
        }

        fn set(&self, name: &str, value: &str, kind: u32) -> Result<(), String> {
            let data = wide(value);
            let status = unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, kind, data.as_ptr().cast(), (data.len() * 2) as u32) };
            if status != ERROR_SUCCESS {
                return Err(pooka_i18n::t!("registry-not-written", name = name, status = status));
            }
            Ok(())
        }

        /// Retire la valeur ; rien à faire si elle n'existe pas.
        fn delete(&self, name: &str) -> Result<(), String> {
            let status = unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) };
            if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
                return Err(pooka_i18n::t!("registry-not-removed", name = name, status = status));
            }
            Ok(())
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    /// Change le PATH de l'utilisateur (`HKCU\Environment`), en gardant son type (`REG_EXPAND_SZ`
    /// d'habitude, pour ses `%VARIABLES%`), puis prévient les applis ouvertes. `change` rend le
    /// nouveau PATH, ou `None` s'il n'y a rien à changer.
    pub fn change_path(change: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        let key = Key::open(ENVIRONMENT)?;
        let (current, kind) = key.get("Path")?.unwrap_or((String::new(), REG_EXPAND_SZ));
        let Some(new) = change(&current) else { return Ok(()) };
        key.set("Path", &new, kind)?;
        let environment = wide(ENVIRONMENT);
        unsafe {
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, environment.as_ptr() as isize, SMTO_ABORTIFHUNG, 5000, std::ptr::null_mut());
        }
        Ok(())
    }

    pub fn autostart() -> bool {
        Key::open(RUN).and_then(|key| key.get(RUN_VALUE)).is_ok_and(|value| value.is_some())
    }

    /// `exe` lancé à l'ouverture de session, ou rien (`None`).
    pub fn set_autostart(exe: Option<&Path>) -> Result<(), String> {
        let key = Key::open(RUN)?;
        match exe {
            Some(exe) => key.set(RUN_VALUE, &format!("\"{}\"", exe.display()), REG_SZ),
            None => key.delete(RUN_VALUE),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::{Path, PathBuf};

    pub fn change_path(_change: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        Ok(())
    }

    fn agent() -> Option<PathBuf> {
        dirs::home_dir().map(|home| home.join("Library/LaunchAgents/com.studiohalley.pooka.plist"))
    }

    pub fn autostart() -> bool {
        agent().is_some_and(|plist| plist.exists())
    }

    /// `exe` lancé à l'ouverture de session par launchd, ou rien (`None`).
    pub fn set_autostart(exe: Option<&Path>) -> Result<(), String> {
        let plist = agent().ok_or_else(|| pooka_i18n::t!("home-missing"))?;
        let Some(exe) = exe else {
            return match std::fs::remove_file(&plist) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        };
        let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let text = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.studiohalley.pooka</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#,
            escape(&exe.to_string_lossy())
        );
        if let Some(dir) = plist.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&plist, text).map_err(|e| e.to_string())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use std::path::Path;

    pub fn change_path(_change: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        Ok(())
    }

    pub fn autostart() -> bool {
        false
    }

    pub fn set_autostart(_exe: Option<&Path>) -> Result<(), String> {
        Err(pooka_i18n::t!("autostart-unsupported"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entree_du_path() {
        let dir = r"C:\Users\p\AppData\Local\Programs\pooka";
        assert_eq!(with_entry(r"C:\a;%USERPROFILE%\bin", dir).as_deref(), Some(r"C:\a;%USERPROFILE%\bin;C:\Users\p\AppData\Local\Programs\pooka"));
        assert_eq!(with_entry(r"C:\a;", dir).as_deref(), Some(r"C:\a;C:\Users\p\AppData\Local\Programs\pooka"));
        assert_eq!(with_entry("", dir).as_deref(), Some(dir));
        // Déjà là, autrement écrit.
        assert_eq!(with_entry(r"C:\a;c:\users\p\appdata\local\programs\POOKA\", dir), None);
        // Retirée sans toucher aux autres entrées, même vides.
        assert_eq!(without_entry(r"C:\a;;C:\Users\p\AppData\Local\Programs\pooka;C:\b", dir).as_deref(), Some(r"C:\a;;C:\b"));
        assert_eq!(without_entry(r"C:\a;C:\b", dir), None);
    }
}

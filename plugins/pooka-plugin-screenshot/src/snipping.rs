//! Windows 11 garde la touche Impr. écran pour son outil Capture (Paramètres › Accessibilité ›
//! Clavier, « Utiliser la touche Impr. écran pour ouvrir la capture d'écran ») : Pooka la réserve
//! quand même, mais ne reçoit rien. Ce réglage de Windows est la valeur
//! `PrintScreenKeyForSnippingEnabled` de `HKCU\Control Panel\Keyboard`, prise en compte aussitôt,
//! sans reconnexion. Pooka ne la change que sur demande (bouton de sa carte) et la remet comme
//! avant quand on revient à « Rien ».

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const KEYBOARD: &str = r"Control Panel\Keyboard";
const VALUE: &str = "PrintScreenKeyForSnippingEnabled";

/// Vrai si l'outil Capture de Windows prend la touche.
pub fn windows_has_key() -> bool {
    has_key_in(KEYBOARD)
}

/// Sans valeur, c'est le choix de Windows : oui depuis Windows 11 (build 22000), non avant.
fn has_key_in(keyboard: &str) -> bool {
    match RegKey::predef(HKEY_CURRENT_USER).open_subkey(keyboard).and_then(|k| k.get_value::<u32, _>(VALUE)) {
        Ok(v) => v != 0,
        Err(_) => build() >= 22000,
    }
}

fn build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|b| b.parse().ok())
        .unwrap_or(0)
}

/// Fichier où Pooka retient la valeur d'avant (`null` : il n'y en avait pas), pour la remettre.
fn memo() -> Option<PathBuf> {
    std::env::var_os("POOKA_PLUGIN_DATA").map(|d| PathBuf::from(d).join("print-screen.json"))
}

/// Retire la touche à l'outil Capture.
pub fn take() -> Result<(), String> {
    take_in(KEYBOARD, &memo().ok_or("POOKA_PLUGIN_DATA absent")?)
}

/// Rend la touche à l'outil Capture, si Pooka la lui avait retirée.
pub fn give_back() -> Result<(), String> {
    memo().map_or(Ok(()), |memo| give_back_in(KEYBOARD, &memo))
}

/// La valeur d'avant n'est retenue qu'une fois : c'est celle de l'utilisateur, pas celle de pooka.
fn take_in(keyboard: &str, memo: &Path) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(keyboard).map_err(|e| e.to_string())?;
    if !memo.exists() {
        let before: Option<u32> = key.get_value(VALUE).ok();
        std::fs::write(memo, json!({ "previous": before }).to_string()).map_err(|e| e.to_string())?;
    }
    key.set_value(VALUE, &0u32).map_err(|e| e.to_string())
}

fn give_back_in(keyboard: &str, memo: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(memo) else { return Ok(()) };
    let saved: Value = serde_json::from_str(&text).unwrap_or_default();
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(keyboard).map_err(|e| e.to_string())?;
    match saved["previous"].as_u64() {
        Some(v) => key.set_value(VALUE, &(v as u32)),
        None => key.delete_value(VALUE).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) }),
    }
    .map_err(|e| e.to_string())?;
    std::fs::remove_file(memo).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une clé à part dans HKCU\Software, jamais le vrai réglage de Windows.
    const TEST_KEY: &str = r"Software\pooka-tests\snipping";

    fn read() -> Option<u32> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(TEST_KEY).and_then(|k| k.get_value(VALUE)).ok()
    }

    #[test]
    fn prendre_puis_rendre_remet_la_valeur_d_avant() {
        let memo = std::env::temp_dir().join(format!("pooka-snipping-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&memo);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(TEST_KEY);
        // Sans valeur : retirée, puis la valeur disparaît de nouveau.
        take_in(TEST_KEY, &memo).unwrap();
        assert_eq!(read(), Some(0));
        assert!(!has_key_in(TEST_KEY));
        take_in(TEST_KEY, &memo).unwrap();
        give_back_in(TEST_KEY, &memo).unwrap();
        assert_eq!(read(), None);
        assert!(!memo.exists());
        // Avec une valeur : elle revient telle quelle.
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(TEST_KEY).unwrap();
        key.set_value(VALUE, &1u32).unwrap();
        assert!(has_key_in(TEST_KEY));
        take_in(TEST_KEY, &memo).unwrap();
        give_back_in(TEST_KEY, &memo).unwrap();
        assert_eq!(read(), Some(1));
        // Rien de retenu : rien à rendre.
        give_back_in(TEST_KEY, &memo).unwrap();
        assert_eq!(read(), Some(1));
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(r"Software\pooka-tests");
    }
}

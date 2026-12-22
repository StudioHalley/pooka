//! ffmpeg, pour les plugins qui travaillent sur la vidéo ou le son (enregistrer l'écran, convertir
//! un fichier…). Pooka ne le livre pas : il prend celui de la clé `ffmpeg` de config.yaml, sinon
//! celui du PATH. Le chemin trouvé va aux plugins dans `POOKA_FFMPEG`, absente s'il n'y en a pas.
//! Un plugin qui s'en sert le dit (`notifications/pooka/uses`), pour être relancé quand ce chemin
//! change (voir `plugins`).

use std::path::{Path, PathBuf};

/// Dossiers où Homebrew installe ffmpeg : une appli lancée du Finder ne les a pas dans son PATH.
const EXTRA: &[&str] = if cfg!(target_os = "macos") { &["/opt/homebrew/bin", "/usr/local/bin"] } else { &[] };

/// Le ffmpeg à utiliser, d'après config.yaml et le PATH.
pub fn find() -> Option<PathBuf> {
    locate(super::load_config().ok().and_then(|c| c.ffmpeg).as_deref())
}

/// `configured` : l'exécutable, ou son dossier. Réglé mais introuvable, il n'est pas remplacé par
/// celui du PATH : on verrait une autre version que celle demandée.
pub fn locate(configured: Option<&str>) -> Option<PathBuf> {
    match configured.map(str::trim).filter(|c| !c.is_empty()) {
        Some(path) => program(Path::new(path)),
        None => in_path(),
    }
}

/// Celui du PATH.
pub fn in_path() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).chain(EXTRA.iter().map(PathBuf::from)).filter(|d| d.is_absolute()).find_map(|d| program(&d))
}

fn program(path: &Path) -> Option<PathBuf> {
    let path = if path.is_dir() { path.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX)) } else { path.to_path_buf() };
    (path.is_absolute() && path.is_file()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regle_par_fichier_ou_par_dossier() {
        let dir = std::env::temp_dir().join(format!("pooka-ffmpeg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        assert_eq!(locate(dir.to_str()), None);
        std::fs::write(&exe, "").unwrap();
        assert_eq!(locate(exe.to_str()), Some(exe.clone()));
        assert_eq!(locate(dir.to_str()), Some(exe.clone()));
        // Vide : comme absent. Introuvable : pas de repli sur le PATH.
        assert_eq!(locate(Some(" ")), in_path());
        assert_eq!(locate(dir.join("absent").to_str()), None);
        std::fs::remove_file(&exe).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}

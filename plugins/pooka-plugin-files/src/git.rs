//! Historique git d'un fichier ou d'un dossier, dans le terminal de Pooka (le `git` installé) :
//! `git log --follow -p` pour un fichier (chaque commit et son diff, renommages suivis),
//! `git log --stat` pour un dossier. Plus tard, une fenêtre à elle (voir le kanban).

use std::path::{Path, PathBuf};

use pooka_i18n::t;

/// Racine du dépôt : l'élément lui-même ou le premier dossier parent qui contient `.git`.
pub fn root(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|dir| dir.join(".git").exists()).map(Path::to_path_buf)
}

/// Entre apostrophes, comme les prennent PowerShell, nushell, bash et zsh.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// La commande à taper dans le terminal.
pub fn history(path: &Path) -> Result<String, String> {
    let root = root(path).ok_or_else(|| t!("git-no-repo", path = path.display().to_string()))?;
    let rel: Vec<String> = path.strip_prefix(&root).unwrap_or(Path::new("")).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let rel = if rel.is_empty() { ".".to_string() } else { rel.join("/") };
    let repo = quote(&root.to_string_lossy());
    Ok(if path.is_dir() {
        format!("git -C {repo} log --stat -- {}", quote(&rel))
    } else {
        format!("git -C {repo} log --follow -p -- {}", quote(&rel))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes() {
        let dir = std::env::temp_dir().join(format!("pooka-git-{}", std::process::id()));
        let src = dir.join("depot").join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(dir.join("depot").join(".git")).unwrap();
        std::fs::write(src.join("main.rs"), "").unwrap();
        let repo = quote(&dir.join("depot").to_string_lossy());
        assert_eq!(history(&src.join("main.rs")).unwrap(), format!("git -C {repo} log --follow -p -- 'src/main.rs'"));
        assert_eq!(history(&src).unwrap(), format!("git -C {repo} log --stat -- 'src'"));
        assert_eq!(history(&dir.join("depot")).unwrap(), format!("git -C {repo} log --stat -- '.'"));
        assert!(history(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Avatars livrés : chaque dossier de `avatars/` (sauf Pooka, intégré à part) qui a un
//! `<nom>_neutral.svg` est compilé dans l'exe. La table va dans `avatars.rs` (OUT_DIR), lue par
//! le module `builtin` de main.rs : `(dossier, [(nom du fichier sans .svg, SVG)])`.
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("avatars");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::from("pub const BUILTIN: &[(&str, &[(&str, &str)])] = &[\n");
    for dir in sorted(&root).into_iter().filter(|d| d.is_dir()) {
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // `source.svg` n'est pas une expression : il n'a pas d'yeux.
        let svgs: Vec<PathBuf> = sorted(&dir)
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "svg") && p.file_stem().is_some_and(|s| s != "source"))
            .collect();
        if id == "pooka" || !svgs.iter().any(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("_neutral"))) {
            continue;
        }
        out += &format!("    ({id:?}, &[\n");
        for svg in svgs {
            let stem = svg.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            out += &format!("        ({stem:?}, include_str!({:?})),\n", svg.display().to_string());
        }
        out += "    ]),\n";
    }
    out += "];\n";
    let dest = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("avatars.rs");
    fs::write(dest, out).expect("avatars.rs");
    tauri_build::build()
}

fn sorted(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    paths.sort();
    paths
}

//! `pooka-annotate image.png` : éditeur d'une capture d'écran de Pooka, lancé par le bouton
//! « Annoter » de la carte de capture (`pooka-plugin-screenshot`). Recadrer, flèches, texte,
//! cadres, surligneur, flou, pastilles numérotées ; « Copier » et « Enregistrer sous… ».
//!
//! Un exe à part, et pas une fenêtre du plugin : un programme n'a qu'une boucle de fenêtres
//! (`winit`), et le plugin a déjà la sienne pour la sélection d'une zone.
//!
//! - Langue : `POOKA_LANG`, que le plugin lui passe (sinon celle du système).
//! - Chaque image enregistrée : son chemin sur une ligne de la sortie standard, que le plugin lit
//!   pour la montrer sur sa carte.
//! - L'image d'origine n'est jamais modifiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod doc;
mod editor;
mod export;

use std::path::PathBuf;
use std::sync::Arc;

use pooka_i18n::t;

/// Textes de l'éditeur, dans la langue de pooka.
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];

/// L'icône de Pooka, pour la fenêtre.
fn icon() -> Option<Arc<egui::IconData>> {
    let image = image::load_from_memory(include_bytes!("../../../app/src-tauri/icons/128x128.png")).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(egui::IconData { rgba: image.into_raw(), width, height }))
}

fn main() {
    pooka_i18n::init(LOCALES, std::env::var("POOKA_LANG").ok().as_deref());
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("{}", t!("usage"));
        std::process::exit(2);
    };
    let image = match image::open(&path) {
        Ok(image) => image.into_rgba8(),
        Err(e) => {
            let message = t!("cannot-open", path = path.display().to_string(), error = e.to_string());
            eprintln!("{message}");
            rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("pooka").set_description(message).show();
            std::process::exit(1);
        }
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(t!("title", name = name))
        .with_inner_size(editor::window_size(image.width(), image.height()))
        .with_min_inner_size([700.0, 400.0]);
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    if let Err(e) = eframe::run_native("pooka-annotate", options, Box::new(move |cc| Ok(Box::new(editor::Editor::new(cc, path, image))))) {
        eprintln!("pooka-annotate : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use crate::doc::Tool;

    /// Chaque langue a tous les messages ; ceux des outils (`tool-…`, `hint-…`) sont composés.
    #[test]
    fn langues_completes() {
        let tools: Vec<String> = Tool::ALL.iter().flat_map(|t| [format!("tool-{}", t.id()), format!("hint-{}", t.id())]).collect();
        let dynamic: Vec<&str> = tools.iter().map(String::as_str).collect();
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &dynamic);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

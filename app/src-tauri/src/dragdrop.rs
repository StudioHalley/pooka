//! Dépôt sur l'avatar : fichiers, liens, texte… glissés depuis l'Explorateur, un navigateur ou
//! une autre appli. Le glisser-déposer de Tauri est coupé pour la fenêtre de l'avatar
//! (`dragDropEnabled: false`) : sous Windows, il ne prend que des fichiers. C'est donc le glisser
//! HTML5 de la webview qui travaille : la page lit tous les formats (voir `sendDrop` dans
//! main.ts) et les envoie ici. Les chemins des fichiers, que la page ne connaît pas, arrivent par
//! WebView2 (`postMessageWithAdditionalObjects`, voir `watch`) ; sous macOS, WKWebView ne les
//! donne pas : la page les demande au cœur (`drag_paths`), qui les lit dans le presse-papier du
//! glisser. Un fichier sans chemin (une image
//! glissée depuis une page web, une pièce jointe…) n'existe qu'en mémoire : la page en envoie le
//! contenu, et le cœur en fait une copie dans le dossier temporaire (voir `save`). Le cœur publie
//! le tout dans le journal (`avatar.drop`), puis propose quoi faire des fichiers (`files`).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tauri::{AppHandle, Runtime, WebviewWindow};

/// Ce qu'on sait d'un chemin déposé.
fn describe(path: &str) -> Value {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok();
    json!({
        "path": path,
        "name": p.file_name().map(|n| n.to_string_lossy()),
        "ext": p.extension().map(|e| e.to_string_lossy().to_lowercase()),
        "dir": meta.as_ref().is_some_and(|m| m.is_dir()),
        "bytes": meta.filter(|m| m.is_file()).map(|m| m.len()),
    })
}

/// Copie dans le dossier temporaire (`pooka-drops`) un fichier que la page a lu, `content` en
/// base64 ; renvoie son chemin.
fn save(content: &str, name: &str) -> Option<String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(content).ok()?;
    let dir = std::env::temp_dir().join("pooka-drops");
    std::fs::create_dir_all(&dir).ok()?;
    let name: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = dir.join(format!("{millis}-{}", if name.is_empty() { "fichier" } else { &name }));
    std::fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// Publie un dépôt. `data` vient de la page : `strings` (chaque format texte : `text/uri-list`,
/// `text/plain`, `text/html`…) et `files` (nom, taille, type MIME ; `content` en base64 pour un
/// fichier sans chemin). `paths` : les chemins donnés par WebView2 pour les autres fichiers, dans
/// l'ordre ; ceux en trop sont publiés à part.
fn publish<R: Runtime>(app: &AppHandle<R>, target: Option<String>, mut data: Value, paths: Vec<String>) {
    let mut paths = paths.into_iter();
    let mut files = match data.get_mut("files").map(Value::take) {
        Some(Value::Array(files)) => files,
        _ => Vec::new(),
    };
    for file in files.iter_mut().filter_map(Value::as_object_mut) {
        let name = file.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        // Chemin trouvé par `drag_paths` (macOS), d'un fichier qui existe.
        let known_path = file.remove("path").and_then(|p| p.as_str().map(String::from)).filter(|p| Path::new(p).exists());
        let (path, copy) = match (known_path, file.remove("content")) {
            (Some(path), _) => (Some(path), false),
            (None, Some(Value::String(content))) => (save(&content, &name), true),
            _ => (paths.next(), false),
        };
        let Some(Value::Object(mut known)) = path.as_deref().map(describe) else {
            continue;
        };
        // Une copie garde le nom d'origine (celui de son chemin porte un horodatage).
        if copy {
            known.remove("name");
            known.insert("copy".into(), true.into());
        }
        file.extend(known);
    }
    let extra: Vec<Value> = paths.map(|p| describe(&p)).collect();
    // Les chemins déposés, pour le menu des actions (voir `files`).
    let dropped: Vec<std::path::PathBuf> = files.iter().chain(&extra).filter_map(|f| f["path"].as_str()).map(Into::into).collect();
    let mut event = json!({ "target": target, "strings": data.get_mut("strings").map(Value::take), "files": files });
    if !extra.is_empty() {
        event["paths"] = extra.into();
    }
    super::events::publish(app, "pooka", "avatar.drop", event);
    super::files::dropped(app, dropped);
}

/// Dépôt envoyé par la page hors de WebView2 : pas de chemins, les fichiers viennent avec leur
/// contenu.
#[tauri::command]
pub fn avatar_drop(app: AppHandle, target: Option<String>, data: Value) {
    publish(&app, target, data, Vec::new());
}

/// Chemins des fichiers d'un dépôt, d'après leurs noms (`names`, dans l'ordre de la page) : ceux
/// du presse-papier du glisser de macOS (`NSPasteboardNameDrag`), qui garde le dernier glisser
/// après le dépôt. Un nom sans fichier du même nom (image d'une page web, fichier en mémoire)
/// reste sans chemin : la page en envoie le contenu. Ailleurs, aucun chemin.
#[tauri::command]
pub fn drag_paths(names: Vec<String>) -> Vec<Option<String>> {
    match_names(&names, dragged_files())
}

/// À chaque nom, le premier chemin encore libre qui finit par ce nom.
fn match_names(names: &[String], mut found: Vec<String>) -> Vec<Option<String>> {
    names
        .iter()
        .map(|name| {
            let i = found.iter().position(|p| Path::new(p).file_name().is_some_and(|f| f.to_string_lossy() == name.as_str()))?;
            Some(found.remove(i))
        })
        .collect()
}

/// Fichiers du presse-papier du glisser (`public.file-url` de chaque élément). Le Finder y met
/// des URL de référence (`file:///.file/id=…`) : `filePathURL` les ramène à un chemin.
#[cfg(target_os = "macos")]
fn dragged_files() -> Vec<String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag};
    use objc2_foundation::{NSString, NSURL};

    let board = NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag });
    let kind = NSString::from_str("public.file-url");
    let Some(items) = board.pasteboardItems() else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let text = item.stringForType(&kind)?;
            let url = NSURL::URLWithString(&text)?;
            Some(url.filePathURL()?.path()?.to_string())
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn dragged_files() -> Vec<String> {
    Vec::new()
}

/// Message de la page : `{ "pooka": "drop", target, data }`.
#[cfg(windows)]
#[derive(serde::Deserialize)]
struct DropMessage {
    pooka: String,
    target: Option<String>,
    data: Value,
}

/// Écoute les dépôts que la page envoie avec leurs fichiers joints. Le même canal porte l'IPC de
/// Tauri : un message qui n'est pas à nous est laissé (Tauri, lui, écrit une erreur dans la console
/// de la page pour le nôtre, qu'il ne comprend pas).
#[cfg(windows)]
pub fn watch<R: Runtime>(window: &WebviewWindow<R>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2ObjectCollectionView, ICoreWebView2WebMessageReceivedEventArgs2};
    use tauri::Manager;
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows_core::{Interface, PWSTR};

    /// Chemins des fichiers joints au message, dans l'ordre.
    unsafe fn paths(objects: &ICoreWebView2ObjectCollectionView) -> Vec<String> {
        let mut count = 0;
        let _ = objects.Count(&mut count);
        (0..count)
            .filter_map(|i| {
                let file: ICoreWebView2File = objects.GetValueAtIndex(i).ok()?.cast().ok()?;
                let mut path = PWSTR::null();
                file.Path(&mut path).ok()?;
                Some(take_pwstr(path))
            })
            .collect()
    }

    let app = window.app_handle().clone();
    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut text = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut text).is_err() {
                return Ok(());
            }
            let Ok(message) = serde_json::from_str::<DropMessage>(&take_pwstr(text)) else {
                return Ok(());
            };
            if message.pooka != "drop" {
                return Ok(());
            }
            let found = args
                .cast::<ICoreWebView2WebMessageReceivedEventArgs2>()
                .and_then(|a| a.AdditionalObjects())
                .map(|objects| paths(&objects))
                .unwrap_or_default();
            publish(&app, message.target, message.data, found);
            Ok(())
        }));
        let mut token = 0;
        let _ = core.add_WebMessageReceived(&handler, &mut token);
    });
}

/// Ailleurs, la page passe par `avatar_drop`, sans chemins.
#[cfg(not(windows))]
pub fn watch<R: Runtime>(_window: &WebviewWindow<R>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_chemins() {
        let found = vec!["/a/photo.png".to_string(), "/b/notes.md".to_string(), "/c/photo.png".to_string()];
        let names: Vec<String> = ["notes.md", "photo.png", "image.jpg", "photo.png"].map(String::from).to_vec();
        assert_eq!(match_names(&names, found), vec![Some("/b/notes.md".into()), Some("/a/photo.png".into()), None, Some("/c/photo.png".into())]);
        assert_eq!(match_names(&names[..1], Vec::new()), vec![None]);
    }
}

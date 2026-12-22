//! Fenêtres d'outil du cœur (terminal, journal) : des fenêtres ordinaires, ouvertes à côté de
//! l'avatar. Fermer une fenêtre la cache seulement : on la retrouve telle quelle.

use tauri::{AppHandle, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// Ouvre la fenêtre `label` (la crée au besoin depuis `page`, à côté de l'avatar, en `width` ×
/// `height` pixels CSS) et lui donne le focus. Une fenêtre ordinaire, dans la barre des tâches.
///
/// Le travail se fait sur un fil à part : sous Windows, créer une webview depuis une commande
/// synchrone (`close_menu`, qui exécute le choix du menu) bloque toute l'appli.
pub fn show<R: Runtime>(app: &AppHandle<R>, label: &str, page: &str, title: &str, width: f64, height: f64) {
    show_with(app, label, page, title, (width, height), true, |_, _| {});
}

/// Comme `show`. `decorated` : avec le cadre et la barre de titre du système (sinon, la page
/// dessine les siens). `then` reçoit la fenêtre juste avant qu'elle s'affiche, et vrai si elle
/// vient d'être créée.
pub fn show_with<R: Runtime, F>(app: &AppHandle<R>, label: &str, page: &str, title: &str, size: (f64, f64), decorated: bool, then: F)
where
    F: FnOnce(&WebviewWindow<R>, bool) + Send + 'static,
{
    let (app, label, page, title) = (app.clone(), label.to_string(), page.to_string(), title.to_string());
    std::thread::spawn(move || open(&app, &label, &page, &title, size, decorated, then));
}

fn open<R: Runtime, F>(app: &AppHandle<R>, label: &str, page: &str, title: &str, (width, height): (f64, f64), decorated: bool, then: F)
where
    F: FnOnce(&WebviewWindow<R>, bool),
{
    let (window, created) = match app.get_webview_window(label) {
        Some(w) => (w, false),
        None => {
            let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
                .title(title)
                .inner_size(width, height)
                .decorations(decorated)
                .skip_taskbar(false)
                .visible(false);
            // Fenêtre du terminal : les fichiers déposés vont à la page (onglet Chat), pas à Tauri.
            let builder = if label == "terminal" { builder.disable_drag_drop_handler() } else { builder };
            let Ok(w) = builder.build() else {
                return;
            };
            let hidden = w.clone();
            w.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { api, .. } = e {
                    api.prevent_close();
                    let _ = hidden.hide();
                    dock_icon(hidden.app_handle());
                }
            });
            place(app, &w);
            (w, true)
        }
    };
    then(&window, created);
    let _ = window.show();
    dock_icon(app);
    // Seulement réduite : sous Windows, rétablir une fenêtre la ramène dans la zone de travail, d'où
    // le panneau du bas du terminal est justement exclu.
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    // Un panneau (terminal mini ou dock sous macOS) prend le clavier sans activer Pooka, ce qui
    // ferait sortir macOS d'une appli en plein écran.
    if super::platform::is_panel(&window) {
        super::platform::focus(&window);
    } else {
        let _ = window.set_focus();
    }
}

/// macOS : Pooka n'a pas d'icône dans le Dock (appli « accessoire ») tant que l'avatar est seul ;
/// dès qu'une fenêtre ordinaire est ouverte (terminal, journal…), il en prend une, et entre dans
/// Cmd+Tab, d'où on retrouve ces fenêtres. Un panneau (terminal mini ou dock) n'en est pas une :
/// toujours devant, comme l'avatar. Appelée après chaque ouverture et fermeture.
pub fn dock_icon<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    {
        // Les cartes détachées (cards.rs) sont des widgets, comme l'avatar : pas d'icône pour elles.
        let open = app
            .webview_windows()
            .into_iter()
            .any(|(label, w)| label != "avatar" && !label.starts_with("card-") && !super::platform::is_panel(&w) && w.is_visible().unwrap_or(false));
        let policy = if open { tauri::ActivationPolicy::Regular } else { tauri::ActivationPolicy::Accessory };
        let _ = app.set_activation_policy(policy);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// À côté de l'avatar (voir `beside`).
fn place<R: Runtime>(app: &AppHandle<R>, panel: &WebviewWindow<R>) {
    if let Some(pos) = panel.outer_size().ok().and_then(|s| beside(app, s.width as f64, s.height as f64)) {
        let _ = panel.set_position(pos);
    }
}

/// Place d'une fenêtre de `w` × `h` pixels physiques à côté de l'avatar : à droite s'il y a la
/// place sur son écran, sinon à gauche ; centrée sur lui en hauteur, sans sortir de la zone de
/// travail.
pub fn beside<R: Runtime>(app: &AppHandle<R>, w: f64, h: f64) -> Option<PhysicalPosition<i32>> {
    let avatar = app.get_webview_window("avatar")?;
    let (monitor, pos, size) = (super::avatar_monitor(&avatar)?, avatar.outer_position().ok()?, avatar.outer_size().ok()?);
    let k = avatar.scale_factor().unwrap_or(1.0);
    let side = app.state::<super::Loaded>().0.lock().unwrap().as_ref().map_or(0.0, |a| a.size as f64 * k);
    let (cx, cy) = (pos.x as f64 + size.width as f64 / 2.0, pos.y as f64 + size.height as f64 / 2.0);
    let area = monitor.work_area();
    let (left, top) = (area.position.x as f64, area.position.y as f64);
    let (right, bottom) = (left + area.size.width as f64, top + area.size.height as f64);
    let gap = 12.0 * k;
    let x = if cx + side / 2.0 + gap + w <= right { cx + side / 2.0 + gap } else { cx - side / 2.0 - gap - w };
    let x = x.clamp(left, (right - w).max(left));
    let y = (cy - h / 2.0).clamp(top, (bottom - h).max(top));
    Some(PhysicalPosition::new(x.round() as i32, y.round() as i32))
}

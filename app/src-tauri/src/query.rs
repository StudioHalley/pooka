//! Ce qu'un plugin demande à Pooka, avec une réponse : des requêtes JSON-RPC (avec un `id`), au
//! contraire des notifications `notifications/pooka/…`. Le plugin Lua s'en sert pour ses scripts.
//!
//! - `pooka/state` : l'état de l'avatar, comme `pooka-app state` ;
//! - `pooka/menu_list` : `{ items: [{ id, path, label, checked? }] }`, les éléments du menu qu'on
//!   peut choisir, `path` étant leur chemin de libellés (`Horloge/Minuteur/5 min`) ;
//! - `pooka/menu_choose` `{ item }` : en choisit un, par son `id` ou son chemin ;
//!   `{ chosen: false }` s'il n'y est pas.
//!
//! Le menu vu d'ici n'est pas tout le menu (`allowed`) : ni les réglages, ni la mise à jour, ni
//! « Quitter » (un script ne change pas la configuration), ni les éléments du plugin lui-même (un
//! script qui choisirait « Recharger les scripts » en se chargeant tournerait en rond).

use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime};

use super::{menu_model, on_menu, plugins, state_json, MenuEntry};

pub fn answer<R: Runtime>(app: &AppHandle<R>, plugin: &str, method: &str, params: &Value) -> Result<Value, String> {
    match method {
        "pooka/state" => Ok(state_json(app)),
        "pooka/menu_list" => {
            let mut items = Vec::new();
            list(&allowed(menu_model(app), plugin), "", &mut items);
            Ok(json!({ "items": items }))
        }
        "pooka/menu_choose" => {
            let wanted = params["item"].as_str().unwrap_or_default();
            let Some(id) = find(&allowed(menu_model(app), plugin), wanted) else {
                return Ok(json!({ "chosen": false }));
            };
            match id.strip_prefix("plugin:").and_then(|i| i.split_once(':')) {
                Some((target, item)) => app.state::<Arc<plugins::Host>>().menu_for(plugin, target, item),
                None => on_menu(app, &id),
            }
            Ok(json!({ "chosen": true }))
        }
        other => Err(format!("Méthode inconnue : {other}")),
    }
}

/// Les éléments que `plugin` peut choisir ; un sous-menu vidé disparaît.
fn allowed(menu: Vec<MenuEntry>, plugin: &str) -> Vec<MenuEntry> {
    let own = format!("plugin:{plugin}:");
    menu.into_iter()
        .filter_map(|mut entry| {
            if !entry.children.is_empty() {
                entry.children = allowed(entry.children, plugin);
                return (!entry.children.is_empty()).then_some(entry);
            }
            let id = entry.id.as_deref()?;
            let ok = matches!(id, "show" | "say" | "debug") || ["user:", "plugin:", "dnd:", "profile:", "face:"].iter().any(|p| id.starts_with(p));
            (ok && !id.starts_with(&own)).then_some(entry)
        })
        .collect()
}

fn list(menu: &[MenuEntry], parent: &str, out: &mut Vec<Value>) {
    for entry in menu {
        let path = if parent.is_empty() { entry.label.clone() } else { format!("{parent}/{}", entry.label) };
        if !entry.children.is_empty() {
            list(&entry.children, &path, out);
            continue;
        }
        let mut item = json!({ "id": entry.id, "path": path, "label": entry.label });
        if let Some(checked) = entry.checked {
            item["checked"] = checked.into();
        }
        out.push(item);
    }
}

/// L'id de l'élément voulu, donné par cet id ou par son chemin.
fn find(menu: &[MenuEntry], wanted: &str) -> Option<String> {
    fn by_id(menu: &[MenuEntry], id: &str) -> bool {
        menu.iter().any(|e| if e.children.is_empty() { e.id.as_deref() == Some(id) } else { by_id(&e.children, id) })
    }
    if by_id(menu, wanted) {
        return Some(wanted.to_string());
    }
    by_path(menu, &wanted.trim().to_lowercase())
}

/// Chemin en minuscules. Un libellé peut contenir « / ». Le libellé entier d'abord, puis sans ce
/// qui suit « · », qui dit un état (« Garder éveillé · encore 20 min »).
fn by_path(menu: &[MenuEntry], path: &str) -> Option<String> {
    let whole = |label: &str| label.to_lowercase();
    let short = |label: &str| label.split(" · ").next().unwrap_or_default().to_lowercase();
    let names: [&dyn Fn(&str) -> String; 2] = [&whole, &short];
    names.iter().find_map(|name| {
        menu.iter().find_map(|entry| {
            let rest = path.strip_prefix(name(&entry.label).trim())?.trim_start();
            if entry.children.is_empty() {
                return rest.is_empty().then(|| entry.id.clone())?;
            }
            by_path(&entry.children, rest.strip_prefix('/')?.trim_start())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Vec<MenuEntry> {
        vec![
            MenuEntry::submenu("Raccourcis", vec![MenuEntry::action("user:0", "Entrée/sortie")]),
            MenuEntry::submenu("Horloge", vec![MenuEntry::submenu("Minuteur", vec![MenuEntry::action("plugin:clock:t5", "5 min"), MenuEntry::action("plugin:clock:t50", "50 min")])]),
            MenuEntry::submenu("Garder éveillé · encore 20 min", vec![MenuEntry::check("plugin:awake:always", "Sans limite", false)]),
            MenuEntry::submenu("Scripts", vec![MenuEntry::action("plugin:lua:reload", "Recharger les scripts")]),
            MenuEntry::submenu("Réglages", vec![MenuEntry::check("follow", "Suivre la souris", true), MenuEntry::submenu("Double-clic", vec![MenuEntry::action("dblclick:say", "Dire")])]),
            MenuEntry::action("update", "Rechercher une mise à jour"),
            MenuEntry::action("quit", "Quitter"),
        ]
    }

    #[test]
    fn sans_reglages_ni_quitter_ni_soi_meme() {
        let mut items = Vec::new();
        list(&allowed(menu(), "lua"), "", &mut items);
        let paths: Vec<&str> = items.iter().map(|i| i["path"].as_str().unwrap()).collect();
        assert_eq!(paths, ["Raccourcis/Entrée/sortie", "Horloge/Minuteur/5 min", "Horloge/Minuteur/50 min", "Garder éveillé · encore 20 min/Sans limite"]);
        assert_eq!(items[3]["checked"], false);
        assert!(items[0].get("checked").is_none());
        for id in ["quit", "update", "follow", "dblclick:say", "plugin:lua:reload", "Quitter", "Réglages/Suivre la souris"] {
            assert_eq!(find(&allowed(menu(), "lua"), id), None, "{id}");
        }
    }

    #[test]
    fn choisi_par_id_ou_par_chemin() {
        let menu = allowed(menu(), "lua");
        let found = |w: &str| find(&menu, w).unwrap_or_default();
        assert_eq!(found("plugin:clock:t5"), "plugin:clock:t5");
        assert_eq!(found("Horloge/Minuteur/5 min"), "plugin:clock:t5");
        assert_eq!(found("horloge / minuteur / 50 MIN"), "plugin:clock:t50");
        assert_eq!(found("Raccourcis/Entrée/sortie"), "user:0");
        assert_eq!(found("Garder éveillé/Sans limite"), "plugin:awake:always");
        assert_eq!(found("Garder éveillé · encore 20 min/Sans limite"), "plugin:awake:always");
        // Un sous-menu ne se choisit pas.
        for w in ["Horloge", "Horloge/Minuteur", "5 min", ""] {
            assert_eq!(found(w), "", "{w}");
        }
    }
}

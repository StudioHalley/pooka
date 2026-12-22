//! Réglages › MCP, pour les agents IA : ce qu'il faut coller dans un agent (Claude Code, Copilot
//! CLI, Gemini CLI, Codex, ou le JSON des applis comme Claude Desktop, VS Code et Cursor) pour qu'il
//! parle à l'avatar par `pooka-mcp`, le serveur MCP sur stdio. Le chemin est celui de l'exe à côté
//! de pooka-app : un agent lancé hors d'un terminal (une appli de bureau) n'a pas toujours le PATH
//! mis à jour par l'installeur. Un clic copie le texte, et l'avatar le dit dans une bulle.

use pooka_i18n::t;
use tauri::{AppHandle, Runtime};

use super::{run_command, Command, MenuEntry};

/// Les agents, dans l'ordre du menu : id (après `mcp:`) et clé du libellé.
const CLIENTS: [(&str, &str); 6] = [
    ("claude-plugin", "mcp-claude-plugin"),
    ("claude", "mcp-claude"),
    ("copilot", "mcp-copilot"),
    ("gemini", "mcp-gemini"),
    ("codex", "mcp-codex"),
    ("json", "mcp-json"),
];

/// Dépôt public de Pooka, où Claude Code trouve sa marketplace (`.claude-plugin/` à la racine).
const MARKETPLACE: &str = "StudioHalley/pooka";

/// Le texte à coller pour cet agent ; `exe` : le chemin de pooka-mcp.
pub fn setup(client: &str, exe: &str) -> Option<String> {
    let quoted = format!("\"{exe}\"");
    Some(match client {
        // Le plugin Claude Code : les outils, plus les réactions à la session et les autorisations.
        "claude-plugin" => format!("/plugin marketplace add {MARKETPLACE}\n/plugin install pooka@pooka"),
        "claude" => format!("claude mcp add --scope user pooka -- {quoted}"),
        "copilot" => format!("copilot mcp add pooka -- {quoted}"),
        "gemini" => format!("gemini mcp add --scope user pooka {quoted}"),
        "codex" => format!("codex mcp add pooka -- {quoted}"),
        // Une entrée de `mcpServers` (Claude Desktop, Cursor…) ou de `servers` (VS Code).
        "json" => format!("\"pooka\": {{\n  \"type\": \"stdio\",\n  \"command\": {}\n}}", serde_json::to_string(exe).ok()?),
        "path" => exe.to_string(),
        _ => return None,
    })
}

/// Chemin de pooka-mcp, à côté de l'exécutable de l'avatar.
fn exe() -> Option<String> {
    let name = format!("pooka-mcp{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    Some(path.to_string_lossy().into_owned())
}

/// Le sous-menu, pour Réglages.
pub fn menu() -> MenuEntry {
    let mut items: Vec<MenuEntry> = CLIENTS.iter().map(|&(id, label)| MenuEntry::action(format!("mcp:{id}"), t!(label))).collect();
    items.push(MenuEntry::action("mcp:path", t!("mcp-path")));
    MenuEntry::submenu(t!("mcp-menu"), items)
}

/// Un élément du sous-menu : copie son texte, et l'avatar dit quoi en faire.
pub fn copy<R: Runtime>(app: &AppHandle<R>, client: &str) {
    let Some(text) = exe().and_then(|exe| setup(client, &exe)) else { return };
    let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
    let done = match client {
        "path" => "mcp-copied-path",
        "claude-plugin" => "mcp-copied-plugin",
        _ => "mcp-copied",
    };
    let (text, emotion) = match copied {
        Ok(()) => (t!(done), "happy"),
        Err(e) => (t!("mcp-copy-failed", error = e.to_string()), "sad"),
    };
    run_command(app, Command::Say { text, emotion: Some(emotion.into()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\moi\AppData\Local\Pooka\pooka-mcp.exe";

    #[test]
    fn commandes_des_agents() {
        assert_eq!(setup("claude", EXE).unwrap(), r#"claude mcp add --scope user pooka -- "C:\Users\moi\AppData\Local\Pooka\pooka-mcp.exe""#);
        assert_eq!(setup("copilot", EXE).unwrap(), r#"copilot mcp add pooka -- "C:\Users\moi\AppData\Local\Pooka\pooka-mcp.exe""#);
        assert_eq!(setup("gemini", EXE).unwrap(), r#"gemini mcp add --scope user pooka "C:\Users\moi\AppData\Local\Pooka\pooka-mcp.exe""#);
        assert_eq!(setup("codex", EXE).unwrap(), r#"codex mcp add pooka -- "C:\Users\moi\AppData\Local\Pooka\pooka-mcp.exe""#);
        assert_eq!(setup("path", EXE).unwrap(), EXE);
        assert!(setup("claude-plugin", EXE).unwrap().ends_with("/plugin install pooka@pooka"));
        assert_eq!(setup("inconnu", EXE), None);
    }

    #[test]
    fn json_valide_avec_les_barres_obliques_inverses() {
        let entry = setup("json", EXE).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&format!("{{{entry}}}")).unwrap();
        assert_eq!(parsed["pooka"]["command"], EXE);
        assert_eq!(parsed["pooka"]["type"], "stdio");
    }

    /// Chaque agent du menu a son texte.
    #[test]
    fn tous_les_agents_du_menu() {
        for (id, _) in CLIENTS {
            assert!(setup(id, EXE).is_some(), "{id}");
        }
    }
}

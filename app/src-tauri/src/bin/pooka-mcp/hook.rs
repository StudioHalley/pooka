//! `pooka-mcp hook` : les hooks de Claude Code font réagir l'avatar (plugin Claude Code de Pooka,
//! `plugins/claude-code/hooks/hooks.json`).
//!
//! Claude Code lance cette commande à chaque événement, avec l'événement en JSON sur l'entrée
//! standard. Il est traduit en commande générique de pooka-app (`say`, `emote`), lancée sans
//! l'attendre : Claude n'est jamais ralenti, et une erreur ici n'a aucun effet sur lui (rien sur la
//! sortie standard, code de sortie toujours 0).
//!
//! Exception : une demande de permission est posée sur l'avatar ([Autoriser] [Refuser]) et la
//! réponse est renvoyée à Claude Code. Sans réponse dans le délai, ou si la carte est fermée, rien
//! n'est écrit : Claude Code pose sa question habituelle dans le terminal.
//!
//! `POOKA_ASK_SECONDS` : délai de réponse sur l'avatar (25 s par défaut).
//!
//! Les bulles et la carte sont dans la langue de l'interface : `language` de config.yaml, comme
//! pooka-app, sinon celle du système.

use std::io::Read;
use std::path::Path;

use pooka_i18n::t;
use serde_json::{json, Value};

use crate::relay::{ask_blocking, relay};

const ASK_SECONDS: f64 = 25.0;

/// Les textes de pooka-app (`app/locales`), dont les bulles d'ici.
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../../../../locales/fr.ftl")), ("en", include_str!("../../../../locales/en.ftl"))];

/// La langue de l'interface : `language` de config.yaml (lu comme le fait pooka-app), sinon celle
/// du système.
fn init_language() {
    let path = dirs::config_dir().unwrap_or_default().join("pooka").join("config.yaml");
    let config = std::fs::read_to_string(path).ok().and_then(|text| serde_yaml::from_str::<serde_yaml::Value>(&text).ok());
    let language = config.as_ref().and_then(|c| c.get("language")).and_then(|l| l.as_str());
    pooka_i18n::init(LOCALES, language);
}

/// Lit l'événement sur l'entrée standard et fait réagir l'avatar. `before` : arguments à placer
/// devant chaque commande relayée (`-p profil`).
pub fn run(app: &Path, before: &[String]) {
    let mut input = Vec::new();
    if std::io::stdin().read_to_end(&mut input).is_err() {
        return;
    }
    // Accepte aussi une entrée précédée d'un BOM (tube PowerShell, par exemple).
    let text = String::from_utf8_lossy(&input);
    let text = text.trim_start_matches('\u{feff}');
    let Ok(event) = serde_json::from_str::<Value>(if text.trim().is_empty() { "{}" } else { text }) else { return };
    init_language();
    // Qui parle, pour le résumé de « Ne pas déranger ».
    let before = &[before, &["--source=Claude Code".to_string()]].concat();
    if event["hook_event_name"] == "PermissionRequest" {
        ask_permission(app, before, &event);
    } else if let Some(command) = reaction(&event) {
        let _ = relay(app, &before.iter().cloned().chain(command).collect::<Vec<_>>());
    }
}

/// Commande Pooka pour un événement de Claude Code ; `None` : rien à montrer.
///
/// Discret par défaut : une bulle seulement quand on attend quelque chose de toi ou que le travail
/// est fini ; le reste passe par une émotion seule.
fn reaction(event: &Value) -> Option<Vec<String>> {
    let words = |w: &[&str]| Some(w.iter().map(|s| s.to_string()).collect());
    let say = |emotion: &str, text: String| Some(vec!["say".into(), "-e".into(), emotion.into(), text]);
    match event["hook_event_name"].as_str()? {
        "SessionStart" => words(&["emote", "happy", "2"]),
        // Pensif tant que Claude travaille : la prochaine réaction le libère.
        "UserPromptSubmit" => words(&["emote", "thinking", "0"]),
        "Notification" if event["notification_type"] == "idle_prompt" => say("sleepy", t!("hook-waiting")),
        "PostToolUseFailure" if event["is_interrupt"] != true => words(&["emote", "sad", "3"]),
        "Stop" => say("joy", t!("hook-done")),
        "StopFailure" => say("dizzy", t!("hook-failed")),
        _ => None,
    }
}

/// Le texte sur une ligne, coupé à `n` caractères.
fn short(text: &str, n: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= n {
        text
    } else {
        text.chars().take(n - 1).collect::<String>() + "…"
    }
}

/// Ce qu'un outil s'apprête à faire, en quelques mots.
fn tool_detail(tool: &str, input: &Value) -> String {
    if tool == "Bash" {
        return short(input["command"].as_str().unwrap_or_default(), 60);
    }
    let path = [&input["file_path"], &input["path"]].into_iter().filter_map(Value::as_str).find(|p| !p.is_empty());
    path.and_then(|p| Path::new(p).file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Pose la demande de permission sur l'avatar et écrit la décision pour Claude Code. Rien n'est
/// écrit sans réponse : Claude Code pose alors sa question dans le terminal.
fn ask_permission(app: &Path, before: &[String], event: &Value) {
    let seconds = std::env::var("POOKA_ASK_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(ASK_SECONDS);
    let someone = t!("permission-tool");
    let tool = event["tool_name"].as_str().unwrap_or(&someone);
    let detail = tool_detail(tool, &event["tool_input"]);
    let title = t!("permission-title", tool = tool);
    let (allow, deny) = (t!("permission-allow"), t!("permission-deny"));
    let ask: Vec<String> = ["-e", "surprised", "--title", &title, "--body", &detail, "--timeout", &seconds.to_string(), "--", &allow, &deny]
        .into_iter()
        .map(String::from)
        .collect();
    // Le message du refus est pour l'agent : en anglais, comme les outils de pooka-mcp.
    let decision = match ask_blocking(app, before, &ask, seconds) {
        Some(answer) if answer == allow => json!({ "behavior": "allow" }),
        Some(answer) if answer == deny => json!({ "behavior": "deny", "message": "Denied by the user, from the pooka avatar." }),
        _ => return,
    };
    println!("{}", json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reactions_aux_evenements() {
        pooka_i18n::init(LOCALES, Some("fr"));
        let of = |v: Value| reaction(&v).map(|c| c.join(" "));
        assert_eq!(of(json!({ "hook_event_name": "SessionStart" })).as_deref(), Some("emote happy 2"));
        assert_eq!(of(json!({ "hook_event_name": "UserPromptSubmit" })).as_deref(), Some("emote thinking 0"));
        assert_eq!(of(json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt" })).as_deref(), Some("say -e sleepy Je t'attends."));
        assert_eq!(of(json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" })), None);
        assert_eq!(of(json!({ "hook_event_name": "PostToolUseFailure" })).as_deref(), Some("emote sad 3"));
        assert_eq!(of(json!({ "hook_event_name": "PostToolUseFailure", "is_interrupt": true })), None);
        assert_eq!(of(json!({ "hook_event_name": "Stop" })).as_deref(), Some("say -e joy J'ai fini !"));
        assert_eq!(of(json!({ "hook_event_name": "PreToolUse" })), None);
        assert_eq!(of(json!({})), None);
    }

    #[test]
    fn detail_d_un_outil() {
        assert_eq!(tool_detail("Bash", &json!({ "command": "git   status\n --short" })), "git status --short");
        assert_eq!(tool_detail("Bash", &json!({ "command": "x".repeat(80) })).chars().count(), 60);
        assert_eq!(tool_detail("Edit", &json!({ "file_path": "C:/projets/demo/README.md" })), "README.md");
        assert_eq!(tool_detail("Glob", &json!({ "file_path": "", "path": "src/bin" })), "bin");
        assert_eq!(tool_detail("WebFetch", &json!({ "url": "https://example.com" })), "");
    }
}

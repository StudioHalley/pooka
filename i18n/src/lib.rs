//! Traductions de Pooka, au format Fluent (<https://projectfluent.org>) : le cœur, pooka-mcp et
//! chaque plugin emportent leurs fichiers `locales/<langue>.ftl`, un par langue, déclarés dans
//! leur liste `LOCALES`.
//!
//! - Langue : celle demandée (`language` de config.yaml ; un plugin la reçoit du cœur dans
//!   `POOKA_LANG`), sinon celle du système, sinon l'anglais. `auto` : celle du système.
//! - Un message absent d'une langue est pris en anglais, puis en français (la langue d'origine des
//!   textes) ; à défaut, son id s'affiche.
//! - Ajouter une langue : voir `LOCALES.md` à la racine du dépôt.
//!
//! `t!("id")`, `t!("id", nom = valeur, …)` : le message dans la langue choisie par `init`.

use std::path::Path;
use std::sync::RwLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentValue;

/// Langues d'un programme : (code, source Fluent), par exemple
/// `("fr", include_str!("../locales/fr.ftl"))`.
pub type Locales = &'static [(&'static str, &'static str)];

/// Langues de repli, dans l'ordre, après celle choisie. Le français est la langue d'origine des
/// textes, et la référence des vérifications (`check`).
const FALLBACK: [&str; 2] = ["en", "fr"];
const REFERENCE: &str = "fr";

/// Les messages d'un programme dans une langue, avec ses langues de repli.
pub struct Catalog {
    language: String,
    /// La langue choisie, puis celles de repli qu'a le programme.
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl Catalog {
    pub fn new(locales: Locales, wanted: Option<&str>) -> Self {
        let language = resolve(locales, wanted);
        let bundles = chain(locales, &language).into_iter().map(|(code, source)| bundle(code, source)).collect();
        Catalog { language, bundles }
    }

    /// Code de la langue choisie (`fr`, `en`…).
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Le message `id` ; son id s'il n'existe dans aucune langue.
    pub fn tr(&self, id: &str, args: &[(&str, FluentValue)]) -> String {
        let args = (!args.is_empty()).then(|| {
            let mut a = FluentArgs::new();
            for (name, value) in args {
                a.set(*name, value.clone());
            }
            a
        });
        for bundle in &self.bundles {
            if let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) {
                let mut errors = Vec::new();
                return bundle.format_pattern(pattern, args.as_ref(), &mut errors).into_owned();
            }
        }
        id.to_string()
    }

    /// Le message `id` existe dans la langue choisie elle-même, pas seulement en repli.
    pub fn has_own(&self, id: &str) -> bool {
        self.bundles.first().is_some_and(|b| b.has_message(id))
    }
}

/// Les langues à consulter pour `language`, dans l'ordre : elle, puis celles de repli qu'a le
/// programme. Aussi pour la page de l'avatar, qui fait ses messages elle-même.
pub fn chain(locales: Locales, language: &str) -> Vec<(&'static str, &'static str)> {
    let mut codes = vec![language];
    codes.extend(FALLBACK.iter().copied().filter(|c| *c != language));
    codes.iter().filter_map(|code| locales.iter().find(|(c, _)| c == code).copied()).collect()
}

/// Chaque langue de `locales` et son nom dans la langue elle-même (message `language-name`).
pub fn names(locales: Locales) -> Vec<(&'static str, String)> {
    locales.iter().map(|(code, _)| (*code, Catalog::new(locales, Some(code)).tr("language-name", &[]))).collect()
}

fn bundle(code: &str, source: &str) -> FluentBundle<FluentResource> {
    let langid: LanguageIdentifier = code.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // Sans marques d'isolement Unicode autour des valeurs : les menus natifs et les journaux les
    // montreraient.
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(source.to_string()).unwrap_or_else(|(resource, _)| resource);
    let _ = bundle.add_resource(resource);
    bundle
}

/// Langue retenue parmi `locales` : `wanted` s'il y est (`fr-CA` donne `fr`), sinon celle du
/// système, sinon l'anglais, sinon la première.
pub fn resolve(locales: Locales, wanted: Option<&str>) -> String {
    let find = |tag: &str| -> Option<&'static str> {
        let codes = || locales.iter().map(|(c, _)| *c);
        let primary = tag.split(['-', '_']).next().unwrap_or(tag);
        codes().find(|c| c.eq_ignore_ascii_case(tag)).or_else(|| codes().find(|c| c.eq_ignore_ascii_case(primary)))
    };
    wanted
        .map(str::trim)
        .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("auto"))
        .and_then(find)
        .or_else(|| system().as_deref().and_then(find))
        .or_else(|| find("en"))
        .or_else(|| locales.first().map(|(c, _)| *c))
        .unwrap_or("en")
        .to_string()
}

/// Langue du système, par exemple `fr-CA`.
pub fn system() -> Option<String> {
    sys_locale::get_locale()
}

static CURRENT: RwLock<Option<Catalog>> = RwLock::new(None);

/// Choisit la langue des messages de `t!`, parmi `locales` (voir `resolve`) ; rappelée, elle en
/// change à chaud.
pub fn init(locales: Locales, wanted: Option<&str>) {
    *CURRENT.write().unwrap() = Some(Catalog::new(locales, wanted));
}

/// Code de la langue choisie par `init`.
pub fn language() -> String {
    CURRENT.read().unwrap().as_ref().map_or_else(|| "en".into(), |c| c.language.clone())
}

/// Le message `id` dans la langue choisie par `init` (voir `t!`).
pub fn tr(id: &str, args: &[(&str, FluentValue)]) -> String {
    match &*CURRENT.read().unwrap() {
        Some(catalog) => catalog.tr(id, args),
        None => id.to_string(),
    }
}

/// Le message `id` existe dans la langue choisie par `init` elle-même.
pub fn has_own(id: &str) -> bool {
    CURRENT.read().unwrap().as_ref().is_some_and(|c| c.has_own(id))
}

/// `t!("menu-quit")`, `t!("update-failed", error = e.to_string())` : un message dans la langue
/// choisie, avec ses variables (`{ $error }` dans le fichier Fluent).
#[macro_export]
macro_rules! t {
    ($id:expr $(,)?) => {
        $crate::tr($id, &[])
    };
    ($id:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::tr($id, &[$((stringify!($name), $crate::FluentValue::from($value))),+])
    };
}

/// Pour les tests de chaque programme : chaque langue de `locales` se lit sans erreur et a les
/// messages du français, ni plus ni moins ; chaque id de `used` existe en français. Renvoie les
/// problèmes trouvés.
pub fn check(locales: Locales, used: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut ids_of = |code: &str, source: &str| -> Vec<String> {
        let resource = match FluentResource::try_new(source.to_string()) {
            Ok(r) => r,
            Err((r, errors)) => {
                problems.extend(errors.iter().map(|e| format!("{code}.ftl : {e:?}")));
                r
            }
        };
        let mut ids: Vec<String> = resource
            .entries()
            .filter_map(|e| match e {
                ast::Entry::Message(m) => Some(m.id.name.to_string()),
                _ => None,
            })
            .collect();
        ids.sort();
        ids
    };
    let all: Vec<(&str, Vec<String>)> = locales.iter().map(|(code, source)| (*code, ids_of(code, source))).collect();
    let Some((_, reference)) = all.iter().find(|(c, _)| *c == REFERENCE) else {
        return vec![format!("pas de {REFERENCE}.ftl")];
    };
    for (code, ids) in &all {
        problems.extend(reference.iter().filter(|id| !ids.contains(id)).map(|id| format!("{code}.ftl : « {id} » manque")));
        problems.extend(ids.iter().filter(|id| !reference.contains(id)).map(|id| format!("{code}.ftl : « {id} » en trop")));
    }
    problems.extend(used.iter().filter(|id| !reference.contains(id)).map(|id| format!("« {id} » appelé mais absent de {REFERENCE}.ftl")));
    problems
}

/// `check` d'un programme d'après ses sources : les ids appelés sous `src/` de `manifest_dir`
/// (`env!("CARGO_MANIFEST_DIR")`), plus ceux composés à l'exécution (`extra`).
pub fn check_crate(locales: Locales, manifest_dir: &str, extra: &[&str]) -> Vec<String> {
    let mut used = ids_in(&Path::new(manifest_dir).join("src"));
    used.extend(extra.iter().map(|id| id.to_string()));
    check(locales, &used)
}

/// Ids des messages appelés en toutes lettres dans les sources sous `dir` (`.rs`, `.ts`) :
/// `t!("id"` et `t("id"`. Un id composé à l'exécution (`format!`) n'y est pas.
pub fn ids_in(dir: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return ids };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            ids.extend(ids_in(&path));
        } else if path.extension().is_some_and(|e| e == "rs" || e == "ts") {
            ids.extend(ids_in_text(&std::fs::read_to_string(&path).unwrap_or_default()));
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

fn ids_in_text(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for call in ["t!(\"", "t(\""] {
        for (at, _) in text.match_indices(call) {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let rest = &text[at + call.len()..];
            if let Some(end) = rest.find('"') {
                ids.push(rest[..end].to_string());
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCALES: Locales = &[
        ("fr", "hello = Bonjour { $name } !\nbye = Au revoir\ncount = { $n ->\n    [one] { $n } capture\n   *[other] { $n } captures\n}\n"),
        ("en", "hello = Hello { $name }!\ncount = { $n ->\n    [one] { $n } capture\n   *[other] { $n } captures\n}\n"),
    ];

    #[test]
    fn langue_demandee_systeme_ou_anglais() {
        assert_eq!(resolve(LOCALES, Some("fr")), "fr");
        assert_eq!(resolve(LOCALES, Some("fr-CA")), "fr");
        assert_eq!(resolve(LOCALES, Some("EN_us")), "en");
        // Inconnue : celle du système si on l'a, sinon l'anglais.
        assert!(["fr", "en"].contains(&resolve(LOCALES, Some("de")).as_str()));
        assert_eq!(resolve(&[("fr", ""), ("en", "")], Some("de")), resolve(&[("fr", ""), ("en", "")], None));
    }

    #[test]
    fn messages_variables_pluriels_et_repli() {
        let en = Catalog::new(LOCALES, Some("en"));
        assert_eq!(en.tr("hello", &[("name", "Alex".into())]), "Hello Alex!");
        assert_eq!(en.tr("count", &[("n", 1.into())]), "1 capture");
        assert_eq!(en.tr("count", &[("n", 3.into())]), "3 captures");
        // Absent en anglais : pris en français ; absent partout : son id.
        assert_eq!(en.tr("bye", &[]), "Au revoir");
        assert!(!en.has_own("bye") && en.has_own("hello"));
        assert_eq!(en.tr("nope", &[]), "nope");
        let fr = Catalog::new(LOCALES, Some("fr"));
        assert_eq!(fr.tr("hello", &[("name", "Alex".into())]), "Bonjour Alex !");
    }

    #[test]
    fn macro_et_langue_courante() {
        init(LOCALES, Some("en"));
        assert_eq!(language(), "en");
        assert_eq!(t!("hello", name = "Claudette"), "Hello Claudette!");
        init(LOCALES, Some("fr"));
        assert_eq!(t!("bye"), "Au revoir");
    }

    #[test]
    fn verification_des_langues() {
        let problems = check(LOCALES, &["hello".into(), "absent".into()]);
        assert_eq!(problems, ["en.ftl : « bye » manque", "« absent » appelé mais absent de fr.ftl"]);
        let broken: Locales = &[("fr", "a = A\nb = { \n")];
        assert!(check(broken, &[]).iter().any(|p| p.starts_with("fr.ftl : ")));
    }

    #[test]
    fn ids_trouves_dans_les_sources() {
        let text = r#"say(t!("menu-quit")); x.set("no"); let a = t("menu-say", { n }); get("x"); t!("x", e = 1)"#;
        assert_eq!(ids_in_text(text), ["menu-quit", "x", "menu-say"]);
    }
}

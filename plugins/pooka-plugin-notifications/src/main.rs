//! Plugin Pooka : notifications Windows sur l'avatar (voir `listener`). Propre à Windows : ailleurs,
//! l'exe se compile (le workspace des plugins se compile partout) mais s'arrête aussitôt.

#[cfg(windows)]
mod listener;

/// Textes du plugin, dans la langue de Pooka (`POOKA_LANG`).
#[cfg_attr(not(windows), allow(dead_code))]
const LOCALES: pooka_i18n::Locales = &[("fr", include_str!("../locales/fr.ftl")), ("en", include_str!("../locales/en.ftl"))];

fn main() {
    #[cfg(windows)]
    listener::main();
    #[cfg(not(windows))]
    {
        eprintln!("pooka-plugin-notifications : Windows seulement.");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn langues_completes() {
        let problems = pooka_i18n::check_crate(super::LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

//! Markdown en page HTML, à côté du fichier : `notes.md` → `notes.html`. Une page complète, lisible
//! seule (styles dedans) ; son titre est le premier titre du texte, sinon le nom du fichier. Les
//! images et liens relatifs marchent toujours : la page est dans le même dossier.

use std::path::{Path, PathBuf};

use pulldown_cmark::{html, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::{beside, failed, free_path, stem};

pub const EXTENSIONS: &[&str] = &["md", "markdown"];

const STYLE: &str = "body{max-width:46rem;margin:2rem auto;padding:0 1rem;font:16px/1.6 system-ui,-apple-system,'Segoe UI',sans-serif;color:#1f2328}\
h1,h2,h3{line-height:1.25}h1,h2{border-bottom:1px solid #d1d9e0;padding-bottom:.3em}\
code{font:.9em 'Cascadia Mono',Consolas,monospace;background:#f2f4f7;padding:.1em .3em;border-radius:4px}\
pre{background:#f6f8fa;padding:1em;border-radius:6px;overflow:auto}pre code{background:none;padding:0}\
blockquote{margin:0;padding:0 1em;color:#59636e;border-left:.25em solid #d1d9e0}\
table{border-collapse:collapse}th,td{border:1px solid #d1d9e0;padding:.4em .8em}img{max-width:100%}\
@media (prefers-color-scheme:dark){body{background:#0d1117;color:#e6edf3}code,pre{background:#161b22}h1,h2,th,td,blockquote{border-color:#3d444d}}";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Texte du premier titre de niveau 1 (sinon du premier titre).
fn title(markdown: &str) -> Option<String> {
    let mut best: Option<(HeadingLevel, String)> = None;
    let mut current: Option<(HeadingLevel, String)> = None;
    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => current = Some((level, String::new())),
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, text)) = &mut current {
                    text.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, text)) = current.take().filter(|(_, t)| !t.trim().is_empty()) {
                    if level == HeadingLevel::H1 {
                        return Some(text.trim().to_string());
                    }
                    best.get_or_insert((level, text));
                }
            }
            _ => {}
        }
    }
    best.map(|(_, text)| text.trim().to_string())
}

/// La page HTML d'un texte Markdown.
pub fn render(markdown: &str, fallback_title: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES;
    let mut body = String::new();
    html::push_html(&mut body, Parser::new_ext(markdown, options));
    let title = escape(&title(markdown).unwrap_or_else(|| fallback_title.to_string()));
    format!("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n{body}</body>\n</html>\n")
}

/// Écrit la page à côté du fichier ; renvoie son chemin.
pub fn convert(path: &Path) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(path).map_err(|e| failed(path, e))?;
    let out = free_path(&beside(path), &stem(path), "html");
    std::fs::write(&out, render(text.trim_start_matches('\u{feff}'), &stem(path))).map_err(|e| failed(&out, e))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_complete() {
        let page = render("Intro\n\n## Sous-titre\n\n# Pommes & \"poires\"\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] fait\n", "notes");
        assert!(page.contains("<title>Pommes &amp; &quot;poires&quot;</title>"));
        assert!(page.contains("<h2>Sous-titre</h2>"));
        assert!(page.contains("<table>"));
        assert!(page.contains("type=\"checkbox\""));
        assert!(page.contains("<meta charset=\"utf-8\">"));
        assert!(render("Sans titre", "notes").contains("<title>notes</title>"));
        assert!(render("### Petit `code`", "notes").contains("<title>Petit code</title>"));
    }

    #[test]
    fn fichier_a_cote() {
        let dir = std::env::temp_dir().join(format!("pooka-md-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let md = dir.join("notes.md");
        std::fs::write(&md, "\u{feff}# Été\n\nTexte **gras**.\n").unwrap();
        let out = convert(&md).unwrap();
        assert_eq!(out, dir.join("notes.html"));
        let page = std::fs::read_to_string(&out).unwrap();
        assert!(page.contains("<title>Été</title>") && page.contains("<strong>gras</strong>"));
        assert_eq!(convert(&md).unwrap(), dir.join("notes-2.html"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Modifications de config.yaml ligne à ligne : seules les lignes du réglage changent, et les
//! commentaires, l'ordre et la mise en forme du reste sont gardés (relire le fichier par
//! serde_yaml puis le réécrire les perdrait). Un réglage est une clé d'un bloc : l'entrée d'un
//! plugin dans `plugins:` (`Block::Plugin`), ou le haut du fichier (`Block::Top`).
//!
//! - Une clé réglée garde le commentaire de sa ligne (à la même colonne si la place le permet).
//! - Une clé absente reprend la place de son exemple commenté (`#    idle: 300   # facultatif`),
//!   commentaire compris ; sinon elle s'ajoute après la dernière ligne du bloc.
//! - Une liste en ligne (`[a, b]`) devient une liste en colonne quand on y touche.

use std::sync::Mutex;

use pooka_i18n::t;

/// Une écriture à la fois dans config.yaml (le cœur, les plugins, le menu « Réglages »).
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy)]
pub enum Block<'a> {
    /// Le haut du fichier (`hotkey`, `updates`…).
    Top,
    /// L'entrée `- name: <plugin>` de `plugins:`.
    Plugin(&'a str),
}

/// Modifie config.yaml par `edit`, qui reçoit son texte ; rien n'est écrit s'il est inchangé.
/// Sans config.yaml, `edit` part d'un texte vide, et le fichier naît de l'écriture.
pub fn edit(edit: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = super::config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let updated = edit(&text)?;
    if updated != text {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, updated).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Valeur YAML entre guillemets doubles.
pub fn quote(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
    format!("\"{escaped}\"")
}

/// Texte en YAML : tel quel s'il se relit à l'identique (`http://x:8123/`, `Win+Alt+Space`),
/// sinon entre guillemets (`"500"`, `"true"`, `"a: b"`…).
pub fn scalar(value: &str) -> String {
    let plain = value.trim() == value
        && value.starts_with(|c: char| c.is_alphanumeric() || c == '/' || c == '.')
        && serde_yaml::from_str::<serde_yaml::Value>(value).ok() == Some(serde_yaml::Value::String(value.into()));
    if plain { value.to_string() } else { quote(value) }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Ligne vide ou de commentaire : elle ne termine pas un bloc, même en début de ligne.
fn is_comment(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

/// Début du commentaire de `text` (un `#` précédé d'un blanc, hors guillemets).
fn comment_at(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    let mut blank = true;
    for (i, c) in text.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '#' && blank => return Some(i),
            None if (c == '"' || c == '\'') && blank => quote = Some(c),
            None => {}
        }
        blank = c.is_whitespace();
    }
    None
}

/// `text` sans son commentaire.
fn strip_comment(text: &str) -> &str {
    comment_at(text).map_or(text, |i| &text[..i]).trim()
}

/// Valeur d'un scalaire YAML en texte (`"Un"` → `Un`, `42` → `42`).
fn unquote(raw: &str) -> String {
    match serde_yaml::from_str::<serde_yaml::Value>(raw) {
        Ok(serde_yaml::Value::String(s)) => s,
        Ok(serde_yaml::Value::Number(n)) => n.to_string(),
        Ok(serde_yaml::Value::Bool(b)) => b.to_string(),
        _ => raw.trim_matches(['"', '\'']).to_string(),
    }
}

/// Lignes d'un bloc : ses clés sont dans `from..end`, au retrait `keys`.
#[derive(Clone, Copy)]
struct Span {
    from: usize,
    end: usize,
    keys: usize,
}

fn span(lines: &[String], block: Block) -> Result<Span, String> {
    let Block::Plugin(plugin) = block else {
        return Ok(Span { from: 0, end: lines.len(), keys: 0 });
    };
    let is_entry = |l: &String| {
        let rest = l.trim_start().strip_prefix("- ").map(str::trim_start);
        rest.and_then(|r| r.strip_prefix("name:")).map(|v| unquote(strip_comment(v))).as_deref() == Some(plugin)
    };
    let start = lines.iter().position(is_entry).ok_or_else(|| t!("yaml-no-plugin", plugin = plugin))?;
    let dash = indent(&lines[start]);
    let end = (start + 1..lines.len()).find(|&i| !is_comment(&lines[i]) && indent(&lines[i]) <= dash).unwrap_or(lines.len());
    Ok(Span { from: start + 1, end, keys: dash + 2 })
}

/// Ligne de la clé `key` du bloc.
fn key_line(lines: &[String], s: Span, key: &str) -> Option<usize> {
    (s.from..s.end).find(|&i| indent(&lines[i]) == s.keys && lines[i].trim_start().starts_with(&format!("{key}:")))
}

/// Ligne d'un exemple commenté de la clé (`#    idle: 300`), la clé au retrait du bloc à peu
/// de chose près, et position de son `:`.
fn commented_line(lines: &[String], s: Span, key: &str) -> Option<(usize, usize)> {
    (s.from..s.end).find_map(|i| {
        let line = &lines[i];
        let hash = line.find('#').filter(|&h| line[..h].trim().is_empty())?;
        let rest = &line[hash + 1..];
        let at = hash + 1 + indent(rest);
        (at >= s.keys && at <= s.keys + 2 && rest.trim_start().starts_with(&format!("{key}:"))).then_some((i, at + key.len()))
    })
}

/// Fin (exclue) de la valeur de la clé de la ligne `k` : ses lignes plus en retrait, ou les
/// éléments `- ` d'une liste au même retrait. Les commentaires qui suivent n'en sont pas.
fn value_end(lines: &[String], s: Span, k: usize) -> usize {
    let mut end = k + 1;
    for (i, line) in lines.iter().enumerate().take(s.end).skip(k + 1) {
        if is_comment(line) {
            continue;
        }
        if indent(line) > s.keys || (indent(line) == s.keys && line.trim_start().starts_with('-')) {
            end = i + 1;
        } else {
            break;
        }
    }
    end
}

/// Où ajouter une clé absente : après la dernière ligne du bloc (hors commentaires).
fn append_at(lines: &[String], s: Span) -> usize {
    (s.from.saturating_sub(1)..s.end).rfind(|&i| !is_comment(&lines[i])).map_or(s.from, |i| i + 1)
}

/// `new` à la place de `old`, avec le commentaire de `old` (cherché après `colon`, le `:` de sa
/// clé), à sa colonne si la place le permet.
fn keep_comment(old: &str, colon: usize, new: String) -> String {
    match comment_at(&old[colon + 1..]) {
        Some(i) => {
            let hash = colon + 1 + i;
            let width = hash.max(new.chars().count() + 1);
            format!("{new:<width$}{}", &old[hash..])
        }
        None => new,
    }
}

fn split(text: &str) -> (Vec<String>, &'static str) {
    (text.lines().map(String::from).collect(), if text.contains("\r\n") { "\r\n" } else { "\n" })
}

fn join(text: &str, lines: Vec<String>, newline: &str) -> String {
    let unchanged = text.lines().eq(lines.iter().map(String::as_str));
    if unchanged { text.to_string() } else { lines.join(newline) + newline }
}

/// Texte de config.yaml avec `key: value` (`value` déjà en YAML) dans le bloc. Une valeur en
/// plusieurs lignes (une liste) est remplacée en entier.
pub fn set(text: &str, block: Block, key: &str, value: &str) -> Result<String, String> {
    let (mut lines, newline) = split(text);
    let s = span(&lines, block)?;
    let new = format!("{}{key}: {value}", " ".repeat(s.keys));
    if let Some(k) = key_line(&lines, s, key) {
        let end = value_end(&lines, s, k);
        lines[k] = keep_comment(&lines[k], lines[k].find(':').unwrap_or(0), new);
        lines.drain(k + 1..end);
    } else if let Some((k, colon)) = commented_line(&lines, s, key) {
        lines[k] = keep_comment(&lines[k], colon, new);
    } else {
        lines.insert(append_at(&lines, s), new);
    }
    Ok(join(text, lines, newline))
}

/// Texte de config.yaml sans la clé `key` du bloc (sa valeur reprend celle par défaut). Une
/// ligne qui porte un commentaire redevient un exemple commenté (`#    idle: 300   # …`), que
/// `set` reprendra ; sinon elle part, avec sa valeur en plusieurs lignes.
pub fn remove(text: &str, block: Block, key: &str) -> Result<String, String> {
    let (mut lines, newline) = split(text);
    let s = span(&lines, block)?;
    if let Some(k) = key_line(&lines, s, key) {
        let end = value_end(&lines, s, k);
        let colon = lines[k].find(':').unwrap_or(0);
        match comment_at(&lines[k][colon + 1..]).filter(|_| end == k + 1) {
            Some(i) => {
                // Le `#` en tête décale la ligne d'un cran : le commentaire garde sa colonne s'il
                // a la place.
                let hash = colon + 1 + i;
                let line = &lines[k];
                let gap = if line[..hash].ends_with("  ") { 1 } else { 0 };
                lines[k] = format!("#{}{}", &line[..hash - gap], &line[hash..]);
            }
            None => {
                lines.drain(k..end);
            }
        }
    }
    Ok(join(text, lines, newline))
}

/// Ligne de la liste `key` du bloc, prête à recevoir des éléments `- ` : créée au besoin (à la
/// place de son exemple commenté s'il y en a un), une liste vide (`[]`) ou en ligne (`[a, b]`)
/// mise en colonne. Rend la ligne de la clé et le retrait de ses éléments.
fn open_list(lines: &mut Vec<String>, s: Span, key: &str) -> Result<(usize, usize), String> {
    let bare = format!("{}{key}:", " ".repeat(s.keys));
    let k = match key_line(lines, s, key) {
        Some(k) => k,
        None => {
            let k = match commented_line(lines, s, key) {
                Some((k, colon)) => {
                    lines[k] = keep_comment(&lines[k], colon, bare.clone());
                    k
                }
                None => {
                    let k = append_at(lines, s);
                    lines.insert(k, bare.clone());
                    k
                }
            };
            return Ok((k, s.keys + 2));
        }
    };
    let colon = lines[k].find(':').unwrap_or(0);
    let after = strip_comment(&lines[k][colon + 1..]).to_string();
    let items: Vec<String> = match after.as_str() {
        "" => Vec::new(),
        "[]" | "~" | "null" => {
            lines[k] = keep_comment(&lines[k], colon, bare);
            Vec::new()
        }
        inline if inline.starts_with('[') => {
            let values: Vec<serde_yaml::Value> = serde_yaml::from_str(inline).map_err(|_| t!("yaml-bad-list", key = key))?;
            lines[k] = keep_comment(&lines[k], colon, bare);
            values
                .iter()
                .map(|v| match v {
                    serde_yaml::Value::String(t) => Ok(quote(t)),
                    serde_yaml::Value::Number(n) => Ok(n.to_string()),
                    serde_yaml::Value::Bool(b) => Ok(b.to_string()),
                    _ => Err(t!("yaml-complex-list", key = key)),
                })
                .collect::<Result<_, _>>()?
        }
        _ => return Err(t!("yaml-not-list", key = key)),
    };
    let item_indent = (k + 1..value_end(lines, s, k)).find(|&i| lines[i].trim_start().starts_with("- ")).map_or(s.keys + 2, |i| indent(&lines[i]));
    for (n, item) in items.iter().enumerate() {
        lines.insert(k + 1 + n, format!("{}- {item}", " ".repeat(item_indent)));
    }
    Ok((k, item_indent))
}

/// Valeur de l'élément `- valeur` d'une liste.
fn item_value(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("- ")?;
    Some(unquote(strip_comment(rest)))
}

/// Texte de config.yaml avec `value` ajoutée à la liste `key` du bloc (créée au besoin). Rien ne
/// change si la valeur y est déjà.
pub fn add_to_list(text: &str, block: Block, key: &str, value: &str) -> Result<String, String> {
    let (mut lines, newline) = split(text);
    let s = span(&lines, block)?;
    let (k, item_indent) = open_list(&mut lines, s, key)?;
    let s = Span { end: s.end + lines.len() - text.lines().count(), ..s };
    let end = value_end(&lines, s, k);
    if (k + 1..end).any(|i| item_value(&lines[i]).as_deref() == Some(value)) {
        return Ok(text.to_string());
    }
    lines.insert(end, format!("{}- {}", " ".repeat(item_indent), quote(value)));
    Ok(join(text, lines, newline))
}

/// Texte de config.yaml avec le plugin `name` dans `plugins:` : son exemple commenté
/// (`#  - name: <name>   # …`) s'il y en a un dans la section, sinon une entrée `- name: <name>`
/// après la dernière ; la section naît au bas du fichier s'il n'en a pas. Rien ne change si le
/// plugin y est déjà.
pub fn add_plugin(text: &str, name: &str) -> Result<String, String> {
    let (mut lines, newline) = split(text);
    let entry = |line: &str| line.trim_start().strip_prefix("- ").and_then(|r| r.trim_start().strip_prefix("name:")).map(|v| unquote(strip_comment(v)));
    let top = lines.iter().position(|l| indent(l) == 0 && strip_comment(l).strip_prefix("plugins:").is_some());
    let Some(k) = top else {
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend(["plugins:".to_string(), format!("  - name: {}", scalar(name))]);
        return Ok(join(text, lines, newline));
    };
    match strip_comment(&lines[k]["plugins:".len()..]) {
        "" => {}
        "[]" | "~" | "null" => lines[k] = keep_comment(&lines[k], "plugins".len(), "plugins:".into()),
        _ => return Err(t!("yaml-not-list", key = "plugins")),
    }
    // La section : jusqu'à la prochaine clé du haut (un `- ` en début de ligne en fait partie).
    let end = (k + 1..lines.len()).find(|&i| !is_comment(&lines[i]) && indent(&lines[i]) == 0 && !lines[i].starts_with('-')).unwrap_or(lines.len());
    if (k + 1..end).any(|i| !is_comment(&lines[i]) && entry(&lines[i]).as_deref() == Some(name)) {
        return Ok(text.to_string());
    }
    let dash = (k + 1..end).find(|&i| !is_comment(&lines[i]) && entry(&lines[i]).is_some()).map_or(2, |i| indent(&lines[i]));
    let new = format!("{}- name: {}", " ".repeat(dash), scalar(name));
    let example = (k + 1..end).find(|&i| {
        let line = lines[i].trim_start();
        line.starts_with('#') && entry(line.trim_start_matches('#')).as_deref() == Some(name)
    });
    match example {
        Some(i) => {
            let colon = lines[i].find("name:").map_or(0, |c| c + "name".len());
            lines[i] = keep_comment(&lines[i], colon, new);
        }
        None => {
            let last = (k + 1..end).rfind(|&i| !is_comment(&lines[i])).unwrap_or(k);
            lines.insert(last + 1, new);
        }
    }
    Ok(join(text, lines, newline))
}

/// Texte de config.yaml sans `value` dans la liste `key` du bloc ; une liste vidée devient `[]`.
/// Une valeur seule (`key: valeur`) compte pour une liste d'un élément.
pub fn remove_from_list(text: &str, block: Block, key: &str, value: &str) -> Result<String, String> {
    let (mut lines, newline) = split(text);
    let s = span(&lines, block)?;
    let Some(k) = key_line(&lines, s, key) else {
        return Ok(text.to_string());
    };
    let colon = lines[k].find(':').unwrap_or(0);
    let after = strip_comment(&lines[k][colon + 1..]).to_string();
    if !after.is_empty() && !after.starts_with('[') && !matches!(after.as_str(), "~" | "null") {
        if unquote(&after) != value {
            return Ok(text.to_string());
        }
        lines[k] = keep_comment(&lines[k], colon, format!("{}{key}: []", " ".repeat(s.keys)));
        return Ok(join(text, lines, newline));
    }
    let (k, _) = open_list(&mut lines, s, key)?;
    let s = Span { end: s.end + lines.len() - text.lines().count(), ..s };
    let end = value_end(&lines, s, k);
    let Some(i) = (k + 1..end).find(|&i| item_value(&lines[i]).as_deref() == Some(value)) else {
        return Ok(text.to_string());
    };
    lines.remove(i);
    if !(k + 1..end - 1).any(|i| lines[i].trim_start().starts_with('-')) {
        let colon = lines[k].find(':').unwrap_or(0);
        lines[k] = keep_comment(&lines[k], colon, format!("{}{key}: []", " ".repeat(s.keys)));
    }
    Ok(join(text, lines, newline))
}

/// Texte de config.yaml avec la table `key` du bloc : une liste dont chaque élément est une ligne
/// de `rows`, ses cellules `(colonne, valeur déjà en YAML)` l'une sous l'autre. Elle remplace
/// l'ancienne en entier (les commentaires glissés entre ses lignes partent avec elle) ; sans
/// ligne, `key: []`.
pub fn set_table(text: &str, block: Block, key: &str, rows: &[Vec<(String, String)>]) -> Result<String, String> {
    // La clé d'abord, à sa place et vidée de son ancienne valeur ; ses lignes ensuite.
    let placed = set(text, block, key, "[]")?;
    let rows: Vec<&Vec<(String, String)>> = rows.iter().filter(|r| !r.is_empty()).collect();
    if rows.is_empty() {
        return Ok(placed);
    }
    let (mut lines, newline) = split(&placed);
    let s = span(&lines, block)?;
    let k = key_line(&lines, s, key).ok_or_else(|| t!("yaml-not-list", key = key))?;
    let colon = lines[k].find(':').unwrap_or(0);
    lines[k] = keep_comment(&lines[k], colon, format!("{}{key}:", " ".repeat(s.keys)));
    let pad = " ".repeat(s.keys + 2);
    let cells = rows.iter().flat_map(|row| row.iter().enumerate().map(|(i, (column, value))| format!("{pad}{}{column}: {value}", if i == 0 { "- " } else { "  " })));
    let cells: Vec<String> = cells.collect();
    lines.splice(k + 1..k + 1, cells);
    Ok(join(text, lines, newline))
}

#[cfg(test)]
mod tests {
    use super::Block::Plugin as P;
    use super::{add_plugin, add_to_list, quote, remove, remove_from_list, scalar, set, set_table, Block};

    fn row(cells: &[(&str, &str)]) -> Vec<(String, String)> {
        cells.iter().map(|(c, v)| (c.to_string(), v.to_string())).collect()
    }

    #[test]
    fn table_creee_remplacee_puis_videe() {
        let apps = [row(&[("name", "Kanban"), ("url", "http://x:8097/"), ("height", "320")]), row(&[]), row(&[("name", "\"A: b\"")])];
        let out = set_table(CONFIG, P("a"), "apps", &apps).unwrap();
        let table = "  - name: a
    url: http://x
    apps:
      - name: Kanban
        url: http://x:8097/
        height: 320
      - name: \"A: b\"
  - name: b
";
        assert!(out.contains(table), "{out}");
        assert!(out.starts_with("# commentaire gardé
") && out.ends_with("# fin
"));
        // Relue comme une liste de tables, sans toucher aux voisines.
        let read: serde_yaml::Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(read["plugins"][0]["apps"][0]["height"], 320);
        assert_eq!(read["plugins"][0]["apps"][1]["name"], "A: b");
        assert_eq!(read["plugins"][1]["ignore"][0], "Un");
        // Remplacée en entier, puis vidée ; inchangée, rien ne bouge.
        let one = [row(&[("name", "Seule")])];
        let out = set_table(&out, P("a"), "apps", &one).unwrap();
        assert!(out.contains("    url: http://x
    apps:
      - name: Seule
  - name: b
"), "{out}");
        assert_eq!(set_table(&out, P("a"), "apps", &one).unwrap(), out);
        let out = set_table(&out, P("a"), "apps", &[]).unwrap();
        assert!(out.contains("    url: http://x
    apps: []
  - name: b
"), "{out}");
        assert!(set_table(CONFIG, P("absent"), "apps", &one).is_err());
        // En haut du fichier, et en CRLF.
        let out = set_table("a: 1
", Block::Top, "apps", &one).unwrap();
        assert_eq!(out, "a: 1
apps:
  - name: Seule
");
    }

    /// Entrée dont le nom porte un commentaire, avec une clé commentée en début de ligne.
    const COMMENTED: &str = "plugins:
  - name: ctx   # source
    titles: true             # vie privée
#    interval: 500           # facultatif ; en ms
    ocr: http://x/ocr   # OCR

menu:
  - label: A
";

    #[test]
    fn regle_une_cle_en_gardant_son_commentaire() {
        let out = set(COMMENTED, P("ctx"), "titles", "false").unwrap();
        assert!(out.contains("    titles: false            # vie privée\n"));
        assert_eq!(out.lines().count(), COMMENTED.lines().count());
    }

    #[test]
    fn reprend_la_place_de_l_exemple_commente() {
        let out = set(COMMENTED, P("ctx"), "interval", "250").unwrap();
        assert!(out.contains("    titles: true             # vie privée\n    interval: 250            # facultatif ; en ms\n    ocr:"));
        assert_eq!(out.lines().count(), COMMENTED.lines().count());
    }

    #[test]
    fn ajoute_la_cle_apres_la_derniere_ligne_de_l_entree() {
        let out = set(COMMENTED, P("ctx"), "ocr_enabled", "false").unwrap();
        assert!(out.contains("    ocr: http://x/ocr   # OCR\n    ocr_enabled: false\n\nmenu:\n"));
        assert_eq!(set(&out, P("ctx"), "ocr_enabled", "false").unwrap(), out);
        assert!(set(&out, P("ctx"), "ocr_enabled", "true").unwrap().contains("    ocr_enabled: true\n"));
    }

    #[test]
    fn commentaire_trop_proche_decale() {
        let out = set(COMMENTED, P("ctx"), "ocr", "\"http://longue.adresse/ocr\"").unwrap();
        assert!(out.contains("    ocr: \"http://longue.adresse/ocr\" # OCR\n"));
    }

    #[test]
    fn diese_dans_une_valeur_entre_guillemets() {
        let text = "plugins:\n  - name: a\n    title: \"Mes # trucs\"   # titre\n";
        assert_eq!(set(text, P("a"), "title", "\"Autre\"").unwrap(), "plugins:\n  - name: a\n    title: \"Autre\"         # titre\n");
    }

    #[test]
    fn cle_du_haut_du_fichier() {
        let text = "# pooka\nprofiles:\n  default:\n# hotkey: Ctrl+Shift+M   # raccourci du menu\nmenu:\n  - label: A\n";
        let out = set(text, Block::Top, "hotkey", "Win+Alt+M").unwrap();
        assert!(out.contains("  default:\nhotkey: Win+Alt+M        # raccourci du menu\nmenu:\n"));
        let out = set(&out, Block::Top, "updates", "beta").unwrap();
        assert!(out.ends_with("  - label: A\nupdates: beta\n"));
        // Une clé d'un profil n'est pas une clé du haut du fichier.
        assert!(!set(text, Block::Top, "default", "x").unwrap().contains("  default: x"));
    }

    #[test]
    fn retire_une_cle_et_sa_liste() {
        let text = "plugins:\n  - name: a\n    url: http://x\n    menu:\n      - light.a\n      - light.b\n    # fin\n  - name: b\n";
        assert_eq!(remove(text, P("a"), "menu").unwrap(), "plugins:\n  - name: a\n    url: http://x\n    # fin\n  - name: b\n");
        assert_eq!(remove(text, P("a"), "absente").unwrap(), text);
        // Une liste remplacée par une valeur part en entier.
        assert_eq!(set(text, P("a"), "menu", "[]").unwrap(), "plugins:\n  - name: a\n    url: http://x\n    menu: []\n    # fin\n  - name: b\n");
    }

    #[test]
    fn une_cle_commentee_redevient_un_exemple() {
        let set_ = set(COMMENTED, P("ctx"), "interval", "250").unwrap();
        // Aller-retour : l'exemple revient à sa place, avec la dernière valeur.
        assert_eq!(remove(&set_, P("ctx"), "interval").unwrap(), COMMENTED.replace("interval: 500", "interval: 250"));
        let out = remove(COMMENTED, P("ctx"), "ocr").unwrap();
        assert!(out.contains("\n#    ocr: http://x/ocr  # OCR\n"));
        // Sans place pour garder la colonne : décalé d'un cran.
        let top = "hotkey: Win+M # menu\n";
        assert_eq!(remove(top, Block::Top, "hotkey").unwrap(), "#hotkey: Win+M # menu\n");
        assert_eq!(set(&remove(top, Block::Top, "hotkey").unwrap(), Block::Top, "hotkey", "Win+N").unwrap(), "hotkey: Win+N  # menu\n");
    }

    #[test]
    fn scalaires() {
        assert_eq!(scalar("http://192.168.1.10:8123/"), "http://192.168.1.10:8123/");
        assert_eq!(scalar("Win+Alt+Space"), "Win+Alt+Space");
        assert_eq!(scalar("D:/captures"), "D:/captures");
        assert_eq!(scalar("pooka Bureau"), "pooka Bureau");
        assert_eq!(scalar("500"), "\"500\"");
        assert_eq!(scalar("true"), "\"true\"");
        assert_eq!(scalar("a: b"), "\"a: b\"");
        assert_eq!(scalar("x #y"), "\"x #y\"");
        assert_eq!(scalar("- x"), "\"- x\"");
        assert_eq!(scalar(""), "\"\"");
        assert_eq!(quote("deux\nlignes \"x\""), "\"deux\\nlignes \\\"x\\\"\"");
    }

    const CONFIG: &str = "# commentaire gardé
profiles:
  default:
plugins:
  - name: a
    url: http://x
  - name: b
    ignore:
      - \"Un\"
# fin
";

    #[test]
    fn cree_la_liste() {
        let out = add_to_list(CONFIG, P("a"), "ignore", "Teams").unwrap();
        assert!(out.contains("  - name: a\n    url: http://x\n    ignore:\n      - \"Teams\"\n  - name: b\n"));
        assert!(out.starts_with("# commentaire gardé\n") && out.ends_with("# fin\n"));
    }

    #[test]
    fn ajoute_a_la_liste() {
        let out = add_to_list(CONFIG, P("b"), "ignore", "Deux \"x\"").unwrap();
        assert!(out.contains("    ignore:\n      - \"Un\"\n      - \"Deux \\\"x\\\"\"\n# fin\n"));
    }

    #[test]
    fn deja_present() {
        assert_eq!(add_to_list(CONFIG, P("b"), "ignore", "Un").unwrap(), CONFIG);
    }

    #[test]
    fn liste_vide_en_ligne_et_exemple_commente() {
        let text = "plugins:\n  - name: a\n    ignore: []   # applis\n";
        assert_eq!(add_to_list(text, P("a"), "ignore", "X").unwrap(), "plugins:\n  - name: a\n    ignore:      # applis\n      - \"X\"\n");
        let inline = "plugins:\n  - name: a\n    args: [C:/projets/demo, -x]\n";
        assert_eq!(add_to_list(inline, P("a"), "args", "y").unwrap(), "plugins:\n  - name: a\n    args:\n      - \"C:/projets/demo\"\n      - \"-x\"\n      - \"y\"\n");
        let commented = "plugins:\n  - name: t\n    shell: nu\n#    args: []                # facultatif\n";
        assert_eq!(add_to_list(commented, P("t"), "args", "-l").unwrap(), "plugins:\n  - name: t\n    shell: nu\n    args:                    # facultatif\n      - \"-l\"\n");
    }

    #[test]
    fn liste_au_meme_retrait_que_sa_cle() {
        let text = "plugins:\n  - name: a\n    menu:\n    - light.a\n    url: http://x\n";
        assert_eq!(add_to_list(text, P("a"), "menu", "light.b").unwrap(), "plugins:\n  - name: a\n    menu:\n    - light.a\n    - \"light.b\"\n    url: http://x\n");
    }

    #[test]
    fn retire_de_la_liste() {
        let text = "plugins:\n  - name: ha\n    media_player:            # lecteurs\n      - media_player.cuisine\n      - \"media_player.roam\"\n    presence: true\n";
        let out = remove_from_list(text, P("ha"), "media_player", "media_player.roam").unwrap();
        assert_eq!(out, "plugins:\n  - name: ha\n    media_player:            # lecteurs\n      - media_player.cuisine\n    presence: true\n");
        let out = remove_from_list(&out, P("ha"), "media_player", "media_player.cuisine").unwrap();
        assert_eq!(out, "plugins:\n  - name: ha\n    media_player: []         # lecteurs\n    presence: true\n");
        assert_eq!(remove_from_list(&out, P("ha"), "media_player", "absent").unwrap(), out);
        assert_eq!(remove_from_list(text, P("ha"), "menu", "x").unwrap(), text);
    }

    #[test]
    fn retire_une_valeur_seule() {
        let text = "plugins:\n  - name: ha\n    media_player: media_player.salon   # lecteur\n    presence: true\n";
        assert_eq!(remove_from_list(text, P("ha"), "media_player", "autre").unwrap(), text);
        let out = remove_from_list(text, P("ha"), "media_player", "media_player.salon").unwrap();
        assert_eq!(out, "plugins:\n  - name: ha\n    media_player: []                   # lecteur\n    presence: true\n");
    }

    #[test]
    fn crlf_et_refus() {
        let crlf = "plugins:\r\n  - name: a\r\n    ignore: []\r\n";
        assert_eq!(add_to_list(crlf, P("a"), "ignore", "X").unwrap(), "plugins:\r\n  - name: a\r\n    ignore:\r\n      - \"X\"\r\n");
        assert!(add_to_list("plugins:\n  - name: a\n    ignore: Y\n", P("a"), "ignore", "X").is_err());
        assert!(add_to_list(CONFIG, P("zz"), "ignore", "X").is_err());
    }

    #[test]
    fn ajoute_un_plugin() {
        // À la place de son exemple commenté, commentaire compris.
        let text = "plugins:
  - name: a   # A
#  - name: b             # B
menu:
  - label: M
";
        let out = add_plugin(text, "b").unwrap();
        let line = out.lines().nth(2).unwrap();
        assert!(line.starts_with("  - name: b ") && line.ends_with("# B"), "{line}");
        assert_eq!(out.lines().count(), text.lines().count());
        // Déjà là : rien ne change.
        assert_eq!(add_plugin(&out, "a").unwrap(), out);
        // Sans exemple : après la dernière entrée, avant la clé suivante.
        assert_eq!(add_plugin(text, "c").unwrap(), "plugins:
  - name: a   # A
  - name: c
#  - name: b             # B
menu:
  - label: M
");
        // Entrées au bord gauche.
        assert_eq!(add_plugin("plugins:
- name: a
menu: []
", "b").unwrap(), "plugins:
- name: a
- name: b
menu: []
");
        // Liste vide, pas de section, pas de fichier.
        assert_eq!(add_plugin("plugins: []
", "a").unwrap(), "plugins:
  - name: a
");
        assert_eq!(add_plugin("language: fr
", "a").unwrap(), "language: fr

plugins:
  - name: a
");
        assert_eq!(add_plugin("", "a").unwrap(), "plugins:
  - name: a
");
        assert!(add_plugin("plugins: oui
", "a").is_err());
    }

    /// La config de départ, réglée par le menu : un plugin en exemple décommenté à sa place, avec
    /// son adresse ; un autre coupé ; la langue choisie. Elle se relit.
    #[test]
    fn config_de_depart_reglee_par_le_menu() {
        for (code, text) in crate::STARTER_CONFIGS {
            let out = add_plugin(text, "pooka-plugin-ha").unwrap();
            assert_eq!(out.lines().count(), text.lines().count(), "{code}");
            let out = set(&out, P("pooka-plugin-ha"), "url", "http://ha:8123/").unwrap();
            let out = set(&out, P("pooka-plugin-terminal"), "enabled", "false").unwrap();
            let out = set(&out, Block::Top, "language", "en").unwrap();
            let config: crate::Config = serde_yaml::from_str(&out).unwrap_or_else(|e| panic!("{code} : {e}
{out}"));
            assert_eq!(config.language.as_deref(), Some("en"));
            let plugins = config.plugins.unwrap();
            let ha = plugins.iter().find(|e| e.name == "pooka-plugin-ha").expect("ha");
            assert_eq!(ha.settings.get("url").and_then(|v| v.as_str()), Some("http://ha:8123/"));
            assert_eq!(plugins.iter().find(|e| e.name == "pooka-plugin-terminal").and_then(|e| e.enabled), Some(false));
            assert_eq!(plugins.len(), 4, "{code}");
            // Remis en marche : la clé part.
            let back: crate::Config = serde_yaml::from_str(&remove(&out, P("pooka-plugin-terminal"), "enabled").unwrap()).unwrap();
            assert!(back.plugins.unwrap().iter().all(|e| e.enabled.is_none()), "{code}");
        }
    }
}

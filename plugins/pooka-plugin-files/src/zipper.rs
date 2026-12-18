//! Archive zip de fichiers et de dossiers déposés, à côté du premier : `rapport.zip` (un fichier),
//! `photos.zip` (un dossier, et tout ce qu'il contient, sous `photos/`). Plusieurs éléments vont
//! chacun sous son nom ; deux du même nom deviennent `nom (2)`. Une archive ratée est effacée.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::{beside, failed, free_path, stem};

/// Un élément de l'archive : son chemin sur le disque (`None` : un dossier) et son nom dedans.
struct Entry {
    file: Option<PathBuf>,
    name: String,
}

/// Tout ce qui va dans l'archive, dossiers compris, et la taille des fichiers.
fn entries(paths: &[PathBuf]) -> Result<(Vec<Entry>, u64), String> {
    let mut out = Vec::new();
    let mut total = 0;
    let mut taken = HashSet::new();
    for path in paths {
        let name = unique(&mut taken, &path.file_name().unwrap_or_default().to_string_lossy());
        if path.is_dir() {
            for item in walkdir::WalkDir::new(path).follow_links(false).sort_by_file_name() {
                let item = item.map_err(|e| failed(path, e))?;
                let rel = item.path().strip_prefix(path).unwrap_or(item.path());
                let inner: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                let name = std::iter::once(name.clone()).chain(inner).collect::<Vec<_>>().join("/");
                if item.file_type().is_dir() {
                    out.push(Entry { file: None, name: format!("{name}/") });
                } else if item.file_type().is_file() {
                    total += item.metadata().map_or(0, |m| m.len());
                    out.push(Entry { file: Some(item.into_path()), name });
                }
            }
        } else {
            total += std::fs::metadata(path).map_err(|e| failed(path, e))?.len();
            out.push(Entry { file: Some(path.clone()), name });
        }
    }
    Ok((out, total))
}

/// `name`, ou `name (2)`… si un autre élément porte déjà ce nom à la racine de l'archive.
fn unique(taken: &mut HashSet<String>, name: &str) -> String {
    let (base, ext) = match name.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut candidate = name.to_string();
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{base} ({n}){ext}");
        n += 1;
    }
    candidate
}

/// Date de modification d'un fichier, à la manière du zip (heure locale, à 2 s près, depuis 1980).
fn modified(path: &Path) -> DateTime {
    use chrono::{Datelike, Timelike};
    let Some(time) = std::fs::metadata(path).and_then(|m| m.modified()).ok() else { return DateTime::default() };
    let t: chrono::DateTime<chrono::Local> = time.into();
    DateTime::from_date_and_time(t.year().clamp(1980, 2107) as u16, t.month() as u8, t.day() as u8, t.hour() as u8, t.minute() as u8, t.second() as u8).unwrap_or_default()
}

/// Met `paths` dans une archive à côté du premier ; `progress(écrits, total)`, en octets, au fil
/// de l'eau. Renvoie le chemin de l'archive.
pub fn zip(paths: &[PathBuf], mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let first = paths.first().ok_or("aucun chemin")?;
    let (entries, total) = entries(paths)?;
    let out = free_path(&beside(first), &stem(first), "zip");
    let written = write(&out, &entries, total, &mut progress);
    if written.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    written.map(|()| out)
}

fn write(out: &Path, entries: &[Entry], total: u64, progress: &mut impl FnMut(u64, u64)) -> Result<(), String> {
    let mut zip = ZipWriter::new(File::create(out).map_err(|e| failed(out, e))?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut done = 0;
    let mut buffer = vec![0; 256 * 1024];
    for entry in entries {
        let Some(file) = &entry.file else {
            zip.add_directory(entry.name.as_str(), options).map_err(|e| failed(out, e))?;
            continue;
        };
        let mut input = File::open(file).map_err(|e| failed(file, e))?;
        let size = input.metadata().map_or(0, |m| m.len());
        let options = options.last_modified_time(modified(file)).large_file(size >= u32::MAX as u64);
        zip.start_file(entry.name.as_str(), options).map_err(|e| failed(out, e))?;
        loop {
            let n = input.read(&mut buffer).map_err(|e| failed(file, e))?;
            if n == 0 {
                break;
            }
            zip.write_all(&buffer[..n]).map_err(|e| failed(out, e))?;
            done += n as u64;
            progress(done, total);
        }
    }
    zip.finish().map_err(|e| failed(out, e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_de_fichiers_et_de_dossiers() {
        let dir = std::env::temp_dir().join(format!("pooka-zip-{}", std::process::id()));
        let photos = dir.join("photos");
        std::fs::create_dir_all(photos.join("vide")).unwrap();
        std::fs::create_dir_all(photos.join("été")).unwrap();
        std::fs::write(photos.join("été").join("a.txt"), "plage").unwrap();
        std::fs::write(dir.join("rapport.md"), "# Rapport\n").unwrap();
        std::fs::create_dir_all(dir.join("autre")).unwrap();
        std::fs::write(dir.join("autre").join("rapport.md"), "autre").unwrap();

        let mut calls = 0;
        let out = zip(&[dir.join("rapport.md"), photos.clone(), dir.join("autre").join("rapport.md")], |_, _| calls += 1).unwrap();
        assert_eq!(out, dir.join("rapport.zip"));
        assert!(calls >= 2);

        let mut archive = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = archive.file_names().map(String::from).collect();
        names.sort();
        assert_eq!(names, ["photos/", "photos/vide/", "photos/été/", "photos/été/a.txt", "rapport (2).md", "rapport.md"]);
        let mut text = String::new();
        archive.by_name("photos/été/a.txt").unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, "plage");
        // Jamais écrasée : la suivante prend un autre nom.
        assert_eq!(zip(&[photos.clone()], |_, _| {}).unwrap(), dir.join("photos.zip"));
        assert_eq!(zip(&[photos], |_, _| {}).unwrap(), dir.join("photos-2.zip"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

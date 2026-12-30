//! Gespeicherte Warteschlangen im Ordner "Queue" des Datenordners .

use crate::edition::QUEUE_EXT;
use std::path::{Path, PathBuf};

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("Queue")
}

/// Dateiname aus einem eingegebenen Namen; verbotene Zeichen werden zu "_".
pub fn file_for(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    let name = name.strip_suffix(&format!(".{QUEUE_EXT}")).unwrap_or(name).trim();
    if name.is_empty() {
        return None;
    }
    let safe: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    Some(dir.join(format!("{safe}.{QUEUE_EXT}")))
}

/// Gespeicherte Warteschlangen: (Name ohne Endung, Pfad), nach Name oder neueste zuerst.
pub fn list(dir: &Path, by_date: bool) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<(String, PathBuf, std::time::SystemTime)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(QUEUE_EXT)))
        .map(|p| {
            let t = p.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            (p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), p, t)
        })
        .collect();
    if by_date {
        v.sort_by(|a, b| b.2.cmp(&a.2));
    } else {
        v.sort_by_key(|a| a.0.to_lowercase());
    }
    v.into_iter().map(|(n, p, _)| (n, p)).collect()
}

/// Vorschau einer Datei: (Name, Ziel) je Eintrag.
pub fn preview(text: &str) -> Vec<(String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 {
                return None;
            }
            let dst = if f[0] == "O" { crate::remote::QueueOp::decode(f[5]).map(|o| o.label()).unwrap_or_default() } else { f[5].to_string() };
            Some((f[3].to_string(), dst))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fileject-qf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_become_safe_file_names() {
        let d = Path::new("C:\\Q");
        assert_eq!(file_for(d, " Nacht: Backup? "), Some(d.join(format!("Nacht_ Backup_.{QUEUE_EXT}"))));
        assert_eq!(file_for(d, &format!("a.{QUEUE_EXT}")), Some(d.join(format!("a.{QUEUE_EXT}"))));
        assert_eq!(file_for(d, "   "), None);
    }

    #[test]
    fn lists_only_queue_files_sorted() {
        let d = tmp("list");
        std::fs::write(d.join(format!("b.{QUEUE_EXT}")), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(d.join(format!("A.{QUEUE_EXT}")), "x").unwrap();
        std::fs::write(d.join("notes.txt"), "x").unwrap();
        let names = |v: Vec<(String, PathBuf)>| v.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!(names(list(&d, false)), ["A", "b"]);
        assert_eq!(names(list(&d, true)), ["A", "b"]);
        // b neu schreiben: jetzt ist b das neueste
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(d.join(format!("b.{QUEUE_EXT}")), "y").unwrap();
        assert_eq!(names(list(&d, true)), ["b", "A"]);
        assert!(list(&d.join("fehlt"), false).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn preview_shows_name_and_target() {
        let text = "Fileject queue 2\r\nD\t1\t0\treadme.txt\t/pub/readme.txt\tC:\\dl\\readme.txt\t12\t0\tsite\t\r\nkaputt\r\n";
        assert_eq!(preview(text), vec![("readme.txt".to_string(), "C:\\dl\\readme.txt".to_string())]);
    }
}

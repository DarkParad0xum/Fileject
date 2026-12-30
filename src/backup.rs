//! Konfiguration sichern und wiederherstellen. Eine Sicherung ist ein
//! Ordner mit Kopien der Dateien aus dem Datenordner.

use std::path::Path;

/// Ein Teil der Konfiguration: Bezeichnung und die Dateien oder Ordner dazu.
pub struct Item {
    pub label: &'static str,
    pub files: &'static [&'static str],
}

pub const ITEMS: &[Item] = &[
    Item { label: "Settings", files: &["settings.json"] },
    Item { label: "Sites", files: &["sites.json"] },
    Item { label: "Trusted host keys and certificates", files: &["trusted.json", "known_hosts"] },
    Item { label: "Custom Commands", files: &["commands.json"] },
    Item { label: "Scheduled Tasks", files: &["schedule.json"] },
    Item { label: "File Exists Rules", files: &["exists.json", "seltrans.json"] },
    Item { label: "Saved Queues", files: &["Queue"] },
    Item { label: "SSH Keys", files: &["Keys"] },
];

/// Alles Vorhandene aus `data` nach `dest` kopieren; Anzahl der kopierten Teile.
pub fn backup(data: &Path, dest: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dest)?;
    let mut n = 0;
    for it in ITEMS {
        let mut any = false;
        for f in it.files {
            any |= copy_any(&data.join(f), &dest.join(f))?;
        }
        n += usize::from(any);
    }
    Ok(n)
}

/// Welche Teile (Index in ITEMS) in einer Sicherung stecken.
pub fn available(src: &Path) -> Vec<usize> {
    (0..ITEMS.len()).filter(|&k| ITEMS[k].files.iter().any(|f| src.join(f).exists())).collect()
}

/// Die gewählten Teile aus `src` nach `data` zurückkopieren.
pub fn restore(src: &Path, data: &Path, chosen: &[usize]) -> std::io::Result<()> {
    for &k in chosen {
        for f in ITEMS.get(k).map(|i| i.files).unwrap_or_default() {
            copy_any(&src.join(f), &data.join(f))?;
        }
    }
    Ok(())
}

/// Datei oder Ordner (rekursiv) kopieren; false, wenn die Quelle fehlt.
fn copy_any(src: &Path, dst: &Path) -> std::io::Result<bool> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)?.flatten() {
            copy_any(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(true)
    } else if src.is_file() {
        std::fs::copy(src, dst)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fileject-bk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn backup_copies_files_and_folders_that_exist() {
        let d = tmp("b");
        let (data, dest) = (d.join("data"), d.join("bk"));
        std::fs::create_dir_all(data.join("Queue")).unwrap();
        std::fs::write(data.join("settings.json"), "{}").unwrap();
        std::fs::write(data.join("Queue").join("a.queue"), "q").unwrap();
        assert_eq!(backup(&data, &dest).unwrap(), 2);
        assert_eq!(std::fs::read_to_string(dest.join("Queue").join("a.queue")).unwrap(), "q");
        assert_eq!(available(&dest), vec![0, 6]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn restore_brings_back_only_the_chosen_parts() {
        let d = tmp("r");
        let (data, bk) = (d.join("data"), d.join("bk"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&bk).unwrap();
        std::fs::write(bk.join("settings.json"), "alt").unwrap();
        std::fs::write(bk.join("sites.json"), "alte Seiten").unwrap();
        std::fs::write(data.join("settings.json"), "neu").unwrap();
        std::fs::write(data.join("sites.json"), "neue Seiten").unwrap();
        restore(&bk, &data, &[1]).unwrap();
        assert_eq!(std::fs::read_to_string(data.join("settings.json")).unwrap(), "neu");
        assert_eq!(std::fs::read_to_string(data.join("sites.json")).unwrap(), "alte Seiten");
        assert!(available(&d.join("fehlt")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}

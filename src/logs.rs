//! Protokolldateien (Einstellungen > Allgemein > Logs): Sitzungsprotokoll, Protokolle für
//! Upload, Download und Site-to-Site, Größengrenze, Ordner je Sitzung, ZIP und Anzahl.

use crate::i18n::{tr, trf};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Ergebnis einer Übertragung für die Protokolle Upload, Download und Site-to-Site.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Ok,
    Failed(String),
    Skipped,
}

/// Einstellungen > Logs > Dateiübertragung: was in die Übertragungsprotokolle kommt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    pub ok: bool,
    pub fail: bool,
    pub skip: bool,
}

impl Filter {
    pub fn wants(&self, o: &Outcome) -> bool {
        match o {
            Outcome::Ok => self.ok,
            Outcome::Failed(_) => self.fail,
            Outcome::Skipped => self.skip,
        }
    }
}

/// Zähler je Art für die Zusammenfassung am Ende der Warteschlange.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
    pub failed: u64,
    pub skipped: u64,
}

impl Tally {
    pub fn add(&mut self, o: &Outcome, size: u64) {
        match o {
            Outcome::Ok => {
                self.files += 1;
                self.bytes += size;
            }
            Outcome::Failed(_) => self.failed += 1,
            Outcome::Skipped => self.skipped += 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.files + self.failed + self.skipped == 0
    }

    pub fn summary(&self) -> String {
        let n = |v: u64| v.to_string();
        trf("SUMMARY  %s files (%s bytes), %s failed, %s skipped", &[&n(self.files as u64), &n(self.bytes), &n(self.failed as u64), &n(self.skipped as u64)])
    }
}

pub fn transfer_line(o: &Outcome, src: &str, dst: &str, size: u64) -> String {
    match o {
        Outcome::Ok => format!("OK  {src} -> {dst} ({size} {})", tr("bytes")),
        Outcome::Failed(msg) => format!("{}  {src} -> {dst}: {msg}", tr("Error").to_uppercase()),
        Outcome::Skipped => format!("{}  {src} -> {dst}", tr("Skipped").to_uppercase()),
    }
}

/// Datei für `kind` am Tag `date`. Mit Größengrenze geht es in "-2", "-3" ... weiter, sobald
/// eine Datei voll ist.
pub fn file_for(dir: &Path, kind: &str, date: &str, limit: Option<u64>) -> PathBuf {
    let name = |n: u32| if n == 1 { format!("{kind}-{date}.log") } else { format!("{kind}-{date}-{n}.log") };
    let Some(limit) = limit else { return dir.join(name(1)) };
    (1..)
        .map(|n| dir.join(name(n)))
        .find(|p| std::fs::metadata(p).map(|m| m.len() < limit).unwrap_or(true))
        .unwrap()
}

/// Eine Zeile mit Uhrzeit anhängen.
pub fn append(path: &Path, time: &str, text: &str) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{time}] {text}");
    }
}

/// `x.log` zu `x.zip` packen (ein Eintrag, Deflate) und das Protokoll löschen.
pub fn zip_file(path: &Path) -> io::Result<PathBuf> {
    let data = std::fs::read(path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&data)?;
    let packed = enc.finish()?;
    let crc = crc32fast::hash(&data);
    let (time, date) = dos_time(std::fs::metadata(path).and_then(|m| m.modified()).ok());
    let n = name.as_bytes();
    let mut z = Vec::with_capacity(packed.len() + 2 * n.len() + 100);
    let u16le = |z: &mut Vec<u8>, v: u16| z.extend_from_slice(&v.to_le_bytes());
    let u32le = |z: &mut Vec<u8>, v: u32| z.extend_from_slice(&v.to_le_bytes());
    // Lokaler Kopf
    u32le(&mut z, 0x0403_4b50);
    for v in [20u16, 0x0800, 8, time, date] {
        u16le(&mut z, v);
    }
    for v in [crc, packed.len() as u32, data.len() as u32] {
        u32le(&mut z, v);
    }
    u16le(&mut z, n.len() as u16);
    u16le(&mut z, 0);
    z.extend_from_slice(n);
    z.extend_from_slice(&packed);
    // Zentrales Verzeichnis
    let cd = z.len() as u32;
    u32le(&mut z, 0x0201_4b50);
    for v in [20u16, 20, 0x0800, 8, time, date] {
        u16le(&mut z, v);
    }
    for v in [crc, packed.len() as u32, data.len() as u32] {
        u32le(&mut z, v);
    }
    for v in [n.len() as u16, 0, 0, 0, 0] {
        u16le(&mut z, v);
    }
    u32le(&mut z, 0);
    u32le(&mut z, 0);
    z.extend_from_slice(n);
    let cd_len = z.len() as u32 - cd;
    // Abschluss
    u32le(&mut z, 0x0605_4b50);
    for v in [0u16, 0, 1, 1] {
        u16le(&mut z, v);
    }
    u32le(&mut z, cd_len);
    u32le(&mut z, cd);
    u16le(&mut z, 0);
    let out = path.with_extension("zip");
    std::fs::write(&out, z)?;
    std::fs::remove_file(path)?;
    Ok(out)
}

/// Ist das ein Sitzungsordner ("2026-11-16 00-45-12")?
fn is_session_folder(name: &str) -> bool {
    chrono::NaiveDateTime::parse_from_str(name, "%Y-%m-%d %H-%M-%S").is_ok()
}

/// Eine eigene Protokolldatei ("Fileject-2026-11-16.log", "Upload-...zip")? Fremde .log
/// und .zip im selben Ordner fasst das Aufräumen nicht an.
fn is_own_log(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    p.extension().is_some_and(|x| x == "log" || x == "zip") && ["Fileject", "Upload", "Download", "SiteToSite"].iter().chain(crate::edition::OLD_NAMES).any(|k| name.strip_prefix(k).is_some_and(|r| r.starts_with('-')))
}

/// Einstellungen > Logs > "Logs löschen": .log, .zip und Sitzungsordner, sonst nichts.
pub fn delete_logs(dir: &Path) {
    for p in std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| is_session_folder(&n.to_string_lossy())) {
                let _ = std::fs::remove_dir_all(&p);
            }
        } else if p.extension().is_some_and(|x| x == "log" || x == "zip") {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Zeit und Datum im DOS-Format für den ZIP-Kopf.
fn dos_time(t: Option<std::time::SystemTime>) -> (u16, u16) {
    use chrono::{Datelike, Timelike};
    let d: chrono::DateTime<chrono::Local> = t.map(Into::into).unwrap_or_else(chrono::Local::now);
    let time = (d.hour() << 11 | d.minute() << 5 | d.second() / 2) as u16;
    let date = (((d.year() - 1980).max(0) as u32) << 9 | d.month() << 5 | d.day()) as u16;
    (time, date)
}

/// Aufräumen in `dir`: abgeschlossene `.log` packen (außer `current`), dann nur die
/// neuesten `keep` Protokolle behalten (0 = alle). `folders`: es zählen die Sitzungsordner.
pub fn housekeeping(dir: &Path, zip: bool, keep: usize, folders: bool, current: &[PathBuf]) {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    if zip {
        for p in entries.iter().filter(|p| is_own_log(p) && p.extension().is_some_and(|x| x == "log") && !current.contains(p)) {
            let _ = zip_file(p);
        }
    }
    if keep == 0 {
        return;
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .into_iter()
        .filter(|p| if folders { p.is_dir() && p.file_name().is_some_and(|n| is_session_folder(&n.to_string_lossy())) } else { is_own_log(p) && !current.contains(p) })
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    logs.sort();
    let current_count = if folders { 0 } else { current.iter().filter(|p| p.exists()).count() };
    let room = keep.saturating_sub(current_count);
    while logs.len() > room {
        let (_, p) = logs.remove(0);
        let _ = if folders { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fileject-logs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn housekeeping_only_touches_its_own_logs() {
        let d = tmp("own");
        std::fs::write(d.join("Rechnung.zip"), "x").unwrap();
        std::fs::write(d.join("notizen.log"), "x").unwrap();
        std::fs::create_dir_all(d.join("Projekte")).unwrap();
        std::fs::write(d.join("Projekte").join("wichtig.txt"), "x").unwrap();
        std::fs::write(d.join("Fileject-2026-11-01.log"), "x").unwrap();
        std::fs::write(d.join("Upload-2026-11-02.zip"), "x").unwrap();
        std::fs::create_dir_all(d.join("2026-11-01 08-00-00")).unwrap();
        std::fs::create_dir_all(d.join("2026-11-02 08-00-00")).unwrap();
        housekeeping(&d, true, 1, true, &[]);
        assert!(d.join("Projekte").join("wichtig.txt").exists(), "fremder Ordner bleibt");
        assert!(!d.join("2026-11-01 08-00-00").exists() && d.join("2026-11-02 08-00-00").exists());
        housekeeping(&d, true, 1, false, &[]);
        assert!(d.join("Rechnung.zip").exists() && d.join("notizen.log").exists(), "fremde Dateien bleiben, auch ungepackt");
        let own: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("Fileject-") || n.starts_with("Upload-")).collect();
        assert_eq!(own.len(), 1, "von den eigenen bleibt das neueste: {own:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn transfer_filter_follows_checkboxes() {
        let f = Filter { ok: true, fail: false, skip: true };
        assert!(f.wants(&Outcome::Ok));
        assert!(!f.wants(&Outcome::Failed("x".into())));
        assert!(f.wants(&Outcome::Skipped));
    }

    #[test]
    fn summary_counts_each_outcome() {
        let mut t = Tally::default();
        assert!(t.is_empty());
        t.add(&Outcome::Ok, 1000);
        t.add(&Outcome::Ok, 24);
        t.add(&Outcome::Failed("x".into()), 50);
        t.add(&Outcome::Skipped, 70);
        assert_eq!(t.summary(), trf("SUMMARY  %s files (%s bytes), %s failed, %s skipped", &["2", "1024", "1", "1"]));
    }

    #[test]
    fn transfer_line_reads_well() {
        assert_eq!(transfer_line(&Outcome::Ok, "/pub/a.iso", r"C:\Daten\a.iso", 2048), format!(r"OK  /pub/a.iso -> C:\Daten\a.iso (2048 {})", tr("bytes")));
        assert_eq!(transfer_line(&Outcome::Failed("550 No such file".into()), "/x", "/y", 0), format!("{}  /x -> /y: 550 No such file", tr("Error").to_uppercase()));
        assert_eq!(transfer_line(&Outcome::Skipped, "/x", "/y", 5), format!("{}  /x -> /y", tr("Skipped").to_uppercase()));
    }

    #[test]
    fn session_log_rolls_over_at_the_limit() {
        let d = tmp("roll");
        let a = file_for(&d, "Fileject", "2026-11-16", Some(10));
        assert_eq!(a.file_name().unwrap(), "Fileject-2026-11-16.log");
        std::fs::write(&a, "0123456789").unwrap();
        let b = file_for(&d, "Fileject", "2026-11-16", Some(10));
        assert_eq!(b.file_name().unwrap(), "Fileject-2026-11-16-2.log");
        assert_eq!(file_for(&d, "Fileject", "2026-11-16", None), a, "ohne Grenze immer die erste");
    }

    #[test]
    fn finished_logs_are_zipped() {
        use std::io::Read;
        let d = tmp("zip");
        let old = d.join("Upload-2026-11-15.log");
        let cur = d.join("Upload-2026-11-16.log");
        std::fs::write(&old, "alte Zeilen\n".repeat(50)).unwrap();
        std::fs::write(&cur, "heute\n").unwrap();
        housekeeping(&d, true, 0, false, &[cur.clone()]);
        assert!(!old.exists(), "altes Protokoll gepackt");
        assert!(cur.exists(), "aktuelles bleibt");
        let z = std::fs::read(d.join("Upload-2026-11-15.zip")).unwrap();
        assert_eq!(&z[..4], b"PK\x03\x04");
        // Inhalt zurück: lokaler Kopf 30 Bytes + Name, dann Deflate-Daten
        let name_len = u16::from_le_bytes([z[26], z[27]]) as usize;
        let mut out = String::new();
        flate2::read::DeflateDecoder::new(&z[30 + name_len..]).read_to_string(&mut out).unwrap();
        assert_eq!(out, "alte Zeilen\n".repeat(50));
    }

    /// Von Hand: FILEJECT_ZIPTEST=<Ordner> packt die .log darin, zum Gegenprüfen mit
    /// Windows (Expand-Archive).
    #[test]
    #[ignore]
    fn zip_external() {
        let d = PathBuf::from(std::env::var("FILEJECT_ZIPTEST").unwrap());
        housekeeping(&d, true, 0, false, &[]);
    }

    #[test]
    fn only_the_newest_logs_are_kept() {
        let d = tmp("keep");
        for n in 1..=5 {
            std::fs::write(d.join(format!("Fileject-2026-11-1{n}.log")), "x").unwrap();
        }
        housekeeping(&d, false, 2, false, &[]);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["Fileject-2026-11-14.log", "Fileject-2026-11-15.log"]);
    }

    #[test]
    fn delete_logs_takes_only_logs() {
        let d = tmp("delete");
        std::fs::write(d.join("Fileject-2026-11-15.log"), "x").unwrap();
        std::fs::write(d.join("Upload-2026-11-14.zip"), "x").unwrap();
        std::fs::write(d.join("notiz.txt"), "bleibt").unwrap();
        std::fs::create_dir_all(d.join("2026-11-13 10-00-00")).unwrap();
        std::fs::create_dir_all(d.join("Eigener Ordner")).unwrap();
        delete_logs(&d);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["Eigener Ordner", "notiz.txt"]);
    }

    #[test]
    fn session_folders_count_as_logs() {
        let d = tmp("folders");
        for n in 1..=3 {
            std::fs::create_dir_all(d.join(format!("2026-11-1{n} 10-00-00"))).unwrap();
        }
        housekeeping(&d, false, 1, true, &[]);
        let left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["2026-11-13 10-00-00"]);
    }
}

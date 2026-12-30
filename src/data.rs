//! Wo die Daten liegen, und das INI-Format im Speicher.
//!
//! Ab Werk portabel: alles neben der exe. `-non-portable` oder die MSI legen die Daten nach %APPDATA%\Fileject.

use crate::edition::OLD_NAMES;
use std::path::{Path, PathBuf};

/// Liegt neben der exe, wenn die MSI installiert hat (Programme\Fileject ist nicht beschreibbar).
pub const INSTALLED_MARKER: &str = "Fileject.installed";

pub fn installed(exe_dir: &Path) -> bool {
    exe_dir.join(INSTALLED_MARKER).is_file() || OLD_NAMES.iter().any(|n| exe_dir.join(format!("{n}.installed")).is_file())
}

/// Der Datenordner `dir`, oder der gleich daneben unter dem alten Namen, solange nur dort Daten liegen.
pub fn in_use(dir: PathBuf) -> PathBuf {
    let used = |d: &Path| ["settings.json", "sites.json"].iter().any(|f| d.join(f).is_file()) || OLD_NAMES.iter().any(|n| d.join(format!("{n}.ini")).is_file());
    if used(&dir) {
        return dir;
    }
    OLD_NAMES.iter().map(|n| dir.with_file_name(n)).find(|d| used(d)).unwrap_or(dir)
}

/// Datenordner und ob portabel: `-datafolder=` gewinnt, dann `-portable`, dann `-non-portable`
/// oder die Markierung der MSI (dann %APPDATA%\Fileject), sonst neben der exe.
pub fn choose_data_dir(exe_dir: &Path, args: &[String], appdata: Option<PathBuf>, installed: bool) -> (PathBuf, bool) {
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    let portable = has("-portable") || !(has("-non-portable") || installed);
    let custom = args.iter().find_map(|a| a.strip_prefix("-datafolder=").map(PathBuf::from));
    let dir = match custom {
        Some(c) => c,
        None if portable => exe_dir.to_path_buf(),
        None => appdata.unwrap_or_else(|| exe_dir.to_path_buf()).join("Fileject"),
    };
    (dir, portable)
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub exe_dir: PathBuf,
    pub data_dir: PathBuf,
    pub portable: bool,
}

impl Paths {
    pub fn detect(args: &[String]) -> Paths {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let (mut data_dir, portable) = choose_data_dir(&exe_dir, args, std::env::var_os("APPDATA").map(PathBuf::from), installed(&exe_dir));
        // Die MSI installiert in einen neuen Ordner, die Daten der alten Fassung blieben nebenan
        let chosen = args.iter().any(|a| a.starts_with("-datafolder="));
        if !chosen && (!portable || exe_dir.join(crate::update::USER_MARKER).is_file()) {
            data_dir = in_use(data_dir);
        }
        let _ = std::fs::create_dir_all(&data_dir);
        Paths { exe_dir, data_dir, portable }
    }

    /// `known_hosts` von Fileject, getrennt von der in `.ssh`.
    pub fn known_hosts(&self) -> PathBuf {
        self.file("known_hosts")
    }

    /// Eigener Ordner für SSH-Schlüssel, Vorgabe beim Erstellen.
    pub fn ssh_keys(&self) -> PathBuf {
        self.file("Keys")
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.data_dir.join(name)
    }
}

/// Abschnitte mit Schlüsseln und Werten, die Reihenfolge bleibt.
#[derive(Clone, Debug, Default)]
pub struct Ini {
    pub sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        let text = text.trim_start_matches('\u{feff}');
        let mut current: Option<usize> = None;
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            if line.eq_ignore_ascii_case("[UTF8/MIXED]") {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
                ini.sections.push((line[1..line.len() - 1].to_string(), Vec::new()));
                current = Some(ini.sections.len() - 1);
                continue;
            }
            if let (Some(i), Some((k, v))) = (current, line.split_once('=')) {
                ini.sections[i].1.push((k.to_string(), v.to_string()));
            }
        }
        ini
    }

    pub fn load(path: &Path) -> Ini {
        std::fs::read(path)
            .map(|b| Ini::parse(&String::from_utf8_lossy(&b)))
            .unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("[UTF8/MIXED]\r\n");
        for (name, keys) in &self.sections {
            s.push('[');
            s.push_str(name);
            s.push_str("]\r\n");
            for (k, v) in keys {
                s.push_str(k);
                s.push('=');
                s.push_str(v);
                s.push_str("\r\n");
            }
            s.push_str("\r\n");
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.to_text())?;
        std::fs::rename(&tmp, path)
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(section))
            .and_then(|(_, keys)| keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .map(|(_, v)| v.as_str())
    }

    pub fn get_or<'a>(&'a self, section: &str, key: &str, default: &'a str) -> &'a str {
        self.get(section, key).unwrap_or(default)
    }

    pub fn get_num<T: std::str::FromStr>(&self, section: &str, key: &str, default: T) -> T {
        self.get(section, key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
    }

    pub fn set(&mut self, section: &str, key: &str, value: impl Into<String>) {
        let value = value.into();
        let idx = match self.sections.iter().position(|(n, _)| n.eq_ignore_ascii_case(section)) {
            Some(i) => i,
            None => {
                self.sections.push((section.to_string(), Vec::new()));
                self.sections.len() - 1
            }
        };
        let keys = &mut self.sections[idx].1;
        if let Some(e) = keys.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            e.1 = value;
        } else {
            keys.push((key.to_string(), value));
        }
    }

    pub fn section(&self, section: &str) -> Option<&Vec<(String, String)>> {
        self.sections
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(section))
            .map(|(_, k)| k)
    }

    pub fn remove_section(&mut self, section: &str) {
        self.sections.retain(|(n, _)| !n.eq_ignore_ascii_case(section));
    }
}

/// settings.json: je Abschnitt ein Objekt, ganze Zahlen als Zahl, sonst Text.
pub fn settings_to_json(ini: &Ini) -> String {
    use serde_json::{Map, Value};
    let mut root = Map::new();
    for (name, keys) in &ini.sections {
        let sec = root.entry(name.clone()).or_insert_with(|| Value::Object(Map::new()));
        let Value::Object(sec) = sec else { continue };
        for (k, v) in keys {
            // Nur kanonische ganze Zahlen werden zur Zahl, "007" oder "1.0" bleiben Text.
            let val = match v.parse::<i64>() {
                Ok(n) if n.to_string() == *v => Value::from(n),
                _ => Value::from(v.as_str()),
            };
            sec.insert(k.clone(), val);
        }
    }
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

pub fn settings_from_json(text: &str) -> Option<Ini> {
    use serde_json::Value;
    let Value::Object(root) = serde_json::from_str::<Value>(text).ok()? else { return None };
    let mut ini = Ini::default();
    for (name, sec) in root {
        let Value::Object(sec) = sec else { continue };
        for (k, v) in sec {
            let v = match v {
                Value::String(s) => s,
                Value::Bool(b) => if b { "1".into() } else { "0".into() },
                Value::Null => String::new(),
                other => other.to_string(),
            };
            ini.set(&name, &k, v);
        }
    }
    Some(ini)
}

/// Erst in eine .tmp-Datei, dann umbenennen: ein Absturz beim Schreiben lässt die alte Datei ganz.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Alte Datei nach erfolgreichem Umzug als `<name>.bak` liegen lassen.
fn retire(old: &Path) {
    let mut bak = old.as_os_str().to_owned();
    bak.push(".bak");
    let _ = std::fs::rename(old, PathBuf::from(bak));
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct TrustedFile {
    fingerprints: Vec<String>,
    /// Fingerabdruck -> (Host, Typ), für Seiten > SSH-Hostschlüssel.
    #[serde(default)]
    hosts: std::collections::BTreeMap<String, (String, String)>,
    /// (Host, Fingerabdruck): für welche Hosts ein Fingerabdruck angenommen wurde. Ein
    /// Fingerabdruck ohne Eintrag hier stammt aus der Zeit vor der Bindung an den Host und gilt
    /// weiter überall.
    #[serde(default)]
    pairs: std::collections::BTreeSet<(String, String)>,
}

fn read_trusted_file(paths: &Paths) -> TrustedFile {
    std::fs::read_to_string(paths.file("trusted.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Host und Typ zu den vertrauten Fingerabdrücken.
pub fn trusted_hosts(paths: &Paths) -> std::collections::BTreeMap<String, (String, String)> {
    read_trusted_file(paths).hosts
}

/// Host und Typ zu einem Fingerabdruck merken.
pub fn note_trusted_host(paths: &Paths, fingerprint: &str, host: &str, kind: &str) {
    let mut f = read_trusted_file(paths);
    f.hosts.insert(fingerprint.to_string(), (host.to_string(), kind.to_string()));
    f.pairs.insert((host.to_ascii_lowercase(), fingerprint.to_string()));
    let _ = write_atomic(&paths.file("trusted.json"), &serde_json::to_string_pretty(&f).unwrap_or_default());
}

/// Fingerabdrücke aus `list`, die beim Verbinden mit `host` gelten: die für diesen Host
/// angenommenen und alte ohne Host-Bindung. Ein für Host A angenommenes Zertifikat gilt so
/// nicht mehr für jeden anderen Host.
pub fn trusted_for(paths: &Paths, list: &[String], host: &str) -> Vec<String> {
    let pairs = read_trusted_file(paths).pairs;
    let host = host.to_ascii_lowercase();
    list.iter()
        .filter(|fp| {
            let mut bound = pairs.iter().filter(|(_, f)| f == *fp).peekable();
            bound.peek().is_none() || pairs.contains(&(host.clone(), (*fp).clone()))
        })
        .cloned()
        .collect()
}

/// Wurde für `host` schon ein anderer Fingerabdruck angenommen? Dann hat sich Zertifikat oder
/// Hostschlüssel geändert: Wartung oder jemand dazwischen.
pub fn key_changed(paths: &Paths, host: &str, fingerprint: &str) -> bool {
    let host = host.to_ascii_lowercase();
    // Zertifikat und Hostschlüssel desselben Hosts sind zweierlei
    read_trusted_file(paths).pairs.iter().any(|(h, fp)| *h == host && fp != fingerprint && is_ssh(fp) == is_ssh(fingerprint))
}

/// Fingerabdruck eines SSH-Hostschlüssels? Zertifikate stehen als Hexzahlen in der Liste.
pub fn is_ssh(fingerprint: &str) -> bool {
    fingerprint.starts_with("SHA256:")
}

/// Der Host steht jetzt in `known_hosts`: seine alten Fingerabdrücke vergessen, auch `fingerprint`,
/// falls er noch ohne Host in der Liste stand. Sonst käme ein dort gelöschter Eintrag wieder.
pub fn forget_ssh(paths: &Paths, list: &mut Vec<String>, host: &str, fingerprint: &str) {
    let mut f = read_trusted_file(paths);
    let host = host.to_ascii_lowercase();
    let before = (list.len(), f.pairs.len());
    let mut gone: Vec<String> = f.pairs.iter().filter(|(h, fp)| *h == host && is_ssh(fp)).map(|(_, fp)| fp.clone()).collect();
    gone.push(fingerprint.to_string());
    f.pairs.retain(|(h, fp)| !(*h == host && is_ssh(fp)));
    list.retain(|fp| !gone.contains(fp) || f.pairs.iter().any(|(_, p)| p == fp));
    if before != (list.len(), f.pairs.len()) {
        f.fingerprints = list.clone();
        f.hosts.retain(|k, _| list.contains(k));
        let _ = write_atomic(&paths.file("trusted.json"), &serde_json::to_string_pretty(&f).unwrap_or_default());
    }
}

/// Vertraute Zertifikate (Fingerabdrücke) aus trusted.json, dazu SSH-Hostschlüssel, die noch nicht
/// in `known_hosts` stehen.
/// Eine alte Trusted.dat (eine Zeile je Eintrag) wird beim ersten Mal übernommen.
pub fn load_trusted(paths: &Paths) -> Vec<String> {
    let path = paths.file("trusted.json");
    if let Ok(t) = std::fs::read_to_string(&path) {
        return serde_json::from_str::<TrustedFile>(&t).map(|f| f.fingerprints).unwrap_or_default();
    }
    let old = paths.file("Trusted.dat");
    let Ok(text) = std::fs::read_to_string(&old) else { return Vec::new() };
    let list: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    if save_trusted(paths, &list).is_ok() {
        retire(&old);
    }
    list
}

pub fn save_trusted(paths: &Paths, list: &[String]) -> std::io::Result<()> {
    // Host-Angaben bleiben, solange ihr Fingerabdruck in der Liste steht
    let TrustedFile { mut hosts, mut pairs, .. } = read_trusted_file(paths);
    hosts.retain(|k, _| list.contains(k));
    pairs.retain(|(_, fp)| list.contains(fp));
    let text = serde_json::to_string_pretty(&TrustedFile { fingerprints: list.to_vec(), hosts, pairs }).unwrap_or_default();
    write_atomic(&paths.file("trusted.json"), &text)
}

/// Die Einstellungen aus settings.json.
#[derive(Clone, Debug)]
pub struct Settings {
    pub ini: Ini,
    pub path: PathBuf,
}

impl Settings {
    pub fn load(paths: &Paths) -> Settings {
        let path = paths.file("settings.json");
        let old = OLD_NAMES.iter().map(|n| paths.file(&format!("{n}.ini"))).find(|f| f.exists());
        let mut ini = match std::fs::read_to_string(&path) {
            Ok(text) => settings_from_json(&text).unwrap_or_else(|| {
                // Kaputte Datei nicht beim nächsten Speichern überschreiben, sondern beiseite legen
                let _ = std::fs::rename(&path, path.with_extension("json.broken"));
                Ini::default()
            }),
            Err(_) => match old {
                Some(old) => {
                    let ini = Ini::load(&old);
                    if write_atomic(&path, &settings_to_json(&ini)).is_ok() {
                        retire(&old);
                    }
                    ini
                }
                None => Ini::default(),
            },
        };
        crate::edition::upgrade_settings(&mut ini);
        if ini.section("ASCII").is_none() {
            for (i, ext) in DEFAULT_ASCII.iter().enumerate() {
                ini.set("ASCII", &format!("s{}", i + 1), *ext);
            }
        }
        Settings { ini, path }
    }

    pub fn save(&self) {
        let _ = write_atomic(&self.path, &settings_to_json(&self.ini));
    }

    pub fn lang(&self) -> Option<String> {
        self.ini.get("main", "Lang").map(str::to_string).filter(|s| !s.is_empty())
    }
    pub fn connect_timeout(&self) -> u64 {
        self.ini.get_num("main", "ConnectTimeout", 40)
    }
    pub fn retry_count(&self) -> u32 {
        self.ini.get_num("main", "RetryCount", 10)
    }
    pub fn retry_delay(&self) -> u64 {
        self.ini.get_num("main", "RetryDelay", 120)
    }
    pub fn keepalive(&self) -> u64 {
        self.ini.get_num("main", "KALV", 30)
    }
    pub fn email(&self) -> String {
        self.ini.get_or("main", "Email", "fileject@example.com").to_string()
    }
    pub fn show_hidden(&self) -> bool {
        self.ini.get_num("main", "ShowHidden", 1) == 1
    }
    pub fn editor(&self) -> String {
        self.ini.get_or("main", "edit", "notepad.exe").to_string()
    }
    pub fn ascii_exts(&self) -> Vec<String> {
        self.ini
            .section("ASCII")
            .map(|k| k.iter().map(|(_, v)| v.to_ascii_lowercase()).collect())
            .unwrap_or_default()
    }
    /// Werte eines INI-Abschnitts in Reihenfolge (s1, s2, ...).
    pub fn list(&self, section: &str) -> Vec<String> {
        self.ini.section(section).map(|k| k.iter().map(|(_, v)| v.clone()).collect()).unwrap_or_default()
    }
    /// Abschnitt durch eine Liste ersetzen (Schlüssel s1, s2, ...).
    pub fn set_list(&mut self, section: &str, items: &[String]) {
        self.ini.remove_section(section);
        for (k, v) in items.iter().enumerate() {
            self.ini.set(section, &format!("s{}", k + 1), v.clone());
        }
    }
    /// Optionen > Filter > Prioritätsliste.
    pub fn priority(&self) -> Vec<String> {
        self.list("PRIORITY")
    }
    /// Optionen > Filter > Hervorheben.
    pub fn highlight(&self) -> Vec<(String, egui::Color32)> {
        crate::filters::decode_highlight(&self.list("highlight").join("\n"))
    }
    /// 0 auto, 1 binary, 2 ascii; the menu's radio items (mnuTM0..2).
    pub fn transfer_mode(&self) -> u8 {
        self.ini.get_num("main", "TransferMode", 0)
    }
    pub fn speed_limit_down(&self) -> u64 {
        if self.ini.get_num("main", "DSLOn", 0) == 1 { self.ini.get_num("main", "DSL", 10240) } else { 0 }
    }
    pub fn speed_limit_up(&self) -> u64 {
        if self.ini.get_num("main", "USLOn", 0) == 1 { self.ini.get_num("main", "USL", 90) } else { 0 }
    }
}

/// Gesamtzähler über alle Server (Seitenverwaltung > Statistiken > Summe).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatKind {
    Up,
    Down,
    Fxp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatTotals {
    pub up: u64,
    pub down: u64,
    pub fxp: u64,
    /// Letztes Zurücksetzen bzw. Zählbeginn (OLE-Datum).
    pub since: Option<f64>,
}

fn stat_key(kind: StatKind) -> &'static str {
    match kind {
        StatKind::Up => "Up",
        StatKind::Down => "Down",
        StatKind::Fxp => "Fxp",
    }
}

pub fn stat_add(ini: &mut Ini, kind: StatKind, bytes: u64, now: f64) {
    if ini.get("Stats", "LastReset").is_none() {
        ini.set("Stats", "LastReset", format!("{now:.10}"));
    }
    let n: u64 = ini.get_num("Stats", stat_key(kind), 0);
    ini.set("Stats", stat_key(kind), (n + bytes).to_string());
}

pub fn stat_reset(ini: &mut Ini, now: f64) {
    for k in [StatKind::Up, StatKind::Down, StatKind::Fxp] {
        ini.set("Stats", stat_key(k), "0");
    }
    ini.set("Stats", "LastReset", format!("{now:.10}"));
}

pub fn stat_totals(ini: &Ini) -> StatTotals {
    StatTotals {
        up: ini.get_num("Stats", "Up", 0),
        down: ini.get_num("Stats", "Down", 0),
        fxp: ini.get_num("Stats", "Fxp", 0),
        since: ini.get("Stats", "LastReset").and_then(|v| v.trim().parse().ok()),
    }
}

/// Vorgabe der Endungen, die im Auto-Modus als Text übertragen werden.
pub const DEFAULT_ASCII: &[&str] = &[
    ".asp", ".c", ".cfm", ".cgi", ".cpp", ".css", ".dhtml", ".diz", ".h", ".htm", ".html", ".ini",
    ".mak", ".nfo", ".pas", ".php", ".php3", ".pl", ".sfv", ".shtm", ".shtml", ".tcl", ".txt",
];

/// Einstellungen aus INI-Text für Tests hinlegen.
#[cfg(test)]
pub fn write_settings(dir: &Path, ini: &str) -> std::io::Result<()> {
    std::fs::write(dir.join("settings.json"), settings_to_json(&Ini::parse(ini)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn installed_copy_keeps_its_data_in_appdata() {
        let exe = Path::new("C:\\Program Files\\Fileject");
        let appdata = Some(PathBuf::from("C:\\Users\\x\\AppData\\Roaming"));
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // portabel ohne Markierung: neben der exe
        assert_eq!(choose_data_dir(exe, &args(&[]), appdata.clone(), false), (exe.to_path_buf(), true));
        // MSI legt Fileject.installed hin: Daten nach %APPDATA%\Fileject
        assert_eq!(choose_data_dir(exe, &args(&[]), appdata.clone(), true), (PathBuf::from("C:\\Users\\x\\AppData\\Roaming\\Fileject"), false));
        // -portable gewinnt gegen die Markierung, -datafolder gegen alles
        assert_eq!(choose_data_dir(exe, &args(&["-portable"]), appdata.clone(), true), (exe.to_path_buf(), true));
        assert_eq!(choose_data_dir(exe, &args(&["-datafolder=D:\\x"]), appdata.clone(), true).0, PathBuf::from("D:\\x"));
        assert_eq!(choose_data_dir(exe, &args(&["-non-portable"]), appdata, false).1, false);
    }
    use super::*;

    fn temp_paths(tag: &str) -> Paths {
        let dir = std::env::temp_dir().join(format!("fileject-data-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Paths { exe_dir: dir.clone(), data_dir: dir, portable: true }
    }

    #[test]
    fn settings_json_keeps_numbers_as_numbers_and_text_as_text() {
        let mut ini = Ini::default();
        ini.set("main", "Lang", "German");
        ini.set("main", "Dark", "1");
        ini.set("main", "Code", "007");
        ini.set("ASCII", "s1", "txt");
        let json = settings_to_json(&ini);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["main"]["Dark"], serde_json::json!(1));
        assert_eq!(v["main"]["Lang"], serde_json::json!("German"));
        assert_eq!(v["main"]["Code"], serde_json::json!("007"), "führende Null bleibt");
        let back = settings_from_json(&json).expect("lesbar");
        assert_eq!(back.get("main", "Dark"), Some("1"));
        assert_eq!(back.get("main", "Code"), Some("007"));
        assert_eq!(back.get("ASCII", "s1"), Some("txt"));
    }

    #[test]
    fn totals_count_up_and_reset() {
        let mut ini = Ini::default();
        stat_add(&mut ini, StatKind::Up, 100, 45000.0);
        stat_add(&mut ini, StatKind::Up, 50, 45001.0);
        stat_add(&mut ini, StatKind::Fxp, 7, 45002.0);
        let t = stat_totals(&ini);
        assert_eq!((t.up, t.down, t.fxp), (150, 0, 7));
        assert_eq!(t.since, Some(45000.0), "Zählbeginn ist das erste Zählen");
        stat_reset(&mut ini, 46000.0);
        let t = stat_totals(&ini);
        assert_eq!((t.up, t.down, t.fxp, t.since), (0, 0, 0, Some(46000.0)));
    }

    #[test]
    fn trust_applies_only_to_the_host_it_was_given_for() {
        let paths = temp_paths("trust-host");
        save_trusted(&paths, &["ALT".to_string(), "A".to_string(), "W".to_string()]).unwrap();
        note_trusted_host(&paths, "A", "ftp.firma.de", "SSL");
        // gleiches selbstsigniertes Zertifikat auf zwei Hosts
        note_trusted_host(&paths, "W", "nas1.lan", "SSL");
        note_trusted_host(&paths, "W", "nas2.lan", "SSL");
        let list = load_trusted(&paths);
        let mut f = trusted_for(&paths, &list, "ftp.firma.de");
        f.sort();
        assert_eq!(f, ["A", "ALT"], "eigener Eintrag und alter ohne Host");
        assert!(!trusted_for(&paths, &list, "boese.example").contains(&"A".to_string()), "A gilt nicht für fremde Hosts");
        assert!(trusted_for(&paths, &list, "FTP.Firma.de").contains(&"A".to_string()), "Hostname ohne Groß/klein");
        assert!(trusted_for(&paths, &list, "nas1.lan").contains(&"W".to_string()));
        assert!(trusted_for(&paths, &list, "nas2.lan").contains(&"W".to_string()), "zweiter Host verdrängt den ersten nicht");
        assert!(!trusted_for(&paths, &["X".to_string()], "nas1.lan").contains(&"W".to_string()), "nur was in der Liste steht");
        let _ = std::fs::remove_dir_all(paths.data_dir.clone());
    }

    #[test]
    fn a_changed_key_of_a_known_host_is_noticed() {
        let paths = temp_paths("trust-changed");
        save_trusted(&paths, &["ALT".to_string()]).unwrap();
        note_trusted_host(&paths, "ALT", "sftp.firma.de", "SSH");
        assert!(key_changed(&paths, "sftp.firma.de", "NEU"));
        assert!(key_changed(&paths, "SFTP.firma.de", "NEU"));
        assert!(!key_changed(&paths, "sftp.firma.de", "ALT"), "derselbe Schlüssel");
        assert!(!key_changed(&paths, "neu.firma.de", "NEU"), "unbekannter Host: erste Begegnung");
        std::fs::write(paths.file("trusted.json"), r#"{"fingerprints":["SHA256:alt"],"hosts":{"SHA256:alt":["ftp.example.com:21","SSL"]},"pairs":[["ftp.example.com:21","SHA256:alt"]]}"#).unwrap();
        assert!(key_changed(&paths, "ftp.example.com:21", "SHA256:neu"), "so von Hand geschrieben");
        let _ = std::fs::remove_dir_all(paths.data_dir.clone());
    }

    #[test]
    fn old_trusted_list_moves_to_trusted_json() {
        let paths = temp_paths("trusted");
        std::fs::write(paths.file("Trusted.dat"), "AA:BB\r\n\r\nSHA256:xyz\r\n").unwrap();
        assert_eq!(load_trusted(&paths), ["AA:BB", "SHA256:xyz"]);
        assert!(paths.file("trusted.json").exists());
        assert!(paths.file("Trusted.dat.bak").exists() && !paths.file("Trusted.dat").exists());
        save_trusted(&paths, &["CC:DD".to_string()]).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(paths.file("trusted.json")).unwrap()).unwrap();
        assert_eq!(v["fingerprints"], serde_json::json!(["CC:DD"]));
        assert_eq!(load_trusted(&paths), ["CC:DD"]);
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn ssh_entries_leave_the_old_list_one_host_at_a_time() {
        let paths = temp_paths("forget-ssh");
        let mut list: Vec<String> = ["SHA256:a", "SHA256:b", "SHA256:frei", "AA:BB"].map(String::from).to_vec();
        save_trusted(&paths, &list).unwrap();
        note_trusted_host(&paths, "SHA256:a", "Eins.lan", "SSH");
        note_trusted_host(&paths, "SHA256:a", "zwei.lan", "SSH");
        note_trusted_host(&paths, "AA:BB", "eins.lan", "SSL");
        assert!(!key_changed(&paths, "eins.lan", "SHA256:a"), "das Zertifikat ist kein anderer Hostschlüssel");
        forget_ssh(&paths, &mut list, "eins.lan", "SHA256:a");
        assert_eq!(list, ["SHA256:a", "SHA256:b", "SHA256:frei", "AA:BB"], "zwei.lan braucht ihn noch");
        assert!(trusted_for(&paths, &list, "eins.lan").iter().all(|f| f != "SHA256:a"));
        forget_ssh(&paths, &mut list, "zwei.lan", "SHA256:a");
        forget_ssh(&paths, &mut list, "drei.lan", "SHA256:frei");
        assert_eq!(load_trusted(&paths), ["SHA256:b", "AA:BB"]);
        assert_eq!(trusted_for(&paths, &list, "eins.lan"), ["SHA256:b", "AA:BB"]);
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn trusted_hosts_are_kept_with_their_fingerprint() {
        let paths = temp_paths("trusted-hosts");
        save_trusted(&paths, &["A".to_string(), "B".to_string()]).unwrap();
        note_trusted_host(&paths, "A", "sftp.example.com:22", "SSH");
        note_trusted_host(&paths, "B", "ftp.example.com:21", "SSL");
        assert_eq!(trusted_hosts(&paths).get("A").cloned(), Some(("sftp.example.com:22".to_string(), "SSH".to_string())));
        // B fällt aus der Liste: seine Angaben auch
        save_trusted(&paths, &["A".to_string()]).unwrap();
        let h = trusted_hosts(&paths);
        assert!(h.contains_key("A") && !h.contains_key("B"));
        assert_eq!(load_trusted(&paths), ["A"]);
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }
}

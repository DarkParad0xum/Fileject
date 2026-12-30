//! Englisch ist der Quelltext selbst, die anderen Sprachen kommen aus `Language/*.dlf` und wandern beim Bauen in die
//! EXE. Weitere Sprachdateien im Datenordner lassen sich dazu installieren.
//!
//! Eine .dlf ist eine INI-Datei (`[UTF8/MIXED]`, `[Options]`,
//! `[Strings]`; Schlüssel = CRC32 des englischen Texts in UTF-8, 8 Hex-Ziffern). Zeilen mit
//! `;` sind Kommentare, darin steht der englische Text.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// Die Vorlage: jeder Text steht darin, der englische als Kommentar darüber.
const BUILTIN_GERMAN: &str = include_str!("../Language/German.dlf");

/// Eine eingebaute Sprache.
pub struct Builtin {
    /// Name in den Einstellungen
    pub name: &'static str,
    /// Name in der Sprache selbst
    pub own: &'static str,
    /// Hauptsprache bei Windows, die unteren zehn Bit der LANGID
    pub windows: u16,
    /// Leer bei Englisch
    text: &'static str,
}

pub const BUILTIN: [Builtin; 7] = [
    Builtin { name: "English", own: "English", windows: 0x09, text: "" },
    Builtin { name: "German", own: "Deutsch", windows: 0x07, text: BUILTIN_GERMAN },
    Builtin { name: "Spanish", own: "Español", windows: 0x0a, text: include_str!("../Language/Spanish.dlf") },
    Builtin { name: "French", own: "Français", windows: 0x0c, text: include_str!("../Language/French.dlf") },
    Builtin { name: "Italian", own: "Italiano", windows: 0x10, text: include_str!("../Language/Italian.dlf") },
    Builtin { name: "Dutch", own: "Nederlands", windows: 0x13, text: include_str!("../Language/Dutch.dlf") },
    Builtin { name: "Portuguese", own: "Português", windows: 0x16, text: include_str!("../Language/Portuguese.dlf") },
];

fn builtin(name: &str) -> Option<&'static Builtin> {
    BUILTIN.iter().find(|b| b.name.eq_ignore_ascii_case(name))
}

/// Name der eingebauten Sprache zu einer LANGID von Windows, sonst Englisch.
pub fn for_windows(langid: u16) -> &'static str {
    BUILTIN.iter().find(|b| b.windows == langid & 0x3ff).map_or("English", |b| b.name)
}

pub struct Language {
    pub name: String,
    strings: HashMap<u32, String>,
}

static CURRENT: RwLock<Option<Language>> = RwLock::new(None);
/// Ordner für weitere Sprachdateien (Ansicht > Sprache > Sprachdatei installieren).
static DIR: RwLock<Option<PathBuf>> = RwLock::new(None);
static GERMAN: RwLock<bool> = RwLock::new(false);

pub fn key_of(english: &str) -> u32 {
    crc32fast::hash(english.as_bytes())
}

fn parse(text: &str) -> (String, HashMap<u32, String>) {
    let text = text.trim_start_matches('\u{feff}');
    let mut name = String::new();
    let mut strings = HashMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match section.as_str() {
            "options" if k.eq_ignore_ascii_case("NAME") => name = v.to_string(),
            "strings" => {
                if let Ok(key) = u32::from_str_radix(k.trim(), 16) {
                    strings.insert(key, v.replace("\\n", "\n"));
                }
            }
            _ => {}
        }
    }
    (name, strings)
}

/// Eine wählbare Sprache.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LangChoice {
    pub name: String,
    /// Sprachdatei im Datenordner; None = eingebaut.
    pub file: Option<PathBuf>,
}

pub fn set_dir(p: PathBuf) {
    *DIR.write().unwrap() = Some(p);
}

pub fn dir() -> Option<PathBuf> {
    DIR.read().unwrap().clone()
}

/// Sprachdateien (.dlf) in `dir`. Gleicher Name wie eine eingebaute Sprache: Dateiname dazu.
pub fn scan_dir(dir: &Path) -> Vec<LangChoice> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dlf"))).collect();
    files.sort();
    files
        .into_iter()
        .map(|f| {
            let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let named = std::fs::read_to_string(&f).map(|t| parse(&t).0).unwrap_or_default();
            let name = if named.is_empty() { stem.clone() } else { named };
            let name = if builtin(&name).is_some() { format!("{name} ({stem})") } else { name };
            LangChoice { name, file: Some(f) }
        })
        .collect()
}

pub fn load_file(p: &Path) -> Option<Language> {
    let (name, strings) = parse(&std::fs::read_to_string(p).ok()?);
    Some(Language { name, strings })
}

/// Anzeigename einer Sprache, jeweils in der Sprache selbst.
pub fn display_name(name: &str) -> String {
    builtin(name).map_or(name, |b| b.own).to_string()
}

/// Die eingebauten Sprachen, dazu die Sprachdateien im Datenordner.
pub fn available() -> Vec<LangChoice> {
    let mut v: Vec<LangChoice> = BUILTIN.iter().map(|b| LangChoice { name: b.name.into(), file: None }).collect();
    if let Some(d) = dir() {
        v.extend(scan_dir(&d));
    }
    v
}

pub fn load(choice: &LangChoice) {
    use frameject::i18n::{set_lang, set_translator, Lang};
    let mut lang = match &choice.file {
        Some(f) => load_file(f),
        None => builtin(&choice.name).filter(|b| !b.text.is_empty()).map(|b| Language { name: b.name.into(), strings: parse(b.text).1 }),
    };
    if let Some(l) = &mut lang {
        l.name = choice.name.clone();
    }
    let german = choice.file.is_none() && choice.name.eq_ignore_ascii_case("German");
    *GERMAN.write().unwrap() = german;
    *CURRENT.write().unwrap() = lang;
    // Das Gerüst kann selbst Deutsch und Englisch, alles andere übersetzt es über unsere Datei
    set_lang(if german { Lang::De } else { Lang::En });
    set_translator((!german).then_some(tr_static));
}

/// Beschriftung mit Doppelpunkt, auf Französisch mit festem Leerzeichen davor.
pub fn colon(english: &str) -> String {
    let t = tr(english);
    if t.is_empty() || t.ends_with(':') {
        t
    } else if current_name().eq_ignore_ascii_case("French") {
        format!("{t}\u{a0}:")
    } else {
        t + ":"
    }
}

/// [`tr`] für das Gerüst, das feste Texte erwartet. Jeder Text bleibt einmal im Speicher stehen.
fn tr_static(english: &'static str) -> &'static str {
    static KEPT: RwLock<Option<std::collections::HashSet<&'static str>>> = RwLock::new(None);
    let text = tr(english);
    if text == english {
        return english;
    }
    if let Some(t) = KEPT.read().unwrap().as_ref().and_then(|k| k.get(text.as_str()).copied()) {
        return t;
    }
    let kept: &'static str = Box::leak(text.into_boxed_str());
    KEPT.write().unwrap().get_or_insert_default().insert(kept);
    kept
}

/// Die eingebaute deutsche Datei (Vorlage für eigene Übersetzungen).
pub fn builtin_german() -> &'static str {
    BUILTIN_GERMAN
}

pub fn current_name() -> String {
    CURRENT
        .read()
        .unwrap()
        .as_ref()
        .map(|l| l.name.clone())
        .unwrap_or_else(|| "English".into())
}

/// Zahlen- und Datumsformat der Windows-Region (Systemsteuerung > Region), unabhängig von
/// der Programmsprache.
#[derive(Clone, Debug)]
pub struct Region {
    pub comma: bool,
    /// chrono-Muster für das kurze Datum, z. B. "%d.%m.%Y".
    pub date: String,
}

impl Region {
    pub fn from_parts(decimal: &str, short_date: &str) -> Region {
        Region { comma: decimal.trim() == ",", date: chrono_date(short_date) }
    }

    /// Ersatz, wenn Windows nichts liefert: nach Programmsprache.
    fn fallback() -> Region {
        if is_german() { Region::from_parts(",", "dd.MM.yyyy") } else { Region::from_parts(".", "MM/dd/yyyy") }
    }
}

/// Windows-Muster ("dd.MM.yyyy") in ein chrono-Muster ("%d.%m.%Y"). Tag und Monat immer
/// zweistellig, damit die Spalte in der Dateiliste bündig bleibt.
pub fn chrono_date(pattern: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        match c {
            'y' => out.push_str(if n >= 3 { "%Y" } else { "%y" }),
            'M' if n >= 3 => out.push_str("%b"),
            'M' => out.push_str("%m"),
            'd' if n >= 3 => out.push_str("%a"),
            'd' => out.push_str("%d"),
            '\'' => {
                // Text in Hochkommas wörtlich übernehmen.
                let end = chars[i + 1..].iter().position(|&x| x == '\'').map(|p| i + 1 + p).unwrap_or(chars.len());
                out.extend(chars[i + 1..end].iter());
                i = end + 1;
                continue;
            }
            '%' => out.push_str(&"%%".repeat(n)),
            _ => out.extend(std::iter::repeat_n(c, n)),
        }
        i += n;
    }
    out
}

#[cfg(windows)]
fn locale_info(what: u32) -> Option<String> {
    use windows_sys::Win32::Globalization::GetLocaleInfoEx;
    let mut buf = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), what, buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// Region einmal beim ersten Bedarf lesen.
pub fn region() -> Region {
    static R: std::sync::OnceLock<Option<Region>> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Globalization::{LOCALE_SDECIMAL, LOCALE_SSHORTDATE};
            if let (Some(d), Some(s)) = (locale_info(LOCALE_SDECIMAL), locale_info(LOCALE_SSHORTDATE)) {
                return Some(Region::from_parts(&d, &s));
            }
        }
        None
    });
    r.clone().unwrap_or_else(Region::fallback)
}

/// Dezimalkomma laut Windows-Region (Größen wie "4,10 MB").
pub fn decimal_comma() -> bool {
    region().comma
}

/// Ist die Programmsprache Deutsch? (für Texte, die nicht aus der Sprachdatei kommen)
pub fn is_german() -> bool {
    *GERMAN.read().unwrap()
}

/// Translation of `english`, keeping `&` accelerator marks.
pub fn tr_raw(english: &str) -> String {
    if let Some(lang) = CURRENT.read().unwrap().as_ref() {
        if let Some(t) = lang.strings.get(&key_of(english)) {
            return t.clone();
        }
        // Ältere eigene Sprachdateien haben den alten Programmnamen im Schlüssel
        for old in crate::edition::OLD_NAMES.iter().filter(|_| english.contains("Fileject")) {
            if let Some(t) = lang.strings.get(&key_of(&english.replace("Fileject", old))) {
                return t.replace(old, "Fileject");
            }
        }
    }
    english.to_string()
}

/// Translation of `english` as shown on screen: `&x` accelerators removed, `&&` kept as `&`.
pub fn tr(english: &str) -> String {
    strip_amp(&tr_raw(english))
}

/// Menu entries that open a dialog: the program appends "..." after translating.
pub fn trd(english: &str) -> String {
    format!("{}...", tr(english))
}

/// Translate a template and fill `%s` / `%d` placeholders in order.
pub fn trf(english: &str, args: &[&str]) -> String {
    fill(&tr(english), args)
}

pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = args.iter();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek() {
                Some('s') | Some('d') => {
                    chars.next();
                    out.push_str(it.next().copied().unwrap_or(""));
                    continue;
                }
                Some('%') => {
                    chars.next();
                    out.push('%');
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

pub fn strip_amp(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            }
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_files_in_the_data_folder() {
        let dir = std::env::temp_dir().join(format!("fileject-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fr = format!("[Options]\nNAME=Francais\n[Strings]\n{:08X}=Supprimer\n", key_of("Delete"));
        std::fs::write(dir.join("French.dlf"), fr).unwrap();
        std::fs::write(dir.join("Eigene.dlf"), "[Options]\nNAME=German\n[Strings]\n").unwrap();
        std::fs::write(dir.join("notiz.txt"), "x").unwrap();
        let found = scan_dir(&dir);
        let fr = found.iter().find(|c| c.name == "Francais").cloned();
        let names: Vec<String> = found.iter().map(|c| c.name.clone()).collect();
        let lang = fr.as_ref().and_then(|c| c.file.as_ref()).and_then(|f| load_file(f));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&"German (Eigene)".to_string()), "gleicher Name wie eine eingebaute: Dateiname dazu");
        assert_eq!(lang.unwrap().strings.get(&key_of("Delete")).map(String::as_str), Some("Supprimer"));
    }

    #[test]
    fn keys_are_the_checksum_of_the_english_text() {
        assert_eq!(format!("{:08X}", key_of("&Cancel")), "D179B23F");
        assert_eq!(format!("{:08X}", key_of("&Close")), "74D51E55");
        assert_eq!(format!("{:08X}", key_of("&Connect")), "7C25AB45");
    }

    /// String-Literale direkt hinter `tr(`, `trd(`, `trf(`, `tr_raw(` und `colon(`.
    fn literals_in(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        for pat in ["tr(\"", "trd(\"", "trf(\"", "tr_raw(\"", "colon(\""] {
            let mut rest = src;
            while let Some(p) = rest.find(pat) {
                let before = rest[..p].chars().last();
                rest = &rest[p + pat.len()..];
                if before.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false) {
                    continue;
                }
                let mut s = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some(o) => s.push(o),
                            None => {}
                        },
                        _ => s.push(c),
                    }
                }
                out.push(s);
            }
        }
        out
    }

    /// Alle Texte, die Fileject übersetzt anzeigen will.
    pub fn ui_texts() -> std::collections::BTreeSet<String> {
        let mut set = std::collections::BTreeSet::new();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for e in [dir.clone(), dir.join("sshkeys")].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten()) {
            if e.path().extension().map(|x| x == "rs").unwrap_or(false) {
                let src = std::fs::read_to_string(e.path()).unwrap();
                // Testcode zählt nicht (Teststrings wie "%s zu %s"); das Testmodul steht in
                // jeder Datei am Ende.
                let code = src.split("mod tests {").next().unwrap_or("");
                set.extend(literals_in(code));
            }
        }
        set.extend(crate::keys::COMMANDS.iter().map(|c| c.label.to_string()));
        let mut ws = Vec::new();
        for p in crate::prefs::pref_pages() {
            ws.push(p.title);
            crate::prefs::texts(&p.body, &mut ws);
        }
        for tab in ["options", "connection", "transfer", "ftp", "sftp", "ssl", "favorites", "stats"] {
            crate::prefs::texts(&crate::prefs::site_tab(tab), &mut ws);
        }
        set.extend(ws.into_iter().map(str::to_string));
        set.retain(|s| s.chars().any(char::is_alphabetic) && !NOT_TRANSLATED.contains(&s.as_str()));
        set
    }

    /// Bewusst englisch: Eigennamen, Protokollbefehle, Zeichensätze, Einheiten und die
    /// Verbindungstypen.
    const NOT_TRANSLATED: &[&str] = &[
        "PuTTY", "FTP", "SFTP", "FXP", "SSL", "ASCII", "OK", "URL",
        "FTP using explicit SSL", "FTP using implicit SSL", "SFTP over SSH",
        "-al", "-la", "LIST", "MLSD", "NOOP", "PWD", "REST STREAM", "STAT", "STAT -l", "SYST", "TYPE A", "TYPE I",
        "IBM850", "ISO-8859-1", "ISO-8859-15", "UTF-8", "Windows-1252",
        "A-Z", "Z-A", "Bytes", "KB", "MB", "MB/s",
        "8 KB", "16 KB", "32 KB", "64 KB", "128 KB", "256 KB", "512 KB", "768 KB", "1024 KB",
    ];

    #[test]
    fn languages_named_in_their_own_language() {
        assert_eq!(display_name("German"), "Deutsch");
        assert_eq!(display_name("English"), "English");
        assert_eq!(display_name("french"), "Français");
        assert_eq!(display_name("Eigene"), "Eigene");
    }

    #[test]
    fn windows_language_picks_the_builtin_one() {
        for (id, name) in [(0x0407, "German"), (0x0c07, "German"), (0x040c, "French"), (0x0813, "Dutch"), (0x0416, "Portuguese"), (0x0816, "Portuguese"), (0x080a, "Spanish"), (0x0410, "Italian"), (0x0809, "English"), (0x0415, "English")] {
            assert_eq!(for_windows(id), name, "{id:04x}");
        }
    }

    #[test]
    fn comment_lines_are_ignored() {
        let (_, m) = parse("[Strings]\n; Site Manager = egal\n;\n7C25AB45=&Verbinden\n");
        assert_eq!(m.len(), 1);
        assert_eq!(m.get(&0x7C25AB45).map(String::as_str), Some("&Verbinden"));
    }

    /// Nur von Hand: `cargo test dump_ui_texts -- --ignored --nocapture` gibt "SCHLÜSSEL<TAB>Text"
    /// aus, damit die Kommentare in Language/German.dlf nachgezogen werden können.
    #[test]
    #[ignore]
    fn dump_ui_texts() {
        let (_, german) = parse(BUILTIN_GERMAN);
        let mut all = ui_texts();
        // Auch Texte in Listen (["Read", "Write"]) und Rückgabewerten finden: jedes
        // String-Literal, dessen Prüfsumme ein Schlüssel der Sprachdatei ist.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for e in [dir.clone(), dir.join("sshkeys")].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten()) {
            let src = std::fs::read_to_string(e.path()).unwrap_or_default();
            for (n, part) in src.split('"').enumerate() {
                if n % 2 == 1 && german.contains_key(&key_of(part)) {
                    all.insert(part.to_string());
                }
            }
        }
        for t in all {
            println!("KEY\t{:08X}\t{}", key_of(&t), t.replace('\n', "\\n"));
        }
    }

    #[test]
    fn windows_short_date_to_chrono() {
        assert_eq!(chrono_date("dd.MM.yyyy"), "%d.%m.%Y");
        assert_eq!(chrono_date("M/d/yyyy"), "%m/%d/%Y");
        assert_eq!(chrono_date("yyyy-MM-dd"), "%Y-%m-%d");
        assert_eq!(chrono_date("dd.MM.yy"), "%d.%m.%y");
    }

    #[test]
    fn region_from_separator() {
        assert!(Region::from_parts(",", "dd.MM.yyyy").comma);
        assert!(!Region::from_parts(".", "M/d/yyyy").comma);
        assert_eq!(Region::from_parts(".", "M/d/yyyy").date, "%m/%d/%Y");
    }

    #[test]
    fn builtin_languages_carry_their_name() {
        for b in BUILTIN.iter().filter(|b| b.name != "English") {
            assert_eq!(parse(b.text).0, b.name);
        }
        let (_, german) = parse(BUILTIN_GERMAN);
        assert_eq!(german.get(&key_of("Site Manager")).map(String::as_str), Some("Seitenverwaltung"));
    }

    /// Englische Texte des Gerüsts, `t("Deutsch", "English")`. Deutsch bringt es selbst mit.
    fn frameject_texts() -> Vec<String> {
        fn files(dir: &Path, out: &mut Vec<PathBuf>) {
            for p in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
                if p.is_dir() { files(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
            }
        }
        let mut all = Vec::new();
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/frameject/src"), &mut all);
        let mut out = Vec::new();
        for f in all {
            let src = std::fs::read_to_string(f).unwrap();
            let code = src.split("#[cfg(test)]").next().unwrap();
            for (i, _) in code.match_indices("t(\"").filter(|(i, _)| *i == 0 || !code.as_bytes()[i - 1].is_ascii_alphanumeric() && code.as_bytes()[i - 1] != b'_' && code.as_bytes()[i - 1] != b'!') {
                let mut parts = code[i + 3..].splitn(4, '"');
                if let (Some(_), Some(gap), Some(en)) = (parts.next(), parts.next(), parts.next()) {
                    if gap.trim() == "," && !en.ends_with('\\') {
                        out.push(en.to_string());
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_ui_text_is_translated() {
        let texts = ui_texts();
        let frame = frameject_texts();
        assert!(frame.len() > 40, "{}", frame.len());
        let (_, german) = parse(BUILTIN_GERMAN);
        for b in BUILTIN.iter().filter(|b| b.name != "English") {
            let (_, lang) = parse(b.text);
            let mut missing: Vec<&String> = texts.iter().filter(|t| !lang.contains_key(&key_of(t))).collect();
            if b.name != "German" {
                missing.extend(frame.iter().filter(|t| !lang.contains_key(&key_of(t))));
                // Texte aus Listen findet `ui_texts` nicht alle, die deutsche Datei hat sie
                let gone = german.keys().filter(|k| !lang.contains_key(k)).count();
                assert_eq!(gone, 0, "{}: Einträge aus German.dlf fehlen", b.name);
            }
            assert!(missing.is_empty(), "{}: {} Texte ohne Übersetzung:\n{missing:#?}", b.name, missing.len());
        }
    }

    /// Fehlt ein %s oder steht es an anderer Stelle, kommt der falsche Wert in die Lücke.
    #[test]
    fn translations_keep_placeholders_and_dots() {
        let marks = |s: &str| s.match_indices('%').filter_map(|(i, _)| s[i + 1..].chars().next()).filter(|c| matches!(c, 's' | 'd')).collect::<String>();
        let mut english = HashMap::new();
        for l in BUILTIN_GERMAN.lines().filter_map(|l| l.strip_prefix("; ")) {
            english.insert(key_of(l), l);
        }
        for b in BUILTIN.iter().filter(|b| b.name != "English") {
            for (k, t) in parse(b.text).1 {
                let Some(en) = english.get(&k) else { continue };
                assert_eq!(marks(&t), marks(en), "{}: {en} = {t}", b.name);
                assert_eq!(t.ends_with("..."), en.ends_with("..."), "{}: {en} = {t}", b.name);
                assert!(!t.trim().is_empty() && !t.contains('\u{2014}'), "{}: {en}", b.name);
            }
        }
    }

    #[test]
    fn the_frame_speaks_every_language() {
        let french = parse(builtin("French").unwrap().text).1;
        assert_eq!(french.get(&key_of("Close window")).map(String::as_str), Some("Fermer la fenêtre"));
    }

    #[test]
    fn fill_placeholders() {
        assert_eq!(fill("%d Tage her", &["3"]), "3 Tage her");
        assert_eq!(fill("%s zu %s", &["a", "b"]), "a zu b");
    }

    #[test]
    fn amp() {
        assert_eq!(strip_amp("&Datei && mehr"), "Datei & mehr");
    }
}

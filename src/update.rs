//! Einstellungen > Allgemein > LiveUpdate: neue Versionen aus den Releases auf Gitea oder GitHub.
//!
//! Jedes Release trägt `update.json`: Version und SHA-256 jeder Datei, signiert mit Ed25519
//! (Schlüssel unter `keys\`, nie im Repo). Installiert wird nur, was dazu passt.
//! Portabel und Benutzer-MSI tauschen die Exe aus dem portablen Zip (die laufende weicht als
//! `.old`), eine zentral verteilte Fassung zeigt neue Versionen nur an.

pub use crate::edition::{MANAGED_MARKER, USER_MARKER};
use crate::edition::UPDATE_KEY;
use std::path::{Path, PathBuf};

/// Woher die Releases kommen: Weboberfläche und API desselben Repos.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub web: String,
    pub api: String,
}

/// Aus der Adresse, wie sie im Browser steht (`https://host/besitzer/repo/releases`, auch ohne
/// `/releases` oder mit einem Tag dahinter), die API-Adresse des Repos.
pub fn source(url: &str) -> Option<Source> {
    let url = url.trim().trim_end_matches('/');
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let scheme = &url[..url.len() - rest.len()];
    let mut parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    // ".../releases" oder ".../releases/tag/v1.2.3" abschneiden
    if let Some(i) = parts.iter().position(|p| *p == "releases") {
        parts.truncate(i);
    }
    if parts.len() < 3 {
        return None;
    }
    let (repo, owner) = (parts[parts.len() - 1], parts[parts.len() - 2]);
    let base = parts[..parts.len() - 2].join("/");
    if base.eq_ignore_ascii_case("github.com") {
        return Some(Source { web: format!("https://github.com/{owner}/{repo}/releases"), api: format!("https://api.github.com/repos/{owner}/{repo}") });
    }
    Some(Source { web: format!("{scheme}{base}/{owner}/{repo}/releases"), api: format!("{scheme}{base}/api/v1/repos/{owner}/{repo}") })
}

/// Version "v0.4.1" oder "0.4.1" als vergleichbare Zahlen.
pub fn version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    match (it.next()?, it.next()?, it.next()?, it.next()) {
        (Some(a), Some(b), Some(c), None) => Some((a, b, c)),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

fn text_or_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(<Option<String> as serde::Deserialize>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    /// Ohne Text schickt GitHub hier null
    #[serde(default, deserialize_with = "text_or_null")]
    pub body: String,
    #[serde(default, deserialize_with = "text_or_null")]
    pub published_at: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// Neuestes Release, das neuer ist als `own`; Vorabversionen nur bei `beta`.
pub fn pick<'a>(list: &'a [Release], own: &str, beta: bool) -> Option<&'a Release> {
    let own = version(own)?;
    list.iter()
        .filter(|r| !r.draft && (beta || !r.prerelease))
        .filter_map(|r| version(&r.tag_name).filter(|v| *v > own).map(|v| (v, r)))
        .max_by_key(|(v, _)| *v)
        .map(|(_, r)| r)
}

/// update.json eines Releases.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub version: String,
    /// Dateiname im Release -> SHA-256 (hex)
    pub files: std::collections::BTreeMap<String, String>,
    pub sig: String,
}

fn message(m: &Manifest) -> String {
    let mut s = format!("{}\n{}\n", crate::edition::UPDATE_SIGN_ID, m.version);
    for (name, sha) in &m.files {
        s.push_str(&format!("{name} {sha}\n"));
    }
    s
}

/// Signiert mit dem privaten Schlüssel (PKCS#8, wie ring ihn erzeugt).
pub fn sign(m: &mut Manifest, pkcs8: &[u8]) -> Result<(), String> {
    let key = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8).map_err(|e| format!("Schlüssel: {e}"))?;
    m.sig = hex::encode(key.sign(message(m).as_bytes()).as_ref());
    Ok(())
}

/// Stimmt die Signatur zum öffentlichen Schlüssel?
pub fn verify(m: &Manifest, public_hex: &str) -> Result<(), String> {
    let bad = || crate::i18n::tr("The update information is not signed by the publisher");
    let public = hex::decode(public_hex).ok().filter(|k| k.len() == 32).ok_or_else(bad)?;
    let sig = hex::decode(&m.sig).map_err(|_| bad())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public).verify(message(m).as_bytes(), &sig).map_err(|_| bad())
}

/// Passt `data` zur Prüfsumme, die das (geprüfte) Manifest für `name` nennt?
pub fn check_file(m: &Manifest, name: &str, data: &[u8]) -> Result<(), String> {
    match m.files.get(name) {
        Some(want) if want.eq_ignore_ascii_case(&sha256_hex(data)) => Ok(()),
        Some(_) => Err(format!("{} {name}", crate::i18n::colon("Checksum does not match"))),
        None => Err(format!("{} {name}", crate::i18n::colon("File is missing in the update information"))),
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, data))
}

/// Eine Datei aus einem Zip (Compress-Archive: Deflate oder gespeichert), Name mit `/`.
pub fn unzip_one(zip: &[u8], name: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let bad = || crate::i18n::tr("The downloaded file is not a valid zip archive");
    let u16_at = |o: usize| zip.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |o: usize| zip.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    // Ende-Satz von hinten suchen (dahinter höchstens ein Kommentar)
    let eocd = (0..zip.len().saturating_sub(21)).rev().take(65_557).find(|&i| u32_at(i) == Some(0x0605_4b50)).ok_or_else(bad)?;
    let (count, mut p) = (u16_at(eocd + 10).ok_or_else(bad)?, u32_at(eocd + 16).ok_or_else(bad)?);
    for _ in 0..count {
        if u32_at(p) != Some(0x0201_4b50) {
            return Err(bad());
        }
        let method = u16_at(p + 10).ok_or_else(bad)?;
        let (packed, size) = (u32_at(p + 20).ok_or_else(bad)?, u32_at(p + 24).ok_or_else(bad)?);
        let (nlen, xlen, clen) = (u16_at(p + 28).ok_or_else(bad)?, u16_at(p + 30).ok_or_else(bad)?, u16_at(p + 32).ok_or_else(bad)?);
        let local = u32_at(p + 42).ok_or_else(bad)?;
        let entry = zip.get(p + 46..p + 46 + nlen).ok_or_else(bad)?;
        p += 46 + nlen + xlen + clen;
        if entry != name.as_bytes() {
            continue;
        }
        if u32_at(local) != Some(0x0403_4b50) {
            return Err(bad());
        }
        let start = local + 30 + u16_at(local + 26).ok_or_else(bad)? + u16_at(local + 28).ok_or_else(bad)?;
        let data = zip.get(start..start + packed).ok_or_else(bad)?;
        let out = match method {
            0 => data.to_vec(),
            8 => {
                let mut v = Vec::with_capacity(size);
                flate2::read::DeflateDecoder::new(data).read_to_end(&mut v).map_err(|_| bad())?;
                v
            }
            _ => return Err(bad()),
        };
        return if out.len() == size { Ok(out) } else { Err(bad()) };
    }
    Err(format!("{} {name}", crate::i18n::colon("Not found in the archive")))
}

/// Wie diese Exe installiert ist
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Portable,
    UserMsi,
    SystemMsi,
}

pub fn kind_of(exe_dir: &Path) -> Kind {
    if exe_dir.join(MANAGED_MARKER).is_file() {
        Kind::SystemMsi
    } else if exe_dir.join(USER_MARKER).is_file() || crate::data::installed(exe_dir) {
        Kind::UserMsi
    } else {
        Kind::Portable
    }
}

/// Steht statt des Knopfs im Fenster, wenn die System-MSI eine neue Version findet
pub const MANAGED_TEXT: &str = "This installation is distributed centrally. The update comes from IT and not through LiveUpdate.";

/// Name der Datei im Release, aus der die neue exe kommt.
pub fn asset_name(version: &str) -> String {
    format!("Fileject-{}-windows-x64-portable.zip", version.trim_start_matches('v'))
}

/// Neue Exe an die Stelle der laufenden: die laufende weicht als `.old` (unter Windows lässt sich
/// eine laufende Exe umbenennen, nicht überschreiben). Scheitert das Einsetzen, kommt die alte zurück.
pub fn swap_exe(exe: &Path, new: &[u8]) -> Result<PathBuf, String> {
    let side = |suffix: &str| {
        let mut n = exe.as_os_str().to_owned();
        n.push(suffix);
        PathBuf::from(n)
    };
    let fresh = side(".new");
    std::fs::write(&fresh, new).map_err(|e| format!("{}: {e}", fresh.display()))?;
    let mut old = side(".old");
    let mut n = 1;
    while old.exists() && std::fs::remove_file(&old).is_err() {
        old = side(&format!(".old{n}"));
        n += 1;
    }
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&fresh);
        return Err(format!("{}: {e}", exe.display()));
    }
    if let Err(e) = std::fs::rename(&fresh, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("{}: {e}", exe.display()));
    }
    Ok(old)
}

/// Reste früherer Updates neben der Exe wegräumen (beim Start).
pub fn clean_old(exe: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name().map(|n| n.to_string_lossy().into_owned())) else { return };
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let f = e.file_name().to_string_lossy().into_owned();
        if f.strip_prefix(&name).is_some_and(|rest| rest == ".new" || rest.starts_with(".old")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Zugang zum Server: Benutzer und Passwort, oder nur ein Token (Benutzer leer).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Creds {
    pub user: String,
    pub pass: String,
}

impl Creds {
    fn header(&self) -> Option<String> {
        use base64_like::encode;
        match (self.user.trim(), self.pass.as_str()) {
            (_, "") => None,
            ("", token) => Some(format!("token {}", token.trim())),
            (user, pass) => Some(format!("Basic {}", encode(format!("{user}:{pass}").as_bytes()))),
        }
    }
}

/// Base64 ohne eigene Abhängigkeit (nur für den Basic-Kopf).
mod base64_like {
    pub fn encode(data: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in data.chunks(3) {
            let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
            let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
            for i in 0..4 {
                out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
            }
        }
        out
    }
}

/// Passwort oder Token für settings.json: mit DPAPI an diesen Windows-Benutzer gebunden, hex.
pub fn protect(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    dpapi(plain.as_bytes(), true).map(hex::encode).unwrap_or_default()
}

/// Gegenstück zu `protect`; Unlesbares (anderer Benutzer, anderer Rechner) wird leer.
pub fn unprotect(stored: &str) -> String {
    hex::decode(stored.trim()).ok().filter(|b| !b.is_empty()).and_then(|b| dpapi(&b, false)).and_then(|p| String::from_utf8(p).ok()).unwrap_or_default()
}

#[cfg(windows)]
fn dpapi(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as _) };
    Some(v)
}

#[cfg(not(windows))]
fn dpapi(_data: &[u8], _encrypt: bool) -> Option<Vec<u8>> {
    None
}

/// Schritte für die Anzeige im LiveUpdate-Fenster
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Connect,
    Login,
    Info,
    Download,
    Verify,
    Install,
}

/// Gefundenes Update samt geprüfter update.json
#[derive(Debug, Clone)]
pub struct Found {
    pub release: Release,
    pub manifest: Manifest,
}

fn get(url: &str, creds: &Creds, timeout: u64) -> Result<Vec<u8>, String> {
    // reqwest ist ohne eigenen rustls-Anbieter gebaut (wie bei WebDAV); ohne ihn stürzt der
    // Client-Bau ab. Ein zweiter Aufruf ist ein Fehler, den es zu überhören gilt.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout))
        // GitHub weist Anfragen ohne Programmkennung ab
        .user_agent(concat!("Fileject/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.get(url);
    if let Some(h) = creds.header() {
        req = req.header("Authorization", h);
    }
    let r = req.send().map_err(|e| format!("{} {e}", crate::i18n::colon("Server not reachable")))?;
    let status = r.status();
    let html = r.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("text/html"));
    if matches!(status.as_u16(), 403 | 429) && r.headers().get("x-ratelimit-remaining").is_some_and(|v| v.as_bytes() == b"0") {
        // GitHub erlaubt ohne Anmeldung 60 Abfragen je Stunde und Anschluss
        return Err(crate::i18n::tr("The server allows no more requests for now, please try again in an hour"));
    }
    let refused = crate::edition::UPDATE_EDITABLE && matches!(status.as_u16(), 401 | 403);
    if refused || (status.is_success() && html) {
        // Gitea mit Anmeldepflicht schickt ohne Zugang die Login-Seite, auch mit 200
        return Err(crate::i18n::tr("Login refused, please check user and password or token"));
    }
    if !status.is_success() {
        return Err(format!("{} {}: {url}", crate::i18n::tr("Server error"), status.as_u16()));
    }
    r.bytes().map(|b| b.to_vec()).map_err(|e| e.to_string())
}

/// Gibt es eine neuere Version? `step` meldet den Fortschritt.
pub fn check(url: &str, creds: &Creds, beta: bool, own: &str, step: &mut dyn FnMut(Step)) -> Result<Option<Found>, String> {
    check_with(url, creds, beta, own, UPDATE_KEY, step)
}

pub fn check_with(url: &str, creds: &Creds, beta: bool, own: &str, public_hex: &str, step: &mut dyn FnMut(Step)) -> Result<Option<Found>, String> {
    use crate::i18n::{colon, tr};
    let src = source(url).ok_or_else(|| format!("{} {url}", colon("Invalid release address")))?;
    step(Step::Connect);
    let raw = get(&format!("{}/releases?limit=20&per_page=20", src.api), creds, 30)?;
    step(Step::Login);
    let list: Vec<Release> = serde_json::from_slice(&raw).map_err(|e| format!("{} {e}", colon("Unexpected answer from the server")))?;
    let Some(rel) = pick(&list, own, beta) else { return Ok(None) };
    step(Step::Info);
    let asset = rel.assets.iter().find(|a| a.name == "update.json").ok_or_else(|| format!("{} {}", tr("The release has no update information:"), rel.tag_name))?;
    let manifest: Manifest = serde_json::from_slice(&get(&asset.browser_download_url, creds, 30)?).map_err(|e| format!("update.json: {e}"))?;
    verify(&manifest, public_hex)?;
    if version(&manifest.version) != version(&rel.tag_name) {
        return Err(tr("The update information is not signed by the publisher"));
    }
    Ok(Some(Found { release: rel.clone(), manifest }))
}

/// Lädt die neue Fassung, prüft sie und tauscht die exe, danach muss Fileject neu starten. Bei der System-MSI nie,
/// dort kommen Updates über die Softwareverteilung.
pub fn install(found: &Found, creds: &Creds, kind: Kind, exe: &Path, step: &mut dyn FnMut(Step)) -> Result<(), String> {
    use crate::i18n::{colon, tr};
    if kind == Kind::SystemMsi {
        return Err(tr(MANAGED_TEXT));
    }
    let name = asset_name(&found.manifest.version);
    let asset = found.release.assets.iter().find(|a| a.name == name).ok_or_else(|| format!("{} {name}", colon("Not found in the release")))?;
    step(Step::Download);
    let data = get(&asset.browser_download_url, creds, 600)?;
    step(Step::Verify);
    check_file(&found.manifest, &name, &data)?;
    step(Step::Install);
    let new = unzip_one(&data, "Fileject/Fileject.exe")?;
    swap_exe(exe, &new)?;
    Ok(())
}

/// `--update-keygen <datei>`: Schlüssel einmalig erzeugen, gibt den öffentlichen Teil aus.
/// `--update-sign <ordner> <schlüssel> <version>`: update.json über alle Dateien des Ordners.
/// None: kein Werkzeug-Aufruf, Fileject startet normal.
pub fn release_tool(args: &[String]) -> Option<i32> {
    use ring::signature::KeyPair;
    let r: Result<String, String> = match args {
        [a, file] if a == "--update-keygen" => {
            let path = Path::new(file);
            if path.exists() {
                Err(format!("{file} gibt es schon, nicht überschrieben"))
            } else {
                ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                    .map_err(|e| e.to_string())
                    .and_then(|k| {
                        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(k.as_ref()).map_err(|e| e.to_string())?;
                        if let Some(d) = path.parent() {
                            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                        }
                        std::fs::write(path, k.as_ref()).map_err(|e| e.to_string())?;
                        Ok(hex::encode(pair.public_key().as_ref()))
                    })
            }
        }
        [a, dir, key, version] if a == "--update-sign" => (|| {
            let pkcs8 = std::fs::read(key).map_err(|e| format!("{key}: {e}"))?;
            let mut files = std::collections::BTreeMap::new();
            for e in std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.path().is_file() && (name.ends_with(".zip") || name.ends_with(".msi")) {
                    files.insert(name, sha256_hex(&std::fs::read(e.path()).map_err(|x| x.to_string())?));
                }
            }
            let mut m = Manifest { version: version.trim_start_matches('v').to_string(), files, sig: String::new() };
            sign(&mut m, &pkcs8)?;
            let out = Path::new(dir).join("update.json");
            std::fs::write(&out, serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            Ok(format!("{} ({} Dateien)", out.display(), m.files.len()))
        })(),
        _ => return None,
    };
    Some(match r {
        Ok(s) => {
            println!("{s}");
            0
        }
        Err(e) => {
            eprintln!("Error: {e}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_page_gives_the_api() {
        let want = Some(Source { web: "https://git.example.com/team/Fileject/releases".into(), api: "https://git.example.com/api/v1/repos/team/Fileject".into() });
        assert_eq!(source("https://git.example.com/team/Fileject/releases"), want);
        assert_eq!(source(" https://git.example.com/team/Fileject/releases/ "), want);
        assert_eq!(source("https://git.example.com/team/Fileject"), want);
        assert_eq!(source("https://git.example.com/team/Fileject/releases/tag/v0.4.1"), want);
        assert_eq!(source("https://neu.example.com:3000/git/anna/Fileject/releases").unwrap().api, "https://neu.example.com:3000/git/api/v1/repos/anna/Fileject", "Gitea unter einem Unterpfad");
        assert_eq!(source("git.example.com/team/Fileject"), None, "ohne https:// nicht raten");
        assert_eq!(source("https://git.example.com/"), None);
        let hub = Some(Source { web: "https://github.com/anna/Fileject/releases".into(), api: "https://api.github.com/repos/anna/Fileject".into() });
        assert_eq!(source("https://github.com/anna/Fileject/releases/tag/v1.0.1"), hub);
        assert_eq!(source("https://GitHub.com/anna/Fileject"), hub);
        assert_eq!(source("https://github.com.example.org/anna/Fileject").unwrap().api, "https://github.com.example.org/api/v1/repos/anna/Fileject", "fremder Host mit ähnlichem Namen");
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(version("v0.4.1"), Some((0, 4, 1)));
        assert_eq!(version("0.10.2"), Some((0, 10, 2)));
        assert!(version("0.10.2") > version("0.9.9"));
        assert_eq!(version("v1.2"), None);
        assert_eq!(version("neu"), None);
    }

    fn rel(tag: &str, pre: bool) -> Release {
        Release { tag_name: tag.into(), prerelease: pre, draft: false, body: String::new(), published_at: String::new(), assets: vec![] }
    }

    #[test]
    fn the_newest_fitting_release_wins() {
        let list = [rel("v0.4.1", false), rel("v0.5.1", true), rel("v0.3.8", false), Release { draft: true, ..rel("v0.9.1", false) }, rel("murks", false)];
        assert_eq!(pick(&list, "0.3.8", false).map(|r| r.tag_name.as_str()), Some("v0.4.1"));
        assert_eq!(pick(&list, "0.3.8", true).map(|r| r.tag_name.as_str()), Some("v0.5.1"), "Beta nimmt Vorabversionen");
        assert_eq!(pick(&list, "0.4.1", false), None, "gleiche Version ist nicht neuer");
        assert_eq!(pick(&list, "0.6.1", true), None, "Entwürfe nie");
    }

    fn test_key() -> Vec<u8> {
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap().as_ref().to_vec()
    }

    fn public_of(pkcs8: &[u8]) -> String {
        use ring::signature::KeyPair;
        hex::encode(ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8).unwrap().public_key().as_ref())
    }

    #[test]
    fn only_a_signed_manifest_counts() {
        let key = test_key();
        let mut m = Manifest { version: "0.4.2".into(), files: [("Fileject-0.4.2-windows-x64-portable.zip".to_string(), sha256_hex(b"zip"))].into(), sig: String::new() };
        sign(&mut m, &key).unwrap();
        assert!(verify(&m, &public_of(&key)).is_ok());
        assert!(verify(&m, &public_of(&test_key())).is_err(), "fremder Schlüssel");
        let mut forged = m.clone();
        forged.version = "9.9.9".into();
        assert!(verify(&forged, &public_of(&key)).is_err(), "Version verändert");
        let mut swapped = m.clone();
        swapped.files.insert("Fileject-0.4.2-windows-x64-portable.zip".into(), sha256_hex(b"anders"));
        assert!(verify(&swapped, &public_of(&key)).is_err(), "Prüfsumme verändert");
        assert!(check_file(&m, "Fileject-0.4.2-windows-x64-portable.zip", b"zip").is_ok());
        assert!(check_file(&m, "Fileject-0.4.2-windows-x64-portable.zip", b"<html>Anmelden</html>").is_err(), "Login-Seite statt Datei");
        assert!(check_file(&m, "nicht-im-manifest.msi", b"zip").is_err());
        assert!(verify(&m, "").is_err(), "ohne eingebauten Schlüssel nie");
    }

    /// Zip wie Compress-Archive: lokale Köpfe, Inhaltsverzeichnis, Ende-Satz.
    fn make_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        use std::io::Write;
        let (mut out, mut cd) = (Vec::new(), Vec::new());
        for (name, data, deflate) in files {
            let body = if *deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let crc = crc32fast::hash(data);
            let method: u16 = if *deflate { 8 } else { 0 };
            let off = out.len() as u32;
            let mut h = vec![];
            h.extend(0x04034b50u32.to_le_bytes());
            h.extend([20, 0, 0, 0]);
            h.extend(method.to_le_bytes());
            h.extend([0, 0, 0, 0]);
            h.extend(crc.to_le_bytes());
            h.extend((body.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(name.as_bytes());
            out.extend(&h);
            out.extend(&body);
            let mut c = vec![];
            c.extend(0x02014b50u32.to_le_bytes());
            c.extend([20, 0, 20, 0, 0, 0]);
            c.extend(method.to_le_bytes());
            c.extend([0, 0, 0, 0]);
            c.extend(crc.to_le_bytes());
            c.extend((body.len() as u32).to_le_bytes());
            c.extend((data.len() as u32).to_le_bytes());
            c.extend((name.len() as u16).to_le_bytes());
            c.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            c.extend(off.to_le_bytes());
            c.extend(name.as_bytes());
            cd.extend(c);
        }
        let cd_off = out.len() as u32;
        out.extend(&cd);
        out.extend(0x06054b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((cd.len() as u32).to_le_bytes());
        out.extend(cd_off.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    #[test]
    fn the_exe_comes_out_of_the_zip() {
        let exe: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
        let zip = make_zip(&[("Fileject/CHANGELOG.md", b"# Changelog", false), ("Fileject/Fileject.exe", &exe, true)]);
        assert_eq!(unzip_one(&zip, "Fileject/Fileject.exe").unwrap(), exe);
        assert_eq!(unzip_one(&zip, "Fileject/CHANGELOG.md").unwrap(), b"# Changelog");
        assert!(unzip_one(&zip, "Fileject/fehlt.exe").is_err());
        assert!(unzip_one(b"<html>Anmelden</html>", "Fileject/Fileject.exe").is_err(), "kein Zip");
    }

    #[test]
    fn the_running_exe_steps_aside() {
        let dir = std::env::temp_dir().join(format!("fileject-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Fileject.exe");
        std::fs::write(&exe, b"alt").unwrap();
        let old = swap_exe(&exe, b"neu").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"neu");
        assert_eq!(std::fs::read(&old).unwrap(), b"alt");
        std::fs::write(&exe, b"neu2").unwrap();
        let old2 = swap_exe(&exe, b"neuer").unwrap();
        assert_eq!(std::fs::read(&old2).unwrap(), b"neu2", "eine freie alte .old wird ersetzt");
        assert_eq!(std::fs::read(&exe).unwrap(), b"neuer");
        std::fs::write(dir.join("Andere.exe.old"), b"x").unwrap();
        clean_old(&exe);
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        assert_eq!(left, ["Andere.exe.old", "Fileject.exe"], "nur die eigenen Reste weg");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Release 0.9.1 mit Zip, System-MSI und signierter update.json
    fn published(key: &[u8], exe: &[u8]) -> (Vec<(String, Vec<u8>)>, Vec<u8>) {
        let zip = make_zip(&[("Fileject/Fileject.exe", exe, true)]);
        let msi = b"MSI-Inhalt".to_vec();
        let zname = "Fileject-0.9.1-windows-x64-portable.zip".to_string();
        let mname = "Fileject-0.9.1-windows-x64-system.msi".to_string();
        let mut m = Manifest { version: "0.9.1".into(), files: [(zname.clone(), sha256_hex(&zip)), (mname.clone(), sha256_hex(&msi))].into(), sig: String::new() };
        sign(&mut m, key).unwrap();
        let base = "/dl/v0.9.1/";
        let asset = |n: &str| format!(r#"{{"name":"{n}","browser_download_url":"BASE{base}{n}"}}"#);
        let list = format!(r#"[{{"tag_name":"v0.9.1","prerelease":false,"draft":false,"body":"Neu","published_at":"2026-11-19T10:00:00Z","assets":[{},{},{}]}}]"#, asset(&zname), asset(&mname), asset("update.json"));
        let files = vec![
            ("/api/v1/repos/anna/Fileject/releases?limit=20&per_page=20".to_string(), list.into_bytes()),
            (format!("{base}update.json"), serde_json::to_vec(&m).unwrap()),
            (format!("{base}{zname}"), zip.clone()),
            (format!("{base}{mname}"), msi),
        ];
        (files, zip)
    }

    /// Gitea im Kleinen auf einem freien Port; "BASE" in den Antworten wird zur eigenen Adresse,
    /// weil Gitea in den Download-Adressen sich selbst nennt.
    fn with_base(files: Vec<(String, Vec<u8>)>, auth: &'static str) -> String {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let files = files.into_iter().map(|(p, b)| (p, String::from_utf8(b.clone()).map(|t| t.replace("BASE", &base).into_bytes()).unwrap_or(b))).collect();
        gitea_on(port, files, auth)
    }

    /// Antwortet nur mit Anmeldung, sonst wie Gitea mit der Login-Seite und 200.
    fn gitea_on(port: u16, files: Vec<(String, Vec<u8>)>, auth: &'static str) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut buf = vec![0u8; 8192];
                let n = c.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                let ok = req.lines().any(|l| l.eq_ignore_ascii_case(&format!("authorization: {auth}")));
                let hit = files.iter().find(|(p, _)| path == *p);
                let (status, ctype, body) = match hit {
                    _ if !ok => ("200 OK", "text/html; charset=utf-8", b"<html>Anmelden</html>".to_vec()),
                    Some((_, b)) => ("200 OK", "application/octet-stream", b.clone()),
                    None => ("404 Not Found", "text/plain", b"404".to_vec()),
                };
                let _ = c.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = c.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn credentials_become_the_right_header() {
        assert_eq!(Creds { user: "".into(), pass: "abc".into() }.header().as_deref(), Some("token abc"));
        assert_eq!(Creds { user: "anna".into(), pass: "pw".into() }.header().as_deref(), Some("Basic YW5uYTpwdw=="));
        assert_eq!(Creds::default().header(), None);
    }

    #[test]
    fn an_update_is_found_only_with_login_and_signature() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let key = test_key();
        let (files, _) = published(&key, b"neue exe");
        let base = with_base(files, "token geheim");
        let url = format!("{base}/anna/Fileject/releases");
        let token = Creds { user: String::new(), pass: "geheim".into() };
        let mut steps = Vec::new();
        let found = check_with(&url, &token, false, "0.4.1", &public_of(&key), &mut |s| steps.push(s)).unwrap().unwrap();
        assert_eq!(found.release.tag_name, "v0.9.1");
        assert_eq!(steps, [Step::Connect, Step::Login, Step::Info]);
        assert!(check_with(&url, &token, false, "0.9.1", &public_of(&key), &mut |_| {}).unwrap().is_none(), "aktuell");
        let e = check_with(&url, &Creds::default(), false, "0.4.1", &public_of(&key), &mut |_| {}).unwrap_err();
        assert!(e.contains("Login") || e.contains("Anmeldung"), "Login-Seite erkannt: {e}");
        let e = check_with(&url, &token, false, "0.4.1", &public_of(&test_key()), &mut |_| {}).unwrap_err();
        assert!(!e.is_empty(), "fremde Signatur: {e}");
    }

    #[test]
    fn installing_swaps_the_exe_or_starts_nothing_on_a_bad_file() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let key = test_key();
        let (files, _) = published(&key, b"neue exe 0.9.1");
        let base = with_base(files, "token geheim");
        let token = Creds { user: String::new(), pass: "geheim".into() };
        let found = check_with(&format!("{base}/anna/Fileject/releases"), &token, false, "0.4.1", &public_of(&key), &mut |_| {}).unwrap().unwrap();
        let dir = std::env::temp_dir().join(format!("fileject-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Fileject.exe");
        std::fs::write(&exe, b"alte exe").unwrap();
        let mut steps = Vec::new();
        assert_eq!(install(&found, &token, Kind::Portable, &exe, &mut |s| steps.push(s)), Ok(()));
        assert_eq!(std::fs::read(&exe).unwrap(), b"neue exe 0.9.1");
        assert_eq!(steps, [Step::Download, Step::Verify, Step::Install]);
        // System-MSI: nichts wird geladen oder ersetzt
        std::fs::write(&exe, b"alte exe").unwrap();
        let mut none = Vec::new();
        assert_eq!(install(&found, &token, Kind::SystemMsi, &exe, &mut |s| none.push(s)), Err(crate::i18n::tr(MANAGED_TEXT)));
        assert!(none.is_empty() && std::fs::read(&exe).unwrap() == b"alte exe");
        // Manipulierte Prüfsumme: nichts wird ersetzt
        let mut bad = found.clone();
        bad.manifest.files.insert("Fileject-0.9.1-windows-x64-portable.zip".into(), sha256_hex(b"anders"));
        std::fs::write(&exe, b"alte exe").unwrap();
        assert!(install(&bad, &token, Kind::Portable, &exe, &mut |_| {}).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"alte exe");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_password_is_stored_for_this_windows_user_only() {
        let stored = protect("geheim-Tökén");
        assert!(!stored.contains("geheim"), "nicht im Klartext");
        assert_eq!(unprotect(&stored), "geheim-Tökén");
        assert_eq!(protect(""), "", "leer bleibt leer");
        assert_eq!(unprotect(""), "");
        assert_eq!(unprotect("kaputt"), "", "Unlesbares wird leer statt Absturz");
    }

    /// Zugang für die Live-Tests; None, wenn diese Fassung einen Token braucht und keiner gesetzt ist.
    fn live() -> Option<Creds> {
        let token = std::env::var("FILEJECT_UPDATE_TOKEN").ok();
        (token.is_some() || !crate::edition::UPDATE_EDITABLE).then(|| Creds { user: String::new(), pass: token.unwrap_or_default() })
    }

    /// Ende zu Ende gegen das echte Release: finden, laden, prüfen, Exe in einer Kopie tauschen.
    #[test]
    #[ignore]
    fn live_release_installs_into_a_copy() {
        let Some(creds) = live() else { return };
        let _ = rustls::crypto::ring::default_provider().install_default();
        let found = check(crate::edition::UPDATE_URL, &creds, false, "0.4.1", &mut |_| {}).expect("Prüfung").expect("neue Version");
        println!("gefunden: {} mit {} Dateien", found.manifest.version, found.manifest.files.len());
        let dir = std::env::temp_dir().join(format!("fileject-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Fileject.exe");
        std::fs::write(&exe, b"alte Version").unwrap();
        let mut steps = Vec::new();
        assert_eq!(install(&found, &creds, Kind::Portable, &exe, &mut |s| steps.push(s)), Ok(()));
        let len = std::fs::metadata(&exe).unwrap().len();
        println!("Schritte {steps:?}, neue Exe {len} Byte");
        assert!(len > 10_000_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_release_without_text_does_not_break_the_list() {
        let list: Vec<Release> = serde_json::from_str(r#"[{"tag_name":"v1.2.1","body":null,"published_at":null,"assets":[]}]"#).unwrap();
        assert_eq!((list[0].tag_name.as_str(), list[0].body.as_str()), ("v1.2.1", ""));
    }

    /// GitHub beantwortet die Abfrage ohne Anmeldung. Das Repo dort muss nur öffentlich sein und Releases haben.
    #[test]
    #[ignore]
    fn live_github_lists_releases() {
        let src = source("https://github.com/DarkParad0xum/Fileject/releases").unwrap();
        let raw = get(&format!("{}/releases?limit=20&per_page=20", src.api), &Creds::default(), 30).unwrap();
        let list: Vec<Release> = serde_json::from_slice(&raw).unwrap();
        let newest = pick(&list, "0.0.1", false).expect("ein Release");
        let sums = newest.assets.iter().find(|a| a.name == "SHA256SUMS.txt").expect("Prüfsummen");
        assert!(!get(&sums.browser_download_url, &Creds::default(), 30).unwrap().is_empty(), "Download über die Weiterleitung");
    }

    /// Allein laufen lassen (eigener Prozess, niemand hat vorher den rustls-Anbieter gesetzt):
    /// Fileject baut reqwest ohne Anbieter, der Abruf muss ihn selbst einrichten.
    #[test]
    fn fetching_works_without_a_crypto_provider_set_up_before() {
        // http genügt nicht: der Client wird erst mit Anbieter gebaut, auch ohne TLS-Verbindung
        let e = get("https://127.0.0.1:1/", &Creds::default(), 2).unwrap_err();
        assert!(!e.is_empty());
    }

    #[test]
    fn the_kind_of_installation_comes_from_its_marker() {
        let dir = std::env::temp_dir().join(format!("fileject-kind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(kind_of(&dir), Kind::Portable);
        std::fs::write(dir.join(USER_MARKER), "").unwrap();
        assert_eq!(kind_of(&dir), Kind::UserMsi);
        std::fs::write(dir.join(crate::data::INSTALLED_MARKER), "").unwrap();
        std::fs::write(dir.join(MANAGED_MARKER), "").unwrap();
        assert_eq!(kind_of(&dir), Kind::SystemMsi);
        std::fs::remove_file(dir.join(MANAGED_MARKER)).unwrap();
        std::fs::remove_file(dir.join(USER_MARKER)).unwrap();
        assert_eq!(kind_of(&dir), Kind::UserMsi, "Benutzer-MSI aus 0.5.1/0.5.2: nur Fileject.installed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_exe_comes_from_the_portable_zip() {
        assert_eq!(asset_name("v0.4.2"), "Fileject-0.4.2-windows-x64-portable.zip");
        assert_eq!(asset_name("0.4.2"), "Fileject-0.4.2-windows-x64-portable.zip");
    }
}

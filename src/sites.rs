//! Seiten: Zugangsdaten und Einstellungen je Server, gespeichert in sites.json.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnType {
    Ftp,
    FtpImplicit,
    FtpAuthSsl,
    FtpAuthTls,
    Sftp,
    /// WebDAV über HTTP bzw. HTTPS (src/dav.rs).
    WebDav,
    WebDavs,
}

impl ConnType {
    pub const ALL: [ConnType; 7] = [
        ConnType::Ftp,
        ConnType::FtpImplicit,
        ConnType::FtpAuthSsl,
        ConnType::FtpAuthTls,
        ConnType::Sftp,
        ConnType::WebDav,
        ConnType::WebDavs,
    ];

    pub fn is_dav(self) -> bool {
        matches!(self, ConnType::WebDav | ConnType::WebDavs)
    }

    /// Eine der FTP-Arten: nur dort gibt es FXP, SITE- und Raw-Befehle und Telnet.
    pub fn is_ftp(self) -> bool {
        matches!(self, ConnType::Ftp | ConnType::FtpImplicit | ConnType::FtpAuthSsl | ConnType::FtpAuthTls)
    }

    pub fn label(self) -> String {
        match self {
            ConnType::Ftp => "FTP".into(),
            ConnType::FtpImplicit => crate::i18n::tr("FTP using implicit SSL"),
            ConnType::FtpAuthSsl => format!("{} (Auth SSL)", crate::i18n::tr("FTP using explicit SSL")),
            ConnType::FtpAuthTls => format!("{} (Auth TLS)", crate::i18n::tr("FTP using explicit SSL")),
            ConnType::Sftp => crate::i18n::tr("SFTP over SSH"),
            ConnType::WebDav => "WebDAV (HTTP)".into(),
            ConnType::WebDavs => crate::i18n::tr("WebDAV over HTTPS"),
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            ConnType::FtpImplicit => 990,
            ConnType::Sftp => 22,
            ConnType::WebDav => 80,
            ConnType::WebDavs => 443,
            _ => 21,
        }
    }

    pub fn scheme(self) -> &'static str {
        match self {
            ConnType::Sftp => "sftp",
            ConnType::FtpImplicit => "ftps",
            ConnType::WebDav => "http",
            ConnType::WebDavs => "https",
            _ => "ftp",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub groups: Vec<String>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
    pub anonymous: bool,
    pub remote_path: String,
    pub local_path: String,
    pub notes: String,
    /// Art der Verbindung, siehe [`Site::conn_type`]
    pub conn: ConnType,
    /// Some(true) passiv, Some(false) aktiv, None wie in den Einstellungen
    pub pasv: Option<bool>,
    /// 1 mit Benutzer, 0 anonym
    pub login_type: u8,
    pub key_file: String,
    /// Passphrase der Schlüsseldatei, getrennt vom Passwort (leer: Passwort wird versucht).
    pub key_pass: String,
    /// Keys we don't edit, kept as they were.
    pub other: Vec<(String, String)>,
    /// WebDAV: Pfad der Wurzel auf dem Server (endet mit `/`), etwa /remote.php/dav/files/anna/.
    pub dav_root: String,
    /// WebDAV-Schalter: Translate: f senden, volle URI in Destination, MKCOL ohne
    /// Schrägstrich am Ende, keine Eigenschaften (Zeitstempel) setzen.
    pub dav_translate_f: bool,
    pub dav_full_destination: bool,
    pub dav_mkcol_no_slash: bool,
    pub dav_no_props: bool,
}

impl Default for Site {
    fn default() -> Self {
        Site {
            groups: Vec::new(),
            name: String::new(),
            host: String::new(),
            port: 21,
            user: String::new(),
            pass: String::new(),
            anonymous: false,
            remote_path: String::new(),
            local_path: String::new(),
            notes: String::new(),
            conn: ConnType::Ftp,
            pasv: None,
            login_type: 1,
            key_file: String::new(),
            key_pass: String::new(),
            other: Vec::new(),
            dav_root: "/".into(),
            dav_translate_f: true,
            dav_full_destination: true,
            dav_mkcol_no_slash: true,
            dav_no_props: false,
        }
    }
}

impl Site {
    pub fn conn_type(&self) -> ConnType {
        self.conn
    }

    pub fn set_conn_type(&mut self, t: ConnType) {
        self.conn = t;
    }

    /// Some(true) passive, Some(false) active, None = global default (passive).
    pub fn passive(&self) -> Option<bool> {
        self.pasv
    }

    pub fn set_passive(&mut self, p: Option<bool>) {
        self.pasv = p;
    }

    /// Pfad für die URL der Seite: bei WebDAV Wurzel und Startordner zusammen, sonst der
    /// Startordner.
    pub fn url_path(&self) -> String {
        if !self.conn_type().is_dav() {
            return self.remote_path.clone();
        }
        let root = if self.dav_root.ends_with('/') { self.dav_root.clone() } else { format!("{}/", self.dav_root) };
        format!("{root}{}", self.remote_path.trim_start_matches('/'))
    }

    /// URL der Seite für "URL kopieren": ftp://, ftps:// (implizit), ftpes:// (explizit),
    /// sftp://. Benutzer und Passwort werden prozent-kodiert.
    pub fn url(&self, with_pass: bool) -> String {
        fn enc(s: &str) -> String {
            s.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect()
        }
        let t = self.conn_type();
        let scheme = match t {
            ConnType::FtpAuthSsl | ConnType::FtpAuthTls => "ftpes",
            _ => t.scheme(),
        };
        let mut s = format!("{scheme}://");
        if !self.anonymous && self.login_type != 0 && !self.user.is_empty() {
            s.push_str(&enc(&self.user));
            if with_pass && !self.pass.is_empty() {
                s.push(':');
                s.push_str(&enc(&self.pass));
            }
            s.push('@');
        }
        s.push_str(&self.host);
        if self.port != t.default_port() {
            s.push_str(&format!(":{}", self.port));
        }
        let path = self.url_path();
        if !path.is_empty() {
            if !path.starts_with('/') {
                s.push('/');
            }
            s.push_str(&path);
        }
        s
    }

    /// Pfad für Desktopverknüpfungen und `-site=`: Gruppen und Name mit `\` verbunden.
    pub fn link_path(&self) -> String {
        let mut parts = self.groups.clone();
        parts.push(self.name.clone());
        parts.join("\\")
    }

    pub fn display_path(&self) -> String {
        let mut parts = self.groups.clone();
        parts.push(self.name.clone());
        parts.join(" - ")
    }
}

/// Kennung vor einem gespeicherten Passwort
const PASS_ID: &str = "fj1:";

/// Fester Schlüssel für [`encode_pass`].
fn pass_key() -> ring::aead::LessSafeKey {
    let k = ring::digest::digest(&ring::digest::SHA256, b"Fileject sites.json 1");
    ring::aead::LessSafeKey::new(ring::aead::UnboundKey::new(&ring::aead::AES_256_GCM, k.as_ref()).expect("32 Byte Schlüssel"))
}

/// Passwort für sites.json und settings.json: nicht im Klartext lesbar, aber auf jedem Rechner zu öffnen, damit die
/// Dateien mit umziehen können. Das ist kein Schutz, den gibt es erst mit einem Kennwort (Menü Sicherheit, vault.rs).
pub fn encode_pass(plain: &str) -> String {
    use ring::rand::SecureRandom;
    if plain.is_empty() {
        return String::new();
    }
    let mut nonce = [0u8; 12];
    let _ = ring::rand::SystemRandom::new().fill(&mut nonce);
    let mut buf = plain.as_bytes().to_vec();
    let _ = pass_key().seal_in_place_append_tag(ring::aead::Nonce::assume_unique_for_key(nonce), ring::aead::Aad::empty(), &mut buf);
    format!("{PASS_ID}{}{}", hex::encode(nonce), hex::encode(buf))
}

/// Gegenstück zu [`encode_pass`], leer bei Unlesbarem.
pub fn decode_pass(stored: &str) -> String {
    let Some(text) = stored.trim().strip_prefix(PASS_ID) else { return crate::edition::old_password(stored).unwrap_or_default() };
    let Some(data) = hex::decode(text).ok().filter(|d| d.len() > 12) else { return String::new() };
    let (nonce, rest) = data.split_at(12);
    let Ok(nonce) = ring::aead::Nonce::try_assume_unique_for_key(nonce) else { return String::new() };
    let mut buf = rest.to_vec();
    pass_key().open_in_place(nonce, ring::aead::Aad::empty(), &mut buf).ok().and_then(|p| String::from_utf8(p.to_vec()).ok()).unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct SiteStore {
    pub sites: Vec<Site>,
    /// Groups, including empty ones.
    pub groups: Vec<Vec<String>>,
}

impl SiteStore {
    /// Seite zu einem [`Site::link_path`], Groß und klein egal, `/` wie `\`.
    pub fn find_link(&self, path: &str) -> Option<usize> {
        let want = path.replace('/', "\\").to_lowercase();
        self.sites.iter().position(|s| s.link_path().to_lowercase() == want)
    }

}

// ---------------------------------------------------------------------------------------
// sites.json
// ---------------------------------------------------------------------------------------

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct JsonStore {
    version: u32,
    #[serde(default)]
    groups: Vec<Vec<String>>,
    #[serde(default)]
    sites: Vec<JsonSite>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct JsonSite {
    groups: Vec<String>,
    name: String,
    /// ftp, ftps-implicit, ftps-auth-ssl, ftps-auth-tls, sftp
    protocol: String,
    host: String,
    port: u16,
    anonymous: bool,
    user: String,
    /// Verschleiert mit [`encode_pass`].
    password: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    key_file: String,
    /// Passphrase der Schlüsseldatei, verschleiert wie das Passwort.
    #[serde(skip_serializing_if = "String::is_empty")]
    passphrase: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    remote_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    local_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    /// true passive, false active, missing = global setting
    #[serde(skip_serializing_if = "Option::is_none")]
    passive: Option<bool>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    extra: std::collections::BTreeMap<String, String>,
    /// Nur bei WebDAV-Seiten.
    #[serde(skip_serializing_if = "Option::is_none")]
    webdav: Option<JsonDav>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct JsonDav {
    root: String,
    translate_f: bool,
    full_destination: bool,
    mkcol_no_slash: bool,
    no_props: bool,
}

impl Default for JsonDav {
    fn default() -> Self {
        JsonDav { root: "/".into(), translate_f: true, full_destination: true, mkcol_no_slash: true, no_props: false }
    }
}

fn protocol_name(t: ConnType) -> &'static str {
    match t {
        ConnType::Ftp => "ftp",
        ConnType::FtpImplicit => "ftps-implicit",
        ConnType::FtpAuthSsl => "ftps-auth-ssl",
        ConnType::FtpAuthTls => "ftps-auth-tls",
        ConnType::Sftp => "sftp",
        ConnType::WebDav => "webdav",
        ConnType::WebDavs => "webdavs",
    }
}

fn protocol_of(s: &str) -> ConnType {
    match s {
        "ftps-implicit" => ConnType::FtpImplicit,
        "ftps-auth-ssl" => ConnType::FtpAuthSsl,
        "ftps-auth-tls" | "ftpes" => ConnType::FtpAuthTls,
        "sftp" => ConnType::Sftp,
        "webdav" => ConnType::WebDav,
        "webdavs" => ConnType::WebDavs,
        _ => ConnType::Ftp,
    }
}

impl SiteStore {
    pub fn load_json(path: &Path) -> Option<SiteStore> {
        Self::from_json(&std::fs::read_to_string(path).ok()?)
    }

    pub fn from_json(text: &str) -> Option<SiteStore> {
        let j: JsonStore = serde_json::from_str(text).ok()?;
        let mut store = SiteStore { groups: j.groups, sites: Vec::new() };
        for js in j.sites {
            let mut s = Site {
                groups: js.groups,
                name: js.name,
                host: js.host,
                port: js.port,
                user: js.user,
                pass: decode_pass(&js.password),
                anonymous: js.anonymous,
                login_type: if js.anonymous { 0 } else { 1 },
                remote_path: js.remote_path,
                local_path: js.local_path,
                notes: js.notes,
                key_file: js.key_file,
                key_pass: decode_pass(&js.passphrase),
                other: js.extra.into_iter().collect(),
                ..Site::default()
            };
            let t = protocol_of(&js.protocol);
            if s.port == 0 {
                s.port = t.default_port();
            }
            // Eine frühere Schalterreihe, Art und Passiv stehen eigens in der Datei
            s.other.retain(|(k, _)| k != "options");
            s.set_conn_type(t);
            s.set_passive(js.passive);
            if let Some(d) = js.webdav {
                s.dav_root = d.root;
                s.dav_translate_f = d.translate_f;
                s.dav_full_destination = d.full_destination;
                s.dav_mkcol_no_slash = d.mkcol_no_slash;
                s.dav_no_props = d.no_props;
            }
            store.sites.push(s);
        }
        Some(store)
    }

    pub fn save_json(&self, path: &Path) {
        self.save_with(path, None);
    }

    /// Speichern, mit Kennwort verschlüsselt (Menü Sicherheit). Über eine Zwischendatei,
    /// damit ein Abbruch nie eine halbe sites.json hinterlässt.
    pub fn save_with(&self, path: &Path, pass: Option<&str>) {
        let Some(text) = self.to_json() else { return };
        let bytes = match pass {
            Some(p) => crate::vault::encrypt(text.as_bytes(), p),
            None => text.into_bytes(),
        };
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    pub fn to_json(&self) -> Option<String> {
        let j = JsonStore {
            version: 1,
            groups: self.groups.clone(),
            sites: self
                .sites
                .iter()
                .map(|s| {
                    JsonSite {
                        groups: s.groups.clone(),
                        name: s.name.clone(),
                        protocol: protocol_name(s.conn_type()).into(),
                        host: s.host.clone(),
                        port: s.port,
                        anonymous: s.login_type == 0,
                        user: s.user.clone(),
                        password: encode_pass(&s.pass),
                        key_file: s.key_file.clone(),
                        passphrase: encode_pass(&s.key_pass),
                        remote_path: s.remote_path.clone(),
                        local_path: s.local_path.clone(),
                        notes: s.notes.clone(),
                        passive: s.passive(),
                        extra: s.other.iter().cloned().collect(),
                        webdav: s.conn_type().is_dav().then(|| JsonDav {
                            root: s.dav_root.clone(),
                            translate_f: s.dav_translate_f,
                            full_destination: s.dav_full_destination,
                            mkcol_no_slash: s.dav_mkcol_no_slash,
                            no_props: s.dav_no_props,
                        }),
                    }
                })
                .collect(),
        };
        serde_json::to_string_pretty(&j).ok()
    }

    /// Seiten laden; eine verschlüsselte sites.json bleibt unberührt und kommt gesperrt zurück.
    pub fn load_any(json: &Path) -> Loaded {
        match std::fs::read(json) {
            Ok(b) if crate::vault::is_encrypted(&b) => Loaded::Locked(b),
            Ok(b) => {
                let text = String::from_utf8_lossy(&b);
                keep_old_file(json, &text);
                Loaded::Plain(Self::from_json(&text).unwrap_or_else(|| {
                    // Kaputte Datei nicht beim nächsten Speichern überschreiben, sondern beiseite legen
                    let _ = std::fs::rename(json, json.with_extension("json.broken"));
                    Self::default()
                }))
            }
            Err(_) => Loaded::Plain(Self::default()),
        }
    }

    /// Gesperrte Seiten aus `json` mit dem Kennwort öffnen; None bei falschem Kennwort.
    pub fn unlock(json: &Path, bytes: &[u8], pass: &str) -> Option<SiteStore> {
        let text = String::from_utf8(crate::vault::decrypt(bytes, pass).ok()?).ok()?;
        let store = Self::from_json(&text)?;
        keep_old_file(json, &text);
        Some(store)
    }

}

/// Stehen in `text` noch Passwörter im früheren Format, bleibt die Datei einmal als Kopie liegen: die Fassung davor kann das
/// neue nicht lesen und würde sie beim nächsten Speichern leeren.
fn keep_old_file(json: &Path, text: &str) {
    let Some(name) = crate::edition::OLD_SITES_COPY else { return };
    let old = |p: &str| !p.is_empty() && !p.starts_with(PASS_ID);
    let copy = json.with_file_name(name);
    if !copy.exists() && serde_json::from_str::<JsonStore>(text).is_ok_and(|s| s.sites.iter().any(|s| old(&s.password) || old(&s.passphrase))) {
        let _ = std::fs::copy(json, copy);
    }
}

pub enum Loaded {
    Plain(SiteStore),
    /// Verschlüsselte sites.json, wartet auf das Kennwort.
    Locked(Vec<u8>),
}

// ---------------------------------------------------------------------------------------
// FileZilla: sitemanager.xml (Datei > Exportieren in FileZilla, oder
// %APPDATA%\FileZilla\sitemanager.xml).
// ---------------------------------------------------------------------------------------

struct XmlNode {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn child(&self, n: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == n)
    }
    fn child_text(&self, n: &str) -> String {
        self.child(n).map(|c| c.text.trim().to_string()).unwrap_or_default()
    }
}

fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Genug XML für FileZilla: Elemente, Attribute, Text. Kommentare und `<?...?>` fallen weg.
fn parse_xml(s: &str) -> XmlNode {
    let mut stack = vec![XmlNode { name: String::new(), attrs: Vec::new(), text: String::new(), children: Vec::new() }];
    let mut rest = s;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            stack.last_mut().unwrap().text.push_str(&xml_unescape(rest));
            break;
        };
        stack.last_mut().unwrap().text.push_str(&xml_unescape(&rest[..lt]));
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map(|e| &rest[e + 3..]).unwrap_or("");
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            if stack.len() > 1 && stack.last().map(|n| n.name == name.trim()).unwrap_or(false) {
                let n = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(n);
            }
            continue;
        }
        let self_close = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (name, mut attr_s) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let mut attrs = Vec::new();
        while let Some(eq) = attr_s.find('=') {
            let key = attr_s[..eq].trim().to_string();
            let after = attr_s[eq + 1..].trim_start();
            let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
            let Some(close) = after[1..].find(q) else { break };
            attrs.push((key, xml_unescape(&after[1..1 + close])));
            attr_s = &after[close + 2..];
        }
        let node = XmlNode { name: name.to_string(), attrs, text: String::new(), children: Vec::new() };
        if self_close {
            stack.last_mut().unwrap().children.push(node);
        } else {
            stack.push(node);
        }
    }
    while stack.len() > 1 {
        let n = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(n);
    }
    stack.pop().unwrap()
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// FileZillas RemoteDir: "1 0 4 home 3 web" = Typ, Präfixlänge, dann Länge + Name je Ebene.
fn filezilla_dir(s: &str) -> String {
    let mut parts = Vec::new();
    let mut rest = s.trim();
    for _ in 0..2 {
        rest = rest.split_once(' ').map(|(_, r)| r).unwrap_or("");
    }
    while !rest.is_empty() {
        let Some((len, r)) = rest.split_once(' ') else { break };
        let Ok(len) = len.parse::<usize>() else { break };
        let Some(name) = r.get(..len) else { break };
        parts.push(name.to_string());
        rest = r.get(len..).unwrap_or("").trim_start();
    }
    if parts.is_empty() { String::new() } else { format!("/{}", parts.join("/")) }
}

impl SiteStore {
    /// Seiten aus FileZillas sitemanager.xml, Ordner werden zu Gruppen.
    pub fn from_filezilla(xml: &str) -> SiteStore {
        fn walk(n: &XmlNode, groups: &[String], store: &mut SiteStore) {
            for c in &n.children {
                match c.name.as_str() {
                    "Folder" => {
                        let mut g = groups.to_vec();
                        g.push(c.text.trim().to_string());
                        if !store.groups.contains(&g) {
                            store.groups.push(g.clone());
                        }
                        walk(c, &g, store);
                    }
                    "Server" => {
                        let t = match c.child_text("Protocol").as_str() {
                            "1" => ConnType::Sftp,
                            "3" => ConnType::FtpImplicit,
                            "4" => ConnType::FtpAuthTls,
                            _ => ConnType::Ftp,
                        };
                        let host = c.child_text("Host");
                        let name = c.children.iter().find(|x| x.name == "Name").map(|x| x.text.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| host.clone());
                        let mut s = Site { groups: groups.to_vec(), name, host, ..Site::default() };
                        s.set_conn_type(t);
                        s.port = c.child_text("Port").parse().unwrap_or(t.default_port());
                        s.user = c.child_text("User");
                        if let Some(p) = c.child("Pass") {
                            let b64 = p.attrs.iter().any(|(k, v)| k == "encoding" && v == "base64");
                            s.pass = if b64 { base64_decode(p.text.trim()).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() } else { p.text.trim().to_string() };
                        }
                        let logon = c.child_text("Logontype");
                        s.anonymous = logon == "0";
                        s.login_type = if s.anonymous { 0 } else { 1 };
                        s.key_file = c.child_text("Keyfile");
                        s.remote_path = filezilla_dir(&c.child_text("RemoteDir"));
                        s.local_path = c.child_text("LocalDir");
                        s.notes = c.child_text("Comments");
                        match c.child_text("PasvMode").as_str() {
                            "MODE_ACTIVE" => s.set_passive(Some(false)),
                            "MODE_PASSIVE" => s.set_passive(Some(true)),
                            _ => {}
                        }
                        store.sites.push(s);
                    }
                    _ => walk(c, groups, store),
                }
            }
        }
        let mut store = SiteStore::default();
        walk(&parse_xml(xml), &[], &mut store);
        store
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_found_by_its_link_path() {
        let a = Site { groups: vec!["Kunden".into(), "Web".into()], name: "Server".into(), ..Site::default() };
        let b = Site { name: "Server".into(), ..Site::default() };
        let store = SiteStore { sites: vec![b.clone(), a.clone()], ..Default::default() };
        assert_eq!(a.link_path(), "Kunden\\Web\\Server");
        assert_eq!(b.link_path(), "Server");
        assert_eq!(store.find_link("Kunden\\Web\\Server"), Some(1));
        assert_eq!(store.find_link("Server"), Some(0), "ohne Gruppe nur die Seite oben");
        assert_eq!(store.find_link("kunden\\web\\server"), Some(1), "Groß und klein egal wie im Explorer");
        assert_eq!(store.find_link("Kunden/Web/Server"), Some(1), "Schrägstrich geht auch");
        assert_eq!(store.find_link("Kunden\\Server"), None);
    }

    #[test]
    fn webdav_sites_round_trip() {
        let mut s = Site { name: "Cloud".into(), host: "cloud.example.de".into(), port: 443, dav_root: "/remote.php/dav/files/anna/".into(), ..Site::default() };
        s.set_conn_type(ConnType::WebDavs);
        s.dav_no_props = true;
        assert_eq!(s.conn_type(), ConnType::WebDavs);
        assert!(s.conn_type().is_dav() && !ConnType::Sftp.is_dav());
        let store = SiteStore { sites: vec![s.clone()], ..Default::default() };
        let text = store.to_json().unwrap();
        assert!(text.contains("\"webdavs\""), "{text}");
        let back = SiteStore::from_json(&text).unwrap();
        let b = &back.sites[0];
        assert_eq!(b.conn_type(), ConnType::WebDavs);
        assert_eq!(b.dav_root, "/remote.php/dav/files/anna/");
        assert!(b.dav_no_props && b.dav_translate_f && b.dav_full_destination && b.dav_mkcol_no_slash);
        let mut h = s.clone();
        h.set_conn_type(ConnType::WebDav);
        assert_eq!(SiteStore::from_json(&SiteStore { sites: vec![h], ..Default::default() }.to_json().unwrap()).unwrap().sites[0].conn_type(), ConnType::WebDav);
        assert_eq!((ConnType::WebDav.default_port(), ConnType::WebDavs.default_port()), (80, 443));
        assert!(ConnType::ALL.contains(&ConnType::WebDav) && ConnType::ALL.contains(&ConnType::WebDavs));
    }

    #[test]
    fn only_ftp_kinds_count_as_ftp() {
        let ftp: Vec<ConnType> = ConnType::ALL.into_iter().filter(|t| t.is_ftp()).collect();
        assert_eq!(ftp, [ConnType::Ftp, ConnType::FtpImplicit, ConnType::FtpAuthSsl, ConnType::FtpAuthTls], "FXP, SITE-Befehle und Telnet nur dort");
    }

    #[test]
    fn filezilla_import() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<FileZilla3 version="3.66.0" platform="windows">
  <Servers>
    <Folder expanded="1">Kunden &amp; Co
      <Server>
        <Host>ftp.example.com</Host><Port>2121</Port><Protocol>4</Protocol><Type>0</Type>
        <User>user</User><Pass encoding="base64">cMOkc3M6d29ydA==</Pass><Logontype>1</Logontype>
        <PasvMode>MODE_ACTIVE</PasvMode><Name>Beispiel</Name>
        <RemoteDir>1 0 4 home 7 my site</RemoteDir>
      </Server>
    </Folder>
    <Server><Host>sftp.example.org</Host><Port>22</Port><Protocol>1</Protocol><Logontype>0</Logontype>
      <Name>Ohne Ordner</Name></Server>
  </Servers>
</FileZilla3>"#;
        let s = SiteStore::from_filezilla(xml);
        assert_eq!(s.sites.len(), 2);
        let a = &s.sites[0];
        assert_eq!(a.groups, vec!["Kunden & Co".to_string()]);
        assert_eq!((a.name.as_str(), a.host.as_str(), a.port), ("Beispiel", "ftp.example.com", 2121));
        assert_eq!(a.conn_type(), ConnType::FtpAuthTls);
        assert_eq!(a.pass, "päss:wort");
        assert_eq!(a.remote_path, "/home/my site");
        assert_eq!(a.passive(), Some(false));
        assert_eq!(s.sites[1].conn_type(), ConnType::Sftp);
        assert!(s.sites[1].anonymous);
    }

    #[test]
    fn site_url() {
        let mut a = Site { host: "h.example".into(), user: "u@x".into(), pass: "p:w".into(), remote_path: "/www".into(), ..Site::default() };
        a.set_conn_type(ConnType::FtpAuthTls);
        a.port = 21;
        a.login_type = 1;
        assert_eq!(a.url(false), "ftpes://u%40x@h.example/www");
        assert_eq!(a.url(true), "ftpes://u%40x:p%3Aw@h.example/www");
        let back = crate::app::site_from_url(&a.url(true)).unwrap();
        assert_eq!((back.user.as_str(), back.pass.as_str()), ("u@x", "p:w"));
    }

    #[test]
    fn password_round_trip() {
        for p in ["", "a", "secret", "Pässwört!", "0123456789abcdefghijklmnopqrstuvwxyz"] {
            assert_eq!(decode_pass(&encode_pass(p)), p);
        }
        assert!(!encode_pass("secret").contains(&hex::encode("secret")));
        assert_ne!(encode_pass("secret"), encode_pass("secret"), "gleiche Passwörter sind nicht zu erkennen");
        for broken in ["fj1:", "fj1:zz", "fj1:00112233445566778899aabbccdd", &encode_pass("secret")[..40]] {
            assert_eq!(decode_pass(broken), "", "{broken}");
        }
    }

    #[test]
    fn json_round_trip() {
        let dir = std::env::temp_dir().join(format!("fileject-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sites.json");
        let mut a = Site { groups: vec!["Kunden".into()], name: "x".into(), host: "h".into(), port: 2121, user: "u".into(), pass: "p@ss wört".into(), ..Site::default() };
        a.set_conn_type(ConnType::FtpAuthTls);
        a.set_passive(Some(false));
        let store = SiteStore { sites: vec![a.clone()], groups: vec![vec!["Kunden".into()]] };
        store.save_json(&path);
        let b = SiteStore::load_json(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(b.sites[0].pass, a.pass);
        assert_eq!(b.sites[0].host, a.host);
        assert_eq!(b.sites[0].conn_type(), ConnType::FtpAuthTls);
        assert_eq!(b.sites[0].passive(), Some(false));
    }

    #[test]
    fn encrypted_store_stays_untouched_until_unlocked() {
        let dir = std::env::temp_dir().join(format!("fileject-enc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("sites.json");
        let a = Site { name: "geheim".into(), host: "h".into(), pass: "pw".into(), ..Site::default() };
        let store = SiteStore { sites: vec![a], groups: Vec::new() };
        store.save_with(&json, Some("kennwort"));
        let before = std::fs::read(&json).unwrap();
        let loaded = SiteStore::load_any(&json);
        let after = std::fs::read(&json).unwrap();
        let unlocked = match &loaded {
            Loaded::Locked(bytes) => SiteStore::unlock(&json, bytes, "kennwort"),
            Loaded::Plain(_) => None,
        };
        let wrong = match &loaded {
            Loaded::Locked(bytes) => SiteStore::unlock(&json, bytes, "falsch"),
            Loaded::Plain(_) => None,
        };
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(loaded, Loaded::Locked(_)));
        assert_eq!(before, after);
        assert!(!String::from_utf8_lossy(&after).contains("geheim"));
        assert_eq!(unlocked.unwrap().sites[0].pass, "pw");
        assert!(wrong.is_none());
    }

    #[test]
    fn json_keeps_passphrase() {
        let dir = std::env::temp_dir().join(format!("fileject-kp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sites.json");
        let mut a = Site { name: "k".into(), host: "h".into(), key_file: r"C:\k\id.ppk".into(), key_pass: "pä ss".into(), ..Site::default() };
        a.set_conn_type(ConnType::Sftp);
        SiteStore { sites: vec![a], groups: Vec::new() }.save_json(&path);
        let text = std::fs::read_to_string(&path).unwrap();
        let b = SiteStore::load_json(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("\"passphrase\""));
        assert!(!text.contains("pä ss"));
        assert_eq!(b.sites[0].key_pass, "pä ss");
    }

    #[test]
    fn a_broken_file_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("fileject-sites-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("sites.json");
        std::fs::write(&json, "{ halb").unwrap();
        assert!(matches!(SiteStore::load_any(&json), Loaded::Plain(s) if s.sites.is_empty()));
        assert!(!json.exists());
        assert_eq!(std::fs::read_to_string(dir.join("sites.json.broken")).unwrap(), "{ halb");
        assert!(matches!(SiteStore::load_any(&json), Loaded::Plain(s) if s.sites.is_empty()), "fehlt die Datei, bleibt es leer");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

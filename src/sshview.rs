//! Optionen > SSH-Schlüsselverwaltung: Schlüssel, `config`, bekannte Hosts und Zertifikate.
//! Die Logik steckt in `sshkeys`.

use crate::i18n::{tr, trf};
use crate::iconui::{bt, mi, Art};
use crate::sshkeys::config_edit::{self, HostBlock, HostEdit};
use crate::sshkeys::files::{apply_ops, KeyFs};
use crate::sshkeys::keys::{self, KeyKind, KeyRow, Places, Putty, Scan, Warning};
use crate::sshkeys::known_hosts::{self, KnownHost};
use crate::sshkeys::openssh::KeyType;
use crate::sshkeys::ops::{self, Edit, EditError, NewKey, PassChange};
use crate::style::{self, pal};
use egui::{pos2, vec2, Align, Align2, FontId, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use zeroize::{Zeroize, Zeroizing};

const HEADER_H: f32 = 22.0;
const ROW_H: f32 = 20.0;
/// Kleinste Spaltenbreite als Anteil der Tabellenbreite
const MIN_COL: f32 = 0.03;
/// So lange wartet das Einlesen auf einen weiteren Schlüsselordner
const PROBE_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Keys,
    Config,
    Hosts,
    Certs,
}

const TABS: [Tab; 4] = [Tab::Keys, Tab::Config, Tab::Hosts, Tab::Certs];

/// Was das Fenster vom Programm will
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Einem Fingerabdruck aus `trusted.json` nicht mehr trauen
    Forget(String),
    /// Schlüsseldatei umbenannt: Seiten ziehen mit
    Renamed(PathBuf, PathBuf),
    SaveFolders(Vec<String>),
    SaveWidths(Vec<Vec<f32>>),
}

/// Angenommener Fingerabdruck aus `trusted.json`
#[derive(Clone, Debug, PartialEq)]
pub struct Trusted {
    pub host: String,
    pub fingerprint: String,
}

#[derive(Default)]
pub struct NewForm {
    rsa: bool,
    folder: PathBuf,
    name: String,
    comment: String,
    pass: Zeroizing<String>,
    pass2: Zeroizing<String>,
    error: Option<String>,
}

#[derive(Default)]
pub struct EditForm {
    row: Option<KeyRow>,
    new_name: String,
    comment: String,
    old_pass: Zeroizing<String>,
    pass: Zeroizing<String>,
    pass2: Zeroizing<String>,
    remove: bool,
    error: Option<String>,
}

impl EditForm {
    fn encrypted(&self) -> bool {
        self.row.as_ref().is_some_and(|r| r.encrypted == Some(true))
    }
}

#[derive(Default)]
pub struct PassForm {
    row: Option<KeyRow>,
    pass: Zeroizing<String>,
    error: Option<String>,
}

#[derive(Default)]
pub struct HostForm {
    /// Block in der `config`, `None`: neuer Eintrag
    index: Option<usize>,
    /// Text des Blocks beim Öffnen, damit nach einem Neulesen kein fremder Block getroffen wird
    orig: String,
    edit: HostEdit,
    error: Option<String>,
}

enum Dialog {
    New(NewForm),
    /// Liste der Schlüsselordner, mit Fehlertext vom letzten Hinzufügen
    Folders(Option<String>),
    Host(HostForm),
    DeleteBlock(usize, String),
    Edit(EditForm),
    Ppk(PassForm),
    Delete(KeyRow),
    DeleteHost(KnownHost),
    Forget(Trusted),
    Message(String),
}

/// Ergebnis eines Hintergrundauftrags: Erfolg der Aktion und der neue Stand
struct Done {
    result: Result<(), String>,
    scan: Scan,
}

pub struct SshView {
    fs: Arc<dyn KeyFs>,
    at: Places,
    puttygen: Option<PathBuf>,
    scan: Option<Scan>,
    tab: Tab,
    /// Markierter Schlüssel als Pfad, damit nach dem Neulesen keine verschobene Zeile gilt
    selected: Option<PathBuf>,
    selected_block: Option<usize>,
    /// Markierte Zeile in `known_hosts` als Zeilennummer
    selected_host: Option<usize>,
    /// Markierter Fingerabdruck aus `trusted.json` (alter Hostschlüssel oder Zertifikat)
    selected_trust: Option<String>,
    /// Alte Hostschlüssel, die beim nächsten Verbinden nach `known_hosts` wandern
    old_hosts: Vec<Trusted>,
    certs: Vec<Trusted>,
    dialog: Option<Dialog>,
    /// Spaltenbreiten je Reiter als Anteile, ziehbar
    widths: [Vec<f32>; 4],
    folders: Vec<PathBuf>,
    requests: Vec<Request>,
    /// Umbenennen läuft, geht bei Erfolg an das Programm
    renaming: Option<(PathBuf, PathBuf)>,
    /// Ordner, deren Abfrage noch läuft (tote Freigabe); werden bis dahin nicht erneut gefragt
    probes: Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
    busy: Option<String>,
    /// Der laufende Auftrag kommt aus der offenen Rückfrage und schließt sie, wenn er fertig ist
    acting: bool,
    rx: Option<Receiver<Done>>,
    /// Höhe der Knopfzeile im letzten Bild: bei schmalem Fenster zwei Zeilen
    bar_h: f32,
}

/// Bearbeiten und PuTTY nur bei einem lesbaren Paar ohne Hardware-Schlüssel
fn can_edit(row: &KeyRow) -> bool {
    row.kind == KeyKind::Pair && !row.algorithm.ends_with("-SK")
}

fn mismatch() -> String {
    tr("The passwords do not match.")
}

/// Fehler im Formular "Neu", `None`: gültig
fn new_form_error(f: &NewForm) -> Option<String> {
    if let Err(e) = ops::valid_name(&f.name) {
        return Some(e);
    }
    (*f.pass != *f.pass2).then(mismatch)
}

fn edit_form_error(f: &EditForm) -> Option<String> {
    if let Err(e) = ops::valid_name(&f.new_name) {
        return Some(e);
    }
    if f.encrypted() && f.old_pass.is_empty() {
        return Some(tr("Old password is missing"));
    }
    (!f.remove && *f.pass != *f.pass2).then(mismatch)
}

fn edit_error_text(e: EditError) -> String {
    match e {
        EditError::NeedPassphrase => tr("Password is missing"),
        EditError::WrongPassphrase => tr("Wrong password"),
        EditError::NameTaken => tr("Name is already taken"),
        EditError::BadName(s) | EditError::Other(s) => s,
    }
}

fn norm(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn same_path(a: &Path, b: &Path) -> bool {
    norm(&a.to_string_lossy()) == norm(&b.to_string_lossy())
}

/// Neuer Wert für die Schlüsseldatei einer Seite, wenn sie auf den umbenannten Schlüssel zeigt.
pub fn renamed_key_file(key_file: &str, old: &Path, new: &Path) -> Option<String> {
    let with_ppk = |p: &Path| PathBuf::from(format!("{}.ppk", p.to_string_lossy()));
    if key_file.trim().is_empty() {
        None
    } else if same_path(Path::new(key_file), old) {
        Some(new.to_string_lossy().into_owned())
    } else if same_path(Path::new(key_file), &with_ppk(old)) {
        Some(with_ppk(new).to_string_lossy().into_owned())
    } else {
        None
    }
}

/// Auswahl für "Schlüssel" im config-Dialog als (Anzeige, Wert für IdentityFile)
fn key_choices(rows: &[KeyRow], at: &Places, current: &str) -> Vec<(String, String)> {
    let mut out = vec![(tr("(none)"), String::new())];
    let mut known = false;
    let pairs: Vec<&KeyRow> = rows.iter().filter(|r| r.kind == KeyKind::Pair).collect();
    for r in &pairs {
        let full = row_id(r);
        let value = config_edit::identity_for_key(&full, &at.ssh);
        known |= !current.is_empty() && (norm(current) == norm(&value) || norm(current) == norm(&full.to_string_lossy()));
        // Gleicher Name in zwei Ordnern: Ordner mit anzeigen
        let twice = pairs.iter().filter(|o| o.name.to_lowercase() == r.name.to_lowercase()).count() > 1;
        let label = if twice { format!("{} ({})", r.name, folder_label(&r.folder, at)) } else { r.name.clone() };
        out.push((label, value));
    }
    if !current.is_empty() && !known {
        out.push((current.to_string(), current.to_string()));
    }
    out
}

/// Der Eintrag aus `choices`, der zu `current` passt (Anzeige)
fn choice_label(choices: &[(String, String)], ssh: &Path, current: &str) -> String {
    // `~/.ssh/x` steht in der config auch mal als voller Pfad
    let full = |value: &str| value.strip_prefix("~/.ssh/").map(|n| ssh.join(n).to_string_lossy().into_owned());
    choices
        .iter()
        .find(|(_, value)| norm(value) == norm(current) || full(value).is_some_and(|f| norm(&f) == norm(current)))
        .map(|(l, _)| l.clone())
        .unwrap_or_else(|| tr("(none)"))
}

/// Steht an der Stelle des Formulars noch derselbe Block?
fn form_is_stale(cfg: &config_edit::ConfigFile, form: &HostForm) -> bool {
    form.index.is_some_and(|i| config_edit::block_text(cfg, i).as_deref() != Some(form.orig.as_str()))
}

fn date(t: Option<std::time::SystemTime>) -> String {
    t.map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d.%m.%Y %H:%M").to_string()).unwrap_or_default()
}

/// Kennung einer Zeile: Ordner und Name (derselbe Name kann in zwei Ordnern liegen)
fn row_id(r: &KeyRow) -> PathBuf {
    r.folder.join(&r.name)
}

/// Ordner zur Anzeige: der eigene als `Fileject\Keys`, unter dem Benutzerordner als `~\...`
fn folder_label(folder: &Path, at: &Places) -> String {
    if same_path(folder, &at.keys) {
        return "Fileject\\Keys".into();
    }
    match folder.strip_prefix(&at.home) {
        Ok(rest) if !at.home.as_os_str().is_empty() => {
            if rest.as_os_str().is_empty() {
                "~".into()
            } else {
                format!("~\\{}", rest.display())
            }
        }
        _ => folder.display().to_string(),
    }
}

fn used_by(r: &KeyRow) -> String {
    r.sites.iter().chain(&r.hosts).cloned().collect::<Vec<_>>().join(", ")
}

/// Zellen einer Schlüsselzeile in der Reihenfolge der Spalten
fn key_cells(r: &KeyRow, at: &Places) -> Vec<String> {
    let password = match r.encrypted {
        Some(true) => tr("Yes"),
        Some(false) => tr("No"),
        None => String::new(),
    };
    let putty = match r.putty {
        Putty::Missing => tr("missing"),
        Putty::Present => tr("Yes"),
        Putty::Stale => tr("outdated"),
    };
    let mut notes = match r.kind {
        KeyKind::Pair => Vec::new(),
        KeyKind::PublicOnly => vec![tr("public only")],
        KeyKind::PuttyOnly => vec![tr("PuTTY only")],
        KeyKind::Unreadable => vec![tr("not readable")],
    };
    notes.extend(r.warnings.iter().map(Warning::text));
    vec![
        r.name.clone(),
        folder_label(&r.folder, at),
        r.comment.clone(),
        r.algorithm.clone(),
        password,
        putty,
        used_by(r),
        r.sha256.as_deref().map(|s| s.trim_start_matches("SHA256:").to_string()).unwrap_or_default(),
        date(r.created),
        notes.join(", "),
    ]
}

/// Spalten eines Reiters: Titel und Vorgabe der Breite
fn columns(tab: Tab) -> Vec<(String, f32)> {
    match tab {
        Tab::Keys => vec![
            (tr("Name"), 0.13),
            (tr("Folder"), 0.1),
            (tr("Comment"), 0.11),
            (tr("Type"), 0.08),
            (tr("Password"), 0.06),
            ("PuTTY".into(), 0.055),
            (tr("Used by"), 0.1),
            ("SHA256".into(), 0.105),
            (tr("Created"), 0.12),
            (tr("Warnings"), 0.14),
        ],
        Tab::Config => vec![("Host".into(), 0.22), ("HostName".into(), 0.2), ("User".into(), 0.12), ("Port".into(), 0.07), (tr("Key"), 0.27), (tr("More"), 0.12)],
        Tab::Hosts => vec![(tr("Host"), 0.3), (tr("Type"), 0.12), ("SHA256".into(), 0.37), (tr("Note"), 0.21)],
        Tab::Certs => vec![(tr("Host"), 0.3), (tr("Fingerprint"), 0.7)],
    }
}

fn default_widths() -> [Vec<f32>; 4] {
    TABS.map(|t| columns(t).into_iter().map(|c| c.1).collect())
}

/// Breiten aus den Einstellungen: je Reiter Zahlen mit Komma, Reiter mit Strichpunkt. Passen sie
/// nicht zu den Spalten von heute, gilt die Vorgabe.
fn read_widths(text: &str) -> Option<[Vec<f32>; 4]> {
    let saved: Vec<Vec<f32>> = text.split(';').map(|t| t.split(',').filter_map(|w| w.parse().ok()).collect()).collect();
    let saved: [Vec<f32>; 4] = saved.try_into().ok()?;
    let fits = saved.iter().zip(&default_widths()).all(|(s, d)| s.len() == d.len() && s.iter().all(|w| *w >= MIN_COL * 0.5) && (0.95..=1.05).contains(&s.iter().sum::<f32>()));
    fits.then_some(saved)
}

pub fn widths_text(w: &[Vec<f32>]) -> String {
    w.iter().map(|t| t.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(";")
}

/// Grenze rechts von Spalte `left` um `delta` (Anteil der Breite) verschieben. Die rechte Nachbarin
/// gleicht aus, die Summe bleibt, keine Spalte wird schmaler als `MIN_COL`.
fn drag_column(widths: &mut [f32], left: usize, delta: f32) {
    if left + 1 >= widths.len() {
        return;
    }
    let total = widths[left] + widths[left + 1];
    let a = (widths[left] + delta).clamp(MIN_COL, (total - MIN_COL).max(MIN_COL));
    widths[left] = a;
    widths[left + 1] = total - a;
}

/// `~/.ssh/id_x` als `id_x`, andere Pfade wie sie sind
fn short_identity(v: &str) -> String {
    v.strip_prefix("~/.ssh/").or_else(|| v.strip_prefix("~\\.ssh\\")).unwrap_or(v).to_string()
}

/// Host-Muster aus dem Schlüsselnamen: ohne `id_ed25519_`, `id_rsa_` usw.
fn host_suggestion(name: &str) -> String {
    const ALGOS: [&str; 6] = ["ed25519_sk", "ecdsa_sk", "ed25519", "ecdsa", "rsa", "dsa"];
    ["id_ed25519_sk_", "id_ecdsa_sk_", "id_ed25519_", "id_ecdsa_", "id_rsa_", "id_dsa_", "id_"]
        .iter()
        .find_map(|p| name.strip_prefix(p).filter(|rest| !rest.is_empty() && !ALGOS.contains(rest)))
        .unwrap_or(name)
        .to_string()
}

fn count(name: String, n: usize) -> String {
    if n > 0 { format!("{name} ({n})") } else { name }
}

/// Eine Zeile zum Zeichnen
struct Line {
    cells: Vec<String>,
    selected: bool,
    tip: String,
}

/// Klicks in einer Tabelle
enum RowEvent {
    /// Grenze rechts von Spalte n um einen Anteil der Breite verschoben
    Resize(usize, f32),
    /// Doppelklick auf eine Grenze: Breiten des Reiters zurück
    ResetWidths,
    /// Maus an einer Grenze losgelassen: jetzt speichern
    ResizeDone,
    Select(usize),
    Clear,
    CopyKey(usize),
    /// Neuer Host-Eintrag mit diesem Schlüssel
    ToConfig(usize),
    CopySha(usize),
}

impl SshView {
    pub fn new(fs: Arc<dyn KeyFs>, at: Places, exe_dir: &Path, folders: &str, widths: &str) -> Self {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let puttygen = ops::find_puttygen(exe_dir, pf.as_deref(), &|p| p.exists());
        SshView {
            fs,
            at,
            puttygen,
            scan: None,
            tab: Tab::Keys,
            selected: None,
            selected_block: None,
            selected_host: None,
            selected_trust: None,
            old_hosts: Vec::new(),
            certs: Vec::new(),
            dialog: None,
            widths: read_widths(widths).unwrap_or_else(default_widths),
            folders: folders.split('|').filter(|f| !f.trim().is_empty()).map(PathBuf::from).collect(),
            requests: Vec::new(),
            renaming: None,
            probes: Default::default(),
            busy: None,
            acting: false,
            rx: None,
            bar_h: 26.0,
        }
    }

    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    /// Für Testbilder: gleich mit dem Formular für einen neuen Schlüssel
    pub fn ask_new(&mut self) {
        self.dialog = Some(Dialog::New(self.new_form()));
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Keine Rückfrage offen: Escape gehört dem Fenster
    pub fn idle(&self) -> bool {
        self.dialog.is_none()
    }

    /// Anzahl der Fingerabdrücke, die das Fenster gerade zeigt
    pub fn trust_count(&self) -> usize {
        self.old_hosts.len() + self.certs.len()
    }

    /// Fingerabdrücke aus `trusted.json` übernehmen. Eine andere Zahl heißt: dort oder in
    /// `known_hosts` hat sich etwas getan, also neu lesen.
    pub fn set_trusted(&mut self, all: Vec<Trusted>) {
        let (old, certs) = all.into_iter().partition(|t| crate::data::is_ssh(&t.fingerprint));
        self.old_hosts = old;
        self.certs = certs;
        self.scan = None;
    }

    pub fn set_sites(&mut self, sites: Vec<(PathBuf, String)>) {
        self.at.sites = sites;
    }

    // ---------- Hintergrund ----------

    /// Auftrag im Hintergrund, danach wird neu gelesen. Läuft schon einer, passiert nichts.
    fn start(&mut self, ctx: &egui::Context, label: String, job: impl FnOnce(&dyn KeyFs) -> Result<(), String> + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (fs, at, ctx, folders, probes) = (self.fs.clone(), self.at.clone(), ctx.clone(), self.folders.clone(), self.probes.clone());
        std::thread::spawn(move || {
            let result = job(&*fs);
            // Tote Freigaben halten nicht alles auf: wer nicht rasch antwortet, gilt als nicht erreichbar
            let (reachable, slow) = keys::probe_folders(fs.clone(), &folders, PROBE_LIMIT, &probes);
            let mut scan = keys::scan_all(&*fs, &at, &reachable);
            scan.unreachable.extend(slow);
            let _ = tx.send(Done { result, scan });
            ctx.request_repaint();
        });
        self.busy = Some(label);
        self.acting = true;
        self.rx = Some(rx);
    }

    fn reload(&mut self, ctx: &egui::Context) {
        if self.busy.is_none() {
            self.start(ctx, tr("Reading SSH keys..."), |_| Ok(()));
            self.acting = false;
        }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let done = match rx.try_recv() {
            Ok(d) => d,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                // Der Auftrag ist abgestürzt: Knöpfe wieder frei, Stand bleibt der alte
                self.busy = None;
                self.rx = None;
                self.renaming = None;
                self.scan.get_or_insert_with(Scan::default);
                self.dialog = Some(Dialog::Message(tr("Internal error in the background, the action was not finished. Please read again and check.")));
                return;
            }
        };
        self.busy = None;
        self.rx = None;
        self.scan = Some(done.scan);
        let renaming = self.renaming.take();
        match done.result {
            Ok(()) => {
                if let Some((old, new)) = renaming {
                    self.requests.push(Request::Renamed(old, new));
                }
                // Nach dem bloßen Lesen bleibt alles offen, auch Meldungen und die Ordnerliste
                if self.acting && !matches!(self.dialog, Some(Dialog::Message(_) | Dialog::Folders(_))) {
                    self.close_dialog();
                }
            }
            Err(e) => match &mut self.dialog {
                Some(Dialog::New(f)) => f.error = Some(e),
                Some(Dialog::Edit(f)) => f.error = Some(e),
                Some(Dialog::Ppk(f)) => f.error = Some(e),
                Some(Dialog::Host(f)) => f.error = Some(e),
                _ => self.dialog = Some(Dialog::Message(e)),
            },
        }
    }

    // ---------- Auswahl ----------

    fn rows(&self) -> &[KeyRow] {
        self.scan.as_ref().map(|s| s.rows.as_slice()).unwrap_or_default()
    }

    fn known(&self) -> &[KnownHost] {
        self.scan.as_ref().map(|s| s.known.as_slice()).unwrap_or_default()
    }

    fn selected_row(&self) -> Option<&KeyRow> {
        let id = self.selected.as_deref()?;
        self.rows().iter().find(|r| row_id(r) == id)
    }

    fn selected_trusted(&self) -> Option<&Trusted> {
        let fp = self.selected_trust.as_deref()?;
        let list = if self.tab == Tab::Certs { &self.certs } else { &self.old_hosts };
        list.iter().find(|t| t.fingerprint == fp)
    }

    fn add_folder(&mut self, path: PathBuf) -> Result<(), String> {
        if [&self.at.keys, &self.at.ssh].into_iter().chain(&self.folders).any(|f| same_path(f, &path)) {
            return Err(tr("The folder is already in the list."));
        }
        self.folders.push(path);
        self.save_folders();
        Ok(())
    }

    /// Nur aus der Liste nehmen, die Dateien bleiben
    fn remove_folder(&mut self, index: usize) {
        if index < self.folders.len() {
            self.folders.remove(index);
            self.save_folders();
        }
    }

    fn save_folders(&mut self) {
        self.requests.push(Request::SaveFolders(self.folders.iter().map(|f| f.to_string_lossy().into_owned()).collect()));
    }

    fn save_widths(&mut self) {
        self.requests.push(Request::SaveWidths(self.widths.to_vec()));
    }

    fn on_row(&mut self, ctx: &egui::Context, e: RowEvent) {
        let t = self.tab as usize;
        match (self.tab, e) {
            (_, RowEvent::Resize(left, delta)) => drag_column(&mut self.widths[t], left, delta),
            (_, RowEvent::ResetWidths) => {
                self.widths[t] = default_widths()[t].clone();
                self.save_widths();
            }
            (_, RowEvent::ResizeDone) => self.save_widths(),
            (Tab::Keys, RowEvent::Select(i)) => self.selected = self.rows().get(i).map(row_id),
            (Tab::Config, RowEvent::Select(i)) => self.selected_block = Some(i),
            (Tab::Hosts, RowEvent::Select(i)) => {
                self.selected_host = self.known().get(i).map(|k| k.line_no);
                self.selected_trust = i.checked_sub(self.known().len()).and_then(|i| self.old_hosts.get(i)).map(|t| t.fingerprint.clone());
            }
            (Tab::Certs, RowEvent::Select(i)) => self.selected_trust = self.certs.get(i).map(|t| t.fingerprint.clone()),
            (_, RowEvent::Clear) => {
                self.selected = None;
                self.selected_block = None;
                self.selected_host = None;
                self.selected_trust = None;
            }
            (Tab::Keys, RowEvent::ToConfig(i)) => {
                if let Some(row) = self.rows().get(i).filter(|r| r.kind == KeyKind::Pair) {
                    let identity = config_edit::identity_for_key(&row_id(row), &self.at.ssh);
                    let edit = HostEdit { patterns: host_suggestion(&row.name), identity, ..Default::default() };
                    self.dialog = Some(Dialog::Host(HostForm { edit, ..Default::default() }));
                }
            }
            (Tab::Keys, RowEvent::CopyKey(i)) => {
                if let Some(text) = self.rows().get(i).and_then(|r| r.authorized.clone()) {
                    ctx.copy_text(text);
                }
            }
            (tab, RowEvent::CopySha(i)) => {
                let text = match tab {
                    Tab::Keys => self.rows().get(i).and_then(|r| r.sha256.clone()),
                    Tab::Hosts => self.known().get(i).map(|k| k.sha256.clone()).or_else(|| self.old_hosts.get(i - self.known().len()).map(|t| t.fingerprint.clone())),
                    Tab::Certs => self.certs.get(i).map(|t| t.fingerprint.clone()),
                    Tab::Config => None,
                };
                if let Some(text) = text.filter(|t| !t.is_empty()) {
                    ctx.copy_text(text);
                }
            }
            _ => {}
        }
    }

    // ---------- Fenster ----------

    /// Zeichnet das Fenster samt Rückfragen. `false`: geschlossen.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        self.poll();
        if self.scan.is_none() && self.busy.is_none() {
            self.reload(ctx);
        }
        let title = tr("SSH Key Management");
        let frame = vec2(2.0, 2.0);
        let mut open = true;
        style::dialog_window(&title)
            .id(egui::Id::new("ssh_keys"))
            .resizable(true)
            .min_size(style::dialog_size(vec2(560.0, 300.0)) + frame)
            .default_size(style::dialog_size(vec2(1044.0, 440.0).min(ctx.content_rect().size() - vec2(40.0, 80.0))) + frame)
            .show(ctx, |ui| {
                let (_, close) = style::dialog_body(ui, Art::SshKey, &title, true, |ui| {
                    let (r, _) = ui.allocate_exact_size(ui.available_size().max(vec2(560.0, 300.0)), Sense::hover());
                    self.draw(ui, r);
                });
                open = !close;
            });
        self.draw_dialog(ctx);
        open
    }

    fn draw(&mut self, ui: &mut Ui, r: Rect) {
        let labels = [
            count(tr("Keys"), self.rows().len()),
            count("config".into(), self.scan.as_ref().map_or(0, |s| s.config.blocks.len())),
            count(tr("Known hosts"), self.known().len() + self.old_hosts.len()),
            count(tr("Certificates"), self.certs.len()),
        ];
        let mut tab = self.tab as usize;
        let mut child = ui.new_child(UiBuilder::new().max_rect(r));
        style::Form { ui: &mut child, o: r.min }.tabs(0.0, 0.0, r.width(), r.height(), &labels, &mut tab);
        // Dateien ändern sich auch außerhalb, etwa im Editor: beim Wechsel frisch lesen
        if tab != self.tab as usize {
            self.tab = TABS[tab];
            let ctx = ui.ctx().clone();
            self.reload(&ctx);
        }
        let page = Rect::from_min_max(pos2(r.left() + 7.0, r.top() + 28.0), r.max - vec2(7.0, 7.0));
        let bar = Rect::from_min_max(pos2(page.left(), page.bottom() - self.bar_h), page.max);
        let notes = self.notes();
        let foot = 20.0 * notes.len() as f32;
        let table = Rect::from_min_max(page.min, pos2(page.right(), bar.top() - 7.0 - foot));
        let lines = self.lines();
        let hint = self.empty_hint(lines.len());
        let events = self.table(ui, table, lines, hint);
        let ctx = ui.ctx().clone();
        for e in events {
            self.on_row(&ctx, e);
        }
        for (i, (text, bad)) in notes.into_iter().enumerate() {
            let at = pos2(table.left() + 2.0, table.bottom() + 12.0 + 20.0 * i as f32);
            let color = if bad { pal().danger } else { pal().weak };
            let font = FontId::proportional(12.0);
            let shown = fit_text(ui.painter(), &text, &font, table.width() - 4.0);
            ui.painter().text(at, Align2::LEFT_CENTER, shown, font, color);
        }
        self.draw_bar(ui, bar);
    }

    /// Hinweise unter der Tabelle, `true`: rot
    fn notes(&self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let Some(s) = &self.scan else { return out };
        match self.tab {
            Tab::Keys => {
                if !s.unreachable.is_empty() {
                    let list: Vec<String> = s.unreachable.iter().map(|d| d.display().to_string()).collect();
                    out.push((trf("Folder not reachable: %s", &[&list.join(", ")]), true));
                }
                if !s.leftovers.is_empty() {
                    out.push((trf("Temporary files of an interrupted write are left, please check: %s", &[&s.leftovers.join(", ")]), true));
                }
            }
            Tab::Config if s.config.match_blocks > 0 || s.config.includes > 0 => {
                out.push((trf("Please edit in the editor: Match (%s), Include (%s)", &[&s.config.match_blocks.to_string(), &s.config.includes.to_string()]), false));
            }
            Tab::Hosts if !self.old_hosts.is_empty() => {
                out.push((tr("Entries without a type come from an older version and are completed at the next connection."), false));
            }
            _ => {}
        }
        out
    }

    /// Hinweis statt Tabelle, `None`: es gibt Zeilen
    fn empty_hint(&self, rows: usize) -> Option<String> {
        if rows > 0 {
            return None;
        }
        let Some(s) = &self.scan else { return Some(tr("Reading SSH keys...")) };
        Some(match self.tab {
            Tab::Keys => trf("No keys in %s and %s", &[&self.at.keys.display().to_string(), &self.at.ssh.display().to_string()]),
            Tab::Config => trf("No host entries in %s", &[&s.config_path.display().to_string()]),
            Tab::Hosts => trf("No entries in %s", &[&s.known_path.display().to_string()]),
            Tab::Certs => tr("No accepted FTPS certificates"),
        })
    }

    fn lines(&self) -> Vec<Line> {
        match self.tab {
            Tab::Keys => self
                .rows()
                .iter()
                .map(|r| {
                    let file = r.private.as_ref().or(r.public.as_ref()).or(r.ppk.as_ref()).map(|p| p.display().to_string()).unwrap_or_default();
                    let tip = [file, r.sha256.clone().unwrap_or_default(), used_by(r)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
                    Line { cells: key_cells(r, &self.at), selected: self.selected.as_deref() == Some(row_id(r).as_path()), tip }
                })
                .collect(),
            Tab::Config => {
                let blocks: &[HostBlock] = self.scan.as_ref().map(|s| s.config.blocks.as_slice()).unwrap_or_default();
                let line = |(i, b): (usize, &HostBlock)| {
                    let key = match b.identity.as_slice() {
                        [] => String::new(),
                        [one] => short_identity(one),
                        [one, rest @ ..] => format!("{} +{}", short_identity(one), rest.len()),
                    };
                    let more = if b.other > 0 { b.other.to_string() } else { String::new() };
                    Line { cells: vec![b.patterns.clone(), b.host_name.clone(), b.user.clone(), b.port.clone(), key, more], selected: self.selected_block == Some(i), tip: b.identity.join("\n") }
                };
                blocks.iter().enumerate().map(line).collect()
            }
            Tab::Hosts => {
                let known = self.known().iter().map(|k| Line {
                    cells: vec![k.hosts.clone(), k.algorithm.clone(), k.sha256.trim_start_matches("SHA256:").to_string(), k.marker.clone().unwrap_or_default()],
                    selected: self.selected_host == Some(k.line_no),
                    tip: k.raw.chars().take(200).collect(),
                });
                let old = self.old_hosts.iter().map(|t| Line {
                    cells: vec![t.host.clone(), String::new(), t.fingerprint.trim_start_matches("SHA256:").to_string(), tr("completed at the next connection")],
                    selected: self.selected_trust.as_deref() == Some(t.fingerprint.as_str()),
                    tip: t.fingerprint.clone(),
                });
                known.chain(old).collect()
            }
            Tab::Certs => {
                let line = |t: &Trusted| Line { cells: vec![t.host.clone(), t.fingerprint.clone()], selected: self.selected_trust.as_deref() == Some(t.fingerprint.as_str()), tip: t.fingerprint.clone() };
                self.certs.iter().map(line).collect()
            }
        }
    }

    /// Tabelle mit Kopf, Zeilen zum Anklicken und Rechtsklickmenü. Die Warnungen sind rot.
    fn table(&self, ui: &mut Ui, r: Rect, lines: Vec<Line>, hint: Option<String>) -> Vec<RowEvent> {
        let mut events = Vec::new();
        let (tab, pal) = (self.tab, pal());
        let p = ui.painter().clone();
        p.rect(r, 0.0, pal.surface, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        let inner = r.shrink(1.0);
        let font = FontId::proportional(12.0);
        let span = (inner.width() - 12.0).max(1.0);
        let mut x = inner.left() + 6.0;
        let mut xs = Vec::new();
        for w in &self.widths[tab as usize] {
            xs.push(x);
            x += w * span;
        }
        let right_of = |c: usize| xs.get(c + 1).copied().unwrap_or(inner.right()) - 8.0;
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H));
        p.rect_filled(header, 0.0, pal.header);
        p.hline(header.x_range(), header.bottom(), Stroke::new(1.0, pal.line));
        for (i, (title, _)) in columns(tab).iter().enumerate() {
            p.text(pos2(xs[i], header.center().y), Align2::LEFT_CENTER, fit_text(&p, title, &font, right_of(i) - xs[i]), font.clone(), pal.head_text);
            if i == 0 {
                continue;
            }
            // Ziehbare Grenze: etwas breiter als die Linie, damit man sie trifft
            let line_x = xs[i] - 6.5;
            let grip = Rect::from_min_max(pos2(line_x - 4.0, header.top()), pos2(line_x + 4.0, header.bottom()));
            let resp = ui.interact(grip, ui.scope_id().with(("ssh_col", tab as usize, i)), Sense::click_and_drag());
            let active = resp.hovered() || resp.dragged();
            if active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.dragged() && resp.drag_delta().x != 0.0 {
                events.push(RowEvent::Resize(i - 1, resp.drag_delta().x / span));
            }
            if resp.drag_stopped() {
                events.push(RowEvent::ResizeDone);
            }
            if resp.double_clicked() {
                events.push(RowEvent::ResetWidths);
            }
            let stroke = if active { Stroke::new(2.0, pal.accent) } else { Stroke::new(1.0, pal.grid) };
            p.vline(line_x, header.top() + 3.0..=header.bottom() - 2.0, stroke);
        }
        let body = Rect::from_min_max(pos2(inner.left(), header.bottom() + 1.0), inner.max);
        if let Some(h) = hint {
            let g = p.layout(h, font, pal.weak, body.width() - 16.0);
            p.galley(body.min + vec2(8.0, 10.0), g, pal.weak);
            return events;
        }
        let active = self.busy.is_none();
        let known = self.known().len();
        let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical().id_salt(("ssh_rows", tab as usize)).auto_shrink([false, false]).show(&mut child, |ui| {
            for (i, line) in lines.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), if active { Sense::click() } else { Sense::hover() });
                let p = ui.painter();
                if line.selected {
                    p.rect(rect, 0.0, pal.select, Stroke::new(1.0, pal.select_border), StrokeKind::Inside);
                } else if active && resp.hovered() {
                    p.rect_filled(rect, 0.0, pal.hover);
                }
                for (c, text) in line.cells.iter().enumerate() {
                    let color = if tab == Tab::Keys && c + 1 == line.cells.len() { pal.danger } else { pal.text };
                    p.text(pos2(xs[c], rect.center().y), Align2::LEFT_CENTER, fit_text(p, text, &font, right_of(c) - xs[c]), font.clone(), color);
                }
                if resp.clicked() || resp.secondary_clicked() {
                    events.push(RowEvent::Select(i));
                }
                let name = line.cells[0].clone();
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, active, line.selected, name.clone()));
                if tab != Tab::Config {
                    resp.context_menu(|ui| {
                        let mut item = |art, text: String, e: RowEvent| {
                            if ui.add(mi(art, text)).clicked() {
                                events.push(e);
                                ui.close();
                            }
                        };
                        if tab == Tab::Keys {
                            item(Art::Copy, tr("Copy public key"), RowEvent::CopyKey(i));
                            item(Art::Add, crate::i18n::trd("Add to config"), RowEvent::ToConfig(i));
                        }
                        if tab != Tab::Hosts || i >= known || !line.cells[2].is_empty() {
                            item(Art::Certificate, tr("Copy fingerprint"), RowEvent::CopySha(i));
                        }
                    });
                }
                if !line.tip.is_empty() {
                    resp.on_hover_text(&line.tip);
                }
            }
            let rest = ui.available_height();
            if active && rest > 0.0 && ui.allocate_exact_size(vec2(ui.available_width(), rest), Sense::click()).1.clicked() {
                events.push(RowEvent::Clear);
            }
        });
        events
    }

    fn draw_bar(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        // rechts unten sitzt der Zieh-Griff des Fensters
        let area = Rect::from_min_max(r.min, r.max - vec2(8.0, 0.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::left_to_right(Align::Min).with_main_wrap(true)));
        c.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let free = self.busy.is_none() && self.dialog.is_none();
        let bottom = std::cell::Cell::new(r.top() + 26.0);
        let button = |c: &mut Ui, enabled: bool, art: Art, text: String, tip: String| {
            let b = c.add_enabled(enabled, bt(art, text).min_size(vec2(76.0, 26.0)));
            bottom.set(b.rect.bottom().max(bottom.get()));
            b.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked()
        };
        let dots = |t: &str| format!("{}...", tr(t));
        match self.tab {
            Tab::Keys => self.key_buttons(&mut c, &ctx, free, button),
            Tab::Config => {
                let block = self.selected_block.and_then(|i| self.scan.as_ref()?.config.blocks.get(i).cloned().map(|b| (i, b)));
                let ready = free && self.scan.is_some();
                if button(&mut c, ready, Art::Add, tr("New..."), tr("Create a new host entry")) {
                    self.dialog = Some(Dialog::Host(HostForm::default()));
                }
                if button(&mut c, ready && block.is_some(), Art::Edit, dots("Edit"), tr("Change host pattern, HostName, User, Port and key")) {
                    if let Some((i, b)) = &block {
                        let edit = HostEdit { patterns: b.patterns.clone(), host_name: b.host_name.clone(), user: b.user.clone(), port: b.port.clone(), identity: b.identity.first().cloned().unwrap_or_default() };
                        let orig = self.scan.as_ref().and_then(|s| config_edit::block_text(&s.config, *i)).unwrap_or_default();
                        self.dialog = Some(Dialog::Host(HostForm { index: Some(*i), orig, edit, error: None }));
                    }
                }
                if button(&mut c, ready && block.is_some(), Art::Delete, tr("Delete"), tr("Delete the host entry from the config")) {
                    self.dialog = block.map(|(i, b)| Dialog::DeleteBlock(i, b.patterns));
                }
                let exists = self.scan.as_ref().is_some_and(|s| s.config.exists);
                if button(&mut c, free && exists, Art::Page, tr("Open in Editor"), tr("Open the config in Notepad, for Match, Include and further options")) {
                    let notepad = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join("notepad.exe");
                    if let Err(e) = std::process::Command::new(notepad).arg(self.at.ssh.join("config")).spawn() {
                        self.dialog = Some(Dialog::Message(e.to_string()));
                    }
                }
            }
            Tab::Hosts | Tab::Certs => {
                let entry = self.selected_host.filter(|_| self.tab == Tab::Hosts).and_then(|l| self.known().iter().find(|k| k.line_no == l).cloned());
                let trusted = self.selected_trusted().cloned();
                let ok = free && (trusted.is_some() || entry.as_ref().is_some_and(|k| k.marker.is_none()));
                let tip = if self.tab == Tab::Certs { tr("Do not trust this certificate any more") } else { tr("Delete the entry, for example when a server has a new key") };
                if button(&mut c, ok, Art::Delete, tr("Delete"), tip) {
                    self.dialog = entry.map(Dialog::DeleteHost).or(trusted.map(Dialog::Forget));
                }
            }
        }
        if button(&mut c, free, Art::Refresh, tr("Refresh"), tr("Read the files again")) {
            self.reload(&ctx);
        }
        if let Some(b) = self.busy.as_ref().filter(|_| self.scan.is_some() && self.dialog.is_none()) {
            c.colored_label(pal().weak, b.as_str());
        }
        let used = bottom.get() - r.top();
        if (used - self.bar_h).abs() > 0.5 {
            self.bar_h = used;
            ctx.request_discard("Knopfzeile");
        }
    }

    fn key_buttons(&mut self, c: &mut Ui, ctx: &egui::Context, free: bool, button: impl Fn(&mut Ui, bool, Art, String, String) -> bool) {
        let row = self.selected_row().cloned();
        let pair = row.as_ref().is_some_and(can_edit);
        if button(c, free, Art::Add, tr("New..."), tr("Create a new key")) {
            self.ask_new();
        }
        if button(c, free, Art::Folder, tr("Folders..."), tr("Add or remove further key folders")) {
            self.dialog = Some(Dialog::Folders(None));
        }
        if button(c, free && pair, Art::Edit, format!("{}...", tr("Edit")), tr("Change name, comment and password")) {
            if let Some(r) = &row {
                self.dialog = Some(Dialog::Edit(EditForm { new_name: r.name.clone(), comment: r.comment.clone(), row: Some(r.clone()), ..Default::default() }));
            }
        }
        if button(c, free && pair, Art::Disk, tr("Save for PuTTY"), tr("As .ppk (PuTTY format 3) beside the key, with the same password")) {
            if let Some(r) = row.clone() {
                if r.encrypted == Some(true) {
                    self.dialog = Some(Dialog::Ppk(PassForm { row: Some(r), ..Default::default() }));
                } else {
                    self.start(ctx, tr("Writing..."), move |fs| apply_ops(fs, &ops::ppk_ops(fs, &r, None).map_err(edit_error_text)?));
                }
            }
        }
        let tip = match &self.puttygen {
            Some(p) => trf("Open the key in PuTTYgen (%s)", &[&p.display().to_string()]),
            None => tr("PuTTYgen was not found (PuTTY not installed and no puttygen.exe beside Fileject.exe)"),
        };
        if button(c, free && pair && self.puttygen.is_some(), Art::Key, "PuTTYgen".into(), tip) {
            if let (Some(exe), Some(key)) = (&self.puttygen, row.as_ref().and_then(|r| r.private.clone())) {
                if let Err(e) = ops::open_in_puttygen(exe, &key) {
                    self.dialog = Some(Dialog::Message(e));
                }
            }
        }
        let text = row.as_ref().and_then(|r| r.authorized.clone());
        if button(c, free && text.is_some(), Art::Copy, tr("Copy public key"), tr("Line for authorized_keys to the clipboard")) {
            ctx.copy_text(text.unwrap_or_default());
        }
        if button(c, free && row.is_some(), Art::Delete, tr("Delete"), tr("Move the key with .pub and .ppk to the recycle bin")) {
            self.dialog = row.map(Dialog::Delete);
        }
    }

    /// Formular "Neuer Schlüssel", als Ordner der von Fileject
    fn new_form(&self) -> NewForm {
        let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
        NewForm { name: "id_ed25519_".into(), comment: format!("{}@{pc}", self.at.user), folder: self.at.keys.clone(), ..Default::default() }
    }

    // ---------- Rückfragen ----------

    fn draw_dialog(&mut self, ctx: &egui::Context) {
        let choices = match &self.dialog {
            Some(Dialog::Host(f)) => key_choices(self.rows(), &self.at, &f.edit.identity),
            _ => Vec::new(),
        };
        let bin = match &self.dialog {
            Some(Dialog::Delete(r)) => ops::delete_paths(r).first().map_or(true, |p| self.fs.has_recycle_bin(p)),
            _ => true,
        };
        let folders: Vec<(PathBuf, String)> = [&self.at.keys, &self.at.ssh].into_iter().chain(&self.folders).map(|f| (f.clone(), folder_label(f, &self.at))).collect();
        let at = self.at.clone();
        let busy = self.busy.is_some();
        let Some(dialog) = &mut self.dialog else { return };
        // Ja/Nein und Meldungen wie überall im Programm
        let ask = |title: String, icon, main: String, details: Vec<String>, buttons: &[String]| style::task_dialog(ctx, "ssh_ask", &title, icon, &main, &details, buttons, buttons.len() - 1);
        let yes_no = [tr("&Yes"), tr("&No")];
        let answer = match dialog {
            Dialog::Message(text) => ask(tr("SSH Key Management"), style::TaskIcon::Info, text.clone(), Vec::new(), &["OK".to_string()]).map(|_| false),
            Dialog::DeleteBlock(_, patterns) => {
                let note = tr("Comments above it stay. The old state is kept as config.old.");
                ask(tr("Delete Host Entry"), style::TaskIcon::Question, trf("Delete \"Host %s\" with its options from the config?", &[patterns]), vec![note], &yes_no).map(|k| k == 0)
            }
            Dialog::DeleteHost(k) => {
                let note = tr("At the next connection Fileject asks again. The old state is kept as known_hosts.old.");
                ask(tr("Delete Entry"), style::TaskIcon::Question, trf("Delete %s (%s) from the known hosts?", &[&k.hosts, &k.algorithm]), vec![note], &yes_no).map(|k| k == 0)
            }
            Dialog::Forget(t) => {
                let who = if t.host.is_empty() { t.fingerprint.clone() } else { t.host.clone() };
                ask(tr("Delete Entry"), style::TaskIcon::Question, trf("Do not trust %s any more?", &[&who]), vec![tr("At the next connection Fileject asks again.")], &yes_no).map(|k| k == 0)
            }
            Dialog::Delete(r) => {
                let files: Vec<String> = ops::delete_paths(r).iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
                let mut notes = vec![format!("{}: {}", folder_label(&r.folder, &at), files.join(", "))];
                if !bin {
                    notes.push(tr("There is no recycle bin at this place, the files cannot be restored."));
                }
                if !r.sites.is_empty() {
                    notes.push(trf("These sites still use it: %s", &[&r.sites.join(", ")]));
                }
                if !r.hosts.is_empty() {
                    notes.push(trf("The config still uses it for: %s", &[&r.hosts.join(", ")]));
                }
                let main = if bin { tr("Move this key to the recycle bin?") } else { tr("Delete this key permanently?") };
                ask(tr("Delete Key"), style::TaskIcon::Warning, main, notes, &yes_no).map(|k| k == 0)
            }
            _ => {
                let form = Forms { choices: &choices, folders: &folders, at: &at, busy };
                match form.show(ctx, dialog) {
                    Some(Act::Folder(f)) => {
                        self.on_folder(ctx, f);
                        return;
                    }
                    Some(Act::Ok) => Some(true),
                    Some(Act::Cancel) => Some(false),
                    None => None,
                }
            }
        };
        match answer {
            _ if busy => {}
            Some(true) => self.confirm(ctx),
            Some(false) => self.close_dialog(),
            None => {}
        }
    }

    fn on_folder(&mut self, ctx: &egui::Context, act: FolderAct) {
        match act {
            FolderAct::Remove(i) => {
                self.remove_folder(i);
                self.reload(ctx);
            }
            FolderAct::Add => {
                if let Some(path) = rfd::FileDialog::new().set_title(tr("Select key folder")).pick_folder() {
                    let error = self.add_folder(path).err();
                    if error.is_none() {
                        self.reload(ctx);
                    }
                    self.dialog = Some(Dialog::Folders(error));
                }
            }
        }
    }

    fn close_dialog(&mut self) {
        match &mut self.dialog {
            Some(Dialog::New(f)) => {
                f.pass.zeroize();
                f.pass2.zeroize();
            }
            Some(Dialog::Edit(f)) => {
                f.old_pass.zeroize();
                f.pass.zeroize();
                f.pass2.zeroize();
            }
            Some(Dialog::Ppk(f)) => f.pass.zeroize(),
            _ => {}
        }
        self.dialog = None;
    }

    /// OK in einer Rückfrage: prüfen, dann im Hintergrund ausführen
    fn confirm(&mut self, ctx: &egui::Context) {
        let writing = || tr("Writing...");
        match &mut self.dialog {
            Some(Dialog::New(f)) => {
                f.error = new_form_error(f);
                if f.error.is_some() {
                    return;
                }
                let req = NewKey {
                    name: f.name.clone(),
                    kind: if f.rsa { KeyType::Rsa { bits: 4096 } } else { KeyType::Ed25519 },
                    comment: f.comment.clone(),
                    pass: (!f.pass.is_empty()).then(|| f.pass.clone()),
                };
                let folder = f.folder.clone();
                self.selected = Some(folder.join(&req.name));
                self.start(ctx, tr("Creating key..."), move |fs| apply_ops(fs, &ops::create_ops(fs, &folder, &req)?));
            }
            Some(Dialog::Edit(f)) => {
                f.error = edit_form_error(f);
                if f.error.is_some() {
                    return;
                }
                let Some(row) = f.row.clone() else { return };
                let edit = Edit {
                    new_name: f.new_name.clone(),
                    comment: f.comment.clone(),
                    old_pass: f.encrypted().then(|| f.old_pass.clone()),
                    pass: if f.remove {
                        PassChange::Remove
                    } else if f.pass.is_empty() {
                        PassChange::Keep
                    } else {
                        PassChange::Set(f.pass.clone())
                    },
                };
                let new = row.folder.join(&edit.new_name);
                let old = row.private.clone().filter(|_| row.name.to_lowercase() != edit.new_name.to_lowercase());
                self.selected = Some(new.clone());
                self.renaming = old.clone().map(|o| (o, new));
                let at = self.at.clone();
                self.start(ctx, writing(), move |fs| {
                    let mut o = ops::edit_ops(fs, &row, &edit).map_err(edit_error_text)?;
                    // Umbenannt: die IdentityFile-Zeilen ziehen im selben Gang mit, oder nichts ändert sich
                    if let Some(old) = &old {
                        o.extend(config_edit::rename_ops(fs, &at.ssh.join("config"), old, &edit.new_name, &at.home, &at.user)?);
                    }
                    apply_ops(fs, &o)
                });
            }
            Some(Dialog::Ppk(f)) => {
                let Some(row) = f.row.clone() else { return };
                let pass = f.pass.clone();
                self.start(ctx, writing(), move |fs| apply_ops(fs, &ops::ppk_ops(fs, &row, Some(pass.as_str())).map_err(edit_error_text)?));
            }
            Some(Dialog::Delete(r)) => {
                let paths = ops::delete_paths(r);
                self.selected = None;
                self.start(ctx, tr("Deleting..."), move |fs| {
                    fs.recycle(&paths).map_err(|left| {
                        let names: Vec<String> = left.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
                        trf("Not deleted: %s", &[&names.join(", ")])
                    })
                });
            }
            Some(Dialog::Host(f)) => {
                f.error = config_edit::edit_error(&f.edit);
                let Some(scan) = self.scan.as_ref().filter(|_| f.error.is_none()) else { return };
                if form_is_stale(&scan.config, f) {
                    f.error = Some(tr("The entry has changed in the meantime. Please cancel and select it again."));
                    return;
                }
                let (cfg, path) = (scan.config.clone(), scan.config_path.clone());
                let new_text = config_edit::apply_edit(&cfg, f.index, &f.edit);
                self.selected_block = f.index;
                self.start(ctx, writing(), move |fs| config_edit::save(fs, &path, &cfg, &new_text));
            }
            Some(Dialog::DeleteBlock(i, _)) => {
                let Some(scan) = &self.scan else { return };
                let (cfg, path) = (scan.config.clone(), scan.config_path.clone());
                let new_text = config_edit::remove_block(&cfg, *i);
                self.selected_block = None;
                self.start(ctx, writing(), move |fs| config_edit::save(fs, &path, &cfg, &new_text));
            }
            Some(Dialog::DeleteHost(k)) => {
                let (entry, path) = (k.clone(), self.at.known.clone());
                self.selected_host = None;
                self.start(ctx, writing(), move |fs| known_hosts::remove_entry(fs, &path, &entry));
            }
            Some(Dialog::Forget(t)) => {
                self.requests.push(Request::Forget(t.fingerprint.clone()));
                self.selected_trust = None;
                self.dialog = None;
            }
            _ => self.close_dialog(),
        }
    }
}

enum FolderAct {
    Add,
    Remove(usize),
}

enum Act {
    Ok,
    Cancel,
    Folder(FolderAct),
}

/// Was die Formulare zum Zeichnen brauchen
struct Forms<'a> {
    choices: &'a [(String, String)],
    folders: &'a [(PathBuf, String)],
    at: &'a Places,
    busy: bool,
}

const LABEL_W: f32 = 150.0;
const FIELD_W: f32 = 290.0;

/// Beschriftung rechtsbündig vor einem Feld
fn labeled(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(LABEL_W, 24.0), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_width(LABEL_W);
            ui.label(label);
        });
        ui.add_space(2.0);
        add(ui);
    });
}

fn field(ui: &mut Ui, label: &str, text: &mut String, password: bool) {
    labeled(ui, label, |ui| {
        ui.add(egui::TextEdit::singleline(text).id_salt(label).frame(style::field_frame()).password(password).desired_width(FIELD_W));
    });
}

fn note(ui: &mut Ui, text: String) {
    ui.add(egui::Label::new(egui::RichText::new(text).color(pal().weak)).wrap());
}

impl Forms<'_> {
    fn show(&self, ctx: &egui::Context, dialog: &mut Dialog) -> Option<Act> {
        let mut act = None;
        let (art, title) = match dialog {
            Dialog::New(_) => (Art::SshKey, tr("New SSH Key")),
            Dialog::Edit(_) => (Art::Edit, tr("Edit Key")),
            Dialog::Host(f) if f.index.is_none() => (Art::Host, tr("New Host Entry")),
            Dialog::Host(_) => (Art::Host, tr("Edit Host Entry")),
            Dialog::Folders(_) => (Art::Folder, tr("Key Folders")),
            _ => (Art::Disk, tr("Save for PuTTY")),
        };
        style::modal(egui::Id::new("ssh_form")).frame(style::dialog_frame()).show(ctx, |ui| {
            let (_, x) = style::dialog_body(ui, art, &title, true, |ui| {
                ui.set_width(LABEL_W + FIELD_W + 30.0);
                ui.spacing_mut().item_spacing.y = 7.0;
                ui.add_space(4.0);
                let (error, ok_art, ok) = match dialog {
                    Dialog::New(f) => {
                        self.new_key(ui, f);
                        (f.error.clone(), Art::Add, tr("Create"))
                    }
                    Dialog::Edit(f) => {
                        self.edit_key(ui, f);
                        (f.error.clone(), Art::Check, tr("Apply"))
                    }
                    Dialog::Host(f) => {
                        self.host(ui, f);
                        (f.error.clone(), Art::Check, if f.index.is_some() { tr("Apply") } else { tr("Create") })
                    }
                    Dialog::Folders(error) => {
                        act = self.folder_list(ui).map(Act::Folder);
                        (error.clone(), Art::Add, String::new())
                    }
                    Dialog::Ppk(f) => {
                        field(ui, &tr("Password of the key"), &mut f.pass, true);
                        (f.error.clone(), Art::Disk, tr("Save"))
                    }
                    _ => (None, Art::Check, String::new()),
                };
                if let Some(e) = error {
                    ui.add(egui::Label::new(egui::RichText::new(e).color(pal().danger)).wrap());
                } else if self.busy {
                    note(ui, tr("Please wait..."));
                }
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let size = vec2(92.0, 25.0);
                    if ok.is_empty() {
                        if ui.add(bt(Art::Exit, tr("&Close")).min_size(size)).clicked() {
                            act = Some(Act::Cancel);
                        }
                        if ui.add_enabled(!self.busy, bt(Art::Add, format!("{}...", tr("&Add"))).min_size(size)).clicked() {
                            act = Some(Act::Folder(FolderAct::Add));
                        }
                    } else {
                        if ui.add_enabled(!self.busy, bt(Art::Cancel, tr("&Cancel")).min_size(size)).clicked() {
                            act = Some(Act::Cancel);
                        }
                        if ui.add_enabled(!self.busy, bt(ok_art, ok.as_str()).min_size(size)).clicked() {
                            act = Some(Act::Ok);
                        }
                    }
                });
                if act.is_none() && !ok.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    act = Some(Act::Ok);
                }
            });
            if x || (act.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                act = Some(Act::Cancel);
            }
        });
        act
    }

    fn new_key(&self, ui: &mut Ui, f: &mut NewForm) {
        labeled(ui, &tr("Type"), |ui| {
            ui.radio_value(&mut f.rsa, false, "ED25519");
            ui.radio_value(&mut f.rsa, true, "RSA 4096");
        });
        labeled(ui, &tr("Folder"), |ui| {
            let shown = self.folders.iter().find(|(p, _)| *p == f.folder).map(|(_, l)| l.clone()).unwrap_or_else(|| f.folder.display().to_string());
            egui::ComboBox::from_id_salt("ssh_new_folder").selected_text(shown).width(FIELD_W + 8.0).show_ui(ui, |ui| {
                for (p, l) in self.folders {
                    ui.selectable_value(&mut f.folder, p.clone(), l);
                }
            });
        });
        field(ui, &tr("File Name"), &mut f.name, false);
        field(ui, &tr("Comment"), &mut f.comment, false);
        field(ui, &tr("Password (optional)"), &mut f.pass, true);
        field(ui, &tr("Repeat"), &mut f.pass2, true);
    }

    fn edit_key(&self, ui: &mut Ui, f: &mut EditForm) {
        let locked = f.encrypted();
        field(ui, &tr("File Name"), &mut f.new_name, false);
        field(ui, &tr("Comment"), &mut f.comment, false);
        if locked {
            field(ui, &tr("Old password"), &mut f.old_pass, true);
            labeled(ui, "", |ui| {
                ui.checkbox(&mut f.remove, tr("Remove password"));
            });
        }
        if !f.remove {
            field(ui, &tr("New password"), &mut f.pass, true);
            field(ui, &tr("Repeat"), &mut f.pass2, true);
            if locked {
                note(ui, tr("Leave the new password empty to keep the old one."));
            }
        }
        let Some(r) = &f.row else { return };
        if r.ppk.is_some() {
            note(ui, tr("The PuTTY file is changed along with it."));
        }
        if r.pem {
            note(ui, tr("The key is in the old PEM format and is saved in the OpenSSH format. Older programs cannot read that."));
        }
        let renamed = r.name.to_lowercase() != f.new_name.to_lowercase();
        if renamed && !r.sites.is_empty() {
            note(ui, tr("The sites in the Site Manager get the new name."));
        }
        if renamed && !r.hosts.is_empty() {
            note(ui, tr("The config gets the new name, the old state is kept as config.old. Please adjust files included with Include yourself."));
        }
        if !r.sites.is_empty() && !f.pass.is_empty() {
            note(ui, trf("Please enter the new password on the SFTP tab of these sites: %s", &[&r.sites.join(", ")]));
        }
    }

    fn host(&self, ui: &mut Ui, f: &mut HostForm) {
        field(ui, &tr("Host pattern"), &mut f.edit.patterns, false);
        field(ui, "HostName", &mut f.edit.host_name, false);
        field(ui, "User", &mut f.edit.user, false);
        field(ui, "Port", &mut f.edit.port, false);
        labeled(ui, &tr("Key"), |ui| {
            let shown = choice_label(self.choices, &self.at.ssh, &f.edit.identity);
            egui::ComboBox::from_id_salt("ssh_host_key").selected_text(shown).width(FIELD_W + 8.0).show_ui(ui, |ui| {
                for (label, value) in self.choices {
                    ui.selectable_value(&mut f.edit.identity, value.clone(), label);
                }
            });
        });
        note(ui, tr("The config belongs to ssh, Fileject itself does not use it. Other options of the entry stay, the old state is kept as config.old."));
    }

    fn folder_list(&self, ui: &mut Ui) -> Option<FolderAct> {
        let mut act = None;
        for (i, (_, label)) in self.folders.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.set_min_height(25.0);
                let w = LABEL_W + FIELD_W - 90.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 25.0), Sense::hover());
                let font = FontId::proportional(12.0);
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, fit_text(ui.painter(), label, &font, w), font, pal().text);
                if i < 2 {
                    ui.colored_label(pal().weak, tr("always included"));
                } else if ui.add_enabled(!self.busy, bt(Art::Delete, tr("Remove")).min_size(vec2(92.0, 25.0))).clicked() {
                    act = Some(FolderAct::Remove(i - 2));
                }
            });
        }
        note(ui, tr("Remove only takes the folder off the list, the files stay."));
        act
    }
}

/// Text auf `max` Pixel kürzen, mit Auslassungspunkten
fn fit_text(p: &egui::Painter, text: &str, font: &FontId, max: f32) -> String {
    let width = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), egui::Color32::BLACK).size().x;
    if width(text) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&(chars[..mid].iter().collect::<String>() + "...")) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "..."
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sshkeys::files::mem::MemFs;
    use crate::sshkeys::openssh::tests::testdata;
    use std::time::SystemTime;

    fn places() -> Places {
        Places {
            keys: r"D:\Fileject\Keys".into(),
            ssh: r"C:\Users\t\.ssh".into(),
            known: r"D:\Fileject\known_hosts".into(),
            home: r"C:\Users\t".into(),
            user: "t".into(),
            sites: vec![(r"D:\Fileject\Keys\id_web".into(), "Webserver".into())],
        }
    }

    fn view(files: &[(&str, String)]) -> SshView {
        let at = places();
        let fs = MemFs::with_dir(&at.ssh);
        fs.add_dir(&at.keys);
        fs.add_dir(at.known.parent().unwrap());
        for (name, data) in files {
            fs.put(Path::new(name), data.as_bytes(), SystemTime::UNIX_EPOCH);
        }
        SshView::new(Arc::new(fs), at, Path::new(r"X:\nirgends"), "", "")
    }

    fn pair(name: &str) -> [(String, String); 2] {
        [(name.to_string(), testdata("wegwerf")), (format!("{name}.pub"), testdata("wegwerf.pub"))]
    }

    fn with_key() -> SshView {
        let [a, b] = pair(r"D:\Fileject\Keys\id_web");
        let line = testdata("wegwerf.pub").split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        view(&[(&a.0, a.1), (&b.0, b.1), (r"C:\Users\t\.ssh\config", "Host web\n  IdentityFile D:/Fileject/Keys/id_web\n".into()), (r"D:\Fileject\known_hosts", format!("web {line}\n"))])
    }

    /// Bilder zeichnen, bis kein Auftrag mehr läuft
    fn settle(v: &mut SshView) {
        let ctx = egui::Context::default();
        style::apply_fonts(&ctx, 0);
        for _ in 0..400 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                v.show(ui.ctx());
            });
            out.textures_delta.clear();
            if v.scan.is_some() && v.busy.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("wird nicht fertig: {:?}", v.busy);
    }

    #[test]
    fn every_tab_and_form_draws_and_lists_its_rows() {
        let mut v = with_key();
        v.set_trusted(vec![Trusted { host: "alt.lan".into(), fingerprint: "SHA256:abc".into() }, Trusted { host: "ftps.lan".into(), fingerprint: "AA:BB".into() }]);
        settle(&mut v);
        assert_eq!(v.trust_count(), 2);
        for (tab, rows) in [(Tab::Keys, 1), (Tab::Config, 1), (Tab::Hosts, 2), (Tab::Certs, 1)] {
            v.show_tab(tab);
            assert_eq!(v.lines().len(), rows, "{tab:?}");
            assert!(v.lines().iter().all(|l| l.cells.len() == columns(tab).len()), "{tab:?}: Zellen und Spalten");
            settle(&mut v);
        }
        let row = v.rows()[0].clone();
        assert_eq!(used_by(&row), "Webserver, web");
        let host = v.known()[0].clone();
        for d in [Dialog::New(v.new_form()), Dialog::Folders(Some("x".into())), Dialog::Host(HostForm::default()), Dialog::Edit(EditForm { row: Some(row.clone()), ..Default::default() }), Dialog::Ppk(PassForm::default()), Dialog::Delete(row), Dialog::DeleteHost(host), Dialog::DeleteBlock(0, "web".into()), Dialog::Message("x".into())] {
            v.dialog = Some(d);
            settle(&mut v);
            assert!(!v.idle(), "bleibt offen, bis jemand antwortet");
        }
    }

    #[test]
    fn new_keys_go_to_the_own_folder() {
        let mut v = view(&[]);
        settle(&mut v);
        let mut f = v.new_form();
        assert_eq!(f.folder, places().keys);
        f.name = "id_neu".into();
        v.dialog = Some(Dialog::New(f));
        v.confirm(&egui::Context::default());
        settle(&mut v);
        assert!(v.idle());
        assert!(v.fs.exists(&places().keys.join("id_neu")) && v.fs.exists(&places().keys.join("id_neu.pub")));
        assert_eq!(v.selected_row().map(|r| r.name.as_str()), Some("id_neu"));
    }

    #[test]
    fn reading_again_keeps_an_open_form_and_the_button_row_stays_flat() {
        let mut v = with_key();
        v.ask_new();
        settle(&mut v);
        assert!(!v.idle(), "das erste Lesen schließt das Formular nicht");
        v.dialog = None;
        for _ in 0..5 {
            settle(&mut v);
        }
        assert!(v.bar_h < 60.0, "{}", v.bar_h);
        v.set_trusted(Vec::new());
        v.ask_new();
        settle(&mut v);
        assert!(!v.idle(), "eine neue Verbindung im Hintergrund auch nicht");
    }

    #[test]
    fn renaming_tells_the_sites_only_after_success() {
        let mut v = with_key();
        settle(&mut v);
        let row = v.rows()[0].clone();
        let form = |name: &str| Dialog::Edit(EditForm { row: Some(row.clone()), new_name: name.into(), ..Default::default() });
        v.dialog = Some(form("id_web"));
        v.confirm(&egui::Context::default());
        settle(&mut v);
        assert_eq!(v.take_requests(), [], "gleicher Name");
        v.dialog = Some(form("id_neu"));
        v.confirm(&egui::Context::default());
        assert_eq!(v.take_requests(), []);
        settle(&mut v);
        assert_eq!(v.take_requests(), [Request::Renamed(r"D:\Fileject\Keys\id_web".into(), r"D:\Fileject\Keys\id_neu".into())]);
        let config = v.fs.read_head(&places().ssh.join("config"), 1000).unwrap();
        assert!(String::from_utf8(config).unwrap().contains("Keys/id_neu"));
    }

    #[test]
    fn key_file_of_a_site_follows_the_rename() {
        let (old, new) = (Path::new(r"D:\K\id_a"), Path::new(r"D:\K\id_b"));
        assert_eq!(renamed_key_file("d:/k/ID_A", old, new).as_deref(), Some(r"D:\K\id_b"));
        assert_eq!(renamed_key_file(r"D:\K\id_a.ppk", old, new).as_deref(), Some(r"D:\K\id_b.ppk"));
        assert_eq!(renamed_key_file(r"D:\K\id_ab", old, new), None);
        assert_eq!(renamed_key_file("", old, new), None);
    }

    #[test]
    fn known_host_and_old_fingerprint_can_be_removed() {
        let mut v = with_key();
        v.set_trusted(vec![Trusted { host: "alt.lan".into(), fingerprint: "SHA256:abc".into() }]);
        v.show_tab(Tab::Hosts);
        settle(&mut v);
        let ctx = egui::Context::default();
        v.on_row(&ctx, RowEvent::Select(1));
        assert_eq!((v.selected_host, v.selected_trusted().map(|t| t.host.as_str())), (None, Some("alt.lan")));
        v.dialog = v.selected_trusted().cloned().map(Dialog::Forget);
        v.confirm(&ctx);
        assert_eq!(v.take_requests(), [Request::Forget("SHA256:abc".into())]);
        v.on_row(&ctx, RowEvent::Select(0));
        assert_eq!((v.selected_host, v.selected_trust.as_deref()), (Some(0), None));
        v.dialog = Some(Dialog::DeleteHost(v.known()[0].clone()));
        v.confirm(&ctx);
        settle(&mut v);
        assert!(v.known().is_empty());
    }

    #[test]
    fn folders_are_added_once_and_saved() {
        let mut v = view(&[]);
        assert!(v.add_folder("c:/users/t/.ssh/".into()).is_err());
        assert!(v.add_folder(r"d:\fileject\keys".into()).is_err());
        v.add_folder(r"E:\Keys".into()).unwrap();
        assert!(v.add_folder(r"e:\keys\".into()).is_err());
        v.remove_folder(0);
        assert_eq!(v.take_requests(), [Request::SaveFolders(vec![r"E:\Keys".into()]), Request::SaveFolders(vec![])]);
    }

    #[test]
    fn widths_survive_saving_and_reject_nonsense() {
        let mut w = default_widths();
        drag_column(&mut w[0], 0, 0.05);
        let back = read_widths(&widths_text(&w)).unwrap();
        assert!((back[0][0] - 0.18).abs() < 0.001);
        for bad in ["", "1;2;3;4", "0.5,0.5;x;;"] {
            assert!(read_widths(bad).is_none(), "{bad}");
        }
        drag_column(&mut w[1], 0, -5.0);
        assert!((w[1][0] - MIN_COL).abs() < 0.0001);
    }

    #[test]
    fn forms_refuse_bad_input() {
        let f = NewForm { name: "id_a".into(), pass: Zeroizing::new("a".into()), pass2: Zeroizing::new("b".into()), ..Default::default() };
        assert_eq!(new_form_error(&f), Some(mismatch()));
        assert!(new_form_error(&NewForm::default()).is_some(), "Name fehlt");
        assert_eq!(host_suggestion("id_ed25519_web"), "web");
        assert_eq!(host_suggestion("id_ed25519"), "id_ed25519");
    }
}

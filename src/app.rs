//! The main window: two browsers (each local or remote), the queue, the status window.
//! Zwei Dateilisten nebeneinander, darunter Warteschlange und Statusfenster.

use crate::data::{Paths, Settings};
use crate::dialogs::{Dialog, InputKind};
use crate::files::{self, FileEntry};
use crate::i18n::{self, colon, tr, trd, trf};
use crate::iconui::{check_item, choice, mi, sub, Art};
use crate::icons::{self, Icon};
use crate::keys::Cmd as KCmd;
use crate::remote::{self, Cmd, ConnectSpec, Direction, Event, Job, LogKind, SessionHandle, TransferPrefs};
use crate::sites::{Site, SiteStore};
use egui::{pos2, vec2, Align2, Color32, FontId, Key, Rect, Sense, Stroke, StrokeKind};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

pub const HEADER_H: f32 = 23.0;

/// Auswahlrechteck: Start in Listen-Koordinaten (y ab Oberkante der ersten Zeile, damit es beim
/// Rollen stimmt), x auf dem Bildschirm, und die Auswahl davor (mit Strg bleibt sie).
#[derive(Clone, Debug)]
pub struct Lasso {
    start_y: f32,
    start_x: f32,
    base: BTreeSet<usize>,
}
/// Remote-Einträge, die man in den Explorer zieht, werden beim Loslassen geladen und
/// Fileject wartet so lange; darüber bitte die Warteschlange.
const DRAG_OUT_LIMIT: u64 = 100 * 1024 * 1024;
/// So oft sieht das laufende Programm nach, ob eine Update-Prüfung fällig ist.
const UPDATE_LOOK: std::time::Duration = std::time::Duration::from_secs(3600);
pub const TOOLBAR_H: f32 = 38.0;
pub const PATHBAR_H: f32 = 37.0;
pub const PANE_STATUS_H: f32 = 37.0;
/// Serverleiste unter der Pfadleiste.
pub const SITEBAR_H: f32 = 22.0;
/// Reiter im Design "Modern", über den Seiten und über Warteschlange und Protokoll.
const TAB_H: f32 = 28.0;

/// Reiter über einem unteren Bereich ("Modern"); gibt den Platz darunter zurück.
fn area_tab(ui: &egui::Ui, rect: Rect, art: Art, title: &str) -> Rect {
    let t = crate::style::tokens();
    let p = ui.painter_at(rect);
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), TAB_H - 2.0));
    crate::style::bar(&p, bar, t.strip);
    frameject::look::tab(&p, bar, art, title, "", FontId::proportional(12.0), false, t);
    Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RStatus {
    Idle,
    Connecting,
    Connected,
}

pub struct RemoteState {
    pub handle: Option<SessionHandle>,
    pub site: Site,
    pub status: RStatus,
    pub busy: bool,
    pub raw: String,
    /// Serverantworten während des Verbindens (Login-Meldungen als Fenster).
    pub login: Vec<String>,
}

pub struct Pane {
    /// Stable id (0 or 1); queue items point at panes by id, so swapping keeps them right.
    pub id: u8,
    pub remote: Option<RemoteState>,
    pub path: String,
    pub path_edit: String,
    pub entries: Vec<FileEntry>,
    pub sel: BTreeSet<usize>,
    pub focus: usize,
    pub anchor: usize,
    pub sort_col: usize,
    pub sort_asc: bool,
    pub widths: Vec<f32>,
    pub history: Vec<String>,
    pub list_rect: Rect,
    /// Zeile unter der Maus, während gezogen wird (Ablegen auf einen Ordner).
    pub drop_row: Option<usize>,
    /// Auswahlrechteck wie im Explorer, solange die Maustaste gedrückt ist
    pub lasso: Option<Lasso>,
    /// Neue Rollposition der Liste (Lasso am Rand)
    pub scroll_offset: Option<f32>,
    pub scroll_to: Option<usize>,
    pub error: Option<String>,
    pub dirs_top: bool,
    /// Ansicht > Linker/Rechter Baum.
    pub show_tree: bool,
    /// Aufgeklappte Ordner im Baum.
    pub tree_open: std::collections::BTreeSet<String>,
    /// Unterordner lokaler Ordner, einmal gelesen.
    pub tree_kids: std::cell::RefCell<std::collections::HashMap<String, Vec<String>>>,
    /// Pfad, zu dem der Baum zuletzt aufgeklappt wurde.
    pub tree_for: String,
    /// Nach einem Ordnerwechsel einmal zum aktuellen Ordner scrollen.
    pub tree_scroll: bool,
    /// Verlinkte Ordner zusammen mit den Ordnern sortieren (sonst eigene Gruppe).
    pub links_with_dirs: bool,
    /// Neuer Inhalt: Spalten bei "Spalten automatisch" neu anpassen.
    pub autosize: bool,
    /// Per Haus-Knopf zum Remote Browser gemacht: bleibt nach dem Trennen remote.
    pub pinned_remote: bool,
    /// Lokaler Ordner vor dem Umschalten auf remote, für den Weg zurück.
    pub last_local: String,
    /// Getippte Buchstaben zum Springen ([`type_find`]) und wann zuletzt getippt wurde.
    pub find_buf: String,
    pub find_time: f64,
}

impl Pane {
    fn new(id: u8, remote: bool) -> Pane {
        Pane {
            id,
            remote: remote.then(|| RemoteState {
                handle: None,
                site: Site::default(),
                status: RStatus::Idle,
                busy: false,
                raw: String::new(),
                login: Vec::new(),
            }),
            path: String::new(),
            path_edit: String::new(),
            entries: Vec::new(),
            sel: BTreeSet::new(),
            focus: 0,
            anchor: 0,
            sort_col: 0,
            sort_asc: true,
            widths: Vec::new(),
            history: Vec::new(),
            list_rect: Rect::NOTHING,
            drop_row: None,
            lasso: None,
            scroll_offset: None,
            scroll_to: None,
            find_buf: String::new(),
            find_time: 0.0,
            error: None,
            dirs_top: true,
            links_with_dirs: true,
            show_tree: false,
            tree_open: Default::default(),
            tree_kids: Default::default(),
            tree_for: String::new(),
            tree_scroll: true,
            autosize: true,
            pinned_remote: false,
            last_local: String::new(),
        }
    }

    /// Text der Serverleiste unter dem Pfad: (fett, grau). Verbunden: Seitenname und
    /// Benutzer@Host:Port mit Protokoll; lokal: "Lokaler Browser" und der Rechnername.
    pub fn site_line(&self, computer: &str) -> (String, String) {
        use crate::sites::ConnType;
        let Some(r) = self.remote.as_ref() else {
            return (tr("Local Browser"), computer.to_string());
        };
        match r.status {
            RStatus::Idle => (tr("Not connected"), String::new()),
            RStatus::Connecting => (r.site.display_path(), tr("Connecting...")),
            RStatus::Connected => {
                let s = &r.site;
                let proto = match s.conn_type() {
                    ConnType::Ftp => "FTP",
                    ConnType::FtpImplicit => "FTPS",
                    ConnType::FtpAuthSsl | ConnType::FtpAuthTls => "FTPES",
                    ConnType::Sftp => "SFTP",
                    ConnType::WebDav => "WebDAV",
                    ConnType::WebDavs => "WebDAVS",
                };
                let who = if s.user.is_empty() || s.login_type == 0 { String::new() } else { format!("{}@", s.user) };
                (s.display_path(), format!("{who}{}:{} ({proto})", s.host, s.port))
            }
        }
    }

    /// Haus-Knopf: aus dem lokalen Browser wird ein (noch nicht verbundener) Remote Browser.
    pub fn to_remote(&mut self) {
        if self.is_remote() {
            return;
        }
        self.last_local = std::mem::take(&mut self.path);
        self.remote = Some(RemoteState { handle: None, site: Site::default(), status: RStatus::Idle, busy: false, raw: String::new(), login: Vec::new() });
        self.pinned_remote = true;
        self.widths = vec![276.0, 69.0, 109.0, 59.0, 60.0, 69.0];
        self.entries.clear();
        self.sel.clear();
        self.path_edit.clear();
        self.history.clear();
        self.focus = 0;
        self.error = None;
    }

    /// Kugel-Knopf: zurück zum lokalen Browser im vorherigen Ordner. Trennen und Neuladen
    /// macht der Aufrufer.
    pub fn to_local(&mut self) {
        self.remote = None;
        self.pinned_remote = false;
        self.widths = vec![448.0, 71.0, 125.0];
        self.path = if self.last_local.is_empty() { files::documents_dir().to_string_lossy().into_owned() } else { std::mem::take(&mut self.last_local) };
        self.entries.clear();
        self.sel.clear();
        self.history.clear();
        self.focus = 0;
        self.error = None;
    }

    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    pub fn connected(&self) -> bool {
        self.remote.as_ref().map(|r| r.status == RStatus::Connected).unwrap_or(false)
    }

    /// Per FTP verbunden, nur dort gibt es SITE-Befehle.
    /// Verbindungsart, wenn remote.
    pub fn conn_type(&self) -> Option<crate::sites::ConnType> {
        self.remote.as_ref().map(|r| r.site.conn_type())
    }

    pub fn ftp_connected(&self) -> bool {
        self.connected() && self.remote.as_ref().is_some_and(|r| r.site.conn_type().is_ftp())
    }

    /// Lässt sich hier eine Shell in PuTTY öffnen? Bei SFTP, mit `telnet` auch bei FTP.
    fn shell_ok(&self, telnet: bool) -> bool {
        self.connected() && self.remote.as_ref().is_some_and(|r| r.site.conn_type() == crate::sites::ConnType::Sftp || (telnet && r.site.conn_type().is_ftp()))
    }

    pub fn usable(&self) -> bool {
        !self.is_remote() || self.connected()
    }

    pub fn session(&self) -> Option<&SessionHandle> {
        self.remote.as_ref().and_then(|r| r.handle.as_ref())
    }

    pub fn send(&self, c: Cmd) {
        if let Some(h) = self.session() {
            let _ = h.tx.send(c);
        }
    }

    pub fn title(&self) -> String {
        if self.is_remote() { tr("Remote Browser") } else { tr("Local Browser") }
    }

    /// The parent row exists unless we are at the top ("My Computer" / remote "/").
    pub fn has_parent(&self) -> bool {
        if self.is_remote() {
            self.connected() && self.path != "/"
        } else {
            !self.path.is_empty()
        }
    }

    pub fn row_count(&self) -> usize {
        self.entries.len() + usize::from(self.has_parent())
    }

    /// Entry index for a row, None for the parent row.
    pub fn entry_of(&self, row: usize) -> Option<usize> {
        if self.has_parent() {
            row.checked_sub(1)
        } else {
            Some(row)
        }
    }

    /// Ziel, wenn die Auswahl in derselben Liste auf Zeile `row` fallen gelassen wird: ein
    /// Ordner, der nicht selbst mitgezogen wird, oder "Übergeordnetes Verzeichnis" (voller Pfad).
    pub fn drop_move_target(&self, row: usize) -> Option<String> {
        if row >= self.row_count() {
            return None;
        }
        match self.entry_of(row) {
            None if self.is_remote() => (self.path != "/").then(|| crate::remote::remote_parent(&self.path)),
            None => Path::new(&self.path).parent().map(|p| p.to_string_lossy().into_owned()),
            Some(idx) => {
                let e = self.entries.get(idx)?;
                (e.is_dir && !e.is_drive && !self.sel.contains(&row)).then(|| e.name.clone())
            }
        }
    }

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        self.sel
            .iter()
            .filter_map(|&r| self.entry_of(r))
            .filter_map(|i| self.entries.get(i).cloned())
            .collect()
    }

    /// Text für die Zwischenablage: Namen oder volle Pfade der Auswahl, ohne Auswahl der Ordner.
    pub fn clipboard_text(&self, full: bool) -> String {
        let names: Vec<String> = self.selected_entries().into_iter().map(|e| e.name).collect();
        if names.is_empty() {
            return self.path.clone();
        }
        let sep = if self.is_remote() { "/" } else { "\\" };
        let base = self.path.trim_end_matches(sep);
        names
            .into_iter()
            .map(|n| if full { format!("{base}{sep}{n}") } else { n })
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    pub fn set_sort(&mut self, col: usize, asc: bool) {
        self.sort_col = col;
        self.sort_asc = asc;
        self.sort();
    }

    pub fn sort(&mut self) {
        let col = self.sort_col;
        let asc = self.sort_asc;
        let dirs_top = self.dirs_top;
        let lwd = self.links_with_dirs;
        self.entries.sort_by(|a, b| {
            let dirs = sort_group(a, lwd).cmp(&sort_group(b, lwd));
            if dirs_top && dirs != std::cmp::Ordering::Equal {
                return dirs;
            }
            let o = match col {
                1 => a.size.cmp(&b.size),
                2 => a.modified.cmp(&b.modified),
                3 => a.owner.cmp(&b.owner),
                4 => a.group.cmp(&b.group),
                5 => a.attrib.cmp(&b.attrib),
                _ => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            if asc { o } else { o.reverse() }
        });
    }

    pub fn set_entries(&mut self, entries: Vec<FileEntry>, keep_sel: bool) {
        self.autosize = true;
        let previous: Vec<String> = if keep_sel { self.selected_entries().into_iter().map(|e| e.name).collect() } else { Vec::new() };
        self.entries = entries;
        self.sort();
        self.sel.clear();
        if !previous.is_empty() {
            let base = usize::from(self.has_parent());
            for (i, e) in self.entries.iter().enumerate() {
                if previous.contains(&e.name) {
                    self.sel.insert(i + base);
                }
            }
        }
        if self.sel.is_empty() && self.row_count() > 0 {
            self.sel.insert(0);
            self.focus = 0;
        }
        self.focus = self.focus.min(self.row_count().saturating_sub(1));
    }

    pub fn summary(&self) -> String {
        if self.is_remote() && !self.connected() {
            return match self.remote.as_ref().map(|r| r.status) {
                Some(RStatus::Connecting) => tr("Connecting..."),
                _ => tr("Not connected"),
            };
        }
        let files = self.entries.iter().filter(|e| !e.is_dir).count();
        let dirs = self.entries.iter().filter(|e| e.is_dir).count();
        let bytes: u64 = self.entries.iter().map(|e| e.size).sum();
        let f = if files == 1 { trf("%s File", &[&files.to_string()]) } else { trf("%s Files", &[&files.to_string()]) };
        let d = if dirs == 1 { trf("%s Folder", &[&dirs.to_string()]) } else { trf("%s Folders", &[&dirs.to_string()]) };
        let t = trf("%s Total", &[&(files + dirs).to_string()]);
        let mut s = format!("{f}, {d}, {t} ({}", files::size_total(bytes));
        if !self.is_remote() && !self.path.is_empty() {
            if let Some(free) = files::free_space(Path::new(&self.path)) {
                s.push_str(" / ");
                s.push_str(&trf("%s Free", &[&files::size_total(free)]));
            }
        }
        s.push(')');
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QStatus {
    Pending,
    Active,
    Failed,
}

#[derive(Clone, Debug)]
pub enum QKind {
    Download,
    Upload,
    Fxp,
    /// Kontextmenü > In Warteschlange aufnehmen: Löschen, Umbenennen, Verschieben, CHMOD, Rohbefehl.
    Op(remote::QueueOp),
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub id: u64,
    pub kind: QKind,
    pub name: String,
    pub src_pane: u8,
    pub dst_pane: u8,
    /// Full source path (local path or remote path).
    pub src: String,
    /// Full target path.
    pub dst: String,
    pub size: u64,
    pub is_dir: bool,
    pub status: QStatus,
    pub remark: String,
    /// Seite der Quelle bzw. des Ziels (Seitenverwaltungs-Pfad), leer für lokal. Damit kann
    /// eine geladene Warteschlange die Verbindung selbst wieder aufbauen.
    pub src_site: String,
    pub dst_site: String,
}

pub struct Progress {
    pub id: u64,
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub started: Instant,
    pub first_done: u64,
}

pub struct LogLine {
    pub kind: LogKind,
    pub text: String,
    pub bold: bool,
    pub link: bool,
    /// The start-up banner stays black.
    pub plain: bool,
    /// Zeile vom Server der rechten Seite (Farbe "Antwort des rechten Servers").
    pub right: bool,
}

pub enum Action {
    Activate(usize),
    OpenRow(usize, usize),
    /// Enter key on a row (Preferences > Commands > Enter Key).
    EnterRow(usize, usize),
    DeleteNow(usize, Vec<FileEntry>),
    QueueClearNow,
    QueueRemoveNow(Vec<u64>),
    ExitNow,
    Up(usize),
    Refresh(usize),
    GoPath(usize, String),
    Home(usize),
    Transfer(usize, bool),
    Delete(usize),
    Rename(usize),
    /// Geänderte, beobachtete Datei jetzt hochladen (Seite, Remote-Pfad).
    EditUpload(u8, String),
    /// Datei nicht mehr beobachten.
    EditStop(u8, String),
    /// Werkzeuge > Bearbeitungsverlauf: Eintrag "Seite\tPfad" wieder öffnen.
    EditReopen(String),
    /// Werkzeuge > Bearbeitungsverlauf > Verlauf löschen.
    EditHistoryClear,
    SiteHistoryClear,
    /// Ansicht > Sprache > Übersetzen: eigene Übersetzung im internen Editor.
    Translate,
    /// Ansicht > Sprache > Sprachdatei installieren.
    InstallLanguage,
    /// PuTTY mit den Antworten auf die !?-Abfragen starten.
    PuttyWith(usize, Vec<String>),
    /// Hilfe > Kurzanleitung (F1)
    Guide,
    /// Hilfe > Nach Updates suchen, mit den gespeicherten Einstellungen
    UpdateCheck,
    /// Einstellungen > LiveUpdate > Jetzt prüfen, mit den Werten im offenen Dialog
    UpdateCheckWith(crate::liveupdate::Cfg),
    /// Update eingesetzt: neu starten oder dem MSI Platz machen
    UpdateFinish,
    /// Kontextmenü > Erweiterte Übertragung > Übertragen als (false) / In Warteschlange als (true).
    TransferAs(usize, bool),
    /// Kontextmenü > Erweiterte Übertragung > Bearbeiten und Hochladen.
    EditAndUpload(usize),
    /// Kontextmenü > In Warteschlange aufnehmen: 0 Löschen, 1 Umbenennen, 2 Verschieben,
    /// 3 CHMOD, 4 Rohbefehl (fragt bei Bedarf erst nach).
    QueueOp(usize, u8),
    /// Eigener Befehl (Seite, Gruppe, Befehl); `%p` fragt vorher nach.
    RunUserCmd(usize, crate::commands::CmdRef),
    /// Eigener Befehl mit dem abgefragten Wert.
    RunUserCmdWith(usize, crate::commands::CmdRef, Vec<String>),
    /// Werkzeuge > Markierte Liste.
    MarkToggle(usize),
    MarkSelect(usize),
    MarkClear,
    MarkImport,
    MarkExport,
    /// Ansicht > Linker/Rechter Baum bzw. Knopf in der Pfadleiste.
    ToggleTree(usize),
    /// Kontextmenü > Verschieben (Strg+M): Zielordner abfragen.
    Move(usize),
    /// Verschieben ausführen: Seite, Namen, Zielordner.
    MoveNow(usize, Vec<String>, String),
    Mkdir(usize),
    Chmod(usize),
    OpenExternal(usize, bool),
    /// Open with the default file viewer (Preferences > View and Edit File).
    ViewFile(usize),
    Explorer(usize),
    Connect(usize, Site),
    Disconnect(usize),
    Abort,
    QueueStart,
    QueueStopAfter,
    QueueClear,
    QueueRemove(Vec<u64>),
    QueueMove(Vec<u64>, i32),
    Open(Dialog),
    Sort(usize, usize),
    /// Kontextmenü > Sortieren nach: Spalte und Richtung fest.
    SortBy(usize, usize, bool),
    CopyPath(usize),
    /// Kontextmenü > Kopieren: Namen (false) oder volle Pfade (true) der Auswahl.
    CopyText(usize, bool),
    NewFile(usize),
    /// Befehle > glFTPd: ohne Pflichtargument senden, sonst den Raw-Dialog vorbelegen.
    SwapPanes,
    InvertSel(usize),
    SelectAll(usize),
    CompareFolders,
    /// Sitzung von Pane `i` (oder der anderen, wenn nur sie per SFTP verbunden ist) in PuTTY.
    Putty(usize),
    /// PuTTY ohne Rückfrage (nach "Separate Shell-Sitzung öffnen").
    PuttyNow(usize),
    /// Aktion nach der Warteschlange (Trennen, Beenden, Ausschalten) jetzt ausführen.
    QueueCompleteNow,
    /// Gesicherte Warteschlange löschen (Startdialog "Warteschlange wiederherstellen").
    DeleteRestoreFile,
    ToggleSyncBrowse,
    /// Haus/Kugel: Seite zwischen lokalem und Remote Browser umschalten.
    ToggleBrowser(usize),
    CopyUrl(usize),
    MinimizeTray,
    NewSession,
    Exit,
}

pub struct App {
    pub paths: Paths,
    pub settings: Settings,
    pub sites: SiteStore,
    pub panes: [Pane; 2],
    pub active: usize,
    pub queue: Vec<QueueItem>,
    pub queue_sel: BTreeSet<u64>,
    pub queue_running: bool,
    pub stop_after_current: bool,
    pub next_id: u64,
    pub progress: Option<Progress>,
    pub log: Vec<LogLine>,
    pub dialogs: Vec<Dialog>,
    pub show_status: bool,
    pub show_queue: bool,
    /// Ansicht > Grafik.
    pub show_graph: bool,
    pub graph: crate::graph::Samples,
    /// Stand des Fortschritts im letzten Bild (Auftrag, Bytes) für die Grafik.
    pub graph_last: (u64, u64),
    pub show_rawline: bool,
    /// Statusfenster zeigt nur Fehler und Übertragungsergebnisse.
    pub log_err_only: bool,
    /// Windows-Dateisymbole je Schlüssel (Endung, "Ordner" oder Pfad); None = Shell hat keins.
    pub shell_icons: std::cell::RefCell<std::collections::HashMap<String, Option<egui::TextureHandle>>>,
    pub raw_input: String,
    pub sync_browse: bool,
    pub find_text: String,
    /// Werkzeuge > Zwischenablage: Überwachen, Auto Übertragung; letzter gesehener Stand und
    /// die Datei, die nach dem Verbinden übertragen werden soll (Seite, Name).
    pub clip_mon: bool,
    pub clip_auto: bool,
    pub clip_seq: u32,
    pub clip_pending: Option<(usize, String)>,
    /// Antwort "für alle" aus der Rückfrage "Datei existiert", bis die Warteschlange fertig ist.
    pub exists_all: Option<crate::exists::Act>,
    /// PuTTY öffnen, sobald die erste Liste da ist (Startordner steht dann fest).
    pub putty_after_connect: Option<usize>,
    /// Sicherheit: verschlüsselte Seiten, solange das Kennwort fehlt (nie speichern!).
    pub sites_locked: Option<Vec<u8>>,
    /// Kennwort der Seitenverwaltung; mit ihm wird beim Speichern verschlüsselt.
    pub site_pass: Option<String>,
    /// Warteschlange > Planen um: Start, Aktion bei Abschluss, optional Ende mit Aktion.
    pub sched: Option<(chrono::NaiveDateTime, u8, Option<(chrono::NaiveDateTime, u8)>)>,
    /// Befehle > eigene Befehle (commands.json im Datenordner).
    pub user_cmds: Vec<crate::commands::CmdGroup>,
    /// Werkzeuge > Markierte Liste (MarkedList.txt im Datenordner).
    pub marked: crate::marked::Marked,
    pub trusted: Vec<String>,
    /// "Einmal annehmen": (Host, Fingerabdruck), gilt bis zum Programmende nur für diesen Host.
    pub trusted_once: Vec<(String, String)>,
    /// Hostschlüssel zu alten Fingerabdrücken, kommen beim Verbinden herein ([`App::take_learned`]).
    pub learned: std::sync::Arc<std::sync::Mutex<Vec<crate::sshkeys::known_hosts::HostKey>>>,
    /// Zugeklappte Ordner der Seitenverwaltung (leerer Pfad = "Fileject Sites").
    pub site_collapsed: std::collections::HashSet<Vec<String>>,
    /// Laufende Site-to-Site-Übertragungen über diesen Rechner (indirekt).
    relays: crate::relay::Relays,
    pub idle_since: Instant,
    pub drag_from: Option<usize>,
    pub lang_choices: Vec<i18n::LangChoice>,
    pub screenshot: Option<ScreenshotState>,
    pub frame: u64,
    /// Hauptfenster, 0 ohne Fenster (Tests)
    pub hwnd: isize,
    pub title_bar: frameject::titlebar::TitleBar,
    pub about: frameject::about::About,
    /// Gewähltes Aussehen (Ansicht > Themes)
    pub look: frameject::theme::Choice,
    pub fonts_ok: bool,
    pub pending_fxp: Vec<(u64, u64)>,
    pub on_complete: u8,
    pub bottom_split: f32,
    /// Anteil der linken (oder oberen) Dateiseite am Hauptbereich; wächst mit dem Fenster mit.
    pub pane_share: f32,
    /// Anteil von Warteschlange und Protokoll an der Fensterhöhe.
    pub bottom_share: f32,
    /// Normale Lage des Hauptfensters, wird beim Beenden unter [window] gespeichert.
    pub log_offset: f32,
    pub log_scroll_to: Option<f32>,
    /// Retries already made per queue item.
    pub retries: std::collections::HashMap<u64, u32>,
    pub exit_confirmed: bool,
    /// Sicherung, die nach dem letzten Speichern beim Beenden eingespielt wird (dann Neustart).
    pub restore_on_exit: Option<(std::path::PathBuf, Vec<usize>)>,
    pub queue_sig: (usize, u64),
    pub reset_retry_done: bool,
    pub caption: String,
    /// Tastenbelegung aus [Keys] der INI.
    pub keymap: crate::keys::Keymap,
    /// Remote-Dateien, die gerade lokal angesehen oder bearbeitet werden.
    pub edits: Vec<RemoteEdit>,
    /// Kopien in Cache\<host>_<port>, die dieser Lauf angelegt hat; gehen beim Beenden der
    /// Bearbeitung bzw. des Programms wieder weg.
    pub cache_made: Vec<PathBuf>,
    pub edits_checked: Instant,
    /// Seiten, zu denen die Warteschlange in diesem Lauf schon selbst verbunden hat.
    pub auto_connected: BTreeSet<String>,
    /// Ident-Dienst (Einstellungen > Ident), läuft dauerhaft oder nur beim Verbinden.
    pub identd: Option<crate::ident::Identd>,
    /// Seiten, die gerade verbinden (für "nur beim Verbinden").
    pub ident_waiting: [bool; 2],
    /// Beginn dieser Programmsitzung (Ordner je Sitzung).
    pub started_at: chrono::DateTime<chrono::Local>,
    /// Automatische Update-Prüfung im Hintergrund (Fenster nur, wenn es etwas Neues gibt)
    pub bg_update: Option<crate::liveupdate::Shared>,
    /// Wann im laufenden Programm wieder nachgesehen wird, ob eine Prüfung fällig ist; None = nie.
    update_next: Option<Instant>,
    /// Zähler je Art (Upload, Download, Site-to-Site) für die Zusammenfassung.
    pub tally: [crate::logs::Tally; 3],
}

/// Wie eine Remote-Datei lokal geöffnet wird.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenMode {
    /// Betrachter aus Einstellungen > Datei anzeigen, ohne Rückupload.
    View,
    /// Standardprogramm von Windows, Änderungen gehen zurück.
    Open,
    /// Editor aus den Einstellungen, Änderungen gehen zurück.
    Edit,
}

pub struct RemoteEdit {
    pub pane_id: u8,
    pub site: String,
    pub remote: String,
    pub local: PathBuf,
    pub mode: OpenMode,
    /// Job, der gerade für diese Datei läuft (Download oder Rückupload).
    pub job: Option<u64>,
    pub downloaded: bool,
    pub mtime: Option<std::time::SystemTime>,
    /// Dateistand nach dem letzten erfolgreichen Download oder Upload; weicht die Kopie davon
    /// ab, liegen Änderungen nur hier und die Kopie darf nicht weggeräumt werden.
    pub synced: Option<std::time::SystemTime>,
}

pub struct ScreenshotState {
    pub path: PathBuf,
    pub requested: bool,
    pub done: Arc<AtomicBool>,
}

impl App {
    /// `hwnd`: Hauptfenster für den Infobereich, 0 ohne Fenster.
    pub fn new(ctx: &egui::Context, hwnd: isize, paths: Paths, screenshot: Option<PathBuf>, url: Option<String>) -> App {
        let settings = Settings::load(&paths);
        let pane_share = settings.ini.get_num("ui", "PaneShare", 0.4992f32).clamp(0.05, 0.95);
        let bottom_share = settings.ini.get_num("ui", "BottomShare", 0.2457f32).clamp(0.05, 0.95);
        // Language: setting, else German on a German system, else English.
        i18n::set_dir(paths.data_dir.join("Language"));
        let lang_choices = i18n::available();
        let wanted = settings.lang().unwrap_or_else(|| {
            let loc = std::env::var("LANG").ok().unwrap_or_default();
            if loc.starts_with("en") { "English".into() } else { system_language() }
        });
        let choice = lang_choices
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&wanted))
            .cloned()
            .unwrap_or_else(|| lang_choices[0].clone());
        i18n::load(&choice);
        let look = crate::style::load_choice(&settings.ini);
        let fonts_ok = crate::style::setup(ctx, settings.ini.get_num("main", "UiFont", 0), &look);
        // Liegengebliebene Zwischenordner früherer Läufe (Ziehen in den Explorer)
        #[cfg(windows)]
        if screenshot.is_none() {
            let own = crate::dragout::own_dir();
            crate::dragout::clean_old(&std::env::temp_dir(), &own.file_name().unwrap_or_default().to_string_lossy());
        }
        // Infobereich: eigener Thread am Hauptfenster (nicht beim Screenshot-Lauf)
        #[cfg(windows)]
        if screenshot.is_none() && hwnd != 0 {
            crate::tray::start(hwnd, ctx.clone());
        }
        // Sicherheit: eine verschlüsselte sites.json bleibt gesperrt, bis das Kennwort stimmt
        let (sites, sites_locked) = match SiteStore::load_any(&paths.file("sites.json")) {
            crate::sites::Loaded::Plain(s) => (s, None),
            crate::sites::Loaded::Locked(b) => (SiteStore::default(), Some(b)),
        };
        let trusted = crate::data::load_trusted(&paths);
        let site_collapsed = crate::dialogs::decode_collapsed(settings.ini.get_or("SiteManager", "Collapsed", ""));
        let mut left = Pane::new(0, false);
        left.widths = vec![448.0, 71.0, 125.0];
        // Preferences > General > Default download folder: a fixed folder or the last one used.
        let fixed = (settings.ini.get_num("main", "DLMode", 0) == 1)
            .then(|| settings.ini.get("main", "Download Directory").map(PathBuf::from))
            .flatten()
            .filter(|p| p.is_dir());
        let start = fixed
            .or_else(|| settings.ini.get("main", "DF1").map(PathBuf::from).filter(|p| p.is_dir()))
            .unwrap_or_else(files::documents_dir);
        left.path = start.to_string_lossy().trim_end_matches('\\').to_string();
        let mut right = Pane::new(1, true);
        right.widths = vec![276.0, 69.0, 109.0, 59.0, 60.0, 69.0];
        let settings_for_keys = settings.ini.clone();
        let mut app = App {
            paths,
            settings,
            sites,
            sites_locked,
            putty_after_connect: None,
            exists_all: None,
            site_pass: None,
            panes: [left, right],
            active: 0,
            queue: Vec::new(),
            queue_sel: BTreeSet::new(),
            queue_running: false,
            stop_after_current: false,
            next_id: 1,
            progress: None,
            log: Vec::new(),
            dialogs: Vec::new(),
            show_status: true,
            show_queue: true,
            show_graph: false,
            graph: crate::graph::Samples::new(Instant::now()),
            graph_last: (0, 0),
            show_rawline: false,
            log_err_only: false,
            shell_icons: Default::default(),
            raw_input: String::new(),
            sync_browse: false,
            find_text: String::new(),
            marked: Default::default(),
            user_cmds: Vec::new(),
            sched: None,
            clip_mon: false,
            clip_auto: false,
            clip_seq: 0,
            clip_pending: None,
            trusted,
            trusted_once: Vec::new(),
            learned: Default::default(),
            site_collapsed,
            relays: Default::default(),
            idle_since: Instant::now(),
            drag_from: None,
            lang_choices,
            screenshot: screenshot.map(|p| ScreenshotState { path: p, requested: false, done: Arc::new(AtomicBool::new(false)) }),
            frame: 0,
            hwnd,
            title_bar: frameject::titlebar::TitleBar::new(hwnd, crate::window_icon().unwrap_or_default()),
            about: frameject::about::About::new(crate::window_icon().unwrap_or_default()),
            look,
            fonts_ok,
            pending_fxp: Vec::new(),
            on_complete: 0,
            bottom_split: 0.5,
            pane_share,
            bottom_share,
            log_offset: 0.0,
            log_scroll_to: None,
            retries: Default::default(),
            exit_confirmed: false,
            restore_on_exit: None,
            queue_sig: (0, 0),
            reset_retry_done: false,
            caption: String::new(),
            keymap: crate::keys::Keymap::load(&settings_for_keys),
            edits: Vec::new(),
            cache_made: Vec::new(),
            edits_checked: Instant::now(),
            auto_connected: BTreeSet::new(),
            identd: None,
            ident_waiting: [false; 2],
            started_at: chrono::Local::now(),
            bg_update: None,
            update_next: None,
            tally: Default::default(),
        };
        app.banner();
        app.prefs_changed();
        app.show_graph = app.settings.ini.get_num("main", "ShowGraph", 0) == 1;
        app.clip_mon = app.settings.ini.get_num("main", "ClipMon", 0) == 1;
        app.clip_auto = app.settings.ini.get_num("main", "ClipAuto", 0) == 1;
        app.clip_seq = crate::clip::sequence();
        app.user_cmds = crate::commands::load(std::fs::read_to_string(app.paths.file("commands.json")).ok());
        if let Ok(t) = std::fs::read_to_string(app.paths.file("MarkedList.txt")) {
            app.marked.import(&t);
        }
        app.panes[0].show_tree = app.settings.ini.get_num("main", "TreeL", 0) == 1;
        app.panes[1].show_tree = app.settings.ini.get_num("main", "TreeR", 0) == 1;
        // Einstellungen > Optionen > "Mit Fehler-/Übertragungsstatus starten"
        app.log_err_only = app.opt("main/StartErr", false);
        app.load_local(0);
        let run_queue = std::env::var("FILEJECT_RUNQUEUE").ok();
        if run_queue.is_none() && app.opt("main/QRestorePrompt", true) && app.paths.file(crate::edition::QUEUE_RESTORE).exists() {
            app.dialogs.push(Dialog::AskRestore);
        }
        app.log_housekeeping();
        if app.sites_locked.is_some() {
            app.dialogs.push(Dialog::SitePass { mode: 0, p1: String::new(), p2: String::new(), error: String::new() });
        }
        if let Some(q) = &run_queue {
            // geplante Aufgabe: Warteschlange laden und starten, am Ende die gewählte Aktion
            app.load_queue(Path::new(q));
            app.on_complete = std::env::var("FILEJECT_ONCOMPLETE").ok().and_then(|n| n.parse().ok()).unwrap_or(2);
            app.queue_running = true;
            app.log(LogKind::Info, format!("{} {q}", colon("Scheduled task")));
        }
        let sm_on_start = app.settings.ini.get_num("main", "SiteManagerOnStart", 1) == 1;
        let start_site = std::env::var("FILEJECT_SITE").ok().filter(|s| !s.is_empty());
        if sm_on_start && url.is_none() && start_site.is_none() && run_queue.is_none() && std::env::var("FILEJECT_OPEN").is_err() {
            app.dialogs.push(Dialog::site_manager(None));
        }
        match std::env::var("FILEJECT_OPEN").as_deref() {
            Ok("sitemanager") => {
                let mut d = Dialog::site_manager(None);
                if let (Dialog::SiteManager(m), Some(s)) = (&mut d, app.sites.sites.first()) {
                    m.sel = crate::dialogs::TreeSel::Site(0);
                    m.edit = s.clone();
                }
                app.dialogs.push(d);
            }
            Ok("quick") => app.dialogs.push(Dialog::quick()),
            Ok("about") => app.dialogs.push(Dialog::About),
            Ok("guide") => app.dialogs.push(Dialog::Guide),
            Ok("liveupdate") => {
                // Testbild: neue Version gefunden, ohne Netz
                let release = crate::update::Release { tag_name: "v9.9.1".into(), prerelease: false, draft: false, body: "- Beispiel: Neue Funktion
- Beispiel: Fehler behoben".into(), published_at: "2026-11-19T10:00:00Z".into(), assets: vec![] };
                let manifest = crate::update::Manifest { version: "9.9.1".into(), files: Default::default(), sig: String::new() };
                let st = std::sync::Arc::new(std::sync::Mutex::new(crate::liveupdate::State { phase: crate::liveupdate::Phase::Found(crate::update::Found { release, manifest }), done: vec![crate::update::Step::Connect, crate::update::Step::Login, crate::update::Step::Info], now: None }));
                let cfg = crate::liveupdate::Cfg::from(|_| None);
                app.dialogs.push(Dialog::LiveUpdate(Box::new(crate::liveupdate::Dlg { st, cfg, kind: crate::update::kind_of(&app.paths.exe_dir) })));
            }
            Ok("queueinfo") => app.dialogs.push(Dialog::QueueInfo),
            Ok("edits") => {
                for (k, f) in ["/var/www/index.php", "/var/www/css/style.css"].iter().enumerate() {
                    app.edits.push(RemoteEdit { pane_id: 1, site: "Kunden - Webserver".into(), remote: f.to_string(), local: PathBuf::new(), mode: OpenMode::Edit, job: None, downloaded: k == 0, mtime: None, synced: None });
                }
                app.dialogs.push(Dialog::ActiveEdits);
            }
            Ok("schedat") => app.dialogs.push(Dialog::SchedAt(Box::new(crate::dialogs::SchedDlg::new(2)))),
            Ok("tasks") => {
                let mut d = crate::dialogs::TasksDlg::load(&app.paths);
                d.rows = vec![crate::schedule::Row { path: "Fileject\\Sicherung".into(), name: "Sicherung".into(), next: "17.11.2026 03:00:00".into(), status: "Bereit".into(), last: "16.11.2026 03:00:00".into(), result: "0".into() }];
                d.sel = Some(0);
                app.dialogs.push(Dialog::Tasks(Box::new(d)));
            }
            Ok("taskedit") => {
                let mut d = crate::dialogs::TasksDlg::load(&app.paths);
                d.edit = Some(crate::dialogs::TaskEdit::new(None));
                if let Some(e) = d.edit.as_mut() {
                    e.tab = 1;
                    e.kind = 2;
                }
                app.dialogs.push(Dialog::Tasks(Box::new(d)));
            }
            Ok("cmds") => {
                // Vorgabe mit glFTPd > Accounts zugeklappt, Auswahl in Requests
                let mut d = crate::dialogs::CmdsDlg::new(crate::commands::defaults());
                d.collapsed.insert(vec![1, 0]);
                d.sel = Some(crate::dialogs::CmdSel::Cmd(crate::commands::CmdRef { groups: vec![1, 3], cmd: 0 }));
                app.dialogs.push(Dialog::Cmds(Box::new(d)));
            }
            Ok("bigfile") => {
                // 7 MB, mit einem Suchtreffer in Zeile 4
                let line = "2026-11-16 22:10:00 INFO monitoring container check ok host=server-01\n";
                let ed = crate::editor::TextEditor::viewer("compose.log - Text-Editor".into(), line.repeat(80_000), app.editor_prefs());
                app.dialogs.push(Dialog::Editor(Box::new(ed)));
            }
            Ok("statuswin") => {
                let ed = crate::editor::TextEditor::viewer(tr("Status Window"), log_text(&app.log), app.editor_prefs());
                app.dialogs.push(Dialog::Editor(Box::new(ed)));
            }
            Ok("cmdprompt") => {
                // glFTPd > Accounts > Create user in a group: vier Abfragen
                let at = crate::commands::CmdRef { groups: vec![1, 0], cmd: 1 };
                if let Some(c) = crate::commands::get(&crate::commands::defaults(), &at) {
                    let captions = crate::commands::prompts(&c.lines);
                    let values = vec![String::new(); captions.len()];
                    app.dialogs.push(Dialog::CmdPrompt { pane: 1, cmd: at, title: c.name.clone(), captions, values });
                }
            }
            Ok("sitepass") => app.dialogs.push(Dialog::SitePass { mode: 1, p1: String::new(), p2: String::new(), error: String::new() }),
            Ok(k @ ("keys" | "keygen" | "sshconfig" | "hostkeys" | "certs")) => {
                use crate::sshview::Tab;
                let mut v = app.ssh_view();
                match k {
                    "keygen" => v.ask_new(),
                    "sshconfig" => v.show_tab(Tab::Config),
                    "hostkeys" => v.show_tab(Tab::Hosts),
                    "certs" => v.show_tab(Tab::Certs),
                    _ => {}
                }
                app.dialogs.push(Dialog::Keys(Box::new(v)));
            }
            Ok("seltrans") => {
                let sets = crate::seltrans::decode(r#"[{"name":"Nur Bilder","files":[{"mask":"*.tmp","skip":true},{"mask":"*.jpg","skip":false}],"folders":[{"mask":"Sample","skip":true}],"files_skip":true,"folders_skip":false}]"#);
                app.dialogs.push(Dialog::SelTrans(Box::new(crate::dialogs::SelDlg::new(sets, "Nur Bilder"))));
            }
            Ok("sitesel") => app.dialogs.push(Dialog::site_sel(Site { host: "ftp.example.com".into(), ..Site::default() })),
            Ok("syncmsg") => app.dialogs.push(Dialog::SyncMissing { pane: 0, path: "C:\\Projekte\\Webserver\\htdocs\\bilder".into() }),
            Ok("login") => app.dialogs.push(Dialog::Login(Box::new(crate::dialogs::LoginDlg { pane: 1, site: Site { name: "Webserver".into(), host: "ftp.example.com".into(), user: "anna".into(), ..Site::default() }, user: "anna".into(), pass: String::new(), remember: false }))),
            Ok("restore") => app.dialogs.push(Dialog::RestoreConfig(Box::new(crate::dialogs::RstDlg { src: std::path::PathBuf::from("D:\\Sicherung"), avail: vec![0, 1, 2, 6], on: vec![true, true, false, true] }))),
            Ok("loadqueue") => app.dialogs.push(Dialog::LoadQueue),
            Ok("bookmarks") => app.dialogs.push(Dialog::Bookmarks(0)),
            Ok("addbookmark") => app.dialogs.push(Dialog::AddBookmark(Box::new(crate::dialogs::BmDlg { pane: 0, b: crate::bookmarks::Bookmark { name: "www".into(), remote: "/var/www".into(), local: "D:\\Web".into() }, global: true, edit: None }))),
            Ok("skip") => app.dialogs.push(Dialog::SkipList(Box::new(crate::dialogs::SkipDlg { rules: crate::skip::decode_list("0.Sample\n1.*.nfo\n2.Proof"), enabled: Some(true), sel: Some(1), edit: None }))),
            Ok("trustssh") => {
                let key = russh::keys::PublicKey::from_openssh("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").map(|k| crate::sshkeys::known_hosts::HostKey::new("web.example.com", 22, &k)).ok();
                let req = remote::TrustRequest { host: "web.example.com".into(), fingerprint: key.as_ref().map(|k| k.sha256.clone()).unwrap_or_default(), reason: "ssh-ed25519".into(), host_key: key };
                app.dialogs.push(Dialog::Trust { req, pane: 1, site: crate::sites::Site::default() });
            }
            Ok("trust") => {
                let req = remote::TrustRequest { host: "ftp.example.com:21".into(), fingerprint: "SHA256:2f:8a:41:9c:77:e3:0b:5d:c1:aa:90:14:6e:3f:bb:02:9d:48:15:c6:70:e2:8f:33:a1:5b:de:0c:94:71:26:e8".into(), reason: "self-signed certificate".into(), host_key: None };
                app.dialogs.push(Dialog::Trust { req, pane: 1, site: crate::sites::Site::default() });
            }
            Ok("existsask") => {
                let d = |h| chrono::NaiveDate::from_ymd_opt(2026, 11, 16).and_then(|x| x.and_hms_opt(h, 30, 0));
                let info = remote::ExistsInfo { name: "bericht.pdf".into(), src: r"D:\Daten\Projekte\Kunden\Archiv\2026\Quartal-4\Berichte\Endfassung\Freigegeben\Versand\bericht.pdf".into(), dst: "/pub/bericht.pdf".into(), src_size: 204_800, dst_size: 102_400, src_date: d(10), dst_date: d(8) };
                app.dialogs.push(Dialog::Exists(Box::new(crate::dialogs::ExistsDlg { id: 1, info, reply: None, pane: 1 })));
            }
            Ok("exists") => {
                let mut d = crate::dialogs::ExistsRules { all: crate::exists::AllRules::from_legacy(1), tab: 0, sel: Some(0), edit: None, loaded: true, open: true };
                d.all.down.rules.push(crate::exists::Rule { size: crate::exists::SizeCmp::Larger, date: crate::exists::DateCmp::Any, action: crate::exists::Act::Resume });
                d.all.down.rules.push(crate::exists::Rule { size: crate::exists::SizeCmp::Any, date: crate::exists::DateCmp::Newer, action: crate::exists::Act::Ask });
                app.dialogs.push(Dialog::ExistsRules(Box::new(d)));
            }
            Ok("filter") => {
                let mut f = crate::dialogs::FilterDlg::load(&app);
                f.tab = 3;
                f.highlight.push(("*.sfv".into(), Color32::from_rgb(0, 128, 0)));
                app.dialogs.push(Dialog::Filter(Box::new(f)));
            }
            Ok("editor") => {
                let mut e = crate::editor::TextEditor::new(None);
                e.text = "Zeile eins
Zeile zwei
".into();
                app.dialogs.push(Dialog::Editor(Box::new(e)));
            }
            Ok("find") => {
                let mut f = crate::dialogs::FindDlg::new(1, "/".into(), "Webserver".into());
                let today = chrono::Local::now().date_naive();
                f.add("/pub", &[crate::files::FileEntry { name: "bericht.txt".into(), size: 2048, owner: "ftp".into(), group: "ftp".into(), attrib: "-rw-r--r--".into(), ..Default::default() }], today);
                f.tab = 2;
                app.dialogs.push(Dialog::Find(Box::new(f)));
            }
            Ok("space") => {
                let mut s = crate::dialogs::SpaceDlg::new(1, "/".into());
                s.add("/", &[]);
                s.details = true;
                app.dialogs.push(Dialog::Space(Box::new(s)));
            }
            Ok("confirm") => app.dialogs.push(Dialog::Confirm { text: tr("Delete the selection?") + "
123.txt", then: Box::new(Action::ExitNow) }),
            Ok("countdown") => app.dialogs.push(Dialog::Countdown { text: tr("Exit"), until: Instant::now() + std::time::Duration::from_secs(30), then: Box::new(Action::ExitNow) }),
            Ok("assoc") => app.dialogs.push(Dialog::Assoc(Box::new(crate::dialogs::AssocDlg::new(crate::assoc::migrate_old("txt|notepad.exe|C:\\Tools\\npp.exe\nlog||code.exe"))))),
            Ok("assocedit") => {
                let mut d = crate::dialogs::AssocDlg::new(crate::assoc::migrate_old("txt|notepad.exe|notepad.exe"));
                d.edit = Some(crate::dialogs::AssocEdit { index: Some(0), item: d.rows[0].clone(), mask: String::new(), mask_sel: Some(0) });
                app.dialogs.push(Dialog::Assoc(Box::new(d)));
            }
            Ok("mkdir") => app.dialogs.push(Dialog::input(crate::dialogs::InputKind::Mkdir(0), "")),
            Ok("chmod") => {
                // Testbild: SFTP mit Namen aus der Langform
                let e = |name: &str, dir: bool, owner: &str, uid: u32| crate::files::FileEntry { name: name.into(), is_dir: dir, owner: owner.into(), group: "www-data".into(), uid: Some(uid), gid: Some(33), ..Default::default() };
                let sel = [e("public_html", true, "root", 0), e("index.php", false, "root", 0)];
                let mut d = crate::dialogs::ChmodDlg::new(1, &sel, &[e("x", false, "anna", 1000)], true, 0o644, 0o755);
                (d.recurse, d.dirs) = (true, false);
                app.dialogs.push(Dialog::Chmod(Box::new(d)));
            }
            Ok(x) if x.starts_with("prefs:") => {
                let mut d = Dialog::prefs();
                if let Dialog::Prefs(p) = &mut d {
                    p.page = x[6..].parse().unwrap_or(0);
                }
                app.dialogs.push(d);
            }
            Ok(x) if x.starts_with("sitetab:") => {
                // sitetab:<type>:<tab>  type 0 FTP, 3 Auth SSL, 4 SFTP, 5 WebDAV, 6 WebDAV über HTTPS
                let mut it = x[8..].split(':');
                let t: usize = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let tab: usize = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut site = app.sites.sites.first().cloned().unwrap_or_else(|| Site { name: "Beispiel".into(), host: "ftp.example.com".into(), user: "demo".into(), ..Site::default() });
                let kind = crate::sites::ConnType::ALL[t.min(crate::sites::ConnType::ALL.len() - 1)];
                site.set_conn_type(kind);
                if kind.is_dav() {
                    site.host = "cloud.example.com".into();
                    site.port = kind.default_port();
                    site.dav_root = "/remote.php/dav/files/demo/".into();
                }
                let mut d = Dialog::site_manager(Some(site));
                if let Dialog::SiteManager(m) = &mut d {
                    m.tab = tab;
                    m.dirty = false;
                }
                app.dialogs.push(d);
            }
            _ => {}
        }
        if let Some(u) = url.clone() {
            if let Some(site) = site_from_url(&u) {
                app.connect(1, site);
            }
        }
        if let Some(link) = &start_site {
            // Desktopverknüpfung (-site=): sofort verbinden, sonst Hinweis und Seitenmanager
            match app.sites.find_link(link) {
                Some(i) => {
                    let site = app.sites.sites[i].clone();
                    if needs_login(&site) {
                        let user = site.user.clone();
                        app.dialogs.push(Dialog::Login(Box::new(crate::dialogs::LoginDlg { pane: 1, site, user, pass: String::new(), remember: false })));
                    } else {
                        app.connect(1, site);
                    }
                }
                None => {
                    app.log(LogKind::Error, format!("{} {link}", colon("Site not found")));
                    app.dialogs.push(Dialog::site_manager(None));
                }
            }
        }
        app
    }

    fn banner(&mut self) {
        let push = |log: &mut Vec<LogLine>, t: String, bold: bool, link: bool| {
            log.push(LogLine { kind: LogKind::Info, text: t, bold, link, plain: true, right: false })
        };
        push(&mut self.log, format!("Fileject {} (Rust)", env!("CARGO_PKG_VERSION")), true, false);
        push(&mut self.log, format!("{}  {}", tr("Data Folder"), self.paths.data_dir.display()), false, true);
        push(&mut self.log, String::new(), false, false);
        push(&mut self.log, "rustls 0.23 -- russh 0.65  --  egui 0.38".into(), false, false);
    }

    /// Zu einem OpenSSH-Schlüssel die gleichnamige .ppk für PuTTY anlegen.
    pub fn convert_key_for_putty(&mut self, key_file: &str, key_pass: &str) {
        match crate::sshkeys::ppk::convert_for_putty(key_file, key_pass) {
            Ok(Some(p)) => self.log(LogKind::Success, format!("{} {}", colon("Key converted for PuTTY"), p.display())),
            Ok(None) => {}
            Err(e) => self.log(LogKind::Error, format!("{} {key_file} ({e})", colon("Key could not be converted for PuTTY"))),
        }
    }

    pub fn log(&mut self, kind: LogKind, text: impl Into<String>) {
        self.log_side(kind, text, false);
    }

    /// Zeile von einer Seite; `right` färbt Antworten als "Antwort des rechten Servers".
    pub fn log_side(&mut self, kind: LogKind, text: impl Into<String>, right: bool) {
        let text = text.into();
        if self.opt("log/Enable", false) {
            self.log_to_file(&text);
        }
        if matches!(kind, LogKind::Error) {
            crate::prefs::play(&self.settings.ini, 4);
        }
        self.log.push(LogLine { kind, text, bold: false, link: false, plain: false, right });
        // Preferences > General > Session status window line limit.
        let limit = self.num("main/Status Size", 400).max(10) as usize;
        if self.log.len() > limit {
            let cut = self.log.len() - limit;
            self.log.drain(..cut);
        }
    }

    fn log_dir(&self) -> PathBuf {
        let f = self.settings.ini.get_or("main", "LogFolder", ".\\Logs\\").to_string();
        let p = PathBuf::from(f.trim_start_matches(".\\").trim_start_matches("./"));
        if p.is_absolute() { p } else { self.paths.data_dir.join(p) }
    }

    /// Ordner für die Protokolle dieser Sitzung: der Logordner oder, mit "Ordner je Sitzung",
    /// ein Unterordner mit der Startzeit.
    fn log_session_dir(&self) -> PathBuf {
        let base = self.log_dir();
        if self.opt("log/Unique", false) { base.join(self.started_at.format("%Y-%m-%d %H-%M-%S").to_string()) } else { base }
    }

    /// Dateien, in die heute geschrieben wird (werden beim Aufräumen nicht gepackt).
    fn log_current(&self) -> Vec<PathBuf> {
        let dir = self.log_session_dir();
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut v = vec![crate::logs::file_for(&dir, "Fileject", &date, self.session_log_limit())];
        v.extend(["Upload", "Download", "SiteToSite"].iter().map(|k| crate::logs::file_for(&dir, k, &date, None)));
        v
    }

    fn session_log_limit(&self) -> Option<u64> {
        self.opt("log/LimitOn", false).then(|| self.num("log/Limit", 1).max(1) as u64 * 1024 * 1024)
    }

    /// Einstellungen > Logs: abgeschlossene Protokolle packen, nur die neuesten behalten.
    fn log_housekeeping(&self) {
        if !self.opt("log/Enable", false) {
            return;
        }
        let keep = self.num("main/NOL", 0) as usize;
        let unique = self.opt("log/Unique", false);
        let current = self.log_current();
        crate::logs::housekeeping(&self.log_session_dir(), self.opt("log/Zip", false), if unique { 0 } else { keep }, false, &current);
        if unique {
            crate::logs::housekeeping(&self.log_dir(), false, keep, true, &[]);
            // Frühere Sitzungen sind abgeschlossen: deren Protokolle ebenfalls packen
            if self.opt("log/Zip", false) {
                let me = self.log_session_dir();
                let old = std::fs::read_dir(self.log_dir()).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && *p != me).collect::<Vec<_>>()).unwrap_or_default();
                for d in old {
                    crate::logs::housekeeping(&d, true, 0, false, &[]);
                }
            }
        }
    }

    /// Einstellungen > Logs > Sitzung: das Statusfenster als Datei, je Tag (mit Größengrenze
    /// in Teilen).
    fn log_to_file(&self, text: &str) {
        if !self.opt("log/Session", false) {
            return;
        }
        let now = chrono::Local::now();
        let file = crate::logs::file_for(&self.log_session_dir(), "Fileject", &now.format("%Y-%m-%d").to_string(), self.session_log_limit());
        let fresh = !file.exists();
        crate::logs::append(&file, &now.format("%H:%M:%S").to_string(), text);
        if fresh {
            self.log_housekeeping();
        }
    }

    /// Einstellungen > Logs > Upload, Download, Site-to-Site: ein Übertragungsergebnis.
    fn xfer_log(&mut self, kind: &QKind, o: crate::logs::Outcome, src: &str, dst: &str, size: u64) {
        let (k, name, key) = match kind {
            QKind::Upload => (0, "Upload", "log/Upload"),
            QKind::Download => (1, "Download", "log/Download"),
            QKind::Fxp => (2, "SiteToSite", "log/S2S"),
            QKind::Op(_) => return,
        };
        self.tally[k].add(&o, size);
        let filter = crate::logs::Filter { ok: self.opt("log/Ok", false), fail: self.opt("log/Fail", false), skip: self.opt("log/Skip", false) };
        if !self.opt("log/Enable", false) || !self.opt(key, false) || !filter.wants(&o) {
            return;
        }
        let now = chrono::Local::now();
        let file = crate::logs::file_for(&self.log_session_dir(), name, &now.format("%Y-%m-%d").to_string(), None);
        let fresh = !file.exists();
        crate::logs::append(&file, &now.format("%H:%M:%S").to_string(), &crate::logs::transfer_line(&o, src, dst, size));
        if fresh {
            self.log_housekeeping();
        }
    }

    /// Ende der Warteschlange: Zusammenfassung je Art, dann Zähler zurück.
    fn xfer_summary(&mut self) {
        let tally = std::mem::take(&mut self.tally);
        if !self.opt("log/Enable", false) || !self.opt("log/Summary", false) {
            return;
        }
        let now = chrono::Local::now();
        for (t, (name, key)) in tally.iter().zip([("Upload", "log/Upload"), ("Download", "log/Download"), ("SiteToSite", "log/S2S")]) {
            if !t.is_empty() && self.opt(key, false) {
                let file = crate::logs::file_for(&self.log_session_dir(), name, &now.format("%Y-%m-%d").to_string(), None);
                crate::logs::append(&file, &now.format("%H:%M:%S").to_string(), &t.summary());
            }
        }
    }

    fn key(k: &str) -> (&str, &str) {
        k.split_once('/').unwrap_or(("main", k))
    }

    /// A Preferences check box ("section/key").
    /// Rückfrage mit Ja/Nein; `then` läuft bei Ja.
    fn ask(&mut self, text: String, then: Action) {
        self.dialogs.push(Dialog::Confirm { text, then: Box::new(then) });
        self.restore_for_confirm();
    }

    /// Einstellungen > Bestätigungen > "Fileject für Bestätigungen wiederherstellen": ein
    /// minimiertes Fenster kommt für die Rückfrage nach vorn.
    fn restore_for_confirm(&self) {
        if !self.opt("confirm/Restore", true) {
            return;
        }
        if let Some(ctx) = crate::style::CTX.get() {
            if ctx.input(|i| i.viewport().minimized) == Some(true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }

    pub fn opt(&self, k: &str, d: bool) -> bool {
        let (s, key) = Self::key(k);
        self.settings.ini.get(s, key).map(|v| v.trim() == "1").unwrap_or(d)
    }

    pub fn num(&self, k: &str, d: i64) -> i64 {
        let (s, key) = Self::key(k);
        self.settings.ini.get_num(s, key, d)
    }

    /// Themes, Schriftart und Schriftgröße im Menü Ansicht. Gilt sofort und wird gleich gespeichert.
    fn look_menus(&mut self, ui: &mut egui::Ui) {
        use frameject::view;
        let (mut look, fonts) = (self.look, crate::style::UI_FONTS);
        if view::themes_menu(ui, &mut look) {
            self.look = look;
            crate::style::apply_theme(ui.ctx(), &look);
            crate::style::store_choice(&mut self.settings.ini, &look);
            self.settings.save();
        }
        let mut font = fonts[(self.num("main/UiFont", 0) as usize).min(fonts.len() - 1)].to_string();
        if view::font_menu(ui, &mut font, &fonts) {
            self.settings.ini.set("main", "UiFont", fonts.iter().position(|f| *f == font).unwrap_or(0).to_string());
            self.settings.save();
        }
        let mut size = self.text_size();
        if view::size_menu(ui, &mut size) {
            self.settings.ini.set("main", "TextSize", size.to_string());
            self.settings.save();
        }
    }

    fn text_size(&self) -> u32 {
        self.settings.ini.get_num("main", "TextSize", frameject::view::STANDARD_SIZE)
    }

    /// "Wie Windows": nachziehen, wenn Windows zwischen hell und dunkel gewechselt hat.
    pub fn follow_system(&self, ctx: &egui::Context) {
        if self.look.follow_system(ctx) {
            crate::style::apply_theme(ctx, &self.look);
        }
    }

    /// Farbe aus Einstellungen > Farben. `light`/`dark` sind die Standards je Design; eine
    /// gespeicherte Farbe, die nur einem hellen Standard entspricht (dem im Code oder dem
    /// der Einstellungsseite), zählt nicht als selbst gewählt.
    pub fn color(&self, k: &str, light: Color32, dark: Color32) -> Color32 {
        let (s, key) = Self::key(k);
        let raw = self.settings.ini.get(s, key);
        let page = crate::prefs::color_default(k);
        if let Some(c) = crate::style::theme_default(k) {
            return crate::style::own_color(raw, page.unwrap_or(light)).unwrap_or(c);
        }
        let stored = raw.and_then(crate::prefs::color_of);
        crate::style::theme_color(stored, page, light, dark, crate::style::is_dark())
    }

    /// Selbst gewählte Farbe, None beim Standard der Seite.
    fn chosen_color(&self, k: &str) -> Option<Color32> {
        let (s, key) = Self::key(k);
        crate::style::own_color(self.settings.ini.get(s, key), crate::prefs::color_default(k)?)
    }

    /// A site's own value (site tabs), when it set one.
    fn site_val(site: &Site, k: &str) -> Option<String> {
        site.other.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone())
    }

    fn site_tri(site: &Site, k: &str) -> Option<bool> {
        Self::site_val(site, k).map(|v| v == "1")
    }

    /// Re-read what the Preferences dialog changed.
    pub fn prefs_changed(&mut self) {
        self.keymap = crate::keys::Keymap::load(&self.settings.ini);
        crate::files::set_formats(self.num("ui/SizeFmt", 0) as u8, self.num("ui/SpeedFmt", 0) as u8);
        // Ident: aus, oder dauerhaft mit dem globalen Benutzer
        if !self.opt("main/Identd", false) {
            self.identd = None;
            self.ident_waiting = [false; 2];
        } else if !self.opt("main/IdentOnly", true) {
            let user = ident_user(None, self.settings.ini.get_or("main", "Identd User", ""), &std::env::var("USERNAME").unwrap_or_default());
            let system = self.settings.ini.get_or("main", "Identd SYS", "UNIX").to_string();
            self.ident_start(&user, &system);
        } else if !self.ident_waiting.iter().any(|w| *w) {
            self.identd = None;
        }
        self.on_complete = self.num("main/OnComplete", 0) as u8;
        for i in 0..2 {
            let local = !self.panes[i].is_remote();
            let (col, asc) = if local { ("browse/LCol", "browse/LAsc") } else { ("browse/RCol", "browse/RAsc") };
            self.panes[i].sort_col = self.num(col, 0) as usize;
            self.panes[i].sort_asc = self.num(asc, 0) == 0;
            self.panes[i].dirs_top = self.opt("browse/DirsTop", true);
            self.panes[i].links_with_dirs = self.opt("browse/LinksWithDirs", true);
            self.panes[i].autosize = true;
            if local {
                self.load_local(i);
            } else {
                self.panes[i].sort();
            }
        }
    }

    pub fn save_trusted(&self) {
        let _ = crate::data::save_trusted(&self.paths, &self.trusted);
    }

    pub fn save_sites(&self) {
        // gesperrt: die verschlüsselte Datei auf keinen Fall durch eine leere Liste ersetzen
        if self.sites_locked.is_some() {
            return;
        }
        self.sites.save_with(&self.paths.file("sites.json"), self.site_pass.as_deref());
    }

    pub fn other(&self, i: usize) -> usize {
        1 - i
    }

    pub fn pane_by_id(&self, id: u8) -> usize {
        if self.panes[0].id == id { 0 } else { 1 }
    }

    // ---------- local browsing ----------

    pub fn load_local(&mut self, i: usize) {
        let show_hidden = self.settings.show_hidden();
        let pane = &mut self.panes[i];
        pane.path_edit = pane.path.clone();
        if pane.path.is_empty() {
            pane.set_entries(files::drives(), false);
            pane.error = None;
            return;
        }
        let dir = PathBuf::from(format!("{}\\", pane.path.trim_end_matches('\\')));
        match files::list_local(&dir, show_hidden) {
            Ok(e) => {
                pane.error = None;
                pane.set_entries(e, false);
            }
            Err(e) => {
                pane.error = Some(e.to_string());
                let msg = format!("{}: {}", pane.path, e);
                self.log(LogKind::Error, msg);
            }
        }
    }

    fn local_cd(&mut self, i: usize, path: String) {
        let p = &mut self.panes[i];
        if !p.path.is_empty() {
            p.history.retain(|h| h != &p.path);
            p.history.insert(0, p.path.clone());
            p.history.truncate(20);
        }
        p.path = path.trim_end_matches('\\').to_string();
        if p.path.len() == 2 && p.path.ends_with(':') {
            // "C:" means the drive root.
        }
        p.sel.clear();
        p.focus = 0;
        self.load_local(i);
    }

    fn open_row(&mut self, i: usize, row: usize) {
        self.row_action(i, row, false);
    }

    /// Double click or Enter on a row: folders open; files do what Preferences > Commands says.
    fn row_action(&mut self, i: usize, row: usize, enter: bool) {
        let pane = &self.panes[i];
        let Some(idx) = pane.entry_of(row) else {
            self.go_up(i);
            return;
        };
        let Some(e) = pane.entries.get(idx).cloned() else { return };
        if e.is_dir {
            if pane.is_remote() {
                pane.send(Cmd::Cd(e.name.clone()));
                if self.sync_browse && !self.panes[self.other(i)].is_remote() {
                    let o = self.other(i);
                    match sync_local_target(&self.panes[o].path, &e.name) {
                        Ok(t) => self.local_cd(o, t),
                        // anlegen, Synchronisierung aus oder stehen bleiben
                        Err(t) => self.dialogs.push(Dialog::SyncMissing { pane: o, path: t }),
                    }
                }
            } else {
                let target = if e.is_drive { e.name.trim_end_matches('\\').to_string() } else { format!("{}\\{}", pane.path, e.name) };
                self.local_cd(i, target);
                if self.sync_browse && self.panes[self.other(i)].connected() {
                    self.panes[self.other(i)].send(Cmd::Cd(e.name.clone()));
                }
            }
        } else {
            let remote = self.panes[i].is_remote();
            let key = match (enter, remote) {
                (false, false) => ("main/DBL", 2),
                (false, true) => ("main/DBR", 2),
                (true, false) => ("main/EKL", 4),
                (true, true) => ("main/EKR", 0),
            };
            match row_file_action(self.num(key.0, key.1), remote) {
                RowAct::Queue => self.transfer_selected(i, true),
                RowAct::Transfer => self.transfer_selected(i, false),
                RowAct::View => self.apply(Action::ViewFile(i)),
                RowAct::Edit => self.apply(Action::OpenExternal(i, true)),
                RowAct::Open => self.apply(Action::OpenExternal(i, false)),
                RowAct::Nothing => {}
            }
        }
    }

    fn go_up(&mut self, i: usize) {
        if self.panes[i].is_remote() {
            self.panes[i].send(Cmd::CdUp);
            if self.sync_browse && !self.panes[self.other(i)].is_remote() {
                self.go_up_local(self.other(i));
            }
        } else {
            self.go_up_local(i);
            if self.sync_browse && self.panes[self.other(i)].connected() {
                self.panes[self.other(i)].send(Cmd::CdUp);
            }
        }
    }

    fn go_up_local(&mut self, i: usize) {
        let target = local_parent(&self.panes[i].path);
        self.local_cd(i, target);
    }

    pub fn refresh(&mut self, i: usize) {
        if self.panes[i].is_remote() {
            self.panes[i].send(Cmd::Refresh);
        } else {
            self.load_local(i);
        }
    }

    // ---------- remote ----------

    /// Benutzer und Passwort in die Seite der Seitenverwaltung schreiben (Haken "merken").
    pub fn remember_login(&mut self, site: &Site) {
        if let Some(s) = self.sites.sites.iter_mut().find(|s| s.groups == site.groups && s.name == site.name && s.host == site.host) {
            s.user = site.user.clone();
            s.pass = site.pass.clone();
            self.save_sites();
        }
    }

    pub fn connect(&mut self, i: usize, site: Site) {
        // A connection always goes into a remote pane; a local pane becomes remote.
        let ctx = self.ctx_clone();
        if let Some(r) = self.panes[i].remote.as_mut() {
            if let Some(h) = r.handle.take() {
                let _ = h.tx.send(Cmd::Disconnect);
            }
        }
        let handle = remote::spawn(ctx);
        let spec = self.connect_spec(&site);
        let _ = handle.tx.send(Cmd::Connect(spec));
        let pane = &mut self.panes[i];
        if !pane.is_remote() {
            // Lokale Seite wird zur Verbindung: Ordner merken für den Rückweg.
            pane.last_local = pane.path.clone();
        }
        if pane.widths.len() < 6 {
            pane.widths = vec![276.0, 69.0, 109.0, 59.0, 60.0, 69.0];
        }
        pane.remote = Some(RemoteState { handle: Some(handle), site: site.clone(), status: RStatus::Connecting, busy: true, raw: String::new(), login: Vec::new() });
        pane.entries.clear();
        pane.sel.clear();
        pane.path.clear();
        pane.path_edit.clear();
        self.active = i;
        self.ident_on_connect(i, &site);
        // Zuletzt benutzte Seiten in [SITE_MRU] (Seiten > Verlauf).
        let stored = self.sites.sites.iter().any(|s| s.groups == site.groups && s.name == site.name && s.host == site.host);
        if let Some(label) = history_entry(&site, stored, self.opt("main/QuickInHistory", true)) {
            let mut mru = self.site_history();
            mru.retain(|m| m != &label);
            mru.insert(0, label);
            mru.truncate(15);
            for (n, m) in mru.iter().enumerate() {
                self.settings.ini.set("SITE_MRU", &(n + 1).to_string(), m.clone());
            }
            self.settings.save();
        }
    }

    /// Ident-Dienst für eine neue Verbindung starten bzw. auf deren Benutzer stellen.
    fn ident_on_connect(&mut self, i: usize, site: &Site) {
        if !self.opt("main/Identd", false) {
            self.identd = None;
            return;
        }
        let user = ident_user(Self::site_val(site, "ident").as_deref(), self.settings.ini.get_or("main", "Identd User", ""), &std::env::var("USERNAME").unwrap_or_default());
        let system = self.settings.ini.get_or("main", "Identd SYS", "UNIX").to_string();
        self.ident_start(&user, &system);
        if self.opt("main/IdentOnly", true) {
            self.ident_waiting[i] = true;
        }
    }

    fn ident_start(&mut self, user: &str, system: &str) {
        if let Some(d) = &self.identd {
            d.set_user(user, system);
            return;
        }
        let port = self.num("main/Identd Port", 113).clamp(1, 65535) as u16;
        match crate::ident::Identd::start(std::net::Ipv4Addr::UNSPECIFIED.into(), port, user, system) {
            Ok(d) => self.identd = Some(d),
            Err(e) => self.log(LogKind::Error, format!("Ident (Port {port}): {e}")),
        }
    }

    /// Verbindungsaufbau von Seite `i` ist vorbei: bei "nur beim Verbinden" den Dienst beenden,
    /// wenn keine andere Seite mehr verbindet.
    fn ident_done(&mut self, i: usize) {
        if std::mem::take(&mut self.ident_waiting[i]) && !self.ident_waiting.iter().any(|w| *w) && self.opt("main/IdentOnly", true) {
            self.identd = None;
        }
    }

    /// SFTP-Verfahren: die Listen der Seite, wenn dort "Eigene" gewählt ist, sonst die globalen.
    fn sftp_algos(&self, site: &Site) -> crate::algos::Algos {
        let own = Self::site_val(site, "SftpEnc").as_deref() == Some("0");
        let get = |k: &str| if own { Self::site_val(site, k) } else { self.settings.ini.get("main", k).map(str::to_string) };
        let compress = Self::site_tri(site, "SftpComp").unwrap_or(self.opt("comp/Sftp", true));
        crate::algos::Algos::from_stored(get("SftpCipherList2").as_deref(), get("SftpMACList2").as_deref(), get("SftpKEXList2").as_deref(), compress)
    }

    /// Windows-Symbol für eine Datei bzw. einen Ordner, einmal geladen und dann aus dem Cache.
    /// `real`: Pfad der lokalen Datei für ihr eigenes Symbol.
    fn shell_icon(&self, ctx: &egui::Context, name: &str, is_dir: bool, real: Option<&str>) -> Option<egui::TextureHandle> {
        let key = match (real, is_dir) {
            (Some(p), _) => p.to_ascii_lowercase(),
            (None, true) => "<ordner>".to_string(),
            (None, false) => format!("*.{}", name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()),
        };
        if let Some(t) = self.shell_icons.borrow().get(&key) {
            return t.clone();
        }
        let query = real.map(str::to_string).unwrap_or_else(|| if is_dir { "Ordner".into() } else { format!("x{}", &key[1..]) });
        let tex = crate::shellicon::icon_rgba(&query, is_dir, real.is_some()).map(|(w, h, rgba)| ctx.load_texture(format!("shell:{key}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR));
        self.shell_icons.borrow_mut().insert(key, tex.clone());
        tex
    }

    /// Ziel und Platzhalter-Werte eines eigenen Befehls: an die verbundene Seite, die angegebene,
    /// sonst die andere; None ohne Verbindung.
    fn cmd_vars(&self, i: usize, lines: &str, answers: Vec<String>) -> Option<(usize, crate::commands::Vars)> {
        let t = [i, 1 - i].into_iter().find(|&k| self.panes[k].connected())?;
        let item = self.panes[t].selected_entries().into_iter().next();
        let clipboard = if lines.contains("%c") { crate::clip::read_text().unwrap_or_default() } else { String::new() };
        Some((t, crate::commands::Vars { item, path: self.panes[t].path.clone(), clipboard, answers }))
    }

    /// Seiten > Verlauf, neueste zuerst.
    fn site_history(&self) -> Vec<String> {
        site_history_of(&self.settings.ini)
    }

    /// Everything a connection needs from Preferences and the site's own tabs.
    fn connect_spec(&self, site: &Site) -> ConnectSpec {
        // nur was für diesen Host angenommen wurde (und alte Einträge ohne Host)
        let old = crate::data::trusted_for(&self.paths, &self.trusted, &site.host);
        let once: Vec<String> = self.trusted_once.iter().filter(|(h, _)| h.eq_ignore_ascii_case(&site.host)).map(|(_, fp)| fp.clone()).collect();
        let sv = |k: &str| Self::site_val(site, k);
        let retries = if sv("retryOn").as_deref() == Some("1") { sv("retry").and_then(|v| v.parse().ok()).unwrap_or(3) } else { self.settings.retry_count() };
        let retry_delay = if sv("delayOn").as_deref() == Some("1") { sv("delay").and_then(|v| v.parse().ok()).unwrap_or(3) } else { self.settings.retry_delay() };
        let global_ka = self.opt("main/KAOn", false);
        let keepalive = match Self::site_tri(site, "AntiIdle") {
            Some(true) => self.num("main/Idle Time", 120).max(5) as u64,
            Some(false) => 0,
            None if global_ka => self.num("main/Idle Time", 120).max(5) as u64,
            None => 0,
        };
        let ka_cmds = ["NOOP", "PWD", "TYPE A", "TYPE I", "STAT", "SYST"];
        let ka_cmd = ka_cmds[(self.num("main/KACmd", 0) as usize).min(ka_cmds.len() - 1)].to_string();
        let list_params = ["-a", "", "-al", "-la"];
        let lp = sv("ListParams").and_then(|v| v.parse::<usize>().ok()).unwrap_or(self.num("main/ListParams", 0) as usize);
        let tri_or = |k: &str, d: bool| Self::site_tri(site, k).unwrap_or(d);
        let ssl = !matches!(site.conn_type(), crate::sites::ConnType::Ftp | crate::sites::ConnType::Sftp);
        let custom_ip = (self.opt("main/CustomIPOn", false) || tri_or("ForceIP", false))
            .then(|| self.settings.ini.get("main", "CustomIP").and_then(|v| v.trim().parse().ok()))
            .flatten()
            .filter(|_| custom_ip_applies(self.opt("main/CustomIPNon21", false), site.port, ssl));
        let tweaks = crate::ftp::Tweaks {
            list_params: list_params[lp.min(list_params.len() - 1)].to_string(),
            list_cmd: sv("ListCmd").and_then(|v| v.parse().ok()).unwrap_or(0),
            no_feat: tri_or("NoFeat", false),
            site_ip_pasv: tri_or("SiteIPPasv", false),
            port_range: self.opt("main/LPR", false).then(|| (self.num("main/LoPort", 1024) as u16, self.num("main/HiPort", 2048) as u16)),
            custom_ip,
            appe: tri_or("APPE", self.opt("main/APPE", false)),
            resume: sv("Resume").and_then(|v| v.parse().ok()).unwrap_or(0),
            // Einstellungen > Verbindung: TCP-Keepalive, Puffer (Seite vor global), QoS
            sock: crate::net::SockOpts {
                keepalive: self.opt("main/TCPKAOn", true).then(|| std::time::Duration::from_secs(self.num("main/TCPKA", 120).max(1) as u64 * 60)),
                send_buf: crate::net::buf_size(sv("SBS").and_then(|v| v.parse().ok()).unwrap_or(self.num("main/SBS", 0) as usize)),
                recv_buf: crate::net::buf_size(sv("RBS").and_then(|v| v.parse().ok()).unwrap_or(self.num("main/RBS", 8) as usize)),
                qos: self.num("main/QoS", 0) == 1,
            },
            // Einstellungen > Proxy, Seite > Allgemein > Proxy-Server
            proxy: pick_proxy(&crate::proxy::decode(self.settings.ini.get_or("main", "Proxies", "")), Self::site_val(site, "proxy").as_deref(), self.settings.ini.get_or("main", "ProxyDefault", "")),
            // Einstellungen > Übertragung > Kompression (MODE Z), Seite vor global
            z_list: tri_or("ZList", self.opt("comp/List", true)),
            z_down: tri_or("ZDown", self.opt("comp/Down", true)),
            z_up: tri_or("ZUp", self.opt("comp/Up", true)),
            z_not_lan: self.opt("comp/Lan", true),
            // Seite > SSL
            ccc: sv("CCC").as_deref() == Some("1"),
            no_fp_data: sv("NoFpData").as_deref() == Some("1"),
            tls_ciphers: sv("ssl_ciphers").unwrap_or_default(),
            // Einstellungen > Verbindung > Zeichensatz, Seite vor global
            charset: crate::charset::Charset::from_index(sv("CPIdx").and_then(|v| v.parse().ok()).unwrap_or(self.num("main/CP", 0) as usize)),
            strict_cp: tri_or("StrictCP", false),
            // Einstellungen > Keep Alives > "NOOP während der Übertragung", Seite vor global
            noop_xfer: tri_or("NoopXfer", self.opt("main/KAXfer", false)).then(|| std::time::Duration::from_secs(self.num("main/Idle Time", 120).max(5) as u64)),
            account: sv("account").unwrap_or_default(),
            secure_list: sv("SecList").map(|v| v == "1").unwrap_or(true),
            secure_xfer: sv("SecXfer").map(|v| v == "1").unwrap_or(true),
            stall: self.opt("main/StallOn", true).then(|| std::time::Duration::from_secs(self.num("main/TSTO", 60).max(5) as u64)),
            post_login: sv("cmd").map(|c| c.split("\\n").map(str::to_string).collect()).unwrap_or_default(),
            bind_ip: crate::net::resolve_bind(sv("Bind").as_deref(), self.settings.ini.get("main", "BindIP")),
        };
        ConnectSpec {
            site: site.clone(),
            timeout: self.settings.connect_timeout(),
            retries,
            retry_delay,
            keepalive,
            ka_cmd,
            ka_stop: if self.opt("main/KAStopOn", false) { self.num("main/KALV", 30) as u64 } else { 0 },
            passive_default: self.num("main/PASVDefault", 0) == 0,
            tweaks,
            // Einstellungen > Verbindung > Ordner-Cache, Seite > Optionen > "Ordner zwischenspeichern"
            cache_on: Self::site_tri(site, "CacheDirs").unwrap_or(self.opt("main/CacheOn", true)),
            cache_expire: self.opt("main/CacheExpOn", false).then(|| std::time::Duration::from_secs(self.num("main/ECA", 30).max(1) as u64 * 60)),
            cache_refresh: self.opt("main/CacheRefresh", false),
            sftp_algos: self.sftp_algos(site),
            sftp_compress_not_lan: self.opt("comp/SftpLan", true),
            email: self.settings.email(),
            trusted: old.iter().chain(&once).cloned().collect(),
            ssh_trust: remote::SshTrust { known: self.paths.known_hosts(), old, once, learned: self.learned.clone() },
        }
    }

    pub fn disconnect(&mut self, i: usize) {
        let pane = &mut self.panes[i];
        if let Some(r) = pane.remote.as_mut() {
            if let Some(h) = r.handle.as_ref() {
                h.abort.set();
                let _ = h.tx.send(Cmd::Disconnect);
            }
        }
        // Die linke Seite fällt auf den lokalen Browser zurück, außer sie wurde per Haus-Knopf
        // bewusst zum Remote Browser gemacht; die rechte bleibt remote.
        if i == 0 && pane.id == 0 && !pane.pinned_remote {
            pane.to_local();
            self.load_local(i);
        }
    }

    /// Haus- bzw. Kugel-Knopf: Seite zwischen lokalem und Remote Browser umschalten.
    pub fn toggle_browser(&mut self, i: usize) {
        if self.panes[i].is_remote() {
            if let Some(h) = self.panes[i].session() {
                h.abort.set();
                let _ = h.tx.send(Cmd::Disconnect);
            }
            self.panes[i].to_local();
            self.load_local(i);
        } else {
            self.panes[i].to_remote();
        }
        self.active = i;
    }

    fn ctx_clone(&self) -> egui::Context {
        crate::style::CTX.get().cloned().expect("context")
    }

    /// Zwischenablage überwachen: neue FTP/SFTP-URL verbinden, mit Auto Übertragung die Datei holen.
    fn clip_watch(&mut self) {
        if !self.clip_mon {
            return;
        }
        let seq = crate::clip::sequence();
        if seq == self.clip_seq {
            return;
        }
        self.clip_seq = seq;
        let Some((dir, file)) = crate::clip::read_text().and_then(|t| clip_url(&t)) else { return };
        let Some(site) = site_from_url(&dir) else { return };
        let i = if self.panes[1].is_remote() || !self.panes[0].is_remote() { 1 } else { 0 };
        self.log(LogKind::Info, format!("{} {dir}{}", colon("Clipboard"), file.clone().unwrap_or_default()));
        self.clip_pending = if self.clip_auto { file.map(|f| (i, f)) } else { None };
        self.connect(i, site);
    }

    /// Kontextmenü > In Warteschlange aufnehmen: Operation auf `name` im Ordner der Seite.
    pub fn queue_op(&mut self, i: usize, name: &str, is_dir: bool, op: remote::QueueOp) {
        let p = &self.panes[i];
        let path = if p.is_remote() { remote::remote_join(&p.path, name) } else { format!("{}\\{name}", p.path.trim_end_matches('\\')) };
        let id = self.next_id;
        self.next_id += 1;
        let site = self.site_of_pane(i);
        let pid = self.panes[i].id;
        self.queue.push(QueueItem { id, kind: QKind::Op(op.clone()), name: name.to_string(), src_pane: pid, dst_pane: pid, src: path, dst: op.label(), size: 0, is_dir, status: QStatus::Pending, remark: String::new(), src_site: site.clone(), dst_site: site });
    }

    /// Übertragen als / In Warteschlange als: wie Übertragen, aber unter neuem Namen.
    pub fn transfer_as(&mut self, i: usize, queue_only: bool, old: &str, new: &str) {
        let before = self.next_id;
        self.transfer_selected(i, true);
        for q in self.queue.iter_mut().filter(|q| q.id >= before && q.name == old) {
            let sep = if q.dst.contains('\\') && !q.dst.contains('/') { '\\' } else { '/' };
            if let Some((dir, _)) = q.dst.rsplit_once(sep) {
                q.dst = format!("{dir}{sep}{new}");
            }
        }
        if !queue_only {
            self.queue_running = true;
        }
    }

    /// Bearbeiten und Hochladen: lokale Datei bearbeiten, jedes Speichern geht auf die
    /// verbundene Gegenseite in deren aktuellen Ordner.
    fn edit_and_upload(&mut self, i: usize) {
        let o = 1 - i;
        if self.panes[i].is_remote() || !self.panes[o].connected() {
            self.log(LogKind::Error, tr("Not connected"));
            return;
        }
        let site = self.panes[o].remote.as_ref().map(|r| r.site.display_path()).unwrap_or_default();
        for e in self.panes[i].selected_entries().into_iter().filter(|e| !e.is_dir) {
            let local = PathBuf::from(format!("{}\\{}", self.panes[i].path.trim_end_matches('\\'), e.name));
            let remote_path = remote::remote_join(&self.panes[o].path, &e.name);
            let mtime = std::fs::metadata(&local).and_then(|m| m.modified()).ok();
            self.edits.push(RemoteEdit { pane_id: self.panes[o].id, site: site.clone(), remote: remote_path, local: local.clone(), mode: OpenMode::Edit, job: None, downloaded: true, mtime, synced: mtime });
            let k = self.edits.len() - 1;
            self.launch_edit(k);
        }
        if self.opt("main/REShow", true) {
            self.dialogs.push(Dialog::ActiveEdits);
        }
    }

    /// Planen um: zur Startzeit die Warteschlange starten, zur Endzeit anhalten.
    fn sched_tick(&mut self) {
        let Some((start, oc, end)) = self.sched else { return };
        let now = chrono::Local::now().naive_local();
        if now >= start && !self.queue_running && end.is_none_or(|(e, _)| now < e) {
            self.on_complete = oc;
            self.queue_running = true;
            self.log(LogKind::Info, tr("Scheduled queue started"));
            self.sched = end.map(|e| (chrono::NaiveDateTime::MAX, oc, Some(e)));
            if end.is_none() {
                self.sched = None;
            }
        }
        if let Some((e, act)) = end {
            if now >= e {
                self.sched = None;
                self.queue_running = false;
                for p in &self.panes {
                    if let Some(h) = p.session() {
                        h.abort.set();
                    }
                }
                self.log(LogKind::Info, tr("Scheduled queue stopped"));
                self.on_complete = act;
                self.queue_complete_action();
            }
        }
    }

    fn save_marked(&self) {
        let _ = std::fs::write(self.paths.file("MarkedList.txt"), self.marked.export());
    }

    /// Seite für Serverwerkzeuge (Speicherplatz, Suche): die aktive, sonst die andere, wenn verbunden.
    pub fn scan_pane(&self) -> Option<usize> {
        [self.active, 1 - self.active].into_iter().find(|&i| self.panes[i].connected())
    }

    /// Läuft gerade etwas, das einen schnelleren Takt braucht?
    pub fn busy(&self) -> bool {
        self.progress.is_some()
            || self.sched.is_some()
            || self.dialogs.iter().any(|d| matches!(d, Dialog::Countdown { .. }))
            || self.panes.iter().any(|p| p.remote.as_ref().is_some_and(|r| r.busy || r.status == RStatus::Connecting))
    }

    /// Wert "abschnitt/schlüssel" aus der ini
    fn ini_val(ini: &crate::data::Ini, k: &str) -> Option<String> {
        let (s, key) = k.split_once('/').unwrap_or(("main", k));
        ini.get(s, key).map(str::to_string)
    }

    /// Automatische Update-Prüfung: Ergebnis still, Fenster nur bei Neuem. Läuft Fileject lange
    /// durch, stündlich nachsehen, ob nach update/Days Tagen wieder eine fällig ist.
    fn update_tick(&mut self) {
        if self.update_next.is_some_and(|t| Instant::now() >= t) {
            self.update_next = Some(Instant::now() + UPDATE_LOOK);
            if !self.dialogs.iter().any(|d| matches!(d, Dialog::LiveUpdate(_))) {
                self.update_check_auto(chrono::Utc::now().timestamp(), false);
            }
        }
        if let Some(st) = &self.bg_update {
            let phase = st.lock().unwrap().phase.clone();
            match phase {
                crate::liveupdate::Phase::Checking => {}
                crate::liveupdate::Phase::Found(_) => {
                    let st = self.bg_update.take().unwrap();
                    let ini = &self.settings.ini;
                    let cfg = crate::liveupdate::Cfg::from(|k| Self::ini_val(ini, k));
                    self.dialogs.push(Dialog::LiveUpdate(Box::new(crate::liveupdate::Dlg { st, cfg, kind: crate::update::kind_of(&self.paths.exe_dir) })));
                }
                crate::liveupdate::Phase::Failed(e) => {
                    self.log(LogKind::Info, format!("LiveUpdate: {e}"));
                    self.bg_update = None;
                }
                _ => self.bg_update = None,
            }
        }
    }

    /// Beim Start: Reste früherer Updates weg, dann im Hintergrund prüfen. Nicht beim Start durch
    /// den Zeitplan (-runqueue), dort sitzt niemand vor dem Fenster.
    pub fn update_on_start(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            crate::update::clean_old(&exe);
        }
        if std::env::var_os("FILEJECT_RUNQUEUE").is_some() {
            return;
        }
        self.update_next = Some(Instant::now() + UPDATE_LOOK);
        self.update_check_auto(chrono::Utc::now().timestamp(), true);
    }

    /// Prüfung im Hintergrund, wenn eingeschaltet: beim Start immer, sonst nur, wenn fällig.
    fn update_check_auto(&mut self, now: i64, start: bool) {
        let kind = crate::update::kind_of(&self.paths.exe_dir);
        let ini = &self.settings.ini;
        let get = |k: &str| Self::ini_val(ini, k);
        let go = if start { crate::liveupdate::auto_on(get, kind) } else { crate::liveupdate::auto_due(get, kind, now) };
        if !go || self.bg_update.is_some() {
            return;
        }
        let cfg = crate::liveupdate::Cfg::from(|k| Self::ini_val(ini, k));
        let Some(ctx) = crate::style::CTX.get().cloned() else { return };
        self.settings.ini.set("update", "Last", now.to_string());
        self.settings.save();
        self.bg_update = Some(crate::liveupdate::start_check(cfg, ctx));
    }

    /// Fenster Optionen > SSH-Schlüsselverwaltung.
    pub fn ssh_view(&self) -> crate::sshview::SshView {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let at = crate::sshkeys::keys::Places {
            keys: self.paths.ssh_keys(),
            ssh: home.join(".ssh"),
            known: self.paths.known_hosts(),
            home,
            user: std::env::var("USERNAME").unwrap_or_default(),
            sites: self.key_users(),
        };
        let get = |k: &str| self.settings.ini.get_or("main", k, "").to_string();
        let mut v = crate::sshview::SshView::new(std::sync::Arc::new(crate::sshkeys::files::WinFs), at, &self.paths.exe_dir, &get("SshFolders"), &get("SshColumns"));
        v.set_trusted(self.trusted_list());
        v
    }

    /// Schlüsseldatei und Name jeder Seite, die eine nutzt.
    fn key_users(&self) -> Vec<(PathBuf, String)> {
        self.sites.sites.iter().filter(|s| !s.key_file.trim().is_empty()).map(|s| (PathBuf::from(&s.key_file), s.name.clone())).collect()
    }

    /// Angenommene Fingerabdrücke mit ihrem Host.
    pub fn trusted_list(&self) -> Vec<crate::sshview::Trusted> {
        let hosts = crate::data::trusted_hosts(&self.paths);
        self.trusted.iter().map(|fp| crate::sshview::Trusted { host: hosts.get(fp).map(|h| h.0.clone()).unwrap_or_default(), fingerprint: fp.clone() }).collect()
    }

    /// Was die SSH-Schlüsselverwaltung vom Programm will.
    pub fn ssh_request(&mut self, v: &mut crate::sshview::SshView, r: crate::sshview::Request) {
        use crate::sshview::Request;
        match r {
            Request::Forget(fp) => {
                self.trusted.retain(|t| *t != fp);
                self.save_trusted();
            }
            Request::Renamed(old, new) => {
                let sites = self.sites.sites.iter_mut().chain(self.panes.iter_mut().filter_map(|p| p.remote.as_mut()).map(|r| &mut r.site));
                let mut any = false;
                for s in sites {
                    if let Some(f) = crate::sshview::renamed_key_file(&s.key_file, &old, &new) {
                        s.key_file = f;
                        any = true;
                    }
                }
                if any {
                    self.save_sites();
                }
                v.set_sites(self.key_users());
                v.set_trusted(self.trusted_list());
            }
            Request::SaveFolders(f) => {
                self.settings.ini.set("main", "SshFolders", f.join("|"));
                self.settings.save();
            }
            Request::SaveWidths(w) => {
                self.settings.ini.set("main", "SshColumns", crate::sshview::widths_text(&w));
                self.settings.save();
            }
        }
    }

    /// Hostschlüssel, die ein alter Fingerabdruck bestätigt hat, nach `known_hosts` übernehmen.
    fn take_learned(&mut self) {
        let new = std::mem::take(&mut *self.learned.lock().unwrap());
        for k in new {
            match crate::sshkeys::known_hosts::learn(&crate::sshkeys::files::WinFs, &self.paths.known_hosts(), &k) {
                Ok(()) => crate::data::forget_ssh(&self.paths, &mut self.trusted, &k.host, &k.sha256),
                Err(e) => self.log(LogKind::Error, e),
            }
        }
    }

    pub fn poll(&mut self) {
        self.take_learned();
        self.update_tick();
        for i in 0..2 {
            let mut events = Vec::new();
            if let Some(h) = self.panes[i].session() {
                while let Ok(e) = h.rx.try_recv() {
                    events.push(e);
                }
            }
            for e in events {
                self.on_event(i, e);
            }
        }
        self.pump_queue();
        self.clip_watch();
        self.sched_tick();
        for a in take_due_countdowns(&mut self.dialogs, Instant::now()) {
            self.apply(a);
        }
        if self.edits_checked.elapsed() >= std::time::Duration::from_secs(1) {
            self.edits_checked = Instant::now();
            self.check_edits();
        }
    }

    // ---------- remote files opened locally ----------

    fn cache_file(&self, site: &Site, remote_path: &str) -> PathBuf {
        cache_path(&self.paths.data_dir.join("Cache"), &site.host, site.port, remote_path)
    }

    /// Ansehen, Öffnen oder Bearbeiten der markierten Remote-Dateien: erst in den Cache holen.
    fn remote_open(&mut self, i: usize, mode: OpenMode) {
        let Some(site) = self.panes[i].remote.as_ref().filter(|_| self.panes[i].connected()).map(|r| r.site.clone()) else { return };
        let dir = self.panes[i].path.clone();
        let pane_id = self.panes[i].id;
        for e in self.panes[i].selected_entries().into_iter().filter(|e| !e.is_dir) {
            let remote_path = remote::remote_join(&dir, &e.name);
            self.edit_remote(i, &site, pane_id, remote_path, e.size, mode);
        }
    }

    /// Eine Remote-Datei zum Ansehen/Bearbeiten in den Cache holen und danach beobachten.
    fn edit_remote(&mut self, i: usize, site: &Site, pane_id: u8, remote_path: String, size: u64, mode: OpenMode) {
        {
            let local = self.cache_file(site, &remote_path);
            // Liegen in der Kopie noch Änderungen, die nicht auf dem Server sind, würde ein
            // erneuter Download sie überschreiben
            let now = std::fs::metadata(&local).and_then(|m| m.modified()).ok();
            if self.edits.iter().any(|e| e.local == local && !copy_is_disposable(e.job.is_some(), e.downloaded, e.synced, now)) {
                self.log(LogKind::Error, format!("{} {}", colon("Changes not uploaded, local copy kept"), local.display()));
                return;
            }
            if let Some(p) = local.parent() {
                if let Err(err) = std::fs::create_dir_all(p) {
                    self.log(LogKind::Error, format!("{}: {err}", p.display()));
                    return;
                }
            }
            if !self.cache_made.contains(&local) {
                self.cache_made.push(local.clone());
            }
            let id = self.next_id;
            self.next_id += 1;
            // Dieselbe Datei nicht doppelt beobachten.
            self.edits.retain(|x| !(x.pane_id == pane_id && x.remote == remote_path));
            self.edits.push(RemoteEdit { pane_id, site: site.display_path(), remote: remote_path.clone(), local: local.clone(), mode, job: Some(id), downloaded: false, mtime: None, synced: None });
            if mode == OpenMode::Edit {
                // Einstellungen > Anzeigen und Bearbeiten: Verlauf und Fenster "Aktive Bearbeitungen"
                if self.opt("main/REHist", true) {
                    self.edit_history_add(&site.display_path(), &remote_path);
                }
                if self.opt("main/REShow", true) && !self.dialogs.iter().any(|d| matches!(d, Dialog::ActiveEdits)) {
                    self.dialogs.push(Dialog::ActiveEdits);
                }
            }
            let mut prefs = self.transfer_prefs_for(&QKind::Download, Some(site));
            prefs.exists = crate::exists::DirRules::always(crate::exists::Act::Overwrite);
            prefs.case = 0;
            let job = Job { id, dir: Direction::Download, local, remote: remote_path, is_dir: false, size };
            self.panes[i].send(Cmd::Job(job, prefs));
        }
    }

    /// Bearbeitung `e` ist vorbei: Kopie löschen, wenn ihr Stand auf dem Server ist, sonst
    /// behalten, aus der Löschliste nehmen und den Pfad melden.
    fn release_cache_copy(&mut self, e: &RemoteEdit) {
        if !self.cache_made.contains(&e.local) {
            return;
        }
        let now = std::fs::metadata(&e.local).and_then(|m| m.modified()).ok();
        if copy_is_disposable(e.job.is_some(), e.downloaded, e.synced, now) {
            remove_cache_copies(std::slice::from_ref(&e.local), &self.paths.data_dir.join("Cache"));
        } else {
            self.log(LogKind::Info, format!("{} {}", colon("Changes not uploaded, local copy kept"), e.local.display()));
        }
        self.cache_made.retain(|p| *p != e.local);
    }

    /// Werkzeuge > Bearbeitungsverlauf, neueste zuerst ("Seite\tPfad").
    pub fn edit_history(&self) -> Vec<String> {
        self.settings.ini.get_or("main", "EditHistory", "").lines().filter(|l| !l.is_empty()).map(str::to_string).collect()
    }

    fn edit_history_add(&mut self, site: &str, remote: &str) {
        let h = history_push(self.edit_history(), &format!("{site}\t{remote}"), 20);
        self.settings.ini.set("main", "EditHistory", h.join("\n"));
        self.settings.save();
    }

    /// Programm zum Ansehen oder Bearbeiten: Dateizuordnung, sonst die Voreinstellung.
    /// Dateizuordnungen; ältere Einträge unter main/Assoc werden übernommen.
    pub fn assocs(&self) -> Vec<crate::assoc::Assoc> {
        crate::assoc::load(self.settings.ini.get("main", "FileAssoc"), self.settings.ini.get_or("main", "Assoc", ""))
    }

    fn program_for(&self, name: &str, edit: bool) -> String {
        crate::assoc::program_for(&self.assocs(), name, edit).unwrap_or_else(|| if edit { self.settings.editor() } else { self.settings.ini.get_or("main", "view", "notepad.exe").to_string() })
    }

    /// Interner Editor oder Programm? Dateizuordnung zuerst, sonst Standard-Betrachter/-Editor.
    pub fn uses_internal(&self, name: &str, edit: bool) -> bool {
        match crate::assoc::program_for(&self.assocs(), name, edit) {
            Some(p) => p == crate::assoc::INTERNAL,
            None => self.num(if edit { "main/EditWith" } else { "main/ViewWith" }, 0) == 0,
        }
    }

    /// Datei mit dem eingestellten Programm öffnen. Ein Pfad in Anführungszeichen (aus dem Explorer kopiert) zählt auch.
    fn open_with(&mut self, path: &str, edit: bool) {
        let program = self.program_for(name_of(path), edit);
        if let Err(e) = std::process::Command::new(program.trim().trim_matches('"')).arg(path).spawn() {
            self.log(LogKind::Error, format!("{program}: {e}"));
        }
    }

    /// Lokale Datei im internen Editor öffnen.
    fn open_internal(&mut self, path: &str, edit: bool) {
        let ed = crate::editor::TextEditor::with_prefs(Some(PathBuf::from(path)), self.editor_prefs(), !edit, String::new());
        self.dialogs.push(Dialog::Editor(Box::new(ed)));
    }

    /// Einstellungen > Interner Editor.
    pub fn editor_prefs(&self) -> crate::editor::EditorPrefs {
        crate::editor::EditorPrefs {
            wrap: self.opt("edit/Wrap", false),
            utf8: self.num("edit/Enc", 0) == 0,
            font: self.num("edit/Font", 13).clamp(8, 40) as f32,
            fg: self.chosen_color("edit/Fg"),
            bg: self.chosen_color("edit/Bg"),
            warn_kb: if self.opt("edit/WarnOn", true) { self.num("edit/WarnKB", 10240).max(0) as u64 } else { 0 },
        }
    }

    fn launch_edit(&mut self, k: usize) {
        let (path, mode) = (self.edits[k].local.to_string_lossy().into_owned(), self.edits[k].mode);
        // Interner Editor wie bei WinSCP, solange keine Dateizuordnung ein Programm nennt.
        // Speichern schreibt die Cache-Datei, check_edits lädt sie dann wieder hoch.
        let edit = mode == OpenMode::Edit;
        if mode != OpenMode::Open && self.uses_internal(name_of(&path), edit) {
            let extra = format!("{} - {}", self.edits[k].remote, self.edits[k].site);
            let local = self.edits[k].local.clone();
            let ed = crate::editor::TextEditor::with_prefs(Some(local.clone()), self.editor_prefs(), !edit, extra);
            self.dialogs.push(Dialog::Editor(Box::new(ed)));
            // Nur ansehen: der Text steht jetzt im Editor, die Kopie wird nicht mehr gebraucht
            if !edit {
                remove_cache_copies(std::slice::from_ref(&local), &self.paths.data_dir.join("Cache"));
                self.cache_made.retain(|p| *p != local);
            }
            return;
        }
        match mode {
            OpenMode::View => self.open_with(&path, false),
            OpenMode::Edit => self.open_with(&path, true),
            OpenMode::Open => open_path(&path),
        }
    }

    /// Ein Download oder Rückupload einer geöffneten Datei ist fertig. `true`, wenn der Job
    /// zu einer geöffneten Datei gehörte.
    fn edit_job_done(&mut self, id: u64, ok: bool, msg: &str) -> bool {
        let Some(k) = self.edits.iter().position(|x| x.job == Some(id)) else { return false };
        self.progress = None;
        self.edits[k].job = None;
        let mtime = std::fs::metadata(&self.edits[k].local).and_then(|m| m.modified()).ok();
        if !self.edits[k].downloaded {
            if ok {
                self.edits[k].downloaded = true;
                self.edits[k].mtime = mtime;
                self.edits[k].synced = mtime;
                // Die bisherige Fassung bleibt auf dem Server liegen
                let assoc = crate::assoc::find(&self.assocs(), self.edits[k].remote.rsplit('/').next().unwrap_or_default(), true).cloned();
                let backup = assoc.map(|a| a.backup).unwrap_or_else(|| self.opt("main/REBackup", false));
                if self.edits[k].mode == OpenMode::Edit && backup {
                    let src = self.edits[k].local.clone();
                    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let dir = self.paths.data_dir.join("EditBackup");
                    let dst = dir.join(format!("{} {name}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
                    if std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&src, &dst)).is_ok() {
                        self.log(LogKind::Info, format!("{} {}", colon("Backup copy"), dst.display()));
                    }
                }
                self.launch_edit(k);
                if self.edits[k].mode == OpenMode::View {
                    self.edits.remove(k);
                }
            } else {
                let r = self.edits.remove(k).remote;
                self.log(LogKind::Error, format!("{r}: {msg}"));
            }
        } else if ok {
            self.edits[k].mtime = mtime;
            self.edits[k].synced = mtime;
            let r = self.edits[k].remote.clone();
            self.log(LogKind::Success, format!("{} {r}", colon("Upload")));
            if self.opt("main/REHist", true) && self.opt("main/REHistUp", false) {
                let site = self.edits[k].site.clone();
                self.edit_history_add(&site, &r);
            }
            let pi = self.pane_by_id(self.edits[k].pane_id);
            self.refresh(pi);
        } else {
            let r = self.edits[k].remote.clone();
            self.log(LogKind::Error, format!("{} {r}: {msg}", colon("Upload")));
        }
        true
    }

    /// Geänderte Dateien wieder hochladen, solange dieselbe Seite verbunden ist.
    fn check_edits(&mut self) {
        for k in 0..self.edits.len() {
            let e = &self.edits[k];
            if !e.downloaded || e.job.is_some() {
                continue;
            }
            let now = std::fs::metadata(&e.local).and_then(|m| m.modified()).ok();
            if now.is_none() || now == e.mtime {
                continue;
            }
            let pi = self.pane_by_id(e.pane_id);
            let same_site = self.panes[pi].connected() && self.panes[pi].remote.as_ref().map(|r| r.site.display_path() == e.site).unwrap_or(false);
            if !same_site {
                let msg = format!("{}: {} ({})", e.remote, tr("Not connected"), e.site);
                self.edits[k].mtime = now;
                self.log(LogKind::Error, msg);
                continue;
            }
            // Einstellungen > Anzeigen und Bearbeiten > Aktion beim Speichern
            self.edits[k].mtime = now;
            let act = crate::assoc::find(&self.assocs(), self.edits[k].remote.rsplit('/').next().unwrap_or_default(), true).map(|a| a.on_save).unwrap_or(self.num("main/REAct", 1) as u8);
            match edit_on_save(act) {
                EditSave::Upload => self.edit_upload(k),
                EditSave::Ask => {
                    let (pid, r) = (self.edits[k].pane_id, self.edits[k].remote.clone());
                    self.ask(format!("{} {r}?", colon("Upload changed file")), Action::EditUpload(pid, r));
                }
                EditSave::Nothing => {
                    let r = self.edits[k].remote.clone();
                    self.log(LogKind::Info, format!("{} {r}", colon("File changed, not uploaded")));
                }
            }
        }
    }

    /// Beobachtete Datei `k` hochladen.
    fn edit_upload(&mut self, k: usize) {
        let pi = self.pane_by_id(self.edits[k].pane_id);
        if !self.panes[pi].connected() || self.edits[k].job.is_some() {
            return;
        }
        let site = self.panes[pi].remote.as_ref().map(|r| r.site.clone());
        let mut prefs = self.transfer_prefs_for(&QKind::Upload, site.as_ref());
        prefs.exists = crate::exists::DirRules::always(crate::exists::Act::Overwrite);
        prefs.case = 0;
        let id = self.next_id;
        self.next_id += 1;
        let e = &mut self.edits[k];
        e.job = Some(id);
        let size = std::fs::metadata(&e.local).map(|m| m.len()).unwrap_or(0);
        let job = Job { id, dir: Direction::Upload, local: e.local.clone(), remote: e.remote.clone(), is_dir: false, size };
        self.panes[pi].send(Cmd::Job(job, prefs));
    }

    fn on_event(&mut self, i: usize, e: Event) {
        match e {
            Event::Log(k, t) => {
                if matches!(k, LogKind::Reply) {
                    if let Some(r) = self.panes[i].remote.as_mut().filter(|r| r.status == RStatus::Connecting) {
                        r.login.push(t.clone());
                    }
                }
                let prefix = if matches!(k, LogKind::Command | LogKind::Reply) { log_prefix(i) } else { "" };
                self.log_side(k, format!("{prefix}{t}"), i == 1);
            }
            Event::Connected { cwd } => {
                self.ident_done(i);
                // Einstellungen > Anwendungen > Neue Sitzungen automatisch in PuTTY öffnen
                if self.opt("putty/Auto", false) {
                    let sftp = self.panes[i].remote.as_ref().is_some_and(|r| r.site.conn_type() == crate::sites::ConnType::Sftp);
                    if sftp || self.opt("putty/Telnet", false) {
                        self.putty_after_connect = Some(i);
                    }
                }
                if self.opt("Graph/COC", false) {
                    self.graph.clear(Instant::now());
                }
                let mut login = Vec::new();
                if let Some(r) = self.panes[i].remote.as_mut() {
                    r.status = RStatus::Connected;
                    login = std::mem::take(&mut r.login);
                }
                // Einstellungen > Optionen > "Login-Meldungen in eigenem Fenster"
                if self.opt("main/LoginPopup", false) && !login.is_empty() {
                    let title = self.panes[i].remote.as_ref().map(|r| r.site.name.clone()).unwrap_or_default();
                    self.dialogs.push(Dialog::Message { title, text: login_message(&login) });
                }
                // Einstellungen > Optionen > "Fileject-Fenster beim Verbinden aktivieren"
                if self.opt("main/ActOnConn", false) {
                    if let Some(ctx) = crate::style::CTX.get() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                crate::prefs::play(&self.settings.ini, 0);
                if let Some(site) = self.panes[i].remote.as_ref().map(|r| r.site.clone()) {
                    if Self::site_tri(&site, "SyncBrowse") == Some(true) {
                        self.sync_browse = true;
                    }
                    self.bump_site(&site, |o| {
                        let n: u64 = o.get("Connections").and_then(|v| v.parse().ok()).unwrap_or(0);
                        o.insert("Connections".into(), (n + 1).to_string());
                        o.insert("LastConnect".into(), format!("{:.10}", ole_now()));
                    });
                }
                self.panes[i].path = cwd.clone();
                self.panes[i].path_edit = cwd;
                let site = self.panes[i].remote.as_ref().map(|r| r.site.clone()).unwrap_or_default();
                if !site.local_path.is_empty() && Path::new(&site.local_path).is_dir() {
                    let o = self.other(i);
                    if !self.panes[o].is_remote() {
                        self.local_cd(o, site.local_path.clone());
                    }
                }
            }
            Event::ConnectFailed(msg) => {
                self.ident_done(i);
                if let Some(r) = self.panes[i].remote.as_mut() {
                    r.status = RStatus::Idle;
                    r.handle = None;
                    r.busy = false;
                }
                self.log(LogKind::Error, msg);
                if i == 0 && self.panes[0].id == 0 {
                    self.disconnect(0);
                }
            }
            Event::Trust(req) => {
                let site = self.panes[i].remote.as_ref().map(|r| r.site.clone()).unwrap_or_default();
                self.dialogs.push(Dialog::Trust { req, pane: i, site });
            }
            Event::Disconnected => {
                self.ident_done(i);
                crate::prefs::play(&self.settings.ini, if self.panes[i].connected() { 2 } else { 1 });
                if let Some(r) = self.panes[i].remote.as_mut() {
                    r.status = RStatus::Idle;
                    r.handle = None;
                    r.busy = false;
                }
                self.panes[i].entries.clear();
                self.panes[i].sel.clear();
                self.log(LogKind::Info, tr("Connection closed"));
                // Ihr JobDone kann mit der Sitzung verloren gehen
                for id in self.running_on(i) {
                    self.job_done(id, false, tr("Connection closed"));
                }
                if i == 0 && self.panes[0].id == 0 {
                    self.disconnect(0);
                }
            }
            Event::Listing { cwd, entries, raw } if self.clip_pending.as_ref().is_some_and(|(p, _)| *p == i) => {
                let (_, name) = self.clip_pending.take().unwrap_or_default();
                self.on_event(i, Event::Listing { cwd, entries, raw });
                let p = &mut self.panes[i];
                let base = usize::from(p.has_parent());
                if let Some(k) = p.entries.iter().position(|e| e.name == name) {
                    p.sel = [k + base].into();
                    self.transfer_selected(i, false);
                }
            }
            Event::Listing { cwd, entries, raw } if self.putty_after_connect == Some(i) => {
                self.putty_after_connect = None;
                self.on_event(i, Event::Listing { cwd, entries, raw });
                self.open_putty(i);
            }
            Event::Listing { cwd, entries, raw } => {
                let pane = &mut self.panes[i];
                let same = pane.path == cwd;
                if !same {
                    if !pane.path.is_empty() {
                        let old = pane.path.clone();
                        pane.history.retain(|h| h != &old);
                        pane.history.insert(0, old);
                        pane.history.truncate(20);
                    }
                    pane.focus = 0;
                }
                pane.path = cwd.clone();
                pane.path_edit = cwd;
                pane.set_entries(entries, same);
                if let Some(r) = pane.remote.as_mut() {
                    r.raw = raw;
                }
            }
            Event::Error(msg) => {
                self.panes[i].error = Some(msg);
            }
            Event::Busy(b) => {
                if let Some(r) = self.panes[i].remote.as_mut() {
                    r.busy = b;
                }
                if !b {
                    self.idle_since = Instant::now();
                }
            }
            Event::JobStart { id } => {
                self.progress = Some(Progress { id, file: String::new(), done: 0, total: 0, started: Instant::now(), first_done: 0 });
            }
            Event::Progress { id, file, done, total } => {
                if let Some(p) = self.progress.as_mut().filter(|p| p.id == id) {
                    if p.file != file {
                        p.file = file;
                        p.started = Instant::now();
                        p.first_done = done;
                    }
                    p.done = done;
                    p.total = total;
                }
            }
            Event::ExistsAsk { id, info, reply } => {
                self.restore_for_confirm();
                self.dialogs.push(Dialog::Exists(Box::new(crate::dialogs::ExistsDlg { id, info: *info, reply: Some(reply), pane: i })));
            }
            Event::JobDone { id, ok, msg } => {
                // Schon beim Abriss abgeschlossen
                if !self.queue.iter().any(|q| q.id == id && q.status != QStatus::Active) {
                    self.job_done(id, ok, msg);
                }
            }
            Event::Skipped { id, src, dst } => {
                if let Some(kind) = self.queue.iter().find(|q| q.id == id).map(|q| q.kind.clone()) {
                    self.xfer_log(&kind, crate::logs::Outcome::Skipped, &src, &dst, 0);
                }
            }
            Event::Tree { id, files, dirs } => self.expand_fxp_tree(id, files, dirs),
            Event::ScanDir { id, path, entries } => {
                let today = chrono::Local::now().date_naive();
                for d in self.dialogs.iter_mut() {
                    match d {
                        Dialog::Space(s) if s.running == Some(id) => s.add(&path, &entries),
                        Dialog::Find(f) if f.running == Some(id) => f.add(&path, &entries, today),
                        _ => {}
                    }
                }
            }
            Event::ScanDone { id, ok, msg } => {
                for d in self.dialogs.iter_mut() {
                    match d {
                        Dialog::Space(s) if s.running == Some(id) => {
                            s.running = None;
                            s.status = if ok { tr("Done") } else { msg.clone() };
                        }
                        Dialog::Find(f) if f.running == Some(id) => {
                            f.running = None;
                            f.status = if ok { format!("{} {}", colon("Items found"), f.hits.len()) } else { msg.clone() };
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Aufträge, die gerade über die Verbindung von Seite `i` laufen.
    fn running_on(&self, i: usize) -> Vec<u64> {
        let queue = self.queue.iter().filter(|q| q.status == QStatus::Active).map(|q| {
            let at_target = match q.kind {
                QKind::Upload => true,
                QKind::Fxp => self.relays.uploading(q.id),
                QKind::Download | QKind::Op(_) => false,
            };
            (if at_target { q.dst_pane } else { q.src_pane }, q.id)
        });
        let edits = self.edits.iter().filter_map(|e| Some((e.pane_id, e.job?)));
        queue.chain(edits).filter(|(pane, _)| self.pane_by_id(*pane) == i).map(|(_, id)| id).collect()
    }

    fn job_done(&mut self, id: u64, ok: bool, msg: String) {
        if self.edit_job_done(id, ok, &msg) {
            return;
        }
        match self.relays.on_done(id, ok) {
            crate::relay::Next::Upload(tmp) => {
                // Indirekt: Zwischendatei jetzt zum Zielserver
                if let Some(item) = self.queue.iter().find(|q| q.id == id).cloned() {
                    let di = self.pane_by_id(item.dst_pane);
                    let dsite = self.panes[di].remote.as_ref().map(|r| r.site.clone());
                    let prefs = self.transfer_prefs_for(&QKind::Upload, dsite.as_ref());
                    let job = Job { id, dir: Direction::Upload, local: tmp, remote: item.dst.clone(), is_dir: false, size: item.size };
                    self.panes[di].send(Cmd::Job(job, prefs));
                    return;
                }
            }
            crate::relay::Next::Finish(tmp) => {
                let _ = std::fs::remove_file(tmp);
            }
            crate::relay::Next::NotRelay => {}
        }
        self.progress = None;
        let Some(pos) = self.queue.iter().position(|q| q.id == id) else { return };
        let item = self.queue[pos].clone();
        if ok {
            self.queue.remove(pos);
            self.retries.remove(&id);
            self.xfer_log(&item.kind, crate::logs::Outcome::Ok, &item.src, &item.dst, item.size);
            // Refresh the side that received the files.
            let dst = self.pane_by_id(item.dst_pane);
            self.refresh(dst);
            self.count_bytes(&item);
        } else {
            crate::prefs::play(&self.settings.ini, 7);
            // Preferences > Transfer > Retry Failed Transfers.
            let allowed = match item.kind {
                QKind::Upload => self.num("main/RF_UPLD", 3),
                QKind::Download => self.num("main/RF_DNLD", 3),
                QKind::Fxp => self.num("main/RF_FXP", 0),
                QKind::Op(_) => 0,
            } as u32;
            let done = self.retries.entry(id).or_insert(0);
            let aborted = msg == tr("Transfer aborted");
            if *done < allowed && !aborted {
                *done += 1;
                let n = *done;
                self.log(LogKind::Info, format!("{} ({n}/{allowed}): {}", tr("Try failed transfers again"), item.name));
                let mut it = self.queue.remove(pos);
                it.status = QStatus::Pending;
                it.remark = format!("{} {n}", tr("Try failed transfers again"));
                if self.opt("main/MvFail2Btm", false) {
                    self.queue.push(it);
                } else {
                    self.queue.insert(pos, it);
                }
            } else if self.opt("main/RmFailed", false) {
                self.queue.remove(pos);
                self.log(LogKind::Error, format!("{}: {msg}", item.name));
                self.xfer_log(&item.kind, crate::logs::Outcome::Failed(msg), &item.src, &item.dst, item.size);
            } else {
                self.xfer_log(&item.kind, crate::logs::Outcome::Failed(msg.clone()), &item.src, &item.dst, item.size);
                self.queue[pos].status = QStatus::Failed;
                self.queue[pos].remark = msg;
            }
        }
        if self.stop_after_current {
            self.stop_after_current = false;
            self.queue_running = false;
        }
        // Einstellungen > Übertragung > "Ungenutzte Verbindungen trennen": was die
        // Warteschlange selbst verbunden hat und nicht mehr braucht
        if self.queue_running && self.opt("main/CloseUnused", true) {
            let open: Vec<(usize, String)> = (0..2).filter_map(|i| self.panes[i].remote.as_ref().filter(|r| r.status == RStatus::Connected).map(|r| (i, r.site.display_path()))).collect();
            let needed: Vec<String> = self.queue.iter().filter(|q| q.status != QStatus::Failed).flat_map(|q| [q.src_site.clone(), q.dst_site.clone()]).collect();
            for i in unused_auto_panes(&open, &needed, &self.auto_connected) {
                self.log(LogKind::Info, format!("{} {}", colon("Disconnect idle servers while transferring"), open.iter().find(|(p, _)| *p == i).map(|(_, s)| s.as_str()).unwrap_or("")));
                self.disconnect(i);
            }
        }
        if self.queue_running && !self.queue.iter().any(|q| q.status == QStatus::Pending) {
            // "Run failed transfers once more at the end" once when the queue ends.
            if self.opt("main/ResetRetry", false) && !self.reset_retry_done && self.queue.iter().any(|q| q.status == QStatus::Failed) {
                self.reset_retry_done = true;
                for q in self.queue.iter_mut().filter(|q| q.status == QStatus::Failed) {
                    q.status = QStatus::Pending;
                    q.remark.clear();
                }
                return;
            }
            self.reset_retry_done = false;
            self.queue_running = false;
            self.log(LogKind::Success, tr("Queue complete"));
            self.xfer_summary();
            crate::prefs::play(&self.settings.ini, 3);
            // Einstellungen > Übertragung > "Fenster nach der Übertragung blinken lassen"
            if self.opt("main/Flash", false) {
                if let Some(ctx) = crate::style::CTX.get() {
                    if ctx.input(|i| i.viewport().focused) != Some(true) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                    }
                }
            }
            self.exists_all = None;
            if complete_needs_countdown(self.on_complete, self.opt("main/ShowConfirm", true)) {
                let text = format!("{}. {}", tr("Queue complete"), complete_label(self.on_complete));
                self.dialogs.push(Dialog::Countdown { text, until: Instant::now() + std::time::Duration::from_secs(30), then: Box::new(Action::QueueCompleteNow) });
                self.restore_for_confirm();
            } else {
                self.queue_complete_action();
            }
        }
        self.idle_since = Instant::now();
    }

    /// Per-site statistics (Site Manager > Statistics).
    fn bump_site(&mut self, site: &Site, f: impl FnOnce(&mut std::collections::HashMap<String, String>)) {
        if let Some(s) = self.sites.sites.iter_mut().find(|s| s.groups == site.groups && s.name == site.name && s.host == site.host) {
            let mut map: std::collections::HashMap<String, String> = s.other.iter().cloned().collect();
            f(&mut map);
            let mut v: Vec<(String, String)> = map.into_iter().collect();
            v.sort();
            s.other = v;
            self.save_sites();
        }
    }

    fn count_bytes(&mut self, item: &QueueItem) {
        let size = item.size;
        for &(src, key) in site_stat_keys(&item.kind) {
            let pi = self.pane_by_id(if src { item.src_pane } else { item.dst_pane });
            let Some(site) = self.panes[pi].remote.as_ref().map(|r| r.site.clone()) else { continue };
            self.bump_site(&site, |o| {
                let n: u64 = o.get(key).and_then(|v| v.parse().ok()).unwrap_or(0);
                o.insert(key.into(), (n + size).to_string());
            });
        }
        let kind = match item.kind {
            QKind::Download => crate::data::StatKind::Down,
            QKind::Upload => crate::data::StatKind::Up,
            QKind::Fxp => crate::data::StatKind::Fxp,
            QKind::Op(_) => return,
        };
        crate::data::stat_add(&mut self.settings.ini, kind, size, ole_now());
        self.settings.save();
    }

    fn queue_complete_action(&mut self) {
        match self.on_complete {
            1 => {
                for i in 0..2 {
                    if self.panes[i].connected() {
                        self.disconnect(i);
                    }
                }
            }
            2 => {
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            3 => {
                let _ = std::process::Command::new("shutdown").args(["/s", "/t", "60"]).spawn();
            }
            4 => {
                let _ = std::process::Command::new("shutdown").args(["/r", "/t", "60"]).spawn();
            }
            5 => {
                let _ = std::process::Command::new("shutdown").arg("/l").spawn();
            }
            6 => {
                let _ = std::process::Command::new("rundll32.exe").args(["powrprof.dll,SetSuspendState", "0,1,0"]).spawn();
            }
            7 => {
                let _ = std::process::Command::new("shutdown").arg("/h").spawn();
            }
            _ => {}
        }
    }

    // ---------- queue ----------

    /// Optionen > Regeln für vorhandene Dateien (exists.json, sonst aus main/FileExists).
    pub fn exists_rules(&self) -> crate::exists::AllRules {
        std::fs::read_to_string(self.paths.file("exists.json"))
            .ok()
            .and_then(|t| crate::exists::AllRules::decode(&t))
            .unwrap_or_else(|| crate::exists::AllRules::from_legacy(self.settings.ini.get_num("main", "FileExists", 1)))
    }

    fn transfer_prefs_for(&self, kind: &QKind, site: Option<&Site>) -> TransferPrefs {
        let mut p = self.transfer_prefs();
        // Regeln der Richtung; "für alle" aus der Rückfrage gilt bis die Warteschlange fertig ist
        let all = self.exists_rules();
        p.exists = match self.exists_all {
            Some(a) => crate::exists::DirRules::always(a),
            None => match kind {
                QKind::Upload => all.up,
                QKind::Download => all.down,
                QKind::Fxp | QKind::Op(_) => all.fxp,
            },
        };
        let (gkey, skey) = match kind {
            QKind::Upload => ("main/CaseUp", "CaseUp"),
            QKind::Download => ("main/CaseDown", "CaseDown"),
            QKind::Fxp | QKind::Op(_) => ("main/CaseFxp", "CaseFxp"),
        };
        p.case = site.and_then(|s| Self::site_val(s, skey)).and_then(|v| v.parse().ok()).unwrap_or(self.num(gkey, 0) as u8);
        p.skip = self.skip_rules_for(site);
        if let Some(s) = site {
            // Site > Transfer > Speed Limits override the global ones.
            if Self::site_val(s, "DSLOn").as_deref() == Some("1") {
                p.limit_down = Self::site_val(s, "DSL").and_then(|v| v.parse().ok()).unwrap_or(25);
            }
            if Self::site_val(s, "USLOn").as_deref() == Some("1") {
                p.limit_up = Self::site_val(s, "USL").and_then(|v| v.parse().ok()).unwrap_or(25);
            }
            let lan = s.host.parse::<std::net::IpAddr>().map(|ip| match ip {
                std::net::IpAddr::V4(v) => v.is_private() || v.is_loopback(),
                std::net::IpAddr::V6(v) => v.is_loopback(),
            }).unwrap_or(false);
            if lan && self.opt("main/SLLan", false) {
                p.limit_down = 0;
                p.limit_up = 0;
            }
        }
        p
    }

    /// Skip-Liste für eine Übertragung mit `site` (Schalter und eigene Liste der Seite).
    fn skip_rules_for(&self, site: Option<&Site>) -> Vec<crate::skip::SkipRule> {
        let global_on = self.settings.ini.get_num("SkipList", "Enabled", 0) == 1;
        let global = self.settings.ini.get_or("SkipList", "Entries", "");
        let site_on = site.and_then(|s| Self::site_tri(s, "SkipList"));
        let own = site.and_then(|s| Self::site_val(s, "SkipMasks")).unwrap_or_default();
        let mut rules = crate::skip::active_rules(global_on, global, site_on, &own);
        // Werkzeuge > Selektive Übertragung: aktiver Regelsatz hinter der Übersprungliste
        if let Some(set) = self.active_rule_set() {
            rules.extend(set.to_skip_rules());
        }
        rules
    }

    /// Regelsätze der selektiven Übertragung (seltrans.json).
    pub fn rule_sets(&self) -> Vec<crate::seltrans::RuleSet> {
        std::fs::read_to_string(self.paths.file("seltrans.json")).map(|t| crate::seltrans::decode(&t)).unwrap_or_default()
    }

    fn active_rule_set(&self) -> Option<crate::seltrans::RuleSet> {
        let name = self.settings.ini.get_or("main", "SelTrans", "");
        if name.is_empty() {
            return None;
        }
        self.rule_sets().into_iter().find(|s| s.name == name)
    }

    fn transfer_prefs(&self) -> TransferPrefs {
        let exists = self.exists_rules().down;
        TransferPrefs {
            mode: self.settings.transfer_mode(),
            ascii_exts: self.settings.ascii_exts(),
            exists,
            limit_down: self.settings.speed_limit_down(),
            limit_up: self.settings.speed_limit_up(),
            case: 0,
            check_space: self.opt("main/FreeSpace", false),
            skip: self.skip_rules_for(None),
            smart: self.opt("main/Smart", true),
            follow_links: self.opt("main/FollowLinks", true),
            rm_empty: self.opt("main/RmEmpty", false),
        }
    }

    /// Queue the selection of pane `i` towards the other pane; start at once unless `queue_only`.
    pub fn transfer_selected(&mut self, i: usize, queue_only: bool) {
        let o = self.other(i);
        let (src, dst) = (&self.panes[i], &self.panes[o]);
        if !src.is_remote() && !dst.is_remote() {
            self.local_to_local(i, o);
            return;
        }
        if !src.usable() || !dst.usable() {
            return;
        }
        let kind = match (src.is_remote(), dst.is_remote()) {
            (true, false) => QKind::Download,
            (false, true) => QKind::Upload,
            _ => QKind::Fxp,
        };
        let entries = src.selected_entries();
        let src_dir = src.path.clone();
        let dst_dir = dst.path.clone();
        let (sid, did) = (src.id, dst.id);
        let (src_site, dst_site) = (self.site_of_pane(i), self.site_of_pane(o));
        // Skip-Liste der Remote-Seite (bei FXP die Quelle)
        let remote_side = if matches!(kind, QKind::Upload) { o } else { i };
        let rsite = self.panes[remote_side].remote.as_ref().map(|r| r.site.clone());
        let skip = self.skip_rules_for(rsite.as_ref());
        for e in entries {
            if e.is_drive {
                continue;
            }
            if crate::skip::skipped(&skip, &e.name, e.is_dir) {
                self.log(LogKind::Info, crate::i18n::trf("Skipped: %s", &[&e.name]));
                self.xfer_log(&kind, crate::logs::Outcome::Skipped, &e.name, &e.name, e.size);
                continue;
            }
            let case = self.transfer_prefs_for(&kind, None).case;
            let target = remote::convert_case(&e.name, case);
            let (s, d) = match kind {
                QKind::Download => (remote::remote_join(&src_dir, &e.name), format!("{}\\{}", dst_dir, remote::convert_case(&remote::local_name(&e.name), case))),
                QKind::Upload => (format!("{}\\{}", src_dir, e.name), remote::remote_join(&dst_dir, &target)),
                QKind::Fxp => (remote::remote_join(&src_dir, &e.name), remote::remote_join(&dst_dir, &target)),
                QKind::Op(_) => continue,
            };
            let id = self.next_id;
            self.next_id += 1;
            self.queue.push(QueueItem {
                id,
                kind: kind.clone(),
                name: e.name.clone(),
                src_pane: sid,
                dst_pane: did,
                src: s,
                dst: d,
                size: e.size,
                is_dir: e.is_dir,
                status: QStatus::Pending,
                remark: String::new(),
                src_site: src_site.clone(),
                dst_site: dst_site.clone(),
            });
        }
        if !queue_only {
            self.queue_running = true;
        }
    }

    /// Dateien aus dem Explorer: je nach Einstellung in die Warteschlange oder gleich übertragen.
    fn drop_from_explorer(&mut self, paths: Vec<PathBuf>, pos: Option<egui::Pos2>) {
        let how = self.num("main/DDExplorer", 1);
        if how == 0 {
            return;
        }
        let panes = [0, 1].map(|i| (self.panes[i].list_rect, self.panes[i].is_remote() && self.panes[i].usable()));
        let Some(dst) = drop_target(pos, &panes, self.active) else {
            self.log(LogKind::Error, tr("Not connected"));
            return;
        };
        self.upload_paths(dst, paths);
        if how == 2 {
            self.queue_running = true;
        }
    }

    /// Lokale Pfade in die Warteschlange zum aktuellen Ordner der Remote-Seite `dst`.
    fn upload_paths(&mut self, dst: usize, paths: Vec<PathBuf>) {
        let src = self.other(dst);
        let (sid, did) = (self.panes[src].id, self.panes[dst].id);
        let dst_dir = self.panes[dst].path.clone();
        let dst_site = self.site_of_pane(dst);
        let rsite = self.panes[dst].remote.as_ref().map(|r| r.site.clone());
        let skip = self.skip_rules_for(rsite.as_ref());
        let case = self.transfer_prefs_for(&QKind::Upload, rsite.as_ref()).case;
        for p in paths {
            let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            let meta = std::fs::metadata(&p).ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            let size = meta.map(|m| if m.is_dir() { 0 } else { m.len() }).unwrap_or(0);
            if crate::skip::skipped(&skip, &name, is_dir) {
                self.log(LogKind::Info, crate::i18n::trf("Skipped: %s", &[&name]));
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.queue.push(QueueItem {
                id,
                kind: QKind::Upload,
                name: name.clone(),
                src_pane: sid,
                dst_pane: did,
                src: p.to_string_lossy().into_owned(),
                dst: remote::remote_join(&dst_dir, &remote::convert_case(&name, case)),
                size,
                is_dir,
                status: QStatus::Pending,
                remark: String::new(),
                src_site: String::new(),
                dst_site: dst_site.clone(),
            });
        }
    }

    /// Both panes local: move or copy (Preferences > Commands > Local to Local).
    fn local_to_local(&mut self, i: usize, o: usize) {
        fn copy_tree(a: &Path, b: &Path) -> std::io::Result<()> {
            if a.is_dir() {
                std::fs::create_dir_all(b)?;
                for e in std::fs::read_dir(a)? {
                    let e = e?;
                    copy_tree(&e.path(), &b.join(e.file_name()))?;
                }
                Ok(())
            } else {
                std::fs::copy(a, b).map(|_| ())
            }
        }
        let mv = self.num("main/L2L", 0) == 0;
        let from = PathBuf::from(&self.panes[i].path);
        let to = PathBuf::from(&self.panes[o].path);
        if from == to || self.panes[o].path.is_empty() {
            return;
        }
        for e in self.panes[i].selected_entries() {
            let (a, b) = (from.join(&e.name), to.join(&e.name));
            let r = if mv { std::fs::rename(&a, &b).or_else(|_| copy_tree(&a, &b).and_then(|_| if a.is_dir() { std::fs::remove_dir_all(&a) } else { std::fs::remove_file(&a) })) } else { copy_tree(&a, &b) };
            match r {
                Ok(()) => self.log(LogKind::Success, format!("{} {} -> {}", if mv { tr("Move") } else { tr("Copy") }, a.display(), b.display())),
                Err(err) => self.log(LogKind::Error, format!("{}: {err}", a.display())),
            }
        }
        self.load_local(i);
        self.load_local(o);
    }

    fn pump_queue(&mut self) {
        if !self.queue_running || self.queue.iter().any(|q| q.status == QStatus::Active) {
            return;
        }
        // Optionen > Filter > Prioritätsliste: unter den wartenden der mit dem kleinsten Rang
        let prio = self.settings.priority();
        let waiting: Vec<usize> = self.queue.iter().enumerate().filter(|(_, q)| q.status == QStatus::Pending).map(|(k, _)| k).collect();
        let pick = crate::filters::pick_next(&prio, waiting.iter().map(|&k| self.queue[k].name.as_str()));
        let Some(pos) = pick.map(|k| waiting[k]) else {
            return;
        };
        let item = self.queue[pos].clone();
        match self.ensure_sites(&item) {
            Some(true) => {}
            Some(false) => return,
            None => {
                self.queue[pos].status = QStatus::Failed;
                self.queue[pos].remark = tr("Not connected");
                return;
            }
        }
        let si = self.pane_by_id(item.src_pane);
        let di = self.pane_by_id(item.dst_pane);
        let site_pane = if matches!(item.kind, QKind::Upload) { di } else { si };
        let site = self.panes[site_pane].remote.as_ref().map(|r| r.site.clone());
        let prefs = self.transfer_prefs_for(&item.kind, site.as_ref());
        let ready = |p: &Pane| p.usable();
        if !ready(&self.panes[si]) || !ready(&self.panes[di]) {
            self.queue[pos].status = QStatus::Failed;
            self.queue[pos].remark = tr("Not connected");
            return;
        }
        self.queue[pos].status = QStatus::Active;
        match item.kind.clone() {
            QKind::Op(op) => {
                if self.panes[si].is_remote() {
                    self.panes[si].send(Cmd::Op { id: item.id, path: item.src.clone(), op });
                } else {
                    // lokal: gleich hier ausführen und wie ein Worker zurückmelden
                    let r = local_op(&item.src, &op);
                    let msg = r.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
                    self.job_done(item.id, r.is_ok(), msg);
                    self.load_local(si);
                }
            }
            QKind::Download => {
                let job = Job { id: item.id, dir: Direction::Download, local: PathBuf::from(&item.dst), remote: item.src.clone(), is_dir: item.is_dir, size: item.size };
                self.panes[si].send(Cmd::Job(job, prefs));
            }
            QKind::Upload => {
                let job = Job { id: item.id, dir: Direction::Upload, local: PathBuf::from(&item.src), remote: item.dst.clone(), is_dir: item.is_dir, size: item.size };
                self.panes[di].send(Cmd::Job(job, prefs));
            }
            QKind::Fxp => {
                let ssite = self.panes[si].remote.as_ref().map(|r| r.site.clone());
                let dsite = self.panes[di].remote.as_ref().map(|r| r.site.clone());
                let method = |s: &Option<Site>| s.as_ref().and_then(|s| Self::site_val(s, "FxpMethod"));
                // FXP nur zwischen zwei FTP-Servern; SFTP und WebDAV über den lokalen Rechner
                let no_fxp = |s: &Option<Site>| s.as_ref().is_some_and(|s| !s.conn_type().is_ftp());
                let indirect = crate::relay::use_indirect(method(&ssite).as_deref(), method(&dsite).as_deref(), no_fxp(&ssite), no_fxp(&dsite));
                if item.is_dir {
                    self.panes[si].send(Cmd::Tree { id: item.id, path: item.src.clone(), follow_links: self.opt("main/FollowLinks", true) });
                } else if indirect {
                    // Erst herunter in den Zwischenordner, job_done lädt dann hoch
                    let name = item.src.rsplit('/').next().unwrap_or("file").replace(['\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                    let dir = self.paths.data_dir.join("Relay");
                    let _ = std::fs::create_dir_all(&dir);
                    let tmp = dir.join(format!("{}_{}", item.id, name));
                    self.relays.start(item.id, tmp.clone());
                    let prefs = self.transfer_prefs_for(&QKind::Download, ssite.as_ref());
                    let job = Job { id: item.id, dir: Direction::Download, local: tmp, remote: item.src.clone(), is_dir: false, size: item.size };
                    self.panes[si].send(Cmd::Job(job, prefs));
                } else {
                    let (to_dest, from_src) = std::sync::mpsc::channel();
                    let (to_src, from_dest) = std::sync::mpsc::channel();
                    // Seite > Übertragung > FXP: wer PASV bekommt; Seite > SSL: sicheres FXP
                    let flag = |s: &Option<Site>, k: &str| s.as_ref().and_then(|s| Self::site_val(s, k)).as_deref() == Some("1");
                    let src_pasv = fxp_source_pasv(flag(&ssite, "FxpRetrPort"), flag(&dsite, "FxpStorPasv"));
                    let secure = fxp_secure(flag(&ssite, "SecFxp"), flag(&dsite, "SecFxp"));
                    self.panes[di].send(Cmd::FxpDest { path: item.dst.clone(), pasv: !src_pasv, secure, to_src, from_src });
                    self.panes[si].send(Cmd::FxpSource { id: item.id, path: item.src.clone(), name: item.name.clone(), pasv: src_pasv, secure, to_dest, from_dest });
                }
            }
        }
    }

    /// A folder for FXP was listed: make its folders on the target and queue its files.
    fn expand_fxp_tree(&mut self, id: u64, files_list: Vec<(String, u64)>, dirs: Vec<String>) {
        let Some(pos) = self.queue.iter().position(|q| q.id == id) else { return };
        let item = self.queue.remove(pos);
        let si = self.pane_by_id(item.src_pane);
        let ssite = self.panes[si].remote.as_ref().map(|r| r.site.clone());
        let skip = self.skip_rules_for(ssite.as_ref());
        let dirs: Vec<String> = dirs.into_iter().filter(|d| !crate::skip::skipped_path(&skip, d, true)).collect();
        let files_list: Vec<(String, u64)> = files_list.into_iter().filter(|(f, _)| !crate::skip::skipped_path(&skip, f, false)).collect();
        let di = self.pane_by_id(item.dst_pane);
        self.panes[di].send(Cmd::MkdirPath(item.dst.clone()));
        for d in &dirs {
            self.panes[di].send(Cmd::MkdirPath(remote::remote_join(&item.dst, d)));
        }
        let mut insert_at = pos;
        for (rel, size) in files_list {
            let nid = self.next_id;
            self.next_id += 1;
            self.queue.insert(
                insert_at,
                QueueItem {
                    id: nid,
                    kind: QKind::Fxp,
                    name: rel.clone(),
                    src_pane: item.src_pane,
                    dst_pane: item.dst_pane,
                    src: remote::remote_join(&item.src, &rel),
                    dst: remote::remote_join(&item.dst, &rel),
                    size,
                    is_dir: false,
                    status: QStatus::Pending,
                    remark: String::new(),
                    src_site: item.src_site.clone(),
                    dst_site: item.dst_site.clone(),
                },
            );
            insert_at += 1;
        }
    }

    pub fn abort(&mut self) {
        for p in &self.panes {
            if let Some(h) = p.session() {
                h.abort.set();
            }
        }
        self.queue_running = false;
    }

    /// Seitenverwaltungs-Pfad der Seite, mit der Pane `i` verbunden ist, leer für lokal.
    pub fn site_of_pane(&self, i: usize) -> String {
        self.panes[i].remote.as_ref().map(|r| r.site.display_path()).unwrap_or_default()
    }

    /// Format 2: wie 1, dazu Quell- und Zielseite. Tabs in Namen gibt es nicht.
    pub fn save_queue(&self, path: &Path) {
        let mut s = format!("{}\r\n", crate::edition::QUEUE_ID);
        for q in &self.queue {
            let (k, dst) = match &q.kind {
                QKind::Download => ("D", q.dst.clone()),
                QKind::Upload => ("U", q.dst.clone()),
                QKind::Fxp => ("F", q.dst.clone()),
                // Operation in der Zielspalte, als Text (QueueOp::encode)
                QKind::Op(op) => ("O", op.encode()),
            };
            s.push_str(&format!(
                "{k}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\r\n",
                q.src_pane, q.dst_pane, q.name, q.src, dst, q.size, u8::from(q.is_dir), q.src_site, q.dst_site
            ));
        }
        if let Err(e) = std::fs::write(path, s) {
            eprintln!("{}: {e}", path.display());
        }
    }

    pub fn load_queue(&mut self, path: &Path) {
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let mut n = 0;
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 {
                continue;
            }
            n += 1;
            let kind = match f[0] {
                "D" => QKind::Download,
                "U" => QKind::Upload,
                "O" => match remote::QueueOp::decode(f[5]) {
                    Some(op) => QKind::Op(op),
                    None => continue,
                },
                _ => QKind::Fxp,
            };
            let dst = match &kind {
                QKind::Op(op) => op.label(),
                _ => f[5].to_string(),
            };
            let id = self.next_id;
            self.next_id += 1;
            self.queue.push(QueueItem {
                id,
                kind,
                src_pane: f[1].parse().unwrap_or(1),
                dst_pane: f[2].parse().unwrap_or(0),
                name: f[3].into(),
                src: f[4].into(),
                dst,
                size: f[6].parse().unwrap_or(0),
                is_dir: f[7] == "1",
                status: QStatus::Pending,
                remark: String::new(),
                src_site: f.get(8).map(|s| s.to_string()).unwrap_or_default(),
                dst_site: f.get(9).map(|s| s.to_string()).unwrap_or_default(),
            });
        }
        self.log(LogKind::Info, format!("{} {}: {n} ({})", tr("Queue"), tr("&Load"), path.display()));
    }

    /// Vor einem Eintrag: sind Quelle und Ziel mit den richtigen Seiten verbunden? Wenn
    /// nicht, wird einmal je Seite selbst verbunden. `Some(true)` = bereit, `Some(false)` =
    /// warten, `None` = geht nicht.
    fn ensure_sites(&mut self, item: &QueueItem) -> Option<bool> {
        for (pid, need) in [(item.src_pane, &item.src_site), (item.dst_pane, &item.dst_site)] {
            if need.is_empty() {
                continue;
            }
            let pi = self.pane_by_id(pid);
            let (cur, status) = match self.panes[pi].remote.as_ref() {
                Some(r) => (r.site.display_path(), r.status),
                None => (String::new(), RStatus::Idle),
            };
            if &cur == need {
                match status {
                    RStatus::Connected => continue,
                    RStatus::Connecting => return Some(false),
                    RStatus::Idle => {}
                }
            }
            if self.auto_connected.contains(need) {
                return None;
            }
            let site = self.sites.sites.iter().find(|s| &s.display_path() == need).cloned()?;
            self.auto_connected.insert(need.clone());
            self.log(LogKind::Info, format!("{} {need}", colon("Connecting...").trim_end_matches('.')));
            self.connect(pi, site);
            return Some(false);
        }
        Some(true)
    }

    // ---------- actions ----------

    pub fn apply(&mut self, a: Action) {
        match a {
            Action::Activate(i) => self.active = i,
            Action::OpenRow(i, r) => self.open_row(i, r),
            Action::Up(i) => self.go_up(i),
            Action::Refresh(i) => self.refresh(i),
            Action::GoPath(i, p) => {
                if self.panes[i].is_remote() {
                    self.panes[i].send(Cmd::Cd(p));
                } else if p.is_empty() || Path::new(&p).is_dir() || p.ends_with(':') {
                    self.local_cd(i, p);
                } else {
                    self.log(LogKind::Error, format!("{} {}", colon("This folder does not exist!"), p));
                }
            }
            Action::Home(i) => {
                let home = files::documents_dir().to_string_lossy().into_owned();
                if !self.panes[i].is_remote() {
                    self.local_cd(i, home);
                }
            }
            Action::Transfer(i, q) => self.transfer_selected(i, q),
            Action::Delete(i) => {
                let entries = self.panes[i].selected_entries();
                if !entries.is_empty() {
                    if self.opt("confirm/Delete", true) {
                        self.dialogs.push(Dialog::ConfirmDelete { pane: i, entries });
                    } else {
                        self.apply(Action::DeleteNow(i, entries));
                    }
                }
            }
            Action::DeleteNow(i, entries) => crate::dialogs::delete_entries(self, i, entries),
            Action::EnterRow(i, r) => self.row_action(i, r, true),
            Action::QueueClearNow => self.queue.retain(|q| q.status == QStatus::Active),
            Action::QueueRemoveNow(ids) => self.queue.retain(|q| q.status == QStatus::Active || !ids.contains(&q.id)),
            Action::ExitNow => {
                self.exit_confirmed = true;
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Action::EditUpload(pid, r) => {
                if let Some(k) = self.edits.iter().position(|e| e.pane_id == pid && e.remote == r) {
                    self.edit_upload(k);
                }
            }
            Action::SiteHistoryClear => {
                clear_site_history(&mut self.settings.ini);
                self.settings.save();
            }
            Action::EditHistoryClear => {
                self.settings.ini.set("main", "EditHistory", "");
                self.settings.save();
            }
            Action::EditStop(pid, r) => {
                // Kopie gleich wegräumen, aber nur, wenn ihr Stand auf dem Server ist
                let (stopped, keep): (Vec<RemoteEdit>, Vec<RemoteEdit>) = std::mem::take(&mut self.edits).into_iter().partition(|e| e.pane_id == pid && e.remote == r);
                self.edits = keep;
                for e in stopped {
                    if self.edits.iter().any(|x| x.local == e.local) {
                        continue;
                    }
                    self.release_cache_copy(&e);
                }
            }
            Action::EditReopen(entry) => {
                let (site, path) = entry.split_once('\t').unwrap_or(("", &entry));
                let found = (0..2).find(|&i| self.panes[i].connected() && self.panes[i].remote.as_ref().is_some_and(|r| r.site.display_path() == site));
                match found {
                    Some(i) => {
                        let s = self.panes[i].remote.as_ref().map(|r| r.site.clone()).unwrap_or_default();
                        let pid = self.panes[i].id;
                        self.edit_remote(i, &s, pid, path.to_string(), 0, OpenMode::Edit);
                    }
                    None => self.log(LogKind::Error, format!("{path}: {} ({site})", tr("Not connected"))),
                }
            }
            Action::TransferAs(i, queue) => {
                let sel = self.panes[i].selected_entries();
                if let [e] = sel.as_slice() {
                    self.dialogs.push(Dialog::input(InputKind::TransferAs(i, queue, e.name.clone()), &e.name));
                }
            }
            Action::EditAndUpload(i) => self.edit_and_upload(i),
            Action::Guide => {
                // F1 greift auch bei offener Kurzanleitung
                if !self.dialogs.iter().any(|d| matches!(d, Dialog::Guide)) {
                    self.dialogs.push(Dialog::Guide);
                }
            }
            Action::QueueOp(i, k) => {
                let sel = self.panes[i].selected_entries();
                match k {
                    0 if !sel.is_empty() => {
                        for e in sel {
                            let op = remote::QueueOp::Delete { is_dir: e.is_dir };
                            self.queue_op(i, &e.name, e.is_dir, op);
                        }
                    }
                    1 => {
                        if let [e] = sel.as_slice() {
                            self.dialogs.push(Dialog::input(InputKind::QueueRename(i, e.name.clone(), e.is_dir), &e.name));
                        }
                    }
                    2 if !sel.is_empty() => {
                        let names = sel.iter().map(|e| (e.name.clone(), e.is_dir)).collect();
                        self.dialogs.push(Dialog::input(InputKind::QueueMove(i, names), &self.panes[i].path.clone()));
                    }
                    3 if !sel.is_empty() => {
                        let names = sel.iter().map(|e| (e.name.clone(), e.is_dir)).collect();
                        self.dialogs.push(Dialog::input(InputKind::QueueChmod(i, names), "644"));
                    }
                    4 => self.dialogs.push(Dialog::input(InputKind::QueueRaw(i), "")),
                    _ => {}
                }
            }
            Action::RunUserCmd(i, at) => {
                let Some(cmd) = crate::commands::get(&self.user_cmds, &at).cloned() else { return };
                let captions = crate::commands::prompts(&cmd.lines);
                if captions.is_empty() {
                    self.apply(Action::RunUserCmdWith(i, at, Vec::new()));
                } else {
                    // %d[Beschriftung|Vorgabe]: mit dem markierten Eintrag vorbelegt (Un-Nuke)
                    let values = match self.cmd_vars(i, &cmd.lines, Vec::new()) {
                        Some((_, v)) => crate::commands::prompt_defaults(&cmd.lines, &v),
                        None => vec![String::new(); captions.len()],
                    };
                    self.dialogs.push(Dialog::CmdPrompt { pane: i, cmd: at, title: cmd.name, captions, values });
                }
            }
            Action::RunUserCmdWith(i, at, answers) => {
                let Some(cmd) = crate::commands::get(&self.user_cmds, &at).cloned() else { return };
                let Some((t, vars)) = self.cmd_vars(i, &cmd.lines, answers) else {
                    self.log(LogKind::Error, tr("Not connected"));
                    return;
                };
                for line in crate::commands::expand(&cmd.lines, &vars) {
                    match line {
                        crate::commands::Line::Raw(l) => self.panes[t].send(Cmd::Raw(l)),
                        crate::commands::Line::Refresh => self.refresh(t),
                    }
                }
            }
            Action::MarkToggle(i) => {
                let names: Vec<String> = self.panes[i].selected_entries().into_iter().filter(|e| !e.is_dir).map(|e| e.name).collect();
                self.marked.toggle(&names);
                self.save_marked();
            }
            Action::MarkSelect(i) => {
                let p = &mut self.panes[i];
                let base = usize::from(p.has_parent());
                p.sel = p.entries.iter().enumerate().filter(|(_, e)| !e.is_dir && self.marked.contains(&e.name)).map(|(k, _)| k + base).collect();
            }
            Action::MarkClear => {
                self.marked.clear();
                self.save_marked();
                self.log(LogKind::Info, format!("-- {}", tr("Clear Marked List")));
            }
            Action::MarkImport => {
                let n = crate::clip::read_text().map(|t| self.marked.import(&t)).unwrap_or(0);
                self.save_marked();
                self.log(LogKind::Info, format!("-- {}: {n}", tr("Marked list imported from clipboard")));
            }
            Action::MarkExport => {
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.copy_text(self.marked.export());
                }
                self.log(LogKind::Info, format!("-- {}", tr("Marked list exported to clipboard.")));
            }
            Action::ToggleTree(i) => {
                self.panes[i].show_tree = !self.panes[i].show_tree;
                self.settings.ini.set("main", if i == 0 { "TreeL" } else { "TreeR" }, if self.panes[i].show_tree { "1" } else { "0" });
                self.settings.save();
            }
            Action::Move(i) => {
                let names: Vec<String> = self.panes[i].selected_entries().into_iter().filter(|e| !e.is_drive).map(|e| e.name).collect();
                if !names.is_empty() {
                    let cur = self.panes[i].path.clone();
                    self.dialogs.push(Dialog::input(InputKind::Move(i, names), &cur));
                }
            }
            Action::MoveNow(i, names, target) => {
                if self.panes[i].is_remote() {
                    self.panes[i].send(Cmd::Move(names, target));
                } else {
                    let dir = PathBuf::from(&self.panes[i].path);
                    let to = dir.join(&target);
                    for n in &names {
                        if let Err(e) = move_local(&dir.join(n), &to.join(n)) {
                            self.log(LogKind::Error, format!("{n}: {e}"));
                        }
                    }
                    self.load_local(i);
                }
            }
            Action::Rename(i) => {
                if let Some(e) = self.panes[i].selected_entries().into_iter().next() {
                    self.dialogs.push(Dialog::input(InputKind::Rename(i, e.name.clone()), &e.name));
                }
            }
            Action::Mkdir(i) => self.dialogs.push(Dialog::input(InputKind::Mkdir(i), &tr("New Folder"))),
            Action::Chmod(i) => {
                let sel = self.panes[i].selected_entries();
                if let (Some(_), true) = (sel.first(), self.panes[i].connected()) {
                    // Vorgaben je Art aus dem ersten markierten Eintrag dieser Art
                    let first = |dir: bool, d: u32| sel.iter().find(|e| e.is_dir == dir).and_then(|e| attrib_to_mode(&e.attrib)).unwrap_or(d);
                    let (mode, dir_mode) = (first(false, 0o644), first(true, 0o755));
                    let sftp = self.panes[i].conn_type() == Some(crate::sites::ConnType::Sftp);
                    let d = crate::dialogs::ChmodDlg::new(i, &sel, &self.panes[i].entries, sftp, mode, dir_mode);
                    self.dialogs.push(Dialog::Chmod(Box::new(d)));
                }
            }
            Action::OpenExternal(i, edit) => {
                if self.panes[i].is_remote() {
                    self.remote_open(i, if edit { OpenMode::Edit } else { OpenMode::Open });
                    return;
                }
                for e in self.panes[i].selected_entries().into_iter().filter(|e| !e.is_dir) {
                    let path = format!("{}\\{}", self.panes[i].path, e.name);
                    if edit && self.uses_internal(&e.name, true) {
                        self.open_internal(&path, true);
                    } else if edit {
                        self.open_with(&path, true);
                    } else {
                        open_path(&path);
                    }
                }
            }
            Action::ViewFile(i) => {
                if self.panes[i].is_remote() {
                    self.remote_open(i, OpenMode::View);
                } else {
                    for e in self.panes[i].selected_entries().into_iter().filter(|e| !e.is_dir) {
                        let path = format!("{}\\{}", self.panes[i].path, e.name);
                        if self.uses_internal(&e.name, false) {
                            self.open_internal(&path, false);
                            continue;
                        }
                        self.open_with(&path, false);
                    }
                }
            }
            Action::Explorer(i) => {
                if !self.panes[i].is_remote() {
                    open_path(&self.panes[i].path.clone());
                }
            }
            Action::Connect(i, site) => {
                if needs_login(&site) {
                    // Benutzer und Passwort erst abfragen
                    let user = site.user.clone();
                    self.dialogs.push(Dialog::Login(Box::new(crate::dialogs::LoginDlg { pane: i, site, user, pass: String::new(), remember: false })));
                } else {
                    self.connect(i, site);
                }
            }
            Action::Disconnect(i) => self.disconnect(i),
            Action::Abort => self.abort(),
            Action::QueueStart => {
                for q in self.queue.iter_mut().filter(|q| q.status == QStatus::Failed) {
                    q.status = QStatus::Pending;
                    q.remark.clear();
                }
                self.queue_running = true;
                self.stop_after_current = false;
                self.auto_connected.clear();
            }
            Action::QueueStopAfter => {
                if self.queue.iter().any(|q| q.status == QStatus::Active) {
                    self.stop_after_current = true;
                } else {
                    self.queue_running = false;
                }
            }
            Action::QueueClear => {
                if self.opt("confirm/ClearQueue", true) && !self.queue.is_empty() {
                    self.ask(tr("Clear Queue") + "?", Action::QueueClearNow);
                } else {
                    self.apply(Action::QueueClearNow);
                }
            }
            Action::QueueRemove(ids) => {
                if self.opt("confirm/DeleteQueue", true) {
                    self.ask(tr("Put the selected entries into the queue for deletion?"), Action::QueueRemoveNow(ids));
                } else {
                    self.apply(Action::QueueRemoveNow(ids));
                }
            }
            Action::QueueMove(ids, dir) => {
                if dir < 0 {
                    for i in 1..self.queue.len() {
                        if ids.contains(&self.queue[i].id) && !ids.contains(&self.queue[i - 1].id) {
                            self.queue.swap(i, i - 1);
                        }
                    }
                } else {
                    for i in (0..self.queue.len().saturating_sub(1)).rev() {
                        if ids.contains(&self.queue[i].id) && !ids.contains(&self.queue[i + 1].id) {
                            self.queue.swap(i, i + 1);
                        }
                    }
                }
            }
            // Schon offen, aus dem Menü oder aus den Einstellungen: nicht doppelt
            Action::Open(Dialog::Assoc(_)) if self.dialogs.iter().any(|d| matches!(d, Dialog::Assoc(_))) => {}
            Action::Open(d) => self.dialogs.push(d),
            Action::Sort(i, c) => {
                let p = &mut self.panes[i];
                if p.sort_col == c {
                    p.sort_asc = !p.sort_asc;
                } else {
                    p.sort_col = c;
                    p.sort_asc = true;
                }
                p.sort();
            }
            Action::SortBy(i, c, asc) => self.panes[i].set_sort(c, asc),
            Action::CopyText(i, full) => {
                let t = self.panes[i].clipboard_text(full);
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.copy_text(t);
                }
            }
            Action::NewFile(i) => self.dialogs.push(Dialog::input(InputKind::NewFile(i), &tr("New File.txt"))),
            Action::CopyPath(i) => {
                let p = self.panes[i].path.clone();
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.copy_text(p);
                }
            }
            Action::SwapPanes => {
                self.panes.swap(0, 1);
                self.active = 1 - self.active;
            }
            Action::InvertSel(i) => {
                let p = &mut self.panes[i];
                let base = usize::from(p.has_parent());
                let all: BTreeSet<usize> = (base..p.row_count()).collect();
                p.sel = all.difference(&p.sel).copied().collect();
            }
            Action::SelectAll(i) => {
                let p = &mut self.panes[i];
                let base = usize::from(p.has_parent());
                p.sel = (base..p.row_count()).collect();
            }
            Action::CompareFolders => self.compare_folders(),
            Action::Putty(i) => {
                if self.opt("confirm/Shell", true) {
                    self.ask(tr("Open a separate shell session in PuTTY?"), Action::PuttyNow(i));
                } else {
                    self.open_putty(i);
                }
            }
            Action::PuttyNow(i) => self.open_putty(i),
            Action::PuttyWith(i, a) => self.open_putty_with(i, Some(a)),
            Action::Translate => {
                // Vorlage: die deutsche Datei mit den englischen Texten als Kommentar
                let Some(dir) = i18n::dir() else { return };
                let f = dir.join("MyLanguage.dlf");
                if !f.exists() {
                    let text = i18n::builtin_german().replacen("NAME=German", "NAME=MyLanguage", 1);
                    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&f, text)) {
                        self.log(LogKind::Error, format!("{}: {e}", f.display()));
                        return;
                    }
                }
                self.log(LogKind::Info, format!("{} {}", colon("Translate..."), f.display()));
                let ed = crate::editor::TextEditor::with_prefs(Some(f), self.editor_prefs(), false, String::new());
                self.dialogs.push(Dialog::Editor(Box::new(ed)));
                self.lang_choices = i18n::available();
            }
            Action::InstallLanguage => {
                let Some(dir) = i18n::dir() else { return };
                if let Some(src) = rfd::FileDialog::new().add_filter("Fileject Language", &["dlf"]).pick_file() {
                    let to = dir.join(src.file_name().unwrap_or_default());
                    match std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&src, &to)) {
                        Ok(_) => self.log(LogKind::Info, format!("{} {}", colon("Install Language File..."), to.display())),
                        Err(e) => self.log(LogKind::Error, format!("{}: {e}", to.display())),
                    }
                    self.lang_choices = i18n::available();
                }
            }
            Action::QueueCompleteNow => self.queue_complete_action(),
            Action::DeleteRestoreFile => {
                let _ = std::fs::remove_file(self.paths.file(crate::edition::QUEUE_RESTORE));
            }
            Action::ToggleSyncBrowse => self.sync_browse = !self.sync_browse,
            Action::ToggleBrowser(i) => self.toggle_browser(i),
            Action::CopyUrl(i) => self.copy_url(i),
            Action::MinimizeTray => {
                #[cfg(windows)]
                if crate::tray::hide() {
                    return;
                }
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
            Action::NewSession => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            Action::Exit => {
                if let Some(ctx) = crate::style::CTX.get() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Action::UpdateCheck => {
                let ini = &self.settings.ini;
                let cfg = crate::liveupdate::Cfg::from(|k| Self::ini_val(ini, k));
                self.apply(Action::UpdateCheckWith(cfg));
            }
            Action::UpdateCheckWith(cfg) => {
                let Some(ctx) = crate::style::CTX.get().cloned() else { return };
                self.settings.ini.set("update", "Last", chrono::Utc::now().timestamp().to_string());
                self.settings.save();
                let st = crate::liveupdate::start_check(cfg.clone(), ctx);
                self.dialogs.push(Dialog::LiveUpdate(Box::new(crate::liveupdate::Dlg { st, cfg, kind: crate::update::kind_of(&self.paths.exe_dir) })));
            }
            Action::UpdateFinish => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                self.apply(Action::Exit);
            }
        }
    }

    /// Strg+P: Sitzung in PuTTY öffnen, im aktuellen Remote-Ordner. Mit eigener Befehlszeile
    /// (Einstellungen > Anwendungen) werden deren Muster aufgelöst, `!?` fragt vorher nach.
    fn open_putty(&mut self, i: usize) {
        self.open_putty_with(i, None);
    }

    fn open_putty_with(&mut self, i: usize, answers: Option<Vec<String>>) {
        let telnet_ok = self.opt("putty/Telnet", false);
        let pi = if self.panes[i].shell_ok(telnet_ok) {
            i
        } else if self.panes[1 - i].shell_ok(telnet_ok) {
            1 - i
        } else {
            self.log(LogKind::Error, format!("{} {}", colon("Open in PuTTY"), tr("No SFTP connection")));
            return;
        };
        let site = self.panes[pi].remote.as_ref().map(|r| r.site.clone()).unwrap_or_default();
        let setting = self.settings.ini.get_or("main", "PuttyPath", "").to_string();
        let vars = crate::putty::Vars { host: site.host.clone(), port: site.port, user: site.user.clone(), pass: site.pass.clone(), path: self.panes[pi].path.clone(), key: site.key_file.clone(), name: site.name.clone() };
        let (prog, args) = crate::putty::split_command(&setting);
        if !args.is_empty() {
            // eigene Befehlszeile mit Mustern
            let asks = crate::putty::prompts(&args);
            let answers = match answers {
                Some(a) => a,
                None if !asks.is_empty() => {
                    self.dialogs.push(Dialog::PuttyPrompt { pane: pi, asks: asks.clone(), values: asks.iter().map(|(_, d)| d.clone()).collect() });
                    return;
                }
                None => Vec::new(),
            };
            let run = |c: &str| {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    std::process::Command::new("cmd.exe").arg("/c").raw_arg(c).creation_flags(0x0800_0000).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
                }
                #[cfg(not(windows))]
                {
                    let _ = c;
                    String::new()
                }
            };
            let env = |k: &str| std::env::var(k).ok();
            let line = crate::putty::expand(&args, &vars, &answers, &run);
            let program = crate::putty::expand_env(&prog, &env);
            let line = crate::putty::expand_env(&line, &env);
            let mut cmd = std::process::Command::new(&program);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(&line);
            }
            match cmd.spawn() {
                Ok(_) => self.log(LogKind::Info, format!("{} {program}", colon("Open in PuTTY"))),
                Err(e) => self.log(LogKind::Error, format!("{program}: {e}")),
            }
            return;
        }
        if crate::putty::setting_invalid(&setting) {
            self.log(LogKind::Info, format!("{} {} ({setting})", colon("Open in PuTTY"), tr("PuTTY path in the preferences not found, searching automatically")));
        }
        let path_var = std::env::var("PATH").ok();
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let Some(exe) = crate::putty::find_putty(&setting, &self.paths.exe_dir, path_var.as_deref(), pf.as_deref()) else {
            self.log(LogKind::Error, format!("{} {} ({} > {})", colon("Open in PuTTY"), tr("putty.exe not found"), tr("Preferences"), tr("Viewing and editing")));
            return;
        };
        let cmd_file = self.paths.data_dir.join("putty-cmd.txt");
        if let Err(e) = std::fs::write(&cmd_file, crate::putty::remote_command(&self.panes[pi].path)) {
            self.log(LogKind::Error, format!("{}: {e}", cmd_file.display()));
            return;
        }
        self.convert_key_for_putty(&site.key_file, &site.key_pass);
        if !site.key_file.is_empty() && crate::putty::putty_key(&site.key_file).is_none() {
            self.log(LogKind::Info, tr("PuTTY only reads .ppk keys. Save one with PuTTYgen beside the key file (same name plus .ppk); until then PuTTY asks for the password or uses Pageant."));
        }
        // Einstellungen > Anwendungen: Passwort weitergeben, Telnet für FTP, gespeicherte Sitzung
        let telnet = site.conn_type() != crate::sites::ConnType::Sftp;
        let reg = ["Software\\SimonTatham\\PuTTY", "Software\\9bis.com\\KiTTY"][self.num("putty/RegKey", 0).clamp(0, 1) as usize];
        let session = crate::putty::session_exists(reg, &site.name).then_some(site.name.as_str());
        let args = crate::putty::putty_args_ext(&vars, &cmd_file, self.opt("putty/Pass", false), telnet, session);
        match std::process::Command::new(&exe).args(&args).spawn() {
            Ok(_) => self.log(LogKind::Info, format!("{} {}@{}:{}", colon("Open in PuTTY"), site.user, site.host, self.panes[pi].path)),
            Err(e) => self.log(LogKind::Error, format!("{}: {e}", exe.display())),
        }
    }

    /// Kürzel eines Befehls für Menüs ("Ctrl+P", leer ohne Belegung) und für Tooltips
    /// (" (Ctrl+P)").
    fn key_labels(&self) -> (impl Fn(KCmd) -> String, impl Fn(KCmd) -> String) {
        let a = self.keymap.clone();
        let b = self.keymap.clone();
        (
            move |c: KCmd| a.label(c),
            move |c: KCmd| {
                let l = b.label(c);
                if l.is_empty() { l } else { format!(" ({l})") }
            },
        )
    }

    /// Tools > Compare Folder Content: select what differs on each side.
    /// Werkzeuge > Ordnerinhalt vergleichen: Übereinstimmende verstecken und/oder nicht
    /// Übereinstimmende auswählen (Optionen im Untermenü).
    fn compare_folders(&mut self) {
        let o = crate::compare::CmpOpts {
            case: self.opt("cmp/Case", true),
            partial: self.opt("cmp/Partial", false),
            size: self.opt("cmp/Size", false),
            date: self.opt("cmp/Date", false),
            no_ascii_size: self.opt("cmp/NoAsciiSize", false),
            no_ext: self.opt("cmp/NoExt", false),
        };
        let exts = self.settings.ascii_exts();
        let is_ascii = |n: &str| {
            let l = n.to_lowercase();
            exts.iter().any(|e| !e.is_empty() && l.ends_with(e.as_str()))
        };
        let (ma, mb) = crate::compare::matched(&self.panes[0].entries, &self.panes[1].entries, &o, &is_ascii);
        let (hide, select) = (self.opt("cmp/Hide", true), self.opt("cmp/Select", false));
        let mut n = 0;
        for (i, m) in [(0usize, ma), (1usize, mb)] {
            n += m.iter().filter(|x| !**x).count();
            let p = &mut self.panes[i];
            p.sel.clear();
            if hide {
                let mut it = m.iter();
                p.entries.retain(|_| !*it.next().unwrap_or(&false));
            }
            if select {
                let base = usize::from(p.has_parent());
                let keep: Vec<bool> = if hide { vec![false; p.entries.len()] } else { m.clone() };
                for (k, matched) in keep.iter().enumerate() {
                    if !matched {
                        p.sel.insert(k + base);
                    }
                }
            }
        }
        self.log(LogKind::Info, trf("%d Object(s) found.", &[&n.to_string()]));
    }

    pub fn set_language(&mut self, c: i18n::LangChoice) {
        i18n::load(&c);
        self.settings.ini.set("main", "Lang", c.name.clone());
        self.settings.save();
    }

    pub fn on_exit(&mut self) {
        #[cfg(windows)]
        crate::tray::remove();
        // Zwischenordner fürs Ziehen in den Explorer; was der noch kopiert, ist dann durch
        #[cfg(windows)]
        let _ = std::fs::remove_dir_all(crate::dragout::own_dir());
        for p in &self.panes {
            if let Some(h) = p.session() {
                h.abort.set();
                let _ = h.tx.send(Cmd::Disconnect);
            }
        }
        if !self.queue.is_empty() && self.opt("main/QSaveExit", true) {
            self.save_queue(&self.paths.file(crate::edition::QUEUE_RESTORE));
        }
        // Kopien geöffneter Remote-Dateien aus diesem Lauf wegräumen; Kopien mit Änderungen,
        // die noch nicht auf dem Server sind, bleiben liegen
        for e in std::mem::take(&mut self.edits) {
            self.release_cache_copy(&e);
        }
        remove_cache_copies(&self.cache_made, &self.paths.data_dir.join("Cache"));
        if !self.panes[0].is_remote() {
            let p = self.panes[0].path.clone();
            self.settings.ini.set("main", "DF1", p);
        }
        self.settings.ini.set("ui", "PaneShare", format!("{:.4}", self.pane_share));
        self.settings.ini.set("ui", "BottomShare", format!("{:.4}", self.bottom_share));
        // Testbilder (--screenshot) sollen die Einstellungen nicht verstellen
        if self.screenshot.is_none() {
            if let Some((place, maximized)) = frameject::placement::read(self.hwnd) {
                crate::winpos::store(&mut self.settings.ini, place, maximized);
            }
        }
        // offene Seitenverwaltung und Befehle bearbeiten: Größe wie beim Schließen merken
        for d in &self.dialogs {
            match d {
                Dialog::SiteManager(m) => crate::dialogs::remember_site_mgr_size(&mut self.settings.ini, m),
                Dialog::Cmds(c) => crate::dialogs::remember_cmds_size(&mut self.settings.ini, c),
                _ => {}
            }
        }
        self.settings.save();
        // erst jetzt einspielen, sonst überschreibt das Speichern oben die Sicherung
        if let Some((src, chosen)) = self.restore_on_exit.take() {
            match crate::backup::restore(&src, &self.paths.data_dir, &chosen) {
                Ok(()) => {
                    if let Ok(exe) = std::env::current_exe() {
                        let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("-runqueue=") && !a.starts_with("-oncomplete=")).collect();
                        let _ = std::process::Command::new(exe).args(args).spawn();
                    }
                }
                Err(e) => eprintln!("{}: {e}", src.display()),
            }
        }
    }
}

pub fn attrib_to_mode(a: &str) -> Option<u32> {
    if a.len() < 10 {
        return None;
    }
    let mut m = 0;
    for (i, c) in a.chars().skip(1).take(9).enumerate() {
        if c != '-' {
            m |= 1 << (8 - i);
        }
    }
    Some(m)
}

pub fn ole_now() -> f64 {
    let now = chrono::Local::now().naive_local();
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).unwrap().and_hms_opt(0, 0, 0).unwrap();
    (now - base).num_milliseconds() as f64 / 86_400_000.0
}

pub fn open_path(p: &str) {
    let _ = std::process::Command::new("explorer").arg(p).spawn();
}

fn system_language() -> String {
    // The Windows UI language decides the default until one is picked.
    #[cfg(windows)]
    {
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        i18n::for_windows(id).into()
    }
    #[cfg(not(windows))]
    "English".into()
}

/// ftp://user:pass@host:port/path, ftps://, sftp:// as a quick connection.
/// %XX in Benutzer und Passwort einer URL; ungültige Folgen bleiben, wie sie sind.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Seite als URL ohne Passwort (Schnellverbindungsverlauf, Seiten > Verlauf).
pub fn site_url(site: &Site) -> String {
    use crate::sites::ConnType;
    format!(
        "{}://{}{}:{}{}",
        match site.conn_type() {
            ConnType::FtpAuthSsl | ConnType::FtpAuthTls => "ftpes",
            t => t.scheme(),
        },
        if site.login_type == 0 { String::new() } else { format!("{}@", site.user) },
        site.host,
        site.port,
        site.url_path()
    )
}

/// Seiten > Verlauf: Eintrag für eine Verbindung. Gespeicherte Seiten mit ihrem Pfad,
/// Schnellverbindungen als URL ohne Passwort und nur mit "Schnellverbindungen im Verlauf".
pub fn history_entry(site: &Site, stored: bool, quick_in_history: bool) -> Option<String> {
    if stored {
        Some(site.display_path())
    } else if quick_in_history {
        Some(site_url(site))
    } else {
        None
    }
}

/// Verlaufseintrag zurück zur Seite: URL oder Pfad einer gespeicherten Seite.
pub fn history_site(entry: &str, sites: &[Site]) -> Option<Site> {
    if entry.contains("://") {
        return site_from_url(entry);
    }
    sites.iter().find(|s| s.display_path() == entry).cloned()
}

/// Eigene Befehle als Menüeinträge; Gruppen werden Untermenüs, auch verschachtelt.
fn user_cmd_menu(ui: &mut egui::Ui, groups: &[crate::commands::CmdGroup], pane: usize, actions: &mut Vec<Action>) {
    let mut any = false;
    crate::commands::walk(groups, &mut |_, _| any = true);
    if !any {
        return;
    }
    ui.separator();
    fn items(ui: &mut egui::Ui, g: &crate::commands::CmdGroup, path: &mut Vec<usize>, pane: usize, actions: &mut Vec<Action>) {
        for (i, sub) in g.groups.iter().enumerate() {
            path.push(i);
            sub_menu(ui, Art::Folder, sub.name.clone(), |ui| items(ui, sub, path, pane, actions));
            path.pop();
        }
        for (c, cmd) in g.cmds.iter().enumerate() {
            if ui.add(mi(Art::Terminal, &cmd.name).shortcut_text(cmd.hotkey.clone())).clicked() {
                actions.push(Action::RunUserCmd(pane, crate::commands::CmdRef { groups: path.clone(), cmd: c }));
                ui.close();
            }
        }
    }
    for (g, grp) in groups.iter().enumerate() {
        let mut path = vec![g];
        if grp.name.is_empty() {
            items(ui, grp, &mut path, pane, actions);
        } else {
            sub_menu(ui, Art::Folder, grp.name.clone(), |ui| items(ui, grp, &mut path, pane, actions));
        }
    }
}

/// Werkzeuge > Zwischenablage > Überwachen: genau eine FTP/SFTP-URL? Liefert die URL des
/// Ordners (mit "/" am Ende) und, wenn das letzte Stück einen Punkt hat, den Dateinamen.
pub fn clip_url(text: &str) -> Option<(String, Option<String>)> {
    let t = text.trim();
    if t.contains(['\n', '\r', ' ', '\t']) {
        return None;
    }
    let (scheme, rest) = t.split_once("://")?;
    if !["ftp", "ftps", "ftpes", "sftp"].contains(&scheme.to_ascii_lowercase().as_str()) {
        return None;
    }
    let Some(slash) = rest.find('/') else { return Some((format!("{t}/"), None)) };
    let path = &rest[slash..];
    let last = path.rsplit('/').next().unwrap_or("");
    if last.contains('.') {
        let dir = &t[..t.len() - last.len()];
        Some((dir.to_string(), Some(last.to_string())))
    } else if t.ends_with('/') {
        Some((t.to_string(), None))
    } else {
        Some((format!("{t}/"), None))
    }
}

/// Adresse im Host-Feld (https://host/pfad/, auch ftp:// und sftp://) in die Felder der Seite
/// zerlegen. Ein Passwort kommt nur aus der Adresse, wenn sie eines enthält.
pub fn split_url_into(e: &mut Site) -> bool {
    if !e.host.contains("://") {
        return false;
    }
    let Some(s) = site_from_url(e.host.trim()) else { return false };
    let t = s.conn_type();
    e.set_conn_type(t);
    e.host = s.host;
    e.port = s.port;
    if t.is_dav() {
        e.dav_root = s.dav_root;
    } else if !s.remote_path.is_empty() {
        e.remote_path = s.remote_path;
    }
    if !s.user.is_empty() {
        e.user = s.user;
        e.login_type = 1;
        if !s.pass.is_empty() {
            e.pass = s.pass;
        }
    }
    true
}

pub fn site_from_url(u: &str) -> Option<Site> {
    use crate::sites::ConnType;
    let (scheme, rest) = u.split_once("://")?;
    let t = match scheme.to_ascii_lowercase().as_str() {
        "ftp" => ConnType::Ftp,
        "ftps" => ConnType::FtpImplicit,
        "ftpes" => ConnType::FtpAuthTls,
        "sftp" | "ssh" => ConnType::Sftp,
        "http" => ConnType::WebDav,
        "https" => ConnType::WebDavs,
        _ => return None,
    };
    let (auth_host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, String::new()),
    };
    let (auth, hostport) = match auth_host.rsplit_once('@') {
        Some((a, h)) => (Some(a), h),
        None => (None, auth_host),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (h.to_string(), p.parse().ok()?),
        _ => (hostport.to_string(), t.default_port()),
    };
    let mut site = Site { name: host.clone(), host, port, remote_path: path, ..Site::default() };
    site.set_conn_type(t);
    if t.is_dav() {
        // der Pfad der Adresse ist die WebDAV-Wurzel, gezeigt wird ab "/"
        let p = percent_decode(&std::mem::take(&mut site.remote_path));
        let p = if p.starts_with('/') { p } else { format!("/{p}") };
        site.dav_root = if p.ends_with('/') { p } else { format!("{p}/") };
    }
    if let Some(a) = auth {
        let (user, pass) = a.split_once(':').unwrap_or((a, ""));
        site.user = percent_decode(user);
        site.pass = percent_decode(pass);
    } else {
        site.login_type = 0;
    }
    Some(site)
}

// ---------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------

impl App {
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Einstellungen > Befehle > "Ziehen mit dem Explorer": abgelegte Dateien hochladen
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            let pos = ui.input(|i| i.pointer.latest_pos());
            self.drop_from_explorer(dropped, pos);
        }
        #[cfg(windows)]
        if crate::tray::take_quit() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Preferences > Confirmations: exit with a queue / during a transfer.
        if ui.input(|i| i.viewport().close_requested()) && !self.exit_confirmed {
            let busy = self.progress.is_some() && self.opt("confirm/ExitTransfer", true);
            let queued = !self.queue.is_empty() && self.opt("confirm/ExitQueue", true);
            if busy || queued {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if !self.dialogs.iter().any(|d| matches!(d, Dialog::Confirm { .. })) {
                    let text = if busy { tr("Closing while files are being transferred") } else { tr("Closing with entries left in the queue") };
                    self.ask(text + "?", Action::ExitNow);
                }
            }
        }
        // Preferences > General > Auto save queue on change.
        let sig = (self.queue.len(), self.queue.iter().map(|q| q.id).sum::<u64>());
        if sig != self.queue_sig {
            self.queue_sig = sig;
            if self.opt("main/QSaveChange", true) {
                let f = self.paths.file(crate::edition::QUEUE_RESTORE);
                if self.queue.is_empty() {
                    let _ = std::fs::remove_file(f);
                } else {
                    self.save_queue(&f);
                }
            }
        }
        self.update_caption(ui.ctx());
        let mut actions: Vec<Action> = Vec::new();
        self.shortcuts(ui, &mut actions);

        let merged = self.opt("main/MenuInTitle", true);
        let (mut bar, caption) = (std::mem::take(&mut self.title_bar), self.caption.clone());
        bar.show(ui, merged, &caption, |ui| self.menu_bar(ui, &mut actions), |_| None);
        self.title_bar = bar;

        egui::Panel::bottom("statusbar")
            .exact_size(23.0)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.status_bar(ui));

        self.graph_sample(ui.ctx());
        // Einstellungen > Oberfläche > Anordnung und Position
        let graph_pos = self.num("ui/GraphPos", 0);
        let graph_panel = |id: &'static str| (id, 96.0f32);
        if self.show_graph && graph_pos == 1 {
            let (id, h) = graph_panel("graph_bottom");
            egui::Panel::bottom(id).exact_size(h).frame(egui::Frame::NONE.fill(crate::style::pal().surface)).show(ui, |ui| self.graph_ui(ui));
        }
        if self.show_graph && graph_pos == 2 {
            let (id, h) = graph_panel("graph_top");
            egui::Panel::top(id).exact_size(h).frame(egui::Frame::NONE.fill(crate::style::pal().surface)).show(ui, |ui| self.graph_ui(ui));
        }
        // Teiler als Anteile: beim Größerziehen des Fensters wachsen alle Bereiche gleichmäßig
        let mut bottom_grip: Option<(Rect, f32, bool)> = None;
        if self.show_queue || self.show_status {
            let avail = ui.available_height();
            let on_top = self.num("ui/QSPos", 0) == 1;
            let panel = if on_top { egui::Panel::top("bottom") } else { egui::Panel::bottom("bottom") };
            // Reiter ("Modern") gehen vom Platz ab, übereinander sind es zwei
            let tabs = if !crate::style::modern() { 0.0 } else if self.show_queue && self.show_status && self.num("ui/QS", 0) == 1 { 2.0 } else { 1.0 };
            let least = 60.0 + tabs * (TAB_H - 2.0);
            let h = share_size(avail, self.bottom_share, least).min((avail - 200.0).max(least));
            let r = panel
                .resizable(false)
                .exact_size(h)
                .frame(egui::Frame::NONE.fill(crate::style::pal().surface))
                .show(ui, |ui| self.bottom_area(ui, &mut actions));
            bottom_grip = Some((r.response.rect, avail, on_top));
        }

        let stacked = self.num("ui/Main", 0) == 1;
        let single = self.opt("main/Single", false);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(crate::style::pal().chrome))
            .show(ui, |ui| {
                // Ansicht > Einzelverbindungs-Ansicht: nur die Verbindungsseite
                let mut pane_grip: Option<(Rect, f32)> = None;
                if single {
                } else if stacked {
                    let total = ui.available_height();
                    let r = egui::Panel::top("left_pane")
                        .resizable(false)
                        .exact_size(share_size(total, self.pane_share, 120.0))
                        .frame(egui::Frame::NONE.fill(crate::style::pal().chrome))
                        .show(ui, |ui| self.pane_ui(ui, 0, &mut actions));
                    pane_grip = Some((r.response.rect, total));
                } else {
                    let total = ui.available_width();
                    let r = egui::Panel::left("left_pane")
                        .resizable(false)
                        .exact_size(share_size(total, self.pane_share, 200.0))
                        .frame(egui::Frame::NONE.fill(crate::style::pal().chrome))
                        .show(ui, |ui| self.pane_ui(ui, 0, &mut actions));
                    pane_grip = Some((r.response.rect, total));
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(crate::style::pal().chrome))
                    .show(ui, |ui| self.pane_ui(ui, 1, &mut actions));
                // Griff zuletzt anmelden, damit Liste und Spaltenköpfe ihn nicht verdecken
                if let Some((r, total)) = pane_grip {
                    let (grip, icon) = if stacked {
                        (Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), pos2(r.right(), r.bottom() + 3.0)), egui::CursorIcon::ResizeVertical)
                    } else {
                        (Rect::from_min_max(pos2(r.right() - 3.0, r.top()), pos2(r.right() + 3.0, r.bottom())), egui::CursorIcon::ResizeHorizontal)
                    };
                    let g = ui.interact(grip, ui.id().with("pane_share_grip"), Sense::drag());
                    if g.hovered() || g.dragged() {
                        ui.ctx().set_cursor_icon(icon);
                    }
                    if g.dragged() {
                        let (size, d) = if stacked { (r.height(), g.drag_delta().y) } else { (r.width(), g.drag_delta().x) };
                        self.pane_share = share_after_drag(size, d, total);
                    }
                }
            });
        if let Some((r, total, on_top)) = bottom_grip {
            let y = if on_top { r.bottom() } else { r.top() };
            let grip = Rect::from_min_max(pos2(r.left(), y - 3.0), pos2(r.right(), y + 3.0));
            let g = ui.interact(grip, ui.id().with("bottom_share_grip"), Sense::drag());
            if g.hovered() || g.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            if g.dragged() {
                // unten: nach oben ziehen macht den Bereich größer
                let d = if on_top { g.drag_delta().y } else { -g.drag_delta().y };
                self.bottom_share = share_after_drag(r.height(), d, total);
            }
        }

        self.drag_and_drop(ui, &mut actions);
        crate::dialogs::show(self, ui.ctx(), &mut actions);

        for a in actions {
            self.apply(a);
        }
        self.title_bar.publish(ui.ctx());
        if self.busy() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Preferences > Transfer > Taskbar Caption while a transfer runs.
    fn update_caption(&mut self, ctx: &egui::Context) {
        let cap = self.caption_text();
        if cap != self.caption {
            self.caption = cap.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(cap));
        }
    }

    /// Infobereich: Einstellungen übernehmen, Tooltip nachführen (auch wenn ui() ruht).
    pub fn tray_tick(&mut self) {
        #[cfg(windows)]
        {
            crate::tray::set_auto(self.opt("main/Tray", true));
            if crate::tray::shown() {
                let cap = self.caption_text();
                crate::tray::set_tip(crate::tray::tip(self.opt("main/TrayTip", true), &cap));
            }
        }
    }

    /// Titelleiste: während einer Übertragung nach Einstellungen > Übertragung > Taskleiste.
    fn caption_text(&self) -> String {
        match &self.progress {
            Some(pr) => {
                let fxp = self.queue.iter().find(|q| q.id == pr.id).map(|q| matches!(q.kind, QKind::Fxp)).unwrap_or(false);
                let tpl = if fxp { self.settings.ini.get_or("main", "tbCapFXP", "Fileject %ttr %te %n") } else { self.settings.ini.get_or("main", "tbCapFTP", "Fileject %s %ttr %p %n") }.to_string();
                let secs = pr.started.elapsed().as_secs_f64().max(0.01);
                let rate = (pr.done.saturating_sub(pr.first_done)) as f64 / secs;
                let left = if rate > 1.0 && pr.total > pr.done { ((pr.total - pr.done) as f64 / rate) as u64 } else { 0 };
                let queue_bytes: u64 = self.queue.iter().filter(|q| q.status == QStatus::Pending).map(|q| q.size).sum::<u64>() + pr.total.saturating_sub(pr.done);
                let qleft = if rate > 1.0 { (queue_bytes as f64 / rate) as u64 } else { 0 };
                let pct = if pr.total > 0 { format!("{}%", pr.done * 100 / pr.total) } else { String::new() };
                let site = self.panes.iter().find_map(|p| p.remote.as_ref().filter(|r| r.status == RStatus::Connected).map(|r| r.site.name.clone())).unwrap_or_default();
                let files_n = self.queue.iter().filter(|q| !q.is_dir).count().to_string();
                let dirs_n = self.queue.iter().filter(|q| q.is_dir).count().to_string();
                tpl.replace("%ttr", &files::duration(qleft))
                    .replace("%tsite", &site)
                    .replace("%fsite", &site)
                    .replace("%site", &site)
                    .replace("%te", &files::duration(pr.started.elapsed().as_secs()))
                    .replace("%tr", &files::duration(left))
                    .replace("%s", &files::speed(rate))
                    .replace("%p", &pct)
                    .replace("%n", &pr.file)
                    .replace("%f", &files_n)
                    .replace("%d", &dirs_n)
            }
            None => "Fileject".to_string(),
        }
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if !self.dialogs.is_empty() || ui.ctx().memory(|m| m.focused().is_some()) {
            // Keys go to the dialog or the text field that has focus.
            if !self.dialogs.is_empty() {
                return;
            }
        }
        let typing = ui.ctx().memory(|m| m.focused().is_some()) && ui.ctx().egui_wants_keyboard_input();
        let a = self.active;
        // Strg+V liefert egui je nach Zwischenablage als Paste-Ereignis statt als Taste.
        let pasted = !typing
            && ui.input_mut(|i| {
                let p = i.events.iter().position(|e| matches!(e, egui::Event::Paste(_)));
                p.map(|p| i.events.remove(p)).is_some()
            });
        let tab_switch = self.opt("main/TabV2", true);
        let ctrl_v = crate::keys::Shortcut::parse("Ctrl+V");
        let keymap = &self.keymap;
        let user_cmds = &self.user_cmds;
        ui.input_mut(|i| {
            // Konfigurierbare Kürzel (Einstellungen > Interface > Tastenkürzel). Ist ein Kürzel
            // doppelt belegt, löst nur der erste Befehl der Tabelle aus.
            for info in crate::keys::COMMANDS {
                if typing && !info.while_typing {
                    continue;
                }
                let Some(sc) = keymap.get(info.cmd) else { continue };
                if keymap.command_for(sc) != Some(info.cmd) {
                    continue;
                }
                if sc.pressed(i) || (pasted && Some(sc) == ctrl_v) {
                    if let Some(act) = cmd_action(info.cmd, a) {
                        actions.push(act);
                    }
                }
            }
            // Tastenkürzel eigener Befehle; nicht beim Tippen in Pfadleiste, Raw-Zeile oder
            // Dialogfeldern (das Kürzel ist Freitext, "Entf" oder ein Buchstabe ginge sonst los)
            crate::commands::walk(user_cmds, &mut |at, cmd| {
                if !typing && crate::keys::Shortcut::parse(&cmd.hotkey).is_some_and(|sc| sc.pressed(i)) {
                    actions.push(Action::RunUserCmd(a, at));
                }
            });
            if typing {
                return;
            }
            let mut k = |m: egui::Modifiers, key: Key| i.consume_key(m, key);
            if k(egui::Modifiers::NONE, Key::Backspace) {
                actions.push(Action::Up(a));
            }
            if tab_switch && k(egui::Modifiers::NONE, Key::Tab) {
                actions.push(Action::Activate(1 - a));
            }
            if k(egui::Modifiers::NONE, Key::Enter) {
                let r = self.panes[a].focus;
                actions.push(Action::EnterRow(a, r));
            }
            let p = &mut self.panes[a];
            let n = p.row_count();
            if n > 0 {
                let mut moved = None;
                if k(egui::Modifiers::NONE, Key::ArrowDown) {
                    moved = Some((p.focus + 1).min(n - 1));
                }
                if k(egui::Modifiers::NONE, Key::ArrowUp) {
                    moved = Some(p.focus.saturating_sub(1));
                }
                if k(egui::Modifiers::NONE, Key::Home) {
                    moved = Some(0);
                }
                if k(egui::Modifiers::NONE, Key::End) {
                    moved = Some(n - 1);
                }
                if k(egui::Modifiers::NONE, Key::PageDown) {
                    moved = Some((p.focus + 20).min(n - 1));
                }
                if k(egui::Modifiers::NONE, Key::PageUp) {
                    moved = Some(p.focus.saturating_sub(20));
                }
                // Buchstaben tippen springt zum passenden Eintrag (Explorer, WinSCP); nach einer
                // Sekunde Pause beginnt die Suche neu. Strg/Alt-Kombinationen sind Kürzel.
                let typed: String = if i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command {
                    String::new()
                } else {
                    i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.as_str()) } else { None }).collect()
                };
                if !typed.is_empty() {
                    if i.time - p.find_time > 1.0 {
                        p.find_buf.clear();
                    }
                    p.find_time = i.time;
                    // Leertaste allein ist kein Suchanfang
                    if !(p.find_buf.is_empty() && typed.trim().is_empty()) {
                        p.find_buf.push_str(&typed);
                        let names: Vec<String> = p.entries.iter().map(|e| e.name.clone()).collect();
                        let cur = p.entry_of(p.focus);
                        if let Some(e) = type_find(&names, cur, &p.find_buf) {
                            moved = Some(e + usize::from(p.has_parent()));
                        }
                    }
                }
                if let Some(m) = moved {
                    p.focus = m;
                    p.anchor = m;
                    p.sel.clear();
                    p.sel.insert(m);
                    p.scroll_to = Some(m);
                }
            }
        });
    }

    /// Die Menüs nebeneinander oder alle hinter einem Knopf (Ansicht > Nur ein Menüknopf).
    fn menu_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Eigener Stil der aufgeklappten Menüs, die Zeile selbst stellt `TitleBar`
        let config = egui::containers::menu::MenuConfig::new().style(crate::style::fluent_menu_style);
        let single = self.opt("main/SingleMenu", false);
        frameject::menu::menus_with(ui, single, &config, |ui| self.all_menus(ui, &config, actions));
    }

    fn all_menus(&mut self, ui: &mut egui::Ui, config: &egui::containers::menu::MenuConfig, actions: &mut Vec<Action>) {
        let a = self.active;
        let (k, _) = self.key_labels();
        let menu = |ui: &mut egui::Ui, title: String, add: &mut dyn FnMut(&mut egui::Ui)| {
            frameject::menu::menu(ui, title, config, |ui| add(ui));
        };
        let item = |ui: &mut egui::Ui, art: Art, text: String, key: &str| -> bool { ui.add(mi(art, text).shortcut_text(key.to_string())).clicked() };
        menu(ui, tr("S&ession"), &mut |ui| {
            if item(ui, Art::Connect, trd("Quick Connect"), &k(KCmd::QuickConnect)) {
                actions.push(Action::Open(Dialog::quick()));
            }
            ui.separator();
            sub(ui, Art::Star, tr("Save Path"), |ui| {
                if ui.add(mi(Art::Home, tr("Local Path"))).clicked() {
                    actions.push(Action::Open(Dialog::SavePath(false)));
                }
                if ui.add(mi(Art::Globe, tr("Remote Path"))).clicked() {
                    actions.push(Action::Open(Dialog::SavePath(true)));
                }
            });
            sub(ui, Art::Speed, tr("Speed Limits"), |ui| {
                let d = self.settings.speed_limit_down();
                let u = self.settings.speed_limit_up();
                if ui.add(mi(Art::Download, format!("{} ({})", tr("Download"), if d > 0 { format!("{d} KB/s") } else { "-".into() }))).clicked() {
                    actions.push(Action::Open(Dialog::input(InputKind::SpeedDown, &self.settings.ini.get_or("main", "DSL", "10240").to_string())));
                }
                if ui.add(mi(Art::Upload, format!("{} ({})", tr("Upload"), if u > 0 { format!("{u} KB/s") } else { "-".into() }))).clicked() {
                    actions.push(Action::Open(Dialog::input(InputKind::SpeedUp, &self.settings.ini.get_or("main", "USL", "90").to_string())));
                }
            });
            sub(ui, Art::Gear, tr("Transfer &Mode"), |ui| {
                let m = self.settings.transfer_mode();
                for (v, label) in [(2u8, "ASCII".to_string()), (1, tr("Binary")), (0, tr("Auto"))] {
                    if v == 0 {
                        ui.separator();
                    }
                    if choice(ui, m == v, label).clicked() {
                        self.settings.ini.set("main", "TransferMode", v.to_string());
                        self.settings.save();
                    }
                }
            });
            ui.separator();
            if item(ui, Art::Tray, tr("Minimize to the notification area"), &k(KCmd::MinimizeTray)) {
                actions.push(Action::MinimizeTray);
            }
            ui.separator();
            if item(ui, Art::AppWindow, tr("New Session"), &k(KCmd::NewSession)) {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            ui.separator();
            if item(ui, Art::Exit, tr("E&xit"), &k(KCmd::Exit)) {
                actions.push(Action::Exit);
            }
        });
        menu(ui, tr("&Sites"), &mut |ui| {
            if item(ui, Art::Hosts, trd("Site Manager"), &k(KCmd::SiteManager)) {
                actions.push(Action::Open(Dialog::site_manager(None)));
            }
            let hist = self.site_history();
            ui.add_enabled_ui(!hist.is_empty(), |ui| {
                sub(ui, Art::History, tr("History"), |ui| {
                    for h in &hist {
                        if ui.add(mi(Art::Host, h)).clicked() {
                            match history_site(h, &self.sites.sites) {
                                // Schnellverbindung: ohne Passwort im Dialog vorbelegen
                                Some(s) if h.contains("://") => {
                                    let mut d = Dialog::quick_for(a);
                                    if let Dialog::Quick(q) = &mut d {
                                        q.site = s;
                                    }
                                    actions.push(Action::Open(d));
                                }
                                Some(s) => actions.push(Action::Connect(a, s)),
                                None => {}
                            }
                        }
                    }
                    ui.separator();
                    if ui.add(mi(Art::Trash, tr("Clear History"))).clicked() {
                        actions.push(Action::SiteHistoryClear);
                    }
                });
            });
            ui.separator();
            let cur = self.panes[a].remote.as_ref().filter(|r| r.status == RStatus::Connected).map(|r| r.site.clone());
            if ui.add_enabled(cur.is_some(), mi(Art::Star, trd("Add the connected server"))).clicked() {
                if let Some(s) = cur {
                    actions.push(Action::Open(Dialog::site_sel(s)));
                }
            }
            if ui.add(mi(Art::Download, trd("&Import Sites"))).clicked() {
                actions.push(Action::Open(Dialog::ImportSites));
            }
            if ui.add(mi(Art::Upload, trd("&Export"))).clicked() {
                actions.push(Action::Open(Dialog::ExportSites));
            }
        });
        menu(ui, tr("&Directory"), &mut |ui| {
            if item(ui, Art::Search, trd("Find"), &k(KCmd::Find)) {
                actions.push(Action::Open(Dialog::input(InputKind::Find(a), "")));
            }
            if item(ui, Art::FindNext, tr("Find &Next"), &k(KCmd::FindNext)) {
                actions.push(Action::Open(Dialog::FindNext(a)));
            }
            ui.separator();
            if item(ui, Art::SelectAll, trd("Mask Select"), &k(KCmd::MaskSelect)) {
                actions.push(Action::Open(Dialog::input(InputKind::Mask(a), "*.*")));
            }
            if item(ui, Art::Swap, tr("&Invert Selection"), &k(KCmd::InvertSelection)) {
                actions.push(Action::InvertSel(a));
            }
            ui.separator();
            if ui.add_enabled(self.panes[a].is_remote(), mi(Art::Page, trd("Show the server's own listing"))).clicked() {
                // Im Text-Editor, Titel "Verzeichnis von /pfad"
                let raw = self.panes[a].remote.as_ref().map(|r| r.raw.clone()).unwrap_or_default();
                let text = if raw.is_empty() { "(SFTP)".to_string() } else { raw };
                let title = format!("{} {}", tr("Directory of"), self.panes[a].path);
                actions.push(Action::Open(Dialog::Editor(Box::new(crate::editor::TextEditor::viewer(title, text, self.editor_prefs())))));
            }
            if ui.add(mi(Art::Copy, tr("Copy the folder listing"))).clicked() {
                actions.push(Action::CopyPath(a));
            }
            ui.separator();
            if check_item(ui, Art::Sync, self.sync_browse, tr("Synchronized Browsing"), &k(KCmd::SyncBrowse)) {
                self.sync_browse = !self.sync_browse;
            }
            ui.separator();
            if ui.add(mi(Art::Refresh, tr("Refresh Both Sides"))).clicked() {
                actions.push(Action::Refresh(0));
                actions.push(Action::Refresh(1));
            }
        });
        menu(ui, tr("&Queue"), &mut |ui| {
            if item(ui, Art::Play, tr("Transfer Queue"), &k(KCmd::QueueStart)) {
                actions.push(Action::QueueStart);
            }
            ui.separator();
            if item(ui, Art::History, trd("Restore"), &k(KCmd::RestoreQueue)) {
                actions.push(Action::Open(Dialog::RestoreQueue));
            }
            if ui.add(mi(Art::Open, trd("&Load"))).clicked() {
                actions.push(Action::Open(Dialog::LoadQueue));
            }
            if ui.add(mi(Art::Disk, trd("Save As"))).clicked() {
                actions.push(Action::Open(Dialog::SaveQueue));
            }
            ui.separator();
            if ui.add(mi(Art::Clock, trd("Schedule At"))).clicked() {
                actions.push(Action::Open(Dialog::SchedAt(Box::new(crate::dialogs::SchedDlg::new(self.on_complete)))));
                ui.close();
            }
            sub(ui, Art::Power, tr("When &transfers are done"), |ui| {
                for (v, label) in (0u8..COMPLETE_ACTIONS).map(|v| (v, complete_label(v))) {
                    if choice(ui, self.on_complete == v, label).clicked() {
                        self.on_complete = v;
                    }
                }
            });
            ui.separator();
            if ui.add(mi(Art::Queue, trd("Summary"))).clicked() {
                actions.push(Action::Open(Dialog::QueueInfo));
            }
            ui.separator();
            if ui.add(mi(Art::Trash, tr("Clear"))).clicked() {
                actions.push(Action::QueueClear);
            }
        });
        menu(ui, tr("&Commands"), &mut |ui| {
            if item(ui, Art::Edit, trd("&Edit Commands"), &k(KCmd::EditCommands)) {
                actions.push(Action::Open(Dialog::Cmds(Box::new(crate::dialogs::CmdsDlg::new(self.user_cmds.clone())))));
            }
            ui.separator();
            if item(ui, Art::Monitor, tr("Open in PuTTY"), &k(KCmd::Putty)) {
                actions.push(Action::Putty(a));
            }
            ui.add_enabled_ui(server_commands_ok(self.panes[a].conn_type()), |ui| {
                if item(ui, Art::Terminal, tr("&Raw Command (quote)"), &k(KCmd::RawCommand)) {
                    actions.push(Action::Open(Dialog::input(InputKind::Raw(a), "")));
                }
                user_cmd_menu(ui, &self.user_cmds, a, actions);
            });
        });
        menu(ui, tr("&Tools"), &mut |ui| {
            if item(ui, Art::Download, tr("Manual Get"), &k(KCmd::ManualGet)) {
                actions.push(Action::Open(Dialog::input(InputKind::ManualGet(a), "")));
            }
            sub(ui, Art::Compare, tr("Compare both folders"), |ui| {
                if item(ui, Art::Compare, tr("Compare both folders"), &k(KCmd::CompareFolders)) {
                    actions.push(Action::CompareFolders);
                }
                ui.separator();
                // Optionen, unter cmp/ gespeichert
                let size_on = self.opt("cmp/Size", false);
                for (key, art, label, def, en) in [
                    ("cmp/Case", Art::Font, tr("Case Sensitive"), true, true),
                    ("cmp/Partial", Art::Search, tr("Partial Match"), false, true),
                    ("cmp/Size", Art::Chart, tr("Compare Size"), false, true),
                    ("cmp/Date", Art::Calendar, tr("Compare Date"), false, true),
                    ("cmp/NoAsciiSize", Art::Page, tr("Do not compare size of ASCII files"), false, size_on),
                    ("cmp/NoExt", Art::Filter, tr("File types to leave out"), false, true),
                    ("", Art::Page, String::new(), false, true),
                    ("cmp/Select", Art::SelectAll, tr("Select Unmatched"), false, true),
                    ("cmp/Hide", Art::View, tr("Hide files and folders that match"), true, true),
                ] {
                    if key.is_empty() {
                        ui.separator();
                        continue;
                    }
                    let on = self.opt(key, def);
                    let clicked = ui.add_enabled_ui(en, |ui| check_item(ui, art, on, label, "")).inner;
                    if clicked {
                        let (sec, k) = key.split_once('/').unwrap_or(("cmp", key));
                        self.settings.ini.set(sec, k, if on { "0" } else { "1" });
                        self.settings.save();
                    }
                }
            });
            let hist = self.edit_history();
            ui.add_enabled_ui(!hist.is_empty(), |ui| {
                sub(ui, Art::History, tr("Edit History"), |ui| {
                    for h in &hist {
                        let (site, path) = h.split_once('\t').unwrap_or(("", h));
                        if ui.add(mi(Art::Page, format!("{path}  ({site})"))).clicked() {
                            actions.push(Action::EditReopen(h.clone()));
                        }
                    }
                    ui.separator();
                    if ui.add(mi(Art::Trash, tr("Clear History"))).clicked() {
                        actions.push(Action::EditHistoryClear);
                    }
                });
            });
            if ui.add(mi(Art::Page, trd("Text &Editor"))).clicked() {
                actions.push(Action::Open(Dialog::Editor(Box::new(crate::editor::TextEditor::with_prefs(None, self.editor_prefs(), false, String::new())))));
                ui.close();
            }
            if ui.add(mi(Art::Calendar, trd("Schedule"))).clicked() {
                actions.push(Action::Open(Dialog::Tasks(Box::new(crate::dialogs::TasksDlg::load(&self.paths)))));
                ui.close();
            }
            // nur mit Verbindung
            let sp = self.scan_pane();
            if ui.add_enabled(sp.is_some(), mi(Art::Search, trd("Site File Search"))).clicked() {
                if let Some(i) = sp {
                    let site = self.panes[i].remote.as_ref().map(|r| r.site.display_path()).unwrap_or_default();
                    actions.push(Action::Open(Dialog::Find(Box::new(crate::dialogs::FindDlg::new(i, self.panes[i].path.clone(), site)))));
                }
                ui.close();
            }
            if ui.add_enabled(sp.is_some(), mi(Art::Chart, trd("&Calculate Used Site Space"))).clicked() {
                if let Some(i) = sp {
                    actions.push(Action::Open(Dialog::Space(Box::new(crate::dialogs::SpaceDlg::new(i, self.panes[i].path.clone())))));
                }
                ui.close();
            }
            sub(ui, Art::Filter, tr("Selective &Transfer"), |ui| {
                // aktiver Regelsatz zum Auswählen
                let active = self.settings.ini.get_or("main", "SelTrans", "").to_string();
                let mut pick: Option<String> = None;
                if choice(ui, active.is_empty(), tr("(none)")).clicked() {
                    pick = Some(String::new());
                }
                for set in self.rule_sets() {
                    if choice(ui, active == set.name, &set.name).clicked() {
                        pick = Some(set.name.clone());
                    }
                }
                if let Some(n) = pick {
                    self.settings.ini.set("main", "SelTrans", n);
                    self.settings.save();
                    ui.close();
                }
                ui.separator();
                if ui.add(mi(Art::Edit, tr("Change selective transfer"))).clicked() {
                    actions.push(Action::Open(Dialog::SelTrans(Box::new(crate::dialogs::SelDlg::new(self.rule_sets(), &active)))));
                    ui.close();
                }
                if ui.add(mi(Art::Skip, format!("{}...", tr("Skip List")))).clicked() {
                    let ini = &self.settings.ini;
                    actions.push(Action::Open(Dialog::SkipList(Box::new(crate::dialogs::SkipDlg {
                        rules: crate::skip::decode_list(ini.get_or("SkipList", "Entries", "")),
                        enabled: Some(ini.get_num("SkipList", "Enabled", 0) == 1),
                        ..Default::default()
                    }))));
                }
            });
            ui.separator();
            sub(ui, Art::Paste, tr("Clip&board"), |ui| {
                if check_item(ui, Art::View, self.clip_mon, tr("Watch"), "") {
                    self.clip_mon = !self.clip_mon;
                    self.clip_seq = crate::clip::sequence();
                    self.settings.ini.set("main", "ClipMon", if self.clip_mon { "1" } else { "0" });
                    self.settings.save();
                }
                ui.separator();
                if check_item(ui, Art::Transfer, self.clip_auto, tr("Auto Transfer"), "") {
                    self.clip_auto = !self.clip_auto;
                    self.settings.ini.set("main", "ClipAuto", if self.clip_auto { "1" } else { "0" });
                    self.settings.save();
                }
            });
                sub(ui, Art::Flag, tr("Marked List"), |ui| {
                    if item(ui, Art::Flag, tr("Mark/Unmark"), &k(KCmd::MarkToggle)) {
                        actions.push(Action::MarkToggle(a));
                    }
                    if item(ui, Art::SelectAll, tr("Select Marked"), &k(KCmd::MarkSelect)) {
                        actions.push(Action::MarkSelect(a));
                    }
                    if item(ui, Art::Delete, tr("Delete"), &k(KCmd::MarkClear)) {
                        actions.push(Action::MarkClear);
                    }
                    ui.separator();
                    if item(ui, Art::Paste, tr("Import from Clipboard"), &k(KCmd::MarkImport)) {
                        actions.push(Action::MarkImport);
                    }
                    if item(ui, Art::Copy, tr("Export to Clipboard"), &k(KCmd::MarkExport)) {
                        actions.push(Action::MarkExport);
                    }
                });
        });
        menu(ui, tr("&View"), &mut |ui| {
            if check_item(ui, Art::Tree, self.panes[0].show_tree, tr("Left folder tree"), "") {
                actions.push(Action::ToggleTree(0));
            }
            if check_item(ui, Art::Tree, self.panes[1].show_tree, tr("Right folder tree"), "") {
                actions.push(Action::ToggleTree(1));
            }
            if check_item(ui, Art::Logbook, self.show_status, tr("Status Window"), "") {
                self.show_status = !self.show_status;
            }
            if check_item(ui, Art::Overview, self.show_graph, tr("Graph"), "") {
                self.show_graph = !self.show_graph;
                self.settings.ini.set("main", "ShowGraph", if self.show_graph { "1" } else { "0" });
                self.settings.save();
            }
            if check_item(ui, Art::Queue, self.show_queue, tr("Queue window"), "") {
                self.show_queue = !self.show_queue;
            }
            if check_item(ui, Art::Terminal, self.show_rawline, tr("Command &line for the server"), "") {
                self.show_rawline = !self.show_rawline;
            }
            let edits_open = self.dialogs.iter().any(|d| matches!(d, Dialog::ActiveEdits));
            if check_item(ui, Art::Edit, edits_open, tr("Active Edits"), "") {
                if edits_open {
                    self.dialogs.retain(|d| !matches!(d, Dialog::ActiveEdits));
                } else {
                    actions.push(Action::Open(Dialog::ActiveEdits));
                }
            }
            ui.separator();
            if ui.add(mi(Art::Swap, tr("Swap &Panes"))).clicked() {
                actions.push(Action::SwapPanes);
            }
            let single = self.opt("main/Single", false);
            if check_item(ui, Art::Single, single, tr("One connection only"), "") {
                self.settings.ini.set("main", "Single", if single { "0" } else { "1" });
                self.settings.save();
            }
            ui.separator();
            let merged = self.opt("main/MenuInTitle", true);
            if check_item(ui, Art::AppWindow, merged, tr("Menu in the title bar"), "") {
                self.settings.ini.set("main", "MenuInTitle", if merged { "0" } else { "1" });
                self.settings.save();
            }
            let single = self.opt("main/SingleMenu", false);
            if check_item(ui, Art::AppWindow, single, tr("Single menu button"), "") {
                self.settings.ini.set("main", "SingleMenu", if single { "0" } else { "1" });
                self.settings.save();
            }
            ui.separator();
            self.look_menus(ui);
            sub(ui, Art::Language, tr("Language"), |ui| {
                if ui.add(mi(Art::Edit, tr("Translate..."))).clicked() {
                    actions.push(Action::Translate);
                    ui.close();
                }
                if ui.add(mi(Art::Download, tr("Install Language File..."))).clicked() {
                    actions.push(Action::InstallLanguage);
                    ui.close();
                }
                ui.separator();
                // eingebaute Sprachen, dazu Sprachdateien aus dem Datenordner
                let current = i18n::current_name();
                for c in self.lang_choices.clone() {
                    if choice(ui, c.name.eq_ignore_ascii_case(&current), i18n::display_name(&c.name)).clicked() {
                        self.set_language(c);
                    }
                }
            });
        });
        menu(ui, tr("&Options"), &mut |ui| {
            if item(ui, Art::Gear, trd("Preferences"), &k(KCmd::Preferences)) {
                actions.push(Action::Open(Dialog::prefs()));
            }
            if ui.add(mi(Art::Compare, trd("File Exists Rules"))).clicked() {
                actions.push(Action::Open(Dialog::exists_rules()));
            }
            if ui.add(mi(Art::Filter, trd("Filters"))).clicked() {
                actions.push(Action::Open(Dialog::Filter(Box::new(crate::dialogs::FilterDlg::load(self)))));
                ui.close();
            }
            if ui.add(mi(Art::AppWindow, trd("File Associations"))).clicked() {
                actions.push(Action::Open(Dialog::Assoc(Box::new(crate::dialogs::AssocDlg::new(self.assocs())))));
                ui.close();
            }
            ui.separator();
            if ui.add(mi(Art::SshKey, trd("SSH Key Management"))).clicked() {
                actions.push(Action::Open(Dialog::Keys(Box::new(self.ssh_view()))));
                ui.close();
            }
            ui.separator();
            sub(ui, Art::Archive, tr("Back up or restore settings"), |ui| {
                if ui.add(mi(Art::Archive, trd("Backup"))).clicked() {
                    actions.push(Action::Open(Dialog::Backup));
                }
                if ui.add(mi(Art::History, trd("Restore"))).clicked() {
                    actions.push(Action::Open(Dialog::RestorePick));
                }
            });
        });
        menu(ui, tr("Security"), &mut |ui| {
            let (locked, has) = (self.sites_locked.is_some(), self.site_pass.is_some());
            let dlg = |mode: u8| Dialog::SitePass { mode, p1: String::new(), p2: String::new(), error: String::new() };
            if locked && ui.add(mi(Art::Key, trd("Unlock Site Manager"))).clicked() {
                actions.push(Action::Open(dlg(0)));
                ui.close();
            }
            if ui.add_enabled(!locked && !has, mi(Art::Lock, trd("Set Site Manager Password"))).clicked() {
                actions.push(Action::Open(dlg(1)));
                ui.close();
            }
            if ui.add_enabled(!locked && has, mi(Art::Key, trd("Change Site Manager Password"))).clicked() {
                actions.push(Action::Open(dlg(2)));
                ui.close();
            }
            if ui.add_enabled(!locked && has, mi(Art::Delete, trd("Remove Site Manager Password"))).clicked() {
                actions.push(Action::Open(dlg(3)));
                ui.close();
            }
        });
        menu(ui, tr("&Help"), &mut |ui| {
            if item(ui, Art::Help, tr("Quick guide"), &k(KCmd::Help)) {
                actions.push(Action::Guide);
            }
            if ui.add(mi(Art::Refresh, tr("Check for updates"))).clicked() {
                actions.push(Action::UpdateCheck);
                ui.close();
            }
            ui.separator();
            if ui.add(mi(Art::Info, trd("About Fileject"))).clicked() {
                actions.push(Action::Open(Dialog::About));
                ui.close();
            }
        });
    }

    fn pane_ui(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let full = ui.max_rect();
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        if ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().map(|p| full.contains(p)).unwrap_or(false)) {
            actions.push(Action::Activate(i));
        }
        // Trennlinie am rechten Rand der linken Seite
        let modern = crate::style::modern();
        if modern {
            self.pane_tab(ui, i, actions);
        }
        self.toolbar(ui, i, actions);
        self.path_bar(ui, i, actions);
        if !modern {
            self.site_bar(ui, i);
        }
        let status_h = if modern { 24.0 } else { PANE_STATUS_H };
        let list_h = (ui.available_height() - status_h).max(40.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), list_h), Sense::hover());
        // Ansicht > Baum: links neben (vertikal) oder über (horizontal) der Liste
        let list_rect = if self.panes[i].show_tree {
            let (tree_rect, rest) = if self.num("ui/Tree", 0) == 1 {
                let h = (area.height() * 0.35).round();
                (Rect::from_min_max(area.min, pos2(area.max.x, area.top() + h)), Rect::from_min_max(pos2(area.left(), area.top() + h + 1.0), area.max))
            } else {
                let w = (area.width() * 0.35).round().clamp(120.0, 320.0);
                (Rect::from_min_max(area.min, pos2(area.left() + w, area.max.y)), Rect::from_min_max(pos2(area.left() + w + 1.0, area.top()), area.max))
            };
            ui.painter().rect_filled(area, 0.0, crate::style::pal().split);
            let mut t = ui.new_child(egui::UiBuilder::new().max_rect(tree_rect).layout(egui::Layout::top_down(egui::Align::Min)).id_salt(("tree", i)));
            self.tree_ui(&mut t, i, actions);
            rest
        } else {
            area
        };
        self.panes[i].list_rect = list_rect;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        self.file_list(&mut child, i, actions);
        // Pane status: summary and title on green when active.
        let (srect, sresp) = ui.allocate_exact_size(vec2(ui.available_width(), status_h), Sense::click());
        let pane_name = self.panes[i].title();
        sresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Pane, true, pane_name.clone()));
        let p = ui.painter();
        let active = self.active == i;
        let (on, off) = (self.color("color/InfoActive", crate::style::light().status_active, crate::style::dark().status_active), self.color("color/InfoNormal", crate::style::light().status_off, crate::style::dark().status_off));
        p.rect_filled(srect, 0.0, if active { on } else { off });
        p.line_segment([srect.left_top(), srect.right_top()], Stroke::new(1.0, crate::style::pal().line));
        let font = FontId::proportional(11.0);
        if modern {
            p.text(pos2(srect.left() + 8.0, srect.center().y), Align2::LEFT_CENTER, self.panes[i].summary(), font, crate::style::pal().weak);
        } else {
            p.text(pos2(srect.center().x, srect.top() + 11.0), Align2::CENTER_CENTER, self.panes[i].summary(), font.clone(), crate::style::pal().text);
            p.text(pos2(srect.center().x, srect.top() + 27.0), Align2::CENTER_CENTER, self.panes[i].title(), font, crate::style::pal().text);
        }
        if sresp.clicked() {
            actions.push(Action::Activate(i));
        }
        sresp.context_menu(|ui| {
            if ui.add(mi(Art::Hosts, trd("Site Manager"))).clicked() {
                actions.push(Action::Open(Dialog::site_manager_for(i)));
                ui.close();
            }
            if self.panes[i].is_remote() && ui.add(mi(Art::Disconnect, tr("Disconnect"))).clicked() {
                actions.push(Action::Disconnect(i));
                ui.close();
            }
        });
    }

    /// Design "Modern": Reiter über der Seite mit Name und Verbindung, statt Serverleiste und
    /// grüner Statusfläche. Die aktive Seite trägt oben einen Strich in der Akzentfarbe.
    fn pane_tab(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TAB_H), Sense::click());
        let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
        let (name, detail) = self.panes[i].site_line(&computer);
        let t = crate::style::tokens();
        let active = self.active == i;
        let p = ui.painter_at(rect);
        crate::style::bar(&p, rect, t.strip);
        frameject::look::tab(&p, rect, if self.panes[i].is_remote() { Art::Host } else { Art::Monitor }, &name, &detail, FontId::new(12.0, egui::FontFamily::Name("bold".into())), active, t);
        let label = if detail.is_empty() { name } else { format!("{name}  {detail}") };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label.clone()));
        if resp.clicked() {
            actions.push(Action::Activate(i));
        }
        resp.context_menu(|ui| {
            if ui.add(mi(Art::Hosts, trd("Site Manager"))).clicked() {
                actions.push(Action::Open(Dialog::site_manager_for(i)));
                ui.close();
            }
            if ui.add(mi(Art::Connect, trd("Quick Connect"))).clicked() {
                actions.push(Action::Open(Dialog::quick_for(i)));
                ui.close();
            }
        });
    }

    /// Leiste unter der Pfadleiste: mit welchem Server diese Seite verbunden ist. Steht auf
    /// beiden Seiten immer da, damit die Spaltenköpfe auf gleicher Höhe bleiben.
    fn site_bar(&mut self, ui: &mut egui::Ui, i: usize) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), SITEBAR_H), Sense::hover());
        let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
        let (name, detail) = self.panes[i].site_line(&computer);
        let pal = crate::style::pal();
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, pal.header);
        p.line_segment([rect.left_bottom() - vec2(0.0, 0.5), rect.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0, pal.line));
        // Name fett und Verbindungsdaten grau, zusammen mittig.
        let bold = FontId::new(12.0, egui::FontFamily::Name("bold".into()));
        let g_name = p.layout_no_wrap(name.clone(), bold, pal.text);
        let g_detail = (!detail.is_empty()).then(|| p.layout_no_wrap(detail.clone(), FontId::proportional(11.5), pal.weak));
        let gap = if g_detail.is_some() { 10.0 } else { 0.0 };
        let total = g_name.size().x + gap + g_detail.as_ref().map(|g| g.size().x).unwrap_or(0.0);
        let mut x = (rect.center().x - total / 2.0).max(rect.left() + 8.0);
        let name_w = g_name.size().x;
        p.galley(pos2(x, rect.center().y - g_name.size().y / 2.0), g_name, pal.text);
        x += name_w + gap;
        if let Some(g) = g_detail {
            p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, pal.weak);
        }
        let label = if detail.is_empty() { name } else { format!("{name}  {detail}") };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label.clone()));
        resp.on_hover_text(label);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let (_, kt) = self.key_labels();
        let (rect, tb) = ui.allocate_exact_size(vec2(ui.available_width(), if crate::style::modern() { 34.0 } else { TOOLBAR_H }), Sense::hover());
        let modern = crate::style::modern();
        let tb_name = format!("{} toolbar", self.panes[i].title());
        tb.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Toolbar, true, tb_name.clone()));
        let painter = ui.painter_at(rect);
        crate::style::bar(&painter, rect, crate::style::pal().chrome);
        painter.line_segment([rect.left_bottom() - vec2(0.0, 1.0), rect.right_bottom() - vec2(0.0, 1.0)], Stroke::new(1.0, crate::style::pal().line));
        let pane = &self.panes[i];
        let mut x = rect.left() + 4.0;
        let y = rect.top() + if modern { 3.0 } else { 2.0 };
        if modern {
            x = rect.left() + 6.0;
        } else if !pane.is_remote() {
            let g = painter.layout_no_wrap(tr("Local Browser"), FontId::proportional(14.0), crate::style::pal().weak);
            let tr_rect = Rect::from_min_size(pos2(x + 2.0, rect.center().y - g.size().y / 2.0), g.size());
            painter.galley(tr_rect.min, g, crate::style::pal().weak);
            let resp = ui.interact(tr_rect, ui.id().with(("title", i)), Sense::click());
            resp.context_menu(|ui| {
                if ui.add(mi(Art::Hosts, trd("Site Manager"))).clicked() {
                    actions.push(Action::Open(Dialog::site_manager_for(i)));
                    ui.close();
                }
                if ui.add(mi(Art::Connect, trd("Quick Connect"))).clicked() {
                    actions.push(Action::Open(Dialog::quick_for(i)));
                    ui.close();
                }
            });
            x = rect.left() + 120.0;
        }
        let connected = pane.connected();
        let usable = pane.usable();
        let any_transfer = self.progress.is_some();
        let has_queue = !self.queue.is_empty();
        let btn = |ui: &mut egui::Ui, x: &mut f32, icon: Icon, enabled: bool, tip: String, toggled: bool| -> bool {
            let side = if modern { 28.0 } else { 34.0 };
            let r = Rect::from_min_size(pos2(*x, y), vec2(side, side));
            *x += if modern { 31.0 } else { 38.5 };
            let resp = ui.interact(r, ui.id().with(("tb", i, icon as u8, *x as i32)), if enabled { Sense::click() } else { Sense::hover() });
            let p = ui.painter();
            if modern {
                let pal = crate::style::pal();
                if toggled || (enabled && resp.hovered()) {
                    p.rect_filled(r, crate::style::RADIUS_CONTROL, if toggled { pal.control_pressed } else { pal.control_hover });
                }
            } else if toggled {
                p.rect(r, 0.0, crate::style::pal().pressed, Stroke::new(1.0, crate::style::pal().accent), StrokeKind::Inside);
            } else if enabled && resp.hovered() {
                p.rect(r, 0.0, crate::style::pal().hover, Stroke::new(1.0, crate::style::pal().pressed), StrokeKind::Inside);
            }
            icons::draw(p, r.shrink(if modern { 4.0 } else { 1.0 }), icon, enabled);
            let clicked = resp.clicked();
            let name = tip.clone();
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name.clone()));
            resp.on_hover_text(tip);
            clicked
        };
        if pane.is_remote() {
            let can_connect = !connected && pane.remote.as_ref().map(|r| r.status != RStatus::Connecting).unwrap_or(true);
            if btn(ui, &mut x, Icon::Connect, true, format!("{}{}", tr("Connect"), kt(KCmd::Connect)), false) && can_connect {
                actions.push(Action::Open(Dialog::site_manager_for(i)));
            } else if connected && ui.input(|_| false) {
            }
            let busy = pane.remote.as_ref().map(|r| r.status != RStatus::Idle).unwrap_or(false);
            if btn(ui, &mut x, Icon::Disconnect, busy, format!("{}{}", tr("Disconnect"), kt(KCmd::Disconnect)), false) {
                actions.push(Action::Disconnect(i));
            }
            let abortable = any_transfer || pane.remote.as_ref().map(|r| r.busy).unwrap_or(false);
            if btn(ui, &mut x, Icon::Abort, abortable, tr("Abort"), false) {
                actions.push(Action::Abort);
            }
        }
        if modern && pane.is_remote() {
            frameject::look::tool_sep(&painter, &mut x, rect, crate::style::tokens());
        }
        if btn(ui, &mut x, Icon::Pause, any_transfer, format!("{}{}", tr("Pause once this file is done"), kt(KCmd::QueueStopAfter)), self.stop_after_current) {
            actions.push(Action::QueueStopAfter);
        }
        if btn(ui, &mut x, Icon::Play, has_queue && !self.queue_running, format!("{}{}", tr("Transfer Queue"), kt(KCmd::QueueStart)), false) {
            actions.push(Action::QueueStart);
        }
        // Drop-down next to "transfer queue": queue actions.
        let dd = Rect::from_min_size(pos2(x - 4.0, y), vec2(12.0, if modern { 28.0 } else { 34.0 }));
        icons::dropdown(ui.painter(), dd.center(), has_queue);
        let dresp = ui.interact(dd, ui.id().with(("dd", i)), Sense::click());
        egui::Popup::menu(&dresp).show(|ui| {
            if ui.add(mi(Art::Play, tr("Transfer Queue"))).clicked() {
                actions.push(Action::QueueStart);
            }
            if ui.add(mi(Art::Trash, tr("Clear Queue"))).clicked() {
                actions.push(Action::QueueClear);
            }
            if ui.add(mi(Art::Disk, trd("Save As"))).clicked() {
                actions.push(Action::Open(Dialog::SaveQueue));
            }
            if ui.add(mi(Art::Open, trd("&Load"))).clicked() {
                actions.push(Action::Open(Dialog::LoadQueue));
            }
        });
        x += 16.0;
        if modern {
            frameject::look::tool_sep(&painter, &mut x, rect, crate::style::tokens());
        }
        let other_usable = self.panes[1 - i].usable() && (pane.is_remote() || self.panes[1 - i].is_remote());
        let can_transfer = usable && other_usable && !self.panes[i].sel.is_empty();
        if btn(ui, &mut x, Icon::Transfer, can_transfer, format!("{}{}", tr("Transfer Selected"), kt(KCmd::Transfer)), false) {
            actions.push(Action::Transfer(i, false));
        }
        if btn(ui, &mut x, Icon::Refresh, usable, format!("{}{}", tr("Refresh"), kt(KCmd::Refresh)), false) {
            actions.push(Action::Refresh(i));
        }
        if modern {
            frameject::look::tool_sep(&painter, &mut x, rect, crate::style::tokens());
        }
        // Haus (gedrückt) = lokaler Browser, Kugel = Remote Browser; ein Klick
        // schaltet die Seite um. So lassen sich auch links Server verbinden (FXP).
        if !pane.is_remote() {
            if btn(ui, &mut x, Icon::Home, true, tr("Remote Browser"), true) {
                actions.push(Action::ToggleBrowser(i));
            }
        } else if btn(ui, &mut x, Icon::Globe, true, tr("Local Browser"), false) {
            actions.push(Action::ToggleBrowser(i));
        }
    }

    /// Kontextmenü > URL kopieren: Web-URL, wenn die Seite eine Zuordnung zum Web-Stammordner
    /// hat (Seite > Optionen > URL kopieren - Mapping), sonst die Server-URL des Ordners.
    fn copy_url(&self, i: usize) {
        let pane = &self.panes[i];
        let Some(r) = pane.remote.as_ref() else { return };
        let s = &r.site;
        let http = Self::site_val(s, "http").unwrap_or_default();
        let root = Self::site_val(s, "webroot").unwrap_or_default();
        let base = if !http.is_empty() && pane.path.starts_with(root.as_str()) {
            format!("{}/{}", http.trim_end_matches('/'), pane.path[root.len()..].trim_start_matches('/'))
        } else {
            let mut u = s.clone();
            u.remote_path = pane.path.clone();
            u.url(false)
        };
        // Markierte Einträge: je Zeile eine URL, sonst der Ordner selbst.
        let names: Vec<String> = pane.selected_entries().into_iter().map(|e| e.name).collect();
        let text = if names.is_empty() {
            base
        } else {
            names.iter().map(|n| format!("{}/{}", base.trim_end_matches('/'), n)).collect::<Vec<_>>().join("\r\n")
        };
        if let Some(ctx) = crate::style::CTX.get() {
            ctx.copy_text(text);
        }
    }

    fn path_bar(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let (_, kt) = self.key_labels();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), PATHBAR_H), Sense::hover());
        let p = ui.painter_at(rect);
        p.line_segment([rect.left_bottom() - vec2(0.0, 1.0), rect.right_bottom() - vec2(0.0, 1.0)], Stroke::new(1.0, if crate::style::modern() { crate::style::pal().line } else { crate::style::pal().border }));
        let usable = self.panes[i].usable();
        let y = rect.top() + 7.0;
        let small = |ui: &mut egui::Ui, x: f32, icon: Icon, usable: bool, tip: String| -> bool {
            let r = Rect::from_min_size(pos2(x, y), vec2(22.0, 22.0));
            let resp = ui.interact(r, ui.id().with(("pb", i, icon as u8)), if usable { Sense::click() } else { Sense::hover() });
            if usable && resp.hovered() {
                if crate::style::modern() {
                    ui.painter().rect_filled(r, crate::style::RADIUS_CONTROL, crate::style::pal().control_hover);
                } else {
                    ui.painter().rect_filled(r, 0.0, crate::style::pal().hover);
                }
            }
            icons::draw(ui.painter(), r.shrink(if crate::style::modern() { 3.0 } else { 2.0 }), icon, usable);
            let c = resp.clicked();
            let name = tip.clone();
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, usable, name.clone()));
            resp.on_hover_text(tip);
            c
        };
        if small(ui, rect.left() + 6.0, Icon::NavTree, usable, tr("Navigation Tree")) {
            actions.push(Action::ToggleTree(i));
        }
        if small(ui, rect.left() + 31.0, Icon::Star, usable, format!("{}{}", tr("Folder Bookmarks"), kt(KCmd::Bookmarks))) {
            actions.push(Action::Open(Dialog::Bookmarks(i)));
        }
        if small(ui, rect.left() + 56.0, Icon::Back, usable, tr("Parent Directory")) {
            actions.push(Action::Up(i));
        }
        // Auf der Serverseite rechts neben der Pfadleiste: Strg+P als Knopf
        let shell = self.panes[i].is_remote();
        if shell && small(ui, rect.right() - 26.0, Icon::Terminal, self.panes[i].shell_ok(self.opt("putty/Telnet", false)), format!("{}{}", tr("Open in terminal"), kt(KCmd::Putty))) {
            actions.push(Action::Putty(i));
        }
        let combo = Rect::from_min_size(pos2(rect.left() + 85.0, rect.top() + 5.0), vec2(rect.width() - if shell { 114.0 } else { 89.0 }, 22.0));
        let border = if usable { crate::style::pal().combo_border } else { crate::style::pal().combo_border_off };
        ui.painter().rect(combo, if crate::style::modern() { crate::style::RADIUS_CONTROL } else { 0 }, crate::style::pal().surface, Stroke::new(1.0, border), StrokeKind::Inside);
        if !self.panes[i].is_remote() {
            icons::folder(ui.painter(), Rect::from_min_size(pos2(combo.left() + 5.0, combo.center().y - 7.0), vec2(14.0, 14.0)));
        }
        let text_rect = Rect::from_min_max(pos2(combo.left() + 23.0, combo.top() + 2.0), pos2(combo.right() - 22.0, combo.bottom() - 2.0));
        let dd_rect = Rect::from_min_max(pos2(combo.right() - 20.0, combo.top()), combo.right_bottom());
        icons::dropdown(ui.painter(), dd_rect.center(), usable);
        let pane = &mut self.panes[i];
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let edit = egui::TextEdit::singleline(&mut pane.path_edit).id_salt(("path", i))
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(11.0))
            .desired_width(text_rect.width())
            .interactive(usable);
        let resp = child.add(edit);
        frameject::textmenu::attach(&resp, &mut pane.path_edit, usable);
        // Lokal der Name des Ordners, sonst der Titel der Seite.
        let combo_name = if pane.is_remote() {
            tr("Remote Browser")
        } else {
            Path::new(&pane.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| tr("My Computer"))
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, combo_name.clone()));
        if resp.lost_focus() && child.input(|i| i.key_pressed(Key::Enter)) {
            actions.push(Action::GoPath(i, pane.path_edit.clone()));
        }
        let dresp = ui.interact(dd_rect, ui.id().with(("pathdd", i)), Sense::click());
        dresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, usable, tr("Drop-down button")));
        let mut choices: Vec<(String, String)> = Vec::new();
        if pane.is_remote() {
            for h in &pane.history {
                choices.push((h.clone(), h.clone()));
            }
            choices.push(("/".into(), "/".into()));
        } else {
            choices.push((tr("My Computer"), String::new()));
            for d in files::drives() {
                choices.push((d.name.clone(), d.name.trim_end_matches('\\').to_string()));
            }
            let home = files::documents_dir().to_string_lossy().into_owned();
            choices.push((home.clone(), home));
            if let Some(up) = std::env::var_os("USERPROFILE") {
                let desk = PathBuf::from(up).join("Desktop");
                choices.push((desk.to_string_lossy().into_owned(), desk.to_string_lossy().into_owned()));
            }
            for h in &pane.history {
                choices.push((h.clone(), h.clone()));
            }
        }
        egui::Popup::menu(&dresp).width(combo.width()).show(|ui| {
            for (label, target) in &choices {
                if ui.add(mi(path_art(target), label)).clicked() {
                    actions.push(Action::GoPath(i, target.clone()));
                }
            }
        });
    }

    fn columns(&self, i: usize) -> Vec<(String, bool)> {
        let mut c = vec![(tr("Name"), false), (tr("Size"), true), (tr("Date Modified"), false)];
        if self.panes[i].is_remote() {
            c.push((tr("Owner"), false));
            c.push((tr("Group"), false));
            c.push((tr("Attrib"), false));
        }
        c
    }

    fn file_list(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let cols = self.columns(i);
        let rect = ui.max_rect();
        let list_text = self.color("color/ListText", crate::style::light().text, crate::style::dark().text);
        let marked_color = self.color("color/Marked", Color32::from_rgb(255, 0, 0), Color32::from_rgb(0xff, 0x6b, 0x6b));
        // Optionen > Filter: Hervorheben und übersprungene Einträge
        let highlight = self.opt("filter/HighlightOn", true).then(|| self.settings.highlight());
        let skip_rules = if self.settings.ini.get_num("SkipList", "Enabled", 0) == 1 { crate::skip::decode_list(self.settings.ini.get_or("SkipList", "Entries", "")) } else { Vec::new() };
        let skip_color = self.color("filter/SkipColor", Color32::from_gray(0x80), Color32::from_gray(0x90));
        let list_bg = if self.panes[i].usable() { self.color("color/ListBg", crate::style::light().surface, crate::style::dark().surface) } else { self.color("color/ListBgOff", crate::style::light().surface, crate::style::dark().page_bg) };
        let grid_lines = self.opt("browse/Grid", false);
        let focused = ui.input(|inp| inp.viewport().focused.unwrap_or(true));
        let active = self.active == i && focused && self.screenshot.is_none();
        {
            let pane = &mut self.panes[i];
            while pane.widths.len() < cols.len() {
                pane.widths.push(70.0);
            }
        }
        // Einstellungen > Dateibrowser > "Spalten automatisch": nach neuem Inhalt anpassen
        if self.panes[i].autosize && self.opt("browse/AutoCols", true) && rect.width() > 0.0 {
            let f = FontId::proportional(crate::style::LIST_FONT);
            let painter = ui.painter();
            let measure = |s: &str| painter.layout_no_wrap(s.to_string(), f.clone(), Color32::BLACK).size().x;
            let pane = &self.panes[i];
            let mut need: Vec<f32> = cols.iter().map(|(t, _)| measure(t) + 24.0).collect();
            for e in pane.entries.iter().take(2000) {
                let cells = [e.name.clone(), if e.is_dir { String::new() } else { files::size_list(e.size) }, files::date(&e.modified), e.owner.clone(), e.group.clone(), e.attrib.clone()];
                for (c, t) in cells.iter().enumerate().take(need.len()) {
                    need[c] = need[c].max(measure(t) + if c == 0 { 30.0 } else { 14.0 });
                }
            }
            self.panes[i].widths = fit_widths(&need, rect.width() - 18.0);
            self.panes[i].autosize = false;
        }
        // Header
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
        let hdr = ui.allocate_rect(header, Sense::hover());
        hdr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Header, true, "Header"));
        let painter = ui.painter_at(rect);
        painter.rect_filled(header, 0.0, crate::style::pal().chrome);
        let mut x = rect.left();
        let mut edges = Vec::new();
        for (c, (title, right)) in cols.iter().enumerate() {
            let w = self.panes[i].widths[c];
            let cr = Rect::from_min_size(pos2(x, header.top()), vec2(w, HEADER_H));
            let sort = (self.panes[i].sort_col == c).then_some(self.panes[i].sort_asc);
            let resp = header_cell(ui, &painter, cr, ui.id().with(("hdr", i, c)), title, *right, sort);
            if resp.clicked() {
                actions.push(Action::Sort(i, c));
            }
            edges.push(cr.right());
            x += w;
        }
        // Column resizing
        for (c, &ex) in edges.iter().enumerate() {
            let er = Rect::from_min_max(pos2(ex - 3.0, header.top()), pos2(ex + 3.0, header.bottom()));
            let resp = ui.interact(er, ui.id().with(("edge", i, c)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.dragged() {
                let w = &mut self.panes[i].widths[c];
                *w = (*w + resp.drag_delta().x).max(30.0);
            }
        }
        // Body
        let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
        painter.rect_filled(body, 0.0, list_bg);
        for &ex in &edges {
            painter.line_segment([pos2(ex - 0.5, body.top()), pos2(ex - 0.5, body.bottom())], Stroke::new(1.0, crate::style::pal().grid));
        }
        let n = self.panes[i].row_count();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let scroll_to = self.panes[i].scroll_to.take();
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("list", self.panes[i].id));
        if let Some(o) = self.panes[i].scroll_offset.take() {
            area = area.vertical_scroll_offset(o.max(0.0));
        }
        if let Some(r) = scroll_to {
            let top = r as f32 * crate::style::LIST_ROW;
            let cur = child.ctx().memory(|_| 0.0);
            let _ = cur;
            area = area.vertical_scroll_offset((top - body.height() / 2.0).max(0.0));
        }
        let widths = self.panes[i].widths.clone();
        let full_row = self.opt("browse/FullRow", true);
        // Einstellungen > Dateibrowser > "Allgemeine Shell-Symbole": je Dateityp; aus: lokale
        // Dateien mit ihrem eigenen Symbol (EXE, Verknüpfung)
        let generic_icons = self.opt("browse/ShellIcons", true);
        let font = FontId::proportional(crate::style::LIST_FONT);
        let row_h = crate::style::LIST_ROW;
        let mut clicked_row: Option<(usize, egui::Modifiers)> = None;
        let mut dbl_row: Option<usize> = None;
        let mut ctx_row: Option<usize> = None;
        let mut drag_started = false;
        // Lasso beginnt hier (Bildschirmpunkt), Oberkante der ersten Zeile auf dem Bildschirm
        let mut lasso_start: Option<egui::Pos2> = None;
        let mut origin_y: Option<f32> = None;
        let mut bg_clicked = false;
        let dragging_here = self.drag_from == Some(i);
        let pointer = child.ctx().pointer_latest_pos().filter(|p| body.contains(*p));
        let mut drop_row = None;
        area.show_rows(&mut child, row_h, n, |ui, range| {
            let pane = &self.panes[i];
            for row in range {
                let (r, resp) = ui.allocate_exact_size(vec2(body.width().max(widths.iter().sum()), row_h), Sense::click_and_drag());
                origin_y.get_or_insert(r.top() - row as f32 * row_h);
                let p = ui.painter();
                let selected = pane.sel.contains(&row);
                if dragging_here && pointer.is_some_and(|m| m.y >= r.top() && m.y < r.bottom()) {
                    drop_row = Some(row);
                    if pane.drop_move_target(row).is_some() {
                        p.rect_stroke(r, 0.0, Stroke::new(1.0, crate::style::pal().select_border), StrokeKind::Inside);
                    }
                }
                if selected {
                    // Einstellungen > Dateibrowser > "Ganze Zeile markieren", sonst nur der Name
                    let sel_w = if full_row { widths.iter().sum::<f32>() } else { widths[0] };
                    let sel_rect = Rect::from_min_max(r.min, pos2(r.left() + sel_w - 2.0, r.max.y));
                    p.rect(sel_rect, 0.0, if active { crate::style::pal().select } else { crate::style::pal().select_off }, Stroke::new(1.0, if active { crate::style::pal().select_border } else { crate::style::pal().select_off_border }), StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, crate::style::pal().hover);
                }
                if grid_lines {
                    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, crate::style::pal().grid));
                }
                let icon_rect = Rect::from_min_size(pos2(r.left() + 4.0, r.center().y - 8.0), vec2(16.0, 16.0));
                let text_y = r.center().y;
                let col = |c: usize| -> (f32, f32) {
                    let start: f32 = widths[..c].iter().sum();
                    (r.left() + start, widths[c])
                };
                let clip = |c: usize| -> Rect {
                    let (x, w) = col(c);
                    Rect::from_min_size(pos2(x, r.top()), vec2(w - 4.0, row_h))
                };
                match pane.entry_of(row) {
                    None => {
                        icons::parent_dir(p, icon_rect);
                        p.with_clip_rect(clip(0)).text(pos2(r.left() + 22.0, text_y), Align2::LEFT_CENTER, tr("Parent Directory"), font.clone(), crate::style::pal().text);
                    }
                    Some(idx) => {
                        let Some(e) = pane.entries.get(idx) else { continue };
                        let real = !generic_icons && !pane.is_remote() && !e.is_dir;
                        let full = if real { format!("{}\\{}", pane.path, e.name) } else { String::new() };
                        let shell = if e.is_drive { None } else { self.shell_icon(ui.ctx(), &e.name, e.is_dir, real.then_some(full.as_str())) };
                        if let Some(tex) = shell {
                            p.image(tex.id(), icon_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        } else if e.is_drive {
                            icons::drive(p, icon_rect);
                        } else if e.is_dir {
                            icons::folder(p, icon_rect);
                        } else {
                            icons::file(p, icon_rect, icons::file_accent(&e.name));
                        }
                        let color = if !e.is_dir && self.marked.contains(&e.name) {
                            marked_color
                        } else if let Some(c) = highlight.as_ref().and_then(|h| crate::filters::highlight(h, &e.name)) {
                            c
                        } else if !skip_rules.is_empty() && crate::skip::skipped(&skip_rules, &e.name, e.is_dir) {
                            skip_color
                        } else {
                            list_text
                        };
                        p.with_clip_rect(clip(0)).text(pos2(r.left() + 22.0, text_y), Align2::LEFT_CENTER, &e.name, font.clone(), color);
                        if !e.is_dir {
                            let (x, w) = col(1);
                            p.text(pos2(x + w - 6.0, text_y), Align2::RIGHT_CENTER, files::size_list(e.size), font.clone(), color);
                        }
                        let (x, _) = col(2);
                        p.with_clip_rect(clip(2)).text(pos2(x + 6.0, text_y), Align2::LEFT_CENTER, files::date(&e.modified), font.clone(), color);
                        if widths.len() >= 6 && pane.is_remote() {
                            for (c, v) in [(3, &e.owner), (4, &e.group), (5, &e.attrib)] {
                                let (x, _) = col(c);
                                p.with_clip_rect(clip(c)).text(pos2(x + 6.0, text_y), Align2::LEFT_CENTER, v, font.clone(), color);
                            }
                        }
                    }
                }
                let row_name = match pane.entry_of(row) {
                    None => tr("Parent Directory"),
                    Some(idx) => pane.entries.get(idx).map(|e| e.name.clone()).unwrap_or_default(),
                };
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Row, true, selected, row_name.clone()));
                if resp.clicked() {
                    clicked_row = Some((row, ui.input(|i| i.modifiers)));
                }
                if resp.double_clicked() {
                    dbl_row = Some(row);
                }
                if resp.secondary_clicked() {
                    ctx_row = Some(row);
                }
                if resp.drag_started() {
                    // Wie im Explorer: am Namen greift man die Dateien, daneben zieht man ein Lasso
                    let press = ui.input(|i| i.pointer.press_origin()).unwrap_or(r.left_top());
                    if press.x < r.left() + widths[0] {
                        drag_started = true;
                        if !pane.sel.contains(&row) {
                            clicked_row = Some((row, egui::Modifiers::NONE));
                        }
                    } else {
                        lasso_start = Some(press);
                    }
                }
            }
            let rest = ui.available_rect_before_wrap();
            if rest.height() > 0.0 {
                let resp = ui.allocate_rect(rest, Sense::click_and_drag());
                if resp.clicked() {
                    bg_clicked = true;
                }
                if resp.drag_started() {
                    lasso_start = ui.input(|i| i.pointer.press_origin());
                }
            }
        });
        if ctx_row.is_none() && right_click_in(child.ctx(), body, child.layer_id()) {
            ctx_row = Some(usize::MAX);
        }
        let pane = &mut self.panes[i];
        if let Some((row, m)) = clicked_row {
            if m.shift {
                let (a, b) = (pane.anchor.min(row), pane.anchor.max(row));
                if !m.command {
                    pane.sel.clear();
                }
                pane.sel.extend(a..=b);
            } else if m.command {
                if !pane.sel.remove(&row) {
                    pane.sel.insert(row);
                }
                pane.anchor = row;
            } else {
                pane.sel.clear();
                pane.sel.insert(row);
                pane.anchor = row;
            }
            pane.focus = row;
            actions.push(Action::Activate(i));
        }
        if bg_clicked {
            pane.sel.clear();
            actions.push(Action::Activate(i));
        }
        if let Some(r) = dbl_row {
            actions.push(Action::OpenRow(i, r));
        }
        if drag_started {
            self.drag_from = Some(i);
        }
        // Platz unter der letzten Zeile hat kein eigenes Widget, dort aus der Eingabe erkennen
        if let (None, None, Some(o)) = (lasso_start, &self.panes[i].lasso, origin_y) {
            if self.drag_from.is_none() {
                let empty = Rect::from_min_max(pos2(body.left(), (o + n as f32 * row_h).max(body.top())), body.max);
                lasso_start = drag_started_in(child.ctx(), empty, child.layer_id());
            }
        }
        let pane = &mut self.panes[i];
        if let (Some(p), Some(o)) = (lasso_start, origin_y) {
            let ctrl = child.ctx().input(|i| i.modifiers.command);
            pane.lasso = Some(Lasso { start_y: p.y - o, start_x: p.x, base: if ctrl { pane.sel.clone() } else { BTreeSet::new() } });
            actions.push(Action::Activate(i));
        }
        let held = child.ctx().input(|i| i.pointer.primary_down());
        match (pane.lasso.clone(), origin_y, child.ctx().pointer_latest_pos()) {
            (Some(l), Some(o), Some(m)) if held => {
                let mut sel = l.base.clone();
                if let Some((a, b)) = lasso_rows(l.start_y, m.y - o, row_h, n) {
                    sel.extend((a..=b).filter(|r| pane.entry_of(*r).is_some()));
                }
                pane.sel = sel;
                let pal = crate::style::pal();
                let rect = Rect::from_two_pos(pos2(l.start_x, o + l.start_y), m);
                let painter = child.painter().with_clip_rect(body);
                painter.rect(rect, 0.0, pal.select.gamma_multiply(0.5), Stroke::new(1.0, pal.select_border), StrokeKind::Inside);
                // Am oberen oder unteren Rand rollt die Liste mit
                let offset = body.top() - o;
                if m.y > body.bottom() {
                    pane.scroll_offset = Some(offset + row_h);
                } else if m.y < body.top() {
                    pane.scroll_offset = Some(offset - row_h);
                }
                child.ctx().request_repaint_after(std::time::Duration::from_millis(30));
            }
            (Some(_), _, _) if !held => pane.lasso = None,
            _ => {}
        }
        pane.drop_row = drop_row;
        if let Some(r) = ctx_row {
            if r == usize::MAX {
                // Leerbereich wie im Explorer: Auswahl weg, nur ordnerbezogene Einträge aktiv
                pane.sel.clear();
            } else if !pane.sel.contains(&r) {
                pane.sel.clear();
                pane.sel.insert(r);
                pane.focus = r;
            }
            actions.push(Action::Activate(i));
            open_context_menu(ui.ctx(), egui::Id::new(("ctxmenu", pane.id)));
        }
        self.context_menu(ui, i, actions);
        if let Some(err) = self.panes[i].error.clone() {
            let p = ui.painter_at(rect);
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, rect.bottom() - 26.0), vec2(rect.width() - 20.0, 20.0));
            p.rect_filled(r, 0.0, crate::style::pal().error_bg);
            p.text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, err.lines().last().unwrap_or(""), FontId::proportional(11.5), crate::style::pal().danger);
            if ui.input(|inp| inp.pointer.any_pressed()) {
                self.panes[i].error = None;
            }
        }
    }

    fn context_menu(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let (k, _) = self.key_labels();
        let id = egui::Id::new(("ctxmenu", self.panes[i].id));
        if !menu_is_open(ui.ctx(), id) {
            return;
        }
        let remote = self.panes[i].is_remote();
        let has_sel = !self.panes[i].selected_entries().is_empty();
        let other_ok = self.panes[1 - i].usable() && (remote || self.panes[1 - i].is_remote());
        let usable = self.panes[i].usable();
        let connected = self.panes[i].connected();
        let sftp = connected && self.panes[i].remote.as_ref().map(|r| r.site.conn_type() == crate::sites::ConnType::Sftp).unwrap_or(false);
        let cols = self.columns(i);
        let (sort_col, sort_asc) = (self.panes[i].sort_col, self.panes[i].sort_asc);
        show_menu(ui, id, 230.0, |ui| {
            let it = |ui: &mut egui::Ui, art: Art, text: String, key: &str, en: bool| ui.add_enabled(en, mi(art, text).shortcut_text(key.to_string())).clicked();
            if it(ui, Art::Transfer, tr("Transfer"), &k(KCmd::Transfer), has_sel && other_ok) {
                actions.push(Action::Transfer(i, false));
            }
            if it(ui, Art::QueueAdd, tr("Queue"), &k(KCmd::QueueSelected), has_sel && other_ok) {
                actions.push(Action::Transfer(i, true));
            }
            let one = self.panes[i].selected_entries().len() == 1;
            ui.add_enabled_ui(has_sel && other_ok, |ui| {
                sub_menu(ui, Art::Transfer, tr("Advanced Transfer"), |ui| {
                    if ui.add_enabled(one, mi(Art::Rename, tr("Transfer As")).shortcut_text(k(KCmd::TransferAs))).clicked() {
                        actions.push(Action::TransferAs(i, false));
                    }
                    if ui.add_enabled(one, mi(Art::QueueAdd, tr("Queue As")).shortcut_text(k(KCmd::QueueAs))).clicked() {
                        actions.push(Action::TransferAs(i, true));
                    }
                    if ui.add_enabled(!remote, mi(Art::Upload, tr("&Edit on server").replace('&', ""))).clicked() {
                        actions.push(Action::EditAndUpload(i));
                    }
                });
            });
            ui.add_enabled_ui(usable, |ui| {
                sub_menu(ui, Art::QueueAdd, tr("Add to Queue"), |ui| {
                    for (op, art, label, key, need_sel, en) in [
                        (0u8, Art::Delete, tr("Delete"), k(KCmd::QueueDelete), true, true),
                        (1, Art::Rename, tr("Rename"), k(KCmd::QueueRename), true, one),
                        (2, Art::Move, trd("Move"), k(KCmd::QueueMove), true, true),
                        (3, Art::Shield, trd("Attributes (CHMOD)"), String::new(), true, remote),
                        (4, Art::Terminal, tr("Send command (QUOTE)"), k(KCmd::QueueRaw), false, remote),
                    ] {
                        if ui.add_enabled(en && (!need_sel || has_sel), mi(art, label).shortcut_text(key)).clicked() {
                            actions.push(Action::QueueOp(i, op));
                        }
                    }
                });
            });
            ui.separator();
            if !remote {
                if it(ui, Art::Folder, tr("Explorer"), "", usable) {
                    actions.push(Action::Explorer(i));
                }
                ui.separator();
            }
            // Ansicht und Bearbeiten: remote erst in den Cache holen, Änderungen gehen zurück
            let files_ok = has_sel && (!remote || connected);
            if it(ui, Art::View, tr("View"), &k(KCmd::View), files_ok) {
                actions.push(Action::ViewFile(i));
            }
            if it(ui, Art::Edit, tr("Edit"), &k(KCmd::Edit), files_ok) {
                actions.push(Action::OpenExternal(i, true));
            }
            if !remote && it(ui, Art::Open, tr("Open"), "", has_sel) {
                actions.push(Action::OpenExternal(i, false));
            }
            if it(ui, Art::Move, trd("Move"), &k(KCmd::Move), has_sel) {
                actions.push(Action::Move(i));
            }
            if it(ui, Art::Delete, tr("Delete"), &k(KCmd::Delete), has_sel) {
                actions.push(Action::Delete(i));
            }
            if it(ui, Art::Rename, tr("Rename"), &k(KCmd::Rename), has_sel) {
                actions.push(Action::Rename(i));
            }
            if remote {
                if it(ui, Art::Shield, trd("Attributes (CHMOD)"), &k(KCmd::Chmod), has_sel && connected && server_commands_ok(self.panes[i].conn_type())) {
                    actions.push(Action::Chmod(i));
                }
                if it(ui, Art::Monitor, tr("Open in PuTTY"), &k(KCmd::Putty), sftp) {
                    actions.push(Action::Putty(i));
                }
            }
            ui.separator();
            ui.add_enabled_ui(usable, |ui| {
                sub_menu(ui, Art::Copy, tr("To the clipboard"), |ui| {
                    if ui.add(mi(Art::Page, tr("Name"))).clicked() {
                        actions.push(Action::CopyText(i, false));
                    }
                    if ui.add(mi(Art::Tree, tr("Path and Name"))).clicked() {
                        actions.push(Action::CopyText(i, true));
                    }
                    if remote && ui.add_enabled(connected, mi(Art::Link, tr("Copy URL"))).clicked() {
                        actions.push(Action::CopyUrl(i));
                    }
                });
            });
            if remote {
                ui.add_enabled_ui(connected && server_commands_ok(self.panes[i].conn_type()), |ui| {
                    sub_menu(ui, Art::Terminal, tr("Commands"), |ui| {
                        if ui.add(mi(Art::Terminal, tr("Send command (QUOTE)")).shortcut_text(k(KCmd::RawCommand))).clicked() {
                            actions.push(Action::Open(Dialog::input(InputKind::Raw(i), "")));
                        }
                        if ui.add_enabled(has_sel, mi(Art::Shield, trd("Attributes (CHMOD)")).shortcut_text(k(KCmd::Chmod))).clicked() {
                            actions.push(Action::Chmod(i));
                        }
                        user_cmd_menu(ui, &self.user_cmds, i, actions);
                    });
                });
            }
            ui.add_enabled_ui(usable, |ui| {
                sub_menu(ui, Art::Sort, tr("Sort By"), |ui| {
                    for (c, (name, _)) in cols.iter().enumerate() {
                        if pick_sort(ui, sort_col == c, name.clone()) {
                            actions.push(Action::SortBy(i, c, sort_asc));
                        }
                    }
                    ui.separator();
                    if ui.add(mi(Art::ArrowUp, tr("Ascending")).selected(sort_asc)).clicked() {
                        actions.push(Action::SortBy(i, sort_col, true));
                    }
                    if ui.add(mi(Art::ArrowDown, tr("Descending")).selected(!sort_asc)).clicked() {
                        actions.push(Action::SortBy(i, sort_col, false));
                    }
                });
            });
            ui.separator();
            if it(ui, Art::FolderAdd, tr("Make Folder"), &k(KCmd::MakeFolder), usable) {
                actions.push(Action::Mkdir(i));
            }
            if it(ui, Art::New, tr("New File"), "", usable) {
                actions.push(Action::NewFile(i));
            }
            ui.separator();
            if it(ui, Art::Refresh, tr("Refresh"), &k(KCmd::Refresh), usable) {
                actions.push(Action::Refresh(i));
            }
        });
    }

    fn drag_and_drop(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(from) = self.drag_from else { return };
        let (down, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
        #[cfg(windows)]
        if down {
            // Verlässt das Ziehen das Fenster, übernimmt Windows (Explorer, Desktop, andere
            // Programme). egui sieht die Maus draußen oft nicht mehr, deshalb selbst nachsehen.
            if crate::dragout::cursor_outside(crate::tray::main_window()) {
                self.drag_out(from);
                return;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if let Some(p) = pos {
            if down {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let n = self.panes[from].sel.len();
                egui::Area::new(egui::Id::new("dragtip"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(p + vec2(14.0, 10.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(trf("%d Object(s) found.", &[&n.to_string()]).replace('.', ""));
                        });
                    });
                return;
            }
            let to = 1 - from;
            let target = self.panes[from].drop_row.and_then(|r| self.panes[from].drop_move_target(r));
            if let (true, Some(target)) = (self.panes[from].list_rect.contains(p), target) {
                let names: Vec<String> = self.panes[from].selected_entries().into_iter().filter(|e| !e.is_drive).map(|e| e.name).collect();
                if !names.is_empty() {
                    // Einstellungen > Bestätigungen > "Dateien/Ordner verschieben", wie beim Menü
                    let then = Action::MoveNow(from, names.clone(), target.clone());
                    if self.opt("confirm/Move", true) {
                        let text = format!("{} ({}) -> {target}?", tr("Move"), names.len());
                        actions.push(Action::Open(Dialog::Confirm { text, then: Box::new(then) }));
                    } else {
                        actions.push(then);
                    }
                }
            } else if self.panes[to].list_rect.contains(p) {
                // Preferences > Commands > Drag && drop: 0 queue, 1 transfer.
                let queue_only = self.num("main/DD", 1) == 0;
                actions.push(Action::Transfer(from, queue_only));
            }
        }
        self.drag_from = None;
    }

    /// Markierte Einträge aus Fenster `from` an Windows übergeben. Lokal die echten Pfade, Remote
    /// erst beim Loslassen über die Verbindung in einen Zwischenordner geholt (bis DRAG_OUT_LIMIT).
    #[cfg(windows)]
    fn drag_out(&mut self, from: usize) {
        use crate::dragout::{Outcome, Source};
        self.drag_from = None;
        let sel: Vec<FileEntry> = self.panes[from].selected_entries().into_iter().filter(|e| !e.is_drive).collect();
        let source = if !self.panes[from].is_remote() {
            let dir = PathBuf::from(&self.panes[from].path);
            Some(Source::Ready(sel.iter().map(|e| dir.join(&e.name)).collect()))
        } else if let Some(r) = self.panes[from].remote.as_ref().filter(|_| self.panes[from].connected()) {
            if r.busy {
                self.dialogs.push(Dialog::Message { title: "Fileject".into(), text: tr("The connection is busy, please wait until the transfer is finished") });
                None
            } else {
                let tx = r.handle.as_ref().map(|h| h.tx.clone());
                let cwd = self.panes[from].path.clone();
                let items: Vec<(String, bool)> = sel.iter().map(|e| (e.name.clone(), e.is_dir)).collect();
                let dest = crate::dragout::own_dir().join(self.next_id.to_string());
                self.next_id += 1;
                tx.map(|tx| {
                    Source::Later(Box::new(move || {
                        let (done, rx) = std::sync::mpsc::channel();
                        tx.send(Cmd::Fetch { cwd, items, dest, limit: DRAG_OUT_LIMIT, done }).map_err(|e| e.to_string())?;
                        rx.recv_timeout(std::time::Duration::from_secs(600)).map_err(|e| e.to_string())?
                    }))
                })
            }
        } else {
            None
        };
        if let Some(src) = source.filter(|_| !sel.is_empty()) {
            if let Outcome::Failed(e) = crate::dragout::run(src) {
                self.dialogs.push(Dialog::Message { title: "Fileject".into(), text: e });
            }
        }
        // Windows hat das Loslassen der Taste selbst verarbeitet, egui hielte sie sonst für gedrückt
        crate::dragout::release_button(crate::tray::main_window());
    }

    fn bottom_area(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let total = ui.available_width();
        if self.show_queue && self.show_status && self.num("ui/QS", 0) == 1 {
            // Warteschlange über dem Status
            let rect = ui.max_rect();
            let mid = (rect.top() + rect.height() * 0.5).round();
            let top = Rect::from_min_max(rect.min, pos2(rect.max.x, mid - 1.0));
            let bottom = Rect::from_min_max(pos2(rect.min.x, mid + 1.0), rect.max);
            ui.painter().line_segment([pos2(rect.min.x, mid), pos2(rect.max.x, mid)], Stroke::new(1.0, crate::style::pal().split));
            let mut t = ui.new_child(egui::UiBuilder::new().max_rect(top).id_salt("queue_area"));
            self.queue_ui(&mut t, actions);
            let mut b = ui.new_child(egui::UiBuilder::new().max_rect(bottom).id_salt("log_area"));
            self.status_with_graph(&mut b, actions);
            ui.allocate_rect(rect, Sense::hover());
        } else if self.show_queue && self.show_status {
            let rect = ui.max_rect();
            // Nebeneinander liegt der Teiler genau unter dem der Dateiseiten und zieht ihn mit
            let coupled = self.num("ui/Main", 0) != 1 && !self.opt("main/Single", false);
            let split = (rect.left() + bottom_divider(total, self.pane_share, self.bottom_split, coupled)).round();
            let left = Rect::from_min_max(rect.min, pos2(split - 1.0, rect.max.y));
            let right = Rect::from_min_max(pos2(split + 1.0, rect.min.y), rect.max);
            let handle = Rect::from_min_max(pos2(split - 3.0, rect.min.y), pos2(split + 3.0, rect.max.y));
            let resp = ui.interact(handle, ui.id().with("bottom_split"), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.dragged() {
                let share = ((split + resp.drag_delta().x - rect.left()) / total).clamp(0.1, 0.9);
                if coupled {
                    self.pane_share = share;
                } else {
                    self.bottom_split = share;
                }
            }
            ui.painter().rect_filled(Rect::from_min_max(pos2(split - 1.0, rect.min.y), pos2(split + 1.0, rect.max.y)), 0.0, crate::style::pal().bg);
            ui.painter().line_segment([pos2(split, rect.min.y), pos2(split, rect.max.y)], Stroke::new(1.0, crate::style::pal().split));
            let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left).id_salt("queue_area"));
            self.queue_ui(&mut l, actions);
            let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right).id_salt("log_area"));
            self.status_with_graph(&mut r, actions);
            // Claim the whole area so the resizable panel keeps its height.
            ui.allocate_rect(rect, Sense::hover());
        } else if self.show_queue {
            self.queue_ui(ui, actions);
        } else {
            self.status_with_graph(ui, actions);
        }
    }

    /// Ordnerbaum einer Seite. Lokal: Laufwerke und Ordner, beim Aufklappen gelesen. Remote:
    /// der Weg bis zum aktuellen Ordner und dessen Unterordner.
    fn tree_ui(&mut self, ui: &mut egui::Ui, i: usize, actions: &mut Vec<Action>) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, self.color("color/ListBg", crate::style::light().surface, crate::style::dark().surface));
        let remote = self.panes[i].is_remote();
        let cur = self.panes[i].path.clone();
        if remote && !self.panes[i].usable() {
            return;
        }
        // Einstellungen > Dateibrowser > "Ordner automatisch aufklappen"
        if cur != self.panes[i].tree_for {
            if !remote && self.opt("browse/TreeExpand", true) {
                for c in crate::tree::chain_local(&cur) {
                    self.panes[i].tree_open.insert(c);
                }
            }
            self.panes[i].tree_for = cur.clone();
            self.panes[i].tree_scroll = true;
        }
        let show_hidden = self.opt("main/ShowHidden", true);
        let chain = crate::tree::chain_remote(&cur);
        let pane = &self.panes[i];
        let rows = if remote {
            let open: std::collections::BTreeSet<String> = chain.iter().cloned().collect();
            let subdirs: Vec<String> = pane.entries.iter().filter(|e| e.is_dir).map(|e| remote::remote_join(&cur, &e.name)).collect();
            let kids = |p: &str| -> Vec<String> {
                if p == cur || (cur.is_empty() && p == "/") {
                    subdirs.clone()
                } else {
                    chain.iter().position(|c| c == p).and_then(|k| chain.get(k + 1)).cloned().into_iter().collect()
                }
            };
            crate::tree::rows(&["/".to_string()], &open, &kids)
        } else {
            let roots: Vec<String> = files::drives().into_iter().map(|d| d.name).collect();
            let kids = |p: &str| -> Vec<String> {
                if let Some(v) = pane.tree_kids.borrow().get(p) {
                    return v.clone();
                }
                let mut v: Vec<String> = files::list_local(Path::new(p), show_hidden)
                    .map(|es| es.into_iter().filter(|e| e.is_dir).map(|e| Path::new(p).join(&e.name).to_string_lossy().into_owned()).collect())
                    .unwrap_or_default();
                v.sort_by_key(|s| s.to_lowercase());
                pane.tree_kids.borrow_mut().insert(p.to_string(), v.clone());
                v
            };
            crate::tree::rows(&roots, &pane.tree_open, &kids)
        };
        let dbl = self.opt("browse/TreeDbl", false);
        let font = FontId::proportional(crate::style::LIST_FONT);
        let row_h = crate::style::LIST_ROW;
        let folder = self.shell_icon(ui.ctx(), "", true, None);
        let mut toggle: Option<String> = None;
        let mut go: Option<String> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let mut area = egui::ScrollArea::both().auto_shrink([false, false]).id_salt(("tree_scroll", i));
        if std::mem::take(&mut self.panes[i].tree_scroll) {
            let here = rows.iter().position(|r| if remote { r.path == cur } else { r.path.trim_end_matches('\\').eq_ignore_ascii_case(cur.trim_end_matches('\\')) });
            if let Some(k) = here {
                area = area.vertical_scroll_offset((k as f32 * row_h - rect.height() / 2.0).max(0.0));
            }
        }
        area.show_rows(&mut child, row_h, rows.len(), |ui, range| {
            for r in &rows[range] {
                let w = (r.depth as f32 * 14.0 + 40.0 + ui.painter().layout_no_wrap(r.name.clone(), font.clone(), Color32::BLACK).size().x).max(rect.width());
                let (row, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
                let x = row.left() + 4.0 + r.depth as f32 * 14.0;
                let here = if remote { r.path == cur } else { r.path.trim_end_matches('\\').eq_ignore_ascii_case(cur.trim_end_matches('\\')) };
                let p = ui.painter();
                if here {
                    p.rect_filled(row, 0.0, crate::style::pal().select);
                } else if resp.hovered() {
                    p.rect_filled(row, 0.0, crate::style::pal().hover);
                }
                let arrow = Rect::from_min_size(pos2(x, row.top()), vec2(12.0, row_h));
                if !remote {
                    let c = arrow.center();
                    let tri = if r.open { vec![pos2(c.x - 4.0, c.y - 2.0), pos2(c.x + 4.0, c.y - 2.0), pos2(c.x, c.y + 3.0)] } else { vec![pos2(c.x - 2.0, c.y - 4.0), pos2(c.x + 3.0, c.y), pos2(c.x - 2.0, c.y + 4.0)] };
                    p.add(egui::Shape::convex_polygon(tri, crate::style::pal().weak, Stroke::NONE));
                }
                let icon = Rect::from_min_size(pos2(x + 13.0, row.center().y - 8.0), vec2(16.0, 16.0));
                match &folder {
                    Some(t) => {
                        p.image(t.id(), icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => icons::folder(p, icon),
                }
                p.text(pos2(x + 33.0, row.center().y), Align2::LEFT_CENTER, &r.name, font.clone(), crate::style::pal().text);
                let on_arrow = resp.interact_pointer_pos().is_some_and(|q| arrow.contains(q));
                if resp.clicked() && on_arrow && !remote {
                    toggle = Some(r.path.clone());
                } else if (if dbl { resp.double_clicked() } else { resp.clicked() }) {
                    go = Some(r.path.clone());
                }
                let name = r.name.clone();
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::TreeItem, true, here, name.clone()));
            }
        });
        if let Some(t) = toggle {
            let p = &mut self.panes[i];
            if !p.tree_open.remove(&t) {
                p.tree_open.insert(t);
            }
        }
        if let Some(g) = go {
            actions.push(Action::GoPath(i, g));
        }
    }

    /// Statusfenster, darunter die Grafik bei "Unter dem Status".
    fn status_with_graph(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if !(self.show_graph && self.num("ui/GraphPos", 0) == 0) {
            self.log_ui(ui, actions);
            return;
        }
        let rect = ui.max_rect();
        let gh = 80.0f32.min(rect.height() * 0.5);
        let log = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - gh - 1.0));
        let g = Rect::from_min_max(pos2(rect.min.x, rect.max.y - gh), rect.max);
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(log).id_salt("log_only"));
        self.log_ui(&mut l, actions);
        let mut gu = ui.new_child(egui::UiBuilder::new().max_rect(g).id_salt("graph_under"));
        self.graph_ui(&mut gu);
        ui.allocate_rect(rect, Sense::hover());
    }

    /// Je Bild: übertragene Bytes in die Grafik, je Sekunde einen Wert.
    fn graph_sample(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(pr) = &self.progress {
            if pr.id == self.graph_last.0 {
                self.graph.add(pr.done.saturating_sub(self.graph_last.1));
            }
            self.graph_last = (pr.id, pr.done);
        }
        // Einstellungen > Grafik > Überwachen: nur während verbunden oder immer
        let connected = self.panes.iter().any(|p| p.connected());
        if self.num("Graph/MVT", 0) == 1 || connected {
            self.graph.tick(now);
        } else {
            self.graph.pause(now);
        }
        if self.show_graph {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Ansicht > Grafik: Geschwindigkeitsverlauf mit Einstellungen > Grafik.
    fn graph_ui(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let c = |k: &str, d: [u8; 3]| self.color(k, Color32::from_rgb(d[0], d[1], d[2]), Color32::from_rgb(d[0], d[1], d[2]));
        let (c_xfer, c_text, c_grid, c_border, c_graph_bg, c_bg) = (
            c("Graph/C1", [0x80, 0x99, 0x00]),
            c("Graph/C2", [0, 0, 0]),
            c("Graph/C3", [0x66, 0x66, 0x66]),
            c("Graph/C4", [0x66, 0x66, 0x66]),
            c("Graph/C5", [255, 255, 255]),
            c("Graph/C6", [240, 240, 240]),
        );
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, c_bg);
        let font = FontId::proportional(10.0);
        let scale_side = self.num("Graph/V", 0); // 0 beide, 1 links, 2 rechts
        let label_w = 54.0;
        let left = if scale_side != 2 { label_w } else { 6.0 };
        let right = if scale_side != 1 { label_w } else { 6.0 };
        let area = Rect::from_min_max(pos2(rect.left() + left, rect.top() + 6.0), pos2(rect.right() - right, rect.bottom() - 6.0));
        if area.width() < 20.0 || area.height() < 20.0 {
            return;
        }
        p.rect_filled(area, 0.0, c_graph_bg);
        let fixed = (self.num("Graph/M", 0) == 1).then(|| self.settings.ini.get_or("Graph", "MV", "").trim().parse::<u64>().ok()).flatten();
        let values: Vec<f32> = self.graph.values.iter().copied().collect();
        let max = crate::graph::scale_max(&values, fixed);
        // Gitter: vier Zeilen, alle 30 s eine Spalte
        let dotted = self.num("Graph/7", 0) == 1;
        let grid = |a: egui::Pos2, b: egui::Pos2| {
            if dotted {
                p.extend(egui::Shape::dotted_line(&[a, b], c_grid, 4.0, 0.6));
            } else {
                p.line_segment([a, b], Stroke::new(1.0, c_grid.gamma_multiply(0.35)));
            }
        };
        for k in 1..4 {
            let y = area.bottom() - area.height() * k as f32 / 4.0;
            grid(pos2(area.left(), y), pos2(area.right(), y));
        }
        let per = area.width() / crate::graph::KEEP as f32;
        for k in (30..crate::graph::KEEP).step_by(30) {
            let x = area.right() - k as f32 * per;
            grid(pos2(x, area.top()), pos2(x, area.bottom()));
        }
        // Werte von rechts (jetzt) nach links (älter)
        let pts: Vec<egui::Pos2> = values.iter().rev().enumerate().map(|(k, v)| pos2(area.right() - k as f32 * per, area.bottom() - (v / max).clamp(0.0, 1.0) * area.height())).collect();
        if pts.len() >= 2 {
            if self.num("Graph/8", 0) == 0 {
                for w in pts.windows(2) {
                    let poly = vec![w[0], w[1], pos2(w[1].x, area.bottom()), pos2(w[0].x, area.bottom())];
                    p.add(egui::Shape::convex_polygon(poly, c_xfer, Stroke::NONE));
                }
            } else {
                p.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, c_xfer)));
            }
        }
        p.rect_stroke(area, 0.0, Stroke::new(1.0, c_border), egui::StrokeKind::Inside);
        // Skala
        for (k, frac) in [(0, 1.0f32), (1, 0.5), (2, 0.0)] {
            let _ = k;
            let y = area.bottom() - area.height() * frac;
            let t = files::speed((max * frac) as f64);
            if scale_side != 2 {
                p.text(pos2(area.left() - 4.0, y), Align2::RIGHT_CENTER, &t, font.clone(), c_text);
            }
            if scale_side != 1 {
                p.text(pos2(area.right() + 4.0, y), Align2::LEFT_CENTER, &t, font.clone(), c_text);
            }
        }
        // Hinweis beim Darüberfahren (abschaltbar)
        let resp = ui.allocate_rect(rect, Sense::hover());
        if !self.opt("Graph/GH", false) {
            if let Some(pos) = resp.hover_pos().filter(|p| area.contains(*p)) {
                let k = ((area.right() - pos.x) / per).round() as usize;
                if let Some(v) = values.iter().rev().nth(k) {
                    resp.on_hover_text(format!("{}  (-{k} s)", files::speed(*v as f64)));
                }
            }
        }
    }

    fn queue_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut rect = ui.max_rect();
        if crate::style::modern() {
            rect = area_tab(ui, rect, Art::Queue, &tr("Queue"));
        }
        let painter = ui.painter_at(rect);
        let font = FontId::proportional(11.0);
        let w = rect.width();
        let titles = [(tr("Name"), false), (tr("Target"), false), (tr("Size"), true), (tr("Remark"), false)];
        // Einstellungen > Dateibrowser > "Spalten der Warteschlange automatisch"
        let widths: [f32; 4] = if self.opt("browse/AutoQCols", true) && !self.queue.is_empty() {
            let measure = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), Color32::BLACK).size().x;
            let mut need: Vec<f32> = titles.iter().map(|(t, _)| measure(t) + 24.0).collect();
            for q in self.queue.iter().take(500) {
                let cells = [q.name.clone(), q.dst.clone(), files::size_list(q.size), q.remark.clone()];
                for (c, t) in cells.iter().enumerate() {
                    need[c] = need[c].max(measure(t) + if c == 0 { 30.0 } else { 14.0 });
                }
            }
            // Ziel und Bemerkung dürfen nicht alles fressen
            need[1] = need[1].min(w * 0.45);
            need[3] = need[3].min(w * 0.3);
            let v = fit_widths(&need, w);
            [v[0], v[1], v[2], v[3]]
        } else {
            [w * 0.25, w * 0.25, w * 0.25, w * 0.25]
        };
        let header = Rect::from_min_size(rect.min, vec2(w, HEADER_H));
        painter.rect_filled(header, 0.0, crate::style::pal().chrome);
        let dy = if crate::style::modern() { 0.0 } else { 2.0 };
        let mut x = rect.left();
        let mut edges = Vec::new();
        for (c, (t, right)) in titles.iter().enumerate() {
            let cr = Rect::from_min_size(pos2(x, header.top()), vec2(widths[c], HEADER_H));
            if *right {
                painter.text(pos2(cr.right() - 6.0, cr.center().y + dy), Align2::RIGHT_CENTER, t, font.clone(), crate::style::pal().head_text);
            } else {
                painter.text(pos2(cr.left() + 6.0, cr.center().y + dy), Align2::LEFT_CENTER, t, font.clone(), crate::style::pal().head_text);
            }
            painter.line_segment([pos2(cr.right() - 0.5, header.top()), pos2(cr.right() - 0.5, header.bottom())], Stroke::new(1.0, crate::style::pal().line));
            let hr = ui.interact(cr, ui.id().with(("qhdr", c)), Sense::hover());
            let name = t.clone();
            hr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColumnHeader, true, name.clone()));
            edges.push(cr.right());
            x += widths[c];
        }
        let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
        for &ex in &edges {
            painter.line_segment([pos2(ex - 0.5, body.top()), pos2(ex - 0.5, body.bottom())], Stroke::new(1.0, crate::style::pal().grid));
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let mut clicked: Option<(u64, egui::Modifiers)> = None;
        let mut menu_open = false;
        let mut dbl: Option<usize> = None;
        let font = FontId::proportional(crate::style::LIST_FONT);
        let row_h = crate::style::LIST_ROW;
        egui::ScrollArea::vertical().auto_shrink([false, false]).min_scrolled_height(0.0).id_salt("queue").show_rows(&mut child, row_h, self.queue.len(), |ui, range| {
            for k in range {
                let q = &self.queue[k];
                let (r, resp) = ui.allocate_exact_size(vec2(body.width(), row_h), Sense::click());
                let p = ui.painter();
                if self.queue_sel.contains(&q.id) {
                    p.rect_filled(r, 0.0, crate::style::pal().select);
                }
                let color = match q.status {
                    QStatus::Failed => crate::style::pal().danger,
                    QStatus::Active => crate::style::pal().active_text,
                    QStatus::Pending => crate::style::pal().text,
                };
                let ic = Rect::from_min_size(pos2(r.left() + 2.0, r.top() + 1.0), vec2(16.0, 16.0));
                if q.is_dir {
                    icons::folder(p, ic);
                } else {
                    icons::queue_arrow(p, ic, !matches!(q.kind, QKind::Upload));
                }
                let c0 = Rect::from_min_size(r.min, vec2(widths[0] - 4.0, row_h));
                p.with_clip_rect(c0).text(pos2(r.left() + 21.0, r.center().y), Align2::LEFT_CENTER, &q.name, font.clone(), color);
                let c1 = Rect::from_min_size(pos2(r.left() + widths[0], r.top()), vec2(widths[1] - 4.0, row_h));
                p.with_clip_rect(c1).text(pos2(c1.left() + 6.0, r.center().y), Align2::LEFT_CENTER, &q.dst, font.clone(), color);
                let size = if q.is_dir { String::new() } else { files::size_list(q.size) };
                p.text(pos2(r.left() + widths[0] + widths[1] + widths[2] - 6.0, r.center().y), Align2::RIGHT_CENTER, size, font.clone(), color);
                let c3 = Rect::from_min_size(pos2(r.left() + widths[0] + widths[1] + widths[2], r.top()), vec2(widths[3] - 4.0, row_h));
                p.with_clip_rect(c3).text(pos2(c3.left() + 6.0, r.center().y), Align2::LEFT_CENTER, &q.remark, font.clone(), color);
                if resp.clicked() || resp.secondary_clicked() {
                    clicked = Some((q.id, ui.input(|i| i.modifiers)));
                }
                if resp.secondary_clicked() {
                    menu_open = true;
                }
                if resp.double_clicked() {
                    dbl = Some(k);
                }
            }
            let rest = ui.available_rect_before_wrap();
            if rest.height() > 0.0 {
                let resp = ui.allocate_rect(rest, Sense::click());
                if resp.clicked() {
                    self.queue_sel.clear();
                }
                if resp.secondary_clicked() {
                    menu_open = true;
                }
            }
        });
        if let Some((id, m)) = clicked {
            if m.command {
                if !self.queue_sel.remove(&id) {
                    self.queue_sel.insert(id);
                }
            } else if !(menu_open && self.queue_sel.contains(&id)) {
                self.queue_sel.clear();
                self.queue_sel.insert(id);
            }
        }
        // Einstellungen > Befehle > Doppelklick > Warteschlange: Quell- und/oder Zielordner öffnen
        if let Some(q) = dbl.and_then(|k| self.queue.get(k)) {
            let how = self.num("main/DBQ", 0);
            if how == 1 || how == 3 {
                actions.push(Action::GoPath(self.pane_by_id(q.src_pane), containing_folder(&q.src)));
            }
            if how == 2 || how == 3 {
                actions.push(Action::GoPath(self.pane_by_id(q.dst_pane), containing_folder(&q.dst)));
            }
        }
        let mid = egui::Id::new("queue_menu");
        if menu_open {
            open_context_menu(ui.ctx(), mid);
        }
        if menu_is_open(ui.ctx(), mid) {
            let sel: Vec<u64> = self.queue_sel.iter().copied().collect();
            show_menu(ui, mid, 200.0, |ui| {
                    if ui.add(mi(Art::Play, tr("Transfer Queue"))).clicked() {
                        actions.push(Action::QueueStart);
                    }
                    ui.separator();
                    if ui.add_enabled(!sel.is_empty(), mi(Art::ArrowUp, tr("Move Up"))).clicked() {
                        actions.push(Action::QueueMove(sel.clone(), -1));
                    }
                    if ui.add_enabled(!sel.is_empty(), mi(Art::ArrowDown, tr("Move Down"))).clicked() {
                        actions.push(Action::QueueMove(sel.clone(), 1));
                    }
                    ui.separator();
                    if ui.add_enabled(!sel.is_empty(), mi(Art::Delete, tr("Remove Selected"))).clicked() {
                        actions.push(Action::QueueRemove(sel.clone()));
                    }
                    if ui.add(mi(Art::Trash, tr("Clear Queue"))).clicked() {
                        actions.push(Action::QueueClear);
                    }
                    ui.separator();
                    if ui.add(mi(Art::Disk, trd("Save As"))).clicked() {
                        actions.push(Action::Open(Dialog::SaveQueue));
                    }
                    if ui.add(mi(Art::Open, trd("&Load"))).clicked() {
                        actions.push(Action::Open(Dialog::LoadQueue));
                    }
                });
        }
        if ui.input(|i| i.key_pressed(Key::Delete)) && !self.queue_sel.is_empty() && ui.rect_contains_pointer(rect) {
            actions.push(Action::QueueRemove(self.queue_sel.iter().copied().collect()));
        }
    }

    fn log_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut rect = ui.max_rect();
        if crate::style::modern() {
            rect = area_tab(ui, rect, Art::Logbook, &tr("Status Window"));
        }
        ui.painter().line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, crate::style::pal().split));
        let fs = crate::style::LIST_FONT;
        let line_h = 15.0;
        let raw_h = if self.show_rawline { 24.0 } else { 0.0 };
        let bar_w = 17.0;
        let log_rect = Rect::from_min_max(pos2(rect.left() + 4.0, rect.top()), pos2(rect.right() - bar_w, rect.bottom() - raw_h));
        let bar = Rect::from_min_max(pos2(rect.right() - bar_w, rect.top()), pos2(rect.right(), rect.bottom() - raw_h));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(log_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let err_only = self.log_err_only;
        let n = self.log.iter().filter(|l| log_shown(l.kind, err_only)).count();
        let mut open_data = false;
        // Preferences > Interface > Colors > Status Window.
        // Vorgaben für Einstellungen > Interface > Farben
        let c_cmd = self.color("color/Command", crate::style::light().text, crate::style::dark().text);
        let c_reply = self.color("color/Reply", Color32::from_rgb(0x00, 0x00, 0xff), Color32::from_rgb(0x7a, 0xb4, 0xff));
        let c_reply2 = self.color("color/Reply2", Color32::from_rgb(0x00, 0x80, 0x00), Color32::from_rgb(0x6c, 0xd0, 0x6c));
        let c_err = self.color("color/Error", Color32::from_rgb(0xff, 0x00, 0x00), Color32::from_rgb(0xf8, 0x71, 0x71));
        let c_done = self.color("color/QDone", Color32::from_rgb(0x80, 0x00, 0x00), Color32::from_rgb(0xe8, 0xa0, 0x7a));
        let c_info = self.color("color/Info", Color32::from_rgb(0x80, 0x00, 0x00), Color32::from_rgb(0xe8, 0xa0, 0x7a));
        let c_url = self.color("color/Url", Color32::from_rgb(0xf0, 0x6a, 0x2a), Color32::from_rgb(0xf5, 0xa0, 0x60));
        ui.painter().rect_filled(Rect::from_min_max(pos2(rect.left() + 1.0, rect.top()), rect.max), 0.0, self.color("color/LogBg", crate::style::light().surface, crate::style::dark().surface));
        let mut area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            // sonst nimmt egui mindestens 64 px und die letzte Zeile liegt unter dem Rand
            .min_scrolled_height(0.0)
            .stick_to_bottom(true)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .id_salt("log");
        if let Some(y) = self.log_scroll_to.take() {
            area = area.vertical_scroll_offset(y.max(0.0));
        }
        let out = area.show(&mut child, |ui| {
                // Die Zeilen stehen unten.
                let content = n as f32 * line_h;
                let room = log_rect.height() - content - 6.0;
                if room > 0.0 {
                    ui.add_space(room);
                }
                for l in self.log.iter().filter(|l| log_shown(l.kind, err_only)) {
                    let color = if l.plain { crate::style::pal().text } else { match l.kind {
                        LogKind::Command => c_cmd,
                        LogKind::Reply if l.right => c_reply2,
                        LogKind::Reply => c_reply,
                        LogKind::Error => c_err,
                        LogKind::Success => c_done,
                        LogKind::Info => c_info,
                    } };
                    if l.link {
                        let (label, rest) = l.text.split_once("  ").unwrap_or((&l.text, ""));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.add(egui::Label::new(egui::RichText::new(label).size(fs).color(crate::style::pal().text)));
                            let r = ui.add(egui::Label::new(egui::RichText::new(rest).size(fs).color(c_url)).sense(Sense::click()));
                            if r.clicked() {
                                open_data = true;
                            }
                        });
                    } else {
                        let mut t = egui::RichText::new(if l.text.is_empty() { " " } else { &l.text }).size(fs).color(color);
                        if l.bold {
                            t = t.family(egui::FontFamily::Name("bold".into())).color(crate::style::pal().text);
                        }
                        ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Truncate));
                    }
                }
            });
        self.log_offset = out.state.offset().y;
        // Doppelklick: Statusfenster im Text-Editor (suchen, kopieren, speichern)
        if double_click_in(ui.ctx(), log_rect, ui.layer_id()) {
            let ed = crate::editor::TextEditor::viewer(tr("Status Window"), log_text(&self.log), self.editor_prefs());
            actions.push(Action::Open(Dialog::Editor(Box::new(ed))));
        }
        let mid = egui::Id::new("log_menu");
        if right_click_in(ui.ctx(), log_rect, ui.layer_id()) {
            open_context_menu(ui.ctx(), mid);
        }
        if menu_is_open(ui.ctx(), mid) {
            show_menu(ui, mid, 220.0, |ui| {
                if check_item(ui, Art::Error, self.log_err_only, tr("Error/Transfer Status"), "") {
                    self.log_err_only = !self.log_err_only;
                }
            });
        }
        let max_off = (out.content_size.y - out.inner_rect.height()).max(0.0);
        // Klassischer Rollbalken
        let p = ui.painter();
        p.rect_filled(bar, 0.0, if crate::style::modern() { crate::style::pal().scroll_track } else { crate::style::pal().bg });
        let up = Rect::from_min_size(bar.min, vec2(bar_w, bar_w));
        let down = Rect::from_min_size(pos2(bar.left(), bar.bottom() - bar_w), vec2(bar_w, bar_w));
        for (r, dir, name) in [
            (up, -1.0f32, tr("Back by small amount")),
            (down, 1.0, tr("Forward by small amount")),
        ] {
            let resp = ui.interact(r, ui.id().with(("logbar", dir as i32)), Sense::click());
            let c = r.center();
            let col = if max_off > 0.0 { crate::style::pal().weak } else { crate::style::pal().border };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![pos2(c.x - 4.0, c.y + 2.0 * dir), pos2(c.x + 4.0, c.y + 2.0 * dir), pos2(c.x, c.y - 2.0 * dir)],
                col,
                Stroke::NONE,
            ));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
            if resp.clicked() {
                self.log_scroll_to = Some((self.log_offset + dir * 45.0).clamp(0.0, max_off));
            }
        }
        let track_resp = ui.interact(Rect::from_min_max(up.left_bottom(), down.right_top()), ui.id().with("logtrack"), Sense::hover());
        track_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, tr("Vertical ScrollBar")));
        if max_off > 0.0 {
            let track = Rect::from_min_max(pos2(bar.left() + 2.0, up.bottom()), pos2(bar.right() - 2.0, down.top()));
            let frac = out.inner_rect.height() / out.content_size.y;
            let h = (track.height() * frac).max(20.0);
            let y = track.top() + (track.height() - h) * (self.log_offset / max_off);
            ui.painter().rect_filled(Rect::from_min_size(pos2(track.left(), y), vec2(track.width(), h)).shrink2(vec2(if crate::style::modern() { 2.5 } else { 0.0 }, 0.0)), if crate::style::modern() { 4.0 } else { 0.0 }, crate::style::pal().scroll_thumb);
        }
        if open_data {
            open_path(&self.paths.data_dir.to_string_lossy());
        }
        if self.show_rawline {
            let r = Rect::from_min_max(pos2(rect.left() + 2.0, rect.bottom() - raw_h + 2.0), pos2(rect.right() - 2.0, rect.bottom() - 2.0));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            let resp = c.add(egui::TextEdit::singleline(&mut self.raw_input).id_salt("rawline").frame(crate::style::field_frame()).desired_width(r.width()).hint_text(tr("Send command (QUOTE)")));
            frameject::textmenu::attach(&resp, &mut self.raw_input, true);
            if resp.lost_focus() && c.input(|i| i.key_pressed(Key::Enter)) && !self.raw_input.is_empty() {
                let cmd = std::mem::take(&mut self.raw_input);
                let a = if self.panes[self.active].connected() { self.active } else { 1 - self.active };
                self.panes[a].send(Cmd::Raw(cmd));
                resp.request_focus();
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let p = ui.painter();
        crate::style::bar(p, rect, crate::style::pal().bg);
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, crate::style::pal().line));
        let half = (rect.width() * 0.4992).round();
        p.line_segment([pos2(rect.left() + half, rect.top() + 3.0), pos2(rect.left() + half, rect.bottom() - 3.0)], Stroke::new(1.0, crate::style::pal().line));
        let font = FontId::proportional(11.0);
        let left = if let Some(pr) = &self.progress {
            let secs = pr.started.elapsed().as_secs_f64().max(0.01);
            let rate = (pr.done.saturating_sub(pr.first_done)) as f64 / secs;
            let pct = if pr.total > 0 { pr.done as f64 * 100.0 / pr.total as f64 } else { 0.0 };
            let eta = if rate > 1.0 && pr.total > pr.done { files::duration(((pr.total - pr.done) as f64 / rate) as u64) } else { "--:--:--".into() };
            if pr.total > 0 {
                format!("{}  {:.0}%  {} / {}  {}  {}", pr.file, pct, files::size_total(pr.done), files::size_total(pr.total), files::speed(rate), eta)
            } else {
                format!("{}  {}  {}", pr.file, files::duration(pr.started.elapsed().as_secs()), if rate > 0.0 { files::speed(rate) } else { "FXP".into() })
            }
        } else if self.queue_running {
            tr("Queue")
        } else {
            String::new()
        };
        if let Some(pr) = &self.progress {
            if pr.total > 0 {
                // Einstellungen > Farben > Fortschritt: vorhandener (Fortsetzen) und neuer Teil
                let (old, all) = progress_fracs(pr.first_done, pr.done, pr.total);
                let w = half - 4.0;
                let bar = Rect::from_min_size(pos2(rect.left() + 2.0, rect.top() + 3.0), vec2(w * all, rect.height() - 6.0));
                p.rect_filled(bar, 0.0, self.color("color/ProgNew", crate::style::light().progress, crate::style::dark().progress));
                if old > 0.0 {
                    let o = Rect::from_min_size(bar.min, vec2(w * old, bar.height()));
                    p.rect_filled(o, 0.0, self.color("color/ProgOld", crate::style::light().progress, crate::style::dark().progress));
                }
            }
        }
        p.text(pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, left, font.clone(), crate::style::pal().text);
        let pending = self.queue.iter().filter(|q| q.status != QStatus::Failed).count();
        let right = if pending > 0 {
            let bytes: u64 = self.queue.iter().map(|q| q.size).sum();
            format!("{} {}  ({})", colon("Queue"), pending, files::size_total(bytes))
        } else if self.panes.iter().any(|p| p.connected()) {
            format!("{} ({})", tr("Idle"), files::duration(self.idle_since.elapsed().as_secs()))
        } else {
            String::new()
        };
        p.text(pos2(rect.left() + half + 6.0, rect.center().y), Align2::LEFT_CENTER, right, font, crate::style::pal().text);
    }
}

/// Kontextmenü der Dateiliste an der Mausposition öffnen.
pub fn open_context_menu(ctx: &egui::Context, id: egui::Id) {
    // Erst lesen, dann schreiben: ctx in ctx.data_mut erneut zu fragen sperrt den Kontext
    // gegen sich selbst (Rechtsklick fror das Programm ein).
    let pos = ctx.pointer_latest_pos().unwrap_or_default();
    let already_open = egui::Popup::is_id_open(ctx, id);
    ctx.data_mut(|d| {
        d.insert_temp(id, pos);
        if already_open {
            // egui schließt das offene Menü auf diesen Klick hin, also erst im nächsten Bild öffnen
            d.insert_temp(id.with("reopen"), true);
        }
    });
    if !already_open {
        egui::Popup::open_id(ctx, id);
    }
}

/// Ist das Kontextmenü offen? Öffnet ein Menü, dessen Neuöffnen im letzten Bild vorgemerkt wurde.
pub fn menu_is_open(ctx: &egui::Context, id: egui::Id) -> bool {
    let open = egui::Popup::is_id_open(ctx, id);
    let reopen = ctx.data_mut(|d| d.remove_temp::<bool>(id.with("reopen"))).unwrap_or(false);
    if reopen && !open {
        egui::Popup::open_id(ctx, id);
        return true;
    }
    if reopen {
        // noch offen: im nächsten Bild erneut prüfen, nachdem egui es geschlossen hat
        ctx.data_mut(|d| d.insert_temp(id.with("reopen"), true));
    }
    open
}

/// Leere Datei `name` in `dir` anlegen, eine vorhandene bleibt unangetastet.
pub fn create_local_file(dir: &Path, name: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(name)).map(|_| ())
}

/// Kopie einer Remote-Datei: Cache\<host>_<port>\<Hash des vollen Remote-Pfads>\<Name>.
/// Der Hash trennt gleichnamige Dateien aus verschiedenen Ordnern und Namen, die sich nur in
/// Groß/klein unterscheiden (NTFS hält sie sonst für dieselbe Datei); der Name bleibt für
/// den Editor erhalten.
pub fn cache_path(root: &Path, host: &str, port: u16, remote_path: &str) -> PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in remote_path.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let name = remote_path.rsplit('/').next().unwrap_or(remote_path);
    root.join(remote::local_name(&format!("{host}_{port}"))).join(format!("{:010x}", h >> 24)).join(remote::local_name(name))
}

/// Lokal verschieben, ohne ein vorhandenes Ziel zu ersetzen (std::fs::rename überschreibt
/// unter Windows still eine gleichnamige Datei).
pub fn move_local(src: &Path, dst: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(dst).is_ok() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, tr("Target already exists")));
    }
    std::fs::rename(src, dst)
}

/// Darf die Cache-Kopie einer Bearbeitung weg? Nur wenn ihr Stand der vom letzten
/// erfolgreichen Download oder Upload ist (`synced`) und kein Transfer mehr läuft. Sonst
/// enthält sie Änderungen, die noch nirgends sonst liegen.
pub fn copy_is_disposable(transfer_running: bool, downloaded: bool, synced: Option<std::time::SystemTime>, now: Option<std::time::SystemTime>) -> bool {
    if transfer_running && downloaded {
        return false;
    }
    !downloaded || now.is_none() || now == synced
}

/// Raw-Befehl, CHMOD und eigene Befehle: bei WebDAV gibt es sie nicht.
pub fn server_commands_ok(t: Option<crate::sites::ConnType>) -> bool {
    !t.is_some_and(|t| t.is_dav())
}

/// Kopien geöffneter Remote-Dateien löschen, samt leer gewordener Host-Ordner. Nur unterhalb
/// von `root` (Datenordner\Cache); `root` selbst bleibt. Fehler (Datei offen, schon weg) still.
pub fn remove_cache_copies(files: &[PathBuf], root: &Path) {
    for f in files {
        if f.parent() == Some(root) || !f.starts_with(root) {
            continue;
        }
        let _ = std::fs::remove_file(f);
        // leer gewordene Ordner bis unter root; remove_dir löscht nur leere
        let mut dir = f.parent();
        while let Some(d) = dir.filter(|d| *d != root && d.starts_with(root)) {
            if std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
}

/// Doppelklick links in `area` auf der Ebene `layer` (nicht über einem Popup) in diesem Bild.
pub fn double_click_in(ctx: &egui::Context, area: Rect, layer: egui::LayerId) -> bool {
    let (clicked, pos) = ctx.input(|i| (i.pointer.button_double_clicked(egui::PointerButton::Primary), i.pointer.interact_pos()));
    let Some(pos) = pos.filter(|p| clicked && area.contains(*p)) else {
        return false;
    };
    ctx.layer_id_at(pos).is_none_or(|l| l == layer)
}

/// Statusfenster als Text, eine Zeile je Eintrag; Links ("Datenordner  D:\...") mit einem
/// Leerzeichen wie angezeigt.
pub fn log_text(lines: &[LogLine]) -> String {
    lines.iter().map(|l| if l.link { l.text.replacen("  ", " ", 1) } else { l.text.clone() }).collect::<Vec<_>>().join("\n")
}

/// Rechtsklick in `area` auf der Ebene `layer` (nicht über einem Popup) in diesem Bild.
/// Beginnt in `area` gerade ein Ziehen mit der linken Taste? Gibt den Startpunkt zurück.
/// Für Flächen ohne eigenes Widget (Platz unter den Zeilen einer Liste).
pub fn drag_started_in(ctx: &egui::Context, area: Rect, layer: egui::LayerId) -> Option<egui::Pos2> {
    let (dragging, origin) = ctx.input(|i| (i.pointer.primary_down() && i.pointer.is_decidedly_dragging(), i.pointer.press_origin()));
    let o = origin.filter(|p| dragging && area.contains(*p))?;
    ctx.layer_id_at(o).is_none_or(|l| l == layer).then_some(o)
}

pub fn right_click_in(ctx: &egui::Context, area: Rect, layer: egui::LayerId) -> bool {
    let (clicked, pos) = ctx.input(|i| (i.pointer.secondary_clicked(), i.pointer.interact_pos()));
    let Some(pos) = pos.filter(|p| clicked && area.contains(*p)) else {
        return false;
    };
    ctx.layer_id_at(pos).is_none_or(|l| l == layer)
}

/// Kontextmenü `id` zeichnen: flache Menüzeilen über die volle Breite wie in den Hauptmenüs.
pub fn show_menu(ui: &egui::Ui, id: egui::Id, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    menu_popup(ui.ctx(), id, ui.layer_id()).show(|ui| {
        crate::style::fluent_menu_style(ui.style_mut());
        ui.set_min_width(width);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), add);
    });
}

/// Spalte in "Sortieren nach", die aktuelle ist markiert.
fn pick_sort(ui: &mut egui::Ui, on: bool, name: String) -> bool {
    if crate::style::modern() { choice(ui, on, name).clicked() } else { ui.add(egui::Button::new(name).selected(on)).clicked() }
}

/// Symbol zu einem Ziel in der Pfadauswahl: Arbeitsplatz, Laufwerk oder Ordner.
fn path_art(target: &str) -> Art {
    match target {
        "" => Art::Monitor,
        t if t.len() == 2 && t.ends_with(':') => Art::Drive,
        _ => Art::Folder,
    }
}

/// Statistik-Zähler einer fertigen Übertragung: (true = Quellseite, Schlüssel).
/// FXP zählt bei beiden Servern, aus Sicht des jeweiligen Servers.
fn site_stat_keys(kind: &QKind) -> &'static [(bool, &'static str)] {
    match kind {
        QKind::Download => &[(true, "StatDown")],
        QKind::Upload => &[(false, "StatUp")],
        QKind::Fxp => &[(true, "StatFxpDown"), (false, "StatFxpUp")],
        QKind::Op(_) => &[],
    }
}

/// Operation der Warteschlange auf einer lokalen Datei.
pub fn local_op(path: &str, op: &remote::QueueOp) -> std::io::Result<()> {
    use remote::QueueOp;
    let p = Path::new(path);
    match op {
        QueueOp::Delete { is_dir: true } => std::fs::remove_dir_all(p),
        QueueOp::Delete { is_dir: false } => std::fs::remove_file(p),
        QueueOp::Rename(to) => std::fs::rename(p, to),
        QueueOp::Move(dir) => std::fs::rename(p, Path::new(dir).join(p.file_name().unwrap_or_default())),
        QueueOp::Chmod(_) | QueueOp::Raw(_) => Err(std::io::Error::other(tr("Not possible for local files"))),
    }
}

/// Untermenü im selben flachen Stil, egui gibt ihn nicht weiter.
pub fn sub_menu(ui: &mut egui::Ui, art: Art, text: String, add: impl FnOnce(&mut egui::Ui)) {
    sub(ui, art, text, |ui| {
        crate::style::fluent_menu_style(ui.style_mut());
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), add);
    });
}

/// Popup eines Kontextmenüs an der gemerkten Position.
pub fn menu_popup(ctx: &egui::Context, id: egui::Id, layer: egui::LayerId) -> egui::Popup<'static> {
    let pos: egui::Pos2 = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    egui::Popup::new(id, ctx.clone(), egui::PopupAnchor::Position(pos), layer)
        .kind(egui::PopupKind::Menu)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        // Ohne Memory-Modus hält niemand das Popup offen und egui schließt es nach einem Bild.
        .open_memory(None)
}

/// Tastenkürzel-Befehl in die Aktion für Pane `pane` übersetzen.
pub fn cmd_action(c: crate::keys::Cmd, a: usize) -> Option<Action> {
    use crate::keys::Cmd as C;
    Some(match c {
        C::SiteManager | C::Connect => Action::Open(Dialog::site_manager(None)),
        C::QuickConnect => Action::Open(Dialog::quick()),
        C::Preferences => Action::Open(Dialog::prefs()),
        C::RestoreQueue => Action::Open(Dialog::RestoreQueue),
        C::NewSession => Action::NewSession,
        C::Exit => Action::Exit,
        C::Disconnect => Action::Disconnect(a),
        C::QueueStart => Action::QueueStart,
        C::QueueStopAfter => Action::QueueStopAfter,
        C::RawCommand => Action::Open(Dialog::input(InputKind::Raw(a), "")),
        C::ManualGet => Action::Open(Dialog::input(InputKind::ManualGet(a), "")),
        C::CompareFolders => Action::CompareFolders,
        C::SyncBrowse => Action::ToggleSyncBrowse,
        C::Refresh => Action::Refresh(a),
        C::Transfer => Action::Transfer(a, false),
        C::QueueSelected => Action::Transfer(a, true),
        C::Find => Action::Open(Dialog::input(InputKind::Find(a), "")),
        C::FindNext => Action::Open(Dialog::FindNext(a)),
        C::MaskSelect => Action::Open(Dialog::input(InputKind::Mask(a), "*.*")),
        C::InvertSelection => Action::InvertSel(a),
        C::SelectAll => Action::SelectAll(a),
        C::View => Action::ViewFile(a),
        C::Edit => Action::OpenExternal(a, true),
        C::Chmod => Action::Chmod(a),
        C::Bookmarks => Action::Open(Dialog::Bookmarks(a)),
        C::Delete => Action::Delete(a),
        C::Rename => Action::Rename(a),
        C::Move => Action::Move(a),
        C::MakeFolder => Action::Mkdir(a),
        C::Putty => Action::Putty(a),
        C::MinimizeTray => Action::MinimizeTray,
        C::Help => Action::Guide,
        C::TransferAs => Action::TransferAs(a, false),
        C::QueueAs => Action::TransferAs(a, true),
        C::QueueDelete => Action::QueueOp(a, 0),
        C::QueueRename => Action::QueueOp(a, 1),
        C::QueueMove => Action::QueueOp(a, 2),
        C::QueueRaw => Action::QueueOp(a, 4),
        C::EditCommands => Action::Open(Dialog::Cmds(Box::new(crate::dialogs::CmdsDlg::new(Vec::new())))),
        C::MarkToggle => Action::MarkToggle(a),
        C::MarkSelect => Action::MarkSelect(a),
        C::MarkClear => Action::MarkClear,
        C::MarkImport => Action::MarkImport,
        C::MarkExport => Action::MarkExport,
    })
}

/// Login-Meldungen: Begrüßung (220) und Login-Antwort (230) samt Folgezeilen, ohne die
/// dreistelligen Codes. Zeilen vor dem ersten Code (SFTP-Banner) bleiben, wie sie sind.
pub fn login_message(lines: &[String]) -> String {
    let mut out = Vec::new();
    let mut cur: Option<&str> = None;
    for l in lines {
        let b = l.as_bytes();
        let coded = b.len() >= 3 && b[..3].iter().all(u8::is_ascii_digit) && (b.len() == 3 || b[3] == b'-' || b[3] == b' ');
        let text = if coded {
            cur = Some(&l[..3]);
            l.get(4..).unwrap_or("")
        } else {
            l.as_str()
        };
        if matches!(cur, None | Some("220") | Some("230")) {
            out.push(text);
        }
    }
    out.join("\n")
}

/// Was beim Speichern einer bearbeiteten Datei passiert.
#[derive(Debug, PartialEq)]
pub enum EditSave {
    Nothing,
    Upload,
    Ask,
}

/// Einstellungen > Anzeigen und Bearbeiten > "Aktion beim Speichern": (keine), Hochladen,
/// Nachfragen, Nachfragen (alt).
pub fn edit_on_save(act: u8) -> EditSave {
    match act {
        0 => EditSave::Nothing,
        2 | 3 => EditSave::Ask,
        _ => EditSave::Upload,
    }
}

/// Eintrag oben in einen Verlauf, ohne Doppelte, höchstens `max`.
pub fn history_push(mut v: Vec<String>, entry: &str, max: usize) -> Vec<String> {
    v.retain(|e| e != entry);
    v.insert(0, entry.to_string());
    v.truncate(max);
    v
}

/// Proxy einer Verbindung: Seite "" = globaler Standard, "-" = keiner, sonst der Name.
pub fn pick_proxy(list: &[crate::proxy::Proxy], site: Option<&str>, global: &str) -> Option<crate::proxy::Proxy> {
    let name = match site.unwrap_or("") {
        "" => global,
        "-" => return None,
        n => n,
    };
    list.iter().find(|p| p.name == name).cloned()
}

/// Ziel beim Ziehen aus dem Explorer: die verbundene Remote-Seite unter der Maus, sonst die
/// aktive, sonst die andere. `panes`: Fläche und "verbunden" je Seite.
pub fn drop_target(pos: Option<egui::Pos2>, panes: &[(Rect, bool); 2], active: usize) -> Option<usize> {
    if let Some(i) = pos.and_then(|p| (0..2).find(|&i| panes[i].1 && panes[i].0.contains(p))) {
        return Some(i);
    }
    [active, 1 - active].into_iter().find(|&i| panes[i].1)
}

/// Sortiergruppe: Ordner, verlinkte Ordner (bei `links_with_dirs` wie Ordner), Dateien.
pub fn sort_group(e: &FileEntry, links_with_dirs: bool) -> u8 {
    match (e.is_dir, e.is_link) {
        (true, true) if !links_with_dirs => 1,
        (true, _) => 0,
        _ => 2,
    }
}

/// Spalten automatisch: jede Spalte so breit wie nötig, die erste nimmt den Rest bzw. gibt
/// ab, aber nie unter 120.
pub fn fit_widths(needed: &[f32], avail: f32) -> Vec<f32> {
    let mut w = needed.to_vec();
    if let Some(first) = w.first_mut() {
        let rest: f32 = needed.iter().skip(1).sum();
        *first = (avail - rest).max(120.0);
    }
    w
}

/// Ziel beim Verschieben auf dem Server: absoluter oder (zum aktuellen Ordner) relativer Ordner.
pub fn remote_move_target(cwd: &str, target: &str, name: &str) -> String {
    let t = target.trim_end_matches('/');
    // Von "/" bleibt nichts übrig, und das wäre der offene Ordner
    let dir = if t.is_empty() && !target.is_empty() { "/".to_string() } else { crate::sftp::join(cwd, t) };
    crate::sftp::join(&dir, name)
}

/// Seiten, die die Warteschlange selbst verbunden hat und die kein offener Eintrag mehr braucht.
pub fn unused_auto_panes(open: &[(usize, String)], needed: &[String], auto: &BTreeSet<String>) -> Vec<usize> {
    open.iter().filter(|(_, s)| auto.contains(s) && !needed.contains(s)).map(|(i, _)| *i).collect()
}

/// FXP: macht die Quelle PASV? Ab Werk ja; "Quelle (RETR) / aktiv (PORT)"
/// an der Quelle oder "Ziel (STOR) / passiv (PASV)" am Ziel drehen es um.
pub fn fxp_source_pasv(src_retr_port: bool, dst_stor_pasv: bool) -> bool {
    !(src_retr_port || dst_stor_pasv)
}

/// Sicheres FXP (TLS im Datenkanal zwischen den Servern), wenn eine Seite es verlangt.
pub fn fxp_secure(src: bool, dst: bool) -> bool {
    src || dst
}

/// Ident-Benutzer: Seite, sonst global, sonst der Windows-Benutzer.
pub fn ident_user(site: Option<&str>, global: &str, windows: &str) -> String {
    [site.unwrap_or(""), global, windows].iter().map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("").to_string()
}

/// Einstellungen > Verbindung > "Diese IP nur für Nicht-Port-21 und SSL/TLS verwenden": bei
/// einfachem FTP auf Port 21 schreibt ein NAT-Router die PORT-Adresse selbst um.
pub fn custom_ip_applies(non21_only: bool, port: u16, ssl: bool) -> bool {
    !non21_only || port != 21 || ssl
}

/// Ordner, in dem ein Pfad liegt, lokal (\\) wie remote (/).
pub fn containing_folder(path: &str) -> String {
    match path.rfind(['/', '\\']) {
        Some(0) => "/".into(),
        Some(k) if path[..k].ends_with(':') => path[..=k].into(),
        Some(k) => path[..k].into(),
        None => String::new(),
    }
}

/// Fortschrittsbalken: (vorhandener Teil, ganzer Teil) als Anteile von `total`.
pub fn progress_fracs(first_done: u64, done: u64, total: u64) -> (f32, f32) {
    if total == 0 {
        return (0.0, 0.0);
    }
    let f = |v: u64| (v as f32 / total as f32).clamp(0.0, 1.0);
    (f(first_done.min(done)), f(done))
}

/// Präfix im Statusfenster: [L] linke Seite, [R] rechte Seite.
pub fn log_prefix(pane: usize) -> &'static str {
    if pane == 0 { "[L] " } else { "[R] " }
}

/// Fehler-/Übertragungsstatus: nur Fehler und Ergebnisse, sonst alles.
pub fn log_shown(kind: LogKind, errors_only: bool) -> bool {
    !errors_only || matches!(kind, LogKind::Error | LogKind::Success)
}

/// Nach der Warteschlange: Countdown nur, wenn auch etwas passiert (nicht bei Leerlauf).
/// Warteschlange > Info: Zeilen Warteschlange, Fehlgeschlagen, Ausgewählt;
/// Spalten Dateien, Ordner, Befehle (gibt es hier nicht), Größe.
pub fn queue_summary(queue: &[QueueItem], sel: &BTreeSet<u64>) -> [[u64; 4]; 3] {
    let mut out = [[0u64; 4]; 3];
    for q in queue {
        let rows = [true, q.status == QStatus::Failed, sel.contains(&q.id)];
        for (r, on) in rows.into_iter().enumerate() {
            if on {
                out[r][if q.is_dir { 1 } else { 0 }] += 1;
                out[r][3] += q.size;
            }
        }
    }
    out
}

/// Doppelklick oder Enter auf eine Datei, nach Einstellungen > Befehle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowAct {
    Nothing,
    Queue,
    Transfer,
    View,
    Edit,
    Open,
}

/// Die Listen unterscheiden sich: lokal heißt 3/4 Bearbeiten/Ausführen, remote Ansehen/Bearbeiten.
pub fn row_file_action(act: i64, remote: bool) -> RowAct {
    match (act, remote) {
        (1, _) => RowAct::Queue,
        (2, _) => RowAct::Transfer,
        (3, true) => RowAct::View,
        (4, true) | (3, false) => RowAct::Edit,
        (4, false) => RowAct::Open,
        _ => RowAct::Nothing,
    }
}

pub fn complete_needs_countdown(on_complete: u8, show_confirm: bool) -> bool {
    on_complete != 0 && show_confirm
}

/// Restliche ganze Sekunden bis `until`, aufgerundet.
/// Abgelaufene Countdowns aus der Dialogliste nehmen und ihre Aktionen liefern. Läuft in
/// `poll()`, damit "Herunterfahren nach der Warteschlange" auch bei minimiertem Fenster auslöst.
pub fn take_due_countdowns(dialogs: &mut Vec<Dialog>, now: Instant) -> Vec<Action> {
    let mut fired = Vec::new();
    let mut keep = Vec::with_capacity(dialogs.len());
    for d in dialogs.drain(..) {
        match d {
            Dialog::Countdown { until, then, .. } if countdown_left(until, now) == 0 => fired.push(*then),
            d => keep.push(d),
        }
    }
    *dialogs = keep;
    fired
}

pub fn countdown_left(until: Instant, now: Instant) -> u64 {
    (until.saturating_duration_since(now).as_millis() as u64).div_ceil(1000)
}

/// Beschriftung der Aktion nach der Warteschlange (Menü und Countdown).
/// Warteschlange > Bei Übertragung komplett; 0 bis 3 wie bisher gespeichert, 4 bis 7 neu.
pub const COMPLETE_ACTIONS: u8 = 8;

pub fn complete_label(v: u8) -> String {
    match v {
        1 => tr("&Disconnect"),
        2 => tr("Quit Fileject"),
        3 => tr("Shut down Windows"),
        4 => tr("Restart computer"),
        5 => tr("Sign out of Windows"),
        6 => tr("Standby"),
        7 => tr("Hibernate"),
        _ => tr("Idle"),
    }
}

/// Größe eines Bereichs aus seinem Anteil, nie kleiner als `min` und nie so groß, dass der
/// Nachbar unter `min` fällt.
pub fn share_size(total: f32, share: f32, min: f32) -> f32 {
    (total * share).round().clamp(min.min(total / 2.0), (total - min).max(total / 2.0))
}

/// Lage des Teilers zwischen Warteschlange und Protokoll: gekoppelt an die Dateiseiten
/// (gleiche Breite, gleiche Rundung) oder mit eigenem Anteil.
pub fn bottom_divider(total: f32, pane_share: f32, bottom_split: f32, coupled: bool) -> f32 {
    if coupled {
        share_size(total, pane_share, 200.0)
    } else {
        (total * bottom_split).round()
    }
}

/// Neuer Anteil nach dem Ziehen eines Teilers um `delta` Pixel.
/// Seiten > Verlauf aus der ini ([SITE_MRU] 1..15), neueste zuerst.
fn site_history_of(ini: &crate::data::Ini) -> Vec<String> {
    (1..=15).filter_map(|n| ini.get("SITE_MRU", &n.to_string()).filter(|v| !v.is_empty()).map(str::to_string)).collect()
}

/// Seiten > Verlauf > Verlauf löschen
fn clear_site_history(ini: &mut crate::data::Ini) {
    ini.remove_section("SITE_MRU");
}

/// Zeilen (von, bis), die ein Lasso von `a` bis `b` berührt; y in Listen-Koordinaten.
fn lasso_rows(a: f32, b: f32, row_h: f32, n: usize) -> Option<(usize, usize)> {
    let (lo, hi) = (a.min(b).max(0.0), a.max(b));
    if n == 0 || hi < 0.0 || lo >= n as f32 * row_h {
        return None;
    }
    Some(((lo / row_h) as usize, ((hi / row_h) as usize).min(n - 1)))
}

pub fn share_after_drag(size: f32, delta: f32, total: f32) -> f32 {
    if total <= 0.0 {
        return 0.5;
    }
    ((size + delta) / total).clamp(0.05, 0.95)
}

/// Gegenordner beim synchronen Browsen: Ok zum Wechseln, Err wenn er lokal fehlt.
pub fn sync_local_target(base: &str, name: &str) -> Result<String, String> {
    let t = Path::new(base).join(name);
    let s = t.to_string_lossy().into_owned();
    if t.is_dir() { Ok(s) } else { Err(s) }
}

/// Vor dem Verbinden nach Benutzer und Passwort fragen: nur bei FTP mit normaler
/// Anmeldung, wenn eins fehlt. SFTP ohne Passwort fragt Pageant, das bleibt so.
pub fn needs_login(site: &Site) -> bool {
    if site.anonymous || site.login_type == 0 || site.conn_type() == crate::sites::ConnType::Sftp {
        return false;
    }
    site.user.is_empty() || site.pass.is_empty()
}

/// Springen per Tastatur wie im Explorer: Eintrag zu den getippten Buchstaben, `cur` ist der
/// Eintrag mit Fokus (None auf der Zeile ..).
fn type_find(names: &[String], cur: Option<usize>, buf: &str) -> Option<usize> {
    let buf = buf.to_lowercase();
    let first = buf.chars().next()?;
    // Ein Buchstabe, auch mehrfach hintereinander: zum nächsten Eintrag damit blättern.
    // Mehrere verschiedene: Anfang des Namens, der aktuelle Eintrag zählt mit.
    let cycle = buf.chars().all(|c| c == first);
    let prefix = if cycle { first.to_string() } else { buf };
    let n = names.len();
    let start = match cur {
        Some(c) if cycle => c + 1,
        Some(c) => c,
        None => 0,
    };
    (0..n).map(|k| (start + k) % n).find(|&i| names[i].to_lowercase().starts_with(&prefix))
}

/// Eine Kopfzelle der Dateiliste. `sort`: Some(aufsteigend) zeichnet den Sortierpfeil.
fn header_cell(ui: &egui::Ui, painter: &egui::Painter, cr: Rect, id: egui::Id, title: &str, right: bool, sort: Option<bool>) -> egui::Response {
    // Hover zuerst: der Hintergrund ist deckend und würde Titel und Pfeil sonst zudecken
    let resp = ui.interact(cr.shrink2(vec2(4.0, 0.0)), id, Sense::click());
    if resp.hovered() {
        let pal = crate::style::pal();
        painter.rect_filled(cr.shrink(0.5), 0.0, if crate::style::modern() { pal.control_hover } else { pal.hover });
    }
    let modern = crate::style::modern();
    let dy = if modern { 0.0 } else { 2.0 };
    let font = FontId::proportional(11.0);
    let shown = if right {
        painter.text(pos2(cr.right() - 6.0, cr.center().y + dy), Align2::RIGHT_CENTER, title, font, crate::style::pal().head_text)
    } else {
        painter.text(pos2(cr.left() + 6.0, cr.center().y + dy), Align2::LEFT_CENTER, title, font, crate::style::pal().head_text)
    };
    if let Some(asc) = sort {
        // "Modern": Pfeil neben dem Titel statt darüber
        let at = match (modern, right) {
            (false, _) => pos2(cr.center().x, cr.top() + 4.0),
            (true, true) => pos2(shown.left() - 9.0, cr.center().y),
            (true, false) => pos2(shown.right() + 9.0, cr.center().y),
        };
        icons::sort_arrow(painter, at, asc);
    }
    painter.line_segment([pos2(cr.right() - 0.5, cr.top()), pos2(cr.right() - 0.5, cr.bottom())], Stroke::new(1.0, crate::style::pal().line));
    let name = title.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColumnHeader, true, name.clone()));
    resp
}

/// Dateiname eines lokalen Pfads. Muster der Dateiverknüpfungen gelten für ihn, nicht für den Ordner davor.
fn name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Übergeordneter Ordner eines lokalen Pfads, "" heißt Dieser PC.
/// Ein `\` am Ende zählt nicht als eigene Stufe (Path::parent übergeht ihn).
fn local_parent(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    if t.len() <= 2 {
        return String::new();
    }
    Path::new(t).parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// Geprüft wird bei jedem Start, im laufenden Programm erst wieder nach update/Days Tagen.
    #[test]
    fn updates_are_checked_at_every_start_and_later_by_days() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("fileject-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Port 1 nimmt nichts an: die Prüfung läuft an und scheitert ohne Netz
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nLook=classic\r\n[update]\r\nUrl=http://127.0.0.1:1/a/b/releases\r\n").unwrap();
        let paths = Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let mut a = App::new(&egui::Context::default(), 0, paths, Some(dir.join("x.png")), None);
        let day = 86_400;
        let now = 1_000 * day;
        let last = |a: &App| a.settings.ini.get("update", "Last").map(str::to_string);
        a.settings.ini.set("update", "Last", (now - 60).to_string());
        a.update_check_auto(now, false);
        assert!(a.bg_update.is_none(), "läuft weiter: noch nicht wieder fällig");
        a.update_check_auto(now, true);
        assert!(a.bg_update.take().is_some(), "Start: immer");
        assert_eq!(last(&a), Some(now.to_string()));
        a.update_check_auto(now + 6 * day, false);
        assert!(a.bg_update.is_none());
        a.update_check_auto(now + 7 * day, false);
        assert!(a.bg_update.is_some(), "nach sieben Tagen auch ohne Neustart");
        a.update_check_auto(now + 20 * day, true);
        assert_eq!(last(&a), Some((now + 7 * day).to_string()), "keine zweite Prüfung neben einer laufenden");
        a.bg_update = None;
        a.settings.ini.set("update", "Auto", "0");
        a.update_check_auto(now + 40 * day, true);
        assert!(a.bg_update.is_none(), "abgeschaltet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// In den Einstellungen lässt sich die Grenze zwischen Baum und Seite ziehen, die Breite bleibt gemerkt.
    #[test]
    fn prefs_tree_width_is_kept() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("fileject-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nSiteManagerOnStart=0\r\n").unwrap();
        let paths = Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let ctx = egui::Context::default();
        let mut a = App::new(&ctx, 0, paths, Some(dir.join("x.png")), None);
        a.dialogs.push(Dialog::prefs());
        let frame = |a: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 800.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| a.ui(ui));
            out.textures_delta.clear();
            out.platform_output.cursor_icon == egui::CursorIcon::ResizeHorizontal
        };
        (0..3).for_each(|_| { frame(&mut a, vec![]); });
        let to = |x: f32| egui::Event::PointerMoved(pos2(x, 400.0));
        let press = |x: f32, pressed| egui::Event::PointerButton { pos: pos2(x, 400.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        // Von der Mitte nach links, sonst träfe die Suche zuerst den Rand des Fensters
        let x = (0..120).map(|i| 600.0 - 3.0 * i as f32).find(|x| {
            frame(&mut a, vec![to(*x)]);
            frame(&mut a, vec![])
        });
        let x = x.expect("keine Grenze");
        assert_eq!(a.settings.ini.get("Prefs", "TreeWidth"), None, "nur gezeigt");
        frame(&mut a, vec![press(x, true)]);
        frame(&mut a, vec![to(x + 50.0)]);
        frame(&mut a, vec![press(x + 50.0, false)]);
        let kept: f32 = a.settings.ini.get("Prefs", "TreeWidth").expect("gemerkt").parse().unwrap();
        assert!((240.0..254.0).contains(&kept), "{kept}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F1 öffnet die Kurzanleitung, auch mehrmals gedrückt nur einmal, Escape schließt sie. Jeder Befehl darin
    /// steht mit seinem Kürzel da, ohne Kürzel fehlt er.
    #[test]
    fn f1_opens_the_quick_guide() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("fileject-guide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nSiteManagerOnStart=0\r\n[Keys]\r\nputty=\r\n").unwrap();
        let paths = Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let ctx = egui::Context::default();
        let mut a = App::new(&ctx, 0, paths, Some(dir.join("x.png")), None);
        let frame = |a: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 1000.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| a.ui(ui));
            out.textures_delta.clear();
            fn texts(s: &egui::Shape, into: &mut Vec<String>) {
                match s {
                    egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                    _ => {}
                }
            }
            let mut v = Vec::new();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut v));
            v
        };
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let guides = |a: &App| a.dialogs.iter().filter(|d| matches!(d, Dialog::Guide)).count();
        frame(&mut a, vec![]);
        frame(&mut a, vec![key(egui::Key::F1)]);
        frame(&mut a, vec![key(egui::Key::F1)]);
        frame(&mut a, vec![]);
        assert_eq!(guides(&a), 1);
        let shown = frame(&mut a, vec![]);
        let has = |t: &str| shown.iter().any(|s| s == t);
        assert!(has("Quick guide") && has("Connect") && has("F4"), "{shown:?}");
        assert!(!has("Open in PuTTY"), "ohne Kürzel nicht in der Liste");
        frame(&mut a, vec![key(egui::Key::Escape)]);
        assert_eq!(guides(&a), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Menü in der Titelleiste: die Menüs gehen wie sonst auf, daneben ist frei zum Ziehen, die
    /// Fensterknöpfe stehen rechts, und der Schalter im Menü Ansicht holt die alte Zeile zurück.
    #[test]
    fn menu_in_title_bar() {
        use super::*;
        use egui::Pos2;
        use std::collections::HashMap;
        let dir = std::env::temp_dir().join(format!("fileject-titlebar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nLook=classic\r\nSiteManagerOnStart=0\r\n").unwrap();
        let paths = Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut a = App::new(&ctx, 0, paths, Some(dir.join("x.png")), None);
        let size = vec2(1200.0, 800.0);
        // Ein Bild; liefert je Beschriftung die Mitte des Elements
        let frame = |a: &mut App, events: Vec<egui::Event>| -> HashMap<String, Pos2> {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| a.ui(ui));
            out.textures_delta.clear();
            let update = out.platform_output.accesskit_update.expect("Zugriffsbaum");
            update.nodes.iter().filter_map(|(_, n)| Some((n.label()?.to_string(), n.bounds()?))).map(|(l, b)| (l, pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))).collect()
        };
        let click = |a: &mut App, pos: Pos2| {
            let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            frame(a, vec![egui::Event::PointerMoved(pos)]);
            frame(a, vec![press(true)]);
            frame(a, vec![press(false)]);
            frame(a, Vec::new());
            frame(a, Vec::new())
        };
        // Ohne Eintrag in den Einstellungen: Vorgabe
        frame(&mut a, Vec::new());
        let at = frame(&mut a, Vec::new());
        for name in ["Session", "View", "Help"] {
            assert!(at[name].y < 30.0 && at[name].x < 700.0, "{name} {:?}", at[name]);
        }
        assert!(at["View"].x < at["Options"].x && at["Options"].x < at["Security"].x && at["Security"].x < at["Help"].x, "Reihenfolge der letzten Menüs");
        assert!(["Minimize", "Maximize", "Close window"].iter().all(|n| at[*n].y < 30.0 && at[*n].x > size.x - 140.0), "Fensterknöpfe, auch für den Bildschirmleser");

        let open = click(&mut a, at["View"]);
        let item = open["Menu in the title bar"];
        assert!(item.y > frameject::titlebar::HEIGHT, "Menü offen: {item:?}");
        assert!(open["Active Edits"].y < open["Swap Panes"].y && open["Swap Panes"].y < item.y, "erst die Fenster, dann die Anordnung, dann das Aussehen");
        let at = click(&mut a, item);
        assert_eq!(a.settings.ini.get("main", "MenuInTitle"), Some("0"));
        assert!(!at.contains_key("Maximize"));

        // Nur ein Menüknopf: alle Menüs untereinander dahinter, der Schalter holt die Zeile zurück
        let open = click(&mut a, at["View"]);
        let at = click(&mut a, open["Single menu button"]);
        assert_eq!(a.settings.ini.get("main", "SingleMenu"), Some("1"));
        assert!(!at.contains_key("View") && at["Menu"].x < 60.0, "nur der Knopf");
        let open = click(&mut a, at["Menu"]);
        assert!(open["Session"].y < open["View"].y && open["View"].y < open["Help"].y);
        for _ in 0..6 {
            frame(&mut a, vec![egui::Event::PointerMoved(open["View"])]);
        }
        let open = frame(&mut a, Vec::new());
        let at = click(&mut a, open["Single menu button"]);
        assert!(at["View"].y < 30.0 && !at.contains_key("Menu"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Optionen > Dateiverknüpfungen von Anfang bis Ende: öffnet das Fenster selbst und nur einmal, das Gespeicherte
    /// übersteht einen Neustart, und beide Muster starten ihr Programm, lokal und bei einer Datei vom Server.
    #[test]
    fn file_associations_open_save_and_start_the_program() {
        use super::*;
        use egui::Pos2;
        use std::collections::HashMap;
        let dir = std::env::temp_dir().join(format!("fileject-assoc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("files")).unwrap();
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nLook=classic\r\nSiteManagerOnStart=0\r\n").unwrap();
        // Statt eines Editors: legt je übergebener Datei eine eigene an. Beide laufen gleichzeitig, in eine gemeinsame Datei
        // ginge manchmal eine Zeile verloren
        std::fs::write(dir.join("open.cmd"), "@echo x>\"%~dp0opened-%~nx1\"\r\n").unwrap();
        for f in ["notes.txt", "robots.cfg", "other.bin"] {
            std::fs::write(dir.join("files").join(f), "x").unwrap();
        }
        let paths = || Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut a = App::new(&ctx, 0, paths(), Some(dir.join("x.png")), None);
        let frame = |a: &mut App, events: Vec<egui::Event>| -> HashMap<String, Pos2> {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| a.ui(ui));
            out.textures_delta.clear();
            let update = out.platform_output.accesskit_update.expect("Zugriffsbaum");
            update.nodes.iter().filter_map(|(_, n)| Some((n.label()?.to_string(), n.bounds()?))).map(|(l, b)| (l, pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))).collect()
        };
        let click = |a: &mut App, label: &str| {
            let at = frame(a, Vec::new());
            let pos = *at.get(label).unwrap_or_else(|| panic!("{label} fehlt: {:?}", at.keys()));
            let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            frame(a, vec![egui::Event::PointerMoved(pos)]);
            frame(a, vec![press(true)]);
            frame(a, vec![press(false)]);
            frame(a, Vec::new());
        };
        let open = |a: &App| a.dialogs.iter().filter(|d| matches!(d, Dialog::Assoc(_))).count();
        frame(&mut a, Vec::new());
        for _ in 0..2 {
            click(&mut a, "Options");
            click(&mut a, "File Associations...");
            assert_eq!((open(&a), a.dialogs.len()), (1, 1), "das Fenster selbst, ohne Einstellungen und nicht doppelt");
        }
        let program = dir.join("open.cmd").to_string_lossy().into_owned();
        for (mask, program) in [("*.txt", program.clone()), ("robots.*", format!("\"{program}\"")), ("*.bin", "gibt-es-nicht.exe".to_string())] {
            click(&mut a, "Add file type");
            let Some(Dialog::Assoc(d)) = a.dialogs.last_mut() else { panic!() };
            let e = d.edit.as_mut().expect("Unterdialog");
            (e.mask, e.item.program) = (mask.into(), program);
            click(&mut a, "OK");
        }
        click(&mut a, "Save");
        assert_eq!(open(&a), 0);
        let saved = a.assocs();
        assert_eq!(saved.len(), 3);
        let mut a = App::new(&ctx, 0, paths(), Some(dir.join("x.png")), None);
        assert_eq!(a.assocs(), saved, "nach dem Neustart alle da");

        let folder = dir.join("files").to_string_lossy().into_owned();
        a.open_with(&format!("{folder}\\notes.txt"), false);
        a.edits.push(RemoteEdit { pane_id: 0, site: "s".into(), remote: "/robots.cfg".into(), local: dir.join("files").join("robots.cfg"), mode: OpenMode::Edit, job: None, downloaded: true, mtime: None, synced: None });
        a.launch_edit(0);
        assert!(a.dialogs.iter().all(|d| !matches!(d, Dialog::Editor(_))), "nicht im internen Editor");
        let opened = || ["opened-notes.txt", "opened-robots.cfg"].map(|f| dir.join(f).exists());
        for _ in 0..200 {
            if opened() == [true; 2] {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(opened(), [true; 2]);
        a.open_with(&format!("{folder}\\other.bin"), true);
        assert!(a.log.iter().any(|l| matches!(l.kind, LogKind::Error) && l.text.contains("gibt-es-nicht.exe")), "Fehlstart steht im Statusfenster");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Reißt die Verbindung, gehört der laufende Auftrag dieser Seite sofort abgeschlossen: sein
    /// JobDone kann mit der Sitzung verloren gehen, und kommt es doch, zählt es nicht doppelt.
    #[test]
    fn a_broken_connection_retries_the_running_job_once() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("fileject-break-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Die Sprache gilt für den ganzen Prozess, andere Tests erwarten die englischen Texte
        crate::data::write_settings(&dir, "[main]\r\nLang=English\r\nLook=classic\r\n").unwrap();
        let paths = Paths { exe_dir: dir.clone(), data_dir: dir.clone(), portable: true };
        let mut a = App::new(&egui::Context::default(), 0, paths, Some(dir.join("x.png")), None);
        for p in &mut a.panes {
            p.to_remote();
        }
        let item = |id, kind| QueueItem {
            id,
            kind,
            name: "a".into(),
            src_pane: a.panes[1].id,
            dst_pane: a.panes[0].id,
            src: "/a".into(),
            dst: "/b".into(),
            size: 1,
            is_dir: false,
            status: QStatus::Active,
            remark: String::new(),
            src_site: "S".into(),
            dst_site: "D".into(),
        };
        let (down, relay) = (item(1, QKind::Download), item(2, QKind::Fxp));
        let failed = |id| Event::JobDone { id, ok: false, msg: "weg".into() };

        a.queue = vec![down];
        a.on_event(0, Event::Disconnected);
        assert_eq!(a.queue[0].status, QStatus::Active, "die andere Seite geht den Auftrag nichts an");
        a.on_event(1, Event::Disconnected);
        assert_eq!((a.queue[0].status, a.retries.get(&1)), (QStatus::Pending, Some(&1)));
        a.on_event(1, failed(1));
        assert_eq!((a.queue[0].status, a.retries.get(&1)), (QStatus::Pending, Some(&1)));

        // Indirekt: beim Hochladen hängt der Auftrag am Ziel
        a.queue = vec![relay];
        a.relays.start(2, dir.join("tmp"));
        a.relays.on_done(2, true);
        a.on_event(1, Event::Disconnected);
        assert_eq!(a.queue[0].status, QStatus::Active);
        a.on_event(0, Event::Disconnected);
        assert_ne!(a.queue[0].status, QStatus::Active);

        // Eine Datei, die zum Ansehen geholt wird, bleibt nicht auf "lädt" stehen
        let pane_id = a.panes[1].id;
        a.edits.push(RemoteEdit { pane_id, site: "S".into(), remote: "/a".into(), local: dir.join("a"), mode: OpenMode::View, job: Some(3), downloaded: false, mtime: None, synced: None });
        a.on_event(1, Event::Disconnected);
        assert!(a.edits.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shell_needs_an_ssh_connection() {
        use super::{Pane, RStatus};
        use crate::sites::ConnType;
        let pane = |t: ConnType, status: RStatus| {
            let mut p = Pane::new(1, true);
            let r = p.remote.as_mut().unwrap();
            r.site.set_conn_type(t);
            r.status = status;
            p
        };
        assert!(pane(ConnType::Sftp, RStatus::Connected).shell_ok(false));
        assert!(!pane(ConnType::Sftp, RStatus::Idle).shell_ok(true), "nicht verbunden");
        assert!(!pane(ConnType::Ftp, RStatus::Connected).shell_ok(false));
        assert!(pane(ConnType::Ftp, RStatus::Connected).shell_ok(true), "Telnet für FTP eingeschaltet");
        assert!(!pane(ConnType::WebDavs, RStatus::Connected).shell_ok(true));
    }

    #[test]
    fn typing_letters_jumps_like_explorer() {
        use super::type_find;
        let names: Vec<String> = ["bin", "resolv.conf", "rc.local", "rsyslog.d", "ssh"].map(String::from).to_vec();
        assert_eq!(type_find(&names, Some(0), "r"), Some(1), "erster Eintrag mit R");
        assert_eq!(type_find(&names, Some(0), "R"), Some(1), "Groß und klein egal");
        assert_eq!(type_find(&names, None, "r"), Some(1), "auf der Zeile .. oder ohne Auswahl");
        assert_eq!(type_find(&names, Some(1), "r"), Some(2), "nochmal R: der nächste");
        assert_eq!(type_find(&names, Some(3), "r"), Some(1), "am Ende wieder oben");
        assert_eq!(type_find(&names, Some(2), "rr"), Some(3), "derselbe Buchstabe schnell hintereinander blättert weiter");
        assert_eq!(type_find(&names, Some(1), "rs"), Some(3), "mehrere Buchstaben: Anfang des Namens");
        assert_eq!(type_find(&names, Some(1), "re"), Some(1), "passt der aktuelle schon, bleibt er");
        assert_eq!(type_find(&names, Some(0), "x"), None);
        assert_eq!(type_find(&[], None, "r"), None);
        assert_eq!(type_find(&names, Some(0), ""), None);
    }

    #[test]
    fn parent_directory_goes_up_exactly_one_level() {
        use super::local_parent;
        assert_eq!(local_parent("D:\\Projekte\\Web\\app"), "D:\\Projekte\\Web");
        assert_eq!(local_parent("D:\\Projekte\\Web\\app\\"), "D:\\Projekte\\Web");
        assert_eq!(local_parent("D:\\Projekte"), "D:\\");
        assert_eq!(local_parent("D:\\"), "", "vom Laufwerk nach Dieser PC");
        assert_eq!(local_parent("D:"), "");
        assert_eq!(local_parent(""), "");
        assert_eq!(local_parent("\\\\server\\share\\ordner"), "\\\\server\\share\\");
    }

    #[test]
    fn the_lasso_takes_every_row_it_touches() {
        // Zeilen 20 hoch, y in Listen-Koordinaten (0 = Oberkante der ersten Zeile)
        assert_eq!(super::lasso_rows(25.0, 65.0, 20.0, 10), Some((1, 3)));
        assert_eq!(super::lasso_rows(65.0, 25.0, 20.0, 10), Some((1, 3)), "nach oben gezogen");
        assert_eq!(super::lasso_rows(-30.0, 5.0, 20.0, 10), Some((0, 0)), "über den Anfang hinaus");
        assert_eq!(super::lasso_rows(150.0, 900.0, 20.0, 10), Some((7, 9)), "unter das Ende hinaus");
        assert_eq!(super::lasso_rows(250.0, 300.0, 20.0, 10), None, "nur leere Fläche");
        assert_eq!(super::lasso_rows(5.0, 6.0, 20.0, 0), None);
    }

    #[test]
    fn queue_divider_lines_up_with_the_panes() {
        // nebeneinander: unten genau dort, wo oben die linke Seite endet
        for total in [1325.0, 1887.0, 900.0] {
            assert_eq!(bottom_divider(total, 0.42, 0.5, true), share_size(total, 0.42, 200.0));
        }
        // übereinander oder Einzelansicht: eigener Anteil
        assert_eq!(bottom_divider(1000.0, 0.42, 0.5, false), 500.0);
    }
    #[test]
    fn panes_keep_their_share_when_the_window_changes() {
        // Fenster doppelt so breit: beide Seiten wachsen gleich
        assert_eq!(share_size(1000.0, 0.5, 200.0), 500.0);
        assert_eq!(share_size(2000.0, 0.5, 200.0), 1000.0);
        // nie schmaler als das Minimum, auf beiden Seiten
        assert_eq!(share_size(300.0, 0.1, 120.0), 120.0);
        assert_eq!(share_size(300.0, 0.9, 120.0), 180.0);
        // Ziehen verschiebt den Anteil
        assert!((share_after_drag(500.0, 100.0, 1000.0) - 0.6).abs() < 1e-6);
        assert!((share_after_drag(500.0, -900.0, 1000.0) - 0.05).abs() < 1e-6, "nie unter 5 %");
    }
    #[test]
    fn sync_browse_reports_a_missing_local_folder() {
        let base = std::env::temp_dir().join(format!("fileject-sync-{}", std::process::id()));
        std::fs::create_dir_all(base.join("da")).unwrap();
        let b = base.to_string_lossy().into_owned();
        assert_eq!(sync_local_target(&b, "da"), Ok(base.join("da").to_string_lossy().into_owned()));
        assert_eq!(sync_local_target(&b, "fehlt"), Err(base.join("fehlt").to_string_lossy().into_owned()));
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn login_prompt_only_for_ftp_without_credentials() {
        use crate::sites::ConnType;
        let ftp = |user: &str, pass: &str| {
            let mut s = Site { host: "h".into(), user: user.into(), pass: pass.into(), ..Site::default() };
            s.set_conn_type(ConnType::FtpAuthTls);
            s
        };
        assert!(needs_login(&ftp("anna", "")), "Passwort fehlt");
        assert!(needs_login(&ftp("", "")), "Benutzer fehlt");
        assert!(!needs_login(&ftp("anna", "geheim")));
        let mut anon = ftp("", "");
        anon.login_type = 0;
        anon.anonymous = true;
        assert!(!needs_login(&anon), "anonym fragt nie");
        let mut sftp = ftp("anna", "");
        sftp.set_conn_type(ConnType::Sftp);
        assert!(!needs_login(&sftp), "SFTP ohne Passwort fragt Pageant");
    }
    use super::*;
    use crate::keys::{Cmd, COMMANDS};

    #[test]
    fn proxy_site_then_global_or_none() {
        let list = crate::proxy::decode("firma|2|proxy.firma|3128||
socks|0|127.0.0.1|1080|anna|pw");
        assert_eq!(pick_proxy(&list, None, "firma").map(|p| p.port), Some(3128), "global");
        assert_eq!(pick_proxy(&list, Some("socks"), "firma").map(|p| p.port), Some(1080), "Seite");
        assert!(pick_proxy(&list, Some("-"), "firma").is_none(), "Seite: keiner");
        assert!(pick_proxy(&list, None, "").is_none(), "global keiner");
        assert!(pick_proxy(&list, Some("weg"), "firma").is_none(), "gelöschter Name: direkt");
    }

    #[test]
    fn explorer_drop_goes_to_the_remote_side_under_the_mouse() {
        let left = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let right = Rect::from_min_size(pos2(100.0, 0.0), vec2(100.0, 100.0));
        // links lokal, rechts verbunden
        let panes = [(left, false), (right, true)];
        assert_eq!(drop_target(Some(pos2(150.0, 50.0)), &panes, 0), Some(1));
        assert_eq!(drop_target(Some(pos2(50.0, 50.0)), &panes, 0), Some(1), "über der lokalen Seite: die verbundene");
        assert_eq!(drop_target(Some(pos2(50.0, 300.0)), &panes, 0), Some(1), "über der Warteschlange");
        // beide verbunden: unter der Maus, sonst die aktive
        let both = [(left, true), (right, true)];
        assert_eq!(drop_target(Some(pos2(50.0, 50.0)), &both, 1), Some(0));
        assert_eq!(drop_target(None, &both, 1), Some(1));
        assert_eq!(drop_target(Some(pos2(50.0, 50.0)), &[(left, false), (right, false)], 0), None);
    }

    #[test]
    fn auto_columns_fill_the_width_with_the_first() {
        // Bedarf je Spalte; die erste nimmt Rest oder gibt ab, aber nie unter 120
        assert_eq!(fit_widths(&[200.0, 60.0, 120.0], 600.0), vec![420.0, 60.0, 120.0]);
        assert_eq!(fit_widths(&[500.0, 60.0, 120.0], 400.0), vec![220.0, 60.0, 120.0]);
        assert_eq!(fit_widths(&[500.0, 60.0, 120.0], 250.0), vec![120.0, 60.0, 120.0]);
    }

    #[test]
    fn link_folders_group_with_folders_or_apart() {
        let d = FileEntry { name: "d".into(), is_dir: true, ..Default::default() };
        let l = FileEntry { name: "l".into(), is_dir: true, is_link: true, ..Default::default() };
        let f = FileEntry { name: "f".into(), ..Default::default() };
        assert_eq!((sort_group(&d, true), sort_group(&l, true), sort_group(&f, true)), (0, 0, 2));
        assert_eq!(sort_group(&l, false), 1, "eigene Gruppe zwischen Ordnern und Dateien");
    }

    #[test]
    fn edit_save_action_follows_preference() {
        // (keine), Hochladen, Nachfragen, Nachfragen (alt)
        assert_eq!(edit_on_save(0), EditSave::Nothing);
        assert_eq!(edit_on_save(1), EditSave::Upload);
        assert_eq!(edit_on_save(2), EditSave::Ask);
        assert_eq!(edit_on_save(3), EditSave::Ask);
    }

    #[test]
    fn site_history_can_be_cleared() {
        let mut ini = crate::data::Ini::parse("[SITE_MRU]
1=Server A
2=sftp://root@192.0.2.55
[main]
X=1
");
        assert_eq!(site_history_of(&ini), ["Server A", "sftp://root@192.0.2.55"]);
        clear_site_history(&mut ini);
        assert!(site_history_of(&ini).is_empty(), "keine leeren Einträge übrig");
        assert_eq!(ini.get("main", "X"), Some("1"), "anderes bleibt");
    }

    #[test]
    fn edit_history_newest_first_without_duplicates() {
        let h = history_push(vec!["a".into(), "b".into()], "b", 3);
        assert_eq!(h, ["b", "a"]);
        let h = history_push(h, "c", 2);
        assert_eq!(h, ["c", "b"]);
    }

    #[test]
    fn move_target_absolute_or_relative() {
        assert_eq!(remote_move_target("/pub", "/archiv", "a.iso"), "/archiv/a.iso");
        assert_eq!(remote_move_target("/pub", "alt", "a.iso"), "/pub/alt/a.iso");
        assert_eq!(remote_move_target("/pub", "/archiv/", "a.iso"), "/archiv/a.iso");
        assert_eq!(remote_move_target("/pub", "/", "a.iso"), "/a.iso", "in die Wurzel, nicht in den offenen Ordner");
        assert_eq!(remote_move_target("/", "/", "a.iso"), "/a.iso");
    }

    #[test]
    fn queue_closes_only_its_own_unneeded_connections() {
        let auto: BTreeSet<String> = ["A".to_string(), "B".to_string()].into();
        // Seite 0 mit A (noch gebraucht), Seite 1 mit B (nicht mehr), C selbst geöffnet
        let open = [(0usize, "A".to_string()), (1, "B".to_string())];
        assert_eq!(unused_auto_panes(&open, &["A".to_string()], &auto), [1]);
        let mine = [(1usize, "C".to_string())];
        assert!(unused_auto_panes(&mine, &[], &auto).is_empty(), "selbst geöffnet bleibt");
    }

    #[test]
    fn fxp_roles_follow_the_site_checkboxes() {
        // (Quelle hat "RETR / PORT", Ziel hat "STOR / PASV") -> Quelle macht PASV?
        assert!(fxp_source_pasv(false, false), "Vorgabe: Quelle PASV");
        assert!(!fxp_source_pasv(true, false), "Quelle will PORT");
        assert!(!fxp_source_pasv(false, true), "Ziel will PASV");
        // Sicheres FXP, wenn eine der beiden Seiten es verlangt
        assert!(fxp_secure(true, false) && fxp_secure(false, true) && !fxp_secure(false, false));
    }

    #[test]
    fn ident_user_site_then_global_then_windows() {
        assert_eq!(ident_user(Some("seite"), "global", "win"), "seite");
        assert_eq!(ident_user(Some(" "), "global", "win"), "global");
        assert_eq!(ident_user(None, "", "win"), "win");
    }

    #[test]
    fn custom_ip_only_where_the_router_cannot_help() {
        // "Diese IP nur für Nicht-Port-21 und SSL/TLS verwenden"
        assert!(custom_ip_applies(false, 21, false));
        assert!(!custom_ip_applies(true, 21, false));
        assert!(custom_ip_applies(true, 2121, false));
        assert!(custom_ip_applies(true, 21, true));
    }

    #[test]
    fn queue_double_click_opens_the_containing_folder() {
        assert_eq!(containing_folder("/pub/linux/a.iso"), "/pub/linux");
        assert_eq!(containing_folder("/a.iso"), "/");
        assert_eq!(containing_folder(r"C:\Daten\a.iso"), r"C:\Daten");
        assert_eq!(containing_folder(r"C:\a.iso"), r"C:\");
    }

    #[test]
    fn progress_bar_splits_resumed_part() {
        // vorhandener Fortschritt (vom Fortsetzen) und neuer Fortschritt, als Anteile des Ganzen
        assert_eq!(progress_fracs(250, 750, 1000), (0.25, 0.75));
        assert_eq!(progress_fracs(0, 500, 1000), (0.0, 0.5));
        assert_eq!(progress_fracs(0, 10, 0), (0.0, 0.0));
    }

    #[test]
    fn login_message_drops_reply_codes() {
        // Nur Begrüßung (220) und Login (230) samt Folgezeilen, nicht FEAT, PWD und Co.
        let lines: Vec<String> = ["220-Willkommen auf box", "220-  zweite Zeile", "220 bereit", "331 Password required", "230-Letzter Login: nie", "230 Logged in", "211-Features:", " UTF8", "211 End", "257 \"/\" is current directory"].iter().map(|s| s.to_string()).collect();
        assert_eq!(login_message(&lines), "Willkommen auf box\n  zweite Zeile\nbereit\nLetzter Login: nie\nLogged in");
        // SFTP-Banner ohne Code bleibt wie er ist
        assert_eq!(login_message(&["Hetzner Storage Box".to_string()]), "Hetzner Storage Box");
    }

    #[test]
    fn log_prefix_names_the_side() {
        // [L] und [R] stehen für die linke und rechte Seite, nicht für Befehl und Antwort.
        assert_eq!(log_prefix(0), "[L] ");
        assert_eq!(log_prefix(1), "[R] ");
    }

    #[test]
    fn error_transfer_status_shows_only_errors_and_results() {
        assert!(log_shown(LogKind::Error, true));
        assert!(log_shown(LogKind::Success, true));
        assert!(!log_shown(LogKind::Reply, true));
        assert!(!log_shown(LogKind::Command, true));
        assert!(!log_shown(LogKind::Info, true));
        assert!(log_shown(LogKind::Reply, false));
    }

    #[test]
    fn history_keeps_quick_connects_only_when_wanted() {
        let stored = Site { name: "Box".into(), groups: vec!["Arbeit".into()], host: "box.example".into(), ..Site::default() };
        assert_eq!(history_entry(&stored, true, false).as_deref(), Some("Arbeit - Box"));
        let mut quick = Site { name: "q.example".into(), host: "q.example".into(), port: 2121, user: "anna".into(), login_type: 1, ..Site::default() };
        quick.pass = "geheim".into();
        assert_eq!(history_entry(&quick, false, false), None);
        let e = history_entry(&quick, false, true).unwrap();
        assert_eq!(e, "ftp://anna@q.example:2121");
        assert!(!e.contains("geheim"), "kein Passwort im Verlauf");
    }

    #[test]
    fn history_entry_leads_back_to_the_site() {
        let stored = Site { name: "Box".into(), groups: vec!["Arbeit".into()], host: "box.example".into(), ..Site::default() };
        let sites = vec![stored.clone()];
        assert_eq!(history_site("Arbeit - Box", &sites).map(|s| s.host), Some("box.example".into()));
        assert_eq!(history_site("Arbeit - Weg", &sites).map(|s| s.host), None);
        let q = history_site("ftp://anna@q.example:2121", &sites).unwrap();
        assert_eq!((q.host.as_str(), q.port, q.user.as_str()), ("q.example", 2121, "anna"));
    }

    #[test]
    fn queue_end_asks_only_when_something_happens() {
        // "Bestätigung anzeigen" gilt nur für Trennen, Beenden und Ausschalten, nicht für Leerlauf.
        assert!(!complete_needs_countdown(0, true));
        assert!(complete_needs_countdown(1, true));
        assert!(complete_needs_countdown(3, true));
        assert!(!complete_needs_countdown(2, false));
    }

    #[test]
    fn local_queue_ops_work_on_real_files() {
        use crate::remote::QueueOp;
        let dir = std::env::temp_dir().join(format!("fileject-qop-{}", std::process::id()));
        let sub = dir.join("ziel");
        std::fs::create_dir_all(&sub).unwrap();
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        local_op(&p("a.txt"), &QueueOp::Rename(p("b.txt"))).unwrap();
        local_op(&p("b.txt"), &QueueOp::Move(sub.to_string_lossy().into_owned())).unwrap();
        let moved = sub.join("b.txt").exists();
        local_op(&sub.join("b.txt").to_string_lossy(), &QueueOp::Delete { is_dir: false }).unwrap();
        let gone = !sub.join("b.txt").exists();
        let chmod = local_op(&p("ziel"), &QueueOp::Chmod(0o755)).is_err();
        local_op(&p("ziel"), &QueueOp::Delete { is_dir: true }).unwrap();
        let dir_gone = !sub.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(moved && gone && chmod && dir_gone);
    }

    #[test]
    fn clipboard_urls_split_into_folder_and_file() {
        assert_eq!(clip_url(" ftp://u:p@host/pub/datei.zip 
"), Some(("ftp://u:p@host/pub/".to_string(), Some("datei.zip".to_string()))));
        assert_eq!(clip_url("sftp://host/home/"), Some(("sftp://host/home/".to_string(), None)));
        assert_eq!(clip_url("ftp://host/ordner"), Some(("ftp://host/ordner/".to_string(), None)), "ohne Punkt: Ordner");
        assert_eq!(clip_url("ftp://host"), Some(("ftp://host/".to_string(), None)));
        assert_eq!(clip_url("http://host/a.zip"), None);
        assert_eq!(clip_url("ftp://a/x.zip
ftp://b/y.zip"), None, "nur eine Zeile");
        assert_eq!(clip_url("Hallo ftp://host/a.zip"), None);
    }

    #[test]
    fn queue_summary_counts_rows() {
        let q = |id: u64, size: u64, is_dir: bool, status: QStatus| QueueItem {
            id, kind: QKind::Download, name: String::new(), src_pane: 0, dst_pane: 1, src: String::new(), dst: String::new(),
            size, is_dir, status, remark: String::new(), src_site: String::new(), dst_site: String::new(),
        };
        let queue = vec![q(1, 10, false, QStatus::Pending), q(2, 0, true, QStatus::Pending), q(3, 5, false, QStatus::Failed)];
        let sel: BTreeSet<u64> = [3].into();
        let s = queue_summary(&queue, &sel);
        // Zeilen Warteschlange, Fehlgeschlagen, Ausgewählt; Spalten Dateien, Ordner, Befehle, Größe
        assert_eq!(s, [[2, 1, 0, 15], [1, 0, 0, 5], [1, 0, 0, 5]]);
    }

    #[test]
    fn row_actions_match_the_preference_lists() {
        // Einstellungen > Befehle: lokal (keine, Warteschlange, Übertragen, Bearbeiten, Ausführen),
        // remote (keine, Warteschlange, Übertragen, Ansehen, Bearbeiten)
        assert_eq!(row_file_action(3, true), RowAct::View);
        assert_eq!(row_file_action(4, true), RowAct::Edit);
        assert_eq!(row_file_action(3, false), RowAct::Edit);
        assert_eq!(row_file_action(4, false), RowAct::Open);
        assert_eq!(row_file_action(1, true), RowAct::Queue);
        assert_eq!(row_file_action(2, false), RowAct::Transfer);
        assert_eq!(row_file_action(0, true), RowAct::Nothing);
    }

    #[test]
    fn due_countdowns_fire_without_ui() {
        let t0 = Instant::now();
        let mut d = vec![
            Dialog::Countdown { text: "a".into(), until: t0, then: Box::new(Action::QueueCompleteNow) },
            Dialog::Countdown { text: "b".into(), until: t0 + std::time::Duration::from_secs(9), then: Box::new(Action::ExitNow) },
        ];
        let fired = take_due_countdowns(&mut d, t0 + std::time::Duration::from_millis(10));
        assert_eq!(fired.len(), 1);
        assert!(matches!(fired[0], Action::QueueCompleteNow));
        assert_eq!(d.len(), 1);
        assert!(matches!(&d[0], Dialog::Countdown { text, .. } if text == "b"));
    }

    #[test]
    fn countdown_rounds_up_and_stops_at_zero() {
        let t0 = Instant::now();
        let until = t0 + std::time::Duration::from_secs(30);
        assert_eq!(countdown_left(until, t0), 30);
        assert_eq!(countdown_left(until, t0 + std::time::Duration::from_millis(29_100)), 1);
        assert_eq!(countdown_left(until, t0 + std::time::Duration::from_secs(31)), 0);
    }

    #[test]
    fn opening_context_menu_does_not_deadlock() {
        // Rechtsklick in die Dateiliste fror Fileject ein: die Mausposition wurde innerhalb
        // der Schreibsperre von ctx.data_mut gelesen. Hier mit Zeitlimit in eigenem Thread.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ctx = egui::Context::default();
            let id = egui::Id::new(("ctxmenu", 0u8));
            open_context_menu(&ctx, id);
            let _ = tx.send(ctx.data(|d| d.get_temp::<egui::Pos2>(id)).is_some());
        });
        let stored = rx.recv_timeout(std::time::Duration::from_secs(3)).expect("Kontextmenü öffnen blockiert (Deadlock)");
        assert!(stored, "Position für das Menü gemerkt");
    }

    #[test]
    fn context_menu_stays_open_over_several_frames() {
        // Das Menü stand nur ein einziges Bild: egui schließt Popups im Memory am Bildende,
        // wenn sie nicht als weiter offen markiert werden.
        let ctx = egui::Context::default();
        let id = egui::Id::new(("ctxmenu", 1u8));
        for frame in 0..4 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if frame == 0 {
                    open_context_menu(ui.ctx(), id);
                }
                menu_popup(ui.ctx(), id, ui.layer_id()).show(|ui| ui.label("x"));
            });
            out.textures_delta.clear();
        }
        assert!(egui::Popup::is_id_open(&ctx, id), "Menü nach vier Bildern noch offen");
    }

    #[test]
    fn dragging_below_the_rows_starts_the_lasso() {
        // Der Restbereich nach show_rows hat keine Höhe, ein Ziehen dort kam nie an
        let ctx = egui::Context::default();
        let empty = Rect::from_min_size(pos2(10.0, 200.0), vec2(300.0, 200.0));
        let run = |start: egui::Pos2| {
            let ctx = ctx.clone();
            let frames = [
                vec![egui::Event::PointerMoved(start), egui::Event::PointerButton { pos: start, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
                vec![egui::Event::PointerMoved(start + vec2(30.0, 40.0))],
            ];
            let mut got = None;
            for ev in frames {
                let mut out = ctx.run_ui(egui::RawInput { events: ev, ..Default::default() }, |ui| {
                    let _ = ui.allocate_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 500.0)), Sense::hover());
                    got = got.or(drag_started_in(ui.ctx(), empty, ui.layer_id()));
                });
                out.textures_delta.clear();
            }
            let mut out = ctx.run_ui(egui::RawInput { events: vec![egui::Event::PointerButton { pos: start, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], ..Default::default() }, |_| {});
            out.textures_delta.clear();
            got
        };
        assert_eq!(run(pos2(100.0, 250.0)), Some(pos2(100.0, 250.0)), "unter den Zeilen");
        assert_eq!(run(pos2(100.0, 50.0)), None, "auf einer Zeile nicht");
    }

    #[test]
    fn hovered_column_header_keeps_its_title() {
        // Der Hover-Hintergrund ist deckend: kam er nach dem Titel, war die Schrift weg. Nicht mit `pal()` vergleichen,
        // andere Tests schalten sie gleichzeitig um
        let ctx = egui::Context::default();
        let cell = Rect::from_min_size(pos2(10.0, 10.0), vec2(120.0, HEADER_H));
        let mut shapes = Vec::new();
        for frame in 0..3 {
            let events = if frame == 0 { vec![egui::Event::PointerMoved(cell.center())] } else { Vec::new() };
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                let painter = ui.painter().clone();
                header_cell(ui, &painter, cell, egui::Id::new("hdr-test"), "Größe", true, Some(true));
            });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        let hover = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill.a() == 255));
        let text = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Größe"));
        let (Some(hover), Some(text)) = (hover, text) else { panic!("Hover {hover:?}, Titel {text:?}") };
        assert!(hover < text, "Hover-Hintergrund ({hover}) muss vor dem Titel ({text}) gemalt werden");
    }

    #[test]
    fn right_click_below_the_rows_hits_the_empty_area() {
        // Rechtsklick unter die letzte Zeile öffnete kein Menü: der Restbereich nach show_rows
        // hat keine Höhe. Erkannt wird deshalb über den sichtbaren Listenbereich.
        let ctx = egui::Context::default();
        let body = Rect::from_min_size(pos2(10.0, 10.0), vec2(300.0, 400.0));
        let at = pos2(100.0, 350.0);
        let press = |down: bool| egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: down, modifiers: Default::default() },
            ],
            ..Default::default()
        };
        let mut hit = (false, false);
        for (frame, input) in [press(true), press(false)].into_iter().enumerate() {
            let mut out = ctx.run_ui(input, |ui| {
                let _ = ui.allocate_rect(body, Sense::hover());
                let h = right_click_in(ui.ctx(), body, ui.layer_id());
                if frame == 1 { hit.0 = h; }
                let outside = Rect::from_min_size(pos2(400.0, 10.0), vec2(100.0, 100.0));
                if frame == 1 { hit.1 = right_click_in(ui.ctx(), outside, ui.layer_id()); }
            });
            out.textures_delta.clear();
        }
        assert!(hit.0, "Rechtsklick im Listenbereich erkannt");
        assert!(!hit.1, "außerhalb nicht");
    }

    #[test]
    fn moving_never_replaces_an_existing_file() {
        let base = std::env::temp_dir().join(format!("fileject-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sub = base.join("Ziel");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(base.join("a.txt"), "neu").unwrap();
        std::fs::write(sub.join("a.txt"), "alt").unwrap();
        std::fs::write(base.join("b.txt"), "b").unwrap();
        let err = super::move_local(&base.join("a.txt"), &sub.join("a.txt")).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(sub.join("a.txt")).unwrap(), "alt", "Ziel unverändert");
        assert_eq!(std::fs::read_to_string(base.join("a.txt")).unwrap(), "neu", "Quelle unverändert");
        super::move_local(&base.join("b.txt"), &sub.join("b.txt")).unwrap();
        assert!(sub.join("b.txt").exists() && !base.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn only_copies_whose_state_is_on_the_server_may_be_deleted() {
        use std::time::{Duration, SystemTime};
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let t1 = t0 + Duration::from_secs(5);
        assert!(super::copy_is_disposable(false, true, Some(t0), Some(t0)), "unverändert seit Download/Upload");
        assert!(!super::copy_is_disposable(false, true, Some(t0), Some(t1)), "geändert, nicht hochgeladen (Fragen/Nichts/getrennt)");
        assert!(!super::copy_is_disposable(true, true, Some(t0), Some(t0)), "Upload läuft noch");
        assert!(super::copy_is_disposable(false, false, None, Some(t1)), "Download nie fertig geworden: keine eigenen Änderungen");
        assert!(super::copy_is_disposable(false, true, Some(t0), None), "Datei schon weg");
    }

    #[test]
    fn every_remote_file_gets_its_own_cache_copy() {
        let root = Path::new(r"D:\Daten\Cache");
        let p = |r: &str| super::cache_path(root, "192.0.2.55", 22, r);
        assert_ne!(p("/a/.htaccess"), p("/b/.htaccess"), "gleicher Name, anderer Ordner");
        assert_ne!(p("/www/Index.php"), p("/www/index.php"), "NTFS unterscheidet Groß/klein nicht");
        assert_eq!(p("/a/.htaccess"), p("/a/.htaccess"), "dieselbe Datei, dieselbe Kopie");
        assert_eq!(p("/a/.htaccess").file_name().unwrap(), ".htaccess", "Name bleibt für den Editor");
        assert!(p("/a/.htaccess").starts_with(root.join("192.0.2.55_22")));
        assert_eq!(p("/x/a:b").file_name().unwrap(), "a_b");
        assert_ne!(super::cache_path(root, "h", 21, "/f"), super::cache_path(root, "h", 22, "/f"));
    }

    #[test]
    fn nested_cache_folders_go_away_when_empty() {
        let base = std::env::temp_dir().join(format!("fileject-cache2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Cache");
        let f = super::cache_path(&root, "h", 22, "/a/x.txt");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "x").unwrap();
        super::remove_cache_copies(&[f.clone()], &root);
        assert!(!root.join("h_22").exists(), "Hash- und Host-Ordner leer, beide weg");
        assert!(root.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cache_copies_go_away_with_empty_host_folders_only_inside_the_cache() {
        let base = std::env::temp_dir().join(format!("fileject-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Cache");
        let host = root.join("192.0.2.55_22");
        let other = root.join("ftp.example_21");
        std::fs::create_dir_all(&host).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let (a, b, keep) = (host.join("compose.yaml"), host.join(".encryption_key"), other.join("fremd.txt"));
        let outside = base.join("draussen.txt");
        for f in [&a, &b, &keep, &outside] {
            std::fs::write(f, "x").unwrap();
        }
        super::remove_cache_copies(&[a.clone()], &root);
        assert!(!a.exists() && b.exists() && host.exists(), "Ordner mit weiterer Datei bleibt");
        super::remove_cache_copies(&[b.clone(), outside.clone(), base.join("fehlt.txt")], &root);
        assert!(!b.exists() && !host.exists(), "leerer Host-Ordner geht mit");
        assert!(outside.exists(), "außerhalb des Caches wird nichts gelöscht");
        assert!(keep.exists() && root.exists(), "fremde Kopien und der Cache-Ordner selbst bleiben");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn webdav_panes_offer_no_server_commands() {
        use crate::sites::ConnType;
        assert!(!super::server_commands_ok(Some(ConnType::WebDavs)) && !super::server_commands_ok(Some(ConnType::WebDav)));
        assert!(super::server_commands_ok(Some(ConnType::Ftp)) && super::server_commands_ok(Some(ConnType::Sftp)));
        assert!(super::server_commands_ok(None), "lokal: wie bisher, die Menüs prüfen das selbst");
    }

    #[test]
    fn https_urls_become_webdav_sites() {
        use crate::sites::ConnType;
        let s = super::site_from_url("https://anna:p%40ss@cloud.example.de/remote.php/dav/files/anna/").unwrap();
        assert_eq!(
            (s.conn_type(), s.host.as_str(), s.port, s.dav_root.as_str(), s.user.as_str(), s.pass.as_str(), s.remote_path.as_str()),
            (ConnType::WebDavs, "cloud.example.de", 443, "/remote.php/dav/files/anna/", "anna", "p@ss", "")
        );
        let h = super::site_from_url("http://nas:8080/dav").unwrap();
        assert_eq!((h.conn_type(), h.port, h.dav_root.as_str()), (ConnType::WebDav, 8080, "/dav/"));
        assert_eq!(super::site_from_url("https://h").unwrap().dav_root, "/");
        assert_eq!(super::site_url(&s), "https://anna@cloud.example.de:443/remote.php/dav/files/anna/");
    }

    #[test]
    fn pasted_url_keeps_a_stored_password() {
        use crate::sites::ConnType;
        let mut e = crate::sites::Site { user: "anna".into(), pass: "gespeichert".into(), ..Default::default() };
        e.host = "https://anna@cloud.example.de/remote.php/dav/files/anna/".into();
        assert!(super::split_url_into(&mut e));
        assert_eq!((e.conn_type(), e.host.as_str(), e.dav_root.as_str(), e.user.as_str(), e.pass.as_str()), (ConnType::WebDavs, "cloud.example.de", "/remote.php/dav/files/anna/", "anna", "gespeichert"));
        e.host = "https://anna:neu@h/x/".into();
        assert!(super::split_url_into(&mut e));
        assert_eq!((e.user.as_str(), e.pass.as_str()), ("anna", "neu"));
        e.host = "nas.local".into();
        assert!(!super::split_url_into(&mut e), "ohne :// bleibt alles");
    }

    #[test]
    fn status_window_text_has_one_line_per_entry() {
        let l = |text: &str, link: bool| LogLine { kind: LogKind::Info, text: text.into(), bold: false, link, plain: false, right: false };
        let lines = [l("Fileject 0.2.12 (Rust)", false), l("Datenordner  D:\\Daten", true), l("[R] 220 Welcome", false)];
        assert_eq!(super::log_text(&lines), "Fileject 0.2.12 (Rust)\nDatenordner D:\\Daten\n[R] 220 Welcome");
    }

    #[test]
    fn right_click_on_open_menu_reopens_it_at_the_new_spot() {
        // Rechtsklick bei offenem Menü schloss es nur: egui schließt das Popup auf jeden Klick,
        // der begann, während es offen war, auch wenn es im selben Bild neu geöffnet wird.
        let ctx = egui::Context::default();
        let id = egui::Id::new(("ctxmenu", 2u8));
        let at = pos2(200.0, 300.0);
        let input = |pressed: Option<bool>| egui::RawInput {
            events: match pressed {
                Some(down) => vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: down, modifiers: Default::default() },
                ],
                None => vec![],
            },
            ..Default::default()
        };
        let frames = [None, None, Some(true), Some(false), None, None];
        for (n, f) in frames.into_iter().enumerate() {
            let mut out = ctx.run_ui(input(f), |ui| {
                if n == 0 || n == 3 {
                    open_context_menu(ui.ctx(), id);
                }
                if menu_is_open(ui.ctx(), id) {
                    menu_popup(ui.ctx(), id, ui.layer_id()).show(|ui| ui.label("x"));
                }
            });
            out.textures_delta.clear();
        }
        assert!(egui::Popup::is_id_open(&ctx, id), "Menü wieder offen");
        assert_eq!(ctx.data(|d| d.get_temp::<egui::Pos2>(id)), Some(at), "an der neuen Stelle");
    }

    fn entry(name: &str, size: u64, dir: bool) -> FileEntry {
        FileEntry { name: name.into(), size, is_dir: dir, ..FileEntry::default() }
    }

    #[test]
    fn dropping_on_a_folder_in_the_same_list_moves_there() {
        let row = |p: &Pane, name: &str| 1 + p.entries.iter().position(|e| e.name == name).unwrap();
        let mut p = Pane::new(0, false);
        p.path = r"C:\Daten".into();
        p.set_entries(vec![entry("archiv", 0, true), entry("alt", 0, true), entry("a.txt", 2, false)], false);
        p.sel = [row(&p, "a.txt"), row(&p, "alt")].into_iter().collect();
        assert_eq!(p.drop_move_target(row(&p, "archiv")).as_deref(), Some("archiv"));
        assert_eq!(p.drop_move_target(row(&p, "alt")), None, "nicht in sich selbst");
        assert_eq!(p.drop_move_target(row(&p, "a.txt")), None, "auf eine Datei nicht");
        assert_eq!(p.drop_move_target(0).as_deref(), Some(r"C:\"), "Übergeordnetes Verzeichnis");
        assert_eq!(p.drop_move_target(99), None);
        p.path = r"C:\".into();
        assert_eq!(p.drop_move_target(0), None, "über dem Laufwerk liegt nur Arbeitsplatz");
    }

    #[test]
    fn clipboard_text_lists_names_or_full_paths() {
        let mut p = Pane::new(0, false);
        p.path = r"C:\Daten".into();
        p.set_entries(vec![entry("b.txt", 1, false), entry("a.txt", 2, false)], false);
        p.sel = [1usize, 2].into_iter().collect();
        assert_eq!(p.clipboard_text(false), "a.txt\r\nb.txt");
        assert_eq!(p.clipboard_text(true), "C:\\Daten\\a.txt\r\nC:\\Daten\\b.txt");
        p.sel.clear();
        assert_eq!(p.clipboard_text(true), r"C:\Daten", "ohne Auswahl der Ordner selbst");
        let mut r = Pane::new(1, true);
        r.remote.as_mut().unwrap().status = RStatus::Connected;
        r.path = "/var/www".into();
        r.set_entries(vec![entry("index.php", 1, false)], false);
        r.sel = [1usize].into_iter().collect();
        assert_eq!(r.clipboard_text(true), "/var/www/index.php");
        r.path = "/".into();
        r.sel = [0usize].into_iter().collect();
        assert_eq!(r.clipboard_text(true), "/index.php");
    }

    #[test]
    fn set_sort_uses_the_given_direction() {
        let mut p = Pane::new(0, false);
        p.path = r"C:\Daten".into();
        p.set_entries(vec![entry("klein", 1, false), entry("gross", 9, false), entry("mittel", 5, false)], false);
        p.set_sort(1, false);
        let names: Vec<_> = p.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["gross", "mittel", "klein"]);
        p.set_sort(1, false);
        assert!(!p.sort_asc, "zweimal dieselbe Wahl kippt die Richtung nicht");
    }

    #[test]
    fn new_local_file_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("fileject-newfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        create_local_file(&dir, "neu.txt").expect("angelegt");
        assert_eq!(std::fs::metadata(dir.join("neu.txt")).unwrap().len(), 0);
        std::fs::write(dir.join("neu.txt"), "Inhalt").unwrap();
        assert!(create_local_file(&dir, "neu.txt").is_err(), "vorhandene Datei bleibt");
        assert_eq!(std::fs::read_to_string(dir.join("neu.txt")).unwrap(), "Inhalt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn site_commands_need_an_ftp_connection() {
        let mut p = Pane::new(1, true);
        assert!(!p.ftp_connected(), "nicht verbunden");
        p.remote.as_mut().unwrap().status = RStatus::Connected;
        p.remote.as_mut().unwrap().site.set_conn_type(crate::sites::ConnType::FtpAuthTls);
        assert!(p.ftp_connected());
        p.remote.as_mut().unwrap().site.set_conn_type(crate::sites::ConnType::Sftp);
        assert!(!p.ftp_connected(), "SFTP kennt kein SITE");
        assert!(!Pane::new(0, false).ftp_connected());
    }

    #[test]
    fn fxp_counts_for_both_servers() {
        // Bei FXP zählte nur die Quelle mit, und als "FXP Upload"; "FXP Herunterladen" blieb 0.
        assert_eq!(site_stat_keys(&QKind::Fxp), [(true, "StatFxpDown"), (false, "StatFxpUp")]);
        assert_eq!(site_stat_keys(&QKind::Download), [(true, "StatDown")]);
        assert_eq!(site_stat_keys(&QKind::Upload), [(false, "StatUp")]);
    }

    #[test]
    fn site_line_names_the_server() {
        let mut p = Pane::new(1, true);
        assert_eq!(p.site_line("PC1"), ("Not connected".to_string(), String::new()));
        let mut s = Site { groups: vec!["Kunden".into()], name: "Kunde A".into(), host: "ftp.kunde-a.example".into(), user: "kunde_a".into(), ..Site::default() };
        s.set_conn_type(crate::sites::ConnType::FtpAuthTls);
        s.port = 21;
        p.remote.as_mut().unwrap().site = s;
        p.remote.as_mut().unwrap().status = RStatus::Connecting;
        assert_eq!(p.site_line("PC1"), ("Kunden - Kunde A".to_string(), "Connecting...".to_string()));
        p.remote.as_mut().unwrap().status = RStatus::Connected;
        assert_eq!(p.site_line("PC1"), ("Kunden - Kunde A".to_string(), "kunde_a@ftp.kunde-a.example:21 (FTPES)".to_string()));
        let local = Pane::new(0, false);
        assert_eq!(local.site_line("PC1"), ("Local Browser".to_string(), "PC1".to_string()));
    }

    #[test]
    fn pane_toggles_between_local_and_remote() {
        let mut p = Pane::new(0, false);
        p.path = r"C:\Daten".into();
        p.widths = vec![448.0, 71.0, 125.0];
        p.to_remote();
        assert!(p.is_remote() && !p.connected());
        assert!(p.pinned_remote, "bewusst umgeschaltet: bleibt nach Trennen remote");
        assert_eq!(p.widths.len(), 6);
        assert!(p.path.is_empty() && p.entries.is_empty());
        p.to_local();
        assert!(!p.is_remote() && !p.pinned_remote);
        assert_eq!(p.path, r"C:\Daten", "vorheriger lokaler Ordner kommt zurück");
        assert_eq!(p.widths.len(), 3);
    }

    #[test]
    fn every_command_has_an_action() {
        assert!(matches!(cmd_action(Cmd::Putty, 1), Some(Action::Putty(1))));
        assert!(matches!(cmd_action(Cmd::Refresh, 0), Some(Action::Refresh(0))));
        assert!(matches!(cmd_action(Cmd::SyncBrowse, 0), Some(Action::ToggleSyncBrowse)));
        for i in COMMANDS {
            assert!(cmd_action(i.cmd, 0).is_some(), "{:?} ohne Aktion", i.cmd);
        }
    }
}

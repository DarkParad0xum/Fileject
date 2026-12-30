//! Dialogs: Site Manager, Quick Connect, Preferences, trust prompts, input boxes.

use crate::style::TaskIcon;
use crate::app::{Action, App};
use crate::files::{self, FileEntry};
use crate::i18n::{self, colon, tr, trd, trf};
use crate::iconui::{bt, mi, sub, Art};
use crate::remote::{Cmd, LogKind, TrustRequest};
use crate::sshkeys::{files::WinFs, known_hosts};
use crate::sites::{ConnType, Site, SiteStore};
use egui::{vec2, RichText};
use std::path::{Path, PathBuf};

pub enum InputKind {
    Rename(usize, String),
    /// Verschieben: Seite und Namen, eingegeben wird der Zielordner.
    Move(usize, Vec<String>),
    Mkdir(usize),
    NewFile(usize),
    Raw(usize),
    ManualGet(usize),
    Find(usize),
    Mask(usize),
    SpeedDown,
    SpeedUp,
    NewGroup,
    /// Warteschlange unter einem Namen im Ordner "Queue" ablegen.
    SaveQueue,
    /// Übertragen als / In Warteschlange als: Seite, nur einreihen, alter Name.
    TransferAs(usize, bool, String),
    /// In Warteschlange aufnehmen: Umbenennen (alter Name, Ordner?), Verschieben, CHMOD, Rohbefehl.
    QueueRename(usize, String, bool),
    QueueMove(usize, Vec<(String, bool)>),
    QueueChmod(usize, Vec<(String, bool)>),
    QueueRaw(usize),
}

#[derive(Clone, PartialEq)]
pub enum TreeSel {
    MyComputer,
    Quick,
    Root,
    Group(Vec<String>),
    Site(usize),
}

pub struct SiteMgr {
    pub target: Option<usize>,
    pub sel: TreeSel,
    pub edit: Site,
    pub dirty: bool,
    pub tab: usize,
    pub search: String,
    pub open: bool,
    /// Rückfrage "Ausgewählte Objekte löschen?" für diese Seite bzw. Gruppe.
    pub confirm_delete: Option<TreeSel>,
    /// Umbenennen läuft: was, und der neue Name.
    pub rename: Option<(TreeSel, String)>,
    /// Inhaltsgröße im letzten Bild, wird beim Schließen gemerkt.
    pub body: egui::Vec2,
    /// Breite der Eigenschaften rechts (Balken), 0 = noch aus den Einstellungen holen.
    pub props_w: f32,
    /// Eigene Skip-Liste der Seite wird gerade bearbeitet.
    pub skip_edit: Option<SkipDlg>,
    /// Schon mittig gesetzt (nur im ersten Bild nach dem Öffnen).
    pub placed: bool,
    /// Rückfrage "Änderungen speichern?" läuft, danach geht es hierhin.
    pub ask_save: Option<SiteNext>,
}

/// Wohin es nach der Rückfrage "Änderungen speichern?" geht.
pub enum SiteNext {
    Select(TreeSel),
    Close,
}

/// Was das Kontextmenü im Seitenbaum ausgelöst hat.
enum SiteCmd {
    Connect(usize),
    Copy(usize),
    Rename(TreeSel),
    Move(usize, Vec<String>),
    Url(usize, bool),
    Shortcut(usize),
    Delete(TreeSel),
}

pub struct Quick {
    pub target: Option<usize>,
    pub site: Site,
    pub url: String,
    pub open: bool,
}

pub struct Prefs {
    pub page: usize,
    pub draft: std::collections::HashMap<String, String>,
    pub loaded: bool,
    pub open: bool,
}

/// Optionen > Regeln für vorhandene Dateien: je Richtung eine Liste.
pub struct ExistsRules {
    pub all: crate::exists::AllRules,
    pub tab: usize,
    pub sel: Option<usize>,
    /// Unterdialog: Index (None = neu) und die Regel.
    pub edit: Option<(Option<usize>, crate::exists::Rule)>,
    pub loaded: bool,
    pub open: bool,
}

pub struct ChmodDlg {
    pub pane: usize,
    /// (Name, ist Ordner, ist Link)
    pub items: Vec<(String, bool, bool)>,
    /// Rechte für Dateien
    pub mode: u32,
    pub text: String,
    /// Rechte für Ordner
    pub dir_mode: u32,
    pub dir_text: String,
    pub recurse: bool,
    pub files: bool,
    pub dirs: bool,
    /// Rechte beim Öffnen, um "nur Besitzer geändert" zu erkennen
    pub mode0: u32,
    pub dir_mode0: u32,
    /// Besitzer und Gruppe (nur SFTP): Feld, Wert beim Öffnen, bekannte Namen mit Nummer
    pub sftp: bool,
    pub owner: String,
    pub owner0: String,
    pub group: String,
    pub group0: String,
    pub users: Vec<(String, u32)>,
    pub groups: Vec<(String, u32)>,
    /// Unbekannter Name beim letzten OK
    pub error: Option<String>,
    pub open: bool,
}

impl ChmodDlg {
    /// Vorgaben aus den markierten Einträgen; Namen und Nummern für Besitzer/Gruppe aus dem
    /// ganzen Ordner (`listing`), damit auch andere als die der Auswahl wählbar sind.
    pub fn new(pane: usize, sel: &[crate::files::FileEntry], listing: &[crate::files::FileEntry], sftp: bool, mode: u32, dir_mode: u32) -> ChmodDlg {
        let same = |f: fn(&crate::files::FileEntry) -> &String| match sel.first() {
            Some(a) if sel.iter().all(|e| f(e) == f(a)) => f(a).clone(),
            _ => String::new(),
        };
        let known = |pick: fn(&crate::files::FileEntry) -> Option<(String, u32)>| {
            let mut v: Vec<(String, u32)> = listing.iter().chain(sel).filter_map(pick).collect();
            v.sort();
            v.dedup();
            v
        };
        let (owner, group) = if sftp { (same(|e| &e.owner), same(|e| &e.group)) } else { (String::new(), String::new()) };
        ChmodDlg {
            pane,
            items: sel.iter().filter(|e| !e.is_drive).map(|e| (e.name.clone(), e.is_dir, e.is_link)).collect(),
            mode,
            text: format!("{mode:04o}"),
            dir_mode,
            dir_text: format!("{dir_mode:04o}"),
            recurse: false,
            files: true,
            dirs: true,
            mode0: mode,
            dir_mode0: dir_mode,
            sftp,
            owner0: owner.clone(),
            owner,
            group0: group.clone(),
            group,
            users: known(|e| e.uid.map(|u| (e.owner.clone(), u))),
            groups: known(|e| e.gid.map(|g| (e.group.clone(), g))),
            error: None,
            open: true,
        }
    }
}

pub enum Dialog {
    Chmod(Box<ChmodDlg>),
    SiteManager(Box<SiteMgr>),
    Quick(Box<Quick>),
    Prefs(Box<Prefs>),
    ExistsRules(Box<ExistsRules>),
    AskRestore,
    Confirm { text: String, then: Box<Action> },
    /// Ansicht > Aktive Bearbeitungen.
    ActiveEdits,
    /// Einstellungen > Anzeigen und Bearbeiten > Dateizuordnungen.
    Assoc(Box<AssocDlg>),
    /// Werkzeuge > Verwendeten Serverspeicherplatz berechnen.
    Space(Box<SpaceDlg>),
    /// Werkzeuge > Serverdateisuche.
    Find(Box<FindDlg>),
    /// Werkzeuge > Text-Editor.
    Editor(Box<crate::editor::TextEditor>),
    /// Optionen > Filter.
    Filter(Box<FilterDlg>),
    /// Befehle > Befehle bearbeiten.
    Cmds(Box<CmdsDlg>),
    /// Werkzeuge > Selektive Übertragung bearbeiten.
    SelTrans(Box<SelDlg>),
    /// Optionen > SSH-Schlüsselverwaltung.
    Keys(Box<crate::sshview::SshView>),
    /// Rückfrage beim Übertragen: Datei existiert.
    Exists(Box<ExistsDlg>),
    /// Abfragen der PuTTY-Befehlszeile (!?Frage?Vorgabe!).
    PuttyPrompt { pane: usize, asks: Vec<(String, String)>, values: Vec<String> },
    /// Sicherheit: 0 entsperren, 1 festlegen, 2 ändern, 3 entfernen.
    SitePass { mode: u8, p1: String, p2: String, error: String },
    /// Warteschlange > Planen um.
    SchedAt(Box<SchedDlg>),
    /// Werkzeuge > Zeitplan.
    Tasks(Box<TasksDlg>),
    /// Eingabe für einen eigenen Befehl mit %p.
    CmdPrompt { pane: usize, cmd: crate::commands::CmdRef, title: String, captions: Vec<String>, values: Vec<String> },
    /// Text zum Lesen mit OK (Login-Meldungen).
    Message { title: String, text: String },
    /// Rückfrage, die nach Ablauf von selbst `then` ausführt (Warteschlangenende).
    Countdown { text: String, until: std::time::Instant, then: Box<Action> },
    Input { kind: InputKind, value: String, open: bool },
    ConfirmDelete { pane: usize, entries: Vec<FileEntry> },
    Trust { req: TrustRequest, pane: usize, site: Site },
    About,
    /// Hilfe > Kurzanleitung (F1)
    Guide,
    /// Hilfe > Nach Updates suchen (liveupdate.rs)
    LiveUpdate(Box<crate::liveupdate::Dlg>),
    ImportSites,
    ExportSites,
    RestoreQueue,
    LoadQueue,
    SaveQueue,
    QueueInfo,
    Backup,
    FindNext(usize),
    SavePath(bool),
    Bookmarks(usize),
    /// Synchrones Browsen: Gegenordner fehlt lokal.
    SyncMissing { pane: usize, path: String },
    /// Aktuelle Seite in die Seitenverwaltung: Gruppe und Name wählen.
    SiteSel(Box<SiteSelDlg>),
    /// Benutzer und Passwort vor dem Verbinden.
    Login(Box<LoginDlg>),
    /// Ordner einer Sicherung wählen, dann RestoreConfig.
    RestorePick,
    /// Konfiguration wiederherstellen.
    RestoreConfig(Box<RstDlg>),
    /// Lesezeichen hinzufügen oder bearbeiten.
    AddBookmark(Box<BmDlg>),
    /// Werkzeuge > Selektive Übertragung > Skip-Liste (global).
    SkipList(Box<SkipDlg>),
}

/// Gefundene Teile einer Sicherung (Index in backup::ITEMS) und welche gewählt sind.
pub struct RstDlg {
    pub src: PathBuf,
    pub avail: Vec<usize>,
    pub on: Vec<bool>,
}

/// Seite, Zielgruppe (leer = oberste Ebene) und Name.
pub struct SiteSelDlg {
    pub site: Site,
    pub group: Vec<String>,
    pub name: String,
}

/// Anmeldung vor dem Verbinden: Seite und die Eingaben.
pub struct LoginDlg {
    pub pane: usize,
    pub site: Site,
    pub user: String,
    pub pass: String,
    pub remember: bool,
}

/// Ein Lesezeichen im Bearbeiten; `edit` = (global, Index) beim Ändern eines vorhandenen.
pub struct BmDlg {
    pub pane: usize,
    pub b: crate::bookmarks::Bookmark,
    pub global: bool,
    pub edit: Option<(bool, usize)>,
}

/// Skip-Liste bearbeiten; `enabled` nur bei der globalen Liste.
#[derive(Default)]
pub struct SkipDlg {
    pub rules: Vec<crate::skip::SkipRule>,
    pub enabled: Option<bool>,
    pub sel: Option<usize>,
    pub edit: Option<(usize, String)>,
}

impl Dialog {
    pub fn site_sel(site: Site) -> Dialog {
        let name = if site.name.is_empty() { site.host.clone() } else { site.name.clone() };
        Dialog::SiteSel(Box::new(SiteSelDlg { group: site.groups.clone(), name, site }))
    }
    pub fn input(kind: InputKind, value: &str) -> Dialog {
        Dialog::Input { kind, value: value.to_string(), open: true }
    }
    pub fn site_manager(prefill: Option<Site>) -> Dialog {
        let mut m = SiteMgr { target: None, sel: TreeSel::Root, edit: Site::default(), dirty: false, tab: 0, search: String::new(), open: true, confirm_delete: None, rename: None, body: SITE_BODY, props_w: 0.0, skip_edit: None, placed: false, ask_save: None };
        if let Some(mut s) = prefill {
            s.name = if s.name.is_empty() { s.host.clone() } else { s.name.clone() };
            m.edit = s;
            m.sel = TreeSel::Site(usize::MAX);
            m.dirty = true;
        }
        Dialog::SiteManager(Box::new(m))
    }
    pub fn site_manager_for(pane: usize) -> Dialog {
        let mut d = Dialog::site_manager(None);
        if let Dialog::SiteManager(m) = &mut d {
            m.target = Some(pane);
        }
        d
    }
    pub fn quick() -> Dialog {
        Dialog::Quick(Box::new(Quick { target: None, site: Site { login_type: 1, ..Site::default() }, url: String::new(), open: true }))
    }
    pub fn quick_for(pane: usize) -> Dialog {
        let mut d = Dialog::quick();
        if let Dialog::Quick(q) = &mut d {
            q.target = Some(pane);
        }
        d
    }
    pub fn prefs() -> Dialog {
        Dialog::Prefs(Box::new(Prefs { page: 0, draft: Default::default(), loaded: false, open: true }))
    }
    pub fn exists_rules() -> Dialog {
        Dialog::ExistsRules(Box::new(ExistsRules { all: Default::default(), tab: 0, sel: None, edit: None, loaded: false, open: true }))
    }
}

/// Which pane a connection goes to when none was chosen: the right pane while it is
/// free, else a local left pane (that gives two servers for FXP), else the active pane.
fn default_target(app: &App) -> usize {
    if !app.panes[1].connected() && app.panes[1].is_remote() {
        1
    } else if !app.panes[0].is_remote() {
        0
    } else {
        app.active
    }
}

/// Befehle in der Kurzanleitung, mit der Belegung aus den Einstellungen. Ohne Kürzel fehlt die Zeile.
const GUIDE_KEYS: [crate::keys::Cmd; 16] = {
    use crate::keys::Cmd as K;
    [
        K::SiteManager, K::QuickConnect, K::Disconnect, K::Transfer, K::QueueSelected, K::QueueStart, K::Edit, K::Rename,
        K::Delete, K::MakeFolder, K::Refresh, K::Chmod, K::Putty, K::CompareFolders, K::Preferences, K::Help,
    ]
};

/// Hilfe > Kurzanleitung. Rückgabe: bleibt offen?
fn guide(app: &App, ctx: &egui::Context) -> bool {
    let mut open = true;
    let title = tr("Quick guide");
    let bold = |t: &str| RichText::new(t).family(egui::FontFamily::Name("bold".into()));
    let sections = [
        (tr("Connect"), tr("Save your servers in the Site Manager and connect from there. Quick Connect is for a one-time connection. Sites from FileZilla can be taken over with Sites > Import Sites.")),
        (tr("Transfer files"), tr("Double-click a file or drag it to the other side to transfer it. Dragging also works from and to Windows Explorer. To send several files together, put them in the queue first and then start it.")),
        (tr("Edit files on the server"), tr("Edit opens a file from the server. Every time you save it, it is uploaded again.")),
        (tr("SSH keys"), tr("For SFTP, enter a key file in the Site Manager. Without a key file and password, Fileject asks Pageant. Keys are created and managed under Options > SSH Key Management.")),
        (tr("Protect passwords"), tr("Security > Set Site Manager Password protects the saved sites with a password.")),
    ];
    crate::style::dialog_window(&title).id(egui::Id::new("quick_guide")).resizable(false).show(ctx, |ui| {
        ui.set_width(crate::style::dialog_size(vec2(540.0, 0.0)).x);
        let (_, close) = crate::style::dialog_body(ui, Art::Help, &title, true, |ui| {
            crate::style::task_layout(ui, |ui| {
                let height = (ctx.content_rect().height() - 150.0).clamp(120.0, 520.0);
                egui::ScrollArea::vertical().id_salt("guide_text").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 16, top: 0, bottom: 0 }).show(ui, |ui| {
                        for (head, text) in &sections {
                            ui.label(bold(head));
                            ui.label(text);
                            ui.add_space(8.0);
                        }
                        ui.label(bold(&tr("Shortcuts")));
                        egui::Grid::new("guide_keys").num_columns(2).spacing(vec2(24.0, 3.0)).show(ui, |ui| {
                            for c in GUIDE_KEYS {
                                let key = app.keymap.label(c);
                                if !key.is_empty() {
                                    ui.label(key);
                                    ui.label(tr(crate::keys::info(c).label));
                                    ui.end_row();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(tr("The shortcuts can be changed under Options > Preferences > Interface > Shortcuts."));
                    });
                });
            }, |ui| {
                if ui.add_sized(vec2(96.0, 24.0), bt(Art::Exit, tr("Close"))).clicked() {
                    open = false;
                }
            });
        });
        if close {
            open = false;
        }
    });
    open
}

fn form_row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(format!("{label}:")).color(crate::style::pal().text));
    add(ui);
    ui.end_row();
}

pub fn show(app: &mut App, ctx: &egui::Context, actions: &mut Vec<Action>) {
    let mut dialogs = std::mem::take(&mut app.dialogs);
    let mut keep = Vec::new();
    // Escape schließt wie unter Windows nur den obersten Dialog, und nicht, solange darin
    // eine Auswahlliste oder ein Menü offen ist (dafür ist Escape dann gedacht).
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ctx) && !key_capture_active(ctx);
    let n = dialogs.len();
    for (k, d) in dialogs.drain(..).enumerate() {
        let top_esc = esc && k + 1 == n;
        if let Some(d) = show_one(app, ctx, d, actions) {
            if !(top_esc && closes_on_escape(&d)) {
                keep.push(d);
            }
        }
    }
    // Dialogs opened while showing these come after them.
    keep.append(&mut app.dialogs);
    app.dialogs = keep;
}

/// Fenster-Dialoge, die Escape nicht selbst behandeln (die Modals und die Seitenverwaltung
/// tun es, mit eigener Logik für Rückfragen).
fn closes_on_escape(d: &Dialog) -> bool {
    matches!(
        d,
        Dialog::Quick(_) | Dialog::Prefs(_) | Dialog::ExistsRules(_) | Dialog::About | Dialog::Guide | Dialog::QueueInfo | Dialog::Bookmarks(_)
    ) || matches!(d, Dialog::Keys(v) if v.idle())
}

fn show_one(app: &mut App, ctx: &egui::Context, d: Dialog, actions: &mut Vec<Action>) -> Option<Dialog> {
    match d {
        Dialog::Chmod(mut c) => {
            chmod_dialog(app, ctx, &mut c);
            c.open.then_some(Dialog::Chmod(c))
        }
        Dialog::SiteManager(mut m) => {
            // gesperrte Seiten: erst das Kennwort
            if app.sites_locked.is_some() {
                return Some(Dialog::SitePass { mode: 0, p1: String::new(), p2: String::new(), error: String::new() });
            }
            site_manager(app, ctx, &mut m, actions);
            m.open.then_some(Dialog::SiteManager(m))
        }
        Dialog::Quick(mut q) => {
            quick_connect(app, ctx, &mut q, actions);
            q.open.then_some(Dialog::Quick(q))
        }
        Dialog::Prefs(mut p) => {
            if !p.loaded {
                load_prefs(app, &mut p);
            }
            prefs(app, ctx, &mut p, actions);
            p.open.then_some(Dialog::Prefs(p))
        }
        Dialog::ExistsRules(mut e) => {
            exists_rules(app, ctx, &mut e);
            e.open.then_some(Dialog::ExistsRules(e))
        }
        Dialog::SkipList(mut s) => match skip_modal(ctx, "skip_global", &mut s) {
            Some(true) => {
                let ini = &mut app.settings.ini;
                ini.set("SkipList", "Entries", crate::skip::encode_list(&s.rules));
                ini.set("SkipList", "Enabled", if s.enabled == Some(true) { "1" } else { "0" });
                app.settings.save();
                None
            }
            Some(false) => None,
            None => Some(Dialog::SkipList(s)),
        },
        Dialog::Confirm { text, then } => {
            // erste Zeile als Frage, weitere als Einzelheiten
            let mut lines = text.lines();
            let main = lines.next().unwrap_or_default().to_string();
            let details: Vec<String> = lines.map(str::to_string).collect();
            let result = crate::style::task_dialog(ctx, "confirm", "Fileject", TaskIcon::Question, &main, &details, &[tr("&Yes"), tr("&No")], 1).map(|k| k == 0);
            match result {
                Some(true) => {
                    actions.push(*then);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::Confirm { text, then }),
            }
        }
        Dialog::Countdown { text, until, then } => {
            let left = crate::app::countdown_left(until, std::time::Instant::now());
            let result = if left == 0 {
                Some(true)
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                crate::style::task_dialog(ctx, "countdown", "Fileject", TaskIcon::Info, &text, &[format!("{left} {}", tr("seconds"))], &[tr("Now"), tr("&Cancel")], 1).map(|k| k == 0)
            };
            match result {
                Some(true) => {
                    actions.push(*then);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::Countdown { text, until, then }),
            }
        }
        Dialog::AskRestore => {
            let k = crate::style::task_dialog(ctx, "ask_restore", &tr("Restore Queue"), TaskIcon::Question, &(tr("Restore Queue") + "?"), &[], &[tr("&Yes"), tr("&No"), tr("Delete")], 1);
            let delete = k == Some(2);
            let result = match k {
                Some(0) => Some(true),
                Some(1) => Some(false),
                _ => None,
            };
            if delete {
                // Einstellungen > Bestätigungen > "Warteschlangendatei beim Wiederherstellen löschen"
                if app.opt("confirm/RestoreDelete", true) {
                    return Some(Dialog::Confirm { text: tr("Delete the restore queue file?"), then: Box::new(Action::DeleteRestoreFile) });
                }
                let _ = std::fs::remove_file(app.paths.file(crate::edition::QUEUE_RESTORE));
                return None;
            }
            match result {
                Some(true) => {
                    let p = app.paths.file(crate::edition::QUEUE_RESTORE);
                    app.load_queue(&p);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::AskRestore),
            }
        }
        Dialog::Input { kind, mut value, mut open } => {
            let mut ok = false;
            let title = input_title(&kind);
            crate::style::modal(egui::Id::new("input")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
              let (_, close) = crate::style::dialog_body(ui, input_art(&kind), &title, true, |ui| {
                // weißer Kopf mit Symbol, Frage, Erklärung und Eingabe
                let pal = crate::style::pal();
                let mut f = crate::style::Form::new(ui, 420.0, 186.0);
                let panel = f.rect(0.0, 0.0, 420.0, 137.0);
                f.ui.painter().rect_filled(panel, 0.0, pal.surface);
                f.ui.painter().hline(panel.x_range(), panel.bottom(), egui::Stroke::new(1.0, pal.line));
                if crate::style::modern() {
                    crate::iconui::paint(f.ui.painter(), f.rect(16.0, 16.0, 32.0, 32.0), input_art(&kind), true);
                } else {
                    crate::style::task_icon(f.ui.painter(), f.rect(16.0, 16.0, 32.0, 32.0), crate::style::TaskIcon::Question);
                }
                f.ui.painter().text(f.o + vec2(80.0, 21.0), egui::Align2::LEFT_TOP, &title, egui::FontId::proportional(15.0), pal.heading);
                f.note(80.0, 55.0, 329.0, &input_prompt(&kind));
                let r = f.place(f.rect(80.0, 85.0, 329.0, 22.0), |ui| ui.add(egui::TextEdit::singleline(&mut value).id_salt(("te", 190)).frame(crate::style::field_frame()).desired_width(319.0)));
                // Enter erst prüfen: das Zurückholen des Fokus darunter löscht sonst lost_focus.
                if r.lost_focus() && f.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    ok = true;
                } else if !r.has_focus() && f.ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if f.button_sized(246.0, 150.0, 75.0, 27.0, Art::Check, &tr("OK"), true) {
                    ok = true;
                }
                if f.button_sized(336.0, 150.0, 75.0, 27.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    open = false;
                }
              });
              if close {
                  open = false;
              }
            });
            if ok {
                apply_input(app, kind, value, actions);
                return None;
            }
            open.then_some(Dialog::Input { kind, value, open })
        }
        Dialog::ConfirmDelete { pane, entries } => {
            // Titel: Programm und Server
            let title = match app.panes[pane].remote.as_ref() {
                Some(r) => format!("Fileject: {}", r.site.host),
                None => "Fileject".to_string(),
            };
            let mut names: Vec<String> = entries.iter().take(8).map(|e| e.name.clone()).collect();
            if entries.len() > 8 {
                names.push(format!("... (+{})", entries.len() - 8));
            }
            let result = crate::style::task_dialog(ctx, "confirm_delete", &title, TaskIcon::Question, &tr("Delete the selection?"), &names, &[tr("&Yes"), tr("&No")], 1).map(|k| k == 0);
            match result {
                Some(true) => {
                    delete_entries(app, pane, entries);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::ConfirmDelete { pane, entries }),
            }
        }
        Dialog::Trust { req, pane, site } => {
            let mut result = None;
            let ssh = req.host_key.is_some();
            let title = if ssh { tr("SSH Host Key") } else { tr("Certificate") };
            // für diesen Host war schon ein anderer Schlüssel angenommen
            let known = req.host_key.as_ref().map(|k| known_hosts::check(&known_hosts::read(&WinFs, &app.paths.known_hosts()).unwrap_or_default(), k));
            let changed = known == Some(known_hosts::Verdict::Changed) || crate::data::key_changed(&app.paths, &req.host, &req.fingerprint);
            crate::style::modal(egui::Id::new("trust")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
              let (_, close) = crate::style::dialog_body(ui, Art::Certificate, &title, true, |ui| {
                // Reiter Allgemein, weiß gerahmte Angaben, drei Knöpfe unten
                let pal = crate::style::pal();
                let mut f = crate::style::Form::new(ui, 480.0, 439.0);
                let mut tab = 0usize;
                let (px, py) = f.tabs(8.0, 12.0, 465.0, 382.0, &[tr("General")], &mut tab);
                let mut g = f.at(px - 4.0, py - 4.0);
                let frame = g.rect(8.0, 11.0, 439.0, 332.0);
                g.ui.painter().rect(frame, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                crate::style::task_icon(g.ui.painter(), g.rect(17.0, 18.0, 32.0, 32.0), crate::style::TaskIcon::Warning);
                let head = match (changed, ssh) {
                    (true, true) => tr("The host key has changed!"),
                    (true, false) => tr("The certificate has changed!"),
                    (false, true) => tr("Unknown host key"),
                    (false, false) => tr("The certificate could not be verified"),
                };
                g.ui.painter().text(g.o + vec2(58.0, 26.0), egui::Align2::LEFT_TOP, &head, egui::FontId::new(13.0, egui::FontFamily::Name("bold".into())), if changed { pal.danger } else { pal.text });
                let explain = if changed {
                    tr("A different key was accepted for this server before. This can be maintenance on the server or someone intercepting the connection. Only continue if you know why it changed.")
                } else if ssh {
                    tr("The server's host key is not known yet. Only accept it if the fingerprint matches.")
                } else {
                    tr("The server's certificate could not be verified. Only accept it if the fingerprint matches.")
                };
                g.note(19.0, 64.0, 413.0, &explain);
                let line = |g: &mut crate::style::Form, y: f32| {
                    let r = g.rect(17.0, y, 417.0, 1.0);
                    g.ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, pal.line));
                };
                line(&mut g, 130.0);
                let kind = if ssh { tr("SSH host key") } else { tr("SSL certificate") };
                for (k, (label, value)) in [(colon("Server"), req.host.clone()), (colon("Type"), kind), (colon("Reason"), req.reason.clone())].iter().enumerate() {
                    let y = 136.0 + 20.0 * k as f32;
                    g.label_right(100.0, y, label);
                    g.text(112.0, y, 320.0, value);
                }
                line(&mut g, 200.0);
                g.label_right(100.0, 208.0, &(colon("Fingerprint")));
                let fp = g.ui.painter().layout(req.fingerprint.clone(), egui::FontId::monospace(11.5), pal.active_text, 320.0);
                g.ui.painter().galley(g.o + vec2(112.0, 208.0), fp, pal.active_text);
                if f.button(74.0, 407.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                    result = Some(0);
                }
                if f.button_sized(157.0, 407.0, 145.0, 25.0, Art::Check, &tr("Accept once"), true) {
                    result = Some(1);
                }
                if f.button_sized(310.0, 407.0, 145.0, 25.0, Art::Shield, &tr("Always accept"), true) {
                    result = Some(2);
                }
              });
              if close {
                  result = Some(0);
              }
            });
            match result {
                Some(0) => None,
                Some(n) => {
                    // Hostschlüssel nach `known_hosts`, Zertifikate als Fingerabdruck nach trusted.json
                    let mut once = n != 2;
                    if let (false, Some(k)) = (once, &req.host_key) {
                        match known_hosts::learn(&WinFs, &app.paths.known_hosts(), k) {
                            Ok(()) => crate::data::forget_ssh(&app.paths, &mut app.trusted, &k.host, &k.sha256),
                            Err(e) => {
                                app.log(LogKind::Error, e);
                                once = true;
                            }
                        }
                    } else if !once {
                        if !app.trusted.contains(&req.fingerprint) {
                            app.trusted.push(req.fingerprint.clone());
                        }
                        app.save_trusted();
                        crate::data::note_trusted_host(&app.paths, &req.fingerprint, &req.host, "SSL");
                    }
                    if once {
                        // "Einmal annehmen": nur dieser Host, nur bis zum Programmende
                        app.trusted_once.push((req.host.clone(), req.fingerprint.clone()));
                    }
                    actions.push(Action::Connect(pane, site));
                    None
                }
                None => Some(Dialog::Trust { req, pane, site }),
            }
        }
        Dialog::LiveUpdate(mut d) => {
            let (open, restart) = crate::liveupdate::show(ctx, &mut d);
            if restart {
                actions.push(Action::UpdateFinish);
            }
            open.then_some(Dialog::LiveUpdate(d))
        }
        Dialog::About => {
            let mut open = true;
            let yes = if app.paths.portable { tr("&Yes") } else { tr("&No") }.replace('&', "");
            let language = format!("{} {}", colon("Language"), i18n::display_name(&i18n::current_name()));
            let folder = app.paths.data_dir.display().to_string();
            let facts = frameject::about::Facts {
                name: "Fileject".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                built: env!("FILEJECT_BUILD_DATE").into(),
                lines: vec!["FTP, FTPS, SFTP, WebDAV, FXP".into()],
                details: vec![format!("{} {folder}", colon("Data Folder")), format!("Portable: {yes}"), language.clone(), format!("Windows: {}", std::env::var("OS").unwrap_or_default()), "rustls 0.23, russh 0.65, russh-sftp".into()],
                licenses: format!("{}{}", crate::edition::LICENSE, include_str!("../assets/LICENSES.txt")),
                ..Default::default()
            };
            app.about.show(ctx, &mut open, &facts, |ui| {
                ui.label(tr("Data Folder"));
                ui.add(egui::Label::new(RichText::new(&folder).color(crate::style::pal().accent)).truncate()).on_hover_text(&folder);
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Portable: {yes}  \u{00b7}  {language}")).weak());
            });
            open.then_some(Dialog::About)
        }
        Dialog::Guide => guide(app, ctx).then_some(Dialog::Guide),
        Dialog::ImportSites => {
            let start = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("FileZilla"));
            let mut dlg = rfd::FileDialog::new()
                .add_filter("FileZilla / Fileject", &["xml", "json"])
                .add_filter("FileZilla sitemanager.xml", &["xml"])
                .add_filter("Fileject sites.json", &["json"]);
            if let Some(s) = start.filter(|s| s.exists()) {
                dlg = dlg.set_directory(s);
            }
            if let Some(f) = dlg.pick_file() {
                let xml = f.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml"));
                let other = if xml { SiteStore::from_filezilla(&std::fs::read_to_string(&f).unwrap_or_default()) } else { SiteStore::load_json(&f).unwrap_or_default() };
                let n = other.sites.len();
                for g in other.groups {
                    if !app.sites.groups.contains(&g) {
                        app.sites.groups.push(g);
                    }
                }
                for s in other.sites {
                    if !app.sites.sites.iter().any(|x| x.groups == s.groups && x.name == s.name) {
                        app.sites.sites.push(s);
                    }
                }
                app.save_sites();
                app.log(LogKind::Success, format!("{} {} ({})", colon("&Import Sites"), n, f.display()));
            }
            None
        }
        Dialog::ExportSites => {
            let dlg = rfd::FileDialog::new().add_filter("Fileject sites.json", &["json"]).set_file_name("sites.json");
            if let Some(f) = dlg.save_file() {
                app.sites.save_json(&f);
                let n = app.sites.sites.len();
                if f.exists() {
                    app.log(LogKind::Success, format!("{} ({})", trf("Exported %s sites.", &[&n.to_string()]), f.display()));
                } else {
                    app.log(LogKind::Error, format!("{} {}", colon("&Export"), f.display()));
                }
            }
            None
        }
        Dialog::RestoreQueue => {
            let p = app.paths.file(crate::edition::QUEUE_RESTORE);
            app.load_queue(&p);
            let _ = std::fs::remove_file(p);
            None
        }
        Dialog::LoadQueue => {
            let mut open = true;
            let title = tr("Load Queue");
            let dir = crate::queuefiles::dir(&app.paths.data_dir);
            let date_id = egui::Id::new("queue_by_date");
            let sel_id = egui::Id::new("queue_sel");
            let mut by_date: bool = ctx.data(|d| d.get_temp(date_id)).unwrap_or(false);
            let files = crate::queuefiles::list(&dir, by_date);
            let mut sel: std::collections::BTreeSet<usize> = ctx.data(|d| d.get_temp(sel_id)).unwrap_or_default();
            sel.retain(|&k| k < files.len());
            // Vorschau des zuletzt gewählten Eintrags
            let shown = sel.iter().next_back().copied();
            let prev = shown.and_then(|k| std::fs::read_to_string(&files[k].1).ok()).map(|t| crate::queuefiles::preview(&t)).unwrap_or_default();
            let (mut load, mut del) = (Vec::<usize>::new(), Vec::<usize>::new());
            crate::style::dialog_window(&title).resizable(false).show(ctx, |ui| {
              let (_, c) = crate::style::dialog_body(ui, Art::Open, &title, true, |ui| {
                // links Auswahl mit Sortierung, rechts Vorschau, Knöpfe unten
                let pal = crate::style::pal();
                let mut f = crate::style::Form::new(ui, 605.0, 292.0);
                plain_head(&mut f, 10.0, 10.0, 235.0, &tr("Select Queue"));
                let lb = f.rect(10.0, 32.0, 235.0, 183.0);
                f.ui.painter().rect(lb, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let font = egui::FontId::proportional(12.0);
                {
                    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(lb.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    egui::ScrollArea::vertical().id_salt("queue_files").auto_shrink([false, false]).show(&mut child, |ui| {
                        for (k, (name, _)) in files.iter().enumerate() {
                            let (rr, resp) = ui.allocate_exact_size(vec2(lb.width() - 2.0, 17.0), egui::Sense::click());
                            if sel.contains(&k) {
                                ui.painter().rect(rr, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                            }
                            ui.painter().with_clip_rect(rr).text(rr.left_center() + vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, name, font.clone(), pal.text);
                            if resp.clicked() {
                                if ui.input(|i| i.modifiers.command) {
                                    if !sel.remove(&k) {
                                        sel.insert(k);
                                    }
                                } else {
                                    sel = [k].into();
                                }
                            }
                            if resp.double_clicked() {
                                load = vec![k];
                            }
                        }
                    });
                }
                let ftr = f.rect(10.0, 215.0, 235.0, 30.0);
                f.ui.painter().rect(ftr, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let sort = tr("Sort by:");
                f.label(18.0, 223.0, &sort);
                // Hinter der Beschriftung anfangen, die je Sprache verschieden lang ist
                let lw = f.ui.painter().layout_no_wrap(sort, egui::FontId::proportional(12.0), pal.text).size().x;
                let x1 = (18.0 + lw + 8.0).max(60.0);
                if f.radio(x1, 222.0, 80.0, &tr("Name"), !by_date) {
                    by_date = false;
                    sel.clear();
                }
                if f.radio(x1 + 80.0, 222.0, 70.0, &tr("Date"), by_date) {
                    by_date = true;
                    sel.clear();
                }
                plain_head(&mut f, 255.0, 10.0, 340.0, &tr("Preview"));
                let pv = f.rect(255.0, 32.0, 340.0, 213.0);
                f.ui.painter().rect(pv, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let cols = [(tr("Name"), 140.0), (tr("Target"), 200.0)];
                let xs = [pv.left(), pv.left() + cols[0].1];
                for (k, (t, _)) in cols.iter().enumerate() {
                    f.ui.painter().text(egui::pos2(xs[k] + 6.0, pv.top() + 10.0), egui::Align2::LEFT_CENTER, t, font.clone(), pal.text);
                    if k > 0 {
                        f.ui.painter().vline(xs[k], pv.top() + 3.0..=pv.top() + 17.0, egui::Stroke::new(1.0, pal.grid));
                    }
                }
                let body = egui::Rect::from_min_max(pv.min + vec2(1.0, 20.0), pv.max - vec2(1.0, 1.0));
                {
                    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
                    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    egui::ScrollArea::vertical().id_salt(("queue_preview", shown)).auto_shrink([false, false]).show(&mut child, |ui| {
                        for (name, dst) in &prev {
                            let (rr, _) = ui.allocate_exact_size(vec2(body.width(), 17.0), egui::Sense::hover());
                            for (c, v) in [name, dst].iter().enumerate() {
                                let clip = egui::Rect::from_min_max(egui::pos2(xs[c], rr.top()), egui::pos2(xs[c] + cols[c].1 - 4.0, rr.bottom())).intersect(body);
                                ui.painter().with_clip_rect(clip).text(egui::pos2(xs[c] + 6.0, rr.center().y), egui::Align2::LEFT_CENTER, v.as_str(), font.clone(), pal.text);
                            }
                        }
                    });
                }
                if f.button_sized(10.0, 255.0, 80.0, 28.0, Art::Open, &tr("&Load").replace('&', ""), !sel.is_empty()) {
                    load = sel.iter().copied().collect();
                }
                if f.button_sized(99.0, 255.0, 80.0, 28.0, Art::Delete, &tr("Delete"), !sel.is_empty()) {
                    del = sel.iter().copied().collect();
                }
                if f.button_sized(189.0, 255.0, 90.0, 28.0, Art::Trash, &tr("Delete All"), !files.is_empty()) {
                    del = (0..files.len()).collect();
                }
                if f.button_sized(519.0, 255.0, 75.0, 28.0, Art::Exit, &tr("&Close").replace('&', ""), true) {
                    open = false;
                }
              });
              if c {
                  open = false;
              }
            });
            if !del.is_empty() {
                let paths: Vec<PathBuf> = del.iter().map(|&k| files[k].1.clone()).collect();
                if let Err(e) = to_recycle_bin(&paths) {
                    app.log(LogKind::Error, format!("{} {e}", colon("Delete")));
                }
                sel.clear();
            }
            ctx.data_mut(|d| {
                d.insert_temp(date_id, by_date);
                d.insert_temp(sel_id, sel);
            });
            if !load.is_empty() {
                for k in load {
                    app.load_queue(&files[k].1.clone());
                }
                return None;
            }
            open.then_some(Dialog::LoadQueue)
        }
        Dialog::SaveQueue => Some(Dialog::input(InputKind::SaveQueue, "")),
        Dialog::Message { title, text } => {
            let mut open = true;
            crate::style::dialog_window(&title).id(egui::Id::new(("message", &title))).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Info, &title, true, |ui| {
                    ui.set_min_width(420.0);
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&text).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                    });
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized(vec2(84.0, 24.0), bt(Art::Check, tr("OK"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            open = false;
                        }
                    });
                });
                if c {
                    open = false;
                }
            });
            open.then_some(Dialog::Message { title, text })
        }
        Dialog::ActiveEdits => {
            let mut open = true;
            let title = tr("Active Edits");
            let sel_id = egui::Id::new("edits_sel");
            let filter_id = egui::Id::new("edits_filter");
            let mut sel: Option<String> = ctx.data(|d| d.get_temp(sel_id)).flatten();
            let mut filter: String = ctx.data(|d| d.get_temp(filter_id)).unwrap_or_default();
            let frame = vec2(2.0, 2.0);
            crate::style::dialog_window(&title)
                .id(egui::Id::new("active_edits"))
                .resizable(true)
                .min_size(crate::style::dialog_size(vec2(296.0, 192.0)) + frame)
                .default_size(crate::style::dialog_size(vec2(360.0, 230.0)) + frame)
                .show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Edit, &title, true, |ui| {
                    // Liste, darunter zwei Knöpfe und ein Filter
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let pal = crate::style::pal();
                    let w = ui.available_width();
                    let list_h = (ui.available_height() - 32.0).max(60.0);
                    let (lb, _) = ui.allocate_exact_size(vec2(w, list_h), egui::Sense::hover());
                    ui.painter().rect(lb, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    let f = filter.to_lowercase();
                    let shown: Vec<&crate::app::RemoteEdit> = app.edits.iter().filter(|e| f.is_empty() || e.remote.to_lowercase().contains(&f)).collect();
                    if shown.is_empty() {
                        ui.painter().text(lb.center(), egui::Align2::CENTER_CENTER, tr("No files are being edited."), egui::FontId::proportional(12.0), pal.weak);
                    }
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(lb.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                    egui::ScrollArea::vertical().id_salt("edits_rows").auto_shrink([false, false]).show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        for e in &shown {
                            let (rr, resp) = ui.allocate_exact_size(vec2(lb.width() - 2.0, 34.0), egui::Sense::click());
                            let on = sel.as_deref() == Some(e.remote.as_str());
                            if on {
                                ui.painter().rect(rr, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                            }
                            crate::icons::file(ui.painter(), egui::Rect::from_min_size(rr.min + vec2(7.0, 8.0), vec2(14.0, 18.0)), egui::Color32::TRANSPARENT);
                            let name = e.remote.rsplit('/').next().unwrap_or(&e.remote);
                            let state = if e.job.is_some() { tr("Transferring") } else if e.downloaded { tr("Watching") } else { tr("Waiting") };
                            let p = ui.painter().with_clip_rect(rr.shrink2(vec2(4.0, 0.0)));
                            p.text(rr.min + vec2(28.0, 3.0), egui::Align2::LEFT_TOP, name, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
                            p.text(rr.min + vec2(28.0, 18.0), egui::Align2::LEFT_TOP, format!("{}  \u{00b7}  {}", e.site, state), egui::FontId::proportional(11.0), pal.weak);
                            if resp.clicked() || resp.secondary_clicked() {
                                sel = Some(e.remote.clone());
                            }
                            let resp = resp.on_hover_text(&e.remote);
                            let (pid, remote, site, ready) = (e.pane_id, e.remote.clone(), e.site.clone(), e.downloaded && e.job.is_none());
                            resp.context_menu(|ui| {
                                if ui.add_enabled(ready, mi(Art::Upload, tr("Upload"))).clicked() {
                                    actions.push(Action::EditUpload(pid, remote.clone()));
                                    ui.close();
                                }
                                if ui.add(mi(Art::Edit, tr("Edit"))).clicked() {
                                    actions.push(Action::EditReopen(format!("{site}\t{remote}")));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.add(mi(Art::Stop, tr("Stop editing"))).clicked() {
                                    actions.push(Action::EditStop(pid, remote.clone()));
                                    ui.close();
                                }
                            });
                        }
                    });
                    // Leiste unten: sb2 Hochladen, sb1 Beenden, tFilter
                    ui.add_space(4.0);
                    let cur = sel.as_ref().and_then(|r| app.edits.iter().find(|e| &e.remote == r));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let ready = cur.is_some_and(|e| e.downloaded && e.job.is_none());
                        if edit_bar_button(ui, true, &tr("Upload"), ready) {
                            if let Some(e) = cur {
                                actions.push(Action::EditUpload(e.pane_id, e.remote.clone()));
                            }
                        }
                        if tool_button(ui, Tool::Delete, &tr("Stop editing"), cur.is_some()) {
                            if let Some(e) = cur {
                                actions.push(Action::EditStop(e.pane_id, e.remote.clone()));
                            }
                        }
                        ui.add(egui::TextEdit::singleline(&mut filter).id_salt("edits_filter_te").frame(crate::style::field_frame()).hint_text(tr("Filter")).desired_width(ui.available_width() - 4.0));
                    });
                });
                if c {
                    open = false;
                }
            });
            ctx.data_mut(|d| {
                d.insert_temp(sel_id, sel);
                d.insert_temp(filter_id, filter);
            });
            open.then_some(Dialog::ActiveEdits)
        }
        Dialog::Assoc(mut d) => {
            let mut result = None;
            let title = tr("File Associations");
            let acts = [tr("(none)"), tr("Upload"), tr("Prompt"), tr("Legacy Prompt")];
            crate::style::dialog_window(&title).id(egui::Id::new("assoc")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::AppWindow, &title, true, |ui| {
                    crate::style::task_layout(ui, |ui| assoc_list(ui, &mut d, &acts), |ui| {
                        if ui.add_sized(vec2(88.0, 24.0), bt(Art::Cancel, tr("&Cancel"))).clicked() {
                            result = Some(false);
                        }
                        if ui.add_sized(vec2(88.0, 24.0), bt(Art::Disk, tr("Save"))).clicked() {
                            result = Some(true);
                        }
                    });
                });
                if c {
                    result = Some(false);
                }
            });
            if let Some(e) = d.edit.as_mut() {
                match assoc_edit(ctx, e, &acts) {
                    Some(true) => {
                        let e = d.edit.take().unwrap_or_else(|| unreachable!());
                        match e.index {
                            Some(k) if k < d.rows.len() => d.rows[k] = e.item,
                            _ => {
                                d.rows.push(e.item);
                                d.sel = Some(d.rows.len() - 1);
                            }
                        }
                    }
                    Some(false) => d.edit = None,
                    None => {}
                }
            }
            match result {
                Some(true) => {
                    app.settings.ini.set("main", "FileAssoc", crate::assoc::encode(&d.rows));
                    app.settings.save();
                    None
                }
                Some(false) => None,
                None => Some(Dialog::Assoc(d)),
            }
        }
        Dialog::SchedAt(mut d) => {
            let mut result = None;
            let title = crate::i18n::trd("Schedule At").trim_end_matches(['.', '\u{2026}']).to_string();
            crate::style::dialog_window(&title).id(egui::Id::new("schedat")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Clock, &title, true, |ui| result = sched_form(ui, &mut d));
                if c {
                    result = Some(false);
                }
            });
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            match result {
                Some(true) => {
                    let start = crate::schedule::parse_when(&d.date, &d.time);
                    let end = if d.end_on { crate::schedule::parse_when(&d.end_date, &d.end_time).map(|e| (e, d.end_action as u8)) } else { None };
                    match start {
                        Some(s) => {
                            app.sched = Some((s, d.action as u8, end));
                            app.log(crate::remote::LogKind::Info, format!("{} {}", colon("Queue scheduled for"), s.format("%d.%m.%Y %H:%M")));
                            None
                        }
                        None => {
                            d.error = tr("Invalid date or time");
                            Some(Dialog::SchedAt(d))
                        }
                    }
                }
                Some(false) => None,
                None => Some(Dialog::SchedAt(d)),
            }
        }
        Dialog::Tasks(mut d) => {
            let mut open = true;
            let title = crate::i18n::trd("Schedule").trim_end_matches(['.', '\u{2026}']).to_string();
            crate::style::dialog_window(&title).id(egui::Id::new("tasks")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Calendar, &title, true, |ui| tasks_form(ui, &mut d));
                if c {
                    open = false;
                }
            });
            if let Some(e) = d.edit.as_mut() {
                match task_edit(ctx, e) {
                    Some(true) => {
                        let e = d.edit.take().unwrap_or_else(|| unreachable!());
                        match e.to_task() {
                            Ok(t) => d.save_task(&app.paths, e.original.as_deref(), t),
                            Err(msg) => {
                                d.message = msg;
                                d.edit = Some(e);
                            }
                        }
                    }
                    Some(false) => d.edit = None,
                    None => {}
                }
            }
            open.then_some(Dialog::Tasks(d))
        }
        Dialog::SitePass { mode, mut p1, mut p2, mut error } => {
            if mode == 3 {
                // Entfernen: nur bestätigen
                return match crate::style::task_dialog(ctx, "site_pass_remove", &tr("Security"), crate::style::TaskIcon::Warning, &tr("Remove the Site Manager password?"), &[tr("Passwords of the sites are then only obscured, not encrypted.")], &[tr("&Yes"), tr("&No")], 1) {
                    Some(0) => {
                        app.site_pass = None;
                        app.save_sites();
                        None
                    }
                    Some(_) => None,
                    None => Some(Dialog::SitePass { mode, p1, p2, error }),
                };
            }
            let mut done = None;
            let title = tr("Security");
            crate::style::modal(egui::Id::new("site_pass")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Shield, &title, true, |ui| {
                    let mut f = crate::style::Form::new(ui, 307.0, 251.0);
                    let pal = crate::style::pal();
                    // Kopf mit Schloss und Erklärung (p1)
                    let head = f.rect(0.0, 0.0, 307.0, 97.0);
                    f.ui.painter().rect_filled(head, 0.0, pal.surface);
                    let lock = egui::Rect::from_center_size(head.left_center() + vec2(30.0, 0.0), vec2(26.0, 30.0));
                    if crate::style::modern() {
                        crate::iconui::paint(f.ui.painter(), lock.expand(3.0), Art::Lock, true);
                    } else {
                    f.ui.painter().rect(egui::Rect::from_min_max(lock.min + vec2(0.0, 12.0), lock.max), 3.0, egui::Color32::from_rgb(0xe0, 0xa8, 0x20), egui::Stroke::NONE, egui::StrokeKind::Inside);
                    f.ui.painter().circle_stroke(lock.center_top() + vec2(0.0, 11.0), 8.0, egui::Stroke::new(3.0, egui::Color32::from_rgb(0x80, 0x80, 0x80)));
                    }
                    let text = match mode {
                        0 => tr("The Site Manager is protected with a password. Enter it to use your sites."),
                        2 => tr("Enter the new password for the Site Manager."),
                        _ => tr("Protect the Site Manager with a password. Without it the sites cannot be opened, there is no way to recover it."),
                    };
                    f.note(60.0, 20.0, 235.0, &text);
                    f.label(8.0, 105.0, &tr("Password:"));
                    let r = f.rect(8.0, 125.0, 291.0, 22.0);
                    let e1 = f.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut p1).password(true).desired_width(281.0).frame(crate::style::field_frame())));
                    if f.ui.memory(|m| m.focused().is_none()) {
                        e1.request_focus();
                    }
                    if mode != 0 {
                        f.label(8.0, 152.0, &tr("Repeat password:"));
                        let r = f.rect(8.0, 172.0, 291.0, 22.0);
                        f.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut p2).password(true).desired_width(281.0).frame(crate::style::field_frame())));
                    }
                    if !error.is_empty() {
                        f.ui.painter().text(f.o + vec2(8.0, 203.0), egui::Align2::LEFT_CENTER, &error, egui::FontId::proportional(11.5), pal.danger);
                    }
                    if f.button(73.0, 215.0, Art::Check, &tr("OK"), !p1.is_empty()) || (f.ui.input(|i| i.key_pressed(egui::Key::Enter)) && !p1.is_empty()) {
                        done = Some(true);
                    }
                    if f.button(159.0, 215.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                        done = Some(false);
                    }
                });
                if c {
                    done = Some(false);
                }
            });
            match done {
                Some(true) if mode == 0 => {
                    let unlocked = app.sites_locked.as_ref().and_then(|b| crate::sites::SiteStore::unlock(&app.paths.file("sites.json"), b, &p1));
                    match unlocked {
                        Some(s) => {
                            app.sites = s;
                            app.sites_locked = None;
                            app.site_pass = Some(p1);
                            None
                        }
                        None => Some(Dialog::SitePass { mode, p1: String::new(), p2, error: tr("Wrong password") }),
                    }
                }
                Some(true) => {
                    if p1 != p2 {
                        Some(Dialog::SitePass { mode, p1, p2, error: tr("The passwords do not match") })
                    } else {
                        app.site_pass = Some(p1);
                        app.save_sites();
                        None
                    }
                }
                Some(false) => {
                    if mode == 0 {
                        app.log(crate::remote::LogKind::Error, tr("Site Manager locked: the sites stay unavailable until the password is entered."));
                    }
                    None
                }
                None => Some(Dialog::SitePass { mode, p1, p2, error }),
            }
        }
        Dialog::PuttyPrompt { pane, asks, mut values } => {
            let mut done = None;
            let title = tr("Open in PuTTY");
            crate::style::modal(egui::Id::new("putty_prompt")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Terminal, &title, true, |ui| {
                    ui.set_width(380.0);
                    for (k, (q, _)) in asks.iter().enumerate() {
                        ui.label(format!("{q}:"));
                        let r = ui.add(egui::TextEdit::singleline(&mut values[k]).desired_width(370.0).frame(crate::style::field_frame()));
                        if k == 0 && ui.memory(|m| m.focused().is_none()) {
                            r.request_focus();
                        }
                        ui.add_space(4.0);
                    }
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized(vec2(84.0, 24.0), bt(Art::Cancel, tr("&Cancel").replace('&', ""))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            done = Some(false);
                        }
                        if ui.add_sized(vec2(84.0, 24.0), bt(Art::Check, tr("OK"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            done = Some(true);
                        }
                    });
                });
                if c {
                    done = Some(false);
                }
            });
            match done {
                Some(true) => {
                    actions.push(Action::PuttyWith(pane, values));
                    None
                }
                Some(false) => None,
                None => Some(Dialog::PuttyPrompt { pane, asks, values }),
            }
        }
        Dialog::Exists(mut d) => {
            let mut answer: Option<(crate::exists::Act, bool)> = None;
            let mut cancel = false;
            let title = tr("File Exists");
            crate::style::modal(egui::Id::new(("exists_ask", d.id))).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Warning, &title, true, |ui| {
                    use crate::exists::Act;
                    let pal = crate::style::pal();
                    // Mit Symbolen brauchen die acht Knöpfe mehr Breite
                    let more = if crate::style::modern() { 13.0 } else { 0.0 };
                    let wide = 540.0 + 4.0 * more;
                    let mut f = crate::style::Form::new(ui, wide, 318.0);
                    // weißer Kopf, darin bestehende und neue Datei
                    let top = f.rect(0.0, 0.0, wide, 217.0);
                    f.ui.painter().rect_filled(top, 0.0, pal.surface);
                    f.ui.painter().hline(top.x_range(), top.bottom(), egui::Stroke::new(1.0, pal.line));
                    f.ui.painter().text(f.o + vec2(10.0, 10.0), egui::Align2::LEFT_TOP, tr("This file already exists"), egui::FontId::proportional(15.0), pal.heading);
                    f.note(10.0, 33.0, 495.0, &tr("Choose what to do with the existing file."));
                    let date = |d: &Option<chrono::NaiveDateTime>| d.map(|d| d.and_utc().with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M:%S").to_string()).unwrap_or_else(|| "-".into());
                    for (k, (label, size, dt, path)) in [(tr("Existing file:"), d.info.dst_size, d.info.dst_date, d.info.dst.clone()), (tr("New file:"), d.info.src_size, d.info.src_date, d.info.src.clone())].into_iter().enumerate() {
                        let y = if k == 0 { 60.0 } else { 136.0 };
                        f.label(10.0, y, &label);
                        let icon = f.rect(10.0, y + 20.0, 32.0, 32.0);
                        crate::icons::file(f.ui.painter(), icon.shrink(4.0), crate::icons::file_accent(&d.info.name));
                        f.label(51.0, y + 20.0, &date(&dt));
                        f.label(51.0, y + 36.0, &format!("{} ({} Bytes)", files::size_total(size), size));
                        f.path_text(51.0, y + 53.0, 455.0, &path);
                    }
                    let b = |f: &mut crate::style::Form, x: f32, y: f32, art: Art, t: String| f.button_sized(x + ((x - 7.0) / 132.0).round() * more, y, 127.0 + more, 25.0, art, &t, true);
                    if b(&mut f, 7.0, 226.0, Art::Replace, tr("Overwrite")) {
                        answer = Some((Act::Overwrite, false));
                    }
                    if b(&mut f, 139.0, 226.0, Art::Play, tr("Resume")) {
                        answer = Some((Act::Resume, false));
                    }
                    if b(&mut f, 271.0, 226.0, Art::Skip, tr("Skip")) {
                        answer = Some((Act::Skip, false));
                    }
                    if b(&mut f, 403.0, 226.0, Art::Rename, tr("Rename")) {
                        answer = Some((Act::Rename, false));
                    }
                    if b(&mut f, 7.0, 257.0, Art::Replace, tr("Overwrite All")) {
                        answer = Some((Act::Overwrite, true));
                    }
                    if b(&mut f, 139.0, 257.0, Art::Play, tr("Resume All")) {
                        answer = Some((Act::Resume, true));
                    }
                    if b(&mut f, 271.0, 257.0, Art::Skip, tr("Skip All")) {
                        answer = Some((Act::Skip, true));
                    }
                    if b(&mut f, 403.0, 257.0, Art::Cancel, tr("&Cancel").replace('&', "")) {
                        cancel = true;
                    }
                });
                if c {
                    cancel = true;
                }
            });
            if cancel {
                // Abbrechen: Übertragung abbrechen, die Datei bleibt unberührt
                if let Some(h) = app.panes[d.pane].session() {
                    h.abort.set();
                }
                answer = Some((crate::exists::Act::Skip, false));
            }
            match answer {
                Some((a, all)) => {
                    if all {
                        app.exists_all = Some(a);
                    }
                    if let Some(tx) = d.reply.take() {
                        let _ = tx.send((a, all));
                    }
                    None
                }
                None => Some(Dialog::Exists(d)),
            }
        }
        Dialog::Keys(mut v) => {
            let open = v.show(ctx);
            for r in v.take_requests() {
                app.ssh_request(&mut v, r);
            }
            // auch wenn eine Verbindung im Hintergrund etwas angenommen oder übernommen hat
            if v.trust_count() != app.trusted.len() {
                v.set_trusted(app.trusted_list());
            }
            open.then_some(Dialog::Keys(v))
        }
        Dialog::SelTrans(mut d) => {
            let mut result = None;
            let title = tr("Change selective transfer");
            crate::style::dialog_window(&title).id(egui::Id::new("seltrans")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Edit, &title, true, |ui| result = sel_form(ui, &mut d));
                if c {
                    result = Some(false);
                }
            });
            if std::mem::take(&mut d.help) {
                actions.push(Action::Open(Dialog::Message { title: title.clone(), text: [tr("Rules are checked from top to bottom, the first matching rule decides."), tr("If no rule matches, the setting below the list applies."), tr("The skip list is checked before the rule set.")].join("\n") }));
            }
            match result {
                Some(true) => {
                    let _ = std::fs::write(app.paths.file("seltrans.json"), crate::seltrans::encode(&d.sets));
                    if let Some(a) = d.make_active.take() {
                        app.settings.ini.set("main", "SelTrans", a);
                        app.settings.save();
                    }
                    None
                }
                Some(false) => None,
                None => Some(Dialog::SelTrans(d)),
            }
        }
        Dialog::Cmds(mut d) => {
            let mut result = None;
            let title = crate::i18n::trd("Edit Commands").trim_end_matches(['.', '\u{2026}']).to_string();
            if d.tree_w <= 0.0 {
                d.tree_w = app.settings.ini.get_num("EditCommands", "TreeWidth", CMDS_TREE_W);
            }
            let saved = vec2(app.settings.ini.get_num("EditCommands", "Width", CMDS_BODY.x), app.settings.ini.get_num("EditCommands", "Height", CMDS_BODY.y));
            let size = crate::style::dialog_size(saved.max(CMDS_BODY));
            // wie die Seitenverwaltung: ziehbar, nie kleiner als die Grundgröße
            let mut window = crate::style::dialog_window(&title)
                .id(egui::Id::new("cmds"))
                .pivot(egui::Align2::LEFT_TOP)
                .resizable(true)
                .min_size(crate::style::dialog_size(CMDS_BODY) + vec2(2.0, 2.0))
                .default_size(size + vec2(2.0, 2.0));
            if !d.placed {
                window = window.current_pos(centered_pos(ctx.content_rect(), size));
                d.placed = true;
            }
            window.show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Terminal, &title, true, |ui| result = cmds_form(ui, &mut d));
                if c {
                    result = Some(false);
                }
            });
            if result.is_some() {
                remember_cmds_size(&mut app.settings.ini, &d);
            }
            if let Some(text) = d.message.take() {
                actions.push(Action::Open(Dialog::Message { title: crate::i18n::trd("Edit Commands"), text }));
            }
            if std::mem::take(&mut d.help) {
                let text = [
                    tr("Each line is sent to the server as a raw command."),
                    String::new(),
                    format!("%f  {}", tr("first selected file")),
                    format!("%n  {}", tr("its name without extension")),
                    format!("%e  {}", tr("its extension")),
                    format!("%s  {}", tr("its size in bytes")),
                    format!("%m  {}", tr("its modified time (Unix, UTC)")),
                    format!("%o / %g  {}", tr("its owner / group")),
                    format!("%p  {}", tr("current folder")),
                    format!("%c  {}", tr("clipboard content")),
                    format!("%d[{}]  {}", tr("Caption"), tr("asks for a value first")),
                    format!("%d[{}|%f]  {}", tr("Caption"), tr("same, prefilled with the selected file")),
                    format!("%[1]  {}", tr("the first value again")),
                    format!("%%  {}", tr("percent sign")),
                    String::new(),
                    tr("LIST reloads the folder."),
                    tr("Lines starting with ; are comments."),
                ]
                .join("\n");
                actions.push(Action::Open(Dialog::Message { title: crate::i18n::trd("Edit Commands"), text }));
            }
            let save = |app: &mut App, d: &CmdsDlg| {
                app.user_cmds = d.groups.clone();
                let _ = std::fs::write(app.paths.file("commands.json"), crate::commands::encode(&app.user_cmds));
            };
            match result {
                Some(true) => {
                    save(app, &d);
                    None
                }
                Some(false) => None,
                None => {
                    if std::mem::take(&mut d.apply) {
                        save(app, &d);
                    }
                    Some(Dialog::Cmds(d))
                }
            }
        }
        Dialog::CmdPrompt { pane, cmd, title, captions, mut values } => {
            let mut done = None;
            crate::style::modal(egui::Id::new("cmd_prompt")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Terminal, &title, true, |ui| {
                    // je Abfrage eine Beschriftung (auch mehrzeilig) und ein Feld
                    let heights: Vec<f32> = captions.iter().map(|c| 16.0 * c.lines().count().max(1) as f32 + 34.0).collect();
                    let h = 17.0 + heights.iter().sum::<f32>() + 50.0;
                    let mut f = crate::style::Form::new(ui, 420.0, h);
                    let mut y = 17.0;
                    let none_focused = f.ui.memory(|m| m.focused().is_none());
                    for (k, (cap, v)) in captions.iter().zip(values.iter_mut()).enumerate() {
                        let text = if cap.is_empty() { tr("Enter a value:") } else { cap.clone() };
                        f.note(10.0, y, 400.0, &text);
                        y += heights[k] - 34.0 + 6.0;
                        let r = f.edit(10.0, y, 400.0, v, true);
                        if k == 0 && none_focused {
                            r.request_focus();
                        }
                        y += 28.0;
                    }
                    if f.button_sized(255.0, h - 37.0, 75.0, 28.0, Art::Check, &tr("OK"), true) || f.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = Some(true);
                    }
                    if f.button_sized(335.0, h - 37.0, 75.0, 28.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        done = Some(false);
                    }
                });
                if c {
                    done = Some(false);
                }
            });
            match done {
                Some(true) => {
                    actions.push(Action::RunUserCmdWith(pane, cmd, values));
                    None
                }
                Some(false) => None,
                None => Some(Dialog::CmdPrompt { pane, cmd, title, captions, values }),
            }
        }
        Dialog::Filter(mut f) => {
            let mut result = None;
            let title = tr("Filter");
            crate::style::dialog_window(&title).id(egui::Id::new("filter")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Filter, &title, true, |ui| result = filter_form(ui, &mut f));
                if c {
                    result = Some(false);
                }
            });
            match result {
                Some(true) => {
                    f.save(app);
                    None
                }
                Some(false) => None,
                None => {
                    if std::mem::take(&mut f.apply) {
                        f.save(app);
                    }
                    Some(Dialog::Filter(f))
                }
            }
        }
        Dialog::Editor(mut e) => {
            let keep = crate::editor::show(ctx, &mut e);
            if std::mem::take(&mut e.open_prefs) {
                let mut d = Dialog::prefs();
                if let Dialog::Prefs(p) = &mut d {
                    p.page = crate::prefs::page_no("Internal Editor");
                }
                actions.push(Action::Open(d));
            }
            keep.then_some(Dialog::Editor(e))
        }
        Dialog::Find(mut f) => {
            let mut open = true;
            let title = tr("Site File Search");
            crate::style::dialog_window(&title).id(egui::Id::new("find_files")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Search, &title, true, |ui| find_form(app, ui, &mut f, actions));
                if c {
                    open = false;
                }
            });
            if !open {
                if f.running.is_some() {
                    if let Some(h) = app.panes[f.pane].session() {
                        h.abort.set();
                    }
                }
                return None;
            }
            if f.running.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Some(Dialog::Find(f))
        }
        Dialog::Space(mut s) => {
            let mut open = true;
            let title = tr("Space in use");
            let h = if s.details { 440.0 } else { 280.0 };
            crate::style::dialog_window(&title).id(egui::Id::new("space")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Chart, &title, true, |ui| space_form(app, ui, &mut s, h));
                if c {
                    open = false;
                }
            });
            if !open {
                if s.running.is_some() {
                    if let Some(h) = app.panes[s.pane].session() {
                        h.abort.set();
                    }
                }
                return None;
            }
            if s.running.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Some(Dialog::Space(s))
        }
        Dialog::QueueInfo => {
            let mut open = true;
            let sum = crate::app::queue_summary(&app.queue, &app.queue_sel);
            let title = tr("Summary");
            crate::style::dialog_window(&title).resizable(false).show(ctx, |ui| {
              let (_, c) = crate::style::dialog_body(ui, Art::Queue, &title, true, |ui| {
                crate::style::task_layout(ui, |ui| {
                    // Tabelle, Zeilenköpfe breit genug für "Fehlgeschlagen"
                    let heads = [tr("Files"), tr("Folders"), tr("Commands"), tr("Size")];
                    let rows = [tr("Queue"), tr("Failed"), tr("Selected")];
                    let font = egui::FontId::proportional(12.0);
                    let strong = egui::FontId::new(12.0, egui::FontFamily::Name("bold".into()));
                    let (cw0, cw, rh) = (120.0, 92.0, 24.0);
                    let size = vec2(cw0 + 4.0 * cw, 4.0 * rh);
                    let (outer, _) = ui.allocate_exact_size(size + vec2(24.0, 0.0), egui::Sense::hover());
                    let rect = egui::Rect::from_min_size(outer.min + vec2(12.0, 0.0), size);
                    let p = ui.painter();
                    let pal = crate::style::pal();
                    p.rect_filled(egui::Rect::from_min_size(rect.min, vec2(size.x, rh)), 0.0, pal.bg);
                    let line = egui::Stroke::new(1.0, pal.border);
                    for r in 0..=4 {
                        p.hline(rect.x_range(), rect.top() + r as f32 * rh, line);
                    }
                    let xs: Vec<f32> = (0..=5).map(|c| rect.left() + if c == 0 { 0.0 } else { cw0 + (c - 1) as f32 * cw }).collect();
                    for x in &xs {
                        p.vline(*x, rect.y_range(), line);
                    }
                    for (c, h) in heads.iter().enumerate() {
                        p.text(egui::pos2(xs[c + 1] + 6.0, rect.top() + rh / 2.0), egui::Align2::LEFT_CENTER, h, strong.clone(), pal.text);
                    }
                    for (r, name) in rows.iter().enumerate() {
                        let y = rect.top() + (r as f32 + 1.5) * rh;
                        p.text(egui::pos2(xs[0] + 6.0, y), egui::Align2::LEFT_CENTER, name, strong.clone(), pal.text);
                        for c in 0..4 {
                            let v = if c == 3 { files::size_total(sum[r][3]) } else { sum[r][c].to_string() };
                            p.text(egui::pos2(xs[c + 1] + 6.0, y), egui::Align2::LEFT_CENTER, v, font.clone(), pal.text);
                        }
                    }
                }, |ui| {
                    if ui.add_sized(vec2(88.0, 24.0), bt(Art::Check, tr("OK"))).clicked() {
                        open = false;
                    }
                });
              });
              if c {
                  open = false;
              }
            });
            open.then_some(Dialog::QueueInfo)
        }
        Dialog::Backup => {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                let dest = dir.join(format!("Fileject-Backup-{}", chrono::Local::now().format("%Y-%m-%d_%H-%M")));
                match crate::backup::backup(&app.paths.data_dir, &dest) {
                    Ok(_) => app.log(LogKind::Success, format!("{} {}", tr("Backup"), dest.display())),
                    Err(e) => app.log(LogKind::Error, format!("{} {}: {e}", tr("Backup"), dest.display())),
                }
            }
            None
        }
        Dialog::RestorePick => {
            let dir = rfd::FileDialog::new().set_title(tr("Restore Settings")).pick_folder()?;
            let avail = crate::backup::available(&dir);
            if avail.is_empty() {
                app.log(LogKind::Error, format!("{} {}", colon("No backup found in this folder"), dir.display()));
                return None;
            }
            let on = vec![true; avail.len()];
            Some(Dialog::RestoreConfig(Box::new(RstDlg { src: dir, avail, on })))
        }
        Dialog::RestoreConfig(mut d) => {
            let mut result = None;
            let title = tr("Restore Settings");
            crate::style::modal(egui::Id::new("restore_config")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, x) = crate::style::dialog_body(ui, Art::History, &title, true, |ui| {
                    // Kopf, Liste zum Abhaken, Kopf mit Hinweis, zwei Knöpfe
                    let pal = crate::style::pal();
                    let extra = (d.avail.len() as f32 * 19.0 + 12.0 - 88.0).max(0.0);
                    let mut f = crate::style::Form::new(ui, 329.0, 237.0 + extra);
                    let head = |f: &mut crate::style::Form, y: f32, t: &str| {
                        let r = f.rect(8.0, y, 313.0, 24.0);
                        f.ui.painter().rect(r, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                        f.ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, t, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
                    };
                    head(&mut f, 8.0, &tr("Select the items to restore"));
                    let body = f.rect(8.0, 31.0, 313.0, 89.0 + extra);
                    f.ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    for (n, &k) in d.avail.iter().enumerate() {
                        let label = tr(crate::backup::ITEMS[k].label);
                        f.check(12.0, 38.0 + n as f32 * 19.0, 290.0, &label, &mut d.on[n], true);
                    }
                    head(&mut f, 128.0 + extra, &tr("Note"));
                    let nb = f.rect(8.0, 151.0 + extra, 313.0, 42.0);
                    f.ui.painter().rect(nb, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    f.note(17.0, 158.0 + extra, 295.0, &tr("Fileject closes and starts again to load the restored files."));
                    if f.button_sized(139.0, 205.0 + extra, 100.0, 25.0, Art::History, &tr("Restore"), d.on.iter().any(|&b| b)) {
                        result = Some(true);
                    }
                    if f.button(248.0, 205.0 + extra, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                if x {
                    result = Some(false);
                }
            });
            match result {
                Some(true) => {
                    let chosen: Vec<usize> = d.avail.iter().zip(&d.on).filter(|(_, on)| **on).map(|(k, _)| *k).collect();
                    app.restore_on_exit = Some((d.src.clone(), chosen));
                    app.exit_confirmed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::RestoreConfig(d)),
            }
        }
        Dialog::FindNext(i) => {
            find_next(app, i);
            None
        }
        Dialog::SavePath(remote) => {
            // Store the current path in the connected site's profile.
            let ri = if app.panes[app.active].connected() { app.active } else { 1 - app.active };
            if let Some(r) = app.panes[ri].remote.as_ref() {
                let site = r.site.clone();
                let local_i = if app.panes[0].is_remote() { 1 } else { 0 };
                let value = if remote { app.panes[ri].path.clone() } else { app.panes[local_i].path.clone() };
                if let Some(s) = app.sites.sites.iter_mut().find(|s| s.groups == site.groups && s.name == site.name) {
                    if remote {
                        s.remote_path = value;
                    } else {
                        s.local_path = value;
                    }
                }
                app.save_sites();
            }
            None
        }
        Dialog::Bookmarks(i) => {
            use crate::bookmarks::Bookmark;
            bm_migrate(app);
            let mut open = true;
            let title = tr("Folder Bookmarks");
            let site = bm_site(app, i);
            let site_name = site.map(|n| app.sites.sites[n].display_path()).unwrap_or_default();
            let mut own = site.map(|n| crate::bookmarks::of_site(&app.sites.sites[n])).unwrap_or_default();
            let mut global = bm_global(app);
            let n_own = own.len();
            let total = n_own + global.len();
            let sel_id = egui::Id::new(("bm_sel", i));
            let mut sel: Option<usize> = ctx.data(|d| d.get_temp::<Option<usize>>(sel_id)).flatten().filter(|&k| k < total);
            let rows: Vec<(Bookmark, String)> = own.iter().map(|b| (b.clone(), site_name.clone())).chain(global.iter().map(|b| (b.clone(), tr("Global")))).collect();
            let same = |a: usize, b: usize| (a < n_own) == (b < n_own);
            let (mut go, mut mv, mut del, mut edit) = (None, 0i32, false, None::<Option<usize>>);
            crate::style::dialog_window(&title).resizable(false).show(ctx, |ui| {
              let (_, c) = crate::style::dialog_body(ui, Art::Star, &title, true, |ui| {
                // Kopf mit Werkzeugknöpfen, Liste, zwei Knöpfe unten
                let pal = crate::style::pal();
                let mut f = crate::style::Form::new(ui, 639.0, 324.0);
                let head = f.rect(8.0, 8.0, 623.0, 27.0);
                f.ui.painter().rect(head, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                f.ui.painter().text(head.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, tr("Bookmarks"), egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
                {
                    let mut t = f.ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(vec2(2.0, 2.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                    t.spacing_mut().item_spacing.x = 2.0;
                    if tool_button(&mut t, Tool::Down, &tr("Move Down"), sel.is_some_and(|k| k + 1 < total && same(k, k + 1))) {
                        mv = 1;
                    }
                    if tool_button(&mut t, Tool::Up, &tr("Move Up"), sel.is_some_and(|k| k > 0 && same(k, k - 1))) {
                        mv = -1;
                    }
                    if tool_button(&mut t, Tool::Edit, &tr("Edit"), sel.is_some()) {
                        edit = Some(sel);
                    }
                    if tool_button(&mut t, Tool::Delete, &tr("Delete"), sel.is_some()) {
                        del = true;
                    }
                    if tool_button(&mut t, Tool::New, &tr("Add"), true) {
                        edit = Some(None);
                    }
                }
                let lv = f.rect(8.0, 34.0, 623.0, 247.0);
                f.ui.painter().rect(lv, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let cols = [(tr("Name"), 150.0), (tr("Remote Path"), 190.0), (tr("Local Path"), 190.0), (tr("Site"), 93.0)];
                let font = egui::FontId::proportional(12.0);
                let mut x = lv.left();
                let xs: Vec<f32> = cols.iter().map(|(_, w)| { let a = x; x += w; a }).collect();
                for (k, (t, _)) in cols.iter().enumerate() {
                    f.ui.painter().text(egui::pos2(xs[k] + 6.0, lv.top() + 11.0), egui::Align2::LEFT_CENTER, t, font.clone(), pal.text);
                    if k > 0 {
                        f.ui.painter().vline(xs[k], lv.top() + 3.0..=lv.top() + 19.0, egui::Stroke::new(1.0, pal.grid));
                    }
                }
                let list = egui::Rect::from_min_max(lv.min + vec2(1.0, 22.0), lv.max - vec2(1.0, 1.0));
                let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
                child.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::ScrollArea::vertical().id_salt(("bm_rows", i)).auto_shrink([false, false]).show(&mut child, |ui| {
                    for (k, (b, wh)) in rows.iter().enumerate() {
                        let (rr, resp) = ui.allocate_exact_size(vec2(list.width(), 18.0), egui::Sense::click());
                        if sel == Some(k) {
                            ui.painter().rect(rr, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                        }
                        for (c, v) in [&b.name, &b.remote, &b.local, wh].iter().enumerate() {
                            let clip = egui::Rect::from_min_max(egui::pos2(xs[c], rr.top()), egui::pos2(xs[c] + cols[c].1 - 4.0, rr.bottom())).intersect(list);
                            ui.painter().with_clip_rect(clip).text(egui::pos2(xs[c] + 6.0, rr.center().y), egui::Align2::LEFT_CENTER, v.as_str(), font.clone(), if c == 3 { pal.weak } else { pal.text });
                        }
                        if resp.clicked() {
                            sel = Some(k);
                        }
                        if resp.double_clicked() {
                            go = Some(k);
                        }
                    }
                });
                if f.button_sized(466.0, 290.0, 75.0, 25.0, Art::Open, &tr("Open"), sel.is_some()) {
                    go = sel;
                }
                if f.button_sized(548.0, 290.0, 75.0, 25.0, Art::Exit, &tr("&Close").replace('&', ""), true) {
                    open = false;
                }
              });
              if c {
                  open = false;
              }
            });
            let mut changed = false;
            if let Some(k) = sel {
                let (list, at) = if k < n_own { (&mut own, k) } else { (&mut global, k - n_own) };
                if del {
                    list.remove(at);
                    sel = None;
                    changed = true;
                } else if mv != 0 {
                    let to = (at as i32 + mv) as usize;
                    list.swap(at, to);
                    sel = Some((k as i32 + mv) as usize);
                    changed = true;
                }
            }
            if changed {
                if let Some(n) = site {
                    crate::bookmarks::set_site(&mut app.sites.sites[n], &own);
                    app.save_sites();
                }
                bm_set_global(app, &global);
            }
            ctx.data_mut(|d| d.insert_temp(sel_id, sel));
            if let Some(e) = edit {
                let d = match e {
                    Some(k) => BmDlg { pane: i, b: rows[k].0.clone(), global: k >= n_own, edit: Some(if k < n_own { (false, k) } else { (true, k - n_own) }) },
                    None => {
                        let remote = [i, 1 - i].iter().find(|&&k| app.panes[k].remote.is_some()).map(|&k| app.panes[k].path.clone()).unwrap_or_default();
                        let local = [i, 1 - i].iter().find(|&&k| app.panes[k].remote.is_none()).map(|&k| app.panes[k].path.clone()).unwrap_or_default();
                        let from = if app.panes[i].remote.is_some() { &remote } else { &local };
                        let name = from.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(from.as_str()).to_string();
                        BmDlg { pane: i, b: Bookmark { name, remote, local }, global: site.is_none(), edit: None }
                    }
                };
                actions.push(Action::Open(Dialog::AddBookmark(Box::new(d))));
            }
            if let Some(k) = go {
                let (this, other) = crate::bookmarks::targets(&rows[k].0, app.panes[i].remote.is_some(), app.panes[1 - i].remote.is_some());
                if let Some(p) = this {
                    actions.push(Action::GoPath(i, p));
                }
                if let Some(p) = other {
                    actions.push(Action::GoPath(1 - i, p));
                }
                return None;
            }
            open.then_some(Dialog::Bookmarks(i))
        }
        Dialog::SyncMissing { pane, path } => {
            let mut result = None;
            let title = tr("Synchronized browsing is not possible here");
            crate::style::modal(egui::Id::new("sync_missing")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, x) = crate::style::dialog_body(ui, Art::Warning, &title, true, |ui| {
                    // Symbol, Meldung, Pfad, Frage, drei breite Knöpfe
                    let pal = crate::style::pal();
                    let mut f = crate::style::Form::new(ui, 308.0, 210.0);
                    crate::style::task_icon(f.ui.painter(), f.rect(8.0, 16.0, 32.0, 32.0), crate::style::TaskIcon::Warning);
                    f.ui.painter().text(f.o + vec2(47.0, 15.0), egui::Align2::LEFT_TOP, tr("There is no such folder"), egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
                    // Pfad gekürzt wie TFileLabel: vorne abschneiden, das Ende zählt
                    let r = f.rect(47.0, 38.0, 253.0, 20.0);
                    let font = egui::FontId::proportional(12.0);
                    let mut shown = path.clone();
                    while shown.chars().count() > 4 && f.ui.painter().layout_no_wrap(shown.clone(), font.clone(), pal.text).size().x > r.width() {
                        shown = format!("\u{2026}{}", shown.chars().skip(2).collect::<String>());
                    }
                    f.ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, &shown, font, pal.accent);
                    f.note(47.0, 69.0, 253.0, &tr("What would you like to do?"));
                    if f.button_sized(8.0, 107.0, 292.0, 30.0, Art::FolderAdd, &tr("Create folder"), true) {
                        result = Some(1);
                    }
                    if f.button_sized(8.0, 139.0, 292.0, 30.0, Art::Disconnect, &tr("Disable synchronized browsing"), true) {
                        result = Some(2);
                    }
                    if f.button_sized(8.0, 171.0, 292.0, 30.0, Art::Cancel, &tr("Cancel"), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(0);
                    }
                });
                if x {
                    result = Some(0);
                }
            });
            match result {
                Some(1) => {
                    match std::fs::create_dir_all(&path) {
                        Ok(()) => actions.push(Action::GoPath(pane, path)),
                        Err(e) => app.log(LogKind::Error, format!("{}: {e}", path)),
                    }
                    None
                }
                Some(2) => {
                    app.sync_browse = false;
                    None
                }
                Some(_) => None,
                None => Some(Dialog::SyncMissing { pane, path }),
            }
        }
        Dialog::SiteSel(mut d) => {
            let mut result = None;
            let title = crate::i18n::trd("Add the connected server").trim_end_matches('.').trim_end_matches('\u{2026}').trim().to_string();
            let mut groups = app.sites.groups.clone();
            groups.sort();
            crate::style::modal(egui::Id::new("site_sel")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, x) = crate::style::dialog_body(ui, Art::Star, &title, true, |ui| {
                    // Gruppenbaum, darunter der Name, zwei Knöpfe
                    let pal = crate::style::pal();
                    let mut f = crate::style::Form::new(ui, 371.0, 316.0);
                    f.label(8.0, 16.0, &(colon("Group")));
                    let tree = f.rect(8.0, 37.0, 355.0, 181.0);
                    f.ui.painter().rect(tree, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(tree.shrink(2.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                    egui::ScrollArea::vertical().id_salt("site_sel_tree").auto_shrink([false, false]).show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if tree_item(ui, 0, d.group.is_empty(), 5, "Fileject Sites").clicked() {
                            d.group.clear();
                        }
                        for g in &groups {
                            if tree_item(ui, g.len(), d.group == *g, 1, g.last().map(String::as_str).unwrap_or("")).clicked() {
                                d.group = g.clone();
                            }
                        }
                    });
                    f.label(8.0, 232.0, &(colon("Site Name")));
                    let r = f.edit(8.0, 251.0, 355.0, &mut d.name, true);
                    if r.lost_focus() && f.ui.input(|i| i.key_pressed(egui::Key::Enter)) && !d.name.trim().is_empty() {
                        result = Some(true);
                    }
                    if f.button_sized(203.0, 282.0, 75.0, 26.0, Art::Check, &tr("OK"), !d.name.trim().is_empty()) {
                        result = Some(true);
                    }
                    if f.button_sized(288.0, 282.0, 75.0, 26.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                if x {
                    result = Some(false);
                }
            });
            match result {
                Some(true) => {
                    let mut site = d.site.clone();
                    site.groups = d.group.clone();
                    site.name = d.name.trim().to_string();
                    app.sites.sites.push(site.clone());
                    app.save_sites();
                    app.log(LogKind::Info, format!("{}: {}", crate::i18n::trd("Add the connected server"), site.display_path()));
                    None
                }
                Some(false) => None,
                None => Some(Dialog::SiteSel(d)),
            }
        }
        Dialog::Login(mut d) => {
            let mut result = None;
            let title = tr("Login");
            crate::style::modal(egui::Id::new("login")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, x) = crate::style::dialog_body(ui, Art::User, &title, true, |ui| {
                    // Kopf, heller Bereich mit Benutzer und Passwort, zwei Knöpfe
                    let pal = crate::style::pal();
                    let mut f = crate::style::Form::new(ui, 326.0, 208.0);
                    let head = if d.site.name.is_empty() { d.site.host.clone() } else { d.site.name.clone() };
                    plain_head(&mut f, 8.0, 8.0, 310.0, &head);
                    let body = f.rect(8.0, 30.0, 310.0, 130.0);
                    f.ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    let mut g = f.at(8.0, 30.0);
                    g.label(16.0, 14.0, &(colon("&User Name")));
                    let ru = g.edit(16.0, 30.0, 280.0, &mut d.user, true);
                    g.label(16.0, 60.0, &(colon("Password")));
                    let r = g.rect(16.0, 77.0, 280.0, 22.0);
                    let rp = g.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut d.pass).id(egui::Id::new("login_pass")).password(true).desired_width(280.0).frame(crate::style::field_frame())));
                    // Fokus beim Öffnen: aufs Passwort, wenn der Benutzer schon dasteht
                    if !ru.has_focus() && !rp.has_focus() && g.ui.memory(|m| m.focused().is_none()) {
                        if d.user.is_empty() { ru.request_focus() } else { rp.request_focus() }
                    }
                    g.check(16.0, 107.0, 279.0, &tr("Remember password"), &mut d.remember, true);
                    if (rp.lost_focus() || ru.lost_focus()) && f.ui.input(|i| i.key_pressed(egui::Key::Enter)) && !d.user.trim().is_empty() {
                        result = Some(true);
                    }
                    if f.button(80.0, 171.0, Art::Check, &tr("OK"), !d.user.trim().is_empty()) {
                        result = Some(true);
                    }
                    if f.button(170.0, 171.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                if x {
                    result = Some(false);
                }
            });
            match result {
                Some(true) => {
                    let mut site = d.site.clone();
                    site.user = d.user.trim().to_string();
                    site.pass = d.pass.clone();
                    if d.remember {
                        app.remember_login(&site);
                    }
                    app.connect(d.pane, site);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::Login(d)),
            }
        }
        Dialog::AddBookmark(mut d) => {
            let site = bm_site(app, d.pane);
            let mut items: Vec<String> = site.map(|n| app.sites.sites[n].display_path()).into_iter().collect();
            items.push(tr("Global"));
            let mut idx = if d.global || site.is_none() { items.len() - 1 } else { 0 };
            let mut result = None;
            let title = if d.edit.is_some() { tr("Edit Bookmark") } else { tr("Add Bookmark") };
            crate::style::modal(egui::Id::new("add_bookmark")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, x) = crate::style::dialog_body(ui, Art::Star, &title, true, |ui| {
                    // Beschriftungen rechtsbündig bis 136, Felder ab 145
                    let mut f = crate::style::Form::new(ui, 412.0, 163.0);
                    f.label_right(136.0, 11.0, &(colon("Name")));
                    f.label_right(136.0, 40.0, &(colon("Remote Path")));
                    f.label_right(136.0, 70.0, &(colon("Local Path")));
                    f.label_right(136.0, 99.0, &(colon("Site")));
                    f.edit(145.0, 8.0, 260.0, &mut d.b.name, true);
                    f.edit(145.0, 37.0, 260.0, &mut d.b.remote, true);
                    f.edit(145.0, 66.0, 224.0, &mut d.b.local, true);
                    if f.button_sized(372.0, 64.0, 33.0, 25.0, Art::Open, "...", true) {
                        if let Some(p) = rfd::FileDialog::new().set_directory(&d.b.local).pick_folder() {
                            d.b.local = p.display().to_string();
                        }
                    }
                    f.combo(145.0, 96.0, 260.0, "bm_where", &items, &mut idx, d.edit.is_none() && items.len() > 1);
                    if f.button_sized(237.0, 129.0, 80.0, 25.0, Art::Check, &tr("OK"), !d.b.name.trim().is_empty()) {
                        result = Some(true);
                    }
                    if f.button_sized(325.0, 129.0, 80.0, 25.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                });
                if x {
                    result = Some(false);
                }
            });
            d.global = idx + 1 == items.len();
            match result {
                Some(true) => {
                    bm_store(app, &d, site);
                    None
                }
                Some(false) => None,
                None => Some(Dialog::AddBookmark(d)),
            }
        }
    }
}

/// Attribute (CHMOD): Besitzer/Gruppe/Öffentlich je Lesen/Schreiben/Ausführen, dazu der
/// Zahlenwert und "Änderungen bei allen Unterordnern und Dateien anwenden".
/// Ein Rechteblock: drei Gruppen (Besitzer, Gruppe, Andere) mit Sonderbit,
/// Linie, Lesen/Schreiben/Ausführen; darunter der Oktalwert.
fn chmod_block(f: &mut crate::style::Form, y: f32, title: &str, mode: &mut u32, text: &mut String, enabled: bool, salt: &str) {
    let pal = crate::style::pal();
    let hdr = f.rect(8.0, y, 389.0, 25.0);
    f.ui.painter().rect(hdr, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    f.ui.painter().text(hdr.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), if enabled { pal.text } else { pal.weak });
    let body = f.rect(8.0, y + 25.0, 389.0, 163.0);
    f.ui.painter().rect(body, 0.0, pal.page_bg, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let before = *mode;
    let groups = [(tr("Owner"), tr("Set UID"), 0o4000u32, 6u32), (tr("Group"), tr("Set GID"), 0o2000, 3), (tr("Public"), tr("Sticky"), 0o1000, 0)];
    for (k, (who, special, sbit, shift)) in groups.iter().enumerate() {
        let gx = 8.0 + 127.0 * k as f32 - if k == 2 { 1.0 } else { 0.0 };
        let gy = y + 25.0 + 7.0;
        f.group(8.0 + gx, gy, 119.0, 121.0, who);
        let mut g = f.at(8.0 + gx, gy);
        let mut on = *mode & sbit != 0;
        if g.check(9.0, 20.0, 104.0, special, &mut on, enabled).changed() {
            *mode ^= sbit;
        }
        let line = g.rect(7.0, 42.0, 100.0, 1.0);
        g.ui.painter().hline(line.x_range(), line.top(), egui::Stroke::new(1.0, pal.line));
        for (r, (bit, label)) in [(4u32, tr("Read")), (2, tr("Write")), (1, tr("Execute"))].iter().enumerate() {
            let mask = bit << shift;
            let mut on = *mode & mask != 0;
            if g.check(9.0, 52.0 + 22.0 * r as f32, 104.0, label, &mut on, enabled).changed() {
                *mode ^= mask;
            }
        }
    }
    if *mode != before {
        *text = format!("{:04o}", mode);
    }
    let r = f.rect(16.0, y + 25.0 + 135.0, 62.0, 22.0);
    let resp = f.place(r, |ui| ui.add_enabled(enabled, egui::TextEdit::singleline(text).id_salt(salt).horizontal_align(egui::Align::RIGHT).desired_width(52.0).frame(crate::style::field_frame())));
    if resp.changed() {
        if let Ok(m) = u32::from_str_radix(text.trim(), 8) {
            if m <= 0o7777 {
                *mode = m;
            }
        }
    }
    f.label_on(81.0, y + 25.0 + 139.0, &tr("Octal (e.g. 0755)"), enabled);
}

/// Feld Besitzer oder Gruppe als Zahl. Unverändert oder leer: None (nichts ändern).
fn resolve_id(text: &str, initial: &str, known: &[(String, u32)]) -> Result<Option<u32>, String> {
    let t = text.trim();
    if t.is_empty() || t == initial.trim() {
        return Ok(None);
    }
    if let Ok(n) = t.parse::<u32>() {
        return Ok(Some(n));
    }
    known.iter().find(|(n, _)| n == t).map(|(_, id)| Some(*id)).ok_or_else(|| t.to_string())
}

/// Rechte setzen? Nicht, wenn nur Besitzer/Gruppe neu sind: sonst bekämen alle markierten
/// Einträge die Rechte des ersten.
fn set_modes(modes_changed: bool, chown: bool) -> bool {
    modes_changed || !chown
}

/// Textfeld mit Auswahl daneben (TComboBox, csDropDown): Namen aus dem aktuellen Ordner.
fn edit_pick(f: &mut crate::style::Form, x: f32, y: f32, w: f32, id: &str, v: &mut String, items: &[(String, u32)], enabled: bool) {
    f.edit(x, y, w - 22.0, v, enabled);
    let r = f.rect(x + w - 22.0, y, 22.0, 22.0);
    f.place(r, |ui| {
        ui.add_enabled_ui(enabled && !items.is_empty(), |ui| {
            egui::ComboBox::from_id_salt(id).width(22.0).selected_text("").show_ui(ui, |ui| {
                ui.set_min_width(160.0);
                for (n, k) in items {
                    let label = if n == &k.to_string() { n.clone() } else { format!("{n} ({k})") };
                    if ui.selectable_label(v == n, label).clicked() {
                        *v = n.clone();
                    }
                }
            });
        });
    });
}

/// Bereich Besitzer und Gruppe im selben Dialog, nur bei SFTP.
fn owner_block(f: &mut crate::style::Form, y: f32, c: &mut ChmodDlg) {
    let pal = crate::style::pal();
    let on = c.sftp;
    let hdr = f.rect(8.0, y, 389.0, 25.0);
    f.ui.painter().rect(hdr, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    f.ui.painter().text(hdr.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, tr("Owner and Group"), egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), if on { pal.text } else { pal.weak });
    let body = f.rect(8.0, y + 25.0, 389.0, 68.0);
    f.ui.painter().rect(body, 0.0, pal.page_bg, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    f.label_on(16.0, y + 38.0, &tr("Owner:"), on);
    edit_pick(f, 90.0, y + 35.0, 180.0, "chown_u", &mut c.owner, &c.users, on);
    f.label_on(16.0, y + 66.0, &tr("Group:"), on);
    edit_pick(f, 90.0, y + 63.0, 180.0, "chown_g", &mut c.group, &c.groups, on);
    if !on {
        f.label_on(282.0, y + 38.0, &tr("Only with SFTP"), false);
    } else if let Some(e) = &c.error {
        let r = f.rect(282.0, y + 36.0, 110.0, 50.0);
        f.ui.painter().with_clip_rect(r).text(r.left_top(), egui::Align2::LEFT_TOP, format!("{}:\n{e}", tr("Unknown name")), egui::FontId::proportional(12.0), pal.danger);
    }
}

fn chmod_dialog(app: &mut App, ctx: &egui::Context, c: &mut ChmodDlg) {
    let title = tr("Attributes (CHMOD)");
    let mut ok = false;
    let mut cancel = false;
    let has_dir = c.items.iter().any(|(_, d, _)| *d);
    let has_file = c.items.iter().any(|(_, d, _)| !*d);
    crate::style::modal(egui::Id::new("chmod")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Shield, &title, true, |ui| {
            // oben Anwenden auf und Rekursiv, darunter Dateien und Ordner getrennt
            let pal = crate::style::pal();
            let mut f = crate::style::Form::new(ui, 405.0, 604.0);
            let p1 = f.rect(8.0, 8.0, 389.0, 67.0);
            f.ui.painter().rect(p1, 0.0, pal.page_bg, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            f.label(16.0, 21.0, &tr("Apply to:"));
            let mut apply = match (c.files, c.dirs) {
                (true, false) => 1usize,
                (false, true) => 2,
                _ => 0,
            };
            let choices = [tr("Files && Folders").replace("&&", "&"), tr("Files Only"), tr("Folders Only")];
            f.combo(177.0, 18.0, 210.0, "chmod_apply", &choices, &mut apply, true);
            (c.files, c.dirs) = match apply {
                1 => (true, false),
                2 => (false, true),
                _ => (true, true),
            };
            f.check(16.0, 49.0, 375.0, &tr("Apply changes recursively to subfolders and files"), &mut c.recurse, has_dir);
            let files_on = c.files && (has_file || c.recurse);
            let dirs_on = c.dirs && has_dir;
            owner_block(&mut f, 81.0, c);
            chmod_block(&mut f, 181.0, &tr("Files"), &mut c.mode, &mut c.text, files_on, "chmod_f");
            chmod_block(&mut f, 375.0, &tr("Folders"), &mut c.dir_mode, &mut c.dir_text, dirs_on, "chmod_d");
            if f.button(235.0, 569.0, Art::Check, &tr("OK"), true) || f.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            if f.button(322.0, 569.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
        });
        if x {
            cancel = true;
        }
    });
    if ok {
        let ids = if c.sftp { resolve_id(&c.owner, &c.owner0, &c.users).and_then(|u| Ok((u, resolve_id(&c.group, &c.group0, &c.groups)?))) } else { Ok((None, None)) };
        match ids {
            Err(name) => {
                c.error = Some(name);
                ok = false;
            }
            Ok((uid, gid)) => {
                let set_mode = set_modes(c.mode != c.mode0 || c.dir_mode != c.dir_mode0, uid.is_some() || gid.is_some());
                let items = std::mem::take(&mut c.items);
                app.panes[c.pane].send(Cmd::ChmodTree { items, mode: c.mode, dir_mode: c.dir_mode, recurse: c.recurse && has_dir, files: c.files, dirs: c.dirs, set_mode, uid, gid });
            }
        }
    }
    if ok || cancel {
        c.open = false;
    }
}

/// Seite in der Liste zum verbundenen Fenster (dieses oder das andere).
fn bm_site(app: &App, i: usize) -> Option<usize> {
    let r = [i, 1 - i].iter().find_map(|&k| app.panes[k].remote.as_ref())?;
    app.sites.sites.iter().position(|s| s.groups == r.site.groups && s.name == r.site.name && s.host == r.site.host)
}

fn bm_global(app: &App) -> Vec<crate::bookmarks::Bookmark> {
    crate::bookmarks::decode(app.settings.ini.get("Bookmarks", "global").unwrap_or(""))
}

fn bm_set_global(app: &mut App, list: &[crate::bookmarks::Bookmark]) {
    app.settings.ini.set("Bookmarks", "global", crate::bookmarks::encode(list));
    app.settings.save();
}

/// Alte Strg+B-Pfadlisten ("local", "site:<Seite>") in Lesezeichen übernehmen.
fn bm_migrate(app: &mut App) {
    use crate::bookmarks::{from_paths, of_site, set_site};
    let old: Vec<(String, String)> = app.settings.ini.section("Bookmarks").map(|s| s.iter().filter(|(k, v)| !v.is_empty() && (k == "local" || k.starts_with("site:"))).cloned().collect()).unwrap_or_default();
    if old.is_empty() {
        return;
    }
    let mut global = bm_global(app);
    let mut sites_changed = false;
    for (k, v) in old {
        let site = k.strip_prefix("site:").and_then(|n| app.sites.sites.iter().position(|s| s.display_path() == n));
        match site {
            Some(n) => {
                let mut list = of_site(&app.sites.sites[n]);
                for b in from_paths(&v, true) {
                    if !list.iter().any(|x| x.remote == b.remote) {
                        list.push(b);
                    }
                }
                set_site(&mut app.sites.sites[n], &list);
                sites_changed = true;
            }
            None => {
                for b in from_paths(&v, k.starts_with("site:")) {
                    if !global.contains(&b) {
                        global.push(b);
                    }
                }
            }
        }
        app.settings.ini.set("Bookmarks", &k, "");
    }
    if sites_changed {
        app.save_sites();
    }
    bm_set_global(app, &global);
}

fn bm_store(app: &mut App, d: &BmDlg, site: Option<usize>) {
    let mut b = d.b.clone();
    b.name = b.name.trim().to_string();
    let global = d.edit.map(|(g, _)| g).unwrap_or(d.global) || site.is_none();
    let mut list = match site {
        Some(n) if !global => crate::bookmarks::of_site(&app.sites.sites[n]),
        _ => bm_global(app),
    };
    match d.edit {
        Some((_, k)) if k < list.len() => list[k] = b,
        _ => list.push(b),
    }
    match site {
        Some(n) if !global => {
            crate::bookmarks::set_site(&mut app.sites.sites[n], &list);
            app.save_sites();
        }
        _ => bm_set_global(app, &list),
    }
}

/// Erklärung unter der Frage.
fn input_prompt(kind: &InputKind) -> String {
    tr(match kind {
        InputKind::Rename(..) | InputKind::TransferAs(..) | InputKind::QueueRename(..) => "Enter the new name:",
        InputKind::Move(..) | InputKind::QueueMove(..) => "Enter the target folder:",
        InputKind::Mkdir(_) => "Enter the name of the new folder:",
        InputKind::NewFile(_) => "Enter the name of the new file:",
        InputKind::Raw(_) | InputKind::QueueRaw(_) => "Enter the command to send to the server:",
        InputKind::ManualGet(_) => "Enter the path of the file on the server:",
        InputKind::Find(_) => "Enter the name or part of the name to find:",
        InputKind::Mask(_) => "Enter a mask, for example *.txt:",
        InputKind::SpeedDown | InputKind::SpeedUp => "Enter the limit in KB/s:",
        InputKind::NewGroup => "Enter the name of the new group:",
        InputKind::SaveQueue => "Enter a name for the queue:",
        InputKind::QueueChmod(..) => "Enter the permissions as an octal number, for example 644:",
    })
}

fn input_art(kind: &InputKind) -> Art {
    match kind {
        InputKind::Rename(..) | InputKind::TransferAs(_, false, _) => Art::Rename,
        InputKind::Move(..) => Art::Move,
        InputKind::Mkdir(_) | InputKind::NewGroup => Art::FolderAdd,
        InputKind::NewFile(_) => Art::New,
        InputKind::Raw(_) => Art::Terminal,
        InputKind::ManualGet(_) => Art::Download,
        InputKind::Find(_) => Art::Search,
        InputKind::Mask(_) => Art::SelectAll,
        InputKind::SpeedDown | InputKind::SpeedUp => Art::Speed,
        InputKind::SaveQueue => Art::Disk,
        InputKind::TransferAs(_, true, _) | InputKind::QueueRename(..) | InputKind::QueueMove(..) | InputKind::QueueChmod(..) | InputKind::QueueRaw(_) => Art::QueueAdd,
    }
}

fn input_title(kind: &InputKind) -> String {
    match kind {
        InputKind::Rename(..) => tr("Rename"),
        InputKind::Move(..) => tr("Move to folder"),
        InputKind::Mkdir(_) => tr("Make Folder"),
        InputKind::NewFile(_) => tr("New File"),
        InputKind::Raw(_) => tr("Send command (QUOTE)"),
        InputKind::ManualGet(_) => tr("Manual Get"),
        InputKind::Find(_) => tr("Find"),
        InputKind::Mask(_) => tr("Mask Select"),
        InputKind::SpeedDown => format!("{} - {} (KB/s, 0 = {})", tr("Speed Limits"), tr("Download"), tr("Off")),
        InputKind::SpeedUp => format!("{} - {} (KB/s, 0 = {})", tr("Speed Limits"), tr("Upload"), tr("Off")),
        InputKind::NewGroup => tr("New Group"),
        InputKind::SaveQueue => tr("Save Queue"),
        InputKind::TransferAs(_, false, _) => tr("Transfer As"),
        InputKind::TransferAs(_, true, _) => tr("Queue As"),
        InputKind::QueueRename(..) => format!("{} - {}", tr("Add to Queue"), tr("Rename")),
        InputKind::QueueMove(..) => format!("{} - {}", tr("Add to Queue"), tr("Move to folder")),
        InputKind::QueueChmod(..) => format!("{} - CHMOD", tr("Add to Queue")),
        InputKind::QueueRaw(_) => format!("{} - {}", tr("Add to Queue"), tr("Send command (QUOTE)")),
    }
}

fn apply_input(app: &mut App, kind: InputKind, value: String, actions: &mut Vec<Action>) {
    let value = value.trim().to_string();
    match kind {
        InputKind::Rename(i, old) => {
            if value.is_empty() || value == old {
                return;
            }
            if app.panes[i].is_remote() {
                app.panes[i].send(Cmd::Rename(old, value));
            } else {
                let dir = PathBuf::from(&app.panes[i].path);
                if let Err(e) = std::fs::rename(dir.join(&old), dir.join(&value)) {
                    app.log(LogKind::Error, e.to_string());
                }
                actions.push(Action::Refresh(i));
            }
        }
        InputKind::TransferAs(i, queue, old) => {
            if !value.is_empty() {
                app.transfer_as(i, queue, &old, &value);
            }
        }
        InputKind::QueueRename(i, old, is_dir) => {
            if value.is_empty() || value == old {
                return;
            }
            let p = &app.panes[i];
            let to = if p.is_remote() { crate::remote::remote_join(&p.path, &value) } else { format!("{}\\{value}", p.path.trim_end_matches('\\')) };
            app.queue_op(i, &old, is_dir, crate::remote::QueueOp::Rename(to));
        }
        InputKind::QueueMove(i, names) => {
            if value.is_empty() {
                return;
            }
            for (n, d) in names {
                app.queue_op(i, &n, d, crate::remote::QueueOp::Move(value.clone()));
            }
        }
        InputKind::QueueChmod(i, names) => {
            let Ok(mode) = u32::from_str_radix(&value, 8) else {
                app.log(LogKind::Error, format!("CHMOD: {value}"));
                return;
            };
            for (n, d) in names {
                app.queue_op(i, &n, d, crate::remote::QueueOp::Chmod(mode));
            }
        }
        InputKind::QueueRaw(i) => {
            if !value.is_empty() {
                let path = app.panes[i].path.clone();
                let id = app.next_id;
                app.next_id += 1;
                let site = app.site_of_pane(i);
                let pid = app.panes[i].id;
                let op = crate::remote::QueueOp::Raw(value.clone());
                app.queue.push(crate::app::QueueItem { id, kind: crate::app::QKind::Op(op.clone()), name: value.clone(), src_pane: pid, dst_pane: pid, src: path, dst: op.label(), size: 0, is_dir: false, status: crate::app::QStatus::Pending, remark: String::new(), src_site: site.clone(), dst_site: site });
            }
        }
        InputKind::Move(i, names) => {
            if value.is_empty() || value == app.panes[i].path {
                return;
            }
            // Einstellungen > Bestätigungen > "Dateien/Ordner verschieben"
            if app.opt("confirm/Move", true) {
                let text = format!("{} ({}) -> {value}?", tr("Move"), names.len());
                actions.push(Action::Open(Dialog::Confirm { text, then: Box::new(Action::MoveNow(i, names, value)) }));
            } else {
                actions.push(Action::MoveNow(i, names, value));
            }
        }
        InputKind::Mkdir(i) => {
            if value.is_empty() {
                return;
            }
            let enter = app.opt("main/EnterAfterMkd", false);
            if app.panes[i].is_remote() {
                app.panes[i].send(Cmd::Mkdir(value.clone()));
                if enter {
                    app.panes[i].send(Cmd::Cd(value));
                }
            } else {
                let target = Path::new(&app.panes[i].path).join(&value);
                if let Err(e) = std::fs::create_dir_all(&target) {
                    app.log(LogKind::Error, e.to_string());
                }
                if enter {
                    actions.push(Action::GoPath(i, target.to_string_lossy().into_owned()));
                } else {
                    actions.push(Action::Refresh(i));
                }
            }
        }
        InputKind::NewFile(i) => {
            if value.is_empty() {
                return;
            }
            if app.panes[i].is_remote() {
                app.panes[i].send(Cmd::NewFile(value));
            } else {
                let dir = PathBuf::from(&app.panes[i].path);
                if let Err(e) = crate::app::create_local_file(&dir, &value) {
                    app.log(LogKind::Error, format!("{value}: {e}"));
                }
                actions.push(Action::Refresh(i));
            }
        }
        InputKind::Raw(i) => {
            let target = if app.panes[i].connected() { i } else { 1 - i };
            // Preferences > Options: ";" separates raw commands.
            let parts: Vec<String> = if app.opt("main/RawSemicolon", false) { value.split(';').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect() } else { vec![value] };
            for c in parts {
                if !c.is_empty() {
                    app.panes[target].send(Cmd::Raw(c));
                }
            }
        }
        InputKind::ManualGet(i) => {
            // Queue a remote path for download into the local pane.
            let ri = if app.panes[i].connected() { i } else { 1 - i };
            let li = 1 - ri;
            if !app.panes[ri].connected() || app.panes[li].is_remote() || value.is_empty() {
                return;
            }
            let remote = if value.starts_with('/') { value.clone() } else { crate::remote::remote_join(&app.panes[ri].path, &value) };
            let name = remote.rsplit('/').next().unwrap_or("file").to_string();
            let id = app.next_id;
            app.next_id += 1;
            app.queue.push(crate::app::QueueItem {
                id,
                kind: crate::app::QKind::Download,
                name: name.clone(),
                src_pane: app.panes[ri].id,
                dst_pane: app.panes[li].id,
                src: remote,
                dst: format!("{}\\{}", app.panes[li].path, crate::remote::local_name(&name)),
                size: 0,
                is_dir: false,
                status: crate::app::QStatus::Pending,
                remark: String::new(),
                src_site: app.site_of_pane(ri),
                dst_site: String::new(),
            });
            app.queue_running = true;
        }
        InputKind::Find(i) => {
            app.find_text = value;
            find_next(app, i);
        }
        InputKind::Mask(i) => {
            let p = &mut app.panes[i];
            let base = usize::from(p.has_parent());
            p.sel.clear();
            for (k, e) in p.entries.iter().enumerate() {
                if value.split(';').any(|m| files::wildcard(m.trim(), &e.name)) {
                    p.sel.insert(k + base);
                }
            }
        }
        InputKind::SpeedDown | InputKind::SpeedUp => {
            let (on, val) = if matches!(kind, InputKind::SpeedDown) { ("DSLOn", "DSL") } else { ("USLOn", "USL") };
            let n: u64 = value.parse().unwrap_or(0);
            app.settings.ini.set("main", on, if n > 0 { "1" } else { "0" });
            if n > 0 {
                app.settings.ini.set("main", val, n.to_string());
            }
            app.settings.save();
        }
        InputKind::NewGroup => {
            if !value.is_empty() {
                app.sites.groups.push(vec![value]);
                app.save_sites();
            }
        }
        InputKind::SaveQueue => {
            let dir = crate::queuefiles::dir(&app.paths.data_dir);
            if let Some(f) = crate::queuefiles::file_for(&dir, &value) {
                let _ = std::fs::create_dir_all(&dir);
                app.save_queue(&f);
                app.log(LogKind::Info, format!("{} {}", colon("Save Queue"), f.display()));
            }
        }
    }
}

fn find_next(app: &mut App, i: usize) {
    let needle = app.find_text.to_lowercase();
    if needle.is_empty() {
        return;
    }
    let p = &mut app.panes[i];
    let base = usize::from(p.has_parent());
    let n = p.entries.len();
    let start = p.focus.saturating_sub(base) + 1;
    for k in 0..n {
        let idx = (start + k) % n.max(1);
        if p.entries[idx].name.to_lowercase().contains(&needle) {
            p.sel.clear();
            p.sel.insert(idx + base);
            p.focus = idx + base;
            p.scroll_to = Some(idx + base);
            return;
        }
    }
}

pub fn delete_entries(app: &mut App, pane: usize, entries: Vec<FileEntry>) {
    if app.panes[pane].is_remote() {
        app.panes[pane].send(Cmd::Delete(entries));
        return;
    }
    let dir = PathBuf::from(&app.panes[pane].path);
    let paths: Vec<PathBuf> = entries.iter().map(|e| dir.join(&e.name)).collect();
    if let Err(e) = to_recycle_bin(&paths) {
        app.log(LogKind::Error, e);
    }
    app.refresh(pane);
}

/// Local deletes go to the Recycle Bin.
#[cfg(windows)]
fn to_recycle_bin(paths: &[PathBuf]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 { Ok(()) } else { Err(format!("Delete failed ({r})")) }
}

#[cfg(not(windows))]
fn to_recycle_bin(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        let r = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
        r.map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Site Manager
// ---------------------------------------------------------------------------------------

fn site_matches(s: &Site, q: &str) -> bool {
    q.is_empty() || s.name.to_lowercase().contains(q) || s.host.to_lowercase().contains(q) || s.groups.iter().any(|g| g.to_lowercase().contains(q))
}

/// Fenster der Seitenverwaltung: ziehbar, nie kleiner als früher, in der gemerkten Größe.
pub fn site_mgr_window(title: &str, saved: egui::Vec2) -> egui::Window<'static> {
    // Ziehbare Fenster ziehen den 1-px-Rahmen von der Größe ab, fixed_size tat das nicht.
    let frame = vec2(2.0, 2.0);
    crate::style::dialog_window(title)
        .id(egui::Id::new("site_manager"))
        .resizable(true)
        .min_size(crate::style::dialog_size(SITE_BODY) + frame)
        .default_size(crate::style::dialog_size(saved.max(SITE_BODY)) + frame)
}

/// Linke obere Ecke, damit ein Fenster der Größe `size` mittig in `screen` liegt; nie links
/// oder oberhalb des Hauptfensters.
pub fn centered_pos(screen: egui::Rect, size: egui::Vec2) -> egui::Pos2 {
    (screen.center() - size / 2.0).max(screen.min)
}

/// Inhaltsgröße, die gemerkt und beim nächsten Öffnen wieder als `saved` übergeben wird.
pub fn site_body_size(ui: &egui::Ui) -> egui::Vec2 {
    vec2(ui.available_width(), ui.available_height().max(420.0))
}

/// Abstand der Knöpfe vom rechten Rand, dort sitzt der Zieh-Griff.
const GRIP_W: f32 = 12.0;

/// Mindestbreite der Eigenschaften rechts, so breit braucht das Formular.
const SITE_PROPS_W: f32 = 471.0;

/// Knöpfe unten.
/// Passt die Knopfzeile der Seitenverwaltung nicht in die Breite, werden die Ränder in den Knöpfen schmaler.
fn fit_buttons(ui: &mut egui::Ui, texts: &[&str]) {
    let pad = ui.spacing().button_padding.x;
    let gap = ui.spacing().item_spacing.x;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let icon = 16.0 + ui.spacing().icon_spacing;
    let need: f32 = texts.iter().map(|t| {
        let w = ui.painter().layout_no_wrap(trd(t), font.clone(), egui::Color32::BLACK).size().x;
        (w + icon + 2.0 * pad).max(SITE_BTN.x) + gap
    }).sum();
    let over = need + GRIP_W - ui.available_width();
    if over > 0.0 {
        ui.spacing_mut().button_padding.x = (pad - over / (2.0 * texts.len() as f32)).max(1.0).floor();
    }
}

const SITE_BTN: egui::Vec2 = egui::Vec2::new(80.0, 26.0);

/// Innenfläche der Seitenverwaltung in Grundgröße.
pub const SITE_BODY: egui::Vec2 = egui::Vec2::new(679.0, 437.0);

/// Breite des Balkens zwischen Liste und Eigenschaften.
const SPLIT_W: f32 = 6.0;

/// Aufteilung in (Liste, Eigenschaften). `props_w` ist die gemerkte Breite rechts; wächst das
/// Fenster, bekommt die Liste den Zuwachs.
pub fn site_split(body_w: f32, props_w: f32) -> (f32, f32) {
    let room = body_w - SPLIT_W;
    let pw = props_w.min(room - 200.0).max(SITE_PROPS_W);
    (room - pw, pw)
}

/// Sichtbar, wenn weder der Ordner `parent` noch einer seiner Vorfahren zugeklappt ist.
/// Der leere Pfad ist "Fileject Sites".
pub fn tree_shown(parent: &[String], collapsed: &std::collections::HashSet<Vec<String>>) -> bool {
    (0..=parent.len()).all(|n| !collapsed.contains(&parent[..n].to_vec()))
}

pub fn encode_collapsed(set: &std::collections::HashSet<Vec<String>>) -> String {
    let mut list: Vec<&Vec<String>> = set.iter().collect();
    list.sort();
    serde_json::to_string(&list).unwrap_or_default()
}

pub fn decode_collapsed(text: &str) -> std::collections::HashSet<Vec<String>> {
    serde_json::from_str::<Vec<Vec<String>>>(text).map(|v| v.into_iter().collect()).unwrap_or_default()
}

fn tree_item(ui: &mut egui::Ui, depth: usize, selected: bool, icon: u8, text: &str) -> egui::Response {
    tree_row(ui, depth, selected, icon, text, None).0
}

/// Baumzeile; mit `fold = Some(offen)` ein Pfeil davor. Pfeilklick oder Doppelklick klappen um,
/// das zweite Feld meldet das.
fn tree_row(ui: &mut egui::Ui, depth: usize, selected: bool, icon: u8, text: &str, fold: Option<bool>) -> (egui::Response, bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), egui::Sense::click());
    let p = ui.painter();
    let x = r.left() + 18.0 + depth as f32 * 19.0;
    let mut toggled = false;
    if let Some(open) = fold {
        let c = egui::pos2(x - 8.0, r.center().y);
        let arrow = egui::Rect::from_center_size(c, vec2(14.0, 18.0));
        let hot = resp.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| arrow.contains(pos));
        let col = if hot { crate::style::pal().text } else { crate::style::pal().weak };
        let pts = if open {
            vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
        } else {
            vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
        };
        p.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        let on_arrow = resp.interact_pointer_pos().is_some_and(|pos| arrow.contains(pos));
        toggled = resp.double_clicked() || (resp.clicked() && on_arrow);
    }
    let ic = egui::Rect::from_min_size(egui::pos2(x, r.top() + 1.0), vec2(16.0, 16.0));
    match icon {
        _ if crate::style::modern() => {
            let art = match icon {
                0 => Art::Monitor,
                1 => Art::Folder,
                3 => Art::Terminal,
                4 => Art::Connect,
                5 => Art::Hosts,
                _ => Art::Host,
            };
            crate::iconui::paint(p, ic, art, true);
        }
        0 => crate::icons::computer(p, ic),
        1 | 4 | 5 => crate::icons::folder(p, ic),
        3 => crate::icons::file(p, ic, crate::style::pal().accent),
        _ => crate::icons::computer(p, ic),
    }
    let galley = p.layout_no_wrap(text.to_string(), egui::FontId::proportional(12.0), crate::style::pal().text);
    let tr_rect = egui::Rect::from_min_size(egui::pos2(x + 20.0, r.center().y - galley.size().y / 2.0), galley.size()).expand2(vec2(3.0, 1.0));
    if selected {
        p.rect(tr_rect, 0.0, crate::style::pal().select, egui::Stroke::new(1.0, crate::style::pal().select_border), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(tr_rect, 0.0, crate::style::pal().hover);
    }
    p.galley(tr_rect.min + vec2(3.0, 1.0), galley, crate::style::pal().text);
    let name = text.to_string();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, name.clone()));
    (resp, toggled)
}

fn commit(app: &mut App, m: &mut SiteMgr) {
    if !m.dirty {
        return;
    }
    match m.sel {
        TreeSel::Site(k) if k < app.sites.sites.len() => app.sites.sites[k] = m.edit.clone(),
        TreeSel::Site(_) => {
            app.sites.sites.push(m.edit.clone());
            m.sel = TreeSel::Site(app.sites.sites.len() - 1);
        }
        _ => {}
    }
    app.save_sites();
    m.dirty = false;
    app.convert_key_for_putty(&m.edit.key_file, &m.edit.key_pass);
}

/// Auswahl im Seitenbaum wechseln; eine Seite wird als "zuletzt benutzt" gemerkt.
fn site_select(app: &mut App, m: &mut SiteMgr, to: TreeSel) {
    if let TreeSel::Site(k) = to {
        if let Some(s) = app.sites.sites.get(k) {
            m.edit = s.clone();
            app.settings.ini.set("SiteManager", "LastSite", s.display_path());
        }
    }
    m.sel = to;
}

/// Klick im Baum. Mit ungespeicherten Änderungen und Einstellungen > Bestätigungen >
/// "Seitenänderungen speichern" erst nachfragen, sonst still speichern.
fn site_goto(app: &mut App, m: &mut SiteMgr, to: TreeSel) {
    if to == m.sel {
        return;
    }
    if m.dirty && app.opt("confirm/SaveSite", true) {
        m.ask_save = Some(SiteNext::Select(to));
        return;
    }
    commit(app, m);
    site_select(app, m, to);
}

/// Rückfrage "Änderungen speichern?" mit Ja, Nein, Abbrechen. true: Seitenverwaltung schließen.
fn site_save_prompt(app: &mut App, ctx: &egui::Context, m: &mut SiteMgr) -> bool {
    let Some(next) = m.ask_save.take() else {
        return false;
    };
    // Some(Some(true)) Ja, Some(Some(false)) Nein, Some(None) Abbrechen
    let mut answer: Option<Option<bool>> = None;
    crate::style::modal(egui::Id::new("site_save")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Disk, "Fileject", true, |ui| {
            ui.set_width(380.0);
            ui.label(tr("Save changes to this site?"));
            ui.label(egui::RichText::new(&m.edit.name).strong());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(mi(Art::Check, tr("&Yes"))).clicked() {
                    answer = Some(Some(true));
                }
                if ui.add(mi(Art::Cancel, tr("&No"))).clicked() {
                    answer = Some(Some(false));
                }
                if ui.add(mi(Art::Cancel, tr("&Cancel"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(None);
                }
            });
        });
        if x {
            answer = Some(None);
        }
    });
    let save = match answer {
        None => {
            m.ask_save = Some(next);
            return false;
        }
        Some(None) => return false,
        Some(Some(save)) => save,
    };
    if save {
        commit(app, m);
    } else {
        m.dirty = false;
        if let TreeSel::Site(k) = m.sel {
            if let Some(s) = app.sites.sites.get(k) {
                m.edit = s.clone();
            }
        }
    }
    match next {
        SiteNext::Select(to) => {
            site_select(app, m, to);
            false
        }
        SiteNext::Close => true,
    }
}

fn site_manager(app: &mut App, ctx: &egui::Context, m: &mut SiteMgr, actions: &mut Vec<Action>) {
    // Drawn inside the main window: the window loop only gives the main window an accessibility
    // tree, and the site manager has to be readable by screen readers too.
    let mut close = false;
    let mut open = m.open;
    let mut cmd: Option<SiteCmd> = None;
    let screen = ctx.content_rect();
    let title = tr("Site Manager");
    let saved = vec2(app.settings.ini.get_num("SiteManager", "Width", SITE_BODY.x), app.settings.ini.get_num("SiteManager", "Height", SITE_BODY.y));
    let mut window = site_mgr_window(&title, saved).pivot(egui::Align2::LEFT_TOP);
    if !m.placed && m.sel == TreeSel::Root && app.opt("main/RememberSite", true) {
        // Einstellungen > Optionen > "Zuletzt benutzte Seite in der Seitenverwaltung merken"
        let last = app.settings.ini.get_or("SiteManager", "LastSite", "").to_string();
        if let Some(k) = app.sites.sites.iter().position(|s| s.display_path() == last) {
            site_select(app, m, TreeSel::Site(k));
            // Gruppen der Seite aufklappen, sonst wäre die Auswahl versteckt
            let g = app.sites.sites[k].groups.clone();
            app.site_collapsed.retain(|c| !g.starts_with(c));
        }
    }
    if !m.placed {
        // Bei jedem Öffnen mittig über dem Hauptfenster, danach frei verschiebbar
        let size = crate::style::dialog_size(saved.max(SITE_BODY));
        window = window.current_pos(centered_pos(screen, size));
        m.placed = true;
    }
    window
        .show(ctx, |ui| {
            let (_, x) = crate::style::dialog_body(ui, Art::Hosts, &title, true, |ui| {

            m.body = site_body_size(ui);
            let full_h = m.body.y;
            let body_h = full_h - 40.0;
            if m.props_w <= 0.0 {
                m.props_w = app.settings.ini.get_num("SiteManager", "PropsWidth", SITE_PROPS_W);
            }
            let body_w = ui.available_width();
            let (lw, pw) = site_split(body_w, m.props_w);
            let mut toggle: Option<Vec<String>> = None;
            let (left_r, sresp, right_r) = site_row(ui, lw, pw, body_h);
            {
                // Site list: wächst mit dem Fenster, die Eigenschaften bleiben gleich breit
                column_in(ui, left_r, |ui| {
                    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).show(ui, |ui| {
                        ui.set_min_size(vec2(lw - 4.0, body_h - 4.0));
                        ui.set_max_width(lw - 4.0);
                        let (hr, hresp) = ui.allocate_exact_size(vec2(lw - 4.0, 26.0), egui::Sense::hover());
                        let list_name = tr("Site List");
                        hresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Pane, true, list_name.clone()));
                        let p = ui.painter();
                        p.rect_filled(hr, 0.0, crate::style::pal().header);
                        p.text(hr.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, tr("Site List"), egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), crate::style::pal().text);
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                            lens(ui.painter(), r.center(), 2.2);
                            let r = ui.add(egui::TextEdit::singleline(&mut m.search).id_salt(("te", 776)).frame(crate::style::field_frame()).hint_text(format!("{}...", tr("Search"))).desired_width(lw - 44.0));
                            let name = tr("Search");
                            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name.clone()));
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().id_salt("sitetree").auto_shrink([false, false]).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if tree_item(ui, 0, m.sel == TreeSel::MyComputer, 0, &tr("My Computer")).clicked() {
                                site_goto(app, m, TreeSel::MyComputer);
                            }
                            if tree_item(ui, 0, m.sel == TreeSel::Quick, 4, &tr("Quick Connect")).clicked() {
                                site_goto(app, m, TreeSel::Quick);
                            }
                            let q = m.search.to_lowercase();
                            // Bei einer Suche alles aufgeklappt, sonst wären Treffer versteckt
                            let collapsed = if q.is_empty() { app.site_collapsed.clone() } else { Default::default() };
                            let open = |g: &[String]| !collapsed.contains(&g.to_vec());
                            let (rr, rt) = tree_row(ui, 0, m.sel == TreeSel::Root, 5, "Fileject Sites", Some(open(&[])));
                            if rr.clicked() {
                                site_goto(app, m, TreeSel::Root);
                            }
                            if rt {
                                toggle = Some(Vec::new());
                            }
                            let mut groups = app.sites.groups.clone();
                            groups.sort();
                            for g in &groups {
                                if !q.is_empty() && !app.sites.sites.iter().any(|s| s.groups.starts_with(g) && site_matches(s, &q)) {
                                    continue;
                                }
                                if !tree_shown(&g[..g.len() - 1], &collapsed) {
                                    continue;
                                }
                                let sel = m.sel == TreeSel::Group(g.clone());
                                let (gr, gt) = tree_row(ui, g.len(), sel, 1, g.last().unwrap(), Some(open(g)));
                                if gt {
                                    toggle = Some(g.clone());
                                }
                                if gr.clicked() || gr.secondary_clicked() {
                                    site_goto(app, m, TreeSel::Group(g.clone()));
                                }
                                gr.context_menu(|ui| {
                                    if ui.add(mi(Art::Rename, tr("Rename"))).clicked() {
                                        cmd = Some(SiteCmd::Rename(TreeSel::Group(g.clone())));
                                    }
                                    if ui.add(mi(Art::Delete, tr("Delete"))).clicked() {
                                        cmd = Some(SiteCmd::Delete(TreeSel::Group(g.clone())));
                                    }
                                });
                                let shown = tree_shown(g, &collapsed);
                                let mut idx: Vec<usize> = (0..app.sites.sites.len()).filter(|&k| shown && &app.sites.sites[k].groups == g && site_matches(&app.sites.sites[k], &q)).collect();
                                idx.sort_by_key(|&k| app.sites.sites[k].name.to_lowercase());
                                for k in idx {
                                    let r = tree_item(ui, g.len() + 1, m.sel == TreeSel::Site(k), 2, &app.sites.sites[k].name.clone());
                                    site_menu(&r, k, &groups, &mut cmd);
                                    if r.clicked() || r.secondary_clicked() {
                                        site_goto(app, m, TreeSel::Site(k));
                                    }
                                    if r.double_clicked() {
                                        actions.push(Action::Connect(m.target.unwrap_or_else(|| default_target(app)), app.sites.sites[k].clone()));
                                        close = true;
                                    }
                                }
                            }
                            let shown = tree_shown(&[], &collapsed);
                            let mut idx: Vec<usize> = (0..app.sites.sites.len()).filter(|&k| shown && app.sites.sites[k].groups.is_empty() && site_matches(&app.sites.sites[k], &q)).collect();
                            idx.sort_by_key(|&k| app.sites.sites[k].name.to_lowercase());
                            for k in idx {
                                let r = tree_item(ui, 1, m.sel == TreeSel::Site(k), 2, &app.sites.sites[k].name.clone());
                                site_menu(&r, k, &groups, &mut cmd);
                                if r.clicked() || r.secondary_clicked() {
                                    site_goto(app, m, TreeSel::Site(k));
                                }
                                if r.double_clicked() {
                                    actions.push(Action::Connect(m.target.unwrap_or_else(|| default_target(app)), app.sites.sites[k].clone()));
                                    close = true;
                                }
                            }
                            if m.sel == TreeSel::Site(usize::MAX) {
                                tree_item(ui, 1, true, 2, &m.edit.name.clone());
                            }
                        });
                    });
                });
                // Balken zum Verschieben der Grenze zwischen Liste und Eigenschaften
                let sr = sresp.rect;
                if sresp.hovered() || sresp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().rect_filled(sr.shrink2(vec2(1.0, 0.0)), 0.0, crate::style::pal().hover);
                }
                if sresp.dragged() {
                    m.props_w = site_split(body_w, pw - sresp.drag_delta().x).1;
                }
                // Properties
                column_in(ui, right_r, |ui| {
                    if matches!(m.sel, TreeSel::Site(_)) {
                        site_tabs(app, ui, m, actions);
                    } else {
                        // Die Reiter bleiben sichtbar, auch wenn nichts gewählt ist.
                        tab_strip(ui, m, ConnType::Ftp);
                        ui.add_space(30.0);
                        let (n, g) = (app.sites.sites.len(), app.sites.groups.len());
                        ui.label(format!("{} {}", colon("Total Sites"), n));
                        ui.label(format!("{} {}", colon("Total Groups"), g));
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("{} {}", colon("Data Folder"), app.paths.file("sites.json").display())).weak());
                    }
                });
            }
            if let Some(g) = toggle {
                if !app.site_collapsed.remove(&g) {
                    app.site_collapsed.insert(g);
                }
                app.settings.ini.set("SiteManager", "Collapsed", encode_collapsed(&app.site_collapsed));
                app.settings.save();
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let group_of_sel = match &m.sel {
                    TreeSel::Group(g) => g.clone(),
                    TreeSel::Site(_) => m.edit.groups.clone(),
                    _ => Vec::new(),
                };
                fit_buttons(ui, &["New &Site", "New &Group", "Delete", "&Apply", "&Connect", "&Close"]);
                if ui.add_sized(SITE_BTN, bt(Art::Add, tr("New &Site"))).clicked() {
                    commit(app, m);
                    let mut s = Site { groups: group_of_sel.clone(), name: tr("New &Site"), ..Site::default() };
                    s.other.push(("created".into(), format!("{:.10}", ole_now())));
                    app.sites.sites.push(s.clone());
                    m.sel = TreeSel::Site(app.sites.sites.len() - 1);
                    m.edit = s;
                    m.dirty = false;
                    m.tab = 0;
                    app.save_sites();
                }
                if ui.add_sized(SITE_BTN, bt(Art::FolderAdd, tr("New &Group"))).clicked() {
                    commit(app, m);
                    actions.push(Action::Open(Dialog::input(InputKind::NewGroup, "")));
                }
                if ui.add_sized(SITE_BTN, bt(Art::Delete, tr("Delete"))).clicked() {
                    cmd = Some(SiteCmd::Delete(m.sel.clone()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Rechts Platz für den Zieh-Griff in der Ecke
                    ui.add_space(GRIP_W);
                    if ui.add_sized(SITE_BTN, bt(Art::Exit, tr("&Close"))).clicked() {
                        if m.dirty && app.opt("confirm/SaveSite", true) {
                            m.ask_save = Some(SiteNext::Close);
                        } else {
                            commit(app, m);
                            close = true;
                        }
                    }
                    let can_connect = matches!(m.sel, TreeSel::Site(_)) && !m.edit.host.is_empty();
                    if ui.add_enabled(can_connect, bt(Art::Connect, tr("&Connect")).min_size(SITE_BTN)).clicked() {
                        commit(app, m);
                        actions.push(Action::Connect(m.target.unwrap_or_else(|| default_target(app)), m.edit.clone()));
                        close = true;
                    }
                    if ui.add_enabled(m.dirty, bt(Art::Check, tr("&Apply")).min_size(SITE_BTN)).clicked() {
                        commit(app, m);
                    }
                });
            });
            });
            if x {
                open = false;
            }
        });
    if let Some(c) = cmd {
        site_cmd(app, m, c, actions, &mut close);
    }
    let busy = m.confirm_delete.is_some() || m.rename.is_some() || m.skip_edit.is_some() || m.ask_save.is_some();
    site_confirm_delete(app, ctx, m);
    site_rename(app, ctx, m);
    site_skip(ctx, m);
    // X und Escape: ohne Rückfrage wie bisher verwerfen
    if !open || (!busy && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
        if m.dirty && app.opt("confirm/SaveSite", true) {
            m.ask_save = Some(SiteNext::Close);
        } else {
            close = true;
        }
    }
    if site_save_prompt(app, ctx, m) {
        close = true;
    }
    if close {
        m.open = false;
        remember_site_mgr_size(&mut app.settings.ini, m);
        app.settings.save();
    }
}

/// Größe der Seitenverwaltung für das nächste Öffnen merken (beim Schließen und beim Beenden).
pub fn remember_site_mgr_size(ini: &mut crate::data::Ini, m: &SiteMgr) {
    if m.body.x <= 0.0 || m.body.y <= 0.0 {
        return;
    }
    ini.set("SiteManager", "Width", format!("{}", m.body.x.round()));
    ini.set("SiteManager", "Height", format!("{}", m.body.y.round()));
    if m.props_w > 0.0 {
        ini.set("SiteManager", "PropsWidth", format!("{}", m.props_w.round()));
    }
}

fn site_menu(r: &egui::Response, k: usize, groups: &[Vec<String>], cmd: &mut Option<SiteCmd>) {
    r.context_menu(|ui| {
        if ui.add(mi(Art::Connect, tr("Connect"))).clicked() {
            *cmd = Some(SiteCmd::Connect(k));
        }
        ui.separator();
        if ui.add(mi(Art::Copy, tr("Copy"))).clicked() {
            *cmd = Some(SiteCmd::Copy(k));
        }
        if ui.add(mi(Art::Rename, tr("Rename"))).clicked() {
            *cmd = Some(SiteCmd::Rename(TreeSel::Site(k)));
        }
        sub(ui, Art::Move, tr("Move"), |ui| {
            if ui.add(mi(Art::Hosts, "Fileject Sites")).clicked() {
                *cmd = Some(SiteCmd::Move(k, Vec::new()));
            }
            for g in groups {
                if ui.add(mi(Art::Folder, g.join(" \u{203a} "))).clicked() {
                    *cmd = Some(SiteCmd::Move(k, g.clone()));
                }
            }
        });
        ui.separator();
        if ui.add(mi(Art::Link, tr("URL"))).clicked() {
            *cmd = Some(SiteCmd::Url(k, false));
        }
        if ui.add(mi(Art::Key, tr("URL (with password)"))).clicked() {
            *cmd = Some(SiteCmd::Url(k, true));
        }
        if ui.add(mi(Art::AppWindow, tr("Desktop shortcut"))).clicked() {
            *cmd = Some(SiteCmd::Shortcut(k));
        }
        ui.separator();
        if ui.add(mi(Art::Delete, tr("Delete"))).clicked() {
            *cmd = Some(SiteCmd::Delete(TreeSel::Site(k)));
        }
    });
}

fn site_cmd(app: &mut App, m: &mut SiteMgr, c: SiteCmd, actions: &mut Vec<Action>, close: &mut bool) {
    match c {
        SiteCmd::Connect(k) => {
            commit(app, m);
            if let Some(s) = app.sites.sites.get(k).cloned() {
                actions.push(Action::Connect(m.target.unwrap_or_else(|| default_target(app)), s));
                *close = true;
            }
        }
        SiteCmd::Copy(k) => {
            commit(app, m);
            let Some(mut s) = app.sites.sites.get(k).cloned() else { return };
            let base = s.name.clone();
            let mut n = 2;
            s.name = format!("{base} ({n})");
            while app.sites.sites.iter().any(|x| x.groups == s.groups && x.name == s.name) {
                n += 1;
                s.name = format!("{base} ({n})");
            }
            // Statistiken gehören zur alten Seite.
            s.other.retain(|(key, _)| !matches!(key.as_str(), "Connections" | "LastConnect" | "StatUp" | "StatDown" | "StatFxpUp" | "StatFxpDown" | "ID"));
            app.sites.sites.push(s.clone());
            m.sel = TreeSel::Site(app.sites.sites.len() - 1);
            m.edit = s;
            m.dirty = false;
            app.save_sites();
        }
        SiteCmd::Rename(sel) => {
            commit(app, m);
            let name = match &sel {
                TreeSel::Site(k) => app.sites.sites.get(*k).map(|s| s.name.clone()),
                TreeSel::Group(g) => g.last().cloned(),
                _ => None,
            };
            if let Some(n) = name {
                m.rename = Some((sel, n));
            }
        }
        SiteCmd::Move(k, g) => {
            commit(app, m);
            if let Some(s) = app.sites.sites.get_mut(k) {
                s.groups = g;
                if m.sel == TreeSel::Site(k) {
                    m.edit = s.clone();
                }
                app.save_sites();
            }
        }
        SiteCmd::Url(k, with_pass) => {
            if let (Some(s), Some(ctx)) = (app.sites.sites.get(k), crate::style::CTX.get()) {
                ctx.copy_text(s.url(with_pass));
            }
        }
        SiteCmd::Shortcut(k) => {
            commit(app, m);
            let Some(s) = app.sites.sites.get(k).cloned() else { return };
            let made = (|| {
                let desk = crate::shortcut::desktop().ok_or_else(|| tr("Desktop not found"))?;
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let lnk = crate::shortcut::free_path(&desk, &crate::shortcut::file_name(&s.name));
                crate::shortcut::create(&lnk, &exe, &crate::shortcut::args_for(&s.link_path()), &format!("Fileject: {}", s.display_path()))?;
                Ok::<_, String>(lnk)
            })();
            match made {
                Ok(lnk) => app.log(LogKind::Success, format!("{} {}", colon("Desktop shortcut"), lnk.display())),
                Err(e) => app.log(LogKind::Error, format!("{} {e}", colon("Desktop shortcut"))),
            }
        }
        SiteCmd::Delete(sel) => {
            if matches!(sel, TreeSel::Group(_)) || matches!(sel, TreeSel::Site(k) if k < app.sites.sites.len()) {
                m.confirm_delete = Some(sel);
            }
        }
    }
}

fn site_confirm_delete(app: &mut App, ctx: &egui::Context, m: &mut SiteMgr) {
    let Some(sel) = m.confirm_delete.clone() else { return };
    let what = match &sel {
        TreeSel::Site(k) => app.sites.sites.get(*k).map(|s| s.display_path()).unwrap_or_default(),
        TreeSel::Group(g) => {
            let n = app.sites.sites.iter().filter(|s| s.groups.starts_with(g)).count();
            format!("{} ({n} {})", g.join(" - "), tr("Sites"))
        }
        _ => String::new(),
    };
    let result = crate::style::task_dialog(ctx, "site_delete", &tr("Delete"), TaskIcon::Question, &tr("Delete the selection?"), &[what], &[tr("&Yes"), tr("&No")], 1).map(|k| k == 0);
    match result {
        Some(true) => {
            match sel {
                TreeSel::Site(k) if k < app.sites.sites.len() => {
                    app.sites.sites.remove(k);
                }
                TreeSel::Group(g) => {
                    app.sites.sites.retain(|s| !s.groups.starts_with(&g));
                    app.sites.groups.retain(|x| !x.starts_with(&g));
                }
                _ => {}
            }
            m.sel = TreeSel::Root;
            m.dirty = false;
            app.save_sites();
            m.confirm_delete = None;
        }
        Some(false) => m.confirm_delete = None,
        None => {}
    }
}

fn site_rename(app: &mut App, ctx: &egui::Context, m: &mut SiteMgr) {
    let Some((sel, mut name)) = m.rename.take() else { return };
    let mut result = None;
    crate::style::modal(egui::Id::new("site_rename")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Rename, &tr("Rename"), true, |ui| {
            ui.set_width(380.0);
            let r = ui.add(egui::TextEdit::singleline(&mut name).id_salt("site_rename_te").frame(crate::style::field_frame()).desired_width(f32::INFINITY));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                result = Some(true);
            } else if !r.has_focus() && ui.memory(|mm| mm.focused().is_none()) {
                r.request_focus();
            }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_sized(vec2(84.0, 24.0), bt(Art::Cancel, tr("&Cancel"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    result = Some(false);
                }
                if ui.add_sized(vec2(84.0, 24.0), bt(Art::Check, "OK")).clicked() {
                    result = Some(true);
                }
            });
        });
        if x {
            result = Some(false);
        }
    });
    let new = name.trim().replace(['\u{7f}', '\u{1e}'], "");
    match result {
        Some(true) if !new.is_empty() => {
            match &sel {
                TreeSel::Site(k) => {
                    if let Some(s) = app.sites.sites.get_mut(*k) {
                        s.name = new;
                        if m.sel == sel {
                            m.edit = s.clone();
                        }
                    }
                }
                TreeSel::Group(g) => {
                    let mut ng = g.clone();
                    *ng.last_mut().unwrap() = new;
                    let depth = g.len();
                    let swap = |x: &mut Vec<String>| {
                        if x.starts_with(g) {
                            x.splice(..depth, ng.iter().cloned());
                        }
                    };
                    for s in app.sites.sites.iter_mut() {
                        swap(&mut s.groups);
                    }
                    for x in app.sites.groups.iter_mut() {
                        swap(x);
                    }
                    if m.sel == sel {
                        m.sel = TreeSel::Group(ng.clone());
                    }
                    if m.edit.groups.starts_with(g) {
                        swap(&mut m.edit.groups);
                    }
                }
                _ => {}
            }
            app.save_sites();
        }
        Some(_) => {}
        None => m.rename = Some((sel, name)),
    }
}

/// Die Reiter einer Seite: SSL only for FTPS, SFTP instead of FTP.
fn site_tab_list(t: ConnType) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![("&General", "general"), ("Options", "options"), ("Connection", "connection"), ("Transfer", "transfer")];
    if t.is_dav() {
        v.push(("WebDAV", "webdav"));
    } else if t == ConnType::Sftp {
        v.push(("SFTP", "sftp"));
    } else {
        v.push(("FTP", "ftp"));
    }
    if matches!(t, ConnType::FtpImplicit | ConnType::FtpAuthSsl | ConnType::FtpAuthTls) {
        v.push(("SSL", "ssl"));
    }
    v.push(("Bookmarks", "bookmarks"));
    v.push(("Statistics", "stats"));
    v
}

fn tab_strip(ui: &mut egui::Ui, m: &mut SiteMgr, t: ConnType) {
    let tabs = site_tab_list(t);
    if m.tab >= tabs.len() {
        m.tab = 0;
    }
    let name = |label: &str| if ["FTP", "SFTP", "SSL", "WebDAV"].contains(&label) { label.to_string() } else { tr(label) };
    // Innenabstand so, dass alle Reiter in eine Zeile passen (FTPS hat acht)
    let text_w: f32 = tabs.iter().map(|(l, _)| ui.painter().layout_no_wrap(name(l), egui::FontId::proportional(12.0), crate::style::pal().text).size().x).sum();
    // je Reiter ein Pixel für das Runden der Textbreite, sonst schiebt die Zeile die Seite aus dem Fenster
    let pad = ((ui.available_width() - text_w - 2.0 - tabs.len() as f32) / (2.0 * tabs.len() as f32)).clamp(2.0, ui.spacing().button_padding.x);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().button_padding.x = pad;
        for (k, (label, _)) in tabs.iter().enumerate() {
            let sel = m.tab == k;
            let t = name(label);
            let b = egui::Button::new(RichText::new(&t).size(12.0))
                .fill(if sel { crate::style::pal().page_bg } else if crate::style::modern() { crate::style::pal().strip } else { crate::style::pal().bg })
                .stroke(egui::Stroke::new(1.0, if sel { crate::style::pal().border } else { crate::style::pal().line }))
                .corner_radius(0.0);
            let r = ui.add(b);
            if sel && crate::style::modern() {
                frameject::look::mark(ui.painter(), r.rect, crate::style::tokens());
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, sel, t.clone()));
            if r.clicked() {
                m.tab = k;
            }
        }
    });
}

/// Zeile der Seitenverwaltung: Rechtecke für Liste und Eigenschaften, dazwischen der Balken
/// (als Response zum Ziehen).
pub fn site_row(ui: &mut egui::Ui, lw: f32, pw: f32, h: f32) -> (egui::Rect, egui::Response, egui::Rect) {
    // Eine Fläche für die ganze Zeile, selbst aufgeteilt: keine Abstände dazwischen, die das
    // ziehbare Fenster in jedem Bild ein Stück wachsen ließen.
    let (row, _) = ui.allocate_exact_size(vec2(lw + SPLIT_W + pw, h), egui::Sense::hover());
    let left = egui::Rect::from_min_size(row.min, vec2(lw, h));
    let bar = egui::Rect::from_min_size(left.right_top(), vec2(SPLIT_W, h));
    let right = egui::Rect::from_min_size(bar.right_top(), vec2(pw, h));
    let resp = ui.interact(bar, ui.id().with("site_split"), egui::Sense::drag());
    (left, resp, right)
}

/// Inhalt in ein schon angelegtes Rechteck zeichnen, abgeschnitten an dessen Rand.
pub fn column_in<R>(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut child)
}

/// Seite unter den Reitern, füllt den Platz genau aus. Mehr als verfügbar darf sie nicht
/// verlangen, sonst wächst das ziehbare Fenster in jedem Bild ein Stück.
fn site_page<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let frame = egui::Frame::new().fill(crate::style::pal().page_bg).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).inner_margin(10.0);
    frame.show(ui, |ui| {
        // Immer die ganze Breite, auch wenn der Inhalt schmaler ist
        let room = ui.available_size();
        ui.set_min_size(vec2(room.x, room.y - frame.total_margin().sum().y));
        add(ui)
    })
}

fn site_tabs(app: &mut App, ui: &mut egui::Ui, m: &mut SiteMgr, actions: &mut Vec<Action>) {
    let t = m.edit.conn_type();
    tab_strip(ui, m, t);
    let kind = site_tab_list(t)[m.tab].1;
    site_page(ui, |ui| {
        let before = m.edit.clone();
        if kind == "general" {
            general_tab(app, ui, m);
        } else if kind == "webdav" {
            webdav_tab(ui, m);
        } else {
            let mut map: std::collections::HashMap<String, String> = m.edit.other.iter().cloned().collect();
            let spec = crate::prefs::site_tab(kind);
            let totals = crate::data::stat_totals(&app.settings.ini);
            let mut reset_totals = false;
            let edit = &mut m.edit;
            let reveal = app.opt("main/RevealPass", true);
            let trusted = &mut app.trusted;
            let mut changed_trust = false;
            let mut open_skip = false;
            let mut button = |act: &str| match act {
                "rules" => actions.push(Action::Open(Dialog::exists_rules())),
                "skiplist" => open_skip = true,
                _ => {}
            };
            let mut special = |ui: &mut egui::Ui, name: &str, v: &mut crate::prefs::Vals| match name {
                "datamode" => {
                    let cur = edit.passive();
                    let mut sel = match cur {
                        None => 0,
                        Some(true) => 1,
                        Some(false) => 2,
                    };
                    let labels = [tr("As in the settings"), tr("Passive Mode (PASV)"), tr("Active Mode (PORT)")];
                    egui::ComboBox::from_id_salt("dcm").width(ui.available_width().min(330.0) - 8.0).truncate().selected_text(labels[sel].clone()).show_ui(ui, |ui| {
                        for (i, l) in labels.iter().enumerate() {
                            ui.selectable_value(&mut sel, i, l.clone());
                        }
                    });
                    let new = match sel {
                        1 => Some(true),
                        2 => Some(false),
                        _ => None,
                    };
                    if new != cur {
                        edit.set_passive(new);
                    }
                }
                "servercert" => {
                    ui.horizontal(|ui| {
                        let known: Vec<String> = trusted.clone();
                        if ui.add_enabled(!known.is_empty(), bt(Art::View, tr("Display")).min_size(vec2(84.0, 24.0))).clicked() {
                            ui.ctx().copy_text(known.join("\n"));
                        }
                        if ui.add_enabled(!known.is_empty(), bt(Art::Undo, tr("Reset")).min_size(vec2(84.0, 24.0))).clicked() {
                            trusted.clear();
                            changed_trust = true;
                        }
                    });
                    ui.label(RichText::new(format!("{} {}", colon("Certificate"), trusted.len())).weak());
                }
                "keypass" => {
                    // Passphrase der Schlüsseldatei, nicht unter Allgemein
                    let pid = egui::Id::new("site_keypass_field");
                    let focused = ui.memory(|m| m.has_focus(pid));
                    let on = !edit.key_file.is_empty();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", tr("Passphrase")));
                        let te = egui::TextEdit::singleline(&mut edit.key_pass).id(pid).frame(crate::style::field_frame()).password(!(reveal && focused)).desired_width(ui.available_width() - 8.0);
                        ui.add_enabled(on, if on { te } else { te.hint_text(tr("Only with a key file (General tab)")) });
                    });
                    ui.add_space(4.0);
                }
                "bookmarks" => bookmarks_table(ui, v),
                "stats" => stats_table(ui, v, &totals, &mut reset_totals),
                _ => {}
            };
            let mut vals = crate::prefs::Vals { map: &mut map, global: true };
            crate::prefs::render(ui, &spec, &mut vals, &mut crate::prefs::Ctx { special: &mut special, button: &mut button, salt: kind });
            if changed_trust {
                app.save_trusted();
            }
            if open_skip {
                let own = map.get("SkipMasks").cloned().unwrap_or_default();
                m.skip_edit = Some(SkipDlg { rules: crate::skip::decode_list(&own), ..Default::default() });
            }
            if reset_totals {
                crate::data::stat_reset(&mut app.settings.ini, ole_now());
                app.settings.save();
            }
            let mut other: Vec<(String, String)> = map.into_iter().collect();
            other.sort();
            let mut old = m.edit.other.clone();
            old.sort();
            if other != old {
                m.edit.other = other;
            }
        }
        if m.edit != before {
            m.dirty = true;
        }
    });
}

/// Favourites of a site: title, remote path, local path; stored as "Bookmarks" in the site.
fn bookmarks_table(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    let raw = v.map.get("Bookmarks").cloned().unwrap_or_default();
    let mut rows: Vec<[String; 3]> = raw
        .split(";;")
        .filter(|r| !r.is_empty())
        .map(|r| {
            let mut it = r.split('|').map(str::to_string);
            [it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default()]
        })
        .collect();
    let mut changed = false;
    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(ui.available_height() - 6.0);
        egui::Frame::new().fill(crate::style::pal().header).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Bookmarks")).family(egui::FontFamily::Name("bold".into())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_tool(ui, Art::Delete, "\u{00d7}", &tr("Delete")) && !rows.is_empty() {
                        rows.pop();
                        changed = true;
                    }
                    if small_tool(ui, Art::Add, "+", &tr("&Add")) {
                        rows.push([tr("New Folder"), "/".into(), String::new()]);
                        changed = true;
                    }
                });
            });
        });
        egui::Grid::new("bm_grid").num_columns(3).striped(true).min_col_width(110.0).show(ui, |ui| {
            ui.label(tr("Caption"));
            ui.label(tr("Remote Path"));
            ui.label(tr("Local Path"));
            ui.end_row();
            for (n, r) in rows.iter_mut().enumerate() {
                for (c, cell) in r.iter_mut().enumerate() {
                    if ui.add(egui::TextEdit::singleline(cell).id_salt(("bm", n, c)).desired_width(130.0)).changed() {
                        changed = true;
                    }
                }
                ui.end_row();
            }
        });
    });
    if changed {
        let s: Vec<String> = rows.iter().map(|r| r.join("|")).collect();
        v.map.insert("Bookmarks".into(), s.join(";;"));
    }
}

/// Statistik: oben der gewählte Server, darunter die Summe über alle.
fn stats_table(ui: &mut egui::Ui, v: &mut crate::prefs::Vals, totals: &crate::data::StatTotals, reset_totals: &mut bool) {
    let get = |k: &str| v.map.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, b)| b.clone()).unwrap_or_default();
    let date = |k: &str| get(k).parse::<f64>().ok().map(ole_to_string).unwrap_or_default();
    let bytes = |k: &str| files::size_total(get(k).parse().unwrap_or(0));
    let rows = [
        (tr("Create Time"), date("created")),
        (tr("Last Connected"), date("LastConnect")),
        (tr("Total Connections"), get("Connections").parse::<u64>().unwrap_or(0).to_string()),
        (tr("Upload"), bytes("StatUp")),
        (tr("Download"), bytes("StatDown")),
        (tr("FXP Upload"), bytes("StatFxpUp")),
        (tr("FXP Download"), bytes("StatFxpDown")),
        (tr("Total"), files::size_total(["StatUp", "StatDown", "StatFxpUp", "StatFxpDown"].iter().map(|k| get(k).parse::<u64>().unwrap_or(0)).sum())),
    ];
    if stats_block(ui, "site", &tr("Selected Site"), &rows) {
        for k in ["Connections", "StatUp", "StatDown", "StatFxpUp", "StatFxpDown"] {
            v.map.remove(k);
        }
    }
    ui.add_space(10.0);
    let sum = [
        (tr("Last Reset"), totals.since.map(ole_to_string).unwrap_or_default()),
        (tr("Upload"), files::size_total(totals.up)),
        (tr("Download"), files::size_total(totals.down)),
        (tr("FXP Total"), files::size_total(totals.fxp)),
        (tr("Total"), files::size_total(totals.up + totals.down + totals.fxp)),
    ];
    if stats_block(ui, "sum", &tr("Totals"), &sum) {
        *reset_totals = true;
    }
}

/// Tabelle mit Kopfleiste (Verlauf, Zurücksetzen-Symbol) und Gitter aus zwei Spalten.
/// `true`, wenn Zurücksetzen geklickt wurde.
fn stats_block(ui: &mut egui::Ui, id: &str, title: &str, rows: &[(String, String)]) -> bool {
    let pal = crate::style::pal();
    let (head_h, row_h) = (26.0, 18.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, head_h + row_h * rows.len() as f32), egui::Sense::hover());
    let p = ui.painter_at(rect.expand(1.0));
    let head = egui::Rect::from_min_size(rect.min, vec2(w, head_h));
    // Kopfleiste mit sanftem Verlauf von hell nach der Kopffarbe
    let top = pal.header.lerp_to_gamma(pal.surface, 0.6);
    let bottom = pal.header.lerp_to_gamma(pal.accent, 0.18);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(head.left_top(), top);
    mesh.colored_vertex(head.right_top(), top);
    mesh.colored_vertex(head.left_bottom(), bottom);
    mesh.colored_vertex(head.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(mesh));
    p.text(head.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
    // Zurücksetzen: Blatt mit rotem Kreuz
    let ic = egui::Rect::from_center_size(egui::pos2(head.right() - 16.0, head.center().y), vec2(20.0, 20.0));
    let resp = ui.interact(ic, ui.id().with(("stats_reset", id)), egui::Sense::click()).on_hover_text(tr("Reset"));
    if resp.hovered() {
        p.rect(ic, 0.0, pal.hover, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
    }
    let sheet = egui::Rect::from_center_size(ic.center() + vec2(-1.0, 0.0), vec2(11.0, 14.0));
    p.rect(sheet, 0.0, egui::Color32::WHITE, egui::Stroke::new(1.0, egui::Color32::from_gray(120)), egui::StrokeKind::Inside);
    let red = egui::Stroke::new(2.0, egui::Color32::from_rgb(214, 40, 40));
    let x = egui::Rect::from_center_size(sheet.center() + vec2(2.0, 2.0), vec2(8.0, 8.0));
    p.line_segment([x.left_top(), x.right_bottom()], red);
    p.line_segment([x.right_top(), x.left_bottom()], red);
    // Zeilen: Bezeichnung links, Wert rechtsbündig, Gitterlinien
    let split = rect.left() + (w * 0.55).round();
    let font = egui::FontId::proportional(12.0);
    // Gitter deutlich, aber heller als der Außenrahmen
    let grid = egui::Stroke::new(1.0, pal.border.lerp_to_gamma(pal.surface, 0.35));
    for (i, (k, val)) in rows.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(rect.left(), head.bottom() + i as f32 * row_h), vec2(w, row_h));
        p.rect_filled(r, 0.0, pal.surface);
        p.text(r.left_center() + vec2(5.0, 0.0), egui::Align2::LEFT_CENTER, format!("{k}:"), font.clone(), pal.text);
        p.text(r.right_center() - vec2(6.0, 0.0), egui::Align2::RIGHT_CENTER, val, font.clone(), pal.text);
        p.line_segment([r.left_top(), r.right_top()], grid);
    }
    p.line_segment([egui::pos2(split, head.bottom()), egui::pos2(split, rect.bottom())], grid);
    p.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    resp.clicked()
}

/// Breite der Eingabefelder im Formular: der Rest neben der breitesten Beschriftung.
pub fn field_width(ui: &egui::Ui, labels: &[String]) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let widest = labels
        .iter()
        .map(|l| ui.painter().layout_no_wrap(format!("{l}:"), font.clone(), egui::Color32::WHITE).size().x)
        .fold(110.0f32, f32::max);
    // 10 Abstand zwischen den Grid-Spalten, 2 Luft
    ui.available_width() - widest - 12.0
}

/// Seite > WebDAV: Schalter für Server-Eigenheiten.
fn webdav_tab(ui: &mut egui::Ui, m: &mut SiteMgr) {
    let o = ui.cursor().min - vec2(10.0, 10.0);
    let w = ui.available_width();
    let mut f = crate::style::Form { ui, o };
    f.label(10.0, 10.0, &tr("Server peculiarities, only change when a server needs it:"));
    let e = &mut m.edit;
    f.check(10.0, 38.0, w, &tr("Send \"Translate: f\" header (IIS)"), &mut e.dav_translate_f, true);
    f.check(10.0, 64.0, w, &tr("Full URI in the Destination header"), &mut e.dav_full_destination, true);
    f.check(10.0, 90.0, w, &tr("Create folders without trailing slash"), &mut e.dav_mkcol_no_slash, true);
    f.check(10.0, 116.0, w, &tr("Do not set file times after upload"), &mut e.dav_no_props, true);
}

/// Adresse im Host-Feld fertig: eingefügt oder das Feld verlassen, nicht mitten im Tippen.
fn url_entered(ui: &egui::Ui, r: &egui::Response) -> bool {
    let pasted = r.changed() && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
    pasted || r.lost_focus()
}

fn general_tab(app: &mut App, ui: &mut egui::Ui, m: &mut SiteMgr) {
    // Reiter Allgemein: Beschriftungen rechtsbündig bis 117, Felder ab 125 bis 455.
    // Ursprung ist die Ecke der Seite (site_page hat 10 Rand); ist eine Beschriftung zu breit,
    // rückt die Feldspalte nach rechts.
    let pal = crate::style::pal();
    let page_w = ui.available_width() + 20.0;
    let page_h = ui.available_height() + 20.0;
    let o = ui.cursor().min - vec2(10.0, 10.0);
    let sftp = m.edit.conn_type() == ConnType::Sftp;
    let dav = m.edit.conn_type().is_dav();
    let labels = [
        tr("Site Name"), tr("Connection Type"), tr("Address"), tr("&Login Type"), tr("&User Name"), tr("Password"),
        if sftp { tr("Private key for SFTP") } else if dav { tr("WebDAV path") } else { tr("Client Certificate") }, tr("Remote Path"), tr("Local Path"), tr("Proxy Server"), tr("Time Zone"), tr("Notes"),
    ]
    .map(|l| format!("{}:", l.replace('&', "")));
    let font = egui::FontId::proportional(12.0);
    let widest = labels.iter().map(|l| ui.painter().layout_no_wrap(l.clone(), font.clone(), pal.text).size().x).fold(0.0, f32::max);
    let lx = (widest + 8.0).max(117.0);
    let fx = lx + 8.0;
    let right = page_w - 7.0;
    let fw = right - fx;
    let mut f = crate::style::Form { ui, o };
    let rows = [7.0, 35.0, 63.0, 91.0, 119.0, 148.0, 176.0, 204.0, 232.0, 260.0, 288.0, 317.0];
    for (l, y) in labels.iter().zip(rows) {
        f.label_right(lx, y + 4.0, l);
    }
    let r = f.rect(fx, 7.0, fw, 22.0);
    f.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut m.edit.name).id_salt(("te", 1049)).frame(crate::style::field_frame()).desired_width(fw).font(egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())))));
    // Verbindungstyp
    let cur = m.edit.conn_type();
    let names: Vec<String> = ConnType::ALL.iter().map(|t| t.label().to_string()).collect();
    let mut k = ConnType::ALL.iter().position(|t| *t == cur).unwrap_or(0);
    f.combo(fx, 35.0, fw, "ctype", &names, &mut k, true);
    let sel = ConnType::ALL[k];
    if sel != cur {
        if m.edit.port == cur.default_port() {
            m.edit.port = sel.default_port();
        }
        m.edit.set_conn_type(sel);
    }
    // Adresse und Port (cbIP, L5, tPort)
    let port_l = format!("{}:", tr("Port"));
    let pw = f.ui.painter().layout_no_wrap(port_l.clone(), font.clone(), pal.text).size().x;
    let port_x = right - 46.0;
    f.label_right(port_x - 5.0, 67.0, &port_l);
    let hr = f.edit(fx, 63.0, port_x - 5.0 - pw - 8.0 - fx, &mut m.edit.host, true);
    // eingefügte Adresse (https://host/pfad/, auch ftp:// und sftp://) zerlegen; beim Tippen
    // erst, wenn das Feld verlassen wird
    if url_entered(f.ui, &hr) {
        crate::app::split_url_into(&mut m.edit);
    }
    let mut port = m.edit.port.to_string();
    if f.edit(port_x, 63.0, 46.0, &mut port, true).changed() {
        m.edit.port = port.trim().parse().unwrap_or(m.edit.port);
    }
    // Anmeldung
    let mut lt = usize::from(m.edit.login_type == 0);
    f.combo(fx, 91.0, fw, "login", &[tr("Normal"), tr("Anonymous")], &mut lt, true);
    m.edit.login_type = if lt == 1 { 0 } else { 1 };
    m.edit.anonymous = lt == 1;
    let anon = lt == 1;
    f.edit(fx, 119.0, fw, &mut m.edit.user, !anon);
    let reveal = app.opt("main/RevealPass", true);
    let pid = egui::Id::new("site_pass_field");
    let focused = f.ui.memory(|mm| mm.has_focus(pid));
    let r = f.rect(fx, 148.0, fw, 22.0);
    f.place(r, |ui| ui.add_enabled(!anon, egui::TextEdit::singleline(&mut m.edit.pass).id(pid).frame(crate::style::field_frame()).password(!(reveal && focused)).desired_width(fw)));
    // Schlüssel (cbKey, bKey)
    let r = f.rect(fx, 176.0, fw - 38.0, 22.0);
    if dav {
        // WebDAV: Wurzel auf dem Server statt Schlüsseldatei
        let r = f.rect(fx, 176.0, fw, 22.0);
        f.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut m.edit.dav_root).id_salt(("te", "davroot")).frame(crate::style::field_frame()).desired_width(fw).hint_text("/remote.php/dav/files/user/")));
    } else if sftp {
        f.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut m.edit.key_file).id_salt(("te", 1095)).frame(crate::style::field_frame()).desired_width(fw - 38.0).hint_text(tr("(none)"))));
    } else {
        let mut none = tr("(none)");
        f.place(r, |ui| ui.add_enabled(false, egui::TextEdit::singleline(&mut none).frame(crate::style::field_frame()).desired_width(fw - 38.0)));
    }
    if !dav && f.button_sized(right - 34.0, 175.0, 33.0, 25.0, Art::Open, "...", sftp) {
        // "Alle Dateien" zuerst: OpenSSH-Schlüssel (id_ed25519 ...) haben keine Endung.
        let dlg = rfd::FileDialog::new().add_filter(tr("All Files"), &["*"]).add_filter(tr("Key file"), &["ppk", "pem", "key"]);
        let dlg = match key_dir(&app.paths, &m.edit.key_file) {
            Some(d) => dlg.set_directory(d),
            None => dlg,
        };
        if let Some(file) = dlg.pick_file() {
            m.edit.key_file = file.to_string_lossy().into_owned();
        }
    }
    f.edit(fx, 204.0, fw, &mut m.edit.remote_path, true);
    f.edit(fx, 232.0, fw - 38.0, &mut m.edit.local_path, true);
    if f.button_sized(right - 34.0, 230.0, 33.0, 25.0, Art::Open, "...", true) {
        if let Some(d) = rfd::FileDialog::new().pick_folder() {
            m.edit.local_path = d.to_string_lossy().into_owned();
        }
    }
    // Proxy: "" = globaler Standard, "-" = kein Proxy, sonst der Name aus Einstellungen > Proxy
    let list = crate::proxy::decode(app.settings.ini.get_or("main", "Proxies", ""));
    let vals: Vec<String> = ["".to_string(), "-".to_string()].into_iter().chain(list.iter().map(|p| p.name.clone())).collect();
    let shown: Vec<String> = vals.iter().map(|v| match v.as_str() {
        "" => tr("As in the settings"),
        "-" => tr("No Proxy"),
        n => n.to_string(),
    }).collect();
    let cur = m.edit.other.iter().find(|(k, _)| k == "proxy").map(|(_, v)| v.clone()).unwrap_or_default();
    let mut pk = vals.iter().position(|v| *v == cur).unwrap_or(0);
    f.combo(fx, 260.0, fw, "proxy", &shown, &mut pk, true);
    if vals[pk] != cur {
        m.edit.other.retain(|(k, _)| k != "proxy");
        if !vals[pk].is_empty() {
            m.edit.other.push(("proxy".into(), vals[pk].clone()));
        }
        m.dirty = true;
    }
    let mut tz = 0usize;
    f.combo(fx, 288.0, fw, "tz", &[tr("Attempt to auto-detect timezone offset")], &mut tz, false);
    // Notizen bis zum Seitenende
    let nh = (page_h - 317.0 - 10.0).max(48.0);
    let r = f.rect(fx, 317.0, fw, nh);
    f.place(r, |ui| ui.add_sized(r.size(), egui::TextEdit::multiline(&mut m.edit.notes).id_salt(("te", 1132)).frame(crate::style::field_frame())));
    // Platz belegen, sonst rechnet die Seite mit leerem Inhalt
    let used = egui::Rect::from_min_max(o + vec2(10.0, 10.0), o + vec2(page_w - 10.0, page_h - 10.0));
    f.ui.allocate_rect(used, egui::Sense::hover());
}

/// Tage seit dem 30.12.1899, so steht "created" in der Datei.
fn ole_now() -> f64 {
    let now = chrono::Local::now().naive_local();
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).unwrap().and_hms_opt(0, 0, 0).unwrap();
    (now - base).num_milliseconds() as f64 / 86_400_000.0
}

fn ole_to_string(v: f64) -> String {
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).unwrap().and_hms_opt(0, 0, 0).unwrap();
    let t = base + chrono::Duration::milliseconds((v * 86_400_000.0) as i64);
    files::date(&Some(t))
}

// ---------------------------------------------------------------------------------------
// Quick Connect
// ---------------------------------------------------------------------------------------

fn quick_connect(app: &mut App, ctx: &egui::Context, q: &mut Quick, actions: &mut Vec<Action>) {
    let mut open = q.open;
    let mut go = false;
    let title = tr("Quick Connect");
    crate::style::dialog_window(&title).resizable(false).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Connect, &title, true, |ui| {
            // Feld p1 mit Linie unter dem Verlauf, Beschriftungen rechtsbündig
            let pal = crate::style::pal();
            // Lange Beschriftungen rücken die Felder nach rechts, das Fenster wächst mit
            let labels = ["History", "Connection Type", "Server Address", "&User Name", "Password", "Remote Path", "Proxy"];
            let widest = labels.iter().map(|l| ui.painter().layout_no_wrap(colon(l), egui::FontId::proportional(12.0), pal.text).size().x).fold(0.0, f32::max);
            let more = (widest - 100.0).max(0.0).ceil();
            let mut f = crate::style::Form::new(ui, 458.0 + more, 273.0);
            let panel = f.rect(10.0, 10.0, 438.0 + more, 219.0);
            f.ui.painter().rect(panel, 0.0, pal.page_bg, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            f.ui.painter().hline(panel.x_range().shrink(1.0), panel.top() + 41.0, egui::Stroke::new(1.0, pal.line));
            let mut g = f.at(10.0 + more, 10.0);
            let mut hist: Vec<String> = (1..=200).filter_map(|n| app.settings.ini.get("QuickHistory", &n.to_string()).map(str::to_string)).collect();
            g.label_right(110.0, 13.0, &(colon("History")));
            let mut hsel = usize::MAX;
            g.combo(119.0, 10.0, 228.0, "qhist", &hist, &mut hsel, !hist.is_empty());
            if let Some(h) = hist.get(hsel) {
                if let Some(s) = crate::app::site_from_url(h) {
                    q.site = s;
                    q.site.login_type = if q.site.user.is_empty() { 0 } else { 1 };
                    q.url = h.clone();
                }
            }
            // Knöpfe: Seitenverwaltung, zur Seitenverwaltung hinzufügen, Verlaufseintrag löschen
            let tools = g.rect(350.0, 8.0, 84.0, 25.0);
            let mut tu = g.ui.new_child(egui::UiBuilder::new().max_rect(tools).layout(egui::Layout::left_to_right(egui::Align::Center)));
            tu.spacing_mut().item_spacing.x = 1.0;
            if tool_button(&mut tu, Tool::Edit, &crate::i18n::trd("Site Manager"), true) {
                actions.push(Action::Open(Dialog::site_manager(None)));
                q.open = false;
            }
            if tool_button(&mut tu, Tool::New, &crate::i18n::trd("Add the connected server"), !q.site.host.is_empty()) {
                actions.push(Action::Open(Dialog::site_sel(q.site.clone())));
            }
            if tool_button(&mut tu, Tool::Delete, &tr("Delete"), !q.url.is_empty()) {
                hist.retain(|h| h != &q.url);
                app.settings.ini.remove_section("QuickHistory");
                for (n, h) in hist.iter().enumerate() {
                    app.settings.ini.set("QuickHistory", &(n + 1).to_string(), h.clone());
                }
                app.settings.save();
                q.url.clear();
            }
            // Verbindungstyp
            g.label_right(110.0, 52.0, &(colon("Connection Type")));
            let cur = q.site.conn_type();
            let labels: Vec<String> = ConnType::ALL.iter().map(|t| t.label().to_string()).collect();
            let mut k = ConnType::ALL.iter().position(|t| *t == cur).unwrap_or(0);
            g.combo(119.0, 48.0, 306.0, "qtype", &labels, &mut k, true);
            let sel = ConnType::ALL[k];
            if sel != cur {
                if q.site.port == cur.default_port() {
                    q.site.port = sel.default_port();
                }
                q.site.set_conn_type(sel);
            }
            // Server, Port
            g.label_right(110.0, 81.0, &(colon("Server Address")));
            let r = g.edit(119.0, 77.0, 205.0, &mut q.site.host, true);
            if url_entered(g.ui, &r) && q.site.host.contains("://") {
                if let Some(s) = crate::app::site_from_url(q.site.host.trim()) {
                    q.site = s;
                }
            }
            g.label_right(369.0, 81.0, &(colon("Port")));
            let mut port = q.site.port.to_string();
            if g.edit(375.0, 77.0, 50.0, &mut port, true).changed() {
                q.site.port = port.parse().unwrap_or(q.site.port);
            }
            // Benutzer, Anonym, Passwort
            let mut anon = q.site.login_type == 0;
            g.label_right(110.0, 109.0, &(colon("&User Name")));
            g.edit(119.0, 105.0, 205.0, &mut q.site.user, !anon);
            g.check(331.0, 106.0, 99.0, &tr("&Anonymous").replace('&', ""), &mut anon, true);
            q.site.login_type = if anon { 0 } else { 1 };
            g.label_right(110.0, 138.0, &(colon("Password")));
            let r = g.pass(119.0, 133.0, 205.0, &mut q.site.pass, !anon);
            if r.lost_focus() && g.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            g.label_right(110.0, 166.0, &(colon("Remote Path")));
            g.edit(119.0, 161.0, 306.0, &mut q.site.remote_path, true);
            // Proxy: global (Vorgabe), keiner, oder ein Eintrag der Proxy-Liste
            g.label_right(110.0, 192.0, &(colon("Proxy")));
            let list = crate::proxy::decode(app.settings.ini.get_or("main", "Proxies", ""));
            let mut names = vec![tr("As in the settings"), tr("(none)")];
            names.extend(list.iter().map(|p| p.name.clone()));
            let cur_p = q.site.other.iter().find(|(k, _)| k == "proxy").map(|(_, v)| v.clone()).unwrap_or_default();
            let mut pk = match cur_p.as_str() {
                "" => 0,
                "-" => 1,
                n => list.iter().position(|p| p.name == n).map(|k| k + 2).unwrap_or(0),
            };
            g.combo(119.0, 188.0, 306.0, "qproxy", &names, &mut pk, true);
            let new_p = match pk {
                0 => String::new(),
                1 => "-".to_string(),
                k => list.get(k - 2).map(|p| p.name.clone()).unwrap_or_default(),
            };
            if new_p != cur_p {
                q.site.other.retain(|(k, _)| k != "proxy");
                if !new_p.is_empty() {
                    q.site.other.push(("proxy".into(), new_p));
                }
            }
            // Knöpfe unten
            if f.button_sized(10.0, 240.0, 75.0, 26.0, Art::Undo, &tr("Default"), true) {
                q.site = Site::default();
                q.url.clear();
            }
            if f.button_sized(287.0 + more, 240.0, 75.0, 26.0, Art::Connect, &tr("&Connect").replace('&', ""), !q.site.host.is_empty()) {
                go = true;
            }
            if f.button_sized(373.0 + more, 240.0, 75.0, 26.0, Art::Exit, &tr("&Close").replace('&', ""), true) {
                q.open = false;
            }
        });
        if x {
            open = false;
        }
    });
    if go && !q.site.host.is_empty() {
        let mut site = q.site.clone();
        site.name = site.host.clone();
        let url = crate::app::site_url(&site);
        let mut hist: Vec<String> = (1..=200).filter_map(|n| app.settings.ini.get("QuickHistory", &n.to_string()).map(str::to_string)).collect();
        hist.retain(|h| h != &url);
        hist.insert(0, url);
        hist.truncate(app.num("main/QHistoryMax", 50).max(1) as usize);
        for (n, h) in hist.iter().enumerate() {
            app.settings.ini.set("QuickHistory", &(n + 1).to_string(), h.clone());
        }
        app.settings.save();
        actions.push(Action::Connect(q.target.unwrap_or_else(|| default_target(app)), site));
        open = false;
    }
    q.open = open && q.open;
}

// ---------------------------------------------------------------------------------------
// Preferences
// ---------------------------------------------------------------------------------------

fn ini_key(k: &str) -> (&str, &str) {
    k.split_once('/').unwrap_or(("main", k))
}

fn load_prefs(app: &App, p: &mut Prefs) {
    for (k, d) in crate::prefs::defaults(&crate::prefs::pref_pages()) {
        let (sec, key) = ini_key(k);
        let v = app.settings.ini.get(sec, key).map(str::to_string).unwrap_or(d);
        p.draft.insert(k.to_string(), v);
    }
    for (k, v) in app.keymap.to_draft() {
        p.draft.insert(k, v);
    }
    // Werte der Sonderseiten (Proxy): sonst zeigten sie immer den Standard
    for (k, d) in [("main/Proxies", ""), ("main/ProxyDefault", ""), ("main/PuttyPath", "")] {
        let (sec, key) = ini_key(k);
        p.draft.insert(k.to_string(), app.settings.ini.get(sec, key).unwrap_or(d).to_string());
    }
    // Töne und Belegung des Protokollordners stehen nicht in den Seitenbeschreibungen.
    for e in 0..crate::prefs::SOUND_EVENTS.len() {
        let k = format!("sounds/E{e}");
        let v = app.settings.ini.get("sounds", &format!("E{e}")).unwrap_or("0").to_string();
        p.draft.insert(k, v);
    }
    p.loaded = true;
}

fn save_prefs(app: &mut App, p: &Prefs) {
    for (k, v) in &p.draft {
        let (sec, key) = ini_key(k);
        app.settings.ini.set(sec, key, v.clone());
    }
    app.settings.save();
    app.prefs_changed();
}

fn log_dir(app: &App, draft: &std::collections::HashMap<String, String>) -> PathBuf {
    let f = draft.get("main/LogFolder").cloned().unwrap_or_else(|| ".\\Logs\\".into());
    let p = PathBuf::from(f.trim_start_matches(".\\").trim_start_matches("./"));
    if p.is_absolute() { p } else { app.paths.data_dir.join(p) }
}

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| e.metadata().map(|m| if m.is_dir() { dir_size(&e.path()) } else { m.len() }).unwrap_or(0)).sum())
        .unwrap_or(0)
}

/// Mindest-Inhaltsgröße des Einstellungsfensters (635 breit); die Höhe richtet
/// sich nach dem Baum, der hier nicht aufklappt. Das Fenster lässt sich größer
/// ziehen, höhere Seiten rollen.
const PREFS_W: f32 = 635.0 - 12.0;
const PREFS_H: f32 = 550.0;
/// Startgröße: alle Seiten passen ohne Rollen und Kürzen (gemessen bis 504 hoch).
const PREFS_DEFAULT: egui::Vec2 = egui::Vec2::new(760.0, 600.0);
/// Breite des Seitenbaums: "Anzeigen und bearbeiten" passt ganz.
const PREFS_TREE_W: f32 = 196.0;
/// Zeilenhöhe im Seitenbaum (TTreeNT).
const PREFS_ROW: f32 = 18.0;
/// Platz für die Knopfzeile unten (bOK ... bei y=438, 26 hoch).
const PREFS_BAR: f32 = 36.0;

fn prefs(app: &mut App, ctx: &egui::Context, p: &mut Prefs, actions: &mut Vec<Action>) {
    let pages = crate::prefs::pref_pages();
    let assocs = app.assocs();
    let mut open = p.open;
    let mut ok = false;
    let mut apply = false;
    let mut cancel = false;
    let screen = ctx.content_rect();
    let title = tr("Preferences");
    let saved = vec2(app.settings.ini.get_num("Prefs", "Width", PREFS_DEFAULT.x), app.settings.ini.get_num("Prefs", "Height", PREFS_DEFAULT.y)).max(vec2(PREFS_W, PREFS_H));
    let mut body = saved;
    // Ziehbar wie die Seitenverwaltung; der Rahmen zählt zur Größe dazu
    let frame = vec2(2.0, 2.0);
    crate::style::dialog_window(&title)
        .id(egui::Id::new("prefs_window"))
        .resizable(true)
        .min_size(crate::style::dialog_size(vec2(PREFS_W, PREFS_H)) + frame)
        .default_size(crate::style::dialog_size(saved) + frame)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen.center())
        .show(ctx, |ui| {
          let (_, x) = crate::style::dialog_body(ui, Art::Gear, &title, true, |ui| {
            body = vec2(ui.available_width(), ui.available_height());
            // kein Zeilenabstand und etwas Luft: sonst wächst das ziehbare Fenster in jedem Bild
            ui.spacing_mut().item_spacing.y = 0.0;
            let body_h = ui.available_height() - PREFS_BAR - 4.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Seitenbaum (TreeNav 170 breit), Zeilen 18 hoch; die Grenze zur Seite lässt sich ziehen
                let all = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), body_h));
                let mut width = frameject::settings::TreeWidth::saved(app.settings.ini.get("Prefs", "TreeWidth").and_then(|w| w.parse().ok()));
                let tree_w = frameject::settings::split(ui, all, PREFS_TREE_W, &mut width).0.width();
                if width.changed {
                    app.settings.ini.set("Prefs", "TreeWidth", width.own.map(|w| w.to_string()).unwrap_or_default());
                }
                let (tree, _) = ui.allocate_exact_size(vec2(tree_w, body_h), egui::Sense::hover());
                let pal = crate::style::pal();
                ui.painter().rect(tree, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let mut y = tree.top() + 4.0;
                for k in crate::prefs::tree_order(&pages) {
                    let pg = &pages[k];
                    let indent = if pg.parent.is_some() { 14.0 } else { 0.0 };
                    let label = crate::prefs::page_label(pg.title);
                    let row = egui::Rect::from_min_size(egui::pos2(tree.left() + 2.0, y), vec2(tree.width() - 4.0, PREFS_ROW));
                    let r = ui.interact(row, ui.id().with(("pref_tree", k)), egui::Sense::click());
                    let sel = p.page == k;
                    let font = egui::FontId::proportional(12.0);
                    let sym = if crate::style::modern() { crate::iconui::SIDE + 4.0 } else { 0.0 };
                    let room = row.right() - (row.left() + 4.0 + indent + sym) - 8.0;
                    let mut job = egui::text::LayoutJob::simple_singleline(label.clone(), font.clone(), pal.text);
                    job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
                    let galley = ui.painter().layout_job(job);
                    let tw = galley.size().x;
                    let hl = egui::Rect::from_min_size(egui::pos2(row.left() + 4.0 + indent + sym, row.top() + 1.0), vec2(tw + 8.0, PREFS_ROW - 2.0));
                    if sel {
                        ui.painter().rect(hl, 2.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                    } else if r.hovered() {
                        ui.painter().rect_filled(hl, 2.0, pal.hover);
                    }
                    ui.painter().galley(egui::pos2(hl.left() + 4.0, row.center().y - galley.size().y / 2.0), galley, pal.text);
                    if sym > 0.0 {
                        let at = egui::Rect::from_min_size(egui::pos2(row.left() + 3.0 + indent, row.center().y - 8.0), vec2(16.0, 16.0));
                        crate::iconui::paint(ui.painter(), at, crate::prefs::page_art(k), true);
                    }
                    if tw >= room - 1.0 {
                        r.clone().on_hover_text(&label);
                    }
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::TreeItem, true, sel, label.clone()));
                    if r.clicked() {
                        p.page = k;
                    }
                    y += PREFS_ROW;
                }
                ui.add_space(8.0);
                // Page: genau der Rest der festen Breite, nicht mehr
                let page_w = ui.available_width();
                ui.allocate_ui_with_layout(vec2(page_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_max_width(page_w);
                    egui::Frame::new().stroke(egui::Stroke::new(1.0, crate::style::pal().border)).show(ui, |ui| {
                        ui.set_min_size(vec2(page_w - 2.0, body_h - 2.0));
                        ui.set_max_width(page_w - 2.0);
                        let pg = &pages[p.page];
                        let title = match pg.parent {
                            Some(par) => format!("{} > {}", crate::prefs::page_label(pages[par].title), crate::prefs::page_label(pg.title)),
                            None => crate::prefs::page_label(pg.title),
                        };
                        let logs = log_dir(app, &p.draft);
                        let update_kind = crate::update::kind_of(&app.paths.exe_dir);
                        let mut update_now = false;
                        let mut special = |ui: &mut egui::Ui, name: &str, v: &mut crate::prefs::Vals| match name {
                            "sounds" => sounds_table(ui, v),
                            "logusage" => {
                                ui.label(format!("{} {}", colon("Space in use"), files::size_total(dir_size(&logs))));
                                ui.horizontal(|ui| {
                                    if ui.add(bt(Art::Open, tr("Show the log folder")).min_size(vec2(130.0, 24.0))).clicked() {
                                        let _ = std::fs::create_dir_all(&logs);
                                        crate::app::open_path(&logs.to_string_lossy());
                                    }
                                    if ui.add(bt(Art::Trash, tr("Delete Logs")).min_size(vec2(130.0, 24.0))).clicked() {
                                        crate::logs::delete_logs(&logs);
                                    }
                                });
                            }
                            "captionvars" => caption_vars(ui),
                            "updateauto" => update_auto(ui, v, update_kind),
                            "updatepass" => update_pass(ui, v),
                            "updateinfo" => {
                                let what = match update_kind {
                                    crate::update::Kind::Portable => tr("portable"),
                                    crate::update::Kind::UserMsi => tr("installed for this user"),
                                    crate::update::Kind::SystemMsi => tr("installed for all users (centrally distributed)"),
                                };
                                ui.label(format!("{} {} ({what})", colon("Installed"), env!("CARGO_PKG_VERSION")));
                                let own = v.map.get("update/Url").map_or(true, |u| u.trim().is_empty() || crate::liveupdate::is_builtin_repo(u));
                                if own && crate::edition::UPDATE_TOKEN.is_some() {
                                    ui.label(RichText::new(tr("Without entries, the built-in read access is used.")).color(crate::style::pal().note));
                                }
                            }
                            "proxylist" => proxy_list(ui, v),
                            "putty" => putty_path(ui, v),
                            "shortcuts" => shortcuts_table(ui, v),
                            _ => {}
                        };
                        let mut button = |act: &str| {
                            if act == "assoc" {
                                actions.push(Action::Open(Dialog::Assoc(Box::new(AssocDlg::new(assocs.clone())))));
                            }
                            if act == "updatecheck" {
                                update_now = true;
                            }
                        };
                        crate::prefs::page_frame(ui, &title, |ui| {
                            let mut vals = crate::prefs::Vals { map: &mut p.draft, global: false };
                            crate::prefs::render(ui, &pg.body, &mut vals, &mut crate::prefs::Ctx { special: &mut special, button: &mut button, salt: pg.title });
                        });
                        if update_now {
                            // Mit den Werten im Dialog, auch ungespeichert (neue Adresse, neuer Token)
                            let ini = &app.settings.ini;
                            let draft = &p.draft;
                            let cfg = crate::liveupdate::Cfg::from(|k| draft.get(k).cloned().or_else(|| {
                                let (sec, key) = k.split_once('/').unwrap_or(("main", k));
                                ini.get(sec, key).map(str::to_string)
                            }));
                            actions.push(Action::UpdateCheckWith(cfg));
                        }
                    });
                });
            });
            ui.add_space(PREFS_BAR - 26.0);
            // bOK, bCancel, bApply rechts, 75x26 mit 8 Abstand
            let btn = vec2(75.0, 26.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), btn.y), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // rechts Platz für den Zieh-Griff in der Ecke
                ui.add_space(GRIP_W);
                if ui.add_sized(btn, bt(Art::Check, tr("&Apply"))).clicked() {
                    apply = true;
                }
                if ui.add_sized(btn, bt(Art::Cancel, tr("Cancel"))).clicked() {
                    cancel = true;
                }
                if ui.add_sized(btn, bt(Art::Check, "OK")).clicked() {
                    ok = true;
                }
            });
          });
          if x {
              open = false;
          }
        });
    if ok || apply {
        save_prefs(app, p);
    }
    let closing = ok || cancel || !open;
    let shortcuts_page = pages.iter().position(|pg| pg.title == "Shortcuts");
    sync_key_capture(ctx, !closing && Some(p.page) == shortcuts_page);
    if closing {
        p.open = false;
        app.settings.ini.set("Prefs", "Width", format!("{}", body.x.round()));
        app.settings.ini.set("Prefs", "Height", format!("{}", body.y.round()));
        app.settings.save();
    }
}

/// Wo die Auswahl der Schlüsseldatei anfängt: beim jetzigen Schlüssel, sonst im eigenen Ordner,
/// wenn dort Schlüssel liegen, sonst in `.ssh`.
fn key_dir(paths: &crate::data::Paths, key_file: &str) -> Option<PathBuf> {
    let now = Path::new(key_file.trim()).parent().filter(|p| !p.as_os_str().is_empty() && p.is_dir()).map(Path::to_path_buf);
    let own = || Some(paths.ssh_keys()).filter(|p| std::fs::read_dir(p).is_ok_and(|mut d| d.next().is_some()));
    let ssh = || std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".ssh")).filter(|p| p.is_dir());
    now.or_else(own).or_else(ssh)
}

/// Läuft gerade eine Kürzel-Aufnahme? Dann gehört Escape ihr, nicht dem Dialog.
pub fn key_capture_active(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<usize>(egui::Id::new("keycapture"))).is_some()
}

/// Beendet eine laufende Kürzel-Aufnahme, sobald die Kürzel-Seite nicht mehr zu sehen ist.
pub fn sync_key_capture(ctx: &egui::Context, on_page: bool) {
    if !on_page {
        ctx.data_mut(|d| d.remove::<usize>(egui::Id::new("keycapture")));
    }
}

/// Einstellungen > Interface > Tastenkürzel: Befehl | Kürzel. Klick auf eine Zeile nimmt
/// die nächste Tastenkombination auf, Escape bricht ab, Entf leert.
fn shortcuts_table(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    use crate::keys::{Keymap, Shortcut, COMMANDS};
    let cap_id = egui::Id::new("keycapture");
    let mut capture: Option<usize> = ui.ctx().data(|d| d.get_temp(cap_id));
    let keymap = Keymap::from_draft(v.map);
    let conflicts = keymap.conflicts();

    if let Some(row) = capture {
        let mut done: Option<Option<Option<Shortcut>>> = None; // Some(None) = abbrechen
        ui.input_mut(|i| {
            let hit = i.events.iter().find_map(crate::keys::shortcut_from_event);
            if let Some(sc) = hit {
                // Nichts davon soll nebenbei im Dialog oder Hauptfenster wirken.
                i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Text(_)));
                let plain = !sc.ctrl && !sc.shift && !sc.alt;
                if plain && sc.key == egui::Key::Escape {
                    done = Some(None);
                } else if plain && sc.key == egui::Key::Delete {
                    done = Some(Some(None));
                } else if crate::keys::recordable(sc) {
                    done = Some(Some(Some(sc)));
                }
                // Nicht belegbare Tasten (Enter, Pfeile, Buchstaben ...) werden still ignoriert.
            }
        });
        if let Some(r) = done {
            if let Some(sc) = r {
                let id = COMMANDS[row].id;
                v.map.insert(format!("Keys/{id}"), sc.map(|s| s.label()).unwrap_or_default());
            }
            capture = None;
        }
    }

    ui.label(RichText::new(tr("Click a command, then press the new key combination. Del clears it, Esc cancels.")).weak());
    ui.add_space(4.0);
    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).show(ui, |ui| {
        let h = (ui.available_height() - 44.0).max(120.0);
        egui::ScrollArea::vertical().id_salt("keys_scroll").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("keys_grid").num_columns(2).striped(true).min_col_width(140.0).spacing(vec2(12.0, 2.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Command")).strong());
                ui.label(RichText::new(tr("Shortcut")).strong());
                ui.end_row();
                for (row, info) in COMMANDS.iter().enumerate() {
                    let name = tr(info.label).trim_end_matches('.').to_string();
                    let key = if capture == Some(row) { tr("Press the new key combination") } else { keymap.label(info.cmd) };
                    let red = conflicts.contains(&info.cmd);
                    let col = if red { crate::style::pal().danger } else { crate::style::pal().text };
                    let r1 = ui.selectable_label(capture == Some(row), RichText::new(&name).color(col));
                    let r2 = ui.selectable_label(capture == Some(row), RichText::new(if key.is_empty() { "-".to_string() } else { key }).color(col));
                    if r1.clicked() || r2.clicked() {
                        capture = Some(row);
                    }
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.add(bt(Art::Undo, tr("Default")).min_size(vec2(90.0, 24.0))).clicked() {
            for i in COMMANDS {
                v.map.insert(format!("Keys/{}", i.id), i.default.to_string());
            }
            capture = None;
        }
        if !conflicts.is_empty() {
            ui.label(RichText::new(tr("Red: shortcut is used more than once.")).color(crate::style::pal().danger));
        }
    });
    ui.ctx().data_mut(|d| match capture {
        Some(r) => {
            d.insert_temp(cap_id, r);
        }
        None => d.remove::<usize>(cap_id),
    });
}

fn sounds_table(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    let sel_id = egui::Id::new("sound_sel");
    let mut sel: usize = ui.ctx().data(|d| d.get_temp(sel_id)).unwrap_or(0);
    // Ereignis | Datei, die zweite Spalte 200 breit
    let pal = crate::style::pal();
    let w = ui.available_width();
    let n = crate::prefs::SOUND_EVENTS.len();
    let (lv, _) = ui.allocate_exact_size(vec2(w, 22.0 + n as f32 * 19.0 + 4.0), egui::Sense::hover());
    ui.painter().rect(lv, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let c2 = lv.right() - 150.0_f32.min(w * 0.35);
    let font = egui::FontId::proportional(12.0);
    ui.painter().text(egui::pos2(lv.left() + 6.0, lv.top() + 11.0), egui::Align2::LEFT_CENTER, tr("Event"), font.clone(), pal.text);
    ui.painter().text(egui::pos2(c2 + 6.0, lv.top() + 11.0), egui::Align2::LEFT_CENTER, tr("&File").replace('&', ""), font.clone(), pal.text);
    ui.painter().vline(c2, lv.top() + 3.0..=lv.top() + 19.0, egui::Stroke::new(1.0, pal.grid));
    for (k, e) in crate::prefs::SOUND_EVENTS.iter().enumerate() {
        let cur: usize = v.map.get(&format!("sounds/E{k}")).and_then(|x| x.parse().ok()).unwrap_or(0);
        let row = egui::Rect::from_min_size(egui::pos2(lv.left() + 1.0, lv.top() + 22.0 + k as f32 * 19.0), vec2(w - 2.0, 19.0));
        let r = ui.interact(row, ui.id().with(("sound_row", k)), egui::Sense::click());
        if sel == k {
            ui.painter().rect(row, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
        }
        let left = egui::Rect::from_min_max(row.min, egui::pos2(c2 - 4.0, row.bottom()));
        ui.painter().with_clip_rect(left).text(egui::pos2(row.left() + 5.0, row.center().y), egui::Align2::LEFT_CENTER, tr(e), font.clone(), pal.text);
        let right = egui::Rect::from_min_max(egui::pos2(c2, row.top()), row.max);
        ui.painter().with_clip_rect(right).text(egui::pos2(c2 + 6.0, row.center().y), egui::Align2::LEFT_CENTER, tr(crate::prefs::SOUNDS[cur.min(crate::prefs::SOUNDS.len() - 1)]).replace('&', ""), font.clone(), pal.text);
        if r.clicked() {
            sel = k;
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(sel_id, sel));
    ui.horizontal(|ui| {
        ui.label(tr("&File"));
        let key = format!("sounds/E{sel}");
        let mut cur: usize = v.map.get(&key).and_then(|x| x.parse().ok()).unwrap_or(0);
        let before = cur;
        egui::ComboBox::from_id_salt("sound_pick").width((ui.available_width() - 44.0).min(293.0)).selected_text(tr(crate::prefs::SOUNDS[cur])).show_ui(ui, |ui| {
            for (i, s) in crate::prefs::SOUNDS.iter().enumerate() {
                ui.selectable_value(&mut cur, i, tr(s));
            }
        });
        if cur != before {
            v.map.insert(key, cur.to_string());
        }
        let test = tr("Test");
        // in "Classic" ein normaler Knopf, größer als die in den Listenköpfen
        let play = if crate::style::modern() { crate::iconui::tool(ui, vec2(24.0, 20.0), Art::Play, &test, true) } else { ui.button("\u{25ba}").on_hover_text(&test).clicked() };
        if play {
            let mut ini = crate::data::Ini::default();
            ini.set("sounds", "Active", "1");
            ini.set("sounds", &format!("E{sel}"), cur.to_string());
            crate::prefs::play(&ini, sel);
        }
    });
}

fn caption_vars(ui: &mut egui::Ui) {
    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).inner_margin(6.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::Grid::new("capvars").num_columns(2).min_col_width(150.0).show(ui, |ui| {
            ui.label(tr("Variable"));
            ui.label(tr("Description"));
            ui.end_row();
            for (k, d) in [
                ("%f", "File Count"), ("%d", "Directory Count"), ("%s", "Transfer Speed"), ("%p", "Transfer Progress"), ("%n", "Transfer Filename"),
                ("%te", "Time Elapsed"), ("%tr", "Time Remaining"), ("%ttr", "Time left for the queue"), ("%site", "Site Name"),
                ("%tsite", "Target site (FXP)"), ("%fsite", "Source site (FXP)"),
            ] {
                ui.label(k);
                ui.label(tr(d));
                ui.end_row();
            }
        });
    });
}

/// Einstellungen > Anwendungen: PuTTY-Befehlszeile mit Vorlagen und Musterhilfe.
/// LiveUpdate: "Beim Start prüfen und danach alle N Tage"; ab Werk aus bei der System-MSI.
fn update_auto(ui: &mut egui::Ui, v: &mut crate::prefs::Vals, kind: crate::update::Kind) {
    let mut on = crate::liveupdate::auto_on(|k| v.map.get(k).cloned(), kind);
    let mut days = v.map.get("update/Days").and_then(|d| d.parse::<u32>().ok()).unwrap_or(7);
    ui.horizontal(|ui| {
        if ui.checkbox(&mut on, tr("Check for updates at startup and then every")).changed() {
            v.map.insert("update/Auto".into(), if on { "1" } else { "0" }.into());
        }
        if ui.add_enabled(on, egui::DragValue::new(&mut days).range(1..=365)).changed() {
            v.map.insert("update/Days".into(), days.to_string());
        }
        ui.label(tr("days"));
    });
}

/// LiveUpdate: Passwort oder Token, gespeichert mit DPAPI (update.rs), angezeigt verdeckt.
fn update_pass(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    ui.label(tr("Password or token:"));
    let mut plain = crate::update::unprotect(v.map.get("update/Pass").map(String::as_str).unwrap_or(""));
    let r = ui.add(egui::TextEdit::singleline(&mut plain).password(true).desired_width(ui.available_width().min(330.0) - 8.0).frame(crate::style::field_frame()));
    if r.changed() {
        v.map.insert("update/Pass".into(), crate::update::protect(&plain));
    }
}

fn putty_path(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    let mut cur = v.map.get("main/PuttyPath").cloned().unwrap_or_default();
    let before = cur.clone();
    ui.label(tr("Path to PuTTY terminal program:"));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut cur).desired_width(ui.available_width() - 166.0).hint_text("putty.exe").frame(crate::style::field_frame()));
        egui::ComboBox::from_id_salt("putty_presets").width(20.0).selected_text("").show_ui(ui, |ui| {
            ui.set_min_width(560.0);
            for p in [
                r"%ProgramFiles%\PuTTY\putty.exe",
                r#"%ProgramFiles%\PuTTY\putty.exe -t -m "%TEMP%\putty.txt" !`cmd.exe /c echo cd '!/' ; /bin/bash -login > "%TEMP%\putty.txt"`"#,
                "kitty.exe",
                r#"kitty.exe -cmd "cd '!/'" !U@!@ -P !# -title "!N""#,
                r"%SystemRoot%\Sysnative\OpenSSH\ssh.exe !U@!@ -p !#",
                r#"%SystemRoot%\Sysnative\OpenSSH\ssh.exe !U@!@ -p !# -t "cd !/ ; /bin/bash""#,
            ] {
                if ui.selectable_label(cur == p, p).clicked() {
                    cur = p.to_string();
                }
            }
        });
        if ui.add(mi(Art::Font, tr("Choose..."))).clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter("Programme", &["exe"]).pick_file() {
                cur = f.to_string_lossy().into_owned();
            }
        }
    });
    let help = [
        tr("Patterns:"),
        format!("!!  {}", tr("an exclamation mark")),
        format!("!/  {}", tr("the current remote path")),
        format!("!@  {}", tr("the host name of the session")),
        format!("!U  {}", tr("the user name of the session")),
        format!("!P  {}", tr("the password of the session")),
        format!("!#  {}", tr("the port number of the session")),
        format!("!K  {}", tr("the path to the private key of the session")),
        format!("!N  {}", tr("the name of the session")),
        format!("!?{}?{}!  {}", tr("prompt"), tr("default"), tr("asks for a value (\\? masks a question mark)")),
        format!("!`{}`  {}", tr("command"), tr("the output of the local command")),
    ]
    .join("\n");
    ui.horizontal(|ui| {
        ui.add_space(ui.available_width() - 60.0);
        ui.label(RichText::new(tr("Patterns")).underline().color(crate::style::pal().accent)).on_hover_text(help);
    });
    ui.label(RichText::new(tr("Empty: putty.exe is searched in PATH, next to Fileject and in Program Files\\PuTTY.")).weak());
    if cur != before {
        v.map.insert("main/PuttyPath".into(), cur);
    }
}

fn proxy_list(ui: &mut egui::Ui, v: &mut crate::prefs::Vals) {
    use crate::proxy::{Kind, Proxy};
    let mut list = crate::proxy::decode(v.map.get("main/Proxies").map(String::as_str).unwrap_or(""));
    let mut default = v.map.get("main/ProxyDefault").cloned().unwrap_or_default();
    let before = (list.clone(), default.clone());
    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(tr("List of proxies")).family(egui::FontFamily::Name("bold".into())));
        ui.add_space(4.0);
        let mut remove = None;
        egui::Grid::new("proxy_grid").num_columns(7).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
            for t in ["Name", "Type", "Host", "Port", "User", "Password"] {
                ui.label(RichText::new(tr(t)).strong());
            }
            ui.end_row();
            for (k, p) in list.iter_mut().enumerate() {
                ui.add_sized(vec2(75.0, 22.0), egui::TextEdit::singleline(&mut p.name).id_salt(("pxn", k)).frame(crate::style::field_frame()));
                egui::ComboBox::from_id_salt(("pxk", k)).width(105.0).selected_text(p.kind.label()).show_ui(ui, |ui| {
                    for kind in Kind::ALL {
                        ui.selectable_value(&mut p.kind, kind, kind.label());
                    }
                });
                ui.add_sized(vec2(115.0, 22.0), egui::TextEdit::singleline(&mut p.host).id_salt(("pxh", k)).frame(crate::style::field_frame()));
                ui.add(egui::DragValue::new(&mut p.port).range(1..=65535));
                ui.add_sized(vec2(62.0, 22.0), egui::TextEdit::singleline(&mut p.user).id_salt(("pxu", k)).frame(crate::style::field_frame()));
                ui.add_sized(vec2(62.0, 22.0), egui::TextEdit::singleline(&mut p.pass).id_salt(("pxp", k)).password(true).frame(crate::style::field_frame()));
                if ui.add(mi(Art::Delete, tr("Delete"))).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
        if let Some(k) = remove {
            if list[k].name == default {
                default.clear();
            }
            list.remove(k);
        }
        ui.add_space(4.0);
        if ui.add(mi(Art::Add, tr("Add"))).clicked() {
            let n = (1..).map(|i| format!("Proxy {i}")).find(|n| !list.iter().any(|p| &p.name == n)).unwrap();
            list.push(Proxy { name: n, port: 1080, ..Default::default() });
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(format!("{}:", tr("Default")));
        let label = |v: &str| if v.is_empty() { tr("No Proxy") } else { v.to_string() };
        egui::ComboBox::from_id_salt("pxdef").width(220.0).selected_text(label(&default)).show_ui(ui, |ui| {
            for v in std::iter::once(String::new()).chain(list.iter().map(|p| p.name.clone())) {
                let l = label(&v);
                ui.selectable_value(&mut default, v, l);
            }
        });
    });
    ui.label(RichText::new(tr("Through a proxy Fileject always uses passive mode.")).weak());
    if (list.clone(), default.clone()) != before {
        v.map.insert("main/Proxies".into(), crate::proxy::encode(&list));
        v.map.insert("main/ProxyDefault".into(), default);
    }
}

fn size_label(c: crate::exists::SizeCmp) -> String {
    use crate::exists::SizeCmp;
    tr(match c {
        SizeCmp::Any => "Any size",
        SizeCmp::Larger => "Source is larger",
        SizeCmp::Smaller => "Source is smaller",
        SizeCmp::Equal => "Same size",
    })
}

fn date_label(c: crate::exists::DateCmp) -> String {
    use crate::exists::DateCmp;
    tr(match c {
        DateCmp::Any => "Any date",
        DateCmp::Newer => "Source is newer",
        DateCmp::Older => "Source is older",
        DateCmp::Same => "Same date",
    })
}

fn exists_rules(app: &mut App, ctx: &egui::Context, e: &mut ExistsRules) {
    use crate::exists::{Act, DateCmp, Rule, SizeCmp};
    if !e.loaded {
        e.all = app.exists_rules();
        e.loaded = true;
    }
    let mut open = e.open;
    let mut save = false;
    let title = tr("File Exists Rules");
    let pal = crate::style::pal();
    crate::style::dialog_window(&title).id(egui::Id::new("exists_rules")).resizable(false).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Compare, &title, true, |ui| {
            let mut f = crate::style::Form::new(ui, 545.0, 537.0);
            let labels = [tr("Download"), tr("Upload"), tr("Site to Site (FXP)")];
            let before = e.tab;
            let (px, py) = f.tabs(0.0, 0.0, 545.0, 502.0, &labels, &mut e.tab);
            if before != e.tab {
                e.sel = None;
            }
            let dir = match e.tab {
                1 => &mut e.all.up,
                2 => &mut e.all.fxp,
                _ => &mut e.all.down,
            };
            let mut g = f.at(px + 5.0, py + 5.0);
            // Regelliste mit Werkzeugknöpfen (p2)
            let n = dir.rules.len();
            let cur = e.sel.filter(|&k| k < n);
            let head = g.rect(0.0, 0.0, 525.0, 27.0);
            let mut hu = g.ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
            hu.spacing_mut().item_spacing = vec2(0.0, 0.0);
            list_head(&mut hu, 525.0, &tr("Rules"), |ui| {
                if tool_button(ui, Tool::Down, &tr("Move Down"), cur.is_some_and(|k| k + 1 < n)) {
                    let k = cur.unwrap_or(0);
                    dir.rules.swap(k, k + 1);
                    e.sel = Some(k + 1);
                }
                if tool_button(ui, Tool::Up, &tr("Move Up"), cur.is_some_and(|k| k > 0)) {
                    let k = cur.unwrap_or(1);
                    dir.rules.swap(k, k - 1);
                    e.sel = Some(k - 1);
                }
                if tool_button(ui, Tool::Edit, &tr("Edit"), cur.is_some()) {
                    if let Some(k) = cur {
                        e.edit = Some((Some(k), dir.rules[k]));
                    }
                }
                if tool_button(ui, Tool::Delete, &tr("Delete"), cur.is_some()) {
                    if let Some(k) = cur {
                        dir.rules.remove(k);
                        e.sel = None;
                    }
                }
                if tool_button(ui, Tool::New, &tr("Add"), true) {
                    e.edit = Some((None, Rule { action: Act::Overwrite, ..Default::default() }));
                }
            });
            let body = g.rect(0.0, 27.0, 525.0, 196.0);
            g.ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            let mut child = g.ui.new_child(egui::UiBuilder::new().max_rect(body.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
            child.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let mut open_edit = None;
            egui::ScrollArea::vertical().id_salt(("exists_rows", e.tab)).auto_shrink([false, false]).show(&mut child, |ui| {
                for (k, r) in dir.rules.iter().enumerate() {
                    let (rr, resp) = ui.allocate_exact_size(vec2(body.width() - 2.0, 20.0), egui::Sense::click());
                    if e.sel == Some(k) {
                        ui.painter().rect(rr, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                    }
                    let text = format!("{}. {}, {}  \u{2192}  {}", k + 1, size_label(r.size), date_label(r.date), r.action.label());
                    ui.painter().text(rr.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), pal.text);
                    if resp.clicked() {
                        e.sel = Some(k);
                    }
                    if resp.double_clicked() {
                        open_edit = Some((Some(k), *r));
                    }
                }
            });
            if open_edit.is_some() {
                e.edit = open_edit;
            }
            // Wenn keine Regel zutrifft (p5)
            let line = g.rect(0.0, 230.0, 525.0, 1.0);
            g.ui.painter().hline(line.x_range(), line.top(), egui::Stroke::new(1.0, pal.line));
            g.label(4.0, 244.0, &tr("If no rule matches:"));
            let acts: Vec<String> = Act::ALL.iter().map(|a| a.label()).collect();
            let mut k = Act::ALL.iter().position(|a| *a == dir.default).unwrap_or(1);
            g.combo(322.0, 240.0, 192.0, ("exists_default", e.tab).0, &acts, &mut k, true);
            dir.default = Act::ALL[k];
            g.note(4.0, 280.0, 515.0, &tr("Rules are checked from top to bottom; the first rule whose size and date fit decides. Size and date compare the source with the existing target. Prompt asks during the transfer."));
            if f.button(0.0, 512.0, Art::Undo, &tr("Default"), true) {
                e.all = crate::exists::AllRules::from_legacy(1);
                e.sel = None;
            }
            if f.button(386.0, 512.0, Art::Check, &tr("OK"), true) {
                save = true;
            }
            if f.button(470.0, 512.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                e.open = false;
            }
        });
        if x {
            open = false;
        }
    });
    // Unterdialog: eine Regel
    if let Some((idx, rule)) = e.edit.as_mut() {
        let mut done = None;
        let t = if idx.is_some() { tr("Edit Rule") } else { tr("New Rule") };
        crate::style::modal(egui::Id::new("exists_rule")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
            let (_, c) = crate::style::dialog_body(ui, Art::Edit, &t, true, |ui| {
                let mut f = crate::style::Form::new(ui, 272.0, 240.0);
                let head = |f: &mut crate::style::Form, y: f32, t: &str| {
                    let r = f.rect(0.0, y, 272.0, 22.0);
                    f.ui.painter().rect(r, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                    f.ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, t, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
                };
                head(&mut f, 0.0, &tr("Evaluation"));
                let sizes = [SizeCmp::Any, SizeCmp::Larger, SizeCmp::Smaller, SizeCmp::Equal];
                let dates = [DateCmp::Any, DateCmp::Newer, DateCmp::Older, DateCmp::Same];
                f.label(8.0, 40.0, &(colon("Size")));
                let mut sk = sizes.iter().position(|s| *s == rule.size).unwrap_or(0);
                f.combo(114.0, 34.0, 148.0, "rule_size", &sizes.iter().map(|s| size_label(*s)).collect::<Vec<_>>(), &mut sk, true);
                rule.size = sizes[sk];
                f.label(8.0, 68.0, &(colon("Date")));
                let mut dk = dates.iter().position(|d| *d == rule.date).unwrap_or(0);
                f.combo(114.0, 63.0, 148.0, "rule_date", &dates.iter().map(|d| date_label(*d)).collect::<Vec<_>>(), &mut dk, true);
                rule.date = dates[dk];
                head(&mut f, 130.0, &tr("Action"));
                let acts: Vec<String> = Act::ALL.iter().map(|a| a.label()).collect();
                let mut ak = Act::ALL.iter().position(|a| *a == rule.action).unwrap_or(0);
                f.combo(13.0, 163.0, 250.0, "rule_action", &acts, &mut ak, true);
                rule.action = Act::ALL[ak];
                if f.button(108.0, 207.0, Art::Check, &tr("OK"), true) {
                    done = Some(true);
                }
                if f.button(197.0, 207.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                    done = Some(false);
                }
            });
            if c {
                done = Some(false);
            }
        });
        match done {
            Some(true) => {
                let (idx, rule) = (*idx, *rule);
                let dir = match e.tab {
                    1 => &mut e.all.up,
                    2 => &mut e.all.fxp,
                    _ => &mut e.all.down,
                };
                match idx {
                    Some(k) if k < dir.rules.len() => dir.rules[k] = rule,
                    _ => {
                        dir.rules.push(rule);
                        e.sel = Some(dir.rules.len() - 1);
                    }
                }
                e.edit = None;
            }
            Some(false) => e.edit = None,
            None => {}
        }
    }
    if save {
        let _ = std::fs::write(app.paths.file("exists.json"), e.all.encode());
        // für ältere Stellen, die nur eine Regel kennen: Standardaktion des Downloads
        let legacy = match e.all.down.default {
            crate::exists::Act::Overwrite => 0,
            crate::exists::Act::Skip => 2,
            _ => 1,
        };
        app.settings.ini.set("main", "FileExists", legacy.to_string());
        app.settings.save();
        e.open = false;
    }
    e.open = open && e.open;
}

/// Skip-Liste als Fenster über allem: Maske, Geltungsbereich, Entfernen je Zeile.
/// `Some(true)` OK, `Some(false)` Abbrechen, `None` noch offen.
fn skip_modal(ctx: &egui::Context, id: &str, s: &mut SkipDlg) -> Option<bool> {
    use crate::skip::{Scope, SkipRule};
    let scopes = [(Scope::Both, tr("Files && Folders").replace("&&", "&")), (Scope::Files, tr("Files Only")), (Scope::Folders, tr("Folders Only"))];
    let mut result = None;
    let title = tr("Skip List");
    crate::style::modal(egui::Id::new(id)).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Skip, &title, true, |ui| {
            // Kopf Maske | Bereich mit Knöpfen, Liste mit Bearbeiten in der Zeile
            let mut f = crate::style::Form::new(ui, 362.0, 269.0);
            let mut col = |ui: &mut egui::Ui, r: egui::Rect, it: &mut SkipRule, on: bool| {
                let text = scopes.iter().find(|(k, _)| *k == it.scope).map(|(_, t)| t.clone()).unwrap_or_default();
                if on {
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(2.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    egui::ComboBox::from_id_salt(("skip_scope", id)).width(r.width() - 12.0).selected_text(text).show_ui(&mut c, |ui| {
                        for (sc, t) in &scopes {
                            ui.selectable_value(&mut it.scope, *sc, t);
                        }
                    });
                } else {
                    ui.painter().text(r.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), crate::style::pal().weak);
                }
            };
            edit_list(&mut f, (8.0, 8.0, 346.0, 220.0), &format!("{}  |  {}", tr("Mask"), tr("Apply To")), &mut s.rules, &mut s.sel, &mut s.edit, false, &|r: &SkipRule| r.mask.clone(), &|r: &mut SkipRule, v| r.mask = v, &SkipRule::default, Some((165.0, &mut col)));
            if let Some(on) = s.enabled.as_mut() {
                f.check(8.0, 240.0, 180.0, &tr("Use this list"), on, true);
            }
            if f.button_sized(if crate::style::modern() { 205.0 } else { 197.0 }, 236.0, if crate::style::modern() { 64.0 } else { crate::style::BTN.0 }, crate::style::BTN.1, Art::Check, &tr("OK"), true) {
                s.rules.retain(|r| !r.mask.trim().is_empty());
                result = Some(true);
            }
            if f.button(278.0, 236.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || (s.edit.is_none() && f.ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                result = Some(false);
            }
        });
        if x {
            result = Some(false);
        }
    });
    result
}

/// Eigene Skip-Liste der Seite (Knopf in Seitenverwaltung > Übertragung).
fn site_skip(ctx: &egui::Context, m: &mut SiteMgr) {
    let Some(mut s) = m.skip_edit.take() else { return };
    match skip_modal(ctx, "skip_site", &mut s) {
        Some(true) => {
            m.edit.other.retain(|(k, _)| k != "SkipMasks");
            if !s.rules.is_empty() {
                m.edit.other.push(("SkipMasks".into(), crate::skip::encode_list(&s.rules)));
                m.edit.other.sort();
            }
            m.dirty = true;
        }
        Some(false) => {}
        None => m.skip_edit = Some(s),
    }
}

/// Einstellungen > Anzeigen und Bearbeiten > Dateizuordnungen.
pub struct AssocDlg {
    pub rows: Vec<crate::assoc::Assoc>,
    pub sel: Option<usize>,
    pub edit: Option<AssocEdit>,
}

impl AssocDlg {
    pub fn new(rows: Vec<crate::assoc::Assoc>) -> Self {
        AssocDlg { rows, sel: None, edit: None }
    }
}

/// Unterdialog "Neue Dateizuordnung" bzw. "Dateizuordnung bearbeiten".
pub struct AssocEdit {
    /// None: neuer Eintrag.
    pub index: Option<usize>,
    pub item: crate::assoc::Assoc,
    /// Eingabefeld für die nächste Maske.
    pub mask: String,
    pub mask_sel: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    New,
    Delete,
    Edit,
    Group,
    Up,
    Down,
}

/// Knopf mit Pfeil nach oben (Hochladen) in der Leiste der aktiven Bearbeitungen.
fn edit_bar_button(ui: &mut egui::Ui, _up: bool, tip: &str, enabled: bool) -> bool {
    if crate::style::modern() {
        return crate::iconui::tool(ui, vec2(24.0, 22.0), Art::Upload, tip, enabled);
    }
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let pal = crate::style::pal();
    if enabled && resp.hovered() {
        ui.painter().rect(r, 2.0, pal.hover, egui::Stroke::new(1.0, pal.hover_border), egui::StrokeKind::Inside);
    }
    let c = r.center();
    let col = if enabled { egui::Color32::from_rgb(0x2e, 0x7d, 0xd2) } else { pal.weak };
    ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -7.0), c + vec2(6.0, -1.0), c + vec2(-6.0, -1.0)], col, egui::Stroke::NONE));
    ui.painter().rect_filled(egui::Rect::from_center_size(c + vec2(0.0, 3.0), vec2(4.0, 8.0)), 0.0, col);
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    enabled && clicked
}

/// Lupe vor einem Suchfeld, `grip` ist die Dicke des Griffs in "Classic".
fn lens(p: &egui::Painter, center: egui::Pos2, grip: f32) {
    if crate::style::modern() {
        return crate::iconui::paint(p, egui::Rect::from_center_size(center, vec2(16.0, 16.0)), Art::Search, true);
    }
    let (c, col) = (center - vec2(1.5, 1.5), crate::style::pal().accent);
    p.circle_stroke(c, 4.5, egui::Stroke::new(1.6, col));
    p.line_segment([c + vec2(3.2, 3.2), c + vec2(7.0, 7.0)], egui::Stroke::new(grip, col));
}

/// Kleiner Knopf mit Symbol, in "Classic" mit dem Zeichen `sign`.
fn small_tool(ui: &mut egui::Ui, art: Art, sign: &str, tip: &str) -> bool {
    if crate::style::modern() { crate::iconui::tool(ui, vec2(24.0, 20.0), art, tip, true) } else { ui.small_button(sign).on_hover_text(tip).clicked() }
}

/// Kleiner Werkzeugknopf für Listen.
fn tool_button(ui: &mut egui::Ui, tool: Tool, tip: &str, enabled: bool) -> bool {
    if crate::style::modern() {
        let art = match tool {
            Tool::New => Art::Add,
            Tool::Delete => Art::Delete,
            Tool::Edit => Art::Edit,
            Tool::Group => Art::FolderAdd,
            Tool::Up => Art::ArrowUp,
            Tool::Down => Art::ArrowDown,
        };
        return crate::iconui::tool(ui, vec2(24.0, 22.0), art, tip, enabled);
    }
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let pal = crate::style::pal();
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect(r, 2.0, pal.hover, egui::Stroke::new(1.0, pal.hover_border), egui::StrokeKind::Inside);
    }
    let c = r.center();
    let col = |x: egui::Color32| if enabled { x } else { pal.weak };
    match tool {
        Tool::New | Tool::Delete | Tool::Edit | Tool::Group => {
            crate::icons::file(p, egui::Rect::from_center_size(c - vec2(2.0, 0.0), vec2(13.0, 16.0)), egui::Color32::TRANSPARENT);
            let m = c + vec2(4.0, 4.0);
            match tool {
                Tool::New => {
                    let s = egui::Stroke::new(2.0, col(egui::Color32::from_rgb(0x2e, 0x9e, 0x3e)));
                    p.line_segment([m - vec2(4.0, 0.0), m + vec2(4.0, 0.0)], s);
                    p.line_segment([m - vec2(0.0, 4.0), m + vec2(0.0, 4.0)], s);
                }
                Tool::Delete => {
                    let s = egui::Stroke::new(2.0, col(egui::Color32::from_rgb(0xd1, 0x34, 0x38)));
                    p.line_segment([m - vec2(3.5, 3.5), m + vec2(3.5, 3.5)], s);
                    p.line_segment([m + vec2(-3.5, 3.5), m + vec2(3.5, -3.5)], s);
                }
                _ => {
                    p.line_segment([m + vec2(-5.0, 4.0), m + vec2(3.0, -4.0)], egui::Stroke::new(2.5, col(egui::Color32::from_rgb(0xe0, 0x8a, 0x1e))));
                }
            }
        }
        Tool::Up | Tool::Down => {
            let (a, b) = if tool == Tool::Up { (-3.0, 3.0) } else { (3.0, -3.0) };
            let pts = vec![egui::pos2(c.x, c.y + a * 1.3), egui::pos2(c.x + 5.0, c.y + b), egui::pos2(c.x - 5.0, c.y + b)];
            p.add(egui::Shape::convex_polygon(pts, col(pal.text), egui::Stroke::NONE));
        }
    }
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    enabled && clicked
}

/// Haken in einer Tabellenzelle.
fn check_mark(p: &egui::Painter, c: egui::Pos2) {
    let s = egui::Stroke::new(1.6, crate::style::pal().text);
    p.line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.0)], s);
    p.line_segment([c + vec2(-1.0, 3.0), c + vec2(5.0, -4.0)], s);
}

/// Kopfleiste einer Liste mit Titel links und Werkzeugknöpfen rechts.
fn list_head(ui: &mut egui::Ui, w: f32, title: &str, tools: impl FnOnce(&mut egui::Ui)) {
    let pal = crate::style::pal();
    let (head, _) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::hover());
    ui.painter().rect_filled(head, 0.0, pal.header);
    ui.painter().rect_stroke(head, 0.0, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    ui.painter().text(head.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
    let mut t = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(vec2(4.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    t.spacing_mut().item_spacing.x = 2.0;
    tools(&mut t);
}

fn assoc_list(ui: &mut egui::Ui, d: &mut AssocDlg, acts: &[String]) {
    let pal = crate::style::pal();
    let w = 640.0;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let n = d.rows.len();
            let sel = d.sel.filter(|&k| k < n);
            let mut open_edit: Option<Option<usize>> = None;
            list_head(ui, w, &tr("Association List"), |ui| {
                if tool_button(ui, Tool::Down, &tr("Move Down"), sel.is_some_and(|k| k + 1 < n)) {
                    let k = sel.unwrap_or(0);
                    d.rows.swap(k, k + 1);
                    d.sel = Some(k + 1);
                }
                if tool_button(ui, Tool::Up, &tr("Move Up"), sel.is_some_and(|k| k > 0)) {
                    let k = sel.unwrap_or(1);
                    d.rows.swap(k, k - 1);
                    d.sel = Some(k - 1);
                }
                if tool_button(ui, Tool::Edit, &tr("Edit"), sel.is_some()) {
                    open_edit = Some(sel);
                }
                if tool_button(ui, Tool::Delete, &tr("Delete"), sel.is_some()) {
                    if let Some(k) = sel {
                        d.rows.remove(k);
                        d.sel = None;
                    }
                }
                if tool_button(ui, Tool::New, &tr("Add file type"), true) {
                    open_edit = Some(None);
                }
            });
            // Tabelle
            let cols = [(tr("File Pattern"), 210.0), (tr("View"), 70.0), (tr("Edit"), 80.0), (tr("Upload"), 100.0), (tr("Open with"), w - 460.0)];
            let rh = 20.0;
            let (body, _) = ui.allocate_exact_size(vec2(w, 230.0), egui::Sense::hover());
            ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            let font = egui::FontId::proportional(12.0);
            let mut x = body.left() + 1.0;
            let xs: Vec<f32> = cols.iter().map(|(_, cw)| { let s = x; x += cw; s }).collect();
            for (k, (h, _)) in cols.iter().enumerate() {
                ui.painter().text(egui::pos2(xs[k] + 8.0, body.top() + rh / 2.0 + 2.0), egui::Align2::LEFT_CENTER, h, font.clone(), pal.text);
                if k > 0 {
                    ui.painter().vline(xs[k], body.top() + 3.0..=body.top() + rh, egui::Stroke::new(1.0, pal.grid));
                }
            }
            let list = egui::Rect::from_min_max(body.min + vec2(1.0, rh + 4.0), body.max - vec2(1.0, 1.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
            child.spacing_mut().item_spacing = vec2(0.0, 0.0);
            egui::ScrollArea::vertical().id_salt("assoc_rows").auto_shrink([false, false]).show(&mut child, |ui| {
                for (k, a) in d.rows.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(list.width(), rh), egui::Sense::click());
                    let p = ui.painter();
                    if d.sel == Some(k) {
                        p.rect(r, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(r, 0.0, pal.hover);
                    }
                    let cell = |c: usize| egui::pos2(xs[c] + 8.0, r.center().y);
                    let clip = |c: usize| egui::Rect::from_min_max(egui::pos2(xs[c], r.top()), egui::pos2(xs[c] + cols[c].1 - 4.0, r.bottom()));
                    p.with_clip_rect(clip(0)).text(cell(0), egui::Align2::LEFT_CENTER, a.masks.join("; "), font.clone(), pal.text);
                    if a.view {
                        check_mark(p, cell(1) + vec2(6.0, 0.0));
                    }
                    if a.edit {
                        check_mark(p, cell(2) + vec2(6.0, 0.0));
                    }
                    let act = acts.get(a.on_save as usize).cloned().unwrap_or_default();
                    p.with_clip_rect(clip(3)).text(cell(3), egui::Align2::LEFT_CENTER, act, font.clone(), pal.text);
                    let prog = if a.program.is_empty() { tr("(none)") } else if a.program == crate::assoc::INTERNAL { tr("Internal Editor") } else { a.program.clone() };
                    p.with_clip_rect(clip(4)).text(cell(4), egui::Align2::LEFT_CENTER, prog, font.clone(), pal.text);
                    if resp.clicked() {
                        d.sel = Some(k);
                    }
                    if resp.double_clicked() {
                        open_edit = Some(Some(k));
                    }
                }
            });
            if let Some(which) = open_edit {
                let item = match which {
                    Some(k) => d.rows[k].clone(),
                    None => crate::assoc::Assoc { view: true, edit: true, ..Default::default() },
                };
                d.edit = Some(AssocEdit { index: which, item, mask: String::new(), mask_sel: None });
            }
        });
    });
}

fn assoc_edit(ctx: &egui::Context, e: &mut AssocEdit, acts: &[String]) -> Option<bool> {
    let pal = crate::style::pal();
    let title = if e.index.is_some() { tr("Change file type") } else { tr("Add file type") };
    let mut result = None;
    let can_ok = !e.item.masks.is_empty() || !e.mask.trim().is_empty();
    crate::style::modal(egui::Id::new("assoc_edit")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::AppWindow, &title, true, |ui| {
            crate::style::task_layout(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
                    // links: Masken
                    ui.vertical(|ui| {
                        let w = 240.0;
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let mut add = false;
                        let mut del = false;
                        let msel = e.mask_sel.filter(|&k| k < e.item.masks.len());
                        list_head(ui, w, &tr("File Mask"), |ui| {
                            del = tool_button(ui, Tool::Delete, &tr("Delete"), msel.is_some());
                            add = tool_button(ui, Tool::New, &tr("Add"), !e.mask.trim().is_empty());
                        });
                        let resp = ui.add(egui::TextEdit::singleline(&mut e.mask).hint_text("*.txt").desired_width(w).frame(crate::style::field_frame()));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            add = true;
                            resp.request_focus();
                        }
                        if add && !e.mask.trim().is_empty() {
                            let m = e.mask.trim().to_string();
                            if !e.item.masks.contains(&m) {
                                e.item.masks.push(m);
                            }
                            e.mask.clear();
                        }
                        if del {
                            if let Some(k) = msel {
                                e.item.masks.remove(k);
                                e.mask_sel = None;
                            }
                        }
                        let (body, _) = ui.allocate_exact_size(vec2(w, 190.0), egui::Sense::hover());
                        ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        egui::ScrollArea::vertical().id_salt("assoc_masks").auto_shrink([false, false]).show(&mut child, |ui| {
                            for (k, m) in e.item.masks.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(vec2(w - 2.0, 20.0), egui::Sense::click());
                                if e.mask_sel == Some(k) {
                                    ui.painter().rect(r, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
                                }
                                ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, m, egui::FontId::proportional(12.0), pal.text);
                                if resp.clicked() {
                                    e.mask_sel = Some(k);
                                }
                            }
                        });
                    });
                    ui.add_space(14.0);
                    // rechts: Programm und Verwendung
                    ui.vertical(|ui| {
                        ui.set_width(340.0);
                        ui.label(tr("Open with:"));
                        let mut internal = e.item.program == crate::assoc::INTERNAL;
                        if ui.checkbox(&mut internal, tr("Internal Editor")).changed() {
                            e.item.program = if internal { crate::assoc::INTERNAL.into() } else { String::new() };
                        }
                        ui.add_enabled_ui(!internal, |ui| ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut e.item.program).desired_width(300.0).frame(crate::style::field_frame()));
                            if ui.add_sized(vec2(30.0, 22.0), crate::iconui::browse()).clicked() {
                                if let Some(f) = rfd::FileDialog::new().add_filter("Programme", &["exe"]).pick_file() {
                                    e.item.program = f.to_string_lossy().into_owned();
                                }
                            }
                        }));
                        ui.add_space(8.0);
                        ui.checkbox(&mut e.item.view, tr("Use to view files"));
                        ui.checkbox(&mut e.item.edit, tr("Use to edit files"));
                        ui.add_space(8.0);
                        ui.label(tr("Run the following command on save:"));
                        let cur = acts.get(e.item.on_save as usize).cloned().unwrap_or_default();
                        egui::ComboBox::from_id_salt("assoc_onsave").width(334.0).selected_text(cur).show_ui(ui, |ui| {
                            for (k, a) in acts.iter().enumerate() {
                                ui.selectable_value(&mut e.item.on_save, k as u8, a);
                            }
                        });
                        ui.add_space(8.0);
                        ui.checkbox(&mut e.item.backup, tr("Keep the previous version on the server when uploading"));
                    });
                });
            }, |ui| {
                if ui.add_sized(vec2(88.0, 24.0), bt(Art::Cancel, tr("&Cancel"))).clicked() {
                    result = Some(false);
                }
                if ui.add_enabled(can_ok, bt(Art::Check, tr("OK")).min_size(vec2(88.0, 24.0))).clicked() {
                    result = Some(true);
                }
            });
        });
        // eine noch nicht hinzugefügte Maske zählt mit
        if result == Some(true) {
            let m = e.mask.trim().to_string();
            if !m.is_empty() && !e.item.masks.contains(&m) {
                e.item.masks.push(m);
            }
        }
        if x || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            result = Some(false);
        }
    });
    result
}

/// Zustand von "Benutzter Speicher auf Festplatte".
pub struct SpaceDlg {
    pub pane: usize,
    /// In ausgewählten Ordnern starten (sonst im Pfad).
    pub selected: bool,
    pub path: String,
    pub follow_links: bool,
    pub depth: u32,
    pub running: Option<u64>,
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    /// Für den Balken: gelesene und insgesamt gefundene Ordner.
    pub scanned: u64,
    pub known: u64,
    pub status: String,
    pub details: bool,
    /// Je Ordner: Pfad, Dateien, Unterordner, Bytes.
    pub rows: Vec<(String, u64, u64, u64)>,
}

impl SpaceDlg {
    pub fn new(pane: usize, path: String) -> Self {
        SpaceDlg { pane, selected: false, path, follow_links: false, depth: 0, running: None, files: 0, dirs: 0, bytes: 0, scanned: 0, known: 0, status: String::new(), details: false, rows: Vec::new() }
    }

    /// Ein gelesener Ordner.
    pub fn add(&mut self, path: &str, entries: &[FileEntry]) {
        let real = entries.iter().filter(|e| e.name != "." && e.name != "..");
        let (mut f, mut d, mut b) = (0, 0, 0);
        for e in real {
            if e.is_dir {
                d += 1;
            } else {
                f += 1;
                b += e.size;
            }
        }
        self.files += f;
        self.dirs += d;
        self.bytes += b;
        self.scanned += 1;
        self.known += d;
        self.status = path.to_string();
        self.rows.push((path.to_string(), f, d, b));
    }
}

fn space_form(app: &mut App, ui: &mut egui::Ui, s: &mut SpaceDlg, h: f32) {
    let mut f = crate::style::Form::new(ui, 480.0, h);
    let running = s.running.is_some();
    if f.radio(8.0, 22.0, 84.0, &(colon("Start in")), !s.selected) {
        s.selected = false;
    }
    f.edit(94.0, 20.0, 379.0, &mut s.path, !s.selected && !running);
    if f.radio(8.0, 49.0, 364.0, &tr("Begin in these folders"), s.selected) {
        s.selected = true;
    }
    // Mit Symbol sind die Knöpfe rechts breiter
    let (bx, bw) = if crate::style::modern() { (378.0, 96.0) } else { (400.0, crate::style::BTN.0) };
    f.group(8.0, 72.0, bx - 19.0, 96.0, &tr("Options"));
    {
        let mut g = f.at(8.0, 72.0);
        let mut list = true;
        g.check(8.0, 20.0, 344.0, &tr("Include all subfolders in the listing"), &mut list, false);
        g.check(8.0, 42.0, 344.0, &tr("Include linked folders and their content"), &mut s.follow_links, !running);
        g.label(8.0, 69.0, &tr("Scan Depth"));
        g.spin(79.0, 64.0, 55.0, &mut s.depth, 999, !running);
        g.label(145.0, 67.0, &format!("({})", tr("0 means unlimited")));
    }
    let check = if running { tr("Stop") } else { tr("Check") };
    if f.button_sized(bx, 76.0, bw, crate::style::BTN.1, Art::Check, &check, true) {
        if running {
            if let Some(h) = app.panes[s.pane].session() {
                h.abort.set();
            }
        } else {
            let base = app.panes[s.pane].path.clone();
            let roots: Vec<String> = if s.selected {
                app.panes[s.pane].selected_entries().into_iter().filter(|e| e.is_dir).map(|e| crate::remote::remote_join(&base, &e.name)).collect()
            } else {
                vec![if s.path.trim().is_empty() { base } else { s.path.trim().to_string() }]
            };
            if !roots.is_empty() && app.panes[s.pane].connected() {
                let id = app.next_id;
                app.next_id += 1;
                *s = SpaceDlg { pane: s.pane, selected: s.selected, path: s.path.clone(), follow_links: s.follow_links, depth: s.depth, details: s.details, known: roots.len() as u64, running: Some(id), ..SpaceDlg::new(s.pane, String::new()) };
                app.panes[s.pane].send(Cmd::Scan { id, roots, depth: s.depth, follow_links: s.follow_links });
            }
        }
    }
    if f.button_sized(bx, 109.0, bw, crate::style::BTN.1, Art::Info, &tr("&Details").replace('&', ""), true) {
        s.details = !s.details;
    }
    f.group(7.0, 174.0, 467.0, 51.0, &tr("Results"));
    f.text(15.0, 196.0, 120.0, &format!("{} {}", s.files, tr("Files")));
    f.text(130.0, 196.0, 120.0, &format!("{} {}", s.dirs, tr("Folders")));
    f.text(240.0, 196.0, 230.0, &format!("{} {}", files::size_total(s.bytes), tr("Space in use")));
    let frac = if s.running.is_some() { s.scanned as f32 / s.known.max(1) as f32 } else if s.scanned > 0 { 1.0 } else { 0.0 };
    f.progress(8.0, 234.0, 466.0, 17.0, frac);
    if s.details {
        // Liste je Ordner
        let lv = f.rect(8.0, 261.0, 468.0, 150.0);
        let pal = crate::style::pal();
        f.ui.painter().rect(lv, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        let cols = [(tr("Folder"), lv.width() - 290.0, false), (tr("Files"), 90.0, true), (tr("Folders"), 90.0, true), (tr("Size"), 100.0, true)];
        let font = egui::FontId::proportional(12.0);
        let mut x = lv.left();
        let xs: Vec<(f32, f32)> = cols.iter().map(|(_, w, _)| { let a = x; x += w; (a, a + w) }).collect();
        for (k, (t, _, right)) in cols.iter().enumerate() {
            let (a, b) = xs[k];
            let pos = if *right { egui::pos2(b - 6.0, lv.top() + 10.0) } else { egui::pos2(a + 6.0, lv.top() + 10.0) };
            f.ui.painter().text(pos, if *right { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER }, t, font.clone(), pal.text);
        }
        let list = egui::Rect::from_min_max(lv.min + vec2(1.0, 21.0), lv.max - vec2(1.0, 1.0));
        let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical().id_salt("space_rows").auto_shrink([false, false]).stick_to_bottom(true).show(&mut child, |ui| {
            for (p, nf, nd, nb) in &s.rows {
                let (r, _) = ui.allocate_exact_size(vec2(list.width(), 18.0), egui::Sense::hover());
                let pt = ui.painter();
                let vals = [p.clone(), nf.to_string(), nd.to_string(), files::size_total(*nb)];
                for (k, v) in vals.iter().enumerate() {
                    let (a, b) = xs[k];
                    let clip = egui::Rect::from_min_max(egui::pos2(a, r.top()), egui::pos2(b - 2.0, r.bottom()));
                    let (pos, al) = if cols[k].2 { (egui::pos2(b - 6.0, r.center().y), egui::Align2::RIGHT_CENTER) } else { (egui::pos2(a + 6.0, r.center().y), egui::Align2::LEFT_CENTER) };
                    pt.with_clip_rect(clip).text(pos, al, v, font.clone(), pal.text);
                }
            }
        });
    }
    // Statuszeile unten
    let sb = f.rect(0.0, h - 19.0, 480.0, 19.0);
    let pal = crate::style::pal();
    f.ui.painter().hline(sb.x_range(), sb.top(), egui::Stroke::new(1.0, pal.line));
    f.ui.painter().with_clip_rect(sb).text(sb.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, &s.status, egui::FontId::proportional(11.5), pal.text);
}

/// Zustand der Serverdateisuche.
pub struct FindDlg {
    pub pane: usize,
    pub tab: usize,
    pub name: String,
    pub look_in: String,
    pub site: String,
    /// Reiter Datum: 0 alle, 1 zwischen, 2 letzte Monate, 3 letzte Tage.
    pub date_mode: usize,
    pub date_from: String,
    pub date_to: String,
    pub months: u32,
    pub days: u32,
    pub kind: usize,
    pub size_rule: usize,
    pub size_kb: u32,
    pub depth: u32,
    pub no_links: bool,
    pub running: Option<u64>,
    pub scanned: u64,
    pub known: u64,
    pub criteria: crate::search::Criteria,
    /// Treffer: Ordner und Eintrag.
    pub hits: Vec<(String, FileEntry)>,
    pub sel: Option<usize>,
    pub filter: String,
    pub status: String,
}

impl FindDlg {
    pub fn new(pane: usize, look_in: String, site: String) -> Self {
        let today = chrono::Local::now().format("%d.%m.%Y").to_string();
        FindDlg {
            pane, tab: 0, name: "*".into(), look_in, site, date_mode: 0, date_from: today.clone(), date_to: today, months: 1, days: 1, kind: 0, size_rule: 0, size_kb: 0,
            depth: 0, no_links: true, running: None, scanned: 0, known: 0, criteria: crate::search::Criteria { masks: crate::search::parse_masks("*"), ..Default::default() }, hits: Vec::new(), sel: None, filter: String::new(), status: String::new(),
        }
    }

    fn criteria(&self) -> crate::search::Criteria {
        use crate::search::DateRule;
        let day = |s: &str| chrono::NaiveDate::parse_from_str(s.trim(), "%d.%m.%Y").ok();
        let date = match self.date_mode {
            1 => match (day(&self.date_from), day(&self.date_to)) {
                (Some(a), Some(b)) => DateRule::Between(a, b),
                _ => DateRule::Any,
            },
            2 => DateRule::LastMonths(self.months.max(1)),
            3 => DateRule::LastDays(self.days.max(1)),
            _ => DateRule::Any,
        };
        crate::search::Criteria { masks: crate::search::parse_masks(&self.name), kind: self.kind as u8, size_rule: self.size_rule as u8, size_kb: self.size_kb as u64, date }
    }

    pub fn add(&mut self, path: &str, entries: &[FileEntry], today: chrono::NaiveDate) {
        self.scanned += 1;
        self.known += entries.iter().filter(|e| e.is_dir && e.name != "." && e.name != "..").count() as u64;
        self.status = path.to_string();
        for e in entries.iter().filter(|e| e.name != "." && e.name != "..") {
            if crate::search::matches(&self.criteria, e, today) {
                self.hits.push((path.to_string(), e.clone()));
            }
        }
    }
}

fn find_form(app: &mut App, ui: &mut egui::Ui, f: &mut FindDlg, actions: &mut Vec<Action>) {
    let (w, h) = (586.0, 397.0);
    let mut form = crate::style::Form::new(ui, w, h);
    let running = f.running.is_some();
    let labels = [tr("Search"), tr("Date"), tr("Advanced")];
    let (px, py) = form.tabs(9.0, 8.0, 483.0, 167.0, &labels, &mut f.tab);
    {
        let mut g = form.at(px, py);
        let right = |g: &mut crate::style::Form, y: f32, t: &str| {
            let w = g.ui.painter().layout_no_wrap(t.to_string(), egui::FontId::proportional(12.0), egui::Color32::BLACK).size().x;
            g.label(83.0 - w, y, t);
        };
        match f.tab {
            0 => {
                right(&mut g, 19.0, &tr("Named:"));
                g.edit(88.0, 16.0, 383.0, &mut f.name, !running);
                right(&mut g, 51.0, &tr("Look in:"));
                g.edit(88.0, 48.0, 383.0, &mut f.look_in, !running);
                right(&mut g, 84.0, &tr("Site:"));
                let mut site = f.site.clone();
                g.edit(88.0, 80.0, 383.0, &mut site, false);
                right(&mut g, 111.0, &(colon("Progress")));
                let frac = if running { f.scanned as f32 / f.known.max(1) as f32 } else if f.scanned > 0 { 1.0 } else { 0.0 };
                g.progress(88.0, 110.0, 383.0, 18.0, frac);
            }
            1 => {
                let on = !running;
                if g.radio(10.0, 9.0, 113.0, &tr("All files"), f.date_mode == 0) {
                    f.date_mode = 0;
                }
                if g.radio(10.0, 36.0, 74.0, &tr("Between"), f.date_mode == 1) {
                    f.date_mode = 1;
                }
                g.edit(88.0, 33.0, 88.0, &mut f.date_from, on && f.date_mode == 1);
                g.label(183.0, 37.0, &tr("and"));
                g.edit(213.0, 33.0, 88.0, &mut f.date_to, on && f.date_mode == 1);
                if g.radio(10.0, 63.0, 144.0, &tr("In the last"), f.date_mode == 2) {
                    f.date_mode = 2;
                }
                g.spin(158.0, 62.0, 46.0, &mut f.months, 999, on && f.date_mode == 2);
                g.label(210.0, 65.0, &tr("month(s)"));
                if g.radio(10.0, 90.0, 144.0, &tr("In the last"), f.date_mode == 3) {
                    f.date_mode = 3;
                }
                g.spin(158.0, 90.0, 46.0, &mut f.days, 999, on && f.date_mode == 3);
                g.label(210.0, 93.0, &tr("day(s)"));
            }
            _ => {
                right(&mut g, 19.0, &(colon("Type")));
                g.combo(88.0, 16.0, 158.0, "find_kind", &[tr("All"), tr("Files"), tr("Folders")], &mut f.kind, !running);
                right(&mut g, 52.0, &tr("Size is:"));
                g.combo(88.0, 48.0, 97.0, "find_size", &[String::new(), tr("At least"), tr("At most")], &mut f.size_rule, !running);
                g.spin(190.0, 48.0, 56.0, &mut f.size_kb, 99_999_999, !running && f.size_rule > 0);
                g.label(252.0, 51.0, "KB");
                right(&mut g, 84.0, &(colon("Search Depth")));
                g.spin(88.0, 80.0, 158.0, &mut f.depth, 999, !running);
                g.label(252.0, 84.0, &format!("({})", tr("0 means unlimited")));
                g.check(88.0, 111.0, 381.0, &tr("Do not follow directory links"), &mut f.no_links, !running);
            }
        }
    }
    let (bx, bw) = if crate::style::modern() { (496.0, 84.0) } else { (505.0, 75.0) };
    if form.button_sized(bx, 28.0, bw, 25.0, Art::Search, &tr("Find"), !running) && app.panes[f.pane].connected() {
        let id = app.next_id;
        app.next_id += 1;
        f.criteria = f.criteria();
        f.hits.clear();
        f.sel = None;
        f.scanned = 0;
        f.known = 1;
        f.running = Some(id);
        let root = if f.look_in.trim().is_empty() { app.panes[f.pane].path.clone() } else { f.look_in.trim().to_string() };
        app.panes[f.pane].send(Cmd::Scan { id, roots: vec![root], depth: f.depth, follow_links: !f.no_links });
    }
    if form.button_sized(bx, 60.0, bw, 25.0, Art::Stop, &tr("Stop"), running) {
        if let Some(hd) = app.panes[f.pane].session() {
            hd.abort.set();
        }
    }
    // Ergebnisliste
    let pal = crate::style::pal();
    let lv = form.rect(0.0, 182.0, w, 167.0);
    form.ui.painter().hline(lv.x_range(), lv.top() - 1.0, egui::Stroke::new(1.0, pal.line));
    form.ui.painter().rect_filled(lv, 0.0, pal.surface);
    let cols = [(tr("Name"), 137.0, false), (tr("In Folder"), 150.0, false), (tr("Size"), 100.0, true), (tr("Date Modified"), 130.0, false), (tr("Owner"), 112.0, false), (tr("Group"), 100.0, false), (tr("Attributes"), 90.0, false)];
    let font = egui::FontId::proportional(12.0);
    let mut x = lv.left();
    let xs: Vec<(f32, f32)> = cols.iter().map(|(_, cw, _)| { let a = x; x += cw; (a, a + cw) }).collect();
    let head = egui::Rect::from_min_size(lv.min, vec2(lv.width(), 22.0));
    for (k, (t, _, right)) in cols.iter().enumerate() {
        let (a, b) = xs[k];
        let clip = egui::Rect::from_min_max(egui::pos2(a, head.top()), egui::pos2(b.min(lv.right()), head.bottom())).intersect(lv);
        let (pos, al) = if *right { (egui::pos2(b - 6.0, head.center().y), egui::Align2::RIGHT_CENTER) } else { (egui::pos2(a + 6.0, head.center().y), egui::Align2::LEFT_CENTER) };
        form.ui.painter().with_clip_rect(clip).text(pos, al, t, font.clone(), pal.text);
        if k > 0 && a < lv.right() {
            form.ui.painter().vline(a, head.y_range(), egui::Stroke::new(1.0, pal.grid));
        }
    }
    let list = egui::Rect::from_min_max(lv.min + vec2(0.0, 23.0), lv.max);
    let filt = f.filter.trim().to_lowercase();
    let mut open_dir: Option<String> = None;
    let mut queue: Option<usize> = None;
    let mut child = form.ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
    child.set_clip_rect(list);
    egui::ScrollArea::vertical().id_salt("find_rows").auto_shrink([false, false]).show(&mut child, |ui| {
        for (k, (dir, e)) in f.hits.iter().enumerate() {
            if !filt.is_empty() && !e.name.to_lowercase().contains(&filt) {
                continue;
            }
            let (r, resp) = ui.allocate_exact_size(vec2(list.width(), 18.0), egui::Sense::click());
            let p = ui.painter();
            if f.sel == Some(k) {
                p.rect(r, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(r, 0.0, pal.hover);
            }
            let date = e.modified.map(|d| d.format("%d.%m.%Y %H:%M").to_string()).unwrap_or_default();
            let size = if e.is_dir { String::new() } else { files::size_total(e.size) };
            let vals = [e.name.clone(), dir.clone(), size, date, e.owner.clone(), e.group.clone(), e.attrib.clone()];
            for (c, v) in vals.iter().enumerate() {
                let (a, b) = xs[c];
                let clip = egui::Rect::from_min_max(egui::pos2(a, r.top()), egui::pos2(b - 2.0, r.bottom())).intersect(list);
                let (pos, al) = if cols[c].2 { (egui::pos2(b - 6.0, r.center().y), egui::Align2::RIGHT_CENTER) } else { (egui::pos2(a + 6.0, r.center().y), egui::Align2::LEFT_CENTER) };
                p.with_clip_rect(clip).text(pos, al, v, font.clone(), pal.text);
            }
            if resp.clicked() || resp.secondary_clicked() {
                f.sel = Some(k);
            }
            if resp.double_clicked() {
                open_dir = Some(dir.clone());
            }
            let d2 = dir.clone();
            resp.context_menu(|ui| {
                if ui.add(mi(Art::QueueAdd, tr("Queue"))).clicked() {
                    queue = Some(k);
                    ui.close();
                }
                if ui.add(mi(Art::Open, tr("Open Folder"))).clicked() {
                    open_dir = Some(d2.clone());
                    ui.close();
                }
            });
        }
    });
    if let Some(d) = open_dir {
        app.panes[f.pane].send(Cmd::Cd(d));
    }
    if let Some(k) = queue {
        let (dir, e) = f.hits[k].clone();
        let li = 1 - f.pane;
        if !app.panes[li].is_remote() {
            let id = app.next_id;
            app.next_id += 1;
            app.queue.push(crate::app::QueueItem {
                id,
                kind: crate::app::QKind::Download,
                name: e.name.clone(),
                src_pane: app.panes[f.pane].id,
                dst_pane: app.panes[li].id,
                src: crate::remote::remote_join(&dir, &e.name),
                dst: format!("{}\\{}", app.panes[li].path, crate::remote::local_name(&e.name)),
                size: e.size,
                is_dir: e.is_dir,
                status: crate::app::QStatus::Pending,
                remark: String::new(),
                src_site: app.site_of_pane(f.pane),
                dst_site: String::new(),
            });
        }
    }
    let _ = actions;
    // Filterzeile unten (pBar) und Statuszeile
    let bar = form.rect(0.0, 349.0, w, 29.0);
    form.ui.painter().rect_filled(bar, 0.0, pal.bg);
    // Lupe
    lens(form.ui.painter(), egui::pos2(bar.left() + 13.5, bar.center().y + 0.5), 2.0);
    let r = form.rect(26.0, 353.0, 556.0, 22.0);
    form.place(r, |ui| ui.add(egui::TextEdit::singleline(&mut f.filter).hint_text(tr("Search...")).desired_width(546.0).frame(crate::style::field_frame())));
    let sb = form.rect(0.0, 378.0, w, 19.0);
    form.ui.painter().hline(sb.x_range(), sb.top(), egui::Stroke::new(1.0, pal.line));
    form.ui.painter().with_clip_rect(sb).text(sb.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, &f.status, egui::FontId::proportional(11.5), pal.text);
}

/// Optionen > Filter: ASCII, Überspringen, Priorität, Hervorheben.
pub struct FilterDlg {
    pub tab: usize,
    pub ascii: Vec<String>,
    pub skip: Vec<crate::skip::SkipRule>,
    pub priority: Vec<String>,
    pub highlight: Vec<(String, egui::Color32)>,
    pub hl_on: bool,
    pub skip_color: egui::Color32,
    sel: Option<usize>,
    edit: Option<(usize, String)>,
    apply: bool,
}

impl FilterDlg {
    pub fn load(app: &App) -> Self {
        let ini = &app.settings.ini;
        let skip_color = crate::prefs::color_of(ini.get_or("filter", "SkipColor", "")).unwrap_or(egui::Color32::from_gray(0x80));
        FilterDlg {
            tab: 0,
            ascii: app.settings.list("ASCII"),
            skip: crate::skip::decode_list(ini.get_or("SkipList", "Entries", "")),
            priority: app.settings.priority(),
            highlight: app.settings.highlight(),
            hl_on: app.opt("filter/HighlightOn", true),
            skip_color,
            sel: None,
            edit: None,
            apply: false,
        }
    }

    fn save(&self, app: &mut App) {
        let ascii: Vec<String> = self.ascii.iter().map(|a| a.trim().trim_start_matches('*').to_lowercase()).filter(|a| !a.is_empty()).collect();
        app.settings.set_list("ASCII", &ascii);
        app.settings.set_list("PRIORITY", &self.priority);
        let hl: Vec<String> = crate::filters::encode_highlight(&self.highlight).lines().map(str::to_string).collect();
        app.settings.set_list("highlight", &hl);
        app.settings.ini.set("SkipList", "Entries", crate::skip::encode_list(&self.skip));
        app.settings.ini.set("filter", "HighlightOn", if self.hl_on { "1" } else { "0" });
        let c = self.skip_color;
        app.settings.ini.set("filter", "SkipColor", format!("{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()));
        app.settings.save();
    }
}

/// Eine bearbeitbare Liste: Kopfleiste mit Werkzeugknöpfen, Zeilen mit
/// Bearbeiten direkt in der Liste (Doppelklick oder Knopf), optional eine rechte Spalte.
#[allow(clippy::too_many_arguments)]
fn edit_list<T>(
    f: &mut crate::style::Form,
    (x, y, w, h): (f32, f32, f32, f32),
    title: &str,
    items: &mut Vec<T>,
    sel: &mut Option<usize>,
    edit: &mut Option<(usize, String)>,
    updown: bool,
    name: &dyn Fn(&T) -> String,
    set: &dyn Fn(&mut T, String),
    new: &dyn Fn() -> T,
    right: Option<(f32, &mut dyn FnMut(&mut egui::Ui, egui::Rect, &mut T, bool))>,
) {
    let pal = crate::style::pal();
    let n = items.len();
    let cur = sel.filter(|&k| k < n);
    let head = f.rect(x, y, w, 27.0);
    let mut hu = f.ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
    hu.spacing_mut().item_spacing = vec2(0.0, 0.0);
    list_head(&mut hu, w, title, |ui| {
        if updown {
            if tool_button(ui, Tool::Down, &tr("Move Down"), cur.is_some_and(|k| k + 1 < n)) {
                let k = cur.unwrap_or(0);
                items.swap(k, k + 1);
                *sel = Some(k + 1);
            }
            if tool_button(ui, Tool::Up, &tr("Move Up"), cur.is_some_and(|k| k > 0)) {
                let k = cur.unwrap_or(1);
                items.swap(k, k - 1);
                *sel = Some(k - 1);
            }
        }
        if tool_button(ui, Tool::Edit, &tr("Edit"), cur.is_some()) {
            if let Some(k) = cur {
                *edit = Some((k, name(&items[k])));
            }
        }
        if tool_button(ui, Tool::Delete, &tr("Delete"), cur.is_some()) {
            if let Some(k) = cur {
                items.remove(k);
                *sel = None;
                *edit = None;
            }
        }
        if tool_button(ui, Tool::New, &tr("Add"), true) {
            items.push(new());
            *sel = Some(items.len() - 1);
            *edit = Some((items.len() - 1, String::new()));
        }
    });
    let body = f.rect(x, y + 27.0, w, h - 27.0);
    f.ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let list = body.shrink(1.0);
    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut right = right;
    let mut commit: Option<(usize, Option<String>)> = None;
    egui::ScrollArea::vertical().id_salt(("edit_list", title)).auto_shrink([false, false]).show(&mut child, |ui| {
        for k in 0..items.len() {
            let (r, resp) = ui.allocate_exact_size(vec2(list.width(), 20.0), egui::Sense::click());
            let on = *sel == Some(k);
            if on {
                ui.painter().rect(r, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
            }
            let rw = right.as_ref().map(|(w, _)| *w).unwrap_or(0.0);
            let left = egui::Rect::from_min_max(r.min, egui::pos2(r.right() - rw, r.bottom()));
            match edit.as_mut().filter(|(e, _)| *e == k) {
                Some((_, buf)) => {
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(left.shrink2(vec2(2.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    let te = c.add(egui::TextEdit::singleline(buf).desired_width(left.width() - 10.0).frame(crate::style::field_frame()));
                    te.request_focus();
                    if c.input(|i| i.key_pressed(egui::Key::Escape)) {
                        commit = Some((k, None));
                    } else if te.lost_focus() {
                        commit = Some((k, Some(buf.clone())));
                    }
                }
                None => {
                    ui.painter().with_clip_rect(left).text(left.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, name(&items[k]), egui::FontId::proportional(12.0), pal.text);
                }
            }
            if let Some((rw, paint)) = right.as_mut() {
                let rr = egui::Rect::from_min_max(egui::pos2(r.right() - *rw, r.top()), r.max);
                paint(ui, rr, &mut items[k], on);
            }
            if resp.clicked() {
                *sel = Some(k);
            }
            if resp.double_clicked() {
                *edit = Some((k, name(&items[k])));
            }
        }
    });
    if let Some((k, v)) = commit {
        *edit = None;
        match v.map(|s| s.trim().to_string()) {
            Some(s) if !s.is_empty() && k < items.len() => set(&mut items[k], s),
            _ => {
                // leer gelassen oder abgebrochen: ein neuer, leerer Eintrag fällt weg
                if k < items.len() && name(&items[k]).is_empty() {
                    items.remove(k);
                    *sel = None;
                }
            }
        }
    }
}

fn filter_form(ui: &mut egui::Ui, d: &mut FilterDlg) -> Option<bool> {
    use crate::skip::{Scope, SkipRule};
    let mut result = None;
    let mut f = crate::style::Form::new(ui, 480.0, 456.0);
    let labels = [tr("ASCII"), tr("Skip List"), tr("Priority List"), tr("Highlight")];
    let before = d.tab;
    let (px, py) = f.tabs(8.0, 8.0, 464.0, 406.0, &labels, &mut d.tab);
    if d.tab != before {
        d.sel = None;
        d.edit = None;
    }
    let FilterDlg { tab, ascii, skip, priority, highlight, hl_on, skip_color, sel, edit, .. } = d;
    let mut g = f.at(px, py);
    match *tab {
        0 => {
            edit_list(&mut g, (8.0, 8.0, 439.0, 288.0), &tr("ASCII File Types"), ascii, sel, edit, false, &|s: &String| s.clone(), &|s: &mut String, v| *s = v, &String::new, None);
            g.note(8.0, 305.0, 435.0, &tr("Files with these extensions are transferred in ASCII mode when the transfer mode is Auto."));
        }
        1 => {
            let scopes = [(Scope::Both, tr("Files && Folders")), (Scope::Files, tr("Files Only")), (Scope::Folders, tr("Folders Only"))];
            let mut col = |ui: &mut egui::Ui, r: egui::Rect, it: &mut SkipRule, on: bool| {
                let text = scopes.iter().find(|(s, _)| *s == it.scope).map(|(_, t)| t.replace("&&", "&")).unwrap_or_default();
                if on {
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(2.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    egui::ComboBox::from_id_salt("skip_scope").width(r.width() - 12.0).selected_text(text).show_ui(&mut c, |ui| {
                        for (s, t) in &scopes {
                            ui.selectable_value(&mut it.scope, *s, t.replace("&&", "&"));
                        }
                    });
                } else {
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), crate::style::pal().weak);
                }
            };
            edit_list(&mut g, (8.0, 8.0, 439.0, 206.0), &tr("Skip List"), skip, sel, edit, false, &|r: &SkipRule| r.mask.clone(), &|r: &mut SkipRule, v| r.mask = v, &SkipRule::default, Some((195.0, &mut col)));
            g.label(8.0, 228.0, &tr("Shows skipped entries in"));
            let r = g.rect(8.0, 248.0, 60.0, 22.0);
            g.place(r, |ui| egui::color_picker::color_edit_button_srgba(ui, skip_color, egui::color_picker::Alpha::Opaque));
        }
        2 => {
            edit_list(&mut g, (8.0, 8.0, 439.0, 288.0), &tr("Priority List"), priority, sel, edit, true, &|s: &String| s.clone(), &|s: &mut String, v| *s = v, &String::new, None);
            g.note(8.0, 305.0, 435.0, &tr("All files are transferred in the order of the priority list. Files that are not in it keep their original order."));
        }
        _ => {
            let mut col = |ui: &mut egui::Ui, r: egui::Rect, it: &mut (String, egui::Color32), _on: bool| {
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(4.0, 1.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                egui::color_picker::color_edit_button_srgba(&mut c, &mut it.1, egui::color_picker::Alpha::Opaque);
                c.label(egui::RichText::new(&it.0).color(it.1));
            };
            edit_list(&mut g, (8.0, 8.0, 439.0, 288.0), &tr("Highlight"), highlight, sel, edit, true, &|h: &(String, egui::Color32)| h.0.clone(), &|h: &mut (String, egui::Color32), v| h.0 = v, &|| (String::new(), egui::Color32::from_rgb(0, 128, 0)), Some((160.0, &mut col)));
            g.check(8.0, 303.0, 300.0, &tr("Enable highlighting"), hl_on, true);
        }
    }
    // Beschreibungstexte umbrechen
    if f.button(231.0, 423.0, Art::Check, &tr("OK"), true) {
        result = Some(true);
    }
    if f.button(314.0, 423.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
        result = Some(false);
    }
    if f.button(396.0, 423.0, Art::Check, &tr("Apply"), true) {
        d.apply = true;
    }
    result
}

/// Befehle bearbeiten: Gruppen und Befehle links, rechts Name, Kürzel und Befehlszeilen.
pub struct CmdsDlg {
    pub groups: Vec<crate::commands::CmdGroup>,
    pub sel: Option<CmdSel>,
    /// Zugeklappte Gruppen (Weg wie in [`crate::commands::CmdRef`]).
    pub collapsed: std::collections::HashSet<Vec<usize>>,
    /// Innenfläche und Breite des Baums, gemerkt unter [EditCommands].
    pub body: egui::Vec2,
    pub tree_w: f32,
    placed: bool,
    help: bool,
    apply: bool,
    /// Meldung nach Import oder Export, als Nachricht angezeigt.
    message: Option<String>,
}

/// Bearbeiten im Befehlsbaum, aus der Kopfleiste und dem Kontextmenü.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CmdOp {
    NewGroup,
    NewCmd,
    Delete,
    Copy,
    Sort,
    Import,
    Export,
}

/// Auswahl im Befehlsbaum.
#[derive(Clone, Debug, PartialEq)]
pub enum CmdSel {
    Group(Vec<usize>),
    Cmd(crate::commands::CmdRef),
}

/// Innenfläche in Grundgröße.
pub const CMDS_BODY: egui::Vec2 = egui::Vec2::new(592.0, 490.0);
const CMDS_TREE_W: f32 = 234.0;
/// Mindestbreite rechts, so breit brauchen Name und Kürzel.
const CMDS_RIGHT_MIN: f32 = 300.0;

impl CmdsDlg {
    pub fn new(mut groups: Vec<crate::commands::CmdGroup>) -> Self {
        // die Gruppe ohne Namen steht immer vorn
        if groups.first().is_none_or(|g| !g.name.is_empty()) {
            groups.insert(0, crate::commands::CmdGroup::default());
        }
        CmdsDlg { groups, sel: None, collapsed: Default::default(), body: CMDS_BODY, tree_w: 0.0, placed: false, help: false, apply: false, message: None }
    }

    /// Löschen und Kopieren gehen für Befehle und benannte Gruppen.
    fn can_delete(&self) -> bool {
        match self.valid_sel() {
            Some(CmdSel::Cmd(_)) => true,
            Some(CmdSel::Group(p)) => p.as_slice() != [0],
            None => false,
        }
    }

    /// Geschwisterliste der Gruppe `p` (oberste Ebene oder Untergruppen der Elterngruppe).
    fn siblings(&mut self, p: &[usize]) -> Option<&mut Vec<crate::commands::CmdGroup>> {
        match p.split_last()? {
            (_, []) => Some(&mut self.groups),
            (_, parent) => crate::commands::group_mut(&mut self.groups, parent).map(|g| &mut g.groups),
        }
    }

    pub fn run(&mut self, op: CmdOp) {
        use crate::commands::{group_mut, CmdGroup, CmdRef, UserCmd};
        let sel = self.valid_sel();
        let named = |s: &Option<CmdSel>| match s {
            Some(CmdSel::Group(p)) if p.as_slice() != [0] => Some(p.clone()),
            _ => None,
        };
        match op {
            CmdOp::NewCmd => {
                let t = self.target();
                if let Some(g) = group_mut(&mut self.groups, &t) {
                    g.cmds.push(UserCmd { name: tr("New Command"), ..Default::default() });
                    let cmd = g.cmds.len() - 1;
                    self.reveal(&t);
                    self.sel = Some(CmdSel::Cmd(CmdRef { groups: t, cmd }));
                }
            }
            CmdOp::NewGroup => {
                let t = self.target();
                let new = CmdGroup { name: tr("New Group"), ..Default::default() };
                if t.as_slice() == [0] {
                    self.groups.push(new);
                    self.sel = Some(CmdSel::Group(vec![self.groups.len() - 1]));
                } else if let Some(g) = group_mut(&mut self.groups, &t) {
                    g.groups.push(new);
                    let mut p = t.clone();
                    p.push(g.groups.len() - 1);
                    self.reveal(&t);
                    self.sel = Some(CmdSel::Group(p));
                }
            }
            CmdOp::Delete if self.can_delete() => {
                match &sel {
                    Some(CmdSel::Cmd(at)) => {
                        if let Some(g) = group_mut(&mut self.groups, &at.groups) {
                            g.cmds.remove(at.cmd);
                        }
                    }
                    Some(CmdSel::Group(p)) => {
                        if let (Some(list), Some(&last)) = (self.siblings(p), p.last()) {
                            list.remove(last);
                        }
                    }
                    None => {}
                }
                // die Wege dahinter haben sich verschoben
                self.collapsed.clear();
                self.sel = None;
            }
            CmdOp::Copy if self.can_delete() => match &sel {
                Some(CmdSel::Cmd(at)) => {
                    if let Some(g) = group_mut(&mut self.groups, &at.groups) {
                        let mut c = g.cmds[at.cmd].clone();
                        c.name = crate::commands::unique_name(g.cmds.iter().map(|x| x.name.as_str()), &c.name);
                        c.hotkey.clear();
                        g.cmds.insert(at.cmd + 1, c);
                        self.sel = Some(CmdSel::Cmd(CmdRef { groups: at.groups.clone(), cmd: at.cmd + 1 }));
                    }
                }
                Some(CmdSel::Group(p)) => {
                    let last = p.last().copied().unwrap_or_default();
                    if let Some(list) = self.siblings(p) {
                        let mut g = list[last].clone();
                        g.name = crate::commands::unique_name(list.iter().map(|x| x.name.as_str()), &g.name);
                        clear_hotkeys(&mut g);
                        list.insert(last + 1, g);
                        let mut q = p.clone();
                        *q.last_mut().unwrap_or(&mut 0) += 1;
                        self.collapsed.clear();
                        self.sel = Some(CmdSel::Group(q));
                    }
                }
                None => {}
            },
            CmdOp::Sort => {
                let path = named(&sel).unwrap_or_default();
                crate::commands::sort(&mut self.groups, &path);
                self.collapsed.clear();
                self.sel = named(&sel).map(CmdSel::Group);
            }
            CmdOp::Export => {
                let (part, name) = match &sel {
                    Some(CmdSel::Cmd(at)) => (crate::commands::export_cmd(&self.groups, at), crate::commands::get(&self.groups, at).map(|c| c.name.clone())),
                    _ => match named(&sel) {
                        Some(p) => (crate::commands::export_group(&self.groups, &p), crate::commands::group(&self.groups, &p).map(|g| g.name.clone())),
                        None => (crate::commands::export_group(&self.groups, &[]), None),
                    },
                };
                let file = name.map(|n| n.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-")).unwrap_or_else(|| "commands".into()) + ".json";
                let dlg = rfd::FileDialog::new().set_title(tr("Export...").trim_end_matches(['.', '\u{2026}'])).add_filter("JSON", &["json"]).set_file_name(file);
                if let Some(path) = dlg.save_file() {
                    if let Err(e) = std::fs::write(&path, crate::commands::encode(&part)) {
                        self.message = Some(format!("{}\n{e}", path.display()));
                    }
                }
            }
            CmdOp::Import => {
                let dlg = rfd::FileDialog::new().set_title(tr("Import...").trim_end_matches(['.', '\u{2026}'])).add_filter("JSON", &["json"]);
                let Some(path) = dlg.pick_file() else { return };
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| crate::commands::decode_checked(&t)) {
                    Ok(items) => {
                        let t = self.target();
                        crate::commands::import_into(&mut self.groups, &t, items);
                        self.reveal(&t);
                    }
                    Err(e) => self.message = Some(format!("{}\n{e}", path.display())),
                }
            }
            CmdOp::Delete | CmdOp::Copy => {}
        }
    }

    /// Gruppe, in die "Neuer Befehl" geht: die gewählte oder die des gewählten Befehls.
    fn target(&self) -> Vec<usize> {
        match &self.sel {
            Some(CmdSel::Group(p)) => p.clone(),
            Some(CmdSel::Cmd(at)) => at.groups.clone(),
            None => vec![0],
        }
    }

    /// Gruppe `path` samt aller Vorfahren aufklappen.
    fn reveal(&mut self, path: &[usize]) {
        self.collapsed.retain(|c| !path.starts_with(c));
    }

    fn valid_sel(&self) -> Option<CmdSel> {
        use crate::commands::{get, group};
        self.sel.clone().filter(|s| match s {
            CmdSel::Group(p) => group(&self.groups, p).is_some(),
            CmdSel::Cmd(at) => get(&self.groups, at).is_some(),
        })
    }
}

fn clear_hotkeys(g: &mut crate::commands::CmdGroup) {
    g.cmds.iter_mut().for_each(|c| c.hotkey.clear());
    g.groups.iter_mut().for_each(clear_hotkeys);
}

/// Kontextmenü im Befehlsbaum .
fn cmd_menu(resp: &egui::Response, can_delete: bool, op: &mut Option<CmdOp>) {
    resp.context_menu(|ui| {
        crate::style::fluent_menu_style(ui.style_mut());
        ui.set_min_width(170.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            let mut item = |ui: &mut egui::Ui, art: Art, text: String, on: bool, o: CmdOp| {
                if ui.add_enabled(on, mi(art, text)).clicked() {
                    *op = Some(o);
                    ui.close();
                }
            };
            item(ui, Art::FolderAdd, tr("New Group"), true, CmdOp::NewGroup);
            item(ui, Art::New, tr("New Command"), true, CmdOp::NewCmd);
            ui.separator();
            item(ui, Art::Delete, tr("Delete"), can_delete, CmdOp::Delete);
            item(ui, Art::Copy, tr("Copy"), can_delete, CmdOp::Copy);
            ui.separator();
            item(ui, Art::Sort, tr("Sort"), true, CmdOp::Sort);
            ui.separator();
            item(ui, Art::Download, tr("Import..."), true, CmdOp::Import);
            item(ui, Art::Upload, tr("Export..."), true, CmdOp::Export);
        });
    });
}

/// Größe des Dialogs und Breite des Baums für das nächste Öffnen merken.
pub fn remember_cmds_size(ini: &mut crate::data::Ini, d: &CmdsDlg) {
    if d.body.x > 0.0 && d.body.y > 0.0 {
        ini.set("EditCommands", "Width", format!("{}", d.body.x.round()));
        ini.set("EditCommands", "Height", format!("{}", d.body.y.round()));
    }
    if d.tree_w > 0.0 {
        ini.set("EditCommands", "TreeWidth", format!("{}", d.tree_w.round()));
    }
}

/// Breite des Baums bei `w` Gesamtbreite: rechts bleibt die Mindestbreite, links 150.
pub fn cmds_tree_w(w: f32, want: f32) -> f32 {
    want.min(w - 22.0 - CMDS_RIGHT_MIN).max(150.0)
}

/// Baumzeilen einer Ebene; `path` ist der Weg zur Ebene (leer = oberste).
fn cmd_tree(ui: &mut egui::Ui, groups: &[crate::commands::CmdGroup], path: &mut Vec<usize>, depth: usize, d: &CmdsDlg, click: &mut Option<CmdSel>, toggle: &mut Option<Vec<usize>>, op: &mut Option<CmdOp>) {
    for (i, g) in groups.iter().enumerate() {
        path.push(i);
        let cmds_depth = if path.len() == 1 && g.name.is_empty() {
            // Untergruppen der Gruppe ohne Namen (ältere Dateien, Import) nicht verschlucken
            cmd_tree(ui, &g.groups, path, depth, d, click, toggle, op);
            depth
        } else {
            let open = !d.collapsed.contains(path);
            let (resp, t) = tree_row(ui, depth, d.sel == Some(CmdSel::Group(path.clone())), 1, &g.name, Some(open));
            if t {
                *toggle = Some(path.clone());
            } else if resp.clicked() || resp.secondary_clicked() {
                *click = Some(CmdSel::Group(path.clone()));
            }
            cmd_menu(&resp, true, op);
            if !open {
                path.pop();
                continue;
            }
            cmd_tree(ui, &g.groups, path, depth + 1, d, click, toggle, op);
            depth + 1
        };
        for (c, cmd) in g.cmds.iter().enumerate() {
            let at = crate::commands::CmdRef { groups: path.clone(), cmd: c };
            let sel = d.sel == Some(CmdSel::Cmd(at.clone()));
            let resp = tree_row(ui, cmds_depth, sel, 3, &cmd.name, None).0;
            if resp.clicked() || resp.secondary_clicked() {
                *click = Some(CmdSel::Cmd(at));
            }
            cmd_menu(&resp, true, op);
        }
        path.pop();
    }
}

fn cmds_form(ui: &mut egui::Ui, d: &mut CmdsDlg) -> Option<bool> {
    use crate::commands::group_mut;
    let pal = crate::style::pal();
    let mut result = None;
    // füllt das ziehbare Fenster genau aus, sonst wüchse es in jedem Bild ein Stück
    d.body = vec2(ui.available_width(), ui.available_height().max(CMDS_BODY.y));
    let m = 2.0 * crate::style::DIALOG_MARGIN as f32;
    let (w, h) = (d.body.x + m, d.body.y + m);
    let mut f = crate::style::Form::new(ui, w, h);
    // links: Baum (Rand 10), daneben der Balken, rechts der Befehl
    let lw = cmds_tree_w(w, d.tree_w);
    let (lx, ly, lh) = (10.0, 10.0, h - 51.0);
    let (rx, ry) = (lx + lw + 2.0, 10.0);
    let rw = w - 10.0 - rx;
    let head = f.rect(lx, ly, lw, 27.0);
    let mut hu = f.ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
    hu.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut op = None;
    let can_delete = d.can_delete();
    list_head(&mut hu, lw, &tr("&Commands").replace('&', ""), |ui| {
        if tool_button(ui, Tool::Delete, &tr("Delete"), can_delete) {
            op = Some(CmdOp::Delete);
        }
        if tool_button(ui, Tool::New, &tr("New Command"), true) {
            op = Some(CmdOp::NewCmd);
        }
        if tool_button(ui, Tool::Group, &tr("New Group"), true) {
            op = Some(CmdOp::NewGroup);
        }
    });
    let body = f.rect(lx, ly + 27.0, lw, lh - 27.0);
    f.ui.painter().rect(body, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(body.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(body.shrink(1.0));
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let (mut click, mut toggle) = (None, None);
    // freie Fläche: vor den Zeilen angemeldet, damit die Zeilen darüber liegen
    let bg = f.ui.interact(body, f.ui.id().with("cmds_bg"), egui::Sense::click());
    let mut clear = bg.clicked() || bg.secondary_clicked();
    cmd_menu(&bg, false, &mut op);
    egui::ScrollArea::vertical().id_salt("cmds_tree").auto_shrink([false, false]).show(&mut child, |ui| {
        ui.add_space(2.0);
        cmd_tree(ui, &d.groups, &mut Vec::new(), 0, d, &mut click, &mut toggle, &mut op);
    });
    if click.is_some() {
        clear = false;
    }
    if let Some(t) = toggle {
        if !d.collapsed.remove(&t) {
            d.collapsed.insert(t);
        }
    }
    if let Some(c) = click {
        d.sel = Some(c);
    } else if clear {
        d.sel = None;
    }
    if let Some(o) = op {
        d.run(o);
    }
    // Balken zwischen Baum und rechter Seite
    let bar = f.rect(lx + lw - 2.0, ly, 6.0, lh);
    let bresp = f.ui.interact(bar, f.ui.id().with("cmds_split"), egui::Sense::drag());
    if bresp.hovered() || bresp.dragged() {
        f.ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if bresp.dragged() {
        d.tree_w = cmds_tree_w(w, lw + bresp.drag_delta().x);
    }
    // rechts: Name, Kürzel, Befehlszeilen
    match d.valid_sel() {
        Some(CmdSel::Cmd(at)) => {
            if let Some(cmd) = crate::commands::get_mut(&mut d.groups, &at) {
                f.label(rx + 8.0, ry + 6.0, &(colon("Name")));
                let lbl = colon("Shortcut");
                let lw2 = f.ui.painter().layout_no_wrap(lbl.clone(), egui::FontId::proportional(12.0), pal.text).size().x;
                let kx = rx + rw - 121.0;
                f.label(kx - 5.0 - lw2, ry + 6.0, &lbl);
                f.edit(kx, ry + 2.0, 119.0, &mut cmd.hotkey, true);
                f.edit(rx + 4.0, ry + 29.0, rw - 6.0, &mut cmd.name, true);
                let memo = f.rect(rx, ry + 58.0, rw - 1.0, lh - 59.0);
                f.ui.painter().rect(memo, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
                let mut m = f.ui.new_child(egui::UiBuilder::new().max_rect(memo.shrink(2.0)).layout(egui::Layout::top_down(egui::Align::Min)));
                egui::ScrollArea::vertical().id_salt("cmd_lines").auto_shrink([false, false]).show(&mut m, |ui| {
                    let rows = ((memo.height() - 8.0) / 16.0).max(4.0) as usize;
                    ui.add(egui::TextEdit::multiline(&mut cmd.lines).font(egui::FontId::monospace(12.0)).frame(egui::Frame::NONE).desired_width(memo.width() - 8.0).desired_rows(rows).hint_text("SITE WHO"));
                });
            }
        }
        Some(CmdSel::Group(p)) if p.as_slice() != [0] => {
            if let Some(g) = group_mut(&mut d.groups, &p) {
                f.label(rx + 8.0, ry + 6.0, &(colon("Group")));
                f.edit(rx + 4.0, ry + 29.0, rw - 6.0, &mut g.name, true);
            }
        }
        _ => {
            f.note(rx + 8.0, ry + 6.0, rw - 16.0, &tr("Select a command on the left or create a new one."));
        }
    }
    let by = h - 34.0;
    if f.button_sized(8.0, by, 80.0, 26.0, Art::Help, &tr("Help"), true) {
        d.help = true;
    }
    if f.button_sized(w - 264.0, by, 80.0, 26.0, Art::Check, &tr("OK"), true) {
        result = Some(true);
    }
    if f.button_sized(w - 176.0, by, 80.0, 26.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
        result = Some(false);
    }
    if f.button_sized(w - 88.0, by, 80.0, 26.0, Art::Check, &tr("Apply"), true) {
        d.apply = true;
    }
    result
}

fn complete_choices() -> Vec<String> {
    (0..crate::app::COMPLETE_ACTIONS).map(crate::app::complete_label).map(|s| s.replace('&', "")).collect()
}

/// Warteschlange > Planen um.
pub struct SchedDlg {
    pub date: String,
    pub time: String,
    pub action: usize,
    pub end_on: bool,
    pub end_date: String,
    pub end_time: String,
    pub end_action: usize,
    pub error: String,
}

impl SchedDlg {
    pub fn new(on_complete: u8) -> Self {
        let now = chrono::Local::now();
        let soon = now + chrono::Duration::minutes(5);
        SchedDlg {
            date: soon.format("%d.%m.%Y").to_string(),
            time: soon.format("%H:%M").to_string(),
            action: on_complete as usize,
            end_on: false,
            end_date: (now + chrono::Duration::hours(8)).format("%d.%m.%Y").to_string(),
            end_time: (now + chrono::Duration::hours(8)).format("%H:%M").to_string(),
            end_action: 1,
            error: String::new(),
        }
    }
}

/// Kopfleiste ohne Knöpfe.
fn plain_head(f: &mut crate::style::Form, x: f32, y: f32, w: f32, title: &str) {
    let pal = crate::style::pal();
    let r = f.rect(x, y, w, 22.0);
    f.ui.painter().rect(r, 0.0, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    f.ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), pal.text);
}

fn sched_form(ui: &mut egui::Ui, d: &mut SchedDlg) -> Option<bool> {
    let mut result = None;
    let mut f = crate::style::Form::new(ui, 296.0, 308.0);
    let acts = complete_choices();
    plain_head(&mut f, 8.0, 8.0, 280.0, &tr("Start"));
    {
        let mut g = f.at(8.0, 30.0);
        g.edit(8.0, 10.0, 116.0, &mut d.date, true);
        g.edit(134.0, 10.0, 116.0, &mut d.time, true);
        g.label(7.0, 38.0, &tr("On Transfer Complete:"));
        g.combo(8.0, 56.0, 262.0, "sched_action", &acts, &mut d.action, true);
    }
    plain_head(&mut f, 8.0, 120.0, 280.0, &tr("End"));
    {
        let mut g = f.at(8.0, 142.0);
        g.check(8.0, 10.0, 268.0, &tr("Stop the queue at"), &mut d.end_on, true);
        let on = d.end_on;
        g.edit(8.0, 42.0, 116.0, &mut d.end_date, on);
        g.edit(134.0, 42.0, 116.0, &mut d.end_time, on);
        g.label_on(8.0, 69.0, &tr("Then:"), on);
        g.combo(8.0, 87.0, 262.0, "sched_end", &acts, &mut d.end_action, on);
    }
    // Uhr links unten
    let clock = f.rect(9.0, 271.0, 75.0, 26.0);
    let pal = crate::style::pal();
    f.ui.painter().rect(clock, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    f.ui.painter().text(clock.center(), egui::Align2::CENTER_CENTER, chrono::Local::now().format("%H:%M:%S").to_string(), egui::FontId::monospace(12.0), pal.text);
    if !d.error.is_empty() {
        f.ui.painter().text(f.o + vec2(90.0, 252.0), egui::Align2::LEFT_CENTER, &d.error, egui::FontId::proportional(11.5), pal.danger);
    }
    if f.button(130.0, 271.0, Art::Play, &tr("Start"), true) {
        result = Some(true);
    }
    if f.button(213.0, 271.0, Art::Exit, &tr("&Close").replace('&', ""), true) {
        result = Some(false);
    }
    result
}

/// Werkzeuge > Zeitplan: Aufgabenliste aus der Windows-Aufgabenplanung.
pub struct TasksDlg {
    pub tasks: Vec<crate::schedule::Task>,
    pub rows: Vec<crate::schedule::Row>,
    pub sel: Option<usize>,
    pub edit: Option<TaskEdit>,
    pub message: String,
}

#[cfg(windows)]
fn schtasks(args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("schtasks.exe").args(args).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
    let text = crate::charset::decode(&out.stdout, crate::charset::Charset::Cp850, false);
    if out.status.success() {
        Ok(text)
    } else {
        let err = crate::charset::decode(&out.stderr, crate::charset::Charset::Cp850, false);
        Err(if err.trim().is_empty() { text } else { err }.trim().to_string())
    }
}

#[cfg(not(windows))]
fn schtasks(_args: &[&str]) -> Result<String, String> {
    Err("schtasks".into())
}

impl TasksDlg {
    pub fn load(paths: &crate::data::Paths) -> Self {
        let tasks = std::fs::read_to_string(paths.file("schedule.json")).map(|t| crate::schedule::decode(&t)).unwrap_or_default();
        let mut d = TasksDlg { tasks, rows: Vec::new(), sel: None, edit: None, message: String::new() };
        d.refresh();
        d
    }

    fn refresh(&mut self) {
        match schtasks(&["/Query", "/FO", "CSV", "/V", "/NH"]) {
            Ok(t) => self.rows = crate::schedule::parse_query(&t),
            Err(e) => self.message = e,
        }
    }

    fn store(&self, paths: &crate::data::Paths) {
        let _ = std::fs::write(paths.file("schedule.json"), crate::schedule::encode(&self.tasks));
    }

    fn save_task(&mut self, paths: &crate::data::Paths, original: Option<&str>, t: crate::schedule::Task) {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let xml = crate::schedule::task_xml(&t, &exe);
        let file = std::env::temp_dir().join(format!("Fileject-Aufgabe-{}.xml", std::process::id()));
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(xml.encode_utf16().flat_map(|u| u.to_le_bytes()));
        if let Err(e) = std::fs::write(&file, bytes) {
            self.message = e.to_string();
            return;
        }
        let path = format!("Fileject\\{}", t.name);
        let r = schtasks(&["/Create", "/TN", &path, "/XML", &file.to_string_lossy(), "/F"]);
        let _ = std::fs::remove_file(&file);
        match r {
            Ok(_) => {
                // Umbenannt oder noch im Ordner des alten Programmnamens
                for old in self.rows.iter().filter(|r| (Some(r.name.as_str()) == original || r.name == t.name) && r.path != path) {
                    let _ = schtasks(&["/Delete", "/TN", &old.path, "/F"]);
                }
                self.tasks.retain(|x| Some(x.name.as_str()) != original && x.name != t.name);
                self.tasks.push(t);
                self.store(paths);
                self.message.clear();
            }
            Err(e) => self.message = e,
        }
        self.refresh();
    }
}

/// Aufgabe bearbeiten: Reiter Allgemein und Zeitplan.
pub struct TaskEdit {
    pub original: Option<String>,
    pub tab: usize,
    pub name: String,
    pub queue: String,
    pub action: usize,
    pub kind: usize,
    pub date: String,
    pub time: String,
    pub every: u32,
    pub days: u8,
    pub repeat: bool,
    pub repeat_min: u32,
    pub enabled: bool,
}

impl TaskEdit {
    pub fn new(t: Option<&crate::schedule::Task>) -> Self {
        use crate::schedule::Kind;
        match t {
            Some(t) => TaskEdit {
                original: Some(t.name.clone()),
                tab: 0,
                name: t.name.clone(),
                queue: t.queue.clone(),
                action: t.on_complete as usize,
                kind: match t.kind {
                    Kind::Once => 0,
                    Kind::Daily => 1,
                    Kind::Weekly => 2,
                    Kind::Monthly => 3,
                },
                date: t.start.format("%d.%m.%Y").to_string(),
                time: t.start.format("%H:%M").to_string(),
                every: t.every.max(1),
                days: t.days,
                repeat: t.repeat_min > 0,
                repeat_min: t.repeat_min.max(1),
                enabled: t.enabled,
            },
            None => {
                let now = chrono::Local::now();
                TaskEdit { original: None, tab: 0, name: tr("New Task"), queue: String::new(), action: 2, kind: 1, date: now.format("%d.%m.%Y").to_string(), time: "03:00".into(), every: 1, days: 0, repeat: false, repeat_min: 60, enabled: true }
            }
        }
    }

    fn to_task(&self) -> Result<crate::schedule::Task, String> {
        use crate::schedule::Kind;
        let name = self.name.trim().replace(['\\', '/'], "_");
        if name.is_empty() {
            return Err(tr("Please enter a name"));
        }
        if self.queue.trim().is_empty() {
            return Err(tr("Please choose a queue file"));
        }
        let start = crate::schedule::parse_when(&self.date, &self.time).ok_or_else(|| tr("Invalid date or time"))?;
        let kind = [Kind::Once, Kind::Daily, Kind::Weekly, Kind::Monthly][self.kind.min(3)];
        Ok(crate::schedule::Task { name, queue: self.queue.trim().to_string(), on_complete: self.action as u8, kind, start, every: self.every.max(1), days: self.days, repeat_min: if self.repeat { self.repeat_min.max(1) } else { 0 }, enabled: self.enabled })
    }
}

fn tasks_form(ui: &mut egui::Ui, d: &mut TasksDlg) {
    let pal = crate::style::pal();
    let mut f = crate::style::Form::new(ui, 672.0, 385.0);
    let n = d.rows.len();
    let sel = d.sel.filter(|&k| k < n);
    let sel_name = sel.map(|k| d.rows[k].name.clone());
    let head = f.rect(8.0, 8.0, 656.0, 27.0);
    let mut hu = f.ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
    hu.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut act: Option<&str> = None;
    list_head(&mut hu, 656.0, &tr("Scheduled Tasks"), |ui| {
        if tool_button(ui, Tool::Delete, &tr("Delete"), sel.is_some()) {
            act = Some("del");
        }
        if tool_button(ui, Tool::Edit, &tr("Edit"), sel.is_some()) {
            act = Some("edit");
        }
        if tool_button(ui, Tool::New, &tr("New Task"), true) {
            act = Some("new");
        }
    });
    let lv = f.rect(8.0, 35.0, 656.0, 127.0);
    f.ui.painter().rect(lv, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let cols = [(tr("Name"), 170.0), (tr("Status"), 100.0), (tr("Next Run Time"), 150.0), (tr("Last Run Time"), 150.0), (tr("Result"), 84.0)];
    let font = egui::FontId::proportional(12.0);
    let mut x = lv.left();
    let xs: Vec<f32> = cols.iter().map(|(_, w)| { let a = x; x += w; a }).collect();
    for (k, (t, _)) in cols.iter().enumerate() {
        f.ui.painter().text(egui::pos2(xs[k] + 6.0, lv.top() + 11.0), egui::Align2::LEFT_CENTER, t, font.clone(), pal.text);
    }
    let list = egui::Rect::from_min_max(lv.min + vec2(1.0, 22.0), lv.max - vec2(1.0, 1.0));
    let mut child = f.ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);
    egui::ScrollArea::vertical().id_salt("tasks_rows").auto_shrink([false, false]).show(&mut child, |ui| {
        for (k, r) in d.rows.iter().enumerate() {
            let (rr, resp) = ui.allocate_exact_size(vec2(list.width(), 18.0), egui::Sense::click());
            if d.sel == Some(k) {
                ui.painter().rect(rr, 0.0, pal.select, egui::Stroke::new(1.0, pal.select_border), egui::StrokeKind::Inside);
            }
            for (c, v) in [&r.name, &r.status, &r.next, &r.last, &r.result].iter().enumerate() {
                let clip = egui::Rect::from_min_max(egui::pos2(xs[c], rr.top()), egui::pos2(xs[c] + cols[c].1 - 4.0, rr.bottom()));
                ui.painter().with_clip_rect(clip).text(egui::pos2(xs[c] + 6.0, rr.center().y), egui::Align2::LEFT_CENTER, *v, font.clone(), pal.text);
            }
            if resp.clicked() || resp.secondary_clicked() {
                d.sel = Some(k);
            }
            if resp.double_clicked() {
                act = Some("edit");
            }
            resp.context_menu(|ui| {
                for (key, art, label) in [("run", Art::Play, tr("Run")), ("edit", Art::Edit, tr("Edit")), ("del", Art::Delete, tr("Delete")), ("on", Art::Check, tr("Enable")), ("off", Art::Pause, tr("Disable")), ("refresh", Art::Refresh, tr("Refresh"))] {
                    if ui.add(mi(art, label)).clicked() {
                        act = Some(key);
                        ui.close();
                    }
                }
            });
        }
    });
    // Details unten
    plain_head(&mut f, 8.0, 166.0, 656.0, &tr("Details"));
    let info = f.rect(8.0, 188.0, 656.0, 150.0);
    f.ui.painter().rect(info, 0.0, pal.surface, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    if let Some(t) = sel_name.as_ref().and_then(|n| d.tasks.iter().find(|t| &t.name == n)) {
        let kinds = [tr("Once"), tr("Daily"), tr("Weekly"), tr("Monthly")];
        let k = match t.kind {
            crate::schedule::Kind::Once => 0,
            crate::schedule::Kind::Daily => 1,
            crate::schedule::Kind::Weekly => 2,
            crate::schedule::Kind::Monthly => 3,
        };
        let lines = [
            (tr("Queue File"), t.queue.clone()),
            (tr("Schedule"), format!("{}, {} {}", kinds[k], tr("from"), t.start.format("%d.%m.%Y %H:%M"))),
            (tr("On Transfer Complete:").trim_end_matches(':').to_string(), crate::app::complete_label(t.on_complete).replace('&', "")),
            (tr("Repeat"), if t.repeat_min > 0 { format!("{} {}", t.repeat_min, tr("minutes")) } else { "-".into() }),
        ];
        for (k, (a, b)) in lines.iter().enumerate() {
            let y = info.top() + 8.0 + k as f32 * 18.0;
            f.ui.painter().text(egui::pos2(info.left() + 8.0, y), egui::Align2::LEFT_TOP, a, font.clone(), pal.weak);
            f.ui.painter().text(egui::pos2(info.left() + 140.0, y), egui::Align2::LEFT_TOP, b, font.clone(), pal.text);
        }
    } else if sel_name.is_some() {
        f.ui.painter().text(info.left_top() + vec2(8.0, 8.0), egui::Align2::LEFT_TOP, tr("This task was not created with Fileject."), font.clone(), pal.weak);
    }
    if !d.message.is_empty() {
        f.note(8.0, 345.0, 656.0, &d.message);
    }
    match act {
        Some("new") => d.edit = Some(TaskEdit::new(None)),
        Some("edit") => {
            if let Some(n) = &sel_name {
                let t = d.tasks.iter().find(|t| &t.name == n).cloned();
                let mut e = TaskEdit::new(t.as_ref());
                e.original = Some(n.clone());
                if t.is_none() {
                    e.name = n.clone();
                }
                d.edit = Some(e);
            }
        }
        Some(a) => {
            if let Some(n) = &sel_name {
                let tn = d.rows.iter().find(|r| r.name == *n).map(|r| r.path.clone()).unwrap_or_default();
                let r = match a {
                    "run" => schtasks(&["/Run", "/TN", &tn]),
                    "del" => schtasks(&["/Delete", "/TN", &tn, "/F"]),
                    "on" => schtasks(&["/Change", "/TN", &tn, "/ENABLE"]),
                    "off" => schtasks(&["/Change", "/TN", &tn, "/DISABLE"]),
                    _ => Ok(String::new()),
                };
                d.message = r.err().unwrap_or_default();
                if a == "del" && d.message.is_empty() {
                    d.tasks.retain(|t| &t.name != n);
                    d.sel = None;
                }
            }
            d.refresh();
        }
        None => {}
    }
}

fn task_edit(ctx: &egui::Context, e: &mut TaskEdit) -> Option<bool> {
    let mut result = None;
    let title = tr("Task");
    crate::style::modal(egui::Id::new("task_edit")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Calendar, &title, true, |ui| {
            let mut f = crate::style::Form::new(ui, 447.0, 435.0);
            let labels = [tr("General"), tr("Schedule")];
            let (px, py) = f.tabs(8.0, 8.0, 431.0, 385.0, &labels, &mut e.tab);
            let acts = complete_choices();
            let mut g = f.at(px, py);
            if e.tab == 0 {
                g.label(8.0, 12.0, &tr("Task name:"));
                g.edit(8.0, 28.0, 367.0, &mut e.name, true);
                g.label(8.0, 57.0, &tr("Queue file:"));
                g.edit(8.0, 74.0, 331.0, &mut e.queue, true);
                if g.button_sized(342.0, 73.0, 33.0, 25.0, Art::Open, "...", true) {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Fileject Queue", &[crate::edition::QUEUE_EXT]).pick_file() {
                        e.queue = p.to_string_lossy().into_owned();
                    }
                }
                g.label(8.0, 151.0, &tr("On Transfer Complete:"));
                g.combo(8.0, 167.0, 367.0, "task_action", &acts, &mut e.action, true);
                g.note(8.0, 210.0, 400.0, &tr("The task starts Fileject with this queue file, transfers it and then performs the selected action. Save a queue with Queue > Save As."));
            } else {
                g.label(8.0, 12.0, &tr("Schedule task:"));
                g.combo(8.0, 28.0, 120.0, "task_kind", &[tr("Once"), tr("Daily"), tr("Weekly"), tr("Monthly")], &mut e.kind, true);
                g.label(139.0, 12.0, &tr("Start time:"));
                g.edit(137.0, 28.0, 120.0, &mut e.date, true);
                g.edit(268.0, 28.0, 120.0, &mut e.time, true);
                let pal = crate::style::pal();
                let line = |g: &mut crate::style::Form, y: f32| {
                    let r = g.rect(0.0, y, 423.0, 1.0);
                    g.ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, pal.line));
                };
                line(&mut g, 60.0);
                match e.kind {
                    1 | 3 => {
                        g.label(8.0, 71.0, &tr("Every"));
                        g.spin(102.0, 67.0, 60.0, &mut e.every, if e.kind == 1 { 365 } else { 12 }, true);
                        g.label(171.0, 71.0, &if e.kind == 1 { tr("day(s)") } else { tr("month(s)") });
                    }
                    2 => {
                        g.label(8.0, 71.0, &tr("Every"));
                        g.spin(102.0, 67.0, 60.0, &mut e.every, 52, true);
                        g.label(171.0, 71.0, &tr("week(s) on"));
                        let days = [(2u8, tr("Monday")), (4, tr("Tuesday")), (8, tr("Wednesday")), (16, tr("Thursday")), (32, tr("Friday")), (64, tr("Saturday")), (1, tr("Sunday"))];
                        for (k, (bit, name)) in days.iter().enumerate() {
                            let (cx, cy) = (5.0 + (k % 4) as f32 * 100.0, 102.0 + (k / 4) as f32 * 25.0);
                            let mut on = e.days & bit != 0;
                            if g.check(cx, cy, 97.0, name, &mut on, true).changed() {
                                e.days ^= bit;
                            }
                        }
                    }
                    _ => {}
                }
                line(&mut g, 160.0);
                g.check(5.0, 171.0, 300.0, &tr("Repeat task"), &mut e.repeat, true);
                g.label_on(8.0, 197.0, &tr("Every"), e.repeat);
                g.spin(81.0, 194.0, 63.0, &mut e.repeat_min, 1440, e.repeat);
                g.label_on(149.0, 197.0, &tr("minutes"), e.repeat);
            }
            f.check(8.0, 404.0, 183.0, &tr("Enabled"), &mut e.enabled, true);
            if f.button(279.0, 401.0, Art::Check, &tr("OK"), true) {
                result = Some(true);
            }
            if f.button(364.0, 401.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                result = Some(false);
            }
        });
        if x {
            result = Some(false);
        }
    });
    result
}

/// Selektive Übertragung bearbeiten: Regelsätze mit Datei- und Ordnerregeln.
pub struct SelDlg {
    pub sets: Vec<crate::seltrans::RuleSet>,
    pub cur: usize,
    renaming: Option<String>,
    sel: [Option<usize>; 2],
    edit: [Option<(usize, String)>; 2],
    make_active: Option<String>,
    help: bool,
}

impl SelDlg {
    pub fn new(sets: Vec<crate::seltrans::RuleSet>, active: &str) -> Self {
        let cur = sets.iter().position(|s| s.name == active).unwrap_or(0);
        SelDlg { sets, cur, renaming: None, sel: [None, None], edit: [None, None], make_active: None, help: false }
    }
}

fn sel_form(ui: &mut egui::Ui, d: &mut SelDlg) -> Option<bool> {
    use crate::seltrans::{Rule, RuleSet};
    let mut result = None;
    let mut f = crate::style::Form::new(ui, 492.0, 431.0);
    // Regelsatz: Kopf mit Neu, Umbenennen, Löschen, darunter die Auswahl
    let head = f.rect(8.0, 8.0, 476.0, 27.0);
    let mut hu = f.ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
    hu.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let has = d.cur < d.sets.len();
    list_head(&mut hu, 476.0, &tr("Rule Set"), |ui| {
        if tool_button(ui, Tool::Delete, &tr("Delete"), has) {
            d.sets.remove(d.cur);
            d.cur = 0;
        }
        if tool_button(ui, Tool::Edit, &tr("Rename"), has) {
            d.renaming = Some(d.sets[d.cur].name.clone());
        }
        if tool_button(ui, Tool::New, &tr("New Rule Set"), true) {
            d.sets.push(RuleSet { name: tr("New Rule Set"), ..Default::default() });
            d.cur = d.sets.len() - 1;
            d.renaming = Some(d.sets[d.cur].name.clone());
        }
    });
    let pal = crate::style::pal();
    let body = f.rect(8.0, 35.0, 476.0, 49.0);
    f.ui.painter().rect(body, 0.0, pal.page_bg, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    if let Some(buf) = d.renaming.as_mut() {
        let r = f.edit(18.0, 49.0, 455.0, buf, true);
        r.request_focus();
        if r.lost_focus() {
            let n = buf.trim().to_string();
            if !n.is_empty() && d.cur < d.sets.len() {
                d.sets[d.cur].name = n;
            }
            d.renaming = None;
        }
    } else {
        let names: Vec<String> = d.sets.iter().map(|s| s.name.clone()).collect();
        let before = d.cur;
        f.combo(18.0, 49.0, 455.0, "sel_set", &names, &mut d.cur, !names.is_empty());
        if d.cur != before {
            d.sel = [None, None];
            d.edit = [None, None];
        }
    }
    if d.cur < d.sets.len() {
        let set = &mut d.sets[d.cur];
        let acts = [tr("Transfer it"), tr("Skip")];
        for (k, (x, title)) in [(8.0, tr("File Rules")), (251.0, tr("Folder Rules"))].into_iter().enumerate() {
            let mut col = |ui: &mut egui::Ui, r: egui::Rect, it: &mut Rule, on: bool| {
                let (t, c) = if it.skip { (&acts[1], egui::Color32::from_rgb(0xc0, 0x30, 0x30)) } else { (&acts[0], egui::Color32::from_rgb(0x20, 0x80, 0x30)) };
                if on {
                    if ui.interact(r, ui.id().with(("act", k)), egui::Sense::click()).clicked() {
                        it.skip = !it.skip;
                    }
                }
                ui.painter().text(r.left_center() + vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, t, egui::FontId::proportional(12.0), frameject::look::readable(c, crate::style::pal().surface));
            };
            let rules = if k == 0 { &mut set.files } else { &mut set.folders };
            edit_list(&mut f, (x, 93.0, 233.0, 236.0), &title, rules, &mut d.sel[k], &mut d.edit[k], true, &|r: &Rule| r.mask.clone(), &|r: &mut Rule, v| r.mask = v, &Rule::default, Some((88.0, &mut col)));
            // Wenn keine Regel zutrifft, dann
            let skip = if k == 0 { &mut set.files_skip } else { &mut set.folders_skip };
            f.group(x, 337.0, 233.0, 52.0, &tr("If no rule matches, then"));
            if f.radio(x + 10.0, 362.0, 105.0, &acts[0], !*skip) {
                *skip = false;
            }
            if f.radio(x + 120.0, 362.0, 105.0, &acts[1], *skip) {
                *skip = true;
            }
        }
    } else {
        f.note(18.0, 110.0, 460.0, &tr("Create a rule set with the button above."));
    }
    if f.button_sized(8.0, 398.0, 80.0, 26.0, Art::Help, &tr("Help"), true) {
        d.help = true;
    }
    if f.button_sized(218.0, 398.0, 80.0, 26.0, Art::Check, &tr("Set Active"), d.cur < d.sets.len()) {
        d.make_active = d.sets.get(d.cur).map(|s| s.name.clone());
    }
    if f.button_sized(311.0, 398.0, 80.0, 26.0, Art::Check, &tr("OK"), true) {
        result = Some(true);
    }
    if f.button_sized(404.0, 398.0, 80.0, 26.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
        result = Some(false);
    }
    result
}

/// Rückfrage "Datei existiert": Angaben und Rückkanal zum Worker.
pub struct ExistsDlg {
    pub id: u64,
    pub info: crate::remote::ExistsInfo,
    pub reply: Option<std::sync::mpsc::Sender<(crate::exists::Act, bool)>>,
    pub pane: usize,
}

#[cfg(test)]
mod tests {
    #[test]
    fn owner_field_becomes_a_number() {
        let known = vec![("root".to_string(), 0), ("www-data".to_string(), 33)];
        assert_eq!(super::resolve_id("root", "root", &known), Ok(None), "unverändert: nichts tun");
        assert_eq!(super::resolve_id("  ", "root", &known), Ok(None), "leer: nichts tun");
        assert_eq!(super::resolve_id(" www-data ", "root", &known), Ok(Some(33)));
        assert_eq!(super::resolve_id("1000", "root", &known), Ok(Some(1000)), "Zahl direkt");
        assert_eq!(super::resolve_id("nobody", "", &known), Err("nobody".to_string()));
    }

    #[test]
    fn only_a_new_owner_leaves_the_modes_alone() {
        assert!(!super::set_modes(false, true), "nur Besitzer: Rechte je Datei bleiben");
        assert!(super::set_modes(true, true));
        assert!(super::set_modes(false, false), "nichts geändert: wie bisher die Rechte setzen");
    }

    fn measured_body(saved: egui::Vec2) -> egui::Vec2 {
        let ctx = egui::Context::default();
        let mut body = egui::Vec2::ZERO;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                super::site_mgr_window("Test", saved).show(ui.ctx(), |ui| {
                    crate::style::dialog_body(ui, Art::Info, "Test", true, |ui| {
                        body = super::site_body_size(ui);
                        ui.allocate_space(egui::vec2(10.0, 10.0));
                    });
                });
            });
            out.textures_delta.clear();
        }
        body
    }

    #[test]
    fn fields_leave_room_for_the_widest_label() {
        // "RSA-DSA-Schlüssel für SFTP:" ist breiter als die angenommenen 120 px, die Felder
        // ragten rechts aus der Seite.
        let ctx = egui::Context::default();
        let mut got = (0.0, 0.0, 0.0);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(500.0);
            ui.set_max_width(500.0);
            let short = super::field_width(ui, &["Port".to_string()]);
            let long_label = "RSA-DSA-Schlüssel für SFTP".to_string();
            let long = super::field_width(ui, &["Port".to_string(), long_label.clone()]);
            let text_w = ui.painter().layout_no_wrap(format!("{long_label}:"), egui::TextStyle::Body.resolve(ui.style()), egui::Color32::WHITE).size().x;
            got = (short, long, text_w);
        });
        out.textures_delta.clear();
        let (short, long, text_w) = got;
        assert_eq!(short, 500.0 - 110.0 - 12.0, "kurze Beschriftungen: Mindestspalte 110");
        assert!(text_w > 110.0);
        assert_eq!(long, 500.0 - text_w - 12.0, "Spalte so breit wie die längste Beschriftung");
    }

    #[test]
    fn site_manager_does_not_grow_by_itself() {
        // Seite anklicken ließ das Fenster von selbst riesig werden: zu breiter Inhalt rechts,
        // dann die Abstände zwischen Liste, Balken und Eigenschaften. Aufbau wie in site_manager.
        let ctx = egui::Context::default();
        let mut sizes = Vec::new();
        for _ in 0..8 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 3000.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let r = super::site_mgr_window("Test", super::SITE_BODY).show(ui.ctx(), |ui| {
                    crate::style::dialog_body(ui, Art::Info, "Test", true, |ui| {
                        let body = super::site_body_size(ui);
                        let (lw, pw) = super::site_split(body.x, 471.0);
                        let (left, _bar, right) = super::site_row(ui, lw, pw, body.y - 40.0);
                        super::column_in(ui, left, |ui| {
                            ui.label("Liste");
                        });
                        super::column_in(ui, right, |ui| {
                            ui.set_min_width(pw + 30.0);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let _ = ui.button("Neu");
                        });
                    });
                });
                sizes.push(r.unwrap().response.rect.size());
            });
            out.textures_delta.clear();
        }
        assert_eq!(sizes[1], sizes[7], "Fenstergröße bleibt stehen: {sizes:?}");
    }

    #[test]
    fn site_manager_size_round_trips() {
        // Ungezogen gemessen muss die Grundgröße herauskommen, sonst wächst das Fenster bei
        // jedem Öffnen (gemerkt wurden 977x643 ohne Ziehen).
        assert_eq!(measured_body(super::SITE_BODY), super::SITE_BODY);
        assert_eq!(measured_body(egui::vec2(1100.0, 700.0)), egui::vec2(1100.0, 700.0));
    }

    #[test]
    fn wobbly_click_on_a_button_does_not_move_the_dialog() {
        // Reiter anklicken verschob den Dialog: drückt man auf einen Knopf und die Maus wackelt
        // ein paar Pixel, ging das Ziehen an das Fenster dahinter.
        let ctx = egui::Context::default();
        let mut btn = egui::Rect::NOTHING;
        let mut win = Vec::new();
        let frame = |ctx: &egui::Context, events: Vec<egui::Event>, btn: &mut egui::Rect, win: &mut Vec<egui::Rect>| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let r = crate::style::dialog_window("Test").id(egui::Id::new("wobble")).pivot(egui::Align2::LEFT_TOP).default_pos(egui::pos2(300.0, 200.0)).show(ui.ctx(), |ui| {
                    crate::style::dialog_body(ui, Art::Info, "Test", true, |ui| {
                        *btn = ui.button("Reiter").rect;
                        ui.add_space(80.0);
                    });
                });
                win.push(r.unwrap().response.rect);
            });
            out.textures_delta.clear();
        };
        frame(&ctx, vec![], &mut btn, &mut win);
        frame(&ctx, vec![], &mut btn, &mut win);
        let p = btn.center();
        let press = |pos: egui::Pos2, down: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
        frame(&ctx, vec![egui::Event::PointerMoved(p), press(p, true)], &mut btn, &mut win);
        for k in 1..=6 {
            frame(&ctx, vec![egui::Event::PointerMoved(p + egui::vec2(k as f32, 1.0))], &mut btn, &mut win);
        }
        frame(&ctx, vec![press(p + egui::vec2(6.0, 1.0), false)], &mut btn, &mut win);
        frame(&ctx, vec![], &mut btn, &mut win);
        assert_eq!(win[1].min, win.last().unwrap().min, "Dialog bleibt stehen: {:?}", win.iter().map(|r| r.min).collect::<Vec<_>>());
    }

    #[test]
    fn dialog_still_moves_by_its_caption() {
        let ctx = egui::Context::default();
        let mut win = Vec::new();
        let frame = |ctx: &egui::Context, events: Vec<egui::Event>, win: &mut Vec<egui::Rect>| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let r = crate::style::dialog_window("Test").id(egui::Id::new("caption_drag")).pivot(egui::Align2::LEFT_TOP).default_pos(egui::pos2(300.0, 200.0)).show(ui.ctx(), |ui| {
                    crate::style::dialog_body(ui, Art::Info, "Test", true, |ui| {
                        let _ = ui.button("Reiter");
                        ui.add_space(80.0);
                    });
                });
                win.push(r.unwrap().response.rect);
            });
            out.textures_delta.clear();
        };
        frame(&ctx, vec![], &mut win);
        frame(&ctx, vec![], &mut win);
        // Mitte der Kopfleiste, links vom Schließen-Knopf
        let p = egui::pos2(win[1].left() + 60.0, win[1].top() + 12.0);
        let press = |pos: egui::Pos2, down: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
        frame(&ctx, vec![egui::Event::PointerMoved(p), press(p, true)], &mut win);
        for k in 1..=10 {
            frame(&ctx, vec![egui::Event::PointerMoved(p + egui::vec2(5.0 * k as f32, 0.0))], &mut win);
        }
        frame(&ctx, vec![press(p + egui::vec2(50.0, 0.0), false)], &mut win);
        frame(&ctx, vec![], &mut win);
        assert_eq!(win.last().unwrap().min.x, win[1].min.x + 50.0, "an der Kopfleiste verschoben");
    }

    #[test]
    fn site_manager_opens_centered_in_the_main_window() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 30.0), egui::vec2(1340.0, 1040.0));
        let p = super::centered_pos(screen, egui::vec2(860.0, 600.0));
        assert_eq!(p, egui::pos2(240.0, 250.0), "Mitte: (1340-860)/2, 30+(1040-600)/2");
        let big = super::centered_pos(screen, egui::vec2(1500.0, 1200.0));
        assert_eq!(big, screen.min, "größer als das Hauptfenster: links oben statt außerhalb");
    }

    #[test]
    fn prefs_tree_fits_without_scrolling() {
        // Baum 170 breit, Seiten 443; die Höhe richtet sich nach dem Baum
        let rows = crate::prefs::tree_order(&crate::prefs::pref_pages()).len() as f32;
        assert!(rows * super::PREFS_ROW + 8.0 <= super::PREFS_H - super::PREFS_BAR, "{rows} Einträge");
        assert_eq!(super::PREFS_W, 635.0 - 12.0, "Mindestbreite");
        assert!(super::PREFS_DEFAULT.x >= super::PREFS_W && super::PREFS_DEFAULT.y >= super::PREFS_H, "Start nie kleiner als das Minimum");
    }
    #[test]
    fn webdav_sites_get_their_own_tab_and_no_ftp_tabs() {
        let kinds: Vec<&str> = super::site_tab_list(ConnType::WebDavs).iter().map(|(_, k)| *k).collect();
        assert!(kinds.contains(&"webdav"), "{kinds:?}");
        assert!(!kinds.iter().any(|k| ["ftp", "sftp", "ssl"].contains(k)), "{kinds:?}");
        assert!(!super::site_tab_list(ConnType::Sftp).iter().any(|(_, k)| *k == "webdav"));
    }

    #[test]
    fn extra_width_goes_to_the_site_list() {
        // 691x449, Liste 201, Reiter 471; abzüglich 2x6 Rand und 6 Balken
        assert_eq!(super::site_split(679.0, 471.0), (202.0, 471.0), "Grundgröße");
        assert_eq!(super::site_split(879.0, 471.0), (402.0, 471.0), "breiteres Fenster: Liste wächst");
    }

    #[test]
    fn splitter_moves_the_border_within_limits() {
        assert_eq!(super::site_split(879.0, 600.0), (273.0, 600.0), "Balken nach links gezogen");
        assert_eq!(super::site_split(679.0, 400.0), (202.0, 471.0), "rechts nie schmaler als das Formular");
        assert_eq!(super::site_split(879.0, 2000.0), (200.0, 673.0), "links bleiben mindestens 200");
    }

    #[test]
    fn copying_in_the_command_tree_puts_the_copy_right_below() {
        use super::{CmdOp, CmdSel, CmdsDlg};
        use crate::commands::{group, CmdRef};
        let mut d = CmdsDlg::new(crate::commands::defaults());
        // glFTPd > Requests > Show requests, mit Kürzel
        let at = CmdRef { groups: vec![1, 3], cmd: 0 };
        crate::commands::get_mut(&mut d.groups, &at).unwrap().hotkey = "Ctrl+M".into();
        d.sel = Some(CmdSel::Cmd(at.clone()));
        d.run(CmdOp::Copy);
        let g = group(&d.groups, &[1, 3]).unwrap();
        assert_eq!(g.cmds[1].name, "Show requests (2)");
        assert_eq!(g.cmds[1].lines, g.cmds[0].lines);
        assert_eq!(g.cmds[1].hotkey, "", "ein Kürzel gehört nur einem Befehl");
        assert_eq!(d.sel, Some(CmdSel::Cmd(CmdRef { groups: vec![1, 3], cmd: 1 })));
        d.sel = Some(CmdSel::Group(vec![1, 3]));
        d.run(CmdOp::Copy);
        let glftpd = group(&d.groups, &[1]).unwrap();
        assert_eq!((glftpd.groups[3].name.as_str(), glftpd.groups[4].name.as_str()), ("Requests", "Requests (2)"));
        assert_eq!(d.sel, Some(CmdSel::Group(vec![1, 4])));
        d.run(CmdOp::Delete);
        assert_eq!(group(&d.groups, &[1]).unwrap().groups[4].name, "Sessions");
    }

    #[test]
    fn sorting_without_selection_sorts_the_whole_tree() {
        use super::{CmdOp, CmdsDlg};
        let mut d = CmdsDlg::new(crate::commands::decode(r#"[{"name":"b","cmds":[]},{"name":"A","cmds":[]}]"#));
        d.run(CmdOp::Sort);
        assert_eq!(d.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["", "A", "b"]);
    }

    #[test]
    fn command_tree_width_stays_within_limits() {
        assert_eq!(super::cmds_tree_w(604.0, 234.0), 234.0, "Grundgröße");
        assert_eq!(super::cmds_tree_w(604.0, 1000.0), 282.0, "rechts bleiben 300 für Name und Kürzel");
        assert_eq!(super::cmds_tree_w(904.0, 500.0), 500.0, "breiteres Fenster: Baum darf mitwachsen");
        assert_eq!(super::cmds_tree_w(604.0, 20.0), 150.0, "links bleiben mindestens 150");
    }

    #[test]
    fn collapsed_folders_hide_everything_below() {
        let g = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let collapsed: std::collections::HashSet<Vec<String>> = [g(&["Kunden"])].into_iter().collect();
        assert!(super::tree_shown(&g(&[]), &collapsed), "Ordner Kunden selbst bleibt sichtbar");
        assert!(!super::tree_shown(&g(&["Kunden"]), &collapsed), "Seiten in Kunden versteckt");
        assert!(!super::tree_shown(&g(&["Kunden", "Alt"]), &collapsed), "Unterordner versteckt");
        assert!(super::tree_shown(&g(&["Intern"]), &collapsed));
        let root: std::collections::HashSet<Vec<String>> = [g(&[])].into_iter().collect();
        assert!(!super::tree_shown(&g(&[]), &root), "Fileject Sites zugeklappt: alles darunter weg");
    }

    #[test]
    fn collapsed_folders_survive_a_restart() {
        let g = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let set: std::collections::HashSet<Vec<String>> = [g(&[]), g(&["Kunden", "A/B"]), g(&["Intern"])].into_iter().collect();
        assert_eq!(super::decode_collapsed(&super::encode_collapsed(&set)), set);
        assert!(super::decode_collapsed("").is_empty());
    }

    use super::*;

    #[test]
    fn key_capture_ends_when_page_left() {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("keycapture"), 3usize));
        sync_key_capture(&ctx, true);
        assert!(key_capture_active(&ctx), "auf der Seite bleibt die Aufnahme");
        sync_key_capture(&ctx, false);
        assert!(!key_capture_active(&ctx), "Seite verlassen oder Dialog zu beendet sie");
    }
}

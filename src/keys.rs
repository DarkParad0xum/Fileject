//! Tastenkürzel: Tabelle aller Befehle mit Standardkürzel, Belegung aus [Keys] der INI.

use crate::data::Ini;
use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: egui::Key,
}

/// Festes Kürzel ("Ctrl+S") in der Programmsprache
pub fn shown(keys: &str) -> String {
    Shortcut::parse(keys).map(|s| s.display()).unwrap_or_default()
}

impl Shortcut {
    /// "Ctrl+Shift+P", "Alt+X", "F5", "Del", "Ins"; Groß/klein egal.
    pub fn parse(s: &str) -> Option<Shortcut> {
        let mut sc = Shortcut { ctrl: false, shift: false, alt: false, key: egui::Key::A };
        let mut key = None;
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "" => return None,
                "ctrl" | "strg" => sc.ctrl = true,
                "shift" | "umschalt" => sc.shift = true,
                "alt" => sc.alt = true,
                "del" | "entf" => key = Some(egui::Key::Delete),
                "ins" | "einfg" => key = Some(egui::Key::Insert),
                other => {
                    let name = if other.len() == 1 { other.to_ascii_uppercase() } else { part.to_string() };
                    let k = egui::Key::from_name(&name).or_else(|| egui::Key::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(other)))?;
                    key = Some(k);
                }
            }
        }
        sc.key = key?;
        Some(sc)
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        s.push_str(match self.key {
            egui::Key::Delete => "Del",
            egui::Key::Insert => "Ins",
            k => k.name(),
        });
        s
    }

    /// Anzeige in Menüs: mit deutscher Oberfläche die Windows-Namen (Strg, Umschalt, Entf).
    /// Gespeichert wird weiter `label`.
    /// Beschriftung in der Programmsprache
    pub fn display(&self) -> String {
        self.spell(&tr)
    }

    fn spell(&self, tr: &dyn Fn(&str) -> String) -> String {
        let mut s = String::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.shift, "Shift"), (self.alt, "Alt")] {
            if on {
                s = s + &tr(name) + "+";
            }
        }
        s + &match self.key {
            egui::Key::Delete => tr("Del"),
            egui::Key::Insert => tr("Ins"),
            k => k.name().into(),
        }
    }

    fn modifiers(&self) -> egui::Modifiers {
        egui::Modifiers { alt: self.alt, ctrl: self.ctrl, shift: self.shift, mac_cmd: false, command: self.ctrl }
    }

    /// Verbraucht den Tastendruck, wenn Taste und Modifier genau passen. egui's consume_key
    /// würde zusätzliches Shift/Alt ignorieren, dann löste Strg+Umschalt+E auch Strg+E aus.
    pub fn pressed(&self, i: &mut egui::InputState) -> bool {
        let hit = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if self.matches(*key, *modifiers)));
        match hit {
            Some(p) => {
                i.events.remove(p);
                true
            }
            None => false,
        }
    }

    pub fn matches(&self, key: egui::Key, m: egui::Modifiers) -> bool {
        key == self.key && (m.ctrl || m.command) == self.ctrl && m.shift == self.shift && m.alt == self.alt
    }

    fn plain(key: egui::Key) -> Shortcut {
        Shortcut { ctrl: false, shift: false, alt: false, key }
    }
}

/// Darf diese Kombination auf der Einstellungsseite belegt werden? Nein für die festen
/// Navigationstasten und für alles, was beim Tippen entsteht (Buchstaben, Ziffern ohne
/// Strg/Alt).
pub fn recordable(s: Shortcut) -> bool {
    use egui::Key as K;
    if s.ctrl || s.alt {
        return true;
    }
    let fixed = matches!(
        s.key,
        K::Enter | K::Tab | K::ArrowUp | K::ArrowDown | K::ArrowLeft | K::ArrowRight | K::Home | K::End | K::PageUp | K::PageDown | K::Backspace | K::Escape | K::Space
    );
    let name = s.key.name();
    let typing = name.chars().count() == 1;
    !fixed && !typing
}

/// Tastendruck oder Zwischenablage-Ereignis (egui meldet Strg+C/X/V so) als Kürzel.
pub fn shortcut_from_event(e: &egui::Event) -> Option<Shortcut> {
    let ctrl = |key| Some(Shortcut { ctrl: true, ..Shortcut::plain(key) });
    match e {
        egui::Event::Key { key, pressed: true, modifiers, .. } => {
            Some(Shortcut { ctrl: modifiers.ctrl || modifiers.command, shift: modifiers.shift, alt: modifiers.alt, key: *key })
        }
        egui::Event::Paste(_) => ctrl(egui::Key::V),
        egui::Event::Copy => ctrl(egui::Key::C),
        egui::Event::Cut => ctrl(egui::Key::X),
        _ => None,
    }
}

pub struct CmdInfo {
    pub cmd: Cmd,
    /// Schlüssel in [Keys] der INI.
    pub id: &'static str,
    /// Englischer Menütext, übersetzt über tr().
    pub label: &'static str,
    pub default: &'static str,
    /// Greift auch, während ein Textfeld den Fokus hat.
    pub while_typing: bool,
}

const fn c(cmd: Cmd, id: &'static str, label: &'static str, default: &'static str, while_typing: bool) -> CmdInfo {
    CmdInfo { cmd, id, label, default, while_typing }
}

/// Alle Befehle mit Kürzel, in der Reihenfolge, in der sie beim Drücken geprüft werden.
pub const COMMANDS: &[CmdInfo] = &[
    c(Cmd::SiteManager, "sitemanager", "Site Manager", "F4", true),
    c(Cmd::QuickConnect, "quickconnect", "Quick Connect", "F8", true),
    c(Cmd::Preferences, "preferences", "Preferences", "F6", true),
    c(Cmd::RestoreQueue, "restorequeue", "Restore Queue", "F11", true),
    c(Cmd::NewSession, "newsession", "New Session", "F12", true),
    c(Cmd::Exit, "exit", "E&xit", "Alt+X", true),
    c(Cmd::Connect, "connect", "Connect", "Ctrl+K", true),
    c(Cmd::Disconnect, "disconnect", "Disconnect", "Ctrl+J", true),
    c(Cmd::QueueStart, "queuestart", "Transfer Queue", "Ctrl+Z", true),
    c(Cmd::QueueStopAfter, "queuestop", "Pause once this file is done", "", true),
    c(Cmd::RawCommand, "raw", "&Raw Command (quote)", "Ctrl+R", true),
    c(Cmd::ManualGet, "manualget", "Manual Get", "Ctrl+G", true),
    c(Cmd::CompareFolders, "compare", "Compare both folders", "Ctrl+D", true),
    c(Cmd::SyncBrowse, "syncbrowse", "Synchronized Browsing", "Ctrl+W", true),
    c(Cmd::Refresh, "refresh", "Refresh", "F5", false),
    c(Cmd::Transfer, "transfer", "Transfer", "Ctrl+T", false),
    c(Cmd::QueueSelected, "queue", "Queue", "Ctrl+Q", false),
    c(Cmd::Find, "find", "Find", "Ctrl+F", false),
    c(Cmd::FindNext, "findnext", "Find &Next", "F3", false),
    c(Cmd::MaskSelect, "mask", "Mask Select", "Ctrl+S", false),
    c(Cmd::InvertSelection, "invert", "&Invert Selection", "Ctrl+I", false),
    c(Cmd::SelectAll, "selectall", "Select All", "Ctrl+A", false),
    c(Cmd::View, "view", "View", "Ctrl+V", false),
    c(Cmd::Edit, "edit", "Edit", "Ctrl+E", false),
    c(Cmd::Chmod, "chmod", "Attributes (CHMOD)", "Ctrl+O", false),
    c(Cmd::Bookmarks, "bookmarks", "Folder Bookmarks", "Ctrl+B", false),
    c(Cmd::Delete, "delete", "Delete", "Del", false),
    c(Cmd::Rename, "rename", "Rename", "F2", false),
    c(Cmd::Move, "move", "Move", "Ctrl+M", false),
    c(Cmd::MakeFolder, "mkdir", "Make Folder", "Ins", false),
    c(Cmd::Putty, "putty", "Open in PuTTY", "Ctrl+P", false),
    c(Cmd::MinimizeTray, "tray", "Minimize to the notification area", "F9", true),
    c(Cmd::Help, "help", "Quick guide", "F1", true),
    c(Cmd::EditCommands, "editcmds", "Edit Commands", "F7", true),
    c(Cmd::TransferAs, "transferas", "Transfer As", "Ctrl+Alt+T", false),
    c(Cmd::QueueAs, "queueas", "Queue As", "Ctrl+Alt+Q", false),
    c(Cmd::QueueDelete, "qdelete", "Queue Delete", "Ctrl+Del", false),
    c(Cmd::QueueRename, "qrename", "Queue Rename", "Ctrl+Alt+N", false),
    c(Cmd::QueueMove, "qmove", "Queue Move", "Ctrl+Alt+M", false),
    c(Cmd::QueueRaw, "qraw", "Queue Raw Command", "Ctrl+Alt+R", false),
    c(Cmd::MarkToggle, "mark", "Mark/Unmark", "", false),
    c(Cmd::MarkSelect, "markselect", "Select Marked", "Ctrl+Shift+S", false),
    c(Cmd::MarkClear, "markclear", "Clear Marked List", "Ctrl+Shift+C", true),
    c(Cmd::MarkImport, "markimport", "Import from Clipboard", "Ctrl+Shift+I", true),
    c(Cmd::MarkExport, "markexport", "Export to Clipboard", "Ctrl+Shift+E", true),
];

pub fn info(c: Cmd) -> &'static CmdInfo {
    COMMANDS.iter().find(|i| i.cmd == c).expect("jeder Befehl steht in COMMANDS")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    SiteManager,
    QuickConnect,
    Preferences,
    RestoreQueue,
    NewSession,
    Exit,
    Connect,
    Disconnect,
    QueueStart,
    QueueStopAfter,
    RawCommand,
    ManualGet,
    CompareFolders,
    SyncBrowse,
    Refresh,
    Transfer,
    QueueSelected,
    Find,
    FindNext,
    MaskSelect,
    InvertSelection,
    SelectAll,
    View,
    Edit,
    Chmod,
    Bookmarks,
    Delete,
    Rename,
    Move,
    MakeFolder,
    Putty,
    MinimizeTray,
    Help,
    EditCommands,
    TransferAs,
    QueueAs,
    QueueDelete,
    QueueRename,
    QueueMove,
    QueueRaw,
    MarkToggle,
    MarkSelect,
    MarkClear,
    MarkImport,
    MarkExport,
}

#[derive(Clone)]
pub struct Keymap {
    map: Vec<(Cmd, Option<Shortcut>)>,
}

impl Keymap {
    /// Fehlt ein Eintrag oder ist er unlesbar, gilt der Standard; leer heißt "kein Kürzel".
    pub fn load(ini: &Ini) -> Keymap {
        let map = COMMANDS
            .iter()
            .map(|i| {
                let sc = match ini.get("Keys", i.id) {
                    Some(v) if v.trim().is_empty() => None,
                    Some(v) => Shortcut::parse(v).or_else(|| Shortcut::parse(i.default)),
                    None => Shortcut::parse(i.default),
                };
                (i.cmd, sc)
            })
            .collect();
        Keymap { map }
    }

    /// Gespeichert wird im Programm über den Einstellungsentwurf (`to_draft`); das hier
    /// prüft nur das INI-Format.
    #[cfg(test)]
    pub fn save(&self, ini: &mut Ini) {
        for (c, s) in &self.map {
            ini.set("Keys", info(*c).id, s.map(|s| s.label()).unwrap_or_default());
        }
    }
    /// Für den Einstellungsdialog: ("Keys/<id>", Kürzel oder leer).
    pub fn to_draft(&self) -> Vec<(String, String)> {
        self.map.iter().map(|(c, s)| (format!("Keys/{}", info(*c).id), s.map(|s| s.label()).unwrap_or_default())).collect()
    }

    /// Fehlende Einträge im Entwurf gelten als Standard, wie in der INI.
    pub fn from_draft(d: &std::collections::HashMap<String, String>) -> Keymap {
        let mut ini = Ini::default();
        for i in COMMANDS {
            if let Some(v) = d.get(&format!("Keys/{}", i.id)) {
                ini.set("Keys", i.id, v.clone());
            }
        }
        Keymap::load(&ini)
    }

    /// Belegung eines Befehls ändern (Einstellungsdialog).
    pub fn set(&mut self, c: Cmd, s: Option<Shortcut>) {
        if let Some(e) = self.map.iter_mut().find(|(x, _)| *x == c) {
            e.1 = s;
        }
    }

    pub fn get(&self, c: Cmd) -> Option<Shortcut> {
        self.map.iter().find(|(x, _)| *x == c).and_then(|(_, s)| *s)
    }
    pub fn label(&self, c: Cmd) -> String {
        self.get(c).map(|s| s.display()).unwrap_or_default()
    }
    /// Bei doppelter Belegung gewinnt der erste Befehl der Tabelle.
    pub fn command_for(&self, s: Shortcut) -> Option<Cmd> {
        self.map.iter().find(|(_, x)| *x == Some(s)).map(|(c, _)| *c)
    }

    /// Alle Befehle, deren Kürzel ein anderer auch hat, in Tabellenreihenfolge.
    pub fn conflicts(&self) -> Vec<Cmd> {
        self.map
            .iter()
            .filter(|(c, s)| s.is_some() && self.map.iter().any(|(o, t)| o != c && t == s))
            .map(|(c, _)| *c)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_are_named_in_the_program_language() {
        let german = |t: &str| match t { "Ctrl" => "Strg", "Shift" => "Umschalt", "Del" => "Entf", "Ins" => "Einfg", o => o }.to_string();
        let s = |t: &str| Shortcut::parse(t).unwrap();
        assert_eq!(s("Ctrl+S").spell(&german), "Strg+S");
        assert_eq!(s("Ctrl+Shift+Insert").spell(&german), "Strg+Umschalt+Einfg");
        assert_eq!(s("Delete").spell(&german), "Entf");
        assert_eq!(s("Alt+F4").spell(&german), "Alt+F4");
        assert_eq!(s("Ctrl+S").spell(&|t| t.into()), "Ctrl+S");
    }

    use super::*;

    #[test]
    fn parse_and_label_round_trip() {
        for s in ["Ctrl+P", "Ctrl+Shift+P", "Alt+X", "F5", "Del", "Ins", "F12"] {
            assert_eq!(Shortcut::parse(s).unwrap().label(), s);
        }
        assert_eq!(Shortcut::parse("ctrl+p").unwrap().label(), "Ctrl+P");
        assert!(Shortcut::parse("Ctrl+Blub").is_none());
        assert!(Shortcut::parse("").is_none());
    }

    #[test]
    fn defaults_putty_on_ctrl_p_and_queue_stop_free() {
        let k = Keymap::load(&Ini::default());
        assert_eq!(k.label(Cmd::Putty), "Ctrl+P");
        assert_eq!(k.get(Cmd::QueueStopAfter), None);
        assert_eq!(k.command_for(Shortcut::parse("Ctrl+P").unwrap()), Some(Cmd::Putty));
        assert!(k.conflicts().is_empty());
    }

    #[test]
    fn ini_overrides_empty_and_broken() {
        let mut ini = Ini::default();
        ini.set("Keys", "putty", "Ctrl+Shift+P");
        ini.set("Keys", "refresh", "");
        ini.set("Keys", "find", "Ctrl+Blub");
        let k = Keymap::load(&ini);
        assert_eq!(k.label(Cmd::Putty), "Ctrl+Shift+P");
        assert_eq!(k.get(Cmd::Refresh), None);
        assert_eq!(k.label(Cmd::Find), "Ctrl+F");
    }

    #[test]
    fn duplicate_is_conflict_and_first_wins() {
        let mut ini = Ini::default();
        ini.set("Keys", "putty", "F5");
        let k = Keymap::load(&ini);
        assert_eq!(k.conflicts(), vec![Cmd::Refresh, Cmd::Putty]);
        assert_eq!(k.command_for(Shortcut::parse("F5").unwrap()), Some(Cmd::Refresh));
    }

    #[test]
    fn plus_and_minus_survive_round_trip() {
        let plus = Shortcut { ctrl: true, shift: false, alt: false, key: egui::Key::Plus };
        assert_eq!(plus.label(), "Ctrl+Plus");
        assert_eq!(Shortcut::parse(&plus.label()), Some(plus));
        let minus = Shortcut { ctrl: true, shift: false, alt: false, key: egui::Key::Minus };
        assert_eq!(Shortcut::parse(&minus.label()), Some(minus));
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let ctrl_e = Shortcut::parse("Ctrl+E").unwrap();
        let m = |ctrl, shift, alt| egui::Modifiers { alt, ctrl, shift, mac_cmd: false, command: ctrl };
        assert!(ctrl_e.matches(egui::Key::E, m(true, false, false)));
        assert!(!ctrl_e.matches(egui::Key::E, m(true, true, false)));
        assert!(!ctrl_e.matches(egui::Key::E, m(true, false, true)));
        let f5 = Shortcut::parse("F5").unwrap();
        assert!(!f5.matches(egui::Key::F5, m(false, true, false)));
    }

    #[test]
    fn recordable_rejects_fixed_and_typing_keys() {
        for s in ["Enter", "Tab", "Up", "Down", "Home", "End", "PageUp", "Backspace", "Escape", "K", "Shift+K", "1"] {
            assert!(!recordable(Shortcut::parse(s).unwrap()), "{s} darf nicht aufnehmbar sein");
        }
        for s in ["Ctrl+K", "Alt+K", "F7", "Ctrl+Enter", "Del", "Ctrl+Shift+P"] {
            assert!(recordable(Shortcut::parse(s).unwrap()), "{s} muss aufnehmbar sein");
        }
    }

    #[test]
    fn clipboard_events_become_shortcuts() {
        assert_eq!(shortcut_from_event(&egui::Event::Paste("x".into())).map(|s| s.label()), Some("Ctrl+V".into()));
        assert_eq!(shortcut_from_event(&egui::Event::Copy).map(|s| s.label()), Some("Ctrl+C".into()));
        assert_eq!(shortcut_from_event(&egui::Event::Cut).map(|s| s.label()), Some("Ctrl+X".into()));
    }

    #[test]
    fn draft_round_trip() {
        let mut ini = Ini::default();
        ini.set("Keys", "putty", "Ctrl+Shift+P");
        ini.set("Keys", "refresh", "");
        let k = Keymap::load(&ini);
        let draft: std::collections::HashMap<String, String> = k.to_draft().into_iter().collect();
        assert_eq!(draft.get("Keys/putty").map(String::as_str), Some("Ctrl+Shift+P"));
        assert_eq!(draft.get("Keys/refresh").map(String::as_str), Some(""));
        let back = Keymap::from_draft(&draft);
        for i in COMMANDS {
            assert_eq!(back.label(i.cmd), k.label(i.cmd), "{}", i.id);
        }
    }

    #[test]
    fn save_round_trip() {
        let mut ini = Ini::default();
        ini.set("Keys", "edit", "Ctrl+Shift+E");
        let k = Keymap::load(&ini);
        let mut out = Ini::default();
        k.save(&mut out);
        assert_eq!(Keymap::load(&out).label(Cmd::Edit), "Ctrl+Shift+E");
    }
}

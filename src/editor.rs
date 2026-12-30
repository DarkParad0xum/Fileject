//! Werkzeuge > Text-Editor.

use crate::i18n::{colon, tr, trd};
use crate::iconui::{bt, choice, mi, sub, Art};
use egui::text::{CCursor, CCursorRange};
use egui::{vec2, Color32};
use std::path::PathBuf;

// ---------- reine Logik ----------

fn chars_cmp(t: &str, case: bool) -> Vec<char> {
    if case { t.chars().collect() } else { t.chars().flat_map(char::to_lowercase).collect() }
}

/// Fundstelle als Zeichenbereich. Vorwärts ab `from`, rückwärts die letzte vor `from`.
pub fn find_in(text: &str, needle: &str, from: usize, forward: bool, case: bool) -> Option<(usize, usize)> {
    // Kleinschreibung darf die Länge nicht ändern, sonst passen die Positionen nicht
    let (h, n) = if case || text.chars().all(|c| c.to_lowercase().count() == 1) { (chars_cmp(text, case), chars_cmp(needle, case)) } else { (chars_cmp(text, true), chars_cmp(needle, true)) };
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    let hit = |i: usize| h[i..i + n.len()] == n[..];
    if forward {
        (from..=h.len() - n.len()).find(|&i| hit(i)).map(|i| (i, i + n.len()))
    } else {
        (0..=(h.len() - n.len()).min(from.saturating_sub(1))).rev().find(|&i| hit(i)).map(|i| (i, i + n.len()))
    }
}

/// Alle ersetzen; liefert Text und Anzahl.
pub fn replace_all(text: &str, find: &str, repl: &str, case: bool) -> (String, usize) {
    if find.is_empty() {
        return (text.to_string(), 0);
    }
    // Text und Suchbegriff einmal umwandeln, dann in einem Durchgang ersetzen (vorher baute
    // find_in den Text bei jedem Treffer neu auf: quadratisch, Oberfläche hing)
    let chars: Vec<char> = text.chars().collect();
    let (h, nd) = if case || text.chars().all(|c| c.to_lowercase().count() == 1) { (chars_cmp(text, case), chars_cmp(find, case)) } else { (chars_cmp(text, true), chars_cmp(find, true)) };
    let mut out = String::with_capacity(text.len());
    let (mut i, mut n) = (0, 0);
    while i < chars.len() {
        if !nd.is_empty() && i + nd.len() <= h.len() && h[i..i + nd.len()] == nd[..] {
            out.push_str(repl);
            i += nd.len();
            n += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    (out, n)
}

/// Zeilennummer (ab 1) zur Zeichenposition.
pub fn line_of(text: &str, idx: usize) -> usize {
    1 + text.chars().take(idx).filter(|&c| c == '\n').count()
}

/// Zeichenposition am Anfang der Zeile (ab 1); hinter dem Ende: Textende.
pub fn pos_of_line(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    let mut l = 1;
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            l += 1;
            if l == line {
                return i + 1;
            }
        }
    }
    text.chars().count()
}

pub struct Decoded {
    pub text: String,
    pub crlf: bool,
    pub utf8: bool,
}

/// Datei lesen: UTF-8, sonst Windows-1252; Zeilenenden merken.
pub fn decode(bytes: &[u8]) -> Decoded {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let (raw, utf8) = match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), true),
        Err(_) => (crate::charset::decode(bytes, crate::charset::Charset::Win1252, false), false),
    };
    Decoded { crlf: raw.contains("\r\n"), text: raw.replace("\r\n", "\n"), utf8 }
}

pub fn encode(text: &str, crlf: bool, utf8: bool) -> Vec<u8> {
    let t = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    if utf8 { t.into_bytes() } else { crate::charset::encode(&t, crate::charset::Charset::Win1252) }
}

/// Statuszeile: Zeile, Spalte (ab 1) und Zeichencode unter dem Cursor.
pub fn status_at(text: &str, idx: usize) -> (usize, usize, Option<u32>) {
    let before: Vec<char> = text.chars().take(idx).collect();
    let col = 1 + before.iter().rev().take_while(|&&c| c != '\n').count();
    let line = 1 + before.iter().filter(|&&c| c == '\n').count();
    let code = text.chars().nth(idx).filter(|&c| c != '\n').map(|c| c as u32);
    (line, col, code)
}

/// Ab dieser Größe zeigt der Editor nur die sichtbaren Zeilen. Das egui-Textfeld legt in einem
/// Fenster in jedem Bild den ganzen Text an: 7 MB brauchten 850 ms je Bild (gemessen), etwa 0,12 ms je KB; bis 256 KB bleibt es flüssig.
pub const BIG_BYTES: usize = 256 * 1024;

/// Zeilenanfänge eines großen Textes in Bytes (zum Zeichnen) und Zeichen (Auswahl, Suche).
pub struct BigIndex {
    len: usize,
    total_chars: usize,
    bytes: Vec<usize>,
    chars: Vec<usize>,
}

impl BigIndex {
    pub fn new(text: &str) -> Self {
        let (mut bytes, mut chars) = (vec![0], vec![0]);
        let mut n = 0;
        for (b, c) in text.char_indices() {
            n += 1;
            if c == '\n' {
                bytes.push(b + 1);
                chars.push(n);
            }
        }
        BigIndex { len: text.len(), total_chars: n, bytes, chars }
    }

    pub fn lines(&self) -> usize {
        self.bytes.len()
    }

    /// Zeile `i` ohne Zeilenumbruch (auch ohne \r).
    pub fn line_text<'a>(&self, text: &'a str, i: usize) -> &'a str {
        let a = self.bytes[i];
        let b = self.bytes.get(i + 1).map(|e| e - 1).unwrap_or(text.len());
        text[a..b].trim_end_matches('\r')
    }

    pub fn line_of_char(&self, c: usize) -> usize {
        self.chars.partition_point(|&s| s <= c).saturating_sub(1)
    }

    /// Zeichenbereich der Zeilen `a` bis `b` (einschließlich), ohne den Umbruch danach.
    pub fn char_range(&self, a: usize, b: usize) -> (usize, usize) {
        let end = self.chars.get(b + 1).map(|e| e - 1).unwrap_or(self.total_chars);
        (self.chars[a], end)
    }
}

/// Zustand der Ansicht großer Dateien.
struct BigView {
    index: BigIndex,
    /// Markierte Zeilen: Anker und aktive Zeile.
    anchor: usize,
    active: usize,
    /// Genauer Treffer der Suche (Zeichen); weg, sobald eine Zeile angeklickt wird.
    hit: Option<(usize, usize)>,
    scroll_to: Option<usize>,
}

// ---------- Fenster ----------

#[derive(Clone, Copy, PartialEq)]
enum After {
    New,
    Open,
    Close,
}

#[derive(PartialEq)]
enum Sub {
    None,
    Find,
    Replace,
    Goto(String),
    AskSave(After),
}

/// Einstellungen > Interner Editor.
#[derive(Clone, Copy)]
pub struct EditorPrefs {
    pub wrap: bool,
    pub utf8: bool,
    pub font: f32,
    /// None: Farbe des eingestellten Designs
    pub fg: Option<Color32>,
    pub bg: Option<Color32>,
    /// Warnen, wenn eine Datei größer ist (KB, 0 = nie).
    pub warn_kb: u64,
}

impl Default for EditorPrefs {
    fn default() -> Self {
        EditorPrefs { wrap: false, utf8: true, font: 13.0, fg: None, bg: None, warn_kb: 10240 }
    }
}

pub struct TextEditor {
    id: egui::Id,
    /// Nur ansehen (Ansicht statt Bearbeiten).
    pub read_only: bool,
    /// Zusatz im Titel, etwa Remote-Pfad und Seite.
    pub title_extra: String,
    /// Zahnrad in der Werkzeugleiste: Einstellungen > Interner Editor öffnen.
    pub open_prefs: bool,
    fg: Option<Color32>,
    warn_kb: u64,
    pub path: Option<PathBuf>,
    pub text: String,
    saved: String,
    pub crlf: bool,
    pub utf8: bool,
    wrap: bool,
    on_top: bool,
    font: f32,
    bg: Option<Color32>,
    find: String,
    replace: String,
    down: bool,
    case: bool,
    sub: Sub,
    cursor: usize,
    pending_sel: Option<(usize, usize)>,
    message: String,
    /// Eigener Fenstertitel (Statusfenster, Raw-Verzeichnis); fragt beim Schließen nicht.
    title: Option<String>,
    /// Ansicht großer Dateien (nur sichtbare Zeilen) und ob trotzdem bearbeitet wird.
    big: Option<BigView>,
    edit_big: bool,
}

impl TextEditor {
    pub fn new(path: Option<PathBuf>) -> Self {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut e = TextEditor {
            id: egui::Id::new(("text_editor", n)),
            read_only: false,
            title_extra: String::new(),
            open_prefs: false,
            fg: None,
            warn_kb: 0,
            path: None,
            text: String::new(),
            saved: String::new(),
            crlf: true,
            utf8: true,
            wrap: false,
            on_top: false,
            font: 13.0,
            bg: None,
            find: String::new(),
            replace: String::new(),
            down: true,
            case: false,
            sub: Sub::None,
            cursor: 0,
            pending_sel: None,
            message: String::new(),
            title: None,
            big: None,
            edit_big: false,
        };
        if let Some(p) = path {
            e.load(p);
        }
        e
    }

    /// Schrift und Hintergrund: selbst gewählt, sonst vom Design. Die Schrift bleibt auch dann
    /// lesbar, wenn nur der Hintergrund selbst gewählt ist.
    fn colors(&self) -> (Color32, Color32) {
        let pal = crate::style::pal();
        let bg = self.bg.unwrap_or(pal.surface);
        (self.fg.unwrap_or_else(|| frameject::look::readable(pal.text, bg)), bg)
    }

    /// Mit den Einstellungen des internen Editors öffnen.
    pub fn with_prefs(path: Option<PathBuf>, p: EditorPrefs, read_only: bool, title_extra: String) -> Self {
        let mut e = TextEditor::new(None);
        e.wrap = p.wrap;
        e.utf8 = p.utf8;
        e.font = p.font;
        e.fg = p.fg;
        e.bg = p.bg;
        e.warn_kb = p.warn_kb;
        e.read_only = read_only;
        e.title_extra = title_extra;
        if let Some(path) = path {
            e.load(path);
        }
        e
    }

    /// Text unter eigenem Titel, etwa das Statusfenster oder "Verzeichnis von /".
    pub fn viewer(title: String, text: String, p: EditorPrefs) -> Self {
        let mut e = TextEditor::with_prefs(None, p, false, String::new());
        e.title = Some(title);
        e.saved = text.clone();
        e.text = text;
        e.crlf = true;
        e
    }

    fn window_title(&self) -> String {
        if let Some(t) = &self.title {
            return t.clone();
        }
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let star = if self.modified() { "*" } else { "" };
        match (&name, self.title_extra.is_empty()) {
            (_, false) => format!("{star}{} - {}", self.title_extra, tr("Text Editor")),
            (Some(n), true) => format!("{star}{n} - {}", tr("Text Editor")),
            (None, true) => tr("Text Editor"),
        }
    }

    /// Vorschlag für "Speichern unter".
    fn save_name(&self) -> String {
        match (&self.path, &self.title) {
            (Some(p), _) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            (None, Some(t)) => format!("{}.txt", t.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-")),
            (None, None) => "Neu.txt".into(),
        }
    }

    fn modified(&self) -> bool {
        self.text != self.saved
    }

    fn load(&mut self, p: PathBuf) {
        self.big = None;
        self.edit_big = false;
        match std::fs::read(&p) {
            Ok(b) => {
                let big = self.warn_kb > 0 && b.len() as u64 > self.warn_kb * 1024;
                let d = decode(&b);
                self.text = d.text.clone();
                self.saved = d.text;
                self.crlf = d.crlf || !b.contains(&b'\n');
                self.utf8 = d.utf8;
                self.path = Some(p);
                self.message = if big { format!("{} ({} KB)", tr("Large file"), b.len() / 1024) } else { String::new() };
            }
            Err(e) => self.message = format!("{}: {e}", p.display()),
        }
    }

    fn save(&mut self, as_new: bool) -> bool {
        let target = match (&self.path, as_new) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new().set_file_name(self.save_name()).save_file(),
        };
        let Some(p) = target else { return false };
        match std::fs::write(&p, encode(&self.text, self.crlf, self.utf8)) {
            Ok(()) => {
                self.saved = self.text.clone();
                self.path = Some(p);
                self.message.clear();
                true
            }
            Err(e) => {
                self.message = format!("{}: {e}", p.display());
                false
            }
        }
    }

    fn te_id(&self) -> egui::Id {
        self.id.with("text")
    }

    /// Läuft die Ansicht für große Dateien?
    fn big_active(&self) -> bool {
        !self.edit_big && self.text.len() > BIG_BYTES
    }

    /// Darf der Text geändert werden? Nicht beim Ansehen und nicht in der Ansicht großer Dateien.
    fn writable(&self) -> bool {
        !self.read_only && !self.big_active()
    }

    /// Zustand der Ansicht, Index neu, wenn sich der Text geändert hat.
    fn big_view(&mut self) -> &mut BigView {
        if self.big.as_ref().is_none_or(|b| b.index.len != self.text.len()) {
            self.big = Some(BigView { index: BigIndex::new(&self.text), anchor: 0, active: 0, hit: None, scroll_to: None });
        }
        self.big.as_mut().unwrap()
    }

    /// Auswahl aus Suchen, Gehe zu oder Alles auswählen übernehmen.
    fn big_take_pending(&mut self) {
        let Some((a, b)) = self.pending_sel.take() else { return };
        let v = self.big_view();
        let (la, lb) = (v.index.line_of_char(a), v.index.line_of_char(b.saturating_sub(1).max(a)));
        v.anchor = la;
        v.active = lb;
        v.hit = Some((a, b));
        v.scroll_to = Some(la);
        self.cursor = b;
    }

    /// Klick auf Zeile `line`; mit Umschalt bis dorthin erweitern.
    fn big_click(&mut self, line: usize, shift: bool) {
        let v = self.big_view();
        if !shift {
            v.anchor = line;
        }
        v.active = line;
        v.hit = None;
        let start = v.index.char_range(line, line).0;
        self.cursor = start;
    }

    fn selection(&self, ctx: &egui::Context) -> (usize, usize) {
        if let Some(v) = self.big.as_ref().filter(|_| self.big_active()) {
            if let Some(h) = v.hit {
                return h;
            }
            return v.index.char_range(v.anchor.min(v.active), v.anchor.max(v.active));
        }
        egui::TextEdit::load_state(ctx, self.te_id())
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0)))
            .unwrap_or((self.cursor, self.cursor))
    }

    fn replace_range(&mut self, a: usize, b: usize, with: &str) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut t: String = chars[..a.min(chars.len())].iter().collect();
        t.push_str(with);
        t.extend(&chars[b.min(chars.len())..]);
        self.text = t;
        let end = a + with.chars().count();
        self.pending_sel = Some((end, end));
    }

    fn find_next(&mut self, ctx: &egui::Context) -> bool {
        let (a, b) = self.selection(ctx);
        let from = if self.down { b } else { a };
        match find_in(&self.text, &self.find, from, self.down, self.case) {
            Some(r) => {
                self.pending_sel = Some(r);
                self.message.clear();
                true
            }
            None => {
                self.message = format!("{} \"{}\"", tr("Cannot find"), self.find);
                false
            }
        }
    }

    fn undo(&mut self, ctx: &egui::Context) {
        let id = self.te_id();
        if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
            let mut u = st.undoer();
            let cur = st.cursor.char_range().unwrap_or(CCursorRange::one(CCursor::new(self.cursor)));
            if let Some((r, t)) = u.undo(&(cur, self.text.clone())).cloned() {
                self.text = t;
                st.cursor.set_char_range(Some(r));
                st.set_undoer(u);
                st.store(ctx, id);
            }
        }
    }

    fn redo(&mut self, ctx: &egui::Context) {
        let id = self.te_id();
        if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
            let mut u = st.undoer();
            let cur = st.cursor.char_range().unwrap_or(CCursorRange::one(CCursor::new(self.cursor)));
            if let Some((r, t)) = u.redo(&(cur, self.text.clone())).cloned() {
                self.text = t;
                st.cursor.set_char_range(Some(r));
                st.set_undoer(u);
                st.store(ctx, id);
            }
        }
    }

    /// Nach "Änderungen speichern?" oder direkt, wenn nichts geändert ist.
    fn after(&mut self, a: After) -> bool {
        match a {
            After::New => {
                *self = TextEditor { id: self.id, wrap: self.wrap, on_top: self.on_top, font: self.font, bg: self.bg, fg: self.fg, utf8: self.utf8, warn_kb: self.warn_kb, ..TextEditor::new(None) };
                true
            }
            After::Open => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    // aus dem Statusfenster wird ein normaler Editor: Dateiname im Titel und
                    // Rückfrage beim Schließen
                    self.title = None;
                    self.load(p);
                }
                true
            }
            After::Close => false,
        }
    }

    fn guarded(&mut self, a: After) -> bool {
        if self.modified() {
            self.sub = Sub::AskSave(a);
            true
        } else {
            self.after(a)
        }
    }
}

/// Startgröße: 1168 x 880, höchstens der Fensterinhalt
/// mit 20 Pixel Rand je Seite.
fn start_size(screen: egui::Vec2) -> egui::Vec2 {
    (vec2(584.0, 440.0) * 2.0).min(screen - vec2(40.0, 40.0)).max(vec2(320.0, 200.0))
}

/// Zeigt den Editor; `false` = geschlossen.
pub fn show(ctx: &egui::Context, ed: &mut TextEditor) -> bool {
    let title = ed.window_title();
    let mut keep = true;
    let mut win = crate::style::dialog_window(&title).id(ed.id).resizable(true).default_size(start_size(ctx.content_rect().size())).min_size(vec2(320.0, 200.0));
    if ed.on_top {
        win = win.order(egui::Order::Foreground);
    }
    win.show(ctx, |ui| {
        let (_, close) = crate::style::dialog_body(ui, Art::Page, &title, true, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            menu(ui, ed, &mut keep);
            toolbar(ui, ed);
            // Text
            let pal = crate::style::pal();
            let avail = ui.available_size();
            let h = (avail.y - 22.0).max(120.0);
            let (area, _) = ui.allocate_exact_size(vec2(avail.x.max(300.0), h), egui::Sense::hover());
            ui.painter().rect(area, 0.0, ed.colors().1, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
            let te_id = ed.te_id();
            let wrap = ed.wrap;
            let font = egui::FontId::monospace(ed.font);
            let sa = if wrap { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
            if ed.big_active() {
                big_text(&mut child, ed, area.shrink(1.0), te_id, font);
            } else {
            sa.id_salt(ed.id.with("scroll")).auto_shrink([false, false]).show(&mut child, |ui| {
                let w = if wrap { ui.available_width() } else { f32::INFINITY };
                let ro_copy = if ed.read_only { ed.text.clone() } else { String::new() };
                let fg = ed.colors().0;
                let mut ro: &str = &ro_copy;
                let buf: &mut dyn egui::TextBuffer = if ed.read_only { &mut ro } else { &mut ed.text };
                let mut te = egui::TextEdit::multiline(buf).id(te_id).font(font).frame(egui::Frame::NONE).desired_width(w).lock_focus(true).text_color(fg);
                if !wrap {
                    te = te.clip_text(false);
                }
                let out = te.min_size(vec2(area.width() - 4.0, area.height() - 4.0)).show(ui);
                // Kontextmenü; nur ansehen: Kopieren und Alles auswählen
                frameject::textmenu::attach_multiline(&out.response, &mut ed.text, !ed.read_only);
                if let Some(r) = out.cursor_range {
                    ed.cursor = r.primary.index.0;
                }
                if let Some((a, b)) = ed.pending_sel.take() {
                    let mut st = out.state.clone();
                    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
                    st.store(ui.ctx(), te_id);
                    let r = out.galley.pos_from_cursor(CCursor::new(a)).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                    ui.memory_mut(|m| m.request_focus(te_id));
                    ed.cursor = b;
                }
            });
            }
            // Tasten
            if ui.memory(|m| m.has_focus(te_id)) {
                let (f, f3, r, g, s, o, p) = ui.input(|i| {
                    let c = i.modifiers.command;
                    (c && i.key_pressed(egui::Key::F), i.key_pressed(egui::Key::F3), c && i.key_pressed(egui::Key::R), c && i.key_pressed(egui::Key::G), c && i.key_pressed(egui::Key::S), c && i.key_pressed(egui::Key::O), c && i.key_pressed(egui::Key::P))
                });
                if f {
                    ed.sub = Sub::Find;
                }
                if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                    ed.redo(ui.ctx());
                }
                if f3 && !ed.find.is_empty() {
                    ed.find_next(ui.ctx());
                }
                if r {
                    ed.sub = Sub::Replace;
                }
                if g {
                    ed.sub = Sub::Goto(super::editor::line_of(&ed.text, ed.cursor).to_string());
                }
                if s {
                    ed.save(false);
                }
                if o {
                    ed.guarded(After::Open);
                }
                if p {
                    print(ed);
                }
            }
            // Statuszeile: Zeile, DOS/UNIX, Kodierung, Modifiziert
            let (sb, _) = ui.allocate_exact_size(vec2(avail.x.max(300.0), 22.0), egui::Sense::hover());
            let p = ui.painter();
            let font = egui::FontId::proportional(11.5);
            let (line, col, code) = status_at(&ed.text, ed.cursor);
            let lines = 1 + ed.text.matches('\n').count();
            let cells: [(String, f32, bool); 7] = [
                (format!("{} {line}/{lines}", tr("Line:")), 110.0, false),
                (format!("{} {col}", tr("Column:")), 90.0, false),
                (code.map(|c| format!("{} {c} (0x{c:02X})", tr("Character:"))).unwrap_or_default(), 140.0, false),
                (format!("{} {}", tr("Encoding:"), if ed.utf8 { "UTF-8" } else { "ANSI" }), 130.0, false),
                ((if ed.crlf { "DOS" } else { "UNIX" }).into(), 60.0, true),
                (if ed.read_only { tr("Read only") } else if ed.modified() { tr("Modified") } else { String::new() }, 90.0, true),
                (ed.message.clone(), (sb.width() - 620.0).max(40.0), false),
            ];
            let mut x = sb.left();
            for (k, (t, w, center)) in cells.iter().enumerate() {
                let r = egui::Rect::from_min_size(egui::pos2(x, sb.top() + 2.0), vec2(*w, sb.height() - 2.0));
                if k > 0 {
                    p.vline(r.left(), r.y_range(), egui::Stroke::new(1.0, pal.line));
                }
                let (pos, al) = if *center { (r.center(), egui::Align2::CENTER_CENTER) } else { (r.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER) };
                p.with_clip_rect(r).text(pos, al, t, font.clone(), pal.text);
                x += w;
            }
            p.hline(sb.x_range(), sb.top() + 1.0, egui::Stroke::new(2.0, pal.accent));
        });
        if close && (ed.title.is_some() || !ed.guarded(After::Close)) {
            keep = false;
        }
    });
    sub_dialogs(ctx, ed, &mut keep);
    keep
}

/// Ansicht großer Dateien: oben eine Leiste mit "Trotzdem bearbeiten", darunter nur die
/// sichtbaren Zeilen. Klick wählt eine Zeile, Umschalt+Klick einen Bereich; Strg+C und Strg+A
/// wie im Textfeld, Suchen und Gehe zu kommen über `pending_sel`.
fn big_text(ui: &mut egui::Ui, ed: &mut TextEditor, area: egui::Rect, te_id: egui::Id, font: egui::FontId) {
    let pal = crate::style::pal();
    ed.big_take_pending();
    // Leiste
    let bar = egui::Rect::from_min_size(area.min, vec2(area.width(), 24.0));
    ui.painter().rect_filled(bar, 0.0, pal.header);
    let info = format!("{} ({}): {}", tr("Large file"), crate::files::size_total(ed.text.len() as u64), tr("view only, editing would be very slow"));
    ui.painter().text(bar.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, info, egui::FontId::proportional(12.0), pal.text);
    if !ed.read_only {
        let w = crate::iconui::button_width(ui, &tr("Edit anyway")).max(146.0);
        let br = egui::Rect::from_min_size(egui::pos2(bar.right() - 4.0 - w, bar.top() + 2.0), vec2(w, 20.0));
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(br));
        b.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        if b.add(bt(Art::Edit, tr("Edit anyway")).min_size(br.size())).clicked() {
            ed.edit_big = true;
            ed.pending_sel = Some((ed.cursor, ed.cursor));
            return;
        }
    }
    let rows = egui::Rect::from_min_max(egui::pos2(area.left(), bar.bottom()), area.max);
    // Fläche für Fokus, Tasten und Kontextmenü (unter den Zeilen angemeldet)
    let bg = ui.interact(rows, te_id, egui::Sense::click());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rows).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rows);
    let fg = ed.colors().0;
    let row_h = child.fonts_mut(|f| f.row_height(&font)) + 2.0;
    let (lines, scroll_to) = {
        let v = ed.big_view();
        (v.index.lines(), v.scroll_to.take())
    };
    let mut sa = egui::ScrollArea::both().id_salt(ed.id.with("big")).auto_shrink([false, false]);
    if let Some(l) = scroll_to {
        sa = sa.vertical_scroll_offset((l as f32 * row_h - rows.height() / 3.0).max(0.0));
    }
    let mut clicked: Option<(usize, bool)> = None;
    sa.show_rows(&mut child, row_h, lines, |ui, range| {
        let v = ed.big.as_ref().unwrap();
        let (lo, hi) = (v.anchor.min(v.active), v.anchor.max(v.active));
        let hit_line = v.hit.map(|(a, _)| v.index.line_of_char(a));
        for i in range {
            let t = v.index.line_text(&ed.text, i);
            let galley = ui.painter().layout_no_wrap(t.to_string(), font.clone(), fg);
            let w = (galley.size().x + 8.0).max(ui.available_width());
            let (r, resp) = ui.allocate_exact_size(vec2(w, row_h), egui::Sense::click());
            if (i >= lo && i <= hi && v.hit.is_none()) || hit_line == Some(i) {
                ui.painter().rect_filled(r, 0.0, pal.select);
            }
            ui.painter().galley(r.min + vec2(4.0, 1.0), galley, fg);
            if resp.clicked() || resp.secondary_clicked() {
                clicked = Some((i, ui.input(|x| x.modifiers.shift)));
            }
        }
    });
    if let Some((line, shift)) = clicked {
        ed.big_click(line, shift);
        ui.memory_mut(|m| m.request_focus(te_id));
    }
    if bg.clicked() {
        bg.request_focus();
    }
    // Kontextmenü wie im Textfeld, soweit es hier geht
    let ctx = ui.ctx().clone();
    let mut copy = false;
    let mut all = false;
    let mut edit = false;
    let menu = |ui: &mut egui::Ui, copy: &mut bool, all: &mut bool, edit: &mut bool, can_edit: bool| {
        crate::style::fluent_menu_style(ui.style_mut());
        ui.set_min_width(180.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            if ui.add(mi(Art::Copy, tr("Copy")).shortcut_text(crate::keys::shown("Ctrl+C"))).clicked() {
                *copy = true;
                ui.close();
            }
            if ui.add(mi(Art::SelectAll, tr("Select All")).shortcut_text(crate::keys::shown("Ctrl+A"))).clicked() {
                *all = true;
                ui.close();
            }
            if can_edit {
                ui.separator();
                if ui.add(mi(Art::Edit, tr("Edit anyway"))).clicked() {
                    *edit = true;
                    ui.close();
                }
            }
        });
    };
    let can_edit = !ed.read_only;
    bg.context_menu(|ui| menu(ui, &mut copy, &mut all, &mut edit, can_edit));
    if ui.memory(|m| m.has_focus(te_id)) {
        let (c, a) = ui.input(|i| (i.events.iter().any(|e| matches!(e, egui::Event::Copy)), i.modifiers.command && i.key_pressed(egui::Key::A)));
        copy |= c;
        all |= a;
    }
    if all {
        ed.pending_sel = Some((0, ed.big_view().index.total_chars));
        ed.big_take_pending();
    }
    if copy {
        let (a, b) = ed.selection(&ctx);
        ctx.copy_text(ed.text.chars().skip(a).take(b - a).collect());
    }
    if edit {
        ed.edit_big = true;
        ed.pending_sel = Some((ed.cursor, ed.cursor));
    }
}

fn menu(ui: &mut egui::Ui, ed: &mut TextEditor, keep: &mut bool) {
    let ctx = ui.ctx().clone();
    let item = |ui: &mut egui::Ui, art: Art, t: String, k: &str| ui.add(mi(art, t).shortcut_text(k.to_string())).clicked();
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button(tr("&File").replace('&', ""), |ui| {
            if item(ui, Art::New, tr("New"), "") {
                ed.guarded(After::New);
                ui.close();
            }
            if item(ui, Art::Open, tr("Open..."), &crate::keys::shown("Ctrl+O")) {
                ed.guarded(After::Open);
                ui.close();
            }
            if item(ui, Art::Disk, tr("Save"), &crate::keys::shown("Ctrl+S")) {
                ed.save(false);
                ui.close();
            }
            if item(ui, Art::Disk, tr("Save As..."), "") {
                ed.save(true);
                ui.close();
            }
            ui.separator();
            if item(ui, Art::Print, tr("Print..."), &crate::keys::shown("Ctrl+P")) {
                print(ed);
                ui.close();
            }
            ui.separator();
            if item(ui, Art::Exit, tr("E&xit").replace('&', ""), "Alt+X") {
                if !ed.guarded(After::Close) {
                    *keep = false;
                }
                ui.close();
            }
        });
        ui.menu_button(tr("Edit"), |ui| {
            if item(ui, Art::Undo, tr("Undo"), &crate::keys::shown("Ctrl+Z")) {
                ed.undo(&ctx);
                ui.close();
            }
            ui.separator();
            let (a, b) = ed.selection(&ctx);
            let sel: String = ed.text.chars().skip(a).take(b - a).collect();
            let rw = ed.writable();
            if ui.add_enabled(rw && b > a, mi(Art::Cut, tr("Cu&t").replace('&', "")).shortcut_text(crate::keys::shown("Ctrl+X"))).clicked() {
                ctx.copy_text(sel.clone());
                ed.replace_range(a, b, "");
                ui.close();
            }
            if ui.add_enabled(b > a, mi(Art::Copy, tr("Copy")).shortcut_text(crate::keys::shown("Ctrl+C"))).clicked() {
                ctx.copy_text(sel);
                ui.close();
            }
            if ui.add_enabled(rw, mi(Art::Paste, tr("&Paste").replace('&', "")).shortcut_text(crate::keys::shown("Ctrl+V"))).clicked() {
                if let Some(t) = crate::clip::read_text() {
                    ed.replace_range(a, b, &t.replace("\r\n", "\n"));
                }
                ui.close();
            }
            ui.separator();
            if item(ui, Art::SelectAll, tr("Select &All").replace('&', ""), &crate::keys::shown("Ctrl+A")) {
                ed.pending_sel = Some((0, ed.text.chars().count()));
                ui.close();
            }
        });
        ui.menu_button(tr("Search"), |ui| {
            if item(ui, Art::Search, tr("Find..."), &crate::keys::shown("Ctrl+F")) {
                ed.sub = Sub::Find;
                ui.close();
            }
            if ui.add_enabled(!ed.find.is_empty(), mi(Art::FindNext, tr("Find &Next").replace('&', "")).shortcut_text("F3")).clicked() {
                ed.find_next(&ctx);
                ui.close();
            }
            if ui.add_enabled(ed.writable(), mi(Art::Replace, tr("Replace...")).shortcut_text(crate::keys::shown("Ctrl+R"))).clicked() {
                ed.sub = Sub::Replace;
                ui.close();
            }
            ui.separator();
            if item(ui, Art::Goto, tr("Go to Line..."), &crate::keys::shown("Ctrl+G")) {
                ed.sub = Sub::Goto(line_of(&ed.text, ed.cursor).to_string());
                ui.close();
            }
        });
        ui.menu_button(tr("Format"), |ui| {
            sub(ui, Art::Font, tr("Font Size"), |ui| {
                for s in [10.0f32, 11.0, 12.0, 13.0, 14.0, 16.0, 18.0, 20.0] {
                    if choice(ui, ed.font == s, format!("{s}")).clicked() {
                        ed.font = s;
                        ui.close();
                    }
                }
            });
            sub(ui, Art::Palette, tr("Background Color"), |ui| {
                pick_background(ui, ed);
            });
            if ui.checkbox(&mut ed.wrap, tr("Word Wrap")).clicked() {
                ui.close();
            }
        });
        ui.menu_button(tr("&View").replace('&', ""), |ui| {
            if ui.checkbox(&mut ed.on_top, tr("Always on Top")).clicked() {
                ui.close();
            }
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Tb {
    Save,
    Reload,
    Copy,
    Cut,
    Paste,
    Delete,
    SelectAll,
    Undo,
    Redo,
    Find,
    Replace,
    FindNext,
    Goto,
    Settings,
}

/// Symbol der Werkzeugleiste.
fn tb_icon(p: &egui::Painter, r: egui::Rect, t: Tb, on: bool) {
    if crate::style::modern() {
        let art = match t {
            Tb::Save => Art::Disk,
            Tb::Reload => Art::Refresh,
            Tb::Copy => Art::Copy,
            Tb::Cut => Art::Cut,
            Tb::Paste => Art::Paste,
            Tb::Delete => Art::Delete,
            Tb::SelectAll => Art::SelectAll,
            Tb::Undo => Art::Undo,
            Tb::Redo => Art::Redo,
            Tb::Find => Art::Search,
            Tb::Replace => Art::Replace,
            Tb::FindNext => Art::FindNext,
            Tb::Goto => Art::Goto,
            Tb::Settings => Art::Gear,
        };
        return crate::iconui::paint(p, egui::Rect::from_center_size(r.center(), vec2(16.0, 16.0)), art, on);
    }
    let pal = crate::style::pal();
    let c = r.center();
    let g = |x: Color32| if on { x } else { pal.weak };
    let blue = Color32::from_rgb(0x1e, 0x6f, 0xc8);
    let blue = g(blue);
    let dark = g(pal.text);
    let s = |w: f32, col: Color32| egui::Stroke::new(w, col);
    let sheet = |p: &egui::Painter, o: egui::Pos2| {
        let rr = egui::Rect::from_min_size(o, vec2(9.0, 11.0));
        p.rect(rr, 0.0, Color32::WHITE, s(1.0, dark), egui::StrokeKind::Inside);
    };
    match t {
        Tb::Save => {
            let rr = egui::Rect::from_center_size(c, vec2(13.0, 13.0));
            p.rect(rr, 1.0, blue, egui::Stroke::NONE, egui::StrokeKind::Inside);
            p.rect_filled(egui::Rect::from_min_size(rr.min + vec2(3.0, 1.0), vec2(7.0, 4.0)), 0.0, Color32::WHITE);
            p.rect_filled(egui::Rect::from_min_size(rr.min + vec2(3.0, 8.0), vec2(7.0, 4.0)), 0.0, g(Color32::from_gray(0xdd)));
        }
        Tb::Reload => {
            p.add(egui::Shape::Path(egui::epaint::PathShape::line((0..=18).map(|k| { let a = 0.6 + k as f32 * 0.28; c + vec2(a.cos() * 5.5, a.sin() * 5.5) }).collect(), s(2.0, g(Color32::from_rgb(0x2e, 0x9e, 0x3e))))));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(2.0, -8.5), c + vec2(6.5, -5.0), c + vec2(1.5, -2.5)], g(Color32::from_rgb(0x2e, 0x9e, 0x3e)), egui::Stroke::NONE));
        }
        Tb::Copy => {
            sheet(p, c + vec2(-7.0, -7.0));
            sheet(p, c + vec2(-2.0, -3.0));
        }
        Tb::Cut => {
            p.line_segment([c + vec2(-4.0, -7.0), c + vec2(3.0, 4.0)], s(1.6, dark));
            p.line_segment([c + vec2(4.0, -7.0), c + vec2(-3.0, 4.0)], s(1.6, dark));
            p.circle_stroke(c + vec2(-4.0, 5.5), 2.5, s(1.5, blue));
            p.circle_stroke(c + vec2(4.0, 5.5), 2.5, s(1.5, blue));
        }
        Tb::Paste => {
            let rr = egui::Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(11.0, 13.0));
            p.rect(rr, 1.0, g(Color32::from_rgb(0xc8, 0x8a, 0x3c)), egui::Stroke::NONE, egui::StrokeKind::Inside);
            sheet(p, c + vec2(-1.0, -2.0));
        }
        Tb::Delete => {
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s(2.2, dark));
            p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s(2.2, dark));
        }
        Tb::SelectAll => {
            let rr = egui::Rect::from_center_size(c, vec2(14.0, 14.0));
            p.rect(rr, 0.0, Color32::TRANSPARENT, s(1.5, blue), egui::StrokeKind::Inside);
            p.text(c, egui::Align2::CENTER_CENTER, "a", egui::FontId::proportional(12.0), blue);
        }
        Tb::Undo | Tb::Redo => {
            let dir = if t == Tb::Undo { -1.0 } else { 1.0 };
            p.add(egui::Shape::Path(egui::epaint::PathShape::line((0..=12).map(|k| { let a = std::f32::consts::PI * (1.0 - k as f32 / 12.0); c + vec2(-dir * a.cos() * 5.0, -a.sin() * 5.0 + 3.0) }).collect(), s(2.0, blue))));
            let tip = c + vec2(dir * 5.0, 3.0);
            p.add(egui::Shape::convex_polygon(vec![tip + vec2(-dir * 3.0, -1.0), tip + vec2(dir * 0.5, 4.0), tip + vec2(dir * 3.5, -1.0)], blue, egui::Stroke::NONE));
        }
        Tb::Find | Tb::FindNext => {
            p.circle_stroke(c + vec2(-2.0, -2.0), 4.5, s(1.8, dark));
            p.line_segment([c + vec2(1.5, 1.5), c + vec2(6.0, 6.0)], s(2.4, dark));
            if t == Tb::FindNext {
                p.add(egui::Shape::convex_polygon(vec![c + vec2(3.0, -7.0), c + vec2(7.5, -4.0), c + vec2(3.0, -1.0)], blue, egui::Stroke::NONE));
            }
        }
        Tb::Replace => {
            p.text(c + vec2(-3.0, -3.0), egui::Align2::CENTER_CENTER, "ab", egui::FontId::proportional(9.0), dark);
            p.text(c + vec2(3.0, 4.0), egui::Align2::CENTER_CENTER, "ac", egui::FontId::proportional(9.0), blue);
        }
        Tb::Goto => {
            for k in 0..3 {
                p.hline(c.x - 1.0..=c.x + 7.0, c.y - 4.0 + k as f32 * 4.0, s(1.5, dark));
            }
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-7.0, -3.0), c + vec2(-2.0, 0.0), c + vec2(-7.0, 3.0)], blue, egui::Stroke::NONE));
        }
        Tb::Settings => {
            let gold = g(Color32::from_rgb(0xf0, 0xb0, 0x20));
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::PI / 4.0;
                p.line_segment([c, c + vec2(a.cos() * 7.0, a.sin() * 7.0)], s(3.0, gold));
            }
            p.circle_filled(c, 5.0, gold);
            p.circle_filled(c, 2.2, Color32::WHITE);
        }
    }
}

fn tb_button(ui: &mut egui::Ui, t: Tb, tip: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), if on { egui::Sense::click() } else { egui::Sense::hover() });
    let pal = crate::style::pal();
    if on && resp.hovered() {
        ui.painter().rect(r, 2.0, pal.hover, egui::Stroke::new(1.0, pal.hover_border), egui::StrokeKind::Inside);
    }
    tb_icon(ui.painter(), r, t, on);
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    on && clicked
}

fn toolbar(ui: &mut egui::Ui, ed: &mut TextEditor) {
    let ctx = ui.ctx().clone();
    let (a, b) = ed.selection(&ctx);
    let has_sel = b > a;
    let rw = ed.writable();
    let sep = |ui: &mut egui::Ui| {
        let (r, _) = ui.allocate_exact_size(vec2(9.0, 24.0), egui::Sense::hover());
        ui.painter().vline(r.center().x, r.y_range().shrink(3.0), egui::Stroke::new(1.0, crate::style::pal().line));
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        ui.add_space(2.0);
        if tb_button(ui, Tb::Save, &tr("Save"), rw && ed.modified()) {
            ed.save(false);
        }
        if tb_button(ui, Tb::Reload, &tr("Reload"), ed.path.is_some()) {
            if let Some(p) = ed.path.clone() {
                ed.load(p);
            }
        }
        sep(ui);
        let sel: String = ed.text.chars().skip(a).take(b - a).collect();
        if tb_button(ui, Tb::Copy, &tr("Copy"), has_sel) {
            ctx.copy_text(sel.clone());
        }
        if tb_button(ui, Tb::Cut, &tr("Cu&t").replace('&', ""), rw && has_sel) {
            ctx.copy_text(sel);
            ed.replace_range(a, b, "");
        }
        if tb_button(ui, Tb::Paste, &tr("&Paste").replace('&', ""), rw) {
            if let Some(t) = crate::clip::read_text() {
                ed.replace_range(a, b, &t.replace("\r\n", "\n"));
            }
        }
        if tb_button(ui, Tb::Delete, &tr("Delete"), rw && has_sel) {
            ed.replace_range(a, b, "");
        }
        if tb_button(ui, Tb::SelectAll, &tr("Select &All").replace('&', ""), true) {
            ed.pending_sel = Some((0, ed.text.chars().count()));
        }
        sep(ui);
        if tb_button(ui, Tb::Undo, &tr("Undo"), rw) {
            ed.undo(&ctx);
        }
        if tb_button(ui, Tb::Redo, &tr("Redo"), rw) {
            ed.redo(&ctx);
        }
        sep(ui);
        if tb_button(ui, Tb::Find, &tr("Find..."), true) {
            ed.sub = Sub::Find;
        }
        if tb_button(ui, Tb::Replace, &tr("Replace..."), rw) {
            ed.sub = Sub::Replace;
        }
        if tb_button(ui, Tb::FindNext, &tr("Find &Next").replace('&', ""), !ed.find.is_empty()) {
            ed.find_next(&ctx);
        }
        if tb_button(ui, Tb::Goto, &tr("Go to Line..."), true) {
            ed.sub = Sub::Goto(line_of(&ed.text, ed.cursor).to_string());
        }
        sep(ui);
        ui.spacing_mut().button_padding = vec2(6.0, 3.0);
        let enc = ui.menu_button(format!("{}    ", tr("Encoding")), |ui| {
            if choice(ui, ed.utf8, "UTF-8").clicked() {
                ed.utf8 = true;
                ui.close();
            }
            if choice(ui, !ed.utf8, "ANSI (Windows-1252)").clicked() {
                ed.utf8 = false;
                ui.close();
            }
            ui.separator();
            if choice(ui, ed.crlf, "Windows (CRLF)").clicked() {
                ed.crlf = true;
                ui.close();
            }
            if choice(ui, !ed.crlf, "Unix (LF)").clicked() {
                ed.crlf = false;
                ui.close();
            }
        });
        crate::icons::dropdown(ui.painter(), enc.response.rect.right_center() - vec2(10.0, 0.0), true);
        let col = ui.menu_button(format!("{}    ", tr("Color")), |ui| {
            pick_background(ui, ed);
        });
        crate::icons::dropdown(ui.painter(), col.response.rect.right_center() - vec2(10.0, 0.0), true);
        if tb_button(ui, Tb::Settings, &trd("Preferences"), true) {
            ed.open_prefs = true;
        }
    });
}

/// Datei > Drucken: über den Windows-Editor (notepad /p).
fn print(ed: &mut TextEditor) {
    let p = std::env::temp_dir().join(format!("Fileject-Druck-{}.txt", std::process::id()));
    if std::fs::write(&p, encode(&ed.text, true, true)).is_ok() {
        let _ = std::process::Command::new("notepad.exe").arg("/p").arg(&p).spawn();
    }
}

fn sub_dialogs(ctx: &egui::Context, ed: &mut TextEditor, keep: &mut bool) {
    match &mut ed.sub {
        Sub::None => {}
        Sub::Find => {
            let mut open = true;
            let title = tr("Find");
            crate::style::dialog_window(&title).id(ed.id.with("find")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Search, &title, true, |ui| {
                    let mut f = crate::style::Form::new(ui, 395.0, 100.0);
                    f.label(8.0, 17.0, &tr("Find what:"));
                    let r = f.edit(83.0, 13.0, 210.0, &mut ed.find, true);
                    f.group(83.0, 43.0, 210.0, 48.0, &tr("Direction"));
                    if f.radio(95.0, 66.0, 90.0, &tr("Upwards"), !ed.down) {
                        ed.down = false;
                    }
                    if f.radio(190.0, 66.0, 90.0, &tr("Downwards"), ed.down) {
                        ed.down = true;
                    }
                    let enter = r.lost_focus() && f.ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (f.button_sized(305.0, 11.0, 80.0, 28.0, Art::FindNext, &tr("Find &Next").replace('&', ""), !ed.find.is_empty()) || enter) && !ed.find.is_empty() {
                        ed.find_next(ctx);
                    }
                    if f.button_sized(305.0, 49.0, 80.0, 28.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) {
                        open = false;
                    }
                });
                if c {
                    open = false;
                }
            });
            if !open {
                ed.sub = Sub::None;
            }
        }
        Sub::Replace => {
            let mut open = true;
            let title = tr("Replace");
            crate::style::dialog_window(&title).id(ed.id.with("replace")).resizable(false).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Replace, &title, true, |ui| {
                    let mut f = crate::style::Form::new(ui, 393.0, 150.0);
                    f.label(8.0, 17.0, &tr("Find what:"));
                    f.edit(83.0, 13.0, 210.0, &mut ed.find, true);
                    f.label(7.0, 51.0, &tr("Replace with:"));
                    f.edit(83.0, 47.0, 210.0, &mut ed.replace, true);
                    f.check(9.0, 121.0, 264.0, &tr("Case Sensitive"), &mut ed.case, true);
                    let on = !ed.find.is_empty();
                    if f.button_sized(305.0, 13.0, 80.0, 25.0, Art::FindNext, &tr("Find &Next").replace('&', ""), on) {
                        ed.down = true;
                        ed.find_next(ctx);
                    }
                    if f.button_sized(305.0, 47.0, 80.0, 25.0, Art::Replace, &tr("Replace"), on) {
                        let (a, b) = ed.selection(ctx);
                        let sel: String = ed.text.chars().skip(a).take(b - a).collect();
                        let same = if ed.case { sel == ed.find } else { sel.to_lowercase() == ed.find.to_lowercase() };
                        if same && b > a {
                            let rep = ed.replace.clone();
                            ed.replace_range(a, b, &rep);
                        }
                        ed.down = true;
                        ed.find_next(ctx);
                    }
                    if f.button_sized(305.0, 82.0, 80.0, 25.0, Art::Replace, &tr("Replace &All").replace('&', ""), on) {
                        let (t, n) = replace_all(&ed.text, &ed.find, &ed.replace, ed.case);
                        ed.text = t;
                        ed.message = format!("{} {n}", colon("Replaced"));
                    }
                    if f.button_sized(305.0, 117.0, 80.0, 25.0, Art::Exit, &tr("&Close").replace('&', ""), true) {
                        open = false;
                    }
                });
                if c {
                    open = false;
                }
            });
            if !open {
                ed.sub = Sub::None;
            }
        }
        Sub::Goto(line) => {
            let mut done = None;
            let title = tr("Go to Line");
            crate::style::modal(ed.id.with("goto")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
                let (_, c) = crate::style::dialog_body(ui, Art::Goto, &title, true, |ui| {
                    let mut f = crate::style::Form::new(ui, 260.0, 76.0);
                    f.label(8.0, 14.0, &tr("Line number:"));
                    let r = f.edit(110.0, 10.0, 140.0, line, true);
                    r.request_focus();
                    if f.button(98.0, 44.0, Art::Check, &tr("OK"), true) || f.ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = Some(true);
                    }
                    if f.button(178.0, 44.0, Art::Cancel, &tr("&Cancel").replace('&', ""), true) || f.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        done = Some(false);
                    }
                });
                if c {
                    done = Some(false);
                }
            });
            if let Some(ok) = done {
                if ok {
                    let n = line.trim().parse::<usize>().unwrap_or(1);
                    let p = pos_of_line(&ed.text, n);
                    ed.pending_sel = Some((p, p));
                }
                ed.sub = Sub::None;
            }
        }
        Sub::AskSave(a) => {
            let a = *a;
            let k = crate::style::task_dialog(ctx, "editor_ask_save", &tr("Text Editor"), crate::style::TaskIcon::Warning, &tr("Save changes?"), &[], &[tr("&Yes"), tr("&No"), tr("&Cancel")], 2);
            match k {
                Some(0) => {
                    ed.sub = Sub::None;
                    if ed.save(false) && !ed.after(a) {
                        *keep = false;
                    }
                }
                Some(1) => {
                    ed.sub = Sub::None;
                    ed.saved = ed.text.clone();
                    if !ed.after(a) {
                        *keep = false;
                    }
                }
                Some(_) => ed.sub = Sub::None,
                None => {}
            }
        }
    }
}

fn pick_background(ui: &mut egui::Ui, ed: &mut TextEditor) {
    let mut c = ed.colors().1;
    if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) {
        ed.bg = Some(c);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_stays_readable_on_any_background() {
        let mut e = TextEditor::new(None);
        for bg in [None, Some(Color32::BLACK), Some(Color32::WHITE), Some(Color32::from_gray(0x45))] {
            e.bg = bg;
            let (fg, bg) = e.colors();
            assert!(frameject::look::contrast(fg, bg) >= 4.5, "{fg:?} auf {bg:?}");
        }
        e.fg = Some(Color32::RED);
        assert_eq!(e.colors().0, Color32::RED, "selbst gewählt");
    }

    #[test]
    fn opens_twice_as_large_but_stays_inside_the_window() {
        assert_eq!(super::start_size(egui::vec2(1920.0, 1080.0)), egui::vec2(1168.0, 880.0));
        assert_eq!(super::start_size(egui::vec2(800.0, 600.0)), egui::vec2(760.0, 560.0));
    }

    use super::*;

    /// Messung: Bilder des Editors mit einer 7-MB-Datei (72.000 Zeilen), anfangs rund
    /// 850 ms je Bild; ein nacktes egui-Textfeld ohne Fenster braucht 4 ms, in jedem egui-Fenster
    /// oder jeder Area aber ebenfalls über 700 ms. Nur von Hand:
    /// cargo test --release editor_frame_time -- --ignored --nocapture
    #[test]
    #[ignore]
    fn editor_frame_time_with_a_big_file() {
        let line = "2026-11-16 22:10:00 INFO monitoring container check ok host=server-01 id=0123456789abcdef\n";
        let text = line.repeat(72_000);
        let ctx = egui::Context::default();
        let mut ed = TextEditor::with_prefs(None, EditorPrefs::default(), false, String::new());
        ed.text = text.clone();
        ed.saved = text;
        for k in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
            let t = std::time::Instant::now();
            let out = ctx.run_ui(input, |ui| {
                show(ui.ctx(), &mut ed);
            });
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            eprintln!("Bild {k}: {:?} ({} Meshes)", t.elapsed(), prims.len());
        }
    }

    #[test]
    fn big_files_are_indexed_by_line() {
        // a(0) \n(1) b(2) b(3) \r(4) \n(5) c(6), mit Umlaut für Zeichen gegen Bytes
        let t = "a\nbb\r\nä";
        let ix = BigIndex::new(t);
        assert_eq!(ix.lines(), 3);
        assert_eq!((ix.line_text(t, 0), ix.line_text(t, 1), ix.line_text(t, 2)), ("a", "bb", "ä"));
        assert_eq!((ix.line_of_char(0), ix.line_of_char(1), ix.line_of_char(2), ix.line_of_char(6)), (0, 0, 1, 2));
        assert_eq!(ix.char_range(0, 1), (0, 5), "Zeilen 1 und 2 ohne den Umbruch danach");
        assert_eq!(ix.char_range(2, 2), (6, 7), "letzte Zeile bis zum Ende, Umlaut als ein Zeichen");
        assert_eq!(BigIndex::new("").lines(), 1);
        assert_eq!(BigIndex::new("x\n").lines(), 2);
    }

    #[test]
    fn big_view_selection_feeds_copy_and_find() {
        let line = "Zeile mit Inhalt\n";
        let mut ed = TextEditor::viewer("v".into(), line.repeat(BIG_BYTES / line.len() + 10), EditorPrefs::default());
        assert!(ed.big_active(), "über der Schwelle");
        assert!(!ed.writable(), "Ansicht großer Dateien ist nur zum Ansehen");
        let ctx = egui::Context::default();
        ed.big_take_pending();
        ed.pending_sel = Some((17 * 3 + 6, 17 * 3 + 9));
        ed.big_take_pending();
        assert_eq!(ed.selection(&ctx), (57, 60), "Treffer der Suche, nicht die ganze Zeile");
        ed.big_click(5, false);
        ed.big_click(7, true);
        assert_eq!(ed.selection(&ctx), (17 * 5, 17 * 8 - 1), "Zeilen 6 bis 8 per Umschalt+Klick");
        ed.edit_big = true;
        assert!(!ed.big_active() && ed.writable() || ed.read_only, "Trotzdem bearbeiten");
    }

    #[test]
    fn replace_all_stays_fast_with_many_hits() {
        // vorher quadratisch: 125 KB mit 8.000 Treffern brauchten 13 s
        let text = "SITE WHO\n".repeat(30_000);
        let t = std::time::Instant::now();
        let (out, n) = replace_all(&text, "who", "STAT", false);
        assert_eq!(n, 30_000);
        assert_eq!(&out[..10], "SITE STAT\n");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(replace_all("aXa", "x", "yy", false), ("ayya".to_string(), 1));
        assert_eq!(replace_all("Größe größe", "GRÖSSE", "-", false).1, 0, "ß ist kein SS");
        assert_eq!(replace_all("Größe größe", "größe", "-", false), ("- -".to_string(), 2));
    }

    #[test]
    fn viewer_shows_text_under_its_own_title_unmodified() {
        let v = TextEditor::viewer("Verzeichnis von /".into(), "a\nb".into(), EditorPrefs::default());
        assert_eq!(v.window_title(), "Verzeichnis von /");
        assert_eq!(v.text, "a\nb");
        assert!(!v.modified());
        assert_eq!(v.save_name(), "Verzeichnis von -.txt", "kein / im Dateinamen");
        let e = TextEditor::new(None);
        assert_eq!(e.save_name(), "Neu.txt");
    }

    #[test]
    fn find_forward_backward_and_case() {
        let t = "Abc abc ABC";
        assert_eq!(find_in(t, "abc", 0, true, false), Some((0, 3)));
        assert_eq!(find_in(t, "abc", 1, true, false), Some((4, 7)));
        assert_eq!(find_in(t, "abc", 1, true, true), Some((4, 7)));
        assert_eq!(find_in(t, "ABC", 0, true, true), Some((8, 11)));
        assert_eq!(find_in(t, "abc", 8, false, false), Some((4, 7)), "rückwärts vor der Position");
        assert_eq!(find_in(t, "xyz", 0, true, false), None);
        assert_eq!(find_in("äöü äöü", "ÄÖÜ", 1, true, false), Some((4, 7)), "Zeichen, nicht Bytes");
    }

    #[test]
    fn replace_all_counts() {
        assert_eq!(replace_all("a-A-a", "a", "x", false), ("x-x-x".to_string(), 3));
        assert_eq!(replace_all("a-A-a", "a", "x", true), ("x-A-x".to_string(), 2));
        assert_eq!(replace_all("abc", "", "x", false), ("abc".to_string(), 0));
    }

    #[test]
    fn lines_and_positions() {
        let t = "eins\nzwei\ndrei";
        assert_eq!(line_of(t, 0), 1);
        assert_eq!(line_of(t, 5), 2);
        assert_eq!(line_of(t, 14), 3);
        assert_eq!(pos_of_line(t, 3), 10);
        assert_eq!(pos_of_line(t, 99), 14);
    }

    #[test]
    fn status_shows_line_column_and_char_code() {
        let t = "ab\ncd";
        assert_eq!(status_at(t, 0), (1, 1, Some(97)));
        assert_eq!(status_at(t, 4), (2, 2, Some(100)));
        assert_eq!(status_at(t, 2), (1, 3, None), "am Zeilenende kein Zeichen");
        assert_eq!(status_at(t, 5), (2, 3, None));
    }

    #[test]
    fn load_keeps_line_ends_and_encoding() {
        let d = decode(b"a\r\nb\r\n");
        assert_eq!((d.text.as_str(), d.crlf, d.utf8), ("a\nb\n", true, true));
        let d = decode(b"a\nb");
        assert!(!d.crlf);
        let d = decode(&[b'g', 0xfc, b'n']);
        assert_eq!((d.text.as_str(), d.utf8), ("gün", false), "kein gültiges UTF-8: Windows-1252");
        assert_eq!(encode("a\nü", true, true), "a\r\nü".as_bytes());
        assert_eq!(encode("ü", false, false), vec![0xfc]);
    }
}

//! Look: white panes, Windows-like light controls, Segoe UI when the system has it.

use crate::iconui::{bt, Art};
use egui::{Color32, Stroke};
use frameject::theme::{Choice, ThemeMode};
use std::sync::OnceLock;

pub static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Farben je Rolle, hell oder dunkel (Ansicht > Design).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Flächen: Dateilisten, Eingabefelder, Kopfzeilen der Listen
    pub surface: Color32,
    /// Hintergrund hinter den Flächen, Dialoge
    pub bg: Color32,
    /// Hintergrund der Einstellungsseiten
    pub page_bg: Color32,
    pub text: Color32,
    /// Spaltenköpfe
    pub head_text: Color32,
    pub weak: Color32,
    /// Hinweistexte auf den Einstellungsseiten
    pub note: Color32,
    /// Rahmen um Listen und Felder
    pub border: Color32,
    /// Trennlinien zwischen Bereichen
    pub split: Color32,
    /// feine Linien in Kopfzeilen und Leisten
    pub line: Color32,
    /// Spaltenlinien und Zeilenlinien in Listen
    pub grid: Color32,
    pub select: Color32,
    pub select_border: Color32,
    pub select_off: Color32,
    pub select_off_border: Color32,
    pub hover: Color32,
    pub hover_border: Color32,
    pub pressed: Color32,
    pub accent: Color32,
    /// Kopf der Seitenliste und der Algorithmen-Listen
    pub header: Color32,
    /// Abschnittsüberschriften der Einstellungen
    pub heading: Color32,
    pub danger: Color32,
    pub error_bg: Color32,
    pub active_text: Color32,
    pub status_active: Color32,
    pub status_off: Color32,
    pub progress: Color32,
    pub scroll_thumb: Color32,
    pub scroll_track: Color32,
    pub button: Color32,
    pub button_border: Color32,
    pub combo_border: Color32,
    pub combo_border_off: Color32,
    /// Knöpfe, Auswahlfelder: Ruhe, Überfahren, Gedrückt (Windows 11, neutral statt blau)
    pub control_hover: Color32,
    pub control_pressed: Color32,
    /// Menüs: Markierung beim Überfahren und Rahmen
    pub menu_hover: Color32,
    pub menu_border: Color32,
    /// Menüleiste, Werkzeugleiste, Pfadzeile, Spaltenköpfe
    pub chrome: Color32,
    /// Leiste hinter den Reitern (nur Modern)
    pub strip: Color32,
    /// Hintergrund von Menüs
    pub raised: Color32,
    /// Liniensymbole (nur Modern)
    pub icon: Color32,
}

/// Die bisherigen, Windows-hellen Farben.
pub const LIGHT: Palette = Palette {
    surface: Color32::WHITE,
    bg: Color32::from_gray(0xf3),
    page_bg: Color32::from_rgb(0xfb, 0xfb, 0xfb),
    text: Color32::BLACK,
    head_text: Color32::from_gray(0x1e),
    weak: Color32::from_gray(0x80),
    note: Color32::from_gray(0x55),
    border: Color32::from_gray(0xab),
    split: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    line: Color32::from_gray(0xdd),
    grid: Color32::from_rgb(0xee, 0xf5, 0xfe),
    select: Color32::from_rgb(0xcc, 0xe8, 0xff),
    select_border: Color32::from_rgb(0x99, 0xd1, 0xff),
    select_off: Color32::from_rgb(0xd9, 0xd9, 0xd9),
    select_off_border: Color32::from_gray(0xc2),
    hover: Color32::from_rgb(0xe5, 0xf1, 0xfb),
    hover_border: Color32::from_rgb(0xcc, 0xe4, 0xf7),
    pressed: Color32::from_rgb(0xcc, 0xe4, 0xf7),
    accent: Color32::from_rgb(0x00, 0x78, 0xd7),
    header: Color32::from_rgb(0xdd, 0xe9, 0xf6),
    heading: Color32::from_rgb(0x15, 0x2a, 0x8c),
    danger: Color32::from_rgb(0xc0, 0x00, 0x00),
    error_bg: Color32::from_rgb(0xff, 0xf1, 0xf0),
    active_text: Color32::from_rgb(0x00, 0x50, 0xb0),
    status_active: Color32::from_rgb(0xc9, 0xec, 0x52),
    status_off: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    progress: Color32::from_rgb(0xbc, 0xe6, 0x8c),
    scroll_thumb: Color32::from_gray(0xc0),
    scroll_track: Color32::from_gray(0xf0),
    button: Color32::from_gray(0xfd),
    button_border: Color32::from_gray(0xd0),
    combo_border: Color32::from_gray(0xd0),
    combo_border_off: Color32::from_gray(0xe0),
    control_hover: Color32::from_gray(0xf3),
    control_pressed: Color32::from_gray(0xea),
    menu_hover: Color32::from_gray(0xf0),
    menu_border: Color32::from_gray(0xe0),
    chrome: Color32::WHITE,
    strip: Color32::from_rgb(0xdd, 0xe9, 0xf6),
    raised: Color32::WHITE,
    icon: Color32::from_gray(0x40),
};

/// Dunkel, fein abgestuft.
pub const DARK: Palette = Palette {
    surface: Color32::from_rgb(0x2a, 0x2c, 0x30),
    bg: Color32::from_rgb(0x1e, 0x1f, 0x22),
    page_bg: Color32::from_rgb(0x25, 0x27, 0x2a),
    text: Color32::from_rgb(0xe5, 0xe7, 0xeb),
    head_text: Color32::from_rgb(0xd1, 0xd5, 0xdb),
    weak: Color32::from_rgb(0x9c, 0xa3, 0xaf),
    note: Color32::from_rgb(0xa8, 0xae, 0xb8),
    border: Color32::from_rgb(0x4a, 0x4e, 0x55),
    split: Color32::from_rgb(0x4a, 0x4e, 0x55),
    line: Color32::from_rgb(0x3c, 0x3f, 0x45),
    grid: Color32::from_rgb(0x33, 0x36, 0x3b),
    select: Color32::from_rgb(0x1f, 0x3b, 0x73),
    select_border: Color32::from_rgb(0x4f, 0x8c, 0xff),
    select_off: Color32::from_rgb(0x3a, 0x3d, 0x42),
    select_off_border: Color32::from_rgb(0x55, 0x59, 0x60),
    hover: Color32::from_rgb(0x26, 0x33, 0x4a),
    hover_border: Color32::from_rgb(0x3a, 0x5a, 0x8a),
    pressed: Color32::from_rgb(0x1f, 0x3b, 0x73),
    accent: Color32::from_rgb(0x4f, 0x8c, 0xff),
    header: Color32::from_rgb(0x26, 0x33, 0x4a),
    heading: Color32::from_rgb(0x8a, 0xb4, 0xff),
    danger: Color32::from_rgb(0xf8, 0x71, 0x71),
    error_bg: Color32::from_rgb(0x4a, 0x24, 0x24),
    active_text: Color32::from_rgb(0x7a, 0xb4, 0xff),
    status_active: Color32::from_rgb(0x4d, 0x6e, 0x12),
    status_off: Color32::from_rgb(0x2a, 0x2c, 0x30),
    progress: Color32::from_rgb(0x3e, 0x6b, 0x24),
    scroll_thumb: Color32::from_rgb(0x55, 0x59, 0x60),
    scroll_track: Color32::from_rgb(0x25, 0x27, 0x2a),
    button: Color32::from_rgb(0x36, 0x39, 0x3f),
    button_border: Color32::from_rgb(0x5a, 0x5e, 0x66),
    combo_border: Color32::from_rgb(0x5a, 0x5e, 0x66),
    combo_border_off: Color32::from_rgb(0x44, 0x47, 0x4d),
    control_hover: Color32::from_rgb(0x3e, 0x41, 0x47),
    control_pressed: Color32::from_rgb(0x30, 0x33, 0x38),
    menu_hover: Color32::from_rgb(0x3a, 0x3d, 0x42),
    menu_border: Color32::from_rgb(0x44, 0x47, 0x4d),
    chrome: Color32::from_rgb(0x2a, 0x2c, 0x30),
    strip: Color32::from_rgb(0x26, 0x33, 0x4a),
    raised: Color32::from_rgb(0x2a, 0x2c, 0x30),
    icon: Color32::from_rgb(0xd1, 0xd5, 0xdb),
};

/// Rollen des Programms aus den Farben eines Themes von Frameject.
const fn from_tokens(t: &frameject::look::Tokens) -> Palette {
    Palette {
        surface: t.surface,
        bg: t.chrome,
        page_bg: t.chrome,
        text: t.text,
        head_text: t.icon,
        weak: t.weak,
        note: t.weak,
        border: t.border,
        split: t.split,
        line: t.line,
        grid: t.grid,
        select: t.select,
        select_border: t.select,
        select_off: t.select_off,
        select_off_border: t.select_off,
        hover: t.hover,
        hover_border: t.control_hover,
        pressed: t.control_pressed,
        accent: t.accent,
        header: t.strip,
        heading: t.text,
        danger: t.danger,
        error_bg: t.error_bg,
        active_text: t.link,
        status_active: t.chrome,
        status_off: t.chrome,
        progress: t.progress,
        scroll_thumb: t.scroll_thumb,
        scroll_track: t.scroll_track,
        button: t.button,
        button_border: t.button_border,
        combo_border: t.border,
        combo_border_off: t.line,
        control_hover: t.control_hover,
        control_pressed: t.control_pressed,
        menu_hover: t.control_hover,
        menu_border: t.menu_border,
        chrome: t.chrome,
        strip: t.strip,
        raised: t.raised,
        icon: t.icon,
    }
}

fn palettes() -> &'static [Palette] {
    static P: OnceLock<Vec<Palette>> = OnceLock::new();
    P.get_or_init(|| frameject::look::THEMES.iter().map(|t| from_tokens(&t.tokens)).collect())
}

static DARK_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn is_dark() -> bool {
    DARK_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Platz des Themes in `frameject::look::THEMES`, NO_THEME ist das klassische Aussehen.
static THEME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(NO_THEME);
const NO_THEME: usize = usize::MAX;

fn theme_index() -> Option<usize> {
    let i = THEME.load(std::sync::atomic::Ordering::Relaxed);
    (i < frameject::look::THEMES.len()).then_some(i)
}

/// Läuft ein Theme und nicht das klassische Aussehen?
pub fn modern() -> bool {
    theme_index().is_some()
}

/// Farben für die Bausteine aus `frameject::look`.
pub fn tokens() -> &'static frameject::look::Tokens {
    match theme_index() {
        Some(i) => &frameject::look::THEMES[i].tokens,
        None if is_dark() => &frameject::look::DARK,
        None => &frameject::look::LIGHT,
    }
}

/// Helle bzw. dunkle Palette des klassischen Aussehens, mit einem Theme dessen Farben.
pub fn light() -> &'static Palette {
    theme_index().map_or(&LIGHT, |i| &palettes()[i])
}

pub fn dark() -> &'static Palette {
    theme_index().map_or(&DARK, |i| &palettes()[i])
}

/// Die Palette des eingestellten Aussehens.
pub fn pal() -> &'static Palette {
    if is_dark() { dark() } else { light() }
}

/// Grund einer Leiste, je nach Wahl mit sanftem Verlauf.
pub fn bar(p: &egui::Painter, r: egui::Rect, fill: Color32) {
    p.add(frameject::theme::bar(r, fill, &frameject::theme::current(p.ctx())));
}

/// Aussehen aus den Einstellungen. Früher stand hell oder dunkel als Zahl in main/Dark.
pub fn load_choice(ini: &crate::data::Ini) -> Choice {
    let mode = match ini.get("main", "Mode") {
        Some(m) => ThemeMode::from_setting(m),
        None if ini.get_num("main", "Dark", 0) == 1 => ThemeMode::Dark,
        None => ThemeMode::Light,
    };
    Choice::new(mode, ini.get_or("main", "Look", ""), ini.get_num("main", "Gloss", 1) == 1)
}

pub fn store_choice(ini: &mut crate::data::Ini, c: &Choice) {
    ini.set("main", "Mode", c.mode.setting());
    ini.set("main", "Look", c.look_setting());
    ini.set("main", "Gloss", if c.gloss { "1" } else { "0" });
}

/// Eine Farbe aus Einstellungen > Farben: im Dunkelmodus gilt der gespeicherte Wert nur,
/// wenn er vom hellen Standard abweicht (also selbst gewählt ist), sonst das dunkle
/// Gegenstück.
pub fn user_color(stored: Option<Color32>, light_default: Color32, dark_default: Color32, dark: bool) -> Color32 {
    match stored {
        Some(c) if c != light_default => c,
        _ if dark => dark_default,
        _ => light_default,
    }
}

/// Selbst gewählte Farbe, sonst None. Einstellungen > OK speichert jede Farbe, auch die nie
/// geänderten; was dem Standard der Seite entspricht, zählt darum nur, wenn es mit `#` als bewusst
/// gewählt gespeichert ist (siehe [`color_value`]).
pub fn own_color(raw: Option<&str>, page_default: Color32) -> Option<Color32> {
    let raw = raw?;
    crate::prefs::color_of(raw).filter(|c| raw.starts_with('#') || *c != page_default)
}

/// Gewählte Farbe zum Speichern. `#` nur, wo der Standard der Seite gerade nicht gilt: so geht
/// etwa Weiß in einem dunklen Theme nicht als "nie geändert" verloren.
pub fn color_value(c: Color32, page_default: Color32, shown_default: Color32) -> String {
    let mark = if c == page_default && shown_default != page_default { "#" } else { "" };
    format!("{mark}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// Wie `user_color`, dazu der Standard der Farben-Seite: Hell gilt jede gespeicherte Farbe,
/// dunkel nur eine, die weder dem Code- noch dem Seiten-Standard entspricht.
pub fn theme_color(stored: Option<Color32>, page_default: Option<Color32>, light: Color32, dark_default: Color32, dark: bool) -> Color32 {
    if !dark {
        return stored.unwrap_or(light);
    }
    user_color(stored.filter(|c| Some(*c) != page_default), light, dark_default, true)
}

/// Was ein Theme für einen Eintrag der Seiten Farben, Graph und Editor nimmt, solange dort nichts
/// selbst gewählt ist. None, wo die Standards der Seite gelten, also bei "Classic".
pub fn theme_default(key: &str) -> Option<Color32> {
    // Der Editor folgt auch dem dunklen Classic
    if !modern() && !(is_dark() && key.starts_with("edit/")) {
        return None;
    }
    color_in(pal(), is_dark(), key)
}

fn color_in(p: &Palette, dark: bool, key: &str) -> Option<Color32> {
    let rgb = |light: u32, night: u32| {
        let [_, r, g, b] = (if dark { night } else { light }).to_be_bytes();
        frameject::look::readable(Color32::from_rgb(r, g, b), p.surface)
    };
    Some(match key {
        "color/ListText" | "color/Command" | "edit/Fg" | "Graph/C2" => p.text,
        "color/ListBg" | "color/LogBg" | "edit/Bg" | "Graph/C5" => p.surface,
        "color/ListBgOff" => if dark { p.page_bg } else { p.surface },
        "color/InfoActive" => p.status_active,
        "color/InfoNormal" => p.status_off,
        "color/ProgOld" | "color/ProgNew" => p.progress,
        "color/Reply" => rgb(0x0000ff, 0x7ab4ff),
        "color/Reply2" => rgb(0x008000, 0x6cd06c),
        "color/Error" => rgb(0xff0000, 0xf87171),
        "color/Marked" => rgb(0xff0000, 0xff6b6b),
        "color/Info" | "color/QDone" => rgb(0x800000, 0xe8a07a),
        "color/Url" => rgb(0xf06a2a, 0xf5a060),
        "filter/SkipColor" => rgb(0x808080, 0x909090),
        "Graph/C1" => p.accent,
        "Graph/C3" => p.weak,
        "Graph/C4" => p.border,
        "Graph/C6" => p.chrome,
        _ => return None,
    })
}

/// `text` in der Mitte mit "…" kürzen, bis es in `max_w` passt; das Ende (Dateiname) hat Vorrang.
pub fn elide_middle(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let name_start = chars.iter().rposition(|c| *c == '\\' || *c == '/').unwrap_or(0);
    let build = |head: usize, tail: usize| -> String {
        let mut s: String = chars[..head].iter().collect();
        s.push('…');
        s.extend(&chars[tail..]);
        s
    };
    // passt nicht einmal "…" plus Dateiname: nur das Ende, so viel wie geht
    let mut tail = name_start;
    while tail < chars.len() && measure(&build(0, tail)) > max_w {
        tail += 1;
    }
    let mut head = 0;
    if tail == name_start {
        while head < tail && measure(&build(head + 1, tail)) <= max_w {
            head += 1;
        }
    }
    build(head, tail)
}

/// Schrift und Aussehen beim Start; liefert, ob Windows seine Schrift Segoe UI hat.
pub fn setup(ctx: &egui::Context, font: usize, choice: &Choice) -> bool {
    let _ = CTX.set(ctx.clone());
    apply_fonts(ctx, font);
    apply_theme(ctx, choice);
    std::path::Path::new(&std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join(r"Fonts\segoeui.ttf").exists()
}

/// Schrift und Zeilenhöhe von Dateilisten, Warteschlange und Statusfenster.
pub const LIST_FONT: f32 = 11.0;
pub const LIST_ROW: f32 = 18.0;

/// Schriften zur Wahl (Ansicht > Schriftart), gespeichert als Nummer in main/UiFont.
pub use frameject::fonts::UI_FONTS;

/// Schrift des ganzen Programms setzen, `choice` ist der Platz in [`UI_FONTS`].
pub fn apply_fonts(ctx: &egui::Context, choice: usize) {
    frameject::fonts::install(ctx, UI_FONTS.get(choice).unwrap_or(&UI_FONTS[0]));
}

/// Schriftgröße der Oberfläche, wie Frameject sie den anderen Programmen gibt.
pub const TEXT: f32 = 12.5;

/// Setzt das Aussehen für das Gerüst und alle Widgets; die selbst gezeichneten Teile holen ihre
/// Farben über `pal()`.
pub fn apply_theme(ctx: &egui::Context, choice: &Choice) {
    let fp = choice.palette();
    let dark = fp.dark;
    DARK_MODE.store(dark, std::sync::atomic::Ordering::Relaxed);
    let index = fp.look.and_then(|t| frameject::look::THEMES.iter().position(|o| o.id == t.id));
    THEME.store(index.unwrap_or(NO_THEME), std::sync::atomic::Ordering::Relaxed);
    let p = pal();
    let own = match fp.look {
        Some(_) => fp,
        None => frameject::theme::Palette { menubar: p.chrome, panel: p.bg, bg: p.bg, text: p.text, text_weak: p.weak, ..fp },
    };
    frameject::theme::apply(ctx, &own, choice.mode);
    // Eingabefelder wie bisher, ihre Rahmen kommen aus `field_frame`
    ctx.replace_widget_theme::<egui::widget_style::TextEditStyle>(egui::theme::DefaultStyle);
    let mut style = egui::Style::default();
    style.visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let v = &mut style.visuals;
    v.panel_fill = p.chrome;
    v.window_fill = p.bg;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = if dark { p.grid } else { Color32::from_gray(0xf7) };
    v.text_edit_bg_color = Some(p.surface);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.select;
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_fill = p.bg;
    v.widgets.noninteractive.weak_bg_fill = p.bg;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.split);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.weak_bg_fill = p.button;
    v.widgets.inactive.bg_fill = p.surface;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.button_border);
    // Windows 11: Überfahren und Drücken neutral grau, nicht blau; Rand bleibt hell.
    v.widgets.hovered.weak_bg_fill = p.control_hover;
    v.widgets.hovered.bg_fill = p.control_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.button_border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.weak_bg_fill = p.control_pressed;
    v.widgets.active.bg_fill = p.control_pressed;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.button_border);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.open.weak_bg_fill = p.control_pressed;
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.button_border);
    v.widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    // Dezent gerundet, etwas weniger als Windows 11 (Wunsch): siehe RADIUS_*.
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
        w.expansion = 0.0;
    }
    // Fokus in Feldern: Akzentfarbe statt schwarzem Rand
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_corner_radius = egui::CornerRadius::same(RADIUS_WINDOW);
    v.menu_corner_radius = egui::CornerRadius::same(RADIUS_WINDOW);
    v.window_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 45 }) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if dark { 100 } else { 38 }) };
    v.window_stroke = Stroke::new(1.0, p.menu_border);
    if modern() {
        frameject::look::apply(&mut style, tokens());
    }
    // Abstände bleiben egui-Standard, daran ist das Layout ausgerichtet. Schrift wie in den anderen Programmen,
    // egui selbst nähme 13
    for t in [egui::TextStyle::Body, egui::TextStyle::Button] {
        style.text_styles.insert(t, egui::FontId::proportional(TEXT));
    }
    // Beide egui-Themes bekommen denselben Stil; sonst schaltet egui je nach Windows-
    // Einstellung um und malt mit egui's Standardstil (runde Ecken, andere Farben).
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub use frameject::look::{RADIUS_CONTROL, RADIUS_WINDOW};

/// Menüs wie in Windows 11: weiß, Zeilen mit Luft, Markierung hellgrau und gerundet,
/// eingerückt vom Rand, helle Trenner. Für Menüleiste, Kontext- und Untermenüs.
pub fn fluent_menu_style(style: &mut egui::Style) {
    let p = pal();
    egui::containers::menu::menu_style(style);
    // Mit einem Theme stehen Symbol und Schrift da, wo das Gerüst sie in seinen Untermenüs hat
    style.spacing.button_padding = if modern() { egui::vec2(4.0, 2.0) } else { egui::vec2(12.0, 3.0) };
    style.spacing.interact_size.y = if modern() { 22.0 } else { 24.0 };
    style.spacing.menu_margin = egui::Margin::same(if modern() { 2 } else { 4 });
    style.spacing.item_spacing.y = 1.0;
    let v = &mut style.visuals;
    v.window_fill = p.raised;
    v.window_stroke = Stroke::new(1.0, p.menu_border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    for w in [&mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.weak_bg_fill = p.menu_hover;
        w.bg_fill = p.menu_hover;
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    }
}

/// Höhe der Dialog-Kopfleiste, gleich der Windows-Titelleiste bei 100 % Skalierung.
pub const CAPTION_H: f32 = 30.0;
/// Innenrand unter der Kopfleiste, wie egui ihn sonst um den Fensterinhalt legt.
pub const DIALOG_MARGIN: i8 = 6;

/// Rahmen für alle Dialoge: ohne Innenrand, die Kopfleiste reicht bis an die Kante.
pub fn dialog_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(pal().bg)
        .corner_radius(RADIUS_WINDOW)
        .stroke(Stroke::new(1.0, pal().menu_border))
        .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if is_dark() { 110 } else { 45 }) })
}

/// Blockierender Dialog (Rückfragen, Eingaben, Übersprung-Liste) ohne abgedunkelten Hintergrund,
/// wie die übrigen Fenster und wie unter Windows.
pub fn modal(id: egui::Id) -> egui::Modal {
    egui::Modal::new(id).backdrop_color(Color32::TRANSPARENT)
}

/// Fenster mit der einheitlichen Kopfleiste. Der Inhalt kommt über [`dialog_body`].
pub fn dialog_window(title: &str) -> egui::Window<'static> {
    let mut w = egui::Window::new(title.to_string()).title_bar(false).collapsible(false).frame(dialog_frame());
    // Wie Windows-Dialoge: beim ersten Öffnen mittig über dem Hauptfenster.
    if let Some(ctx) = CTX.get() {
        w = w.pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center());
    }
    w
}

/// Inhaltsgröße für `fixed_size`, wenn `body` die Größe des eigentlichen Inhalts ist.
pub fn dialog_size(body: egui::Vec2) -> egui::Vec2 {
    body + egui::vec2(2.0 * DIALOG_MARGIN as f32, CAPTION_H + 2.0 * DIALOG_MARGIN as f32)
}

/// Kopfleiste plus Inhalt. Gibt `true` zurück, wenn das X geklickt wurde.
pub fn dialog_body<R>(ui: &mut egui::Ui, art: Art, title: &str, closable: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> (R, bool) {
    let top = ui.cursor().min;
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(CAPTION_H);
    // Wie unter Windows: verschieben nur an der Kopfleiste. Diese Fläche nimmt jedes Ziehen
    // unter der Kopfleiste an sich, bevor der Inhalt kommt; sonst ging das Ziehen beim Klick
    // auf einen Knopf mit leicht wackelnder Maus an das Fenster, und es rückte ein Stück.
    // Was selbst gezogen wird (Listen, Rollbalken, Felder), liegt darüber und behält es.
    let body = ui.available_rect_before_wrap();
    let _ = ui.interact(body, ui.id().with("dlg_no_move"), egui::Sense::drag());
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::same(DIALOG_MARGIN))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = ctx_item_spacing(ui);
            add(ui)
        })
        .inner;
    let w = ui.min_rect().width();
    let bar = egui::Rect::from_min_size(top, egui::vec2(w, CAPTION_H));
    let look = frameject::theme::current(ui.ctx());
    let (bg, fg) = frameject::dialog::caption_colors(&look);
    let p = ui.painter();
    p.add(frameject::theme::bar_rounded(bar, RADIUS_WINDOW, bg, &look));
    // Mit Theme trägt jedes Fenster sein eigenes Symbol, "Classic" das Programmsymbol
    let mut tx = 10.0;
    let at = egui::Rect::from_center_size(bar.left_center() + egui::vec2(18.0, 0.0), egui::vec2(16.0, 16.0));
    if modern() {
        crate::iconui::paint(p, at, art, true);
        tx = 32.0;
    } else if let Some(t) = app_icon(ui.ctx()) {
        p.image(t.id(), at, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        tx = 32.0;
    }
    p.text(bar.left_center() + egui::vec2(tx, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(12.0), fg);
    let mut close = false;
    if closable {
        let xr = egui::Rect::from_min_max(egui::pos2(bar.max.x - 46.0, bar.min.y), bar.max);
        let resp = ui.interact(xr, ui.id().with("dlg_close"), egui::Sense::click());
        let fgx = if resp.hovered() {
            // Oben rechts so rund wie die Fensterecke, sonst stünde das Rot eckig heraus
            ui.painter().rect_filled(xr, egui::CornerRadius { nw: 0, ne: RADIUS_WINDOW, sw: 0, se: 0 }, Color32::from_rgb(0xc4, 0x2b, 0x1c));
            Color32::WHITE
        } else {
            fg
        };
        let c = xr.center();
        let s = Stroke::new(1.0, fgx);
        ui.painter().line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(5.0, 5.0)], s);
        ui.painter().line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, -5.0)], s);
        close = resp.clicked();
        let name = crate::i18n::tr("Close");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
    }
    (r, close)
}

/// Symbol links im Aufgabendialog.
#[derive(Clone, Copy, PartialEq)]
pub enum TaskIcon {
    Question,
    Info,
    Warning,
}

impl TaskIcon {
    fn art(self) -> Art {
        match self {
            TaskIcon::Question => Art::Help,
            TaskIcon::Info => Art::Info,
            TaskIcon::Warning => Art::Warning,
        }
    }
}

pub fn task_icon(p: &egui::Painter, r: egui::Rect, icon: TaskIcon) {
    if modern() {
        return crate::iconui::paint(p, r, icon.art(), true);
    }
    let c = r.center();
    let font = egui::FontId::proportional(r.height() * 0.62);
    match icon {
        TaskIcon::Question | TaskIcon::Info => {
            p.circle_filled(c, r.width() / 2.0, Color32::from_rgb(0x00, 0x67, 0xc0));
            let g = if icon == TaskIcon::Question { "?" } else { "i" };
            p.text(c + egui::vec2(0.0, 0.5), egui::Align2::CENTER_CENTER, g, font, Color32::WHITE);
        }
        TaskIcon::Warning => {
            let pts = vec![egui::pos2(c.x, r.top() + 2.0), egui::pos2(r.right(), r.bottom() - 2.0), egui::pos2(r.left(), r.bottom() - 2.0)];
            p.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(0xff, 0xc8, 0x3d), Stroke::new(1.0, Color32::from_rgb(0xc8, 0x8a, 0x00))));
            p.text(c + egui::vec2(0.0, 3.0), egui::Align2::CENTER_CENTER, "!", font, Color32::BLACK);
        }
    }
}

/// Innenteil eines Dialogs wie unter Windows: weißer Inhalt, darunter eine graue Leiste mit
/// den Knöpfen rechtsbündig (in `buttons` von rechts nach links hinzufügen). Gehört in
/// [`dialog_body`]; beide Flächen reichen bis an den Rand.
pub fn task_layout(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    let m = DIALOG_MARGIN as f32;
    let bg = ui.painter().add(egui::Shape::Noop);
    let top = ui.cursor().min.y - m;
    ui.add_space(12.0);
    content(ui);
    ui.add_space(18.0);
    let split = ui.cursor().min.y;
    ui.add_space(11.0);
    // feste Höhe: in einem frei wachsenden Fenster nähme das Layout sonst alle Höhe
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(6.0);
        buttons(ui);
    });
    ui.add_space(5.0);
    let full = ui.min_rect();
    let (l, r, b) = (full.left() - m, full.right() + m, full.bottom() + m);
    let rad = RADIUS_WINDOW;
    ui.painter().set(bg, egui::Shape::Vec(vec![
        egui::Shape::rect_filled(egui::Rect::from_min_max(egui::pos2(l, top), egui::pos2(r, split)), 0.0, pal().surface),
        egui::Shape::rect_filled(egui::Rect::from_min_max(egui::pos2(l, split), egui::pos2(r, b)), egui::CornerRadius { nw: 0, ne: 0, sw: rad, se: rad }, pal().bg),
        egui::Shape::line_segment([egui::pos2(l, split), egui::pos2(r, split)], Stroke::new(1.0, pal().line)),
    ]));
}

/// Rückfrage wie ein Windows-Aufgabendialog: weißer Inhalt mit Symbol, blaue Hauptzeile,
/// Details darunter, graue Leiste mit rechtsbündigen Knöpfen. Liefert den geklickten Knopf;
/// Enter wählt den ersten, Escape und das X wählen `cancel`.
pub fn task_dialog(ctx: &egui::Context, id: &str, title: &str, icon: TaskIcon, main: &str, details: &[String], buttons: &[String], cancel: usize) -> Option<usize> {
    let mut result = None;
    modal(egui::Id::new(id)).frame(dialog_frame()).show(ctx, |ui| {
        let (_, x) = dialog_body(ui, icon.art(), title, true, |ui| {
            ui.set_width(410.0);
            task_layout(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                task_icon(ui.painter(), r, icon);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add_space(5.0);
                    ui.add(egui::Label::new(egui::RichText::new(main).size(15.0).color(pal().heading)).wrap());
                    if !details.is_empty() {
                        ui.add_space(8.0);
                        for d in details {
                            ui.add(egui::Label::new(d.as_str()).wrap());
                        }
                    }
                });
            });
            }, |ui| {
                for (k, b) in buttons.iter().enumerate().rev() {
                    let art = if k == cancel { Art::Cancel } else if k == 0 { Art::Check } else { Art::Delete };
                    if ui.add_sized(egui::vec2(88.0, 24.0), bt(art, b)).clicked() {
                        result = Some(k);
                    }
                }
            });
        });
        if result.is_none() {
            if x || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                result = Some(cancel);
            } else if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                result = Some(0);
            }
        }
    });
    result
}

fn ctx_item_spacing(ui: &egui::Ui) -> egui::Vec2 {
    ui.ctx().global_style().spacing.item_spacing
}

/// Windows-like edit box: white, thin grey border.
/// Programmsymbol als Textur (für die Titelleisten der Dialoge).
pub fn app_icon(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    static T: OnceLock<Option<egui::TextureHandle>> = OnceLock::new();
    T.get_or_init(|| {
        let img = image::load_from_memory_with_format(include_bytes!("../assets/fileject.png"), image::ImageFormat::Png).ok()?;
        let img = img.resize(32, 32, image::imageops::FilterType::Triangle).into_rgba8();
        let (w, h) = img.dimensions();
        let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        Some(ctx.load_texture("app_icon", ci, egui::TextureOptions::LINEAR))
    })
    .clone()
}

/// Dialoginhalt nach festen Koordinaten (Ursprung oben links).
pub struct Form<'a> {
    pub ui: &'a mut egui::Ui,
    pub o: egui::Pos2,
}

/// Grundbreite der Knöpfe.
pub const BTN: (f32, f32) = (72.0, 25.0);

impl<'a> Form<'a> {
    /// Platz für einen Client-Bereich von `w` × `h` reservieren.
    pub fn new(ui: &'a mut egui::Ui, w: f32, h: f32) -> Form<'a> {
        let m = DIALOG_MARGIN as f32;
        let (r, _) = ui.allocate_exact_size(egui::vec2(w - 2.0 * m, h - 2.0 * m), egui::Sense::hover());
        Form { o: r.min - egui::vec2(m, m), ui }
    }

    /// Element linksbündig und ohne Zeilenumbruch in `r` setzen (ui.put würde zentrieren).
    pub fn place<R>(&mut self, r: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let mut c = self.ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        c.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        c.spacing_mut().button_padding.x = 4.0;
        add(&mut c)
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(self.o + egui::vec2(x, y), egui::vec2(w, h))
    }

    /// Unterbereich (Gruppenrahmen): Koordinaten danach relativ zu (x, y).
    pub fn at(&mut self, x: f32, y: f32) -> Form<'_> {
        Form { o: self.o + egui::vec2(x, y), ui: &mut *self.ui }
    }

    pub fn label(&mut self, x: f32, y: f32, text: &str) {
        self.label_on(x, y, text, true);
    }

    pub fn label_on(&mut self, x: f32, y: f32, text: &str, enabled: bool) {
        let c = if enabled { pal().text } else { pal().weak };
        self.ui.painter().text(self.o + egui::vec2(x, y), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(12.0), c);
    }

    /// Mehrzeiliger Text mit Umbruch bei `w` (TLabel mit WordWrap).
    pub fn note(&mut self, x: f32, y: f32, w: f32, text: &str) {
        let g = self.ui.painter().layout(text.to_string(), egui::FontId::proportional(12.0), pal().text, w);
        self.ui.painter().galley(self.o + egui::vec2(x, y), g, pal().text);
    }

    pub fn button(&mut self, x: f32, y: f32, art: Art, text: &str, enabled: bool) -> bool {
        self.button_sized(x, y, BTN.0, BTN.1, art, text, enabled)
    }

    pub fn button_sized(&mut self, x: f32, y: f32, w: f32, h: f32, art: Art, text: &str, enabled: bool) -> bool {
        let (mut x, mut w) = (x, w);
        // Mit Symbol reicht die Grundbreite nicht jedem Text
        if modern() && text != "..." {
            let off = self.o - self.ui.max_rect().min;
            let row = self.ui.scope_id().with(("knopfzeile", (off.y + y).round() as i32, off.x.round() as i32));
            (x, w) = crate::iconui::place_in_row(self.ui, row, x, w, text);
        }
        let r = self.rect(x, y, w, h);
        self.place(r, |ui| {
            let b = if text == "..." { crate::iconui::browse() } else { bt(art, text) };
            ui.add_enabled(enabled, b.min_size(r.size()))
        }).clicked()
    }

    pub fn check(&mut self, x: f32, y: f32, w: f32, text: &str, v: &mut bool, enabled: bool) -> egui::Response {
        let r = self.rect(x, y - 1.0, w, 19.0);
        self.place(r, |ui| ui.add_enabled(enabled, egui::Checkbox::new(v, text)))
    }

    pub fn radio(&mut self, x: f32, y: f32, w: f32, text: &str, selected: bool) -> bool {
        let r = self.rect(x, y - 1.0, w, 19.0);
        self.place(r, |ui| ui.radio(selected, text)).clicked()
    }

    /// Gruppenrahmen mit Titel in der oberen Linie.
    pub fn group(&mut self, x: f32, y: f32, w: f32, h: f32, title: &str) {
        let r = self.rect(x, y + 6.0, w, h - 6.0);
        let p = self.ui.painter();
        p.rect_stroke(r, 3.0, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
        let font = egui::FontId::proportional(12.0);
        let g = p.layout_no_wrap(title.to_string(), font, pal().text);
        let t = egui::Rect::from_min_size(r.min + egui::vec2(7.0, -g.size().y / 2.0), g.size() + egui::vec2(6.0, 0.0));
        p.rect_filled(t, 0.0, pal().bg);
        p.galley(t.min + egui::vec2(3.0, 0.0), g, pal().text);
    }

    pub fn edit(&mut self, x: f32, y: f32, w: f32, v: &mut String, enabled: bool) -> egui::Response {
        let r = self.rect(x, y, w, 22.0);
        let resp = self.place(r, |ui| ui.add_enabled(enabled, egui::TextEdit::singleline(v).desired_width(w).frame(field_frame())));
        frameject::textmenu::attach(&resp, v, enabled);
        resp
    }

    /// Kennwortfeld.
    pub fn pass(&mut self, x: f32, y: f32, w: f32, v: &mut String, enabled: bool) -> egui::Response {
        let r = self.rect(x, y, w, 22.0);
        self.place(r, |ui| ui.add_enabled(enabled, egui::TextEdit::singleline(v).password(true).desired_width(w).frame(field_frame())))
    }

    /// Beschriftung rechtsbündig an `right` .
    pub fn label_right(&mut self, right: f32, y: f32, text: &str) {
        self.ui.painter().text(self.o + egui::vec2(right, y), egui::Align2::RIGHT_TOP, text, egui::FontId::proportional(12.0), pal().text);
    }

    /// Nur-Lese-Text ohne Rand.
    /// Pfad, der zu lang ist, in der Mitte gekürzt; Anfang und Dateiname bleiben lesbar.
    pub fn path_text(&mut self, x: f32, y: f32, w: f32, path: &str) {
        let font = egui::FontId::proportional(12.0);
        let painter = self.ui.painter().clone();
        let measure = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), egui::Color32::BLACK).size().x;
        let shown = elide_middle(path, w, &measure);
        self.text(x, y, w, &shown);
    }

    pub fn text(&mut self, x: f32, y: f32, w: f32, text: &str) {
        let r = self.rect(x, y, w, 16.0);
        self.ui.painter().with_clip_rect(r).text(r.left_top(), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(12.0), pal().text);
    }

    /// Zahlenfeld mit Pfeilen (TSpinEdit).
    pub fn spin(&mut self, x: f32, y: f32, w: f32, v: &mut u32, max: u32, enabled: bool) {
        let r = self.rect(x, y, w, 22.0);
        let arrows = egui::Rect::from_min_max(egui::pos2(r.right() - 16.0, r.top()), r.max);
        let mut s = v.to_string();
        let field = egui::Rect::from_min_max(r.min, egui::pos2(arrows.left(), r.bottom()));
        let resp = self.place(field, |ui| ui.add_enabled(enabled, egui::TextEdit::singleline(&mut s).desired_width(field.width()).frame(field_frame())));
        if resp.changed() {
            *v = s.trim().parse::<u32>().unwrap_or(0).min(max);
        }
        let p = self.ui.painter().clone();
        p.rect(arrows, 0.0, pal().button, Stroke::new(1.0, pal().button_border), egui::StrokeKind::Inside);
        let (up, down) = (egui::Rect::from_min_max(arrows.min, egui::pos2(arrows.right(), arrows.center().y)), egui::Rect::from_min_max(egui::pos2(arrows.left(), arrows.center().y), arrows.max));
        let col = if enabled { pal().text } else { pal().weak };
        for (k, half) in [up, down].into_iter().enumerate() {
            let c = half.center();
            let (a, b) = if k == 0 { (-2.0, 2.0) } else { (2.0, -2.0) };
            p.add(egui::Shape::convex_polygon(vec![egui::pos2(c.x, c.y + a), egui::pos2(c.x + 3.0, c.y + b), egui::pos2(c.x - 3.0, c.y + b)], col, Stroke::NONE));
            if enabled && self.ui.interact(half, self.ui.id().with(("spin", x as i32, y as i32, k)), egui::Sense::click()).clicked() {
                *v = if k == 0 { (*v + 1).min(max) } else { v.saturating_sub(1) };
            }
        }
    }

    /// Auswahlliste (TComboBox, csDropDownList).
    pub fn combo(&mut self, x: f32, y: f32, w: f32, id: &str, items: &[String], sel: &mut usize, enabled: bool) {
        let r = self.rect(x, y, w, 22.0);
        let cur = items.get(*sel).cloned().unwrap_or_default();
        self.place(r, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(id).width(w).truncate().selected_text(cur).show_ui(ui, |ui| {
                    for (k, it) in items.iter().enumerate() {
                        ui.selectable_value(sel, k, it);
                    }
                });
            });
        });
    }

    /// Reiterleiste mit Seitenrahmen (TPageControl). Gibt den Ursprung der Seite zurück.
    pub fn tabs(&mut self, x: f32, y: f32, w: f32, h: f32, labels: &[String], sel: &mut usize) -> (f32, f32) {
        let font = egui::FontId::proportional(12.0);
        let page = self.rect(x, y + 21.0, w, h - 21.0);
        self.ui.painter().rect(page, 0.0, pal().page_bg, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
        let mut tx = x + 2.0;
        for (k, l) in labels.iter().enumerate() {
            let tw = self.ui.painter().layout_no_wrap(l.clone(), font.clone(), pal().text).size().x + 14.0;
            let on = k == *sel;
            let r = if on { self.rect(tx - 2.0, y, tw + 4.0, 22.0) } else { self.rect(tx, y + 2.0, tw, 19.0) };
            let resp = self.ui.interact(r, self.ui.id().with(("tab", x as i32, y as i32, k)), egui::Sense::click());
            let fill = if on { pal().page_bg } else if resp.hovered() { pal().hover } else if modern() { pal().strip } else { pal().bg };
            let p = self.ui.painter();
            p.rect(r, egui::CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, fill, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
            if on {
                p.hline(r.x_range().shrink(1.0), r.bottom(), Stroke::new(2.0, pal().page_bg));
                if modern() {
                    frameject::look::mark(p, r, tokens());
                }
            }
            p.text(r.center(), egui::Align2::CENTER_CENTER, l, font.clone(), pal().text);
            if resp.clicked() {
                *sel = k;
            }
            tx += tw;
        }
        (x + 4.0, y + 25.0)
    }

    /// Fortschrittsbalken wie unter Windows (grün).
    pub fn progress(&mut self, x: f32, y: f32, w: f32, h: f32, frac: f32) {
        let r = self.rect(x, y, w, h);
        let p = self.ui.painter();
        p.rect(r, 0.0, Color32::from_gray(if is_dark() { 0x33 } else { 0xe6 }), Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
        let f = egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2((r.width() - 2.0) * frac.clamp(0.0, 1.0), r.height() - 2.0));
        p.rect_filled(f, 0.0, if modern() { pal().accent } else { Color32::from_rgb(0x06, 0xb0, 0x25) });
    }
}

pub fn field_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(pal().surface)
        .stroke(Stroke::new(1.0, pal().button_border))
        .corner_radius(if modern() { RADIUS_CONTROL } else { 0 })
        .inner_margin(egui::Margin { left: 4, right: 4, top: 3, bottom: 3 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frameject gibt allen Programmen dieselbe Größe, egui allein nähme eine größere.
    #[test]
    fn text_is_as_large_as_in_the_other_programs() {
        let (own, frame) = (egui::Context::default(), egui::Context::default());
        apply_theme(&own, &Choice::default());
        frameject::theme::apply(&frame, &Choice::default().palette(), ThemeMode::Light);
        for t in [egui::TextStyle::Body, egui::TextStyle::Button] {
            for theme in [egui::Theme::Light, egui::Theme::Dark] {
                assert_eq!(own.style_of(theme).text_styles[&t], frame.style_of(theme).text_styles[&t], "{t:?}");
            }
        }
    }

    #[test]
    fn saved_looks_from_before_frameject_still_count() {
        let load = |text: &str| load_choice(&crate::data::Ini::parse(text));
        assert_eq!(load(""), Choice::default());
        let old = load("[main]\r\nDark=1\r\nLook=coral\r\n");
        assert_eq!((old.mode, old.id()), (ThemeMode::Dark, "glut"));
        assert_eq!(load("[main]\r\nLook=nord\r\n").id(), "fjord", "gab es nur dunkel");
        let classic = load("[main]\r\nLook=classic\r\n");
        assert_eq!((classic.light, classic.dark), (frameject::look::CLASSIC_LIGHT, frameject::theme::CLASSIC));
        let mut ini = crate::data::Ini::parse("[main]\r\nDark=1\r\n");
        let own = Choice { gloss: false, ..Choice::new(ThemeMode::System, "papier tiefsee", true) };
        store_choice(&mut ini, &own);
        assert_eq!(load_choice(&ini), own, "was gespeichert ist, geht vor main/Dark");
    }

    #[test]
    fn long_paths_lose_their_middle_and_keep_the_file_name() {
        let w = |s: &str| s.chars().count() as f32;
        assert_eq!(elide_middle(r"C:\kurz.txt", 40.0, &w), r"C:\kurz.txt", "passt: unverändert");
        let long = r"D:\Projekte\Beispiel\app\release\Beispiel-Server\web\Beispiel-0.4.2-windows-x64-portable.zip";
        let s = elide_middle(long, 60.0, &w);
        assert!(w(&s) <= 60.0, "{s}");
        assert!(s.starts_with(r"D:\Projekte") && s.contains('…') && s.ends_with("Beispiel-0.4.2-windows-x64-portable.zip"), "{s}");
        let tiny = elide_middle(long, 10.0, &w);
        assert!(w(&tiny) <= 10.0 && tiny.starts_with('…'), "zu schmal: nur noch das Ende, {tiny}");
    }

    #[test]
    fn light_palette_keeps_todays_colors() {
        assert_eq!(LIGHT.surface, Color32::WHITE);
        // Fensterhintergrund wie Windows 11 (vorher das klassische F0)
        assert_eq!(LIGHT.bg, Color32::from_gray(0xf3));
        assert_eq!(LIGHT.text, Color32::BLACK);
        assert_eq!(LIGHT.select, Color32::from_rgb(0xcc, 0xe8, 0xff));
        assert_eq!(LIGHT.status_active, Color32::from_rgb(0xc9, 0xec, 0x52));
    }

    #[test]
    fn dark_palette_is_dark() {
        let lum = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
        assert!(lum(DARK.surface) < 3 * 0x40, "Fläche dunkel");
        assert!(lum(DARK.text) > 3 * 0xc0, "Text hell");
        assert!(lum(DARK.bg) < lum(DARK.surface) + 1, "Hintergrund nicht heller als Fläche");
    }

    #[test]
    fn user_colors_survive_only_if_changed() {
        let light_default = Color32::WHITE;
        let dark_default = DARK.surface;
        // nie geändert oder auf dem hellen Standard: im Dunkelmodus das dunkle Gegenstück
        assert_eq!(user_color(None, light_default, dark_default, true), dark_default);
        assert_eq!(user_color(Some(Color32::WHITE), light_default, dark_default, true), dark_default);
        // selbst gewählt: bleibt in beiden Modi
        let own = Color32::from_rgb(10, 20, 30);
        assert_eq!(user_color(Some(own), light_default, dark_default, true), own);
        assert_eq!(user_color(Some(own), light_default, dark_default, false), own);
        assert_eq!(user_color(None, light_default, dark_default, false), light_default);
    }

    #[test]
    fn themes_ignore_saved_page_defaults() {
        let green = Color32::from_rgb(0xc9, 0xec, 0x52);
        assert_eq!(own_color(Some("C9EC52"), green), None, "nur mitgespeichert");
        assert_eq!(own_color(Some("FF0000"), green), Some(Color32::RED), "selbst gewählt");
        assert_eq!(own_color(None, green), None);
    }

    #[test]
    fn a_chosen_color_survives_even_if_it_is_the_page_default() {
        let (white, gray) = (Color32::WHITE, Color32::from_gray(0x45));
        let v = color_value(white, white, gray);
        assert_eq!(own_color(Some(&v), white), Some(white), "Weiß im dunklen Theme");
        assert_eq!(color_value(white, white, white), "FFFFFF", "Classic hell speichert wie bisher");
        assert_eq!(color_value(gray, white, gray), "454545");
    }

    #[test]
    fn themes_know_every_color_of_the_settings_pages() {
        let keys = crate::prefs::color_keys();
        assert!(keys.len() > 20, "{}", keys.len());
        for (t, p) in frameject::look::THEMES.iter().zip(palettes()) {
            for k in &keys {
                assert!(color_in(p, t.tokens.dark, k).is_some(), "{k}");
            }
            for k in ["Command", "Reply", "Reply2", "Error", "Info", "QDone", "Url", "Marked"] {
                let c = color_in(p, t.tokens.dark, &format!("color/{k}")).unwrap();
                assert!(frameject::look::contrast(c, p.surface) >= 4.5, "{} {k}", t.id);
            }
        }
    }

    #[test]
    fn light_mode_uses_any_stored_color() {
        // Im hellen Modus gilt jede gespeicherte Farbe, auch wenn sie ein Standard ist
        // (etwa F0F0F0 für die Offline-Liste von der Farben-Seite).
        let stored = Color32::from_gray(0xf0);
        assert_eq!(theme_color(Some(stored), Some(stored), Color32::WHITE, DARK.page_bg, false), stored);
        // Im Dunkelmodus ist genau dieser Seiten-Standard nicht selbst gewählt.
        assert_eq!(theme_color(Some(stored), Some(stored), Color32::WHITE, DARK.page_bg, true), DARK.page_bg);
    }
}

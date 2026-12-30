//! Einstellungen und die Reiter je Seite in der Seitenverwaltung, beide als Daten beschrieben und von einer
//! Stelle gezeichnet.

use crate::i18n::{colon, tr};
use crate::iconui::Art;
use egui::{vec2, Color32, RichText};
use std::collections::HashMap;

pub const HEAD_LINE: Color32 = Color32::from_rgb(0xf3, 0x9c, 0x3a);

#[derive(Clone)]
pub enum W {
    /// Blue section heading with the orange rule.
    H(&'static str),
    /// key, label, default
    Check(&'static str, &'static str, bool),
    /// Site override: global (blue dash) / on / off. key, label
    Tri(&'static str, &'static str),
    /// key, label above (may be empty), text right of it, default, min, max
    Spin(&'static str, &'static str, &'static str, i64, i64, i64),
    /// check key, label, default, spin key, spin default, text after the spin
    CheckSpin(&'static str, &'static str, bool, &'static str, i64, &'static str),
    /// key, label above, choices, default index
    Combo(&'static str, &'static str, &'static [&'static str], usize),
    /// Site combo whose first choice is "As in the settings". key, label, further choices
    ComboG(&'static str, &'static str, &'static [&'static str]),
    /// key, label, default
    Text(&'static str, &'static str, &'static str),
    Pass(&'static str, &'static str),
    /// key, label, default, pick a folder (else a file)
    Path(&'static str, &'static str, &'static str, bool),
    /// key, choices (vertical), default
    Radio(&'static str, &'static [&'static str], usize),
    Note(&'static str),
    /// key, label, default colour
    Color(&'static str, &'static str, [u8; 3]),
    /// label, action id
    Btn(&'static str, &'static str),
    /// key, label
    Memo(&'static str, &'static str),
    Cols(Vec<W>, Vec<W>),
    /// key, title, algorithm names, number enabled by default (from the top)
    Algo(&'static str, &'static str, &'static [&'static str], usize),
    /// Socket an IP binden: key, label, Seitenverwaltung (erste Wahl "Global" statt "Default").
    /// Gespeichert wird die Adresse selbst, leer heißt erste Wahl.
    BindIp(&'static str, &'static str, bool),
    /// A part drawn by its own code (sounds, proxy list, fonts, log usage, ...).
    Special(&'static str),
    Space(f32),
}

pub struct Page {
    pub title: &'static str,
    /// Index of the parent page in the tree, None for a top level page.
    pub parent: Option<usize>,
    pub body: Vec<W>,
}

// ---------------------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------------------

/// Values being edited; `global` means "missing = use the global setting" (site tabs).
pub struct Vals<'a> {
    pub map: &'a mut HashMap<String, String>,
    pub global: bool,
}

impl Vals<'_> {
    fn get(&self, k: &str) -> Option<&str> {
        self.map.get(k).map(String::as_str)
    }
    fn set(&mut self, k: &str, v: impl Into<String>) {
        self.map.insert(k.to_string(), v.into());
    }
    fn bool(&self, k: &str, d: bool) -> bool {
        self.get(k).map(|v| v == "1").unwrap_or(d)
    }
    fn int(&self, k: &str, d: i64) -> i64 {
        self.get(k).and_then(|v| v.trim().parse().ok()).unwrap_or(d)
    }
}

/// Every key a list of pages uses, with its default as text.
pub fn defaults(pages: &[Page]) -> Vec<(&'static str, String)> {
    fn walk(ws: &[W], out: &mut Vec<(&'static str, String)>) {
        for w in ws {
            match w {
                W::Check(k, _, d) => out.push((k, if *d { "1" } else { "0" }.into())),
                W::Spin(k, _, _, d, _, _) => out.push((k, d.to_string())),
                W::CheckSpin(ck, _, cd, sk, sd, _) => {
                    out.push((ck, if *cd { "1" } else { "0" }.into()));
                    out.push((sk, sd.to_string()));
                }
                W::Combo(k, _, _, d) | W::Radio(k, _, d) => out.push((k, d.to_string())),
                W::Text(k, _, d) | W::Path(k, _, d, _) => out.push((k, d.to_string())),
                W::Pass(k, _) | W::Memo(k, _) => out.push((k, String::new())),
                W::Color(k, _, c) => out.push((k, format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]))),
                W::Algo(k, _, names, n) => out.push((k, names.iter().enumerate().map(|(i, a)| format!("{a}={}", if i < *n { "c" } else { "u" })).collect::<Vec<_>>().join(","))),
                W::Cols(a, b) => {
                    walk(a, out);
                    walk(b, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for p in pages {
        walk(&p.body, &mut out);
    }
    out
}

/// Standardfarbe eines Schlüssels von der Seite Einstellungen > Farben (oder Graph).
pub fn color_default(key: &str) -> Option<Color32> {
    static MAP: std::sync::OnceLock<HashMap<&'static str, String>> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| defaults(&pref_pages()).into_iter().collect());
    map.get(key).and_then(|v| color_of(v))
}

/// Alle Farb-Schlüssel der Einstellungsseiten.
#[cfg(test)]
pub fn color_keys() -> Vec<&'static str> {
    fn walk(ws: &[W], out: &mut Vec<&'static str>) {
        for w in ws {
            match w {
                W::Color(k, ..) => out.push(k),
                W::Cols(a, b) => {
                    walk(a, out);
                    walk(b, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for p in &pref_pages() {
        walk(&p.body, &mut out);
    }
    out
}

pub fn color_of(v: &str) -> Option<Color32> {
    let v = v.trim_start_matches('#');
    if v.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(v, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Labels that are the same in every language (protocol names, units).
fn is_literal(s: &str) -> bool {
    matches!(s, "FTP" | "SFTP" | "FXP" | "KB/s" | "FTP - MODE Z" | "Notepad" | "MACs" | "List")
}

fn lit(s: &str) -> String {
    if is_literal(s) { s.to_string() } else { tr(s) }
}

// ---------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------

pub struct Ctx<'a> {
    pub special: &'a mut dyn FnMut(&mut egui::Ui, &str, &mut Vals),
    pub button: &'a mut dyn FnMut(&str),
    pub salt: &'a str,
}

pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(lit(text)).color(crate::style::pal().heading).family(egui::FontFamily::Name("bold".into())).size(12.0));
    let r = ui.available_rect_before_wrap();
    let y = ui.cursor().top();
    let w = r.width().min(ui.available_width());
    let p = ui.painter();
    let steps = 24;
    for i in 0..steps {
        let a = 1.0 - i as f32 / steps as f32;
        let x0 = r.left() + w * i as f32 / steps as f32;
        let x1 = r.left() + w * (i + 1) as f32 / steps as f32;
        p.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], egui::Stroke::new(1.0, if crate::style::modern() { crate::style::pal().line } else { HEAD_LINE.gamma_multiply(a) }));
    }
    ui.add_space(4.0);
}

/// The tri-state box of the site tabs: blue with a dash = use the global setting.
fn tri(ui: &mut egui::Ui, state: Option<bool>, label: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(460.0), 18.0), egui::Sense::click());
    let b = egui::Rect::from_min_size(egui::pos2(r.left() + 1.0, r.center().y - 6.5), vec2(13.0, 13.0));
    let p = ui.painter();
    match state {
        None => {
            p.rect_filled(b, 2.0, if crate::style::modern() { crate::style::pal().accent } else { Color32::from_rgb(0x00, 0x67, 0xc0) });
            p.line_segment([egui::pos2(b.left() + 3.5, b.center().y), egui::pos2(b.right() - 3.5, b.center().y)], egui::Stroke::new(1.6, Color32::WHITE));
        }
        Some(true) => {
            p.rect_filled(b, 2.0, if crate::style::modern() { crate::style::pal().accent } else { Color32::from_rgb(0x00, 0x67, 0xc0) });
            p.line_segment([egui::pos2(b.left() + 3.0, b.center().y), egui::pos2(b.center().x - 1.0, b.bottom() - 3.5)], egui::Stroke::new(1.6, Color32::WHITE));
            p.line_segment([egui::pos2(b.center().x - 1.0, b.bottom() - 3.5), egui::pos2(b.right() - 3.0, b.top() + 3.5)], egui::Stroke::new(1.6, Color32::WHITE));
        }
        Some(false) => {
            p.rect(b, 2.0, crate::style::pal().surface, egui::Stroke::new(1.0, crate::style::pal().button_border), egui::StrokeKind::Inside);
        }
    }
    p.text(egui::pos2(b.right() + 6.0, r.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.0), crate::style::pal().text);
    let name = label.to_string();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state == Some(true), name.clone()));
    resp
}

pub fn render(ui: &mut egui::Ui, ws: &[W], v: &mut Vals, cx: &mut Ctx) {
    for (n, w) in ws.iter().enumerate() {
        let id = |k: &str| egui::Id::new((cx.salt, k, n));
        match w {
            W::H(t) => heading(ui, t),
            W::Space(s) => ui.add_space(*s),
            W::Note(t) => {
                ui.add(egui::Label::new(RichText::new(tr(t)).color(crate::style::pal().note)).wrap());
            }
            W::Check(k, l, d) => {
                let mut b = v.bool(k, *d);
                if ui.checkbox(&mut b, lit(l)).changed() {
                    v.set(k, if b { "1" } else { "0" });
                }
            }
            W::Tri(k, l) => {
                let state = v.get(k).map(|x| x == "1");
                if tri(ui, state, &lit(l)).clicked() {
                    match state {
                        None => v.set(k, "1"),
                        Some(true) => v.set(k, "0"),
                        Some(false) => {
                            v.map.remove(*k);
                        }
                    }
                }
            }
            W::Spin(k, l, suffix, d, lo, hi) => {
                if !l.is_empty() {
                    ui.label(colon(l));
                }
                ui.horizontal(|ui| {
                    let mut x = v.int(k, *d);
                    if ui.add(egui::DragValue::new(&mut x).range(*lo..=*hi).speed(1.0)).changed() {
                        v.set(k, x.to_string());
                    }
                    if !suffix.is_empty() {
                        // lange Texte umbrechen statt aus der Seite laufen
                        ui.add(egui::Label::new(lit(suffix)).wrap());
                    }
                });
            }
            W::CheckSpin(ck, l, cd, sk, sd, suffix) => {
                let font = egui::FontId::proportional(12.0);
                let tw = |t: String| ui.painter().layout_no_wrap(t, font.clone(), crate::style::pal().text).size().x;
                let need = 24.0 + tw(lit(l)) + 8.0 + 50.0 + 8.0 + if suffix.is_empty() { 0.0 } else { tw(lit(suffix)) };
                let one_line = need <= ui.available_width();
                let mut b = v.bool(ck, *cd);
                let mut x = v.int(sk, *sd);
                let mut spin = |ui: &mut egui::Ui, b: bool, x: &mut i64| {
                    let r = ui.add_enabled(b, egui::DragValue::new(x).range(0..=99_999_999).speed(1.0));
                    if !suffix.is_empty() {
                        ui.label(lit(suffix));
                    }
                    r.changed()
                };
                let mut spun = false;
                if one_line {
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut b, lit(l)).changed() {
                            v.set(ck, if b { "1" } else { "0" });
                        }
                        spun = spin(ui, b, &mut x);
                    });
                } else {
                    if ui.checkbox(&mut b, lit(l)).changed() {
                        v.set(ck, if b { "1" } else { "0" });
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        spun = spin(ui, b, &mut x);
                    });
                }
                if spun {
                    v.set(sk, x.to_string());
                }
            }
            W::Combo(k, l, items, d) => {
                if !l.is_empty() {
                    ui.label(colon(l));
                }
                let mut sel = (v.int(k, *d as i64).max(0) as usize).min(items.len().saturating_sub(1));
                let before = sel;
                egui::ComboBox::from_id_salt(id(k))
                    .width(ui.available_width().min(330.0) - 8.0).truncate()
                    .selected_text(lit(items[sel]))
                    .show_ui(ui, |ui| {
                        for (i, it) in items.iter().enumerate() {
                            ui.selectable_value(&mut sel, i, lit(it));
                        }
                    });
                if sel != before {
                    v.set(k, sel.to_string());
                }
            }
            W::ComboG(k, l, items) => {
                if !l.is_empty() {
                    ui.label(colon(l));
                }
                let cur: Option<usize> = v.get(k).and_then(|x| x.parse().ok());
                let mut sel = cur.map(|c| c + 1).unwrap_or(0);
                let label = |i: usize| if i == 0 { tr("As in the settings") } else { lit(items[i - 1]) };
                let before = sel;
                egui::ComboBox::from_id_salt(id(k))
                    .width(ui.available_width().min(330.0) - 8.0).truncate()
                    .selected_text(label(sel))
                    .show_ui(ui, |ui| {
                        for i in 0..=items.len() {
                            ui.selectable_value(&mut sel, i, label(i));
                        }
                    });
                if sel != before {
                    if sel == 0 {
                        v.map.remove(*k);
                    } else {
                        v.set(k, (sel - 1).to_string());
                    }
                }
            }
            W::BindIp(k, l, site) => {
                if !l.is_empty() {
                    ui.label(colon(l));
                }
                let first = if *site { tr("Global") } else { tr("Default") };
                let cur = v.get(k).map(str::trim).filter(|s| s.parse::<std::net::IpAddr>().is_ok()).map(str::to_string);
                let mut choices: Vec<String> = crate::net::local_ipv4s_cached().iter().map(|ip| ip.to_string()).collect();
                if let Some(c) = &cur {
                    if !choices.contains(c) {
                        choices.push(c.clone());
                    }
                }
                let mut sel = cur.clone();
                egui::ComboBox::from_id_salt(id(k))
                    .width(ui.available_width().min(330.0) - 8.0).truncate()
                    .selected_text(sel.clone().unwrap_or_else(|| first.clone()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut sel, None, first.clone());
                        for c in &choices {
                            ui.selectable_value(&mut sel, Some(c.clone()), c.clone());
                        }
                    });
                if sel != cur {
                    match sel {
                        Some(ip) => v.set(k, ip),
                        None if *site => {
                            v.map.remove(*k);
                        }
                        None => v.set(k, String::new()),
                    }
                }
            }
            W::Text(k, l, d) => text_field(ui, v, k, l, d, false, None, id(k)),
            W::Pass(k, l) => text_field(ui, v, k, l, "", true, None, id(k)),
            W::Path(k, l, d, folder) => text_field(ui, v, k, l, d, false, Some(*folder), id(k)),
            W::Memo(k, l) => {
                if !l.is_empty() {
                    heading(ui, l);
                }
                let mut s = v.get(k).unwrap_or("").replace("\\n", "\n");
                if ui.add(egui::TextEdit::multiline(&mut s).id_salt(id(k)).frame(crate::style::field_frame()).desired_width(ui.available_width() - 6.0).desired_rows(9)).changed() {
                    v.set(k, s.replace('\r', "").replace('\n', "\\n"));
                }
            }
            W::Radio(k, items, d) => {
                let mut sel = v.int(k, *d as i64) as usize;
                for (i, it) in items.iter().enumerate() {
                    if ui.radio_value(&mut sel, i, lit(it)).changed() {
                        v.set(k, sel.to_string());
                    }
                }
            }
            W::Color(k, l, d) => {
                ui.horizontal(|ui| {
                    let page = Color32::from_rgb(d[0], d[1], d[2]);
                    let theme = crate::style::theme_default(k);
                    let mut c = match theme {
                        Some(t) => crate::style::own_color(v.get(k), page).unwrap_or(t),
                        None => v.get(k).and_then(color_of).unwrap_or(page),
                    };
                    if ui.color_edit_button_srgba(&mut c).changed() {
                        v.set(k, crate::style::color_value(c, page, theme.unwrap_or(page)));
                    }
                    ui.label(lit(l));
                });
            }
            W::Btn(l, act) => {
                if ui.add(crate::iconui::bt(Art::Open, lit(l)).min_size(vec2(150.0, 24.0))).clicked() {
                    (cx.button)(act);
                }
            }
            W::Cols(a, b) => {
                // Feste Rechtecke: eine zu breite Zeile links schiebt die rechte Spalte nicht weg
                let w = ui.available_width();
                let half = (w - 12.0) / 2.0;
                let top = ui.cursor().min;
                let mut hmax: f32 = 0.0;
                for (k, part) in [a, b].into_iter().enumerate() {
                    let x = top.x + k as f32 * (half + 12.0);
                    let r = egui::Rect::from_min_size(egui::pos2(x, top.y), vec2(half, f32::INFINITY));
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
                    c.set_clip_rect(egui::Rect::from_min_max(egui::pos2(x - 2.0, top.y - 40.0), egui::pos2(x + half + 2.0, f32::INFINITY)).intersect(ui.clip_rect()));
                    render(&mut c, part, v, cx);
                    hmax = hmax.max(c.min_rect().height());
                }
                ui.allocate_rect(egui::Rect::from_min_size(top, vec2(w, hmax)), egui::Sense::hover());
            }
            W::Algo(k, title, names, n_on) => algo_list(ui, k, title, names, *n_on, v, cx.salt),
            W::Special(name) => (cx.special)(ui, name, v),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn text_field(ui: &mut egui::Ui, v: &mut Vals, k: &str, l: &str, default: &str, pass: bool, pick: Option<bool>, id: egui::Id) {
    if !l.is_empty() {
        ui.label(colon(l));
    }
    let mut s = v.get(k).unwrap_or(default).to_string();
    ui.horizontal(|ui| {
        let width = ui.available_width().min(420.0) - if pick.is_some() { 36.0 } else { 6.0 };
        let r = ui.add(egui::TextEdit::singleline(&mut s).id_salt(id).password(pass).frame(crate::style::field_frame()).desired_width(width));
        if r.changed() {
            v.set(k, s.clone());
        }
        if let Some(folder) = pick {
            if ui.add(crate::iconui::browse()).clicked() {
                let f = if folder { rfd::FileDialog::new().pick_folder() } else { rfd::FileDialog::new().pick_file() };
                if let Some(f) = f {
                    v.set(k, f.to_string_lossy().into_owned());
                }
            }
        }
    });
}

/// Alle Texte, die eine Seitenbeschreibung auf den Bildschirm bringt (für den
/// Übersetzungstest). Feste Bezeichnungen aus `lit` und leere Texte fehlen.
#[cfg(test)]
pub fn texts(ws: &[W], out: &mut Vec<&'static str>) {
    for w in ws {
        let mut found: Vec<&'static str> = Vec::new();
        match w {
            W::H(t) | W::Note(t) => found.push(t),
            W::Check(_, l, _) | W::Tri(_, l) | W::Pass(_, l) | W::Memo(_, l) | W::Color(_, l, _) | W::Btn(l, _) | W::Text(_, l, _) | W::Path(_, l, _, _) | W::BindIp(_, l, _) => found.push(l),
            W::Spin(_, l, s, ..) | W::CheckSpin(_, l, _, _, _, s) => found.extend([*l, *s]),
            W::Combo(_, l, items, _) | W::ComboG(_, l, items) => {
                found.push(l);
                found.extend(items.iter().copied());
            }
            W::Radio(_, items, _) => found.extend(items.iter().copied()),
            W::Algo(_, title, ..) => found.push(title),
            W::Cols(a, b) => {
                texts(a, out);
                texts(b, out);
            }
            W::Special(_) | W::Space(_) => {}
        }
        out.extend(found.into_iter().filter(|s| !s.is_empty() && !is_literal(s)));
    }
}

pub fn page_label(s: &str) -> String {
    lit(s)
}

/// Symbol der Seite `k` von [`pref_pages`] im Baum.
pub fn page_art(k: usize) -> Art {
    const ARTS: [Art; 27] = [
        Art::Gear, Art::Terminal, Art::View, Art::Speaker, Art::Panes, Art::Help, Art::Logbook,
        Art::Network, Art::Shield, Art::User, Art::Pulse, Art::Globe, Art::Lock,
        Art::Transfer, Art::Queue, Art::Archive, Art::Speed, Art::Tray,
        Art::Monitor, Art::Image, Art::Overview, Art::Folder, Art::Keyboard,
        Art::Edit, Art::AppWindow, Art::Refresh, Art::Palette,
    ];
    ARTS.get(k).copied().unwrap_or(Art::Page)
}

/// Pfeilknopf im Kopf einer Liste.
fn step(ui: &mut egui::Ui, art: Art, sign: &str, tip: &str) -> bool {
    if crate::style::modern() { crate::iconui::tool(ui, vec2(22.0, 18.0), art, tip, true) } else { ui.small_button(sign).clicked() }
}

/// Algorithm list with check boxes and up/down buttons; stored as "name=c,name=u" in order.
fn algo_list(ui: &mut egui::Ui, key: &str, title: &str, names: &[&str], n_on: usize, v: &mut Vals, salt: &str) {
    // Nur Verfahren, die Fileject kann; unbekannte Namen fallen weg, neue kommen hinzu
    let mut items = crate::algos::items(v.get(key), names, n_on);
    // Links eine lange Liste, rechts zwei übereinander, beide Spalten gleich hoch.
    let list_h = if title == "Ciphers" { 179.0 } else { 75.0 };
    let sel_id = egui::Id::new((salt, key, "sel"));
    let mut sel: usize = ui.ctx().data(|d| d.get_temp(sel_id)).unwrap_or(0);
    let mut changed = false;
    egui::Frame::new().fill(crate::style::pal().surface).stroke(egui::Stroke::new(1.0, crate::style::pal().border)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let hdr = egui::Frame::new().fill(crate::style::pal().header).inner_margin(egui::Margin::symmetric(6, 3));
            hdr.show(ui, |ui| {
                ui.set_width(ui.available_width() - 2.0);
                ui.horizontal(|ui| {
                    // Titel kürzen, die Pfeile rechts brauchen ihren Platz
                    let tw = (ui.available_width() - 52.0).max(20.0);
                    ui.allocate_ui_with_layout(vec2(tw, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_width(tw); ui.add(egui::Label::new(RichText::new(lit(title)).family(egui::FontFamily::Name("bold".into()))).truncate()) });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if step(ui, Art::ArrowDown, "\u{25bc}", &tr("Move Down")) && sel + 1 < items.len() {
                            items.swap(sel, sel + 1);
                            sel += 1;
                            changed = true;
                        }
                        if step(ui, Art::ArrowUp, "\u{25b2}", &tr("Move Up")) && sel > 0 && sel < items.len() {
                            items.swap(sel, sel - 1);
                            sel -= 1;
                            changed = true;
                        }
                    });
                });
            });
        });
        egui::ScrollArea::both().id_salt((salt, key)).min_scrolled_height(list_h).max_height(list_h).max_width(ui.available_width()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (name, on)) in items.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui.checkbox(on, "").changed() {
                        changed = true;
                    }
                    if ui.selectable_label(i == sel, name.as_str()).clicked() {
                        sel = i;
                    }
                });
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(sel_id, sel));
    if changed {
        v.set(key, items.iter().map(|(n, o)| format!("{n}={}", if *o { "c" } else { "u" })).collect::<Vec<_>>().join(","));
    }
}

/// The page frame of the preferences: dark title bar ("Group > Page") and a light page.
pub fn page_frame(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::hover());
    let p = ui.painter();
    let modern = crate::style::modern();
    let top = Color32::from_rgb(0x7a, 0x7a, 0x7a);
    let bottom = Color32::from_rgb(0x52, 0x52, 0x52);
    for i in 0..if modern { 0 } else { 30 } {
        let t = i as f32 / 29.0;
        let c = Color32::from_rgb(
            (top.r() as f32 * (1.0 - t) + bottom.r() as f32 * t) as u8,
            (top.g() as f32 * (1.0 - t) + bottom.g() as f32 * t) as u8,
            (top.b() as f32 * (1.0 - t) + bottom.b() as f32 * t) as u8,
        );
        p.line_segment([egui::pos2(r.left(), r.top() + i as f32), egui::pos2(r.right(), r.top() + i as f32)], egui::Stroke::new(1.0, c));
    }
    p.line_segment([r.left_bottom(), r.right_bottom()], if modern { egui::Stroke::new(1.0, crate::style::pal().line) } else { egui::Stroke::new(2.0, HEAD_LINE) });
    p.text(r.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::new(15.0, egui::FontFamily::Name("bold".into())), if modern { crate::style::pal().heading } else { Color32::WHITE });
    egui::Frame::new().fill(crate::style::pal().page_bg).inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 10 }).show(ui, |ui| {
        let w = ui.available_width();
        ui.set_min_size(vec2(w, ui.available_height()));
        ui.set_max_width(w);
        // Breiter als die Seite wird nur gescrollt, nie das Fenster vergrößert.
        egui::ScrollArea::both().id_salt(("pref_page", title)).auto_shrink([false, false]).max_width(w).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            add(ui);
        });
    });
}

// ---------------------------------------------------------------------------------------
// Die Seiten
// ---------------------------------------------------------------------------------------

const ACT_LOCAL: &[&str] = &["(none)", "Queue", "&Transfer", "Edit File", "Execute File"];
const ACT_REMOTE: &[&str] = &["(none)", "Queue", "&Transfer", "View File", "Edit File"];
// SFTP-Verfahren: nur was russh kann (algos.rs).
use crate::algos::{CIPHERS as SFTP_CIPHERS, CIPHERS_ON, KEX as SFTP_KEX, KEX_ON, MACS as SFTP_MACS, MACS_ON};

/// Nummer einer Seite nach ihrem englischen Titel, unbekannt ist die erste.
pub fn page_no(title: &str) -> usize {
    pref_pages().iter().position(|p| p.title == title).unwrap_or(0)
}

/// Reihenfolge im Seitenbaum: jede Oberseite, direkt darunter ihre Unterseiten (in
/// Listenreihenfolge). So können neue Seiten hinten angehängt werden, ohne dass sich die
/// Nummern der übrigen (`parent`, `--prefs`) verschieben.
pub fn tree_order(pages: &[Page]) -> Vec<usize> {
    let mut out = Vec::with_capacity(pages.len());
    for (k, pg) in pages.iter().enumerate() {
        if pg.parent.is_none() {
            out.push(k);
            out.extend(pages.iter().enumerate().filter(|(_, c)| c.parent == Some(k)).map(|(c, _)| c));
        }
    }
    out
}

pub fn pref_pages() -> Vec<Page> {
    use W::*;
    vec![
        // 0
        Page { title: "&General", parent: None, body: vec![
            Text("main/Email", "E-mail address for anonymous logins", "fileject@example.com"),
            Spin("main/Status Size", "", "Lines kept in the status window", 400, 10, 100_000),
            Spin("main/QHistoryMax", "", "Number of quick connections to remember", 50, 0, 1000),
            H("Folder for downloads"),
            Radio("main/DLMode", &["Begin in the folder used last", "Folder"], 0),
            Path("main/Download Directory", "", "", true),
            H("Queue"),
            Check("main/QRestorePrompt", "Offer saved queues at startup", true),
            Check("main/QSaveChange", "Save the queue after every change", true),
            Check("main/QSaveExit", "Save the queue when closing", true),
        ]},
        // 1
        Page { title: "&Commands", parent: Some(0), body: vec![
            Cols(vec![
                H("Drag Drop"),
                Combo("main/DD", "Drag && drop", &["Queue", "&Transfer"], 1),
                Combo("main/DDExplorer", "Dragging to and from Explorer", &["(none)", "Queue", "&Transfer"], 1),
                Combo("main/L2L", "Local to local", &["Move", "Copy"], 0),
                H("Enter Key"),
                Combo("main/EKL", "Local file list", ACT_LOCAL, 4),
                Combo("main/EKR", "File list on the server", ACT_REMOTE, 0),
            ], vec![
                H("Double Click"),
                Combo("main/DBL", "Local file list", ACT_LOCAL, 2),
                Combo("main/DBQ", "Queue List", &["(none)", "Go to the source", "Go to the target", "Go to both folders"], 0),
                Combo("main/DBR", "File list on the server", ACT_REMOTE, 2),
            ]),
        ]},
        // 2
        Page { title: "Viewing and editing", parent: Some(0), body: vec![
            Note("Choose your own program for a file type instead of the one set in Windows."),
            Btn("File &Associations", "assoc"),
            Combo("main/ViewWith", "Program for viewing", &["Internal Editor", "Program:"], 0),
            Path("main/view", "", "notepad.exe", false),
            Combo("main/EditWith", "Program for editing", &["Internal Editor", "Program:"], 0),
            Path("main/edit", "", "notepad.exe", false),
            Note("For file types without a program of their own."),
            H("Remote Edit"),
            Combo("main/REAct", "When an edited file is saved", &["(none)", "Upload", "Prompt", "Legacy Prompt"], 1),
            Check("main/REShow", "Open the list of edited files when editing starts", true),
            Check("main/REHist", "Remember edited files", true),
            Check("main/REHistUp", "Also remember files edited on the server", false),
            Check("main/REBackup", "Keep the previous version on the server when uploading", false),
        ]},
        // 3
        Page { title: "Sound Events", parent: Some(0), body: vec![
            Check("sounds/Active", "Play sounds", false),
            Special("sounds"),
        ]},
        // 4
        Page { title: "Options", parent: Some(0), body: vec![
            H("Application"),
            Check("main/Tray", "Put into the notification area when minimized", true),
            Check("main/TabV2", "Tab jumps between the two file lists", true),
            Check("main/TrayTip", "Large info window at the tray icon", true),
            Check("main/ActOnConn", "Activate Fileject window on connect", false),
            Check("main/LoginPopup", "Show the server's welcome message in a window", false),
            Check("main/SiteManagerOnStart", "Start with the Site Manager open", true),
            Check("main/StartErr", "Show only errors and transfers at startup", false),
            Check("main/RememberSite", "Select the last used site when the Site Manager opens", true),
            Check("main/EnterAfterMkd", "Open a new folder right away", false),
            Check("main/RawSemicolon", "A semicolon separates several commands", false),
            Check("main/QuickInHistory", "Also remember quick connections", true),
            H("Security"),
            Check("main/RevealPass", "Show the password while its field is active", true),
        ]},
        // 5
        Page { title: "Confirmations", parent: Some(0), body: vec![
            H("Prompts"),
            Check("confirm/Delete", "Deleting files and folders", true),
            Check("confirm/Move", "Moving files and folders", true),
            Check("confirm/ClearQueue", "Clear Queue", true),
            Check("confirm/DeleteQueue", "Deleting entries from the queue", true),
            Check("confirm/ExitQueue", "Closing with entries left in the queue", true),
            Check("confirm/ExitTransfer", "Closing while files are being transferred", true),
            Check("confirm/SaveSite", "Apply changes to the saved site", true),
            Check("confirm/RestoreDelete", "Deleting a saved queue", true),
            Check("confirm/Shell", "Opening a second connection for the shell", true),
            H("Advanced"),
            Check("confirm/Restore", "Restore Fileject for confirmations", true),
        ]},
        // 6
        Page { title: "Logging", parent: Some(0), body: vec![
            Check("log/Enable", "Write a log", false),
            Check("log/Unique", "Own folder for the logs of each session", false),
            Check("log/Zip", "Zip old log files", false),
            Spin("main/NOL", "", "Session logs to keep (0 = all)", 0, 0, 100_000),
            CheckSpin("log/LimitOn", "Largest session log (MB)", false, "log/Limit", 1, ""),
            Path("main/LogFolder", "Log Folder", ".\\Logs\\", true),
            Special("logusage"),
            Cols(vec![
                H("Server"),
                Check("log/Session", "S&ession", false),
                Check("log/Upload", "Upload", false),
                Check("log/Download", "Download", false),
                Check("log/S2S", "Server to server", false),
            ], vec![
                H("File Transfer"),
                Check("log/Ok", "Successful", false),
                Check("log/Fail", "Failed", false),
                Check("log/Skip", "Skipped", false),
                Check("log/Summary", "Summary", false),
            ]),
        ]},
        // 7
        Page { title: "Connection", parent: None, body: vec![
            Cols(vec![
                Spin("main/ConnectTimeout", "Connect timeout", "seconds", 40, 1, 3600),
                Spin("main/RetryDelay", "Pause between attempts", "seconds", 120, 0, 3600),
                Spin("main/RetryCount", "Connection attempts", "Times", 10, 0, 1000),
                H("Folder Cache"),
                Check("main/CacheOn", "Enable Cache", true),
                Check("main/CacheRefresh", "Reload the list after a transfer", false),
                CheckSpin("main/CacheExpOn", "Expire after", false, "main/ECA", 30, "minutes"),
            ], vec![
                BindIp("main/BindIP", "Local IP address to use", false),
                Combo("main/QoS", "Give way to other traffic (QoS)", &["Disabled", "Enabled"], 0),
                CheckSpin("main/TCPKAOn", "Keep the TCP connection alive", true, "main/TCPKA", 120, "minutes"),
                H("TCP buffer"),
                Combo("main/SBS", "Send", &["(auto detect)", "8 KB", "16 KB", "32 KB", "64 KB", "128 KB", "256 KB", "512 KB", "768 KB", "1024 KB"], 0),
                Combo("main/RBS", "Receive", &["(auto detect)", "8 KB", "16 KB", "32 KB", "64 KB", "128 KB", "256 KB", "512 KB", "768 KB", "1024 KB"], 8),
            ]),
            H("Character Encoding"),
            Combo("main/CP", "", &["(auto detect)", "UTF-8", "Windows-1252", "ISO-8859-1", "ISO-8859-15", "IBM850"], 0),
        ]},
        // 8
        Page { title: "Proxy", parent: Some(7), body: vec![Special("proxylist")] },
        // 9
        Page { title: "Ident", parent: Some(7), body: vec![
            // Ab Werk aus: der Dienst löst sonst beim ersten Verbinden die
            // Firewall-Abfrage für eingehende Verbindungen aus.
            Check("main/Identd", "Enable Ident", false),
            Check("main/IdentOnly", "Only while a connection is being made", true),
            Cols(vec![Text("main/Identd User", "User ID", "")], vec![Text("main/Identd SYS", "System", "UNIX"), Spin("main/Identd Port", "Port", "", 113, 1, 65535)]),
        ]},
        // 10
        Page { title: "Keep Alives", parent: Some(7), body: vec![
            Check("main/KAOn", "Keep connections alive", false),
            Combo("main/KACmd", "Command to stay connected", &["NOOP", "PWD", "TYPE A", "TYPE I", "STAT", "SYST"], 0),
            Spin("main/Idle Time", "Interval", "seconds", 120, 5, 3600),
            CheckSpin("main/KAStopOn", "Give up staying connected after", false, "main/KALV", 30, "minutes"),
            Check("main/KAXfer", "Send NOOP command during transfer. (not recommended)", false),
            Note("May help when the connection breaks off during transfers. Some servers cannot handle it and then cause other errors."),
        ]},
        // 11
        Page { title: "FTP", parent: Some(7), body: vec![
            H("How data connections are opened"),
            Combo("main/PASVDefault", "", &["Passive Mode (PASV)", "Active Mode (PORT)"], 0),
            H("Active Mode (PORT)"),
            Check("main/LPR", "Use only these local ports", false),
            Cols(vec![Spin("main/LoPort", "Minimum", "", 1024, 1, 65535)], vec![Spin("main/HiPort", "Maximum", "", 2048, 1, 65535)]),
            Check("main/CustomIPOn", "Report this address instead", false),
            Text("main/CustomIP", "", ""),
            Check("main/CustomIPNon21", "Only for ports other than 21 and with SSL/TLS", false),
            H("List Parameters"),
            Combo("main/ListParams", "", &["Show hidden files (-a)", "(none)", "-al", "-la"], 0),
        ]},
        // 12
        Page { title: "SFTP Encryption", parent: Some(7), body: vec![
            Cols(vec![Algo("main/SftpCipherList2", "Ciphers", SFTP_CIPHERS, CIPHERS_ON)], vec![Algo("main/SftpMACList2", "MACs", SFTP_MACS, MACS_ON), Algo("main/SftpKEXList2", "Key exchange", SFTP_KEX, KEX_ON)]),
            Note("Fileject negotiates the strongest of these that both sides support."),
            Note("Group exchange is always tried last. If a list has nothing checked, the defaults apply."),
        ]},
        // 13
        Page { title: "Transfer", parent: None, body: vec![
            H("Transfer &Mode"),
            Combo("main/TransferMode", "", &["Auto", "Binary", "ASCII"], 0),
            Check("main/Smart", "Decide by content when set to Auto", true),
            H("On transfer complete (default)"),
            Check("main/ResetRetry", "Run failed transfers once more at the end", false),
            Combo("main/OnComplete", "", &["Idle", "&Disconnect", "Quit Fileject", "Shut down Windows"], 0),
            Check("main/ShowConfirm", "Show confirmation", true),
            H("Try failed transfers again"),
            Check("main/MvFail2Btm", "Put at the end of the queue before the next attempt", false),
            Spin("main/RF_UPLD", "Upload", "Times", 3, 0, 99),
            Spin("main/RF_DNLD", "Download", "Times", 3, 0, 99),
            Spin("main/RF_FXP", "Server to server", "Times", 0, 0, 99),
        ]},
        // 14
        Page { title: "Options", parent: Some(13), body: vec![
            Check("main/FreeSpace", "Before a download, check that the disk has room", false),
            Check("main/Flash", "Flash the window when all transfers are done", false),
            H("Advanced"),
            Check("main/RmEmpty", "Delete a new folder if nothing could be uploaded", false),
            Check("main/FollowLinks", "Include linked folders and their content", true),
            Check("main/APPE", "Resume uploads with APPE", false),
            Check("main/CloseUnused", "Disconnect idle servers while transferring", true),
            Check("main/RmFailed", "Take failed transfers out of the queue", false),
            H("Stalled Transfers"),
            CheckSpin("main/StallOn", "Start again when nothing arrives for", true, "main/TSTO", 60, "seconds"),
            H("Capitals in file names"),
            Combo("main/CaseUp", "Upload", &["Leave as is", "Lower case", "Upper case"], 0),
            Combo("main/CaseDown", "Download", &["Leave as is", "Lower case", "Upper case"], 0),
            Combo("main/CaseFxp", "Server to server", &["Leave as is", "Lower case", "Upper case"], 0),
        ]},
        // 15
        Page { title: "Compression", parent: Some(13), body: vec![
            H("FTP - MODE Z"),
            Check("comp/List", "List", true),
            Check("comp/Down", "Download", true),
            Check("comp/Up", "Upload", true),
            Check("comp/Fxp", "FXP", false),
            Check("comp/Lan", "Not for servers in the local network", true),
            H("SFTP"),
            Check("comp/Sftp", "Enable compression", true),
            Check("comp/SftpLan", "Not for servers in the local network", true),
        ]},
        // 16
        Page { title: "Speed Limits", parent: Some(13), body: vec![
            CheckSpin("main/DSLOn", "Limit the download speed", true, "main/DSL", 10240, "KB/s"),
            CheckSpin("main/USLOn", "Limit the upload speed", false, "main/USL", 90, "KB/s"),
            Check("main/SLLan", "Not for servers in the local network", false),
        ]},
        // 17
        Page { title: "Taskbar Caption", parent: Some(13), body: vec![
            Text("main/tbCapFTP", "&Transfer", "Fileject %s %ttr %p %n"),
            Text("main/tbCapFXP", "FXP Transfer", "Fileject %ttr %te %n"),
            Special("captionvars"),
        ]},
        // 18
        Page { title: "Interface", parent: None, body: vec![
            H("Layout"),
            Cols(vec![Combo("ui/Main", "Main", &["Vertical", "&Horizontal"], 0), Combo("ui/QS", "Queue/Status", &["Vertical", "&Horizontal"], 0)],
                 vec![Combo("ui/Tree", "Folder tree", &["Vertical", "&Horizontal"], 0)]),
            H("Position"),
            Cols(vec![Combo("ui/QSPos", "Queue/Status", &["Bottom", "Top"], 0)], vec![Combo("ui/GraphPos", "Transfer Graph", &["Under Status", "Bottom", "Top"], 0)]),
            H("Display"),
            Cols(vec![Combo("ui/Icons", "List Icons", &["&Details"], 0), Spin("ui/MenuBreak", "New menu column after (lines)", "0 means unlimited", 25, 0, 200)],
                 vec![Combo("ui/SpeedFmt", "Speed Format", &["Auto", "KB/s", "MB/s"], 0), Combo("ui/SizeFmt", "Size Format", &["Auto", "Bytes", "KB", "MB"], 0)]),
        ]},
        // 19
        Page { title: "Colors", parent: Some(18), body: vec![
            Cols(vec![
                H("File Listing"),
                Color("color/ListText", "Text", [0, 0, 0]),
                Color("color/ListBg", "Background", [255, 255, 255]),
                Color("color/ListBgOff", "Background (offline)", [240, 240, 240]),
            ], vec![
                H("Information Bar"),
                Color("color/InfoActive", "Active", [0xc9, 0xec, 0x52]),
                Color("color/InfoNormal", "Normal", [0xf5, 0xf5, 0xf5]),
            ]),
            H("Status Window"),
            Cols(vec![
                Color("color/Command", "Command", [0, 0, 0]),
                Color("color/Reply", "Reply, left side", [0, 0, 255]),
                Color("color/Reply2", "Reply, right side", [0, 128, 0]),
                Color("color/Error", "Error", [255, 0, 0]),
            ], vec![
                Color("color/Info", "Info", [128, 0, 0]),
                Color("color/QDone", "Queue Complete", [128, 0, 0]),
                Color("color/Url", "URL", [0xf0, 0x6a, 0x2a]),
                Color("color/Marked", "Marked", [255, 0, 0]),
                Color("color/LogBg", "Background", [255, 255, 255]),
            ]),
            H("Transfer Progressbar"),
            Cols(vec![Color("color/ProgOld", "Existing Progress", [0xd4, 0xf0, 0x1c])], vec![Color("color/ProgNew", "New Progress", [0xd4, 0xf0, 0x1c])]),
        ]},
        // 20
        Page { title: "Graph", parent: Some(18), body: vec![
            H("Options"),
            Cols(vec![Check("Graph/COC", "Start a new graph with each connection", false), Combo("Graph/MVT", "Monitor", &["Only during a connection", "Always"], 0), Combo("Graph/V", "Scale Values", &["Both", "Left", "Right"], 0)],
                 vec![Check("Graph/GH", "Never show the info window", false), Combo("Graph/7", "Grid Style", &["Solid", "Dotted"], 0), Combo("Graph/8", "Type", &["Solid", "Line"], 0)]),
            H("Max Value"),
            Cols(vec![Combo("Graph/M", "", &["Auto", "Fixed"], 0)], vec![Text("Graph/MV", "", "")]),
            H("Colors"),
            Cols(vec![Color("Graph/C1", "&Transfer", [0x80, 0x99, 0x00]), Color("Graph/C2", "Text", [0, 0, 0]), Color("Graph/C3", "Grid", [0x66, 0x66, 0x66])],
                 vec![Color("Graph/C4", "Border", [0x66, 0x66, 0x66]), Color("Graph/C5", "Graph background", [255, 255, 255]), Color("Graph/C6", "Background", [240, 240, 240])]),
        ]},
        // 21
        Page { title: "File Browser", parent: Some(18), body: vec![
            H("Sort file lists by"),
            Cols(vec![Radio("browse/LAsc", &["A-Z", "Z-A"], 0), Combo("browse/LCol", "Local", &["Name", "Size", "Date Modified"], 0)],
                 vec![Radio("browse/RAsc", &["A-Z", "Z-A"], 0), Combo("browse/RCol", "Remote", &["Name", "Size", "Date Modified", "Owner", "Group", "Attrib"], 0)]),
            H("File List"),
            Check("browse/AutoCols", "Fit file list columns to their content", true),
            Check("browse/AutoQCols", "Fit queue columns to their content", true),
            Check("browse/DirsTop", "List folders first", true),
            Check("browse/LinksWithDirs", "List linked folders after normal ones", true),
            Check("browse/FullRow", "Highlight the whole row", true),
            Check("browse/Grid", "Grid lines", false),
            H("Folder Tree"),
            Check("browse/TreeExpand", "Expand folders on their own", true),
            Check("browse/TreeDbl", "Open folders with a double click", false),
            H("Local Browser"),
            Check("browse/ShellIcons", "Simple icons for all file types", true),
            Check("main/ShowHidden", "Show hidden entries and drives", true),
        ]},
        // 22: für frei belegbare Kürzel (keys.rs).
        Page { title: "Shortcuts", parent: Some(18), body: vec![
            H("Shortcuts"),
            Special("shortcuts"),
        ]},
        // 23: Einstellungen des internen Editors.
        Page { title: "Internal Editor", parent: Some(0), body: vec![
            H("Display"),
            Check("edit/Wrap", "Wrap long lines", false),
            Combo("edit/Enc", "Default encoding:", &["UTF-8", "ANSI (Windows-1252)"], 0),
            H("Font"),
            Spin("edit/Font", "", "Font size", 13, 8, 40),
            Color("edit/Fg", "Text color", [0, 0, 0]),
            Color("edit/Bg", "Default background", [255, 255, 255]),
            H("Behavior"),
            CheckSpin("edit/WarnOn", "Show warning when editing files larger than", true, "edit/WarnKB", 10240, "KB"),
        ]},
        // 24: PuTTY.
        Page { title: "Applications", parent: Some(0), body: vec![
            H("External Applications"),
            Special("putty"),
            Check("putty/Pass", "Remember session password and pass it to PuTTY (SSH)", false),
            Check("putty/Telnet", "Open Telnet sessions in PuTTY for FTP sessions", false),
            Check("putty/Auto", "Automatically open new sessions in PuTTY", false),
            Combo("putty/RegKey", "PuTTY registry key:", &["Software\\SimonTatham\\PuTTY", "Software\\9bis.com\\KiTTY"], 0),
            Note("If a saved PuTTY session has the name of the site, it is loaded (colors, font)."),
        ]},
        // 25: LiveUpdate (update.rs); Adresse und Anmeldung nur, wenn die Fassung sie freigibt
        Page { title: "LiveUpdate", parent: Some(0), body: {
            let mut b = vec![Special("updateauto"), Combo("update/Beta", "Release Type", &["Final", "Beta"], 0)];
            if crate::edition::UPDATE_EDITABLE {
                b.extend([
                    Text("update/Url", "Release address (Gitea or GitHub)", crate::edition::UPDATE_URL),
                    Cols(vec![Text("update/User", "User", "")], vec![Special("updatepass")]),
                    Note("Login of an account with read access. Without a user name the field is used as access token."),
                ]);
            }
            b.extend([Btn("Check now", "updatecheck"), Special("updateinfo")]);
            b
        }},
    ]
}

/// The Site Manager's tabs after "General" (General is drawn by dialogs.rs). Values live in
/// the site's own keys; a missing key means "use the global setting".
pub fn site_tab(name: &str) -> Vec<W> {
    use W::*;
    match name {
        "options" => vec![
            H("Options"),
            Tri("CacheDirs", "Cache directories"),
            Tri("SkipList", "Skip files on the list"),
            Tri("AntiIdle", "Send a command now and then to stay connected"),
            Tri("SyncBrowse", "Switch on synchronized browsing once connected"),
            H("Character Encoding"),
            ComboG("CPIdx", "", &["(auto detect)", "UTF-8", "Windows-1252", "ISO-8859-1", "ISO-8859-15", "IBM850"]),
            Check("StrictCP", "Reject names in a wrong character set", false),
            H("Web address for \"Copy URL\""),
            Cols(vec![Text("http", "HTTP URL", "")], vec![Text("webroot", "Folder on the server that holds the website", "")]),
        ],
        "connection" => vec![
            H("Connection"),
            Cols(vec![
                CheckSpin("delayOn", "Retry Delay", false, "delay", 3, "seconds"),
                CheckSpin("retryOn", "Retry Count", false, "retry", 3, "Times"),
            ], vec![
                BindIp("Bind", "Local IP address to use", true),
                Text("ident", "User ID for Ident", ""),
            ]),
            H("TCP buffer"),
            Cols(vec![ComboG("SBS", "Send", &["(auto detect)", "8 KB", "16 KB", "32 KB", "64 KB", "128 KB", "256 KB", "512 KB", "768 KB", "1024 KB"])],
                 vec![ComboG("RBS", "Receive", &["(auto detect)", "8 KB", "16 KB", "32 KB", "64 KB", "128 KB", "256 KB", "512 KB", "768 KB", "1024 KB"])]),
            Memo("cmd", "Commands to send after the login"),
        ],
        "transfer" => vec![
            Cols(vec![
                H("Rules for transfers"),
                Btn("Custom Rules", "rules"),
                Btn("Own skip list", "skiplist"),
            ], vec![
                H("Speed Limits"),
                CheckSpin("DSLOn", "Download", false, "DSL", 25, "KB/s"),
                CheckSpin("USLOn", "Upload", false, "USL", 25, "KB/s"),
            ]),
            H("Capitals in file names"),
            ComboG("CaseUp", "Upload", &["Leave as is", "Lower case", "Upper case"]),
            ComboG("CaseDown", "Download", &["Leave as is", "Lower case", "Upper case"]),
            ComboG("CaseFxp", "Server to server", &["Leave as is", "Lower case", "Upper case"]),
            H("How servers exchange files"),
            Combo("FxpMethod", "", &["Direct (FXP)", "Through this computer (works with any protocol)"], 0),
            Cols(vec![Check("FxpRetrPort", "Transfer From (RETR) / Active Mode (PORT)", false)], vec![Check("FxpStorPasv", "Transfer To (STOR) / Passive Mode (PASV)", false)]),
        ],
        "ftp" => vec![
            Cols(vec![
                H("List Command"),
                Combo("ListCmd", "", &["(auto detect)", "LIST", "MLSD", "STAT -l"], 0),
                H("How data connections are opened"),
                Special("datamode"),
            ], vec![
                H("List Parameters"),
                ComboG("ListParams", "", &["Show hidden files (-a)", "(none)", "-al", "-la"]),
                H("Resume Support"),
                Combo("Resume", "", &["(auto detect)", "REST STREAM", "Disabled"], 0),
            ]),
            H("Options"),
            Tri("SiteIPPasv", "In passive mode, connect to the site's own address"),
            Tri("ForceIP", "Announce this IP address in active mode"),
            Tri("APPE", "Resume uploads with APPE"),
            Tri("NoFeat", "The server does not know the FEAT command"),
            Tri("NoopXfer", "Send NOOP during transfer (not recommended)"),
            Cols(vec![
                H("Compression (MODE Z)"),
                Cols(vec![Tri("ZList", "List"), Tri("ZDown", "Download")], vec![Tri("ZUp", "Upload"), Tri("ZFxp", "FXP")]),
            ], vec![
                H("Advanced"),
                Text("account", "Account", ""),
            ]),
        ],
        "ssl" => vec![
            H("Options"),
            Check("SecList", "Encrypt file lists", true),
            Check("SecXfer", "Encrypt transferred files", true),
            Check("SecFxp", "Secure site to site transfers (not supported by all servers)", false),
            Check("NoFpData", "Skip the certificate check on data connections", false),
            Check("CCC", "Send commands unencrypted once logged in (CCC)", false),
            H("Ciphers"),
            Text("ssl_ciphers", "", ""),
            H("Server Certificate"),
            Special("servercert"),
        ],
        "sftp" => vec![
            Special("keypass"),
            Tri("SftpComp", "Use Compression"),
            H("Encryption"),
            ComboG("SftpEnc", "", &["Custom"]),
            Cols(vec![Algo("SftpCipherList2", "Ciphers", SFTP_CIPHERS, CIPHERS_ON)], vec![Algo("SftpMACList2", "MACs", SFTP_MACS, MACS_ON), Algo("SftpKEXList2", "Key exchange", SFTP_KEX, KEX_ON)]),
        ],
        "bookmarks" => vec![Special("bookmarks")],
        _ => vec![Special("stats")],
    }
}

/// Sound event names (Preferences > Sound Events).
pub const SOUND_EVENTS: &[&str] = &[
    "Connect", "Disconnect", "Connection lost", "Queue Complete", "Error", "File Exists", "Sent a keep-alive", "Transfer Error",
    "Schedule Start", "Schedule End", "Site File Search Complete", "Calculate used site space complete", "Edited file is back on the server",
];
pub const SOUNDS: &[&str] = &["None", "Asterisk", "Default", "Exclamation", "Question", "Sto&p", "PC speaker"];

/// Play the sound chosen for an event, when sound events are on.
pub fn play(ini: &crate::data::Ini, event: usize) {
    if ini.get_num("sounds", "Active", 0) != 1 {
        return;
    }
    let s: usize = ini.get_num("sounds", &format!("E{event}"), 0);
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let t = match s {
            1 => MB_ICONASTERISK,
            2 => MB_OK,
            3 => MB_ICONEXCLAMATION,
            4 => MB_ICONQUESTION,
            5 => MB_ICONHAND,
            6 => 0xFFFFFFFF,
            _ => return,
        };
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(t);
    }
    #[cfg(not(windows))]
    let _ = s;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_own_symbol() {
        for (title, art) in [("Graph", Art::Overview), ("Shortcuts", Art::Keyboard), ("Internal Editor", Art::Edit), ("LiveUpdate", Art::Refresh)] {
            assert!(super::page_art(page_no(title)) == art, "Symbol von {title}");
        }
        let arts: Vec<_> = (0..super::pref_pages().len()).map(super::page_art).collect();
        assert!(!arts.contains(&crate::iconui::Art::Page), "Seite ohne Symbol: {arts:?}");
        assert_eq!(arts.iter().collect::<std::collections::HashSet<_>>().len(), arts.len(), "doppelt: {arts:?}");
    }

    #[test]
    fn dead_options_are_gone() {
        // Diese Felder hatten nie eine Wirkung und fliegen raus.
        let pages = pref_pages();
        let titles: Vec<_> = pages.iter().map(|p| p.title).collect();
        for t in ["Live Update", "Toolbar", "Fonts"] {
            assert!(!titles.contains(&t), "Seite {t} ist noch da");
        }
        let keys: Vec<_> = defaults(&pages).into_iter().map(|(k, _)| k).collect();
        for k in ["main/UrlMon", "main/IEP", "main/HiColor", "main/MonoIcon", "main/ReaderCaption", "color/Blend", "browse/Overlay", "comp/Ssl", "comp/SslLan"] {
            assert!(!keys.contains(&k), "{k} ist noch da");
        }
        let sftp = defaults(&[Page { title: "", parent: None, body: site_tab("sftp") }]);
        assert!(sftp.iter().all(|(k, _)| *k != "SftpServer"), "SFTP-Server-Typ ist noch da");
        let ssl = site_tab("ssl");
        assert!(!ssl.iter().any(|w| matches!(w, W::Tri("SslComp", _))), "SSL-Kompression der Seite ist noch da");
    }

    #[test]
    fn tree_lists_children_under_their_parent() {
        let pages = pref_pages();
        let order = tree_order(&pages);
        assert_eq!(order.len(), pages.len());
        let pos = |k: usize| order.iter().position(|&x| x == k).unwrap();
        // Interner Editor gehört unter Allgemein (0), also vor Verbindung
        let next_top = pages.iter().enumerate().skip(1).find(|(_, p)| p.parent.is_none()).map(|(k, _)| k).unwrap();
        assert!(pos(page_no("Internal Editor")) < pos(next_top) && page_no("Internal Editor") > 0);
        for (k, pg) in pages.iter().enumerate() {
            if let Some(par) = pg.parent {
                let between = &order[pos(par) + 1..pos(k)];
                assert!(between.iter().all(|&x| pages[x].parent.is_some()), "{} steht nicht unter seiner Oberseite", pg.title);
            }
        }
    }

    #[test]
    fn every_parent_is_an_earlier_top_page() {
        let pages = pref_pages();
        for (i, p) in pages.iter().enumerate() {
            if let Some(par) = p.parent {
                assert!(par < i && pages[par].parent.is_none(), "{} zeigt auf {par}", p.title);
            }
        }
    }
}

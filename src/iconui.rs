//! Menüzeilen, Knöpfe und Fensterköpfe mit Symbol. Symbole gibt es nur mit einem Theme,
//! "Classic" bleibt ohne.

use egui::{vec2, Atom, Button, Color32, Rect, Response, Stroke, Ui};
pub use frameject::look::Art;

/// Kantenlänge der Symbole in Menüs, Knöpfen und Fensterköpfen.
pub const SIDE: f32 = 16.0;
/// Abstand vom Symbol zur Schrift in Menüs.
const MENU_GAP: f32 = 14.0;

/// Symbol in den Farben des laufenden Themes.
pub fn paint(p: &egui::Painter, r: Rect, art: Art, enabled: bool) {
    frameject::look::paint_art(p, r, art, crate::style::is_dark(), enabled);
}

/// Symbol als Baustein eines Knopfes, `None` hält nur den Platz frei.
fn atom(art: Option<Art>) -> Atom<'static> {
    Atom::paint(vec2(SIDE, SIDE), move |ui, a| {
        if let Some(art) = art {
            paint(ui.painter(), a.rect, art, true);
        }
    })
}

/// Menüeintrag mit Symbol links.
pub fn mi(art: Art, text: impl Into<String>) -> Button<'static> {
    let text = text.into();
    if crate::style::modern() { Button::new((atom(Some(art)), text)).gap(MENU_GAP) } else { Button::new(text) }
}

/// Knopf in einem Dialog: Symbol am linken Rand, Schrift mittig im Rest.
pub fn bt(art: Art, text: impl Into<String>) -> Button<'static> {
    let text = text.into();
    if crate::style::modern() { Button::new((atom(Some(art)), Atom::grow(), text, Atom::grow())).gap(2.0) } else { Button::new(text) }
}

/// Mindestbreite eines Knopfes mit Symbol: Innenabstand, Symbol, Lücke, Schrift.
pub fn button_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    (ui.painter().layout_no_wrap(text.to_string(), font, Color32::BLACK).size().x + 2.0 * 4.0 + SIDE + 6.0).ceil()
}

/// Kleinster Abstand zwischen Knöpfen, die zusammenrücken mussten.
const TIGHT: f32 = 4.0;

/// Knöpfe einer Zeile, `(x, Grundbreite, gebraucht)` von links nach rechts, auf ihre
/// Breite bringen. Sie wachsen nach links und schieben die Nachbarn weiter, die rechte Kante der
/// Zeile bleibt stehen. Ein Knopf am linken Rand wächst nach rechts.
fn spread(row: &[(f32, f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = vec![(0.0, 0.0); row.len()];
    let mut limit = f32::MAX;
    for (k, &(x, w, need)) in row.iter().enumerate().rev() {
        let gap = if k == 0 { 0.0 } else { (x - row[k - 1].0 - row[k - 1].1).clamp(0.0, TIGHT) };
        let wide = w.max(need);
        out[k] = ((x + w).min(limit) - wide, wide);
        limit = out[k].0 - gap;
    }
    let mut from = row.first().map_or(0.0, |r| r.0.min(8.0));
    for (k, o) in out.iter_mut().enumerate() {
        o.0 = o.0.max(from);
        from = o.0 + o.1 + row.get(k + 1).map_or(0.0, |n| (n.0 - row[k].0 - row[k].1).clamp(0.0, TIGHT));
    }
    out
}

/// Knöpfe einer Zeile aus diesem und dem letzten Durchlauf.
#[derive(Clone, Default)]
struct Row {
    pass: u64,
    last: Vec<(f32, f32, f32)>,
    now: Vec<(f32, f32, f32)>,
}

/// Platz `(x, Breite)` eines Knopfes in der Zeile `id`. Die Nachbarn rechts davon kommen erst
/// noch, deshalb zählt der letzte Durchlauf; kannte der den Knopf nicht, zeichnet egui das Bild
/// gleich noch einmal.
pub fn place_in_row(ui: &Ui, id: egui::Id, x: f32, w: f32, text: &str) -> (f32, f32) {
    let me = (x, w, button_width(ui, text));
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let row = ctx.data_mut(|d| {
        let r = d.get_temp_mut_or_default::<Row>(id);
        if r.pass != pass {
            r.pass = pass;
            r.last = std::mem::take(&mut r.now);
            r.last.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        r.now.push(me);
        r.last.clone()
    });
    match row.iter().position(|b| *b == me) {
        Some(k) => spread(&row)[k],
        None => {
            ctx.request_discard("Knopfzeile");
            spread(&[me])[0]
        }
    }
}

/// Knopf zum Durchsuchen: offener Ordner, in "Classic" drei Punkte.
pub fn browse() -> Button<'static> {
    if crate::style::modern() { Button::new(atom(Some(Art::Open))) } else { Button::new("...") }
}

/// Untermenü mit Symbol.
pub fn sub(ui: &mut Ui, art: Art, text: impl Into<String>, add: impl FnOnce(&mut Ui)) {
    if crate::style::modern() {
        use egui::containers::menu::SubMenuButton;
        SubMenuButton::from_button(mi(art, text).right_text(SubMenuButton::arrow_atom(None))).ui(ui, add);
    } else {
        ui.menu_button(text.into(), add);
    }
}

/// Eintrag einer Auswahl, von der genau einer gilt: Haken in der Symbolspalte, in "Classic"
/// ein Optionsfeld.
pub fn choice(ui: &mut Ui, on: bool, text: impl Into<String>) -> Response {
    let text = text.into();
    if !crate::style::modern() {
        return ui.radio(on, text);
    }
    let r = ui.add(Button::new((atom(on.then_some(Art::Check)), text.clone())).gap(MENU_GAP));
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), on, text.clone()));
    r
}

/// Eintrag zum Ein- und Ausschalten: mit Theme das Symbol links und der Haken rechts, in
/// "Classic" nur der Haken links wie in Windows 11, kein Kästchen. `true`, wenn geklickt.
pub fn check_item(ui: &mut Ui, art: Art, on: bool, text: impl Into<String>, key: &str) -> bool {
    toggle(ui, atom(Some(art)), on, text.into(), key)
}

fn toggle(ui: &mut Ui, left: Atom<'static>, on: bool, text: String, key: &str) -> bool {
    let r = if crate::style::modern() {
        let b = Button::new((left, text.clone())).gap(MENU_GAP);
        ui.add(if on { b.shortcut_text((key.to_string(), atom(Some(Art::Check)))) } else { b.shortcut_text(key.to_string()) })
    } else {
        let r = ui.add(Button::new(format!("      {text}")).shortcut_text(key.to_string()));
        if on {
            let c = egui::pos2(r.rect.left() + 17.0, r.rect.center().y);
            let stroke = Stroke::new(1.6, crate::style::pal().text);
            ui.painter().line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.5), c + vec2(5.0, -4.0)], stroke);
        }
        r
    };
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, text.clone()));
    r.clicked()
}

/// Knopf nur mit Symbol, in Listenköpfen und Werkzeugleisten der Dialoge.
pub fn tool(ui: &mut Ui, size: egui::Vec2, art: Art, tip: &str, enabled: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let pal = crate::style::pal();
    if enabled && resp.hovered() {
        ui.painter().rect_filled(r, crate::style::RADIUS_CONTROL, if resp.is_pointer_button_down_on() { pal.control_pressed } else { pal.control_hover });
    }
    paint(ui.painter(), Rect::from_center_size(r.center(), vec2(SIDE, SIDE)), art, enabled);
    let name = tip.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name.clone()));
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    enabled && clicked
}

#[cfg(test)]
mod tests {
    use super::spread;

    #[test]
    fn buttons_that_fit_stay_where_they_are() {
        assert_eq!(spread(&[(8.0, 80.0, 60.0), (218.0, 80.0, 80.0), (311.0, 80.0, 50.0)]), [(8.0, 80.0), (218.0, 80.0), (311.0, 80.0)]);
    }

    #[test]
    fn wide_buttons_grow_to_the_left_and_push_their_neighbours() {
        // OK, Abbrechen, Übernehmen: rechte Kante 468 bleibt stehen
        let r = spread(&[(231.0, 72.0, 45.0), (314.0, 72.0, 90.0), (396.0, 72.0, 100.0)]);
        assert_eq!(r, [(198.0, 72.0), (274.0, 90.0), (368.0, 100.0)]);
    }

    #[test]
    fn left_button_grows_to_the_right() {
        assert_eq!(spread(&[(0.0, 72.0, 96.0)]), [(0.0, 96.0)]);
        assert_eq!(spread(&[(10.0, 75.0, 96.0), (287.0, 75.0, 75.0)])[0], (8.0, 96.0));
    }
}

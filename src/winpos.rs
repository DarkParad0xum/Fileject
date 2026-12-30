//! Lage des Hauptfensters merken: [window] Place und State (2 = maximiert). Früher standen dort
//! Left, Top, Width und Height (außen, mit Rahmen), sie gelten bis zum ersten Beenden weiter.

use crate::data::Ini;
use frameject::placement::Place;

/// Innenmaß ohne gemerkte Lage.
pub const SIZE: [f32; 2] = [1325.0, 1033.0];

/// Gemerkter Platz und ob das Fenster maximiert war.
pub fn load(ini: &Ini) -> (Option<Place>, bool) {
    let old = || {
        let n = |key: &str| ini.get("window", key).and_then(|v| v.trim().parse::<f32>().ok()).map(|v| v.round() as i32);
        Place::parse(&format!("{}:{}:{}:{}:96", n("Left")?, n("Top")?, n("Width")?, n("Height")?))
    };
    (ini.get("window", "Place").and_then(Place::parse).or_else(old), ini.get_num("window", "State", 0) == 2)
}

pub fn store(ini: &mut Ini, place: Place, maximized: bool) {
    ini.set("window", "Place", place.to_string());
    ini.set("window", "State", if maximized { "2" } else { "0" });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_round_trip_and_the_old_keys() {
        assert_eq!(load(&Ini::default()), (None, false));
        let mut ini = Ini::parse("[window]\r\nLeft=120\r\nTop=80\r\nWidth=1513\r\nHeight=938\r\nState=2\r\n");
        let (old, maximized) = load(&ini);
        assert_eq!((old.map(|p| p.to_string()).as_deref(), maximized), (Some("120:80:1513:938:96"), true));
        let new = Place::parse("10:20:1400:900:144").unwrap();
        store(&mut ini, new, false);
        assert_eq!(load(&ini), (Some(new), false), "der neue Eintrag geht vor");
    }
}

//! Optionen > Filter: ASCII-Masken, Prioritätsliste und Hervorheben. Die
//! Übersprungliste steht in skip.rs.
//!
//! Gespeichert in den Abschnitten [ASCII], [PRIORITY] und [highlight]
//! (hier "maske|rrggbb").

use egui::Color32;

/// Rang in der Prioritätsliste: Index der ersten passenden Maske, sonst ans Ende.
pub fn priority_rank(masks: &[String], name: &str) -> usize {
    masks.iter().position(|m| crate::files::wildcard(m, name)).unwrap_or(masks.len())
}

/// Welcher der wartenden Einträge als Nächstes dran ist (Position in `names`).
pub fn pick_next<'a>(masks: &[String], names: impl Iterator<Item = &'a str>) -> Option<usize> {
    names.enumerate().min_by_key(|(k, n)| (priority_rank(masks, n), *k)).map(|(k, _)| k)
}

pub fn highlight(rules: &[(String, Color32)], name: &str) -> Option<Color32> {
    rules.iter().find(|(m, _)| crate::files::wildcard(m, name)).map(|(_, c)| *c)
}

pub fn encode_highlight(rules: &[(String, Color32)]) -> String {
    rules.iter().map(|(m, c)| format!("{m}|{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())).collect::<Vec<_>>().join("\n")
}

pub fn decode_highlight(s: &str) -> Vec<(String, Color32)> {
    s.lines()
        .filter_map(|l| {
            let (m, c) = l.rsplit_once('|')?;
            let n = u32::from_str_radix(c.trim(), 16).ok()?;
            (!m.trim().is_empty()).then(|| (m.trim().to_string(), Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    #[test]
    fn priority_rank_is_the_first_matching_mask() {
        let m = vec!["*.sfv".to_string(), "*.nfo".to_string()];
        assert_eq!(priority_rank(&m, "a.SFV"), 0);
        assert_eq!(priority_rank(&m, "a.nfo"), 1);
        assert_eq!(priority_rank(&m, "a.rar"), 2, "ohne Treffer ans Ende");
        let waiting = ["a.rar", "b.nfo", "c.sfv", "d.sfv"];
        assert_eq!(pick_next(&m, waiting.iter().copied()), Some(2), "erste der besten");
        assert_eq!(pick_next(&m, std::iter::empty()), None);
    }

    #[test]
    fn highlight_takes_the_first_match_and_round_trips() {
        let rules = vec![("*.sfv".to_string(), Color32::from_rgb(0, 128, 0)), ("*".to_string(), Color32::RED)];
        assert_eq!(highlight(&rules, "x.sfv"), Some(Color32::from_rgb(0, 128, 0)));
        assert_eq!(highlight(&rules, "x.zip"), Some(Color32::RED));
        assert_eq!(highlight(&[], "x"), None);
        assert_eq!(decode_highlight(&encode_highlight(&rules)), rules);
        assert_eq!(decode_highlight("kaputt"), vec![], "ohne Farbe kein Eintrag");
    }
}

//! Werkzeuge > Serverdateisuche: welche Einträge zu den Suchangaben passen.

use crate::files::FileEntry;
use chrono::NaiveDate;

/// Reiter "Datum".
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DateRule {
    #[default]
    Any,
    Between(NaiveDate, NaiveDate),
    LastMonths(u32),
    LastDays(u32),
}

#[derive(Clone, Debug, Default)]
pub struct Criteria {
    pub masks: Vec<String>,
    /// Reiter "Erweitert" > Typ: 0 alle, 1 Dateien, 2 Ordner.
    pub kind: u8,
    /// Größe ist: 0 egal, 1 mindestens, 2 höchstens (in KB).
    pub size_rule: u8,
    pub size_kb: u64,
    pub date: DateRule,
}

/// Masken aus dem Namensfeld: mit ";" getrennt; ohne * oder ? heißt "enthält".
pub fn parse_masks(s: &str) -> Vec<String> {
    let v: Vec<String> = s
        .split(';')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(|m| if m.contains(['*', '?']) { m.to_string() } else { format!("*{m}*") })
        .collect();
    if v.is_empty() { vec!["*".to_string()] } else { v }
}

pub fn matches(c: &Criteria, e: &FileEntry, today: NaiveDate) -> bool {
    if !c.masks.iter().any(|m| crate::files::wildcard(m, &e.name)) {
        return false;
    }
    match c.kind {
        1 if e.is_dir => return false,
        2 if !e.is_dir => return false,
        _ => {}
    }
    let limit = c.size_kb * 1024;
    match c.size_rule {
        1 if e.size < limit => return false,
        2 if e.size > limit => return false,
        _ => {}
    }
    let from = match &c.date {
        DateRule::Any => return true,
        DateRule::Between(a, b) => {
            return e.modified.is_some_and(|m| m.date() >= *a && m.date() <= *b);
        }
        DateRule::LastMonths(n) => today.checked_sub_months(chrono::Months::new(*n)),
        DateRule::LastDays(n) => today.checked_sub_days(chrono::Days::new(*n as u64)),
    };
    match (from, e.modified) {
        (Some(f), Some(m)) => m.date() >= f,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::FileEntry;
    use chrono::NaiveDate;

    fn e(name: &str, is_dir: bool, size: u64, date: Option<(i32, u32, u32)>) -> FileEntry {
        FileEntry { name: name.into(), is_dir, size, modified: date.map(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap()), ..Default::default() }
    }

    #[test]
    fn masks_split_on_semicolons_and_plain_text_means_contains() {
        assert_eq!(parse_masks("*.txt; *.log"), ["*.txt", "*.log"]);
        assert_eq!(parse_masks("bericht"), ["*bericht*"]);
        assert_eq!(parse_masks("  "), ["*"]);
    }

    #[test]
    fn name_type_size_and_date_all_have_to_fit() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let mut c = Criteria { masks: parse_masks("*.txt"), ..Default::default() };
        assert!(matches(&c, &e("A.TXT", false, 10, None), today));
        assert!(!matches(&c, &e("a.log", false, 10, None), today));
        c.kind = 2;
        assert!(!matches(&c, &e("a.txt", false, 10, None), today), "nur Ordner");
        c.kind = 1;
        c.size_rule = 1;
        c.size_kb = 2;
        assert!(!matches(&c, &e("a.txt", false, 2047, None), today), "mindestens 2 KB");
        assert!(matches(&c, &e("a.txt", false, 2048, None), today));
        c.size_rule = 2;
        assert!(!matches(&c, &e("a.txt", false, 2049, None), today), "höchstens 2 KB");
        c.size_rule = 0;
        c.date = DateRule::LastDays(10);
        assert!(matches(&c, &e("a.txt", false, 1, Some((2026, 11, 7))), today));
        assert!(!matches(&c, &e("a.txt", false, 1, Some((2026, 11, 5))), today));
        assert!(!matches(&c, &e("a.txt", false, 1, None), today), "ohne Datum passt kein Datumsfilter");
        c.date = DateRule::LastMonths(1);
        assert!(matches(&c, &e("a.txt", false, 1, Some((2026, 10, 20))), today));
        assert!(!matches(&c, &e("a.txt", false, 1, Some((2026, 10, 1))), today));
        c.date = DateRule::Between(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), NaiveDate::from_ymd_opt(2026, 1, 31).unwrap());
        assert!(matches(&c, &e("a.txt", false, 1, Some((2026, 1, 31))), today));
        assert!(!matches(&c, &e("a.txt", false, 1, Some((2026, 2, 1))), today));
    }
}

//! Dateizuordnungen (Einstellungen > Anzeigen und Bearbeiten > Dateizuordnungen) wie im
//! Geordnete Liste, je Eintrag Masken, ein Programm, ob es zum Ansehen und/oder
//! Bearbeiten dient, die Aktion beim Speichern und die Sicherungskopie. Der erste passende
//! Eintrag gewinnt.
//!
//! Gespeichert unter main/FileAssoc, eine Zeile je Eintrag:
//! "masken;mit;semikolon|programm|ansehen 0/1|bearbeiten 0/1|aktion beim speichern|sicherung 0/1".
//! Ältere Versionen schrieben main/Assoc als "endung|ansehen|bearbeiten" ([`migrate_old`]).

#[derive(Clone, Debug, PartialEq)]
pub struct Assoc {
    pub masks: Vec<String>,
    pub program: String,
    pub view: bool,
    pub edit: bool,
    /// Wie Einstellungen > Remote-Bearbeiten: 0 nichts, 1 Upload, 2/3 nachfragen.
    pub on_save: u8,
    pub backup: bool,
}

impl Default for Assoc {
    fn default() -> Self {
        Assoc { masks: Vec::new(), program: String::new(), view: false, edit: false, on_save: 1, backup: false }
    }
}

pub fn decode(s: &str) -> Vec<Assoc> {
    s.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('|').collect();
            let masks: Vec<String> = p.first()?.split(';').map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect();
            if masks.is_empty() {
                return None;
            }
            let flag = |k: usize| p.get(k).is_some_and(|x| x.trim() == "1");
            Some(Assoc {
                masks,
                program: p.get(1).unwrap_or(&"").trim().to_string(),
                view: flag(2),
                edit: flag(3),
                on_save: p.get(4).and_then(|x| x.trim().parse().ok()).unwrap_or(1),
                backup: flag(5),
            })
        })
        .collect()
}

pub fn encode(v: &[Assoc]) -> String {
    v.iter()
        .filter(|a| !a.masks.is_empty())
        .map(|a| format!("{}|{}|{}|{}|{}|{}", a.masks.join(";"), a.program.trim(), a.view as u8, a.edit as u8, a.on_save, a.backup as u8))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Alte Zeilen "endung|ansehen|bearbeiten": gleiches Programm wird ein Eintrag für beides,
/// verschiedene werden zwei Einträge.
pub fn migrate_old(s: &str) -> Vec<Assoc> {
    let mut out = Vec::new();
    for l in s.lines() {
        let mut p = l.splitn(3, '|');
        let ext = p.next().unwrap_or("").trim().trim_start_matches('*').trim_start_matches('.').to_string();
        if ext.is_empty() {
            continue;
        }
        let (view, edit) = (p.next().unwrap_or("").trim().to_string(), p.next().unwrap_or("").trim().to_string());
        let entry = |program: &str, view: bool, edit: bool| Assoc { masks: vec![format!("*.{ext}")], program: program.into(), view, edit, ..Default::default() };
        if !view.is_empty() && view == edit {
            out.push(entry(&view, true, true));
        } else {
            if !view.is_empty() {
                out.push(entry(&view, true, false));
            }
            if !edit.is_empty() {
                out.push(entry(&edit, false, true));
            }
        }
    }
    out
}

/// Gespeicherte Zuordnungen; ohne neue Liste die alte übernehmen.
pub fn load(new: Option<&str>, old: &str) -> Vec<Assoc> {
    match new {
        Some(s) => decode(s),
        None => migrate_old(old),
    }
}

/// Erster Eintrag, dessen Maske passt und der für Ansehen bzw. Bearbeiten gedacht ist.
pub fn find<'a>(v: &'a [Assoc], name: &str, edit: bool) -> Option<&'a Assoc> {
    v.iter().find(|a| (if edit { a.edit } else { a.view }) && a.masks.iter().any(|m| crate::files::wildcard(m, name)))
}

/// "Öffnen mit" für den internen Editor.
pub const INTERNAL: &str = "<intern>";

/// Programm für `name`; None = Voreinstellung nehmen.
pub fn program_for(v: &[Assoc], name: &str, edit: bool) -> Option<String> {
    find(v, name, edit).map(|a| a.program.trim().to_string()).filter(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(masks: &[&str], program: &str, view: bool, edit: bool) -> Assoc {
        Assoc { masks: masks.iter().map(|m| m.to_string()).collect(), program: program.into(), view, edit, on_save: 1, backup: false }
    }

    #[test]
    fn round_trip() {
        let mut v = vec![a(&["*.txt", "*.log"], r"C:\Tools\npp.exe", true, true), a(&["*.*"], "notepad.exe", true, false)];
        v[1].on_save = 2;
        v[1].backup = true;
        assert_eq!(decode(&encode(&v)), v);
        assert!(decode("").is_empty());
    }

    #[test]
    fn old_entries_are_taken_over() {
        let v = migrate_old("txt|notepad.exe|npp.exe\nlog||code.exe\nini|np.exe|np.exe");
        assert_eq!(v, vec![a(&["*.txt"], "notepad.exe", true, false), a(&["*.txt"], "npp.exe", false, true), a(&["*.log"], "code.exe", false, true), a(&["*.ini"], "np.exe", true, true)]);
    }

    #[test]
    fn first_matching_entry_with_the_flag_wins() {
        let v = vec![a(&["*.txt", "*.md"], "npp.exe", false, true), a(&["*.*"], "notepad.exe", true, true)];
        assert_eq!(program_for(&v, "LIESMICH.TXT", true).as_deref(), Some("npp.exe"));
        assert_eq!(program_for(&v, "liesmich.txt", false).as_deref(), Some("notepad.exe"), "erster Eintrag ist nur zum Bearbeiten");
        assert_eq!(program_for(&v, "a.md", true).as_deref(), Some("npp.exe"));
        assert_eq!(program_for(&v, "bild.png", true).as_deref(), Some("notepad.exe"));
        assert_eq!(program_for(&v, "ohne", true), None, "*.* verlangt einen Punkt");
        assert_eq!(find(&v, "a.md", true).map(|x| x.on_save), Some(1));
        assert_eq!(program_for(&[a(&["*.txt"], " ", true, true)], "a.txt", true), None, "leeres Programm: Voreinstellung");
    }
}

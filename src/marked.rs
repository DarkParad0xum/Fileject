//! Werkzeuge > Markierte Liste: gemerkte Dateinamen, in den Listen farbig, ordnerübergreifend.

use std::collections::BTreeSet;

/// Namen klein geschrieben, damit Groß/klein beim Wiederfinden nicht zählt.
#[derive(Clone, Debug, Default)]
pub struct Marked(BTreeSet<String>);

impl Marked {
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains(&name.to_lowercase())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Markieren/Demarkieren: sind alle schon markiert, werden sie entfernt, sonst alle markiert.
    pub fn toggle(&mut self, names: &[String]) {
        let keys: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
        if !keys.is_empty() && keys.iter().all(|k| self.0.contains(k)) {
            for k in &keys {
                self.0.remove(k);
            }
        } else {
            self.0.extend(keys);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Je Zeile den Dateinamen übernehmen (auch aus Pfaden und URLs). Liefert die Anzahl.
    pub fn import(&mut self, text: &str) -> usize {
        let mut n = 0;
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let name = l.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(l);
            if !name.is_empty() {
                self.0.insert(name.to_lowercase());
                n += 1;
            }
        }
        n
    }

    pub fn export(&self) -> String {
        self.0.iter().cloned().collect::<Vec<_>>().join("\r\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_marks_all_unless_all_are_marked() {
        let mut m = Marked::default();
        m.toggle(&["a.txt".into(), "B.txt".into()]);
        assert!(m.contains("A.TXT") && m.contains("b.txt"));
        m.toggle(&["a.txt".into(), "c.txt".into()]);
        assert!(m.contains("a.txt") && m.contains("c.txt"), "nicht alle markiert: alle markieren");
        m.toggle(&["a.txt".into(), "c.txt".into()]);
        assert!(!m.contains("a.txt") && !m.contains("c.txt") && m.contains("b.txt"));
    }

    #[test]
    fn import_takes_the_file_name_of_each_line() {
        let mut m = Marked::default();
        let n = m.import("  eins.txt \r\n/pub/zwei.zip\nC:\\Daten\\drei.doc\nftp://host/x/vier.iso\n\n");
        assert_eq!(n, 4);
        assert!(["eins.txt", "zwei.zip", "drei.doc", "vier.iso"].iter().all(|x| m.contains(x)));
        assert_eq!(m.export(), "drei.doc\r\neins.txt\r\nvier.iso\r\nzwei.zip");
    }
}

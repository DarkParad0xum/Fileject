//! Ordnerbaum je Seite (Ansicht > Linker/Rechter Baum, Einstellungen > Dateibrowser).

use std::collections::BTreeSet;

/// Eine Zeile im Baum.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub depth: usize,
    pub path: String,
    pub name: String,
    pub open: bool,
}

/// Lokale Ordnerkette vom Laufwerk bis `path`.
pub fn chain_local(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.trim_end_matches('\\').split('\\').filter(|p| !p.is_empty()).collect();
    let Some(first) = parts.first() else { return Vec::new() };
    let mut cur = format!("{first}\\");
    let mut out = vec![cur.clone()];
    for p in &parts[1..] {
        if !cur.ends_with('\\') {
            cur.push('\\');
        }
        cur.push_str(p);
        out.push(cur.clone());
    }
    out
}

/// Remote-Ordnerkette von "/" bis `path`.
pub fn chain_remote(path: &str) -> Vec<String> {
    let mut out = vec!["/".to_string()];
    let mut cur = String::new();
    for p in path.split('/').filter(|p| !p.is_empty()) {
        cur.push('/');
        cur.push_str(p);
        out.push(cur.clone());
    }
    out
}

/// Sichtbare Zeilen: Wurzeln, darunter die Kinder geöffneter Ordner (`kids` liefert volle Pfade).
pub fn rows(roots: &[String], open: &BTreeSet<String>, kids: &dyn Fn(&str) -> Vec<String>) -> Vec<Row> {
    fn walk(path: &str, depth: usize, open: &BTreeSet<String>, kids: &dyn Fn(&str) -> Vec<String>, out: &mut Vec<Row>) {
        let is_open = open.contains(path);
        let name = if depth == 0 { path.to_string() } else { path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path).to_string() };
        out.push(Row { depth, path: path.to_string(), name, open: is_open });
        if is_open && out.len() < 5000 {
            for k in kids(path) {
                walk(&k, depth + 1, open, kids, out);
            }
        }
    }
    let mut out = Vec::new();
    for r in roots {
        walk(r, 0, open, kids, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_from_the_root() {
        assert_eq!(chain_local(r"C:\Daten\Bilder"), [r"C:\", r"C:\Daten", r"C:\Daten\Bilder"]);
        assert_eq!(chain_local(r"C:\"), [r"C:\"]);
        assert_eq!(chain_remote("/pub/linux"), ["/", "/pub", "/pub/linux"]);
        assert_eq!(chain_remote("/"), ["/"]);
    }

    #[test]
    fn rows_follow_open_folders() {
        let open: BTreeSet<String> = [r"C:\".to_string()].into();
        let kids = |p: &str| -> Vec<String> {
            match p {
                r"C:\" => vec![r"C:\Daten".into(), r"C:\Windows".into()],
                r"C:\Daten" => vec![r"C:\Daten\Bilder".into()],
                _ => vec![],
            }
        };
        let r = rows(&[r"C:\".to_string(), r"D:\".to_string()], &open, &kids);
        let names: Vec<(usize, &str, bool)> = r.iter().map(|x| (x.depth, x.name.as_str(), x.open)).collect();
        assert_eq!(names, [(0, r"C:\", true), (1, "Daten", false), (1, "Windows", false), (0, r"D:\", false)]);
    }
}

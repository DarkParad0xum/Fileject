//! Lesezeichen: Name, Remote-Pfad, lokaler Pfad. Sie liegen bei der Seite
//! (Feld "Bookmarks", das auch der Site Manager zeigt) oder global in der ini.

use crate::sites::Site;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bookmark {
    pub name: String,
    pub remote: String,
    pub local: String,
}

/// Zeilen mit ";;" getrennt, Felder mit "|".
pub fn decode(raw: &str) -> Vec<Bookmark> {
    raw.split(";;")
        .filter(|r| !r.is_empty())
        .map(|r| {
            let mut it = r.split('|').map(str::to_string);
            Bookmark { name: it.next().unwrap_or_default(), remote: it.next().unwrap_or_default(), local: it.next().unwrap_or_default() }
        })
        .collect()
}

pub fn encode(list: &[Bookmark]) -> String {
    list.iter().map(|b| format!("{}|{}|{}", b.name, b.remote, b.local)).collect::<Vec<_>>().join(";;")
}

const KEY: &str = "Bookmarks";

pub fn of_site(site: &Site) -> Vec<Bookmark> {
    site.other.iter().find(|(k, _)| k == KEY).map(|(_, v)| decode(v)).unwrap_or_default()
}

pub fn set_site(site: &mut Site, list: &[Bookmark]) {
    site.other.retain(|(k, _)| k != KEY);
    if !list.is_empty() {
        site.other.push((KEY.to_string(), encode(list)));
    }
}

/// Alte Strg+B-Liste: nur Pfade mit "|" getrennt.
pub fn from_paths(raw: &str, remote: bool) -> Vec<Bookmark> {
    raw.split('|')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let name = p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|n| !n.is_empty() && !n.ends_with(':')).unwrap_or(p);
            let (r, l) = if remote { (p, "") } else { ("", p) };
            Bookmark { name: name.to_string(), remote: r.to_string(), local: l.to_string() }
        })
        .collect()
}

/// Wohin ein Lesezeichen führt: (Pfad für das eigene Fenster, Pfad für das andere).
pub fn targets(b: &Bookmark, this_remote: bool, other_remote: bool) -> (Option<String>, Option<String>) {
    let pick = |remote: bool| Some(if remote { &b.remote } else { &b.local }).filter(|p| !p.is_empty()).cloned();
    let this = pick(this_remote);
    let other = if other_remote != this_remote { pick(other_remote) } else { None };
    (this, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bm(n: &str, r: &str, l: &str) -> Bookmark {
        Bookmark { name: n.into(), remote: r.into(), local: l.into() }
    }

    #[test]
    fn rows_round_trip_like_the_site_manager_writes_them() {
        let raw = "Web|/var/www|D:\\web;;Logs|/var/log|";
        let list = decode(raw);
        assert_eq!(list, vec![bm("Web", "/var/www", "D:\\web"), bm("Logs", "/var/log", "")]);
        assert_eq!(encode(&list), raw);
        assert!(decode("").is_empty());
    }

    #[test]
    fn site_keeps_its_bookmarks_in_other() {
        let mut s = Site::default();
        s.other.push(("Proxy".into(), "x".into()));
        set_site(&mut s, &[bm("A", "/a", "")]);
        assert_eq!(of_site(&s), vec![bm("A", "/a", "")]);
        assert!(s.other.iter().any(|(k, v)| k == "Proxy" && v == "x"));
        set_site(&mut s, &[]);
        assert!(!s.other.iter().any(|(k, _)| k == "Bookmarks"));
    }

    #[test]
    fn old_path_lists_become_named_bookmarks() {
        assert_eq!(from_paths("/srv/data|/", true), vec![bm("data", "/srv/data", ""), bm("/", "/", "")]);
        assert_eq!(from_paths("C:\\Temp", false), vec![bm("Temp", "", "C:\\Temp")]);
    }

    #[test]
    fn a_bookmark_moves_both_panes_where_it_can() {
        let b = bm("W", "/var/www", "D:\\web");
        assert_eq!(targets(&b, true, false), (Some("/var/www".into()), Some("D:\\web".into())));
        assert_eq!(targets(&b, false, true), (Some("D:\\web".into()), Some("/var/www".into())));
        // beide lokal: nur der lokale Pfad, im eigenen Fenster
        assert_eq!(targets(&b, false, false), (Some("D:\\web".into()), None));
        assert_eq!(targets(&bm("R", "/r", ""), true, false), (Some("/r".into()), None));
    }
}

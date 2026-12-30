//! Befehle > Befehle bearbeiten: eigene Rohbefehle in Gruppen, im Menü Befehle und
//! im Kontextmenü, auf Wunsch mit Tastenkürzel.
//!
//! Platzhalter: %f %n %e %s %m %o %g zum ersten
//! markierten Eintrag, %p aktueller Ordner, %c Zwischenablage, %d bzw. %d[Beschriftung] eine
//! Abfrage (%d[Beschriftung|Vorgabe] vorbelegt, Platzhalter in der Vorgabe erlaubt), %[N] die N-te Eingabe, %% ein Prozentzeichen. Skriptbefehle (/cd, { }, $replace)
//! fehlen; LIST lädt den Ordner neu. Zeilen mit ";" am Anfang sind Kommentare.
//! Gespeichert in commands.json im Datenordner; fehlt die Datei, gilt die Vorgabe
//! commands-default.json mit den SITE-Befehlen aus der Anleitung von glFTPd (glftpd.docs).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UserCmd {
    pub name: String,
    pub lines: String,
    #[serde(default)]
    pub hotkey: String,
}

/// Gruppe mit leerem Namen: Befehle ohne Gruppe. Untergruppen stehen vor den Befehlen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CmdGroup {
    pub name: String,
    pub cmds: Vec<UserCmd>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CmdGroup>,
}

/// Ort eines Befehls: Weg durch die Gruppen (erste Zahl auf oberster Ebene), dann der Befehl.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CmdRef {
    pub groups: Vec<usize>,
    pub cmd: usize,
}

pub fn group<'a>(tree: &'a [CmdGroup], path: &[usize]) -> Option<&'a CmdGroup> {
    let (first, rest) = path.split_first()?;
    rest.iter().try_fold(tree.get(*first)?, |g, &i| g.groups.get(i))
}

pub fn group_mut<'a>(tree: &'a mut [CmdGroup], path: &[usize]) -> Option<&'a mut CmdGroup> {
    let (first, rest) = path.split_first()?;
    rest.iter().try_fold(tree.get_mut(*first)?, |g, &i| g.groups.get_mut(i))
}

pub fn get<'a>(tree: &'a [CmdGroup], at: &CmdRef) -> Option<&'a UserCmd> {
    group(tree, &at.groups)?.cmds.get(at.cmd)
}

pub fn get_mut<'a>(tree: &'a mut [CmdGroup], at: &CmdRef) -> Option<&'a mut UserCmd> {
    group_mut(tree, &at.groups)?.cmds.get_mut(at.cmd)
}

/// Alle Befehle in Anzeigereihenfolge: je Gruppe erst die Untergruppen, dann die Befehle.
pub fn walk(tree: &[CmdGroup], f: &mut impl FnMut(CmdRef, &UserCmd)) {
    fn inner(g: &CmdGroup, path: &mut Vec<usize>, f: &mut impl FnMut(CmdRef, &UserCmd)) {
        for (i, sub) in g.groups.iter().enumerate() {
            path.push(i);
            inner(sub, path, f);
            path.pop();
        }
        for (c, cmd) in g.cmds.iter().enumerate() {
            f(CmdRef { groups: path.clone(), cmd: c }, cmd);
        }
    }
    for (i, g) in tree.iter().enumerate() {
        inner(g, &mut vec![i], f);
    }
}

/// Vorgabe mit den glFTPd-Befehlen.
pub fn defaults() -> Vec<CmdGroup> {
    decode(include_str!("commands-default.json"))
}

/// Inhalt von commands.json, ohne Datei die Vorgabe.
pub fn load(file: Option<String>) -> Vec<CmdGroup> {
    file.map(|t| decode(&t)).unwrap_or_else(defaults)
}

/// Werte für die Platzhalter eines Befehls.
#[derive(Clone)]
pub struct Vars {
    /// Erster markierter Eintrag.
    pub item: Option<crate::files::FileEntry>,
    pub path: String,
    pub clipboard: String,
    /// Eingaben zu den %d-Abfragen, in ihrer Reihenfolge.
    pub answers: Vec<String>,
}

/// Auszuführende Zeile: roh an den Server oder Ordner neu laden (LIST).
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Raw(String),
    Refresh,
}

enum Piece {
    Lit(String),
    Var(char),
    Ask(String),
    Nth(usize),
}

/// Zeilen ohne Kommentare (";") und Leerzeilen.
fn command_lines(lines: &str) -> impl Iterator<Item = &str> {
    lines.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(';'))
}

/// Beschriftung nach "%d[": in Anführungszeichen bis `"]`, sonst bis zum ersten `]`, dabei
/// `\]` als "]" und `\n` als Zeilenumbruch.
fn caption(it: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut out = String::new();
    if it.peek() == Some(&'"') {
        it.next();
        while let Some(c) = it.next() {
            if c == '"' && it.peek() == Some(&']') {
                it.next();
                break;
            }
            out.push(c);
        }
        return out;
    }
    while let Some(c) = it.next() {
        match c {
            ']' => break,
            '\\' if it.peek() == Some(&']') => out.push(it.next().unwrap_or(']')),
            '\\' if it.peek() == Some(&'n') => {
                it.next();
                out.push('\n');
            }
            _ => out.push(c),
        }
    }
    out
}

/// Zerlegt eine Zeile in Text und Platzhalter.
fn parse(line: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        if c != '%' {
            lit.push(c);
            continue;
        }
        let piece = match it.peek().copied() {
            Some('%') => {
                it.next();
                lit.push('%');
                continue;
            }
            Some(v @ ('f' | 'n' | 'e' | 's' | 'm' | 'o' | 'g' | 'p' | 'c')) => {
                it.next();
                Piece::Var(v)
            }
            Some('d') => {
                it.next();
                if it.peek() == Some(&'[') {
                    it.next();
                    Piece::Ask(caption(&mut it))
                } else {
                    Piece::Ask(String::new())
                }
            }
            Some('[') => {
                let rest: String = it.clone().skip(1).take_while(|c| *c != ']').collect();
                match rest.parse::<usize>() {
                    Ok(n) if n > 0 => {
                        it.nth(rest.chars().count() + 1);
                        Piece::Nth(n)
                    }
                    _ => {
                        lit.push('%');
                        continue;
                    }
                }
            }
            _ => {
                lit.push('%');
                continue;
            }
        };
        if !lit.is_empty() {
            out.push(Piece::Lit(std::mem::take(&mut lit)));
        }
        out.push(piece);
    }
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    out
}

/// Vorbelegung der Abfragen (`%d[Beschriftung|Vorgabe]`), Platzhalter darin schon ersetzt.
pub fn prompt_defaults(lines: &str, v: &Vars) -> Vec<String> {
    asks(lines)
        .map(|a| match a.split_once('|') {
            Some((_, d)) => match expand(d, &Vars { answers: Vec::new(), ..v.clone() }).into_iter().next() {
                Some(Line::Raw(s)) => s,
                _ => String::new(),
            },
            None => String::new(),
        })
        .collect()
}

fn asks(lines: &str) -> impl Iterator<Item = String> + '_ {
    command_lines(lines).flat_map(parse).filter_map(|p| match p {
        Piece::Ask(c) => Some(c),
        _ => None,
    })
}

/// Beschriftungen der Abfragen, eine je %d (leer bei %d ohne Klammer).
pub fn prompts(lines: &str) -> Vec<String> {
    asks(lines).map(|a| a.split_once('|').map_or(a.clone(), |(c, _)| c.to_string())).collect()
}

fn is_list(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l == "list" || l.starts_with("list ")
}

/// Ersetzt die Platzhalter. Jedes %d nimmt die nächste Eingabe, %[N] die N-te.
pub fn expand(lines: &str, v: &Vars) -> Vec<Line> {
    let item = v.item.clone().unwrap_or_default();
    let dot = item.name.rfind('.').filter(|&i| i > 0);
    let mut asked = 0;
    command_lines(lines)
        .map(|l| {
            if is_list(l) {
                return Line::Refresh;
            }
            let mut out = String::new();
            for p in parse(l) {
                match p {
                    Piece::Lit(s) => out.push_str(&s),
                    Piece::Var('f') => out.push_str(&item.name),
                    Piece::Var('n') => out.push_str(dot.map_or(item.name.as_str(), |i| &item.name[..i])),
                    Piece::Var('e') => out.push_str(dot.map_or("", |i| &item.name[i..])),
                    Piece::Var('s') if v.item.is_some() => out.push_str(&item.size.to_string()),
                    Piece::Var('m') => out.push_str(&item.modified.map(|m| m.and_utc().timestamp().to_string()).unwrap_or_default()),
                    Piece::Var('o') => out.push_str(&item.owner),
                    Piece::Var('g') => out.push_str(&item.group),
                    Piece::Var('p') => out.push_str(&v.path),
                    Piece::Var('c') => out.push_str(&v.clipboard),
                    Piece::Var(_) => {}
                    Piece::Ask(_) => {
                        out.push_str(v.answers.get(asked).map_or("", String::as_str));
                        asked += 1;
                    }
                    Piece::Nth(n) => out.push_str(v.answers.get(n - 1).map_or("", String::as_str)),
                }
            }
            // Leere Eingabe am Ende ließe ein Leerzeichen stehen, das glFTPd nicht versteht
            Line::Raw(out.trim_end().to_string())
        })
        .collect()
}

pub fn encode(t: &[CmdGroup]) -> String {
    serde_json::to_string_pretty(t).unwrap_or_default()
}

pub fn decode(s: &str) -> Vec<CmdGroup> {
    serde_json::from_str(s).unwrap_or_default()
}

/// Wie [`decode`], aber mit Fehlermeldung (Importieren).
pub fn decode_checked(s: &str) -> Result<Vec<CmdGroup>, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}

/// Exportieren: die Gruppe `path` im Dateiformat von commands.json, ohne Weg der ganze Baum.
pub fn export_group(tree: &[CmdGroup], path: &[usize]) -> Vec<CmdGroup> {
    if path.is_empty() {
        return tree.to_vec();
    }
    group(tree, path).map(|g| vec![g.clone()]).unwrap_or_default()
}

/// Exportieren eines einzelnen Befehls: lose in einer Gruppe ohne Namen.
pub fn export_cmd(tree: &[CmdGroup], at: &CmdRef) -> Vec<CmdGroup> {
    get(tree, at).map(|c| vec![CmdGroup { cmds: vec![c.clone()], ..Default::default() }]).unwrap_or_default()
}

/// Importieren in die Gruppe `target`: Gruppen ohne Namen geben ihre Befehle und Untergruppen
/// direkt ab, benannte Gruppen kommen darunter (bei `target` = [0] auf die oberste Ebene).
/// Liefert die Zahl der Befehle.
pub fn import_into(tree: &mut Vec<CmdGroup>, target: &[usize], items: Vec<CmdGroup>) -> usize {
    let mut n = 0;
    for g in &items {
        walk(std::slice::from_ref(g), &mut |_, _| n += 1);
    }
    let top = target == [0];
    for g in items {
        if g.name.is_empty() {
            let CmdGroup { cmds, groups, .. } = g;
            if let Some(t) = group_mut(tree, target) {
                t.cmds.extend(cmds);
                if !top {
                    t.groups.extend(groups);
                    continue;
                }
            }
            // oberste Ebene: Untergruppen gleich nach oben, unter der Gruppe ohne Namen wären
            // sie Untergruppen von "nichts"
            tree.extend(groups);
        } else if top {
            tree.push(g);
        } else if let Some(t) = group_mut(tree, target) {
            t.groups.push(g);
        }
    }
    n
}

fn sort_group(g: &mut CmdGroup) {
    g.groups.sort_by_key(|x| x.name.to_lowercase());
    g.cmds.sort_by_key(|c| c.name.to_lowercase());
    g.groups.iter_mut().for_each(sort_group);
}

/// Sortieren nach Namen ohne Groß/klein, samt Untergruppen; ohne Weg der ganze Baum, wobei die
/// Gruppe ohne Namen vorn bleibt.
pub fn sort(tree: &mut [CmdGroup], path: &[usize]) {
    if path.is_empty() {
        let start = usize::from(tree.first().is_some_and(|g| g.name.is_empty()));
        tree[start..].sort_by_key(|g| g.name.to_lowercase());
        tree.iter_mut().for_each(sort_group);
    } else if let Some(g) = group_mut(tree, path) {
        sort_group(g);
    }
}

/// Name für eine Kopie: "Name (2)", "Name (3)" ..., bis keiner der Geschwister so heißt.
pub fn unique_name<'a>(taken: impl Iterator<Item = &'a str> + Clone, base: &str) -> String {
    (2..).map(|n| format!("{base} ({n})")).find(|c| !taken.clone().any(|t| t == c)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(s: &str) -> Line {
        Line::Raw(s.to_string())
    }

    fn vars(answers: &[&str]) -> Vars {
        let modified = chrono::NaiveDate::from_ymd_opt(2026, 11, 16).and_then(|d| d.and_hms_opt(12, 0, 0));
        let item = crate::files::FileEntry { name: "name.ext".into(), size: 1234, modified, owner: "anna".into(), group: "ftp".into(), ..Default::default() };
        Vars { item: Some(item), path: "/pub".into(), clipboard: "clip".into(), answers: answers.iter().map(|a| a.to_string()).collect() }
    }

    #[test]
    fn placeholders_are_filled_in() {
        let v = vars(&["a", "b"]);
        assert_eq!(expand("SITE X %f %n %e %s %o %g %p %c 100%%", &v), [raw("SITE X name.ext name .ext 1234 anna ftp /pub clip 100%")]);
        assert_eq!(expand("SITE M %m", &v), [raw("SITE M 1794830400")], "Unix-Zeit (UTC)");
        assert_eq!(expand("SITE Y %d[One] %d %[2] %[1]", &v), [raw("SITE Y a b b a")], "jedes %d nimmt die nächste Eingabe");
        let mut readme = vars(&[]);
        readme.item.as_mut().unwrap().name = "README".into();
        assert_eq!(expand("%n|%e", &readme), [raw("README|")]);
        let none = Vars { item: None, ..vars(&[]) };
        assert_eq!(expand("SITE WIPE %f%s", &none), [raw("SITE WIPE")], "ohne Eintrag leer, ohne Leerzeichen am Ende");
    }

    #[test]
    fn comments_and_empty_lines_are_skipped() {
        assert_eq!(expand("; Kommentar\n\n  SITE WHO  \r\n", &vars(&[])), [raw("SITE WHO")]);
    }

    #[test]
    fn list_lines_reload_the_folder() {
        assert_eq!(expand("SITE WIPE -R %f\r\nLIST\nlist -al\nLISTX", &vars(&[])), [raw("SITE WIPE -R name.ext"), Line::Refresh, Line::Refresh, raw("LISTX")]);
    }

    #[test]
    fn every_d_token_is_one_prompt_with_its_caption() {
        assert_eq!(prompts("SITE GRPADD %d[Group] %d[Description]\nLIST -al"), ["Group", "Description"]);
        assert_eq!(prompts(r#"SITE MSG %d["Please ] enter"]"#), ["Please ] enter"]);
        assert_eq!(prompts(r"SITE X %d[a\]b\nc] %d %[1]"), ["a]b\nc", ""]);
        assert_eq!(prompts("; %d[nicht]\nSITE 100%%d"), Vec::<String>::new(), "Kommentar und %% zählen nicht");
        assert_eq!(expand(r#"SITE MSG %d["x ] y"] end"#, &vars(&["hi"])), [raw("SITE MSG hi end")]);
    }

    #[test]
    fn groups_round_trip_as_json() {
        let t = vec![
            CmdGroup { name: String::new(), cmds: vec![UserCmd { name: "Hilfe".into(), lines: "HELP".into(), hotkey: "Ctrl+Alt+H".into() }], groups: Vec::new() },
            CmdGroup { name: "glftpd".into(), cmds: vec![UserCmd { name: "Wer".into(), lines: "SITE WHO".into(), hotkey: String::new() }], groups: vec![CmdGroup { name: "Unter".into(), ..Default::default() }] },
        ];
        assert_eq!(decode(&encode(&t)), t);
        assert_eq!(decode("kaputt"), Vec::<CmdGroup>::new());
    }

    fn r(groups: &[usize], cmd: usize) -> CmdRef {
        CmdRef { groups: groups.to_vec(), cmd }
    }

    #[test]
    fn files_without_subgroups_still_load() {
        let t = decode(r#"[{"name":"g","cmds":[{"name":"A","lines":"X"}]}]"#);
        assert_eq!(t[0].groups, Vec::<CmdGroup>::new());
        assert_eq!(get(&t, &r(&[0], 0)).map(|c| c.name.as_str()), Some("A"));
    }

    #[test]
    fn nested_groups_are_addressed_by_path() {
        let t = decode(r#"[{"name":"","cmds":[{"name":"A","lines":"X"}]},{"name":"glFTPD","cmds":[],"groups":[{"name":"Admin","cmds":[{"name":"B","lines":"SITE WHO"}]}]}]"#);
        assert_eq!(get(&t, &r(&[1, 0], 0)).map(|c| c.name.as_str()), Some("B"));
        assert!(get(&t, &r(&[1, 5], 0)).is_none());
        assert!(get(&t, &r(&[1], 0)).is_none());
        assert_eq!(group(&t, &[1, 0]).map(|g| g.name.as_str()), Some("Admin"));
        let mut seen = Vec::new();
        walk(&t, &mut |at, c| seen.push((at, c.name.clone())));
        assert_eq!(seen, [(r(&[0], 0), "A".to_string()), (r(&[1, 0], 0), "B".to_string())]);
    }

    /// Weg über die Namen, z.B. ["glFTPD", "Admin"].
    fn path_of(t: &[CmdGroup], names: &[&str]) -> Vec<usize> {
        let mut path = Vec::new();
        for n in names {
            let list = if path.is_empty() { t } else { &group(t, &path).unwrap().groups[..] };
            path.push(list.iter().position(|g| g.name == *n).unwrap_or_else(|| panic!("{n} fehlt")));
        }
        path
    }

    #[test]
    fn a_prompt_can_be_prefilled_with_the_marked_entry() {
        // Un-Nuke: in der Liste steht NUKED-<name>, glFTPd will <name>; vorbelegt muss man nur kürzen
        let line = "SITE UNNUKE %d[Directory|%f] %d[Message]";
        assert_eq!(prompts(line), ["Directory", "Message"], "Vorbelegung gehört nicht zur Beschriftung");
        let mut v = vars(&[]);
        v.item.as_mut().unwrap().name = "NUKED-Nuke.Me.v1.0".into();
        assert_eq!(prompt_defaults(line, &v), ["NUKED-Nuke.Me.v1.0", ""]);
        assert_eq!(expand(line, &vars(&["Nuke.Me.v1.0", "fixed"])), [raw("SITE UNNUKE Nuke.Me.v1.0 fixed")]);
        assert_eq!(prompts("SITE PURGE %d[Username (* = all deleted)]"), ["Username (* = all deleted)"], "= bleibt Teil der Beschriftung");
        assert_eq!(prompt_defaults("SITE X %d[In %p|%p/neu]", &vars(&[])), [format!("{}/neu", vars(&[]).path)]);
    }

    #[test]
    fn an_empty_answer_leaves_no_trailing_space() {
        // glFTPd: "SITE READD " (mit Leerzeichen) ist "Command not understood", "SITE READD" listet
        assert_eq!(expand("SITE READD %d[Username]", &vars(&[""])), [raw("SITE READD")]);
        assert_eq!(expand("SITE USERS %d[Filter]  ", &vars(&["=test"])), [raw("SITE USERS =test")]);
        assert_eq!(expand("SITE MSG %d[To] %d[Text]", &vars(&["anna", "hallo  "])), [raw("SITE MSG anna hallo")]);
    }

    #[test]
    fn defaults_are_site_commands_and_answers_may_stay_empty() {
        let t = defaults();
        assert_eq!(t[0].name, "", "die Gruppe ohne Namen steht vorn");
        let mut seen = std::collections::BTreeSet::new();
        walk(&t, &mut |_, c| {
            for l in c.lines.lines() {
                assert!(l.starts_with("SITE ") || l == "LIST -al", "{}: {l}", c.name);
            }
            assert!(seen.insert(c.lines.clone()), "doppelt: {}", c.lines);
        });
        let accounts = group(&t, &path_of(&t, &["glFTPd", "Accounts"])).unwrap();
        let readd = accounts.cmds.iter().find(|c| c.name == "Restore user").unwrap();
        assert_eq!(expand(&readd.lines, &vars(&[""])), [raw("SITE READD")], "ohne Namen die Liste");
        let releases = group(&t, &path_of(&t, &["glFTPd", "Releases"])).unwrap();
        let unnuke = releases.cmds.iter().find(|c| c.name == "Undo nuke").unwrap();
        assert_eq!(prompt_defaults(&unnuke.lines, &vars(&[])).len(), 2);
        assert_eq!(unnuke.lines.lines().last(), Some("LIST -al"), "danach wird der Ordner neu geladen");
    }

    fn cmd(name: &str) -> UserCmd {
        UserCmd { name: name.into(), lines: format!("SITE {name}"), ..Default::default() }
    }

    fn grp(name: &str, groups: Vec<CmdGroup>, cmds: Vec<UserCmd>) -> CmdGroup {
        CmdGroup { name: name.into(), cmds, groups }
    }

    #[test]
    fn import_puts_loose_commands_into_the_target_and_groups_below_it() {
        let mut t = vec![grp("", vec![], vec![]), grp("glFTPD", vec![grp("Admin", vec![], vec![])], vec![])];
        let n = import_into(&mut t, &[1, 0], vec![grp("", vec![], vec![cmd("X")]), grp("Mine", vec![], vec![cmd("Y")])]);
        assert_eq!(n, 2, "zwei Befehle");
        let admin = group(&t, &[1, 0]).unwrap();
        assert_eq!(admin.cmds, [cmd("X")]);
        assert_eq!(admin.groups, [grp("Mine", vec![], vec![cmd("Y")])]);
        import_into(&mut t, &[0], vec![grp("", vec![], vec![cmd("Z")]), grp("Top", vec![], vec![])]);
        assert_eq!(t[0].cmds, [cmd("Z")], "oberste Ebene: lose Befehle in die Gruppe ohne Namen");
        assert_eq!(t.last().unwrap().name, "Top");
        // Gruppen einer namenlosen Gruppe landen oben, nicht unsichtbar unter der Gruppe ohne Namen
        import_into(&mut t, &[0], vec![grp("", vec![grp("Unter", vec![], vec![cmd("U")])], vec![])]);
        assert!(t[0].groups.is_empty());
        assert_eq!(t.last().unwrap().name, "Unter");
    }

    #[test]
    fn export_takes_the_chosen_part_and_imports_back_unchanged() {
        let t = defaults();
        let part = export_group(&t, &[1]);
        assert_eq!(part, [t[1].clone()]);
        assert_eq!(export_group(&t, &[]), t, "ohne Auswahl alles");
        let one = export_cmd(&t, &CmdRef { groups: vec![1, 3], cmd: 0 });
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].name.as_str(), one[0].cmds[0].name.as_str()), ("", "Show requests"));
        let mut empty = vec![CmdGroup::default()];
        import_into(&mut empty, &[0], decode_checked(&encode(&part)).unwrap());
        assert_eq!(empty[1], t[1]);
        assert!(decode_checked("kein json").is_err());
    }

    #[test]
    fn sorting_ignores_case_and_keeps_the_loose_group_first() {
        let mut t = vec![grp("", vec![], vec![cmd("b"), cmd("A")]), grp("zeta", vec![], vec![]), grp("Alpha", vec![grp("y", vec![], vec![]), grp("X", vec![], vec![])], vec![cmd("c"), cmd("B")])];
        sort(&mut t, &[2]);
        assert_eq!(t[2].groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["X", "y"]);
        assert_eq!(t[2].cmds.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["B", "c"]);
        assert_eq!(t[1].name, "zeta", "nur die gewählte Gruppe");
        sort(&mut t, &[]);
        assert_eq!(t.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["", "Alpha", "zeta"]);
        assert_eq!(t[0].cmds.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["A", "b"]);
    }

    #[test]
    fn copies_get_the_next_free_number() {
        assert_eq!(unique_name(["A", "B"].into_iter(), "A"), "A (2)");
        assert_eq!(unique_name(["A", "A (2)"].into_iter(), "A"), "A (3)");
    }

    #[test]
    fn without_a_file_the_defaults_apply() {
        assert_eq!(load(None), defaults());
        assert_eq!(load(Some("[]".into())), Vec::<CmdGroup>::new(), "bewusst geleert bleibt leer");
    }
}

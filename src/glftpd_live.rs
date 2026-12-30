//! Live-Test der glFTPd-Befehle aus commands-default.json gegen einen echten Server. Läuft nur
//! mit FILEJECT_GLFTPD=host:port:user:pass (Siteop) und schreibt einen Bericht nach
//! FILEJECT_GLFTPD_REPORT. Platzhalter und Versand wie beim Klick im Menü: commands::expand,
//! dann Ftp::raw je Zeile, LIST-Zeilen sind dort nur "Ordner neu laden".
//!
//! Erwartet auf dem Server: Gruppe "test" mit Benutzer "tester", Ordner /0DAY mit
//! Nuke.Me.v1.0-FJ (über 50 KB, sonst löscht der Nuke den Ordner), Other.Tool.v2.1-FJ
//! (tool.zip) und Wipe.Me.v1.0-FJ. Angelegt und
//! wieder entfernt werden nur fjgrp/fjgrp2 und fjuser/fjuser2/fjuser3.

use crate::commands::{self, CmdGroup, Line, Vars};
use crate::files::FileEntry;
use crate::ftp::{Ftp, FtpOptions, TlsMode, Tweaks};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// (erste Zeile der Vorlage, Eingaben, Ordner, markierter Eintrag)
fn plan(pass: &str) -> Vec<(&'static str, Vec<String>, &'static str, Option<&'static str>)> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let ip = "*@192.0.2.11";
    vec![
        // Nur lesen
        ("SITE VERS", s(&[]), "/", None),
        ("SITE HELP", s(&[]), "/", None),
        ("SITE ALIAS", s(&[]), "/", None),
        ("SITE CDPATH", s(&[]), "/", None),
        ("SITE STAT", s(&[]), "/", None),
        ("SITE TIME", s(&[]), "/", None),
        ("SITE TRAFFIC", s(&[]), "/", None),
        ("SITE WELCOME", s(&[]), "/", None),
        ("SITE WHO", s(&[]), "/", None),
        ("SITE SWHO", s(&[]), "/", None),
        ("SITE LASTON", s(&[]), "/", None),
        ("SITE NEW %d[How many]", s(&["5"]), "/", None),
        ("SITE GROUPS", s(&[]), "/", None),
        ("SITE GINFO %d[Group]", s(&["test"]), "/", None),
        ("SITE USERS %d[name*, flag or =group (empty: all)]", s(&[""]), "/", None),
        ("SITE USER %d[User]", s(&["tester"]), "/", None),
        ("SITE SHOW %d[User]", s(&["tester"]), "/", None),
        ("SITE FLAGS %d[User]", s(&["tester"]), "/", None),
        ("SITE FLAGS", s(&[]), "/", None),
        ("SITE STATS %d[User (empty: yourself)]", s(&["tester"]), "/", None),
        ("SITE SEEN %d[User]", s(&["tester"]), "/", None),
        ("SITE LOGINS %d[Days back (empty: all)]", s(&["5"]), "/", None),
        ("SITE ERRLOG %d[Days back (empty: all)]", s(&["5"]), "/", None),
        ("SITE SYSLOG %d[Days back (empty: all)]", s(&["5"]), "/", None),
        ("SITE REQLOG %d[Days back (empty: all)]", s(&["5"]), "/", None),
        ("SITE DAYUP", s(&[]), "/", None),
        ("SITE WKUP", s(&[]), "/", None),
        ("SITE MONTHUP", s(&[]), "/", None),
        ("SITE ALUP", s(&[]), "/", None),
        ("SITE DAYDN", s(&[]), "/", None),
        ("SITE WKDN", s(&[]), "/", None),
        ("SITE MONTHDN", s(&[]), "/", None),
        ("SITE ALDN", s(&[]), "/", None),
        ("SITE GPDAYUP", s(&[]), "/", None),
        ("SITE GPWK", s(&[]), "/", None),
        ("SITE GPMONTHUP", s(&[]), "/", None),
        ("SITE GPAL", s(&[]), "/", None),
        ("SITE GPDAYDN", s(&[]), "/", None),
        ("SITE GPWD", s(&[]), "/", None),
        ("SITE GPMONTHDN", s(&[]), "/", None),
        ("SITE GPAD", s(&[]), "/", None),
        ("SITE NUKETOP", s(&[]), "/", None),
        // Eigene Einstellungen, am Ende wieder wie vorher
        ("SITE IDLE", s(&[]), "/", None),
        ("SITE IDLE %d[Seconds]", s(&["600"]), "/", None),
        ("SITE COLOR on", s(&[]), "/", None),
        ("SITE COLOR off", s(&[]), "/", None),
        ("SITE TAGLINE %d[Text]", s(&["Fileject Test"]), "/", None),
        ("SITE TAGLINE", s(&[]), "/", None),
        ("SITE PASSWD %d[New password]", s(&[pass]), "/", None),
        ("SITE XDUPE 3", s(&[]), "/", None),
        ("SITE XDUPE 0", s(&[]), "/", None),
        // Nachrichten
        ("SITE ONEL %d[Text]", s(&["Fileject Test"]), "/", None),
        ("SITE ONEL", s(&[]), "/", None),
        ("SITE MSG %d[User, =group or *] %d[Message]", s(&["glftpd", "Hallo von Fileject"]), "/", None),
        ("SITE MSG READ", s(&[]), "/", None),
        ("SITE MSG PURGE", s(&[]), "/", None),
        // Gruppe anlegen, ändern, löschen
        ("SITE GRPADD %d[Group] %d[Description]", s(&["fjgrp", "Fileject Testgruppe"]), "/", None),
        ("SITE GRPNFO %d[Group] %d[Description]", s(&["fjgrp", "Neue Beschreibung"]), "/", None),
        ("SITE GRPCHANGE %d[Group] max_logins %d[Number]", s(&["fjgrp", "3"]), "/", None),
        ("SITE GRPREN %d[Group] %d[New name]", s(&["fjgrp", "fjgrp2"]), "/", None),
        ("SITE GRPDEL %d[Group]", s(&["fjgrp2"]), "/", None),
        // Benutzer anlegen, ändern, löschen, wiederherstellen, entfernen
        ("SITE ADDUSER %d[User] %d[Password] %d[ident@host]", s(&["fjuser", "Pw4fjTest", ip]), "/", None),
        ("SITE ADDIP %d[User] %d[ident@host]", s(&["fjuser", "*@192.0.2.12"]), "/", None),
        ("SITE DELIP %d[User] %d[ident@host or number]", s(&["fjuser", "*@192.0.2.12"]), "/", None),
        ("SITE CHANGE %d[User] %d[Field, for example ratio] %d[Value]", s(&["fjuser", "ratio", "0"]), "/", None),
        ("SITE CHGRP %d[User] %d[Groups]", s(&["fjuser", "test"]), "/", None),
        ("SITE CHGADMIN %d[User] %d[Group]", s(&["fjuser", "test"]), "/", None),
        ("SITE CHANGE %d[User] flags %d[For example +3 or -3]", s(&["fjuser", "+3"]), "/", None),
        ("SITE CHPASS %d[User] %d[Password]", s(&["fjuser", "Pw5fjTest"]), "/", None),
        ("SITE GIVE %d[User] %d[Amount in KB, or with M, G, T] %d[Message]", s(&["fjuser", "1024", "Test"]), "/", None),
        ("SITE TAKE %d[User] %d[Amount in KB, or with M, G, T] %d[Message]", s(&["fjuser", "512", "Test"]), "/", None),
        ("SITE RENUSER %d[User] %d[New name]", s(&["fjuser", "fjuser2"]), "/", None),
        ("SITE DELUSER %d[User]", s(&["fjuser2"]), "/", None),
        ("SITE READD %d[User (empty: list deleted users)]", s(&[""]), "/", None),
        ("SITE READD %d[User (empty: list deleted users)]", s(&["fjuser2"]), "/", None),
        ("SITE GADDUSER %d[Group] %d[User] %d[Password] %d[ident@host]", s(&["test", "fjuser3", "Pw6fjTest", ip]), "/", None),
        ("SITE KICK %d[User]", s(&["fjuser3"]), "/", None),
        ("SITE KILL %d[Process ID]", s(&["999999"]), "/", None),
        // Requests
        ("SITE REQUEST %d[Request]", s(&["Fileject Test Request"]), "/", None),
        ("SITE REQUEST", s(&[]), "/", None),
        ("SITE REQFILLED %d[Number]", s(&["1"]), "/", None),
        // Dateien. Beim Un-Nuke ist der markierte NUKED-Name vorbelegt, abgeschickt wird der Originalname
        ("SITE DUPE %d[Words]", s(&["Test"]), "/", None),
        ("SITE FDUPE %d[File name]", s(&["tool.zip"]), "/", None),
        ("SITE UNDUPE %d[File name, * allowed]", s(&["tool.zip"]), "/", None),
        ("SITE SEARCH %d[Words]", s(&["Test"]), "/", None),
        ("SITE UPDATE %f", s(&[]), "/0DAY", Some("Other.Tool.v2.1-FJ")),
        ("SITE CHMOD %d[Mode, for example 755] %f", s(&["755"]), "/0DAY", Some("Other.Tool.v2.1-FJ")),
        ("SITE NUKE {%f} %d[Multiplier] %d[Reason]", s(&["3", "Fileject Test"]), "/0DAY", Some("Nuke.Me.v1.0-FJ")),
        ("SITE NUKES", s(&[]), "/", None),
        ("SITE UNNUKE {%d[Folder without the nuke prefix|%f]} %d[Reason]", s(&["Nuke.Me.v1.0-FJ", "Fileject Test"]), "/0DAY", Some("NUKED-Nuke.Me.v1.0-FJ")),
        ("SITE UNNUKES", s(&[]), "/", None),
        ("SITE WIPE -r %f", s(&[]), "/0DAY", Some("Wipe.Me.v1.0-FJ")),
        // Aufräumen
        ("SITE DELUSER %d[User]", s(&["fjuser2"]), "/", None),
        ("SITE DELUSER %d[User]", s(&["fjuser3"]), "/", None),
        ("SITE PURGE %d[User (empty: ALL deleted users)]", s(&["fjuser2"]), "/", None),
        ("SITE PURGE %d[User (empty: ALL deleted users)]", s(&["fjuser3"]), "/", None),
    ]
}

fn find<'a>(tree: &'a [CmdGroup], name: &str) -> Option<&'a str> {
    let mut hit = None;
    commands::walk(tree, &mut |_, c| {
        if c.lines.lines().next() == Some(name) && hit.is_none() {
            hit = Some(c.lines.clone());
        }
    });
    hit.map(|l| &*Box::leak(l.into_boxed_str()))
}

#[test]
#[ignore]
fn glftpd_commands_against_a_real_server() {
    let Ok(target) = std::env::var("FILEJECT_GLFTPD") else { return };
    let mut it = target.splitn(4, ':');
    let (host, port, user, pass) = (it.next().unwrap(), it.next().unwrap().parse::<u16>().unwrap(), it.next().unwrap(), it.next().unwrap());
    let tree = commands::defaults();
    let plan = plan(pass);

    // Jeder der Befehle kommt im Ablauf vor
    let mut all = Vec::new();
    commands::walk(&tree, &mut |_, c| all.push(c.lines.lines().next().unwrap_or_default().to_string()));
    let missing: Vec<&String> = all.iter().filter(|n| !plan.iter().any(|p| p.0 == n.as_str())).collect();
    assert!(missing.is_empty(), "nicht im Ablauf: {missing:?}");

    let log: crate::remote::Logger = Arc::new(|_, _| {});
    let o = FtpOptions { tw: Tweaks::default(), host: host.into(), port, user: user.into(), pass: pass.into(), tls: TlsMode::None, passive: true, timeout: Duration::from_secs(15), trusted: vec![] };
    let mut ftp = Ftp::connect(&o, log, Arc::new(Mutex::new(None))).expect("Anmeldung am glFTPd");
    let mut report = String::from("| Nr | Befehl | gesendet | Code | Antwort |\n|---|---|---|---|---|\n");
    for (n, (name, answers, dir, item)) in plan.iter().enumerate() {
        let lines = find(&tree, name).unwrap();
        ftp.cd(dir).expect("Ordner wechseln");
        let vars = Vars { item: item.map(|i| FileEntry { name: i.into(), is_dir: true, ..Default::default() }), path: dir.to_string(), clipboard: String::new(), answers: answers.clone() };
        for line in commands::expand(lines, &vars) {
            let Line::Raw(cmd) = line else { continue };
            let (code, text) = match ftp.cmd(&cmd) {
                Ok(r) => (r.code.to_string(), r.text),
                Err(e) => ("Fehler".into(), e.to_string()),
            };
            let shown = cmd.replace(pass, "***");
            let text = text.replace(pass, "***").lines().map(str::trim_end).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("<br>").replace('|', "\\|");
            report.push_str(&format!("| {} | {name} | `{shown}` | {code} | {text} |\n", n + 1));
        }
    }
    let out = std::env::var("FILEJECT_GLFTPD_REPORT").unwrap_or_else(|_| "glftpd-bericht.md".into());
    std::fs::write(&out, report).unwrap();
    println!("Bericht: {out}");
}

//! Sitzung an PuTTY übergeben (Strg+P): putty.exe finden, Argumente bauen, Startordner.

use std::path::{Path, PathBuf};

/// Angaben zur Sitzung für die Muster (Einstellungen > Anwendungen).
pub struct Vars {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
    /// Aktueller Remote-Ordner.
    pub path: String,
    pub key: String,
    /// Name der Seite.
    pub name: String,
}

/// Abfragen `!?Frage?Vorgabe!` in Reihenfolge; `\?` ist ein Fragezeichen in der Frage.
pub fn prompts(tpl: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tpl;
    while let Some(i) = rest.find("!?") {
        rest = &rest[i + 2..];
        let (q, after) = split_prompt(rest);
        let Some(end) = after.find('!') else { break };
        out.push((q, after[..end].to_string()));
        rest = &after[end + 1..];
    }
    out
}

/// Frage bis zum ersten `?`, das nicht mit `\` maskiert ist; liefert Frage und den Rest danach.
fn split_prompt(s: &str) -> (String, &str) {
    let mut q = String::new();
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\\' if it.peek().map(|(_, n)| *n) == Some('?') => {
                q.push('?');
                it.next();
            }
            '?' => return (q, &s[i + 1..]),
            c => q.push(c),
        }
    }
    (q, "")
}

/// Steht das Ende von `line` innerhalb von Anführungszeichen (Regeln von CommandLineToArgvW:
/// ein `"` hinter einer ungeraden Zahl `\` ist ein Zeichen, kein Anführungszeichen)?
fn in_quotes(line: &str) -> bool {
    let (mut quoted, mut slashes) = (false, 0usize);
    for c in line.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                if slashes % 2 == 0 {
                    quoted = !quoted;
                }
                slashes = 0;
            }
            _ => slashes = 0,
        }
    }
    quoted
}

/// `v` für die Stelle innerhalb von Anführungszeichen: `"` als `\"`, Backslashes davor und am
/// Ende verdoppelt, damit nichts das Anführungszeichen der Vorlage schließt.
fn escape_quoted(v: &str) -> String {
    let mut out = String::new();
    let mut slashes = 0usize;
    for c in v.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
                continue;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                slashes = 0;
                out.push(c);
                continue;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out
}

/// Wert in die Befehlszeile setzen, sodass er genau ein Argument bleibt (Ordnernamen kommen vom
/// Server und dürfen PuTTY keine eigenen Optionen wie -proxycmd unterschieben).
fn put_value(out: &mut String, v: &str) {
    if in_quotes(out) {
        out.push_str(&escape_quoted(v));
    } else if v.contains([' ', '\t', '"']) {
        out.push('"');
        out.push_str(&escape_quoted(v));
        out.push('"');
    } else {
        out.push_str(v);
    }
}

/// Muster auflösen: !! ! , !/ Ordner, !@ Host, !U Benutzer, !P Passwort, !# Port, !K Schlüssel,
/// !N Name, !?Frage?Vorgabe! nimmt die Antworten aus `answers`, !`Befehl` die Ausgabe von `run`.
pub fn expand(tpl: &str, v: &Vars, answers: &[String], run: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut prompt_no = 0;
    let mut rest = tpl;
    while let Some(i) = rest.find('!') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let mut chars = after.chars();
        let Some(c) = chars.next() else {
            out.push('!');
            rest = "";
            break;
        };
        let skip = c.len_utf8();
        let plain = put_value;
        match c {
            '!' => out.push('!'),
            '/' => plain(&mut out, &v.path),
            '@' => plain(&mut out, &v.host),
            'U' => plain(&mut out, &v.user),
            'P' => plain(&mut out, &v.pass),
            '#' => plain(&mut out, &v.port.to_string()),
            'K' => plain(&mut out, &v.key),
            'N' => plain(&mut out, &v.name),
            '?' => {
                let (_, after_q) = split_prompt(&after[1..]);
                let Some(end) = after_q.find('!') else {
                    out.push_str("!?");
                    rest = &after[1..];
                    continue;
                };
                let default = &after_q[..end];
                put_value(&mut out, answers.get(prompt_no).map(String::as_str).unwrap_or(default));
                prompt_no += 1;
                rest = &after_q[end + 1..];
                continue;
            }
            '`' => {
                if let Some(end) = after[1..].find('`') {
                    put_value(&mut out, run(&after[1..1 + end]).trim());
                    rest = &after[1 + end + 1..];
                    continue;
                }
                out.push_str("!`");
            }
            other => {
                out.push('!');
                out.push(other);
            }
        }
        rest = &after[skip..];
    }
    out.push_str(rest);
    out
}

/// Programm und Argumente einer Befehlszeile; das Programm darf in Anführungszeichen stehen.
pub fn split_command(cmd: &str) -> (String, String) {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') {
        if let Some(end) = r.find('"') {
            return (r[..end].to_string(), r[end + 1..].trim().to_string());
        }
    }
    match c.split_once(' ') {
        Some((p, a)) => (p.to_string(), a.trim().to_string()),
        None => (c.to_string(), String::new()),
    }
}

/// %NAME% durch Umgebungsvariablen ersetzen; unbekannte bleiben stehen.
pub fn expand_env(s: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(end) if end > 0 && !after[..end].contains(' ') => {
                let name = &after[..end];
                match env(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Argumente für PuTTY ohne eigene Befehlszeile: SSH mit Startordner, auf Wunsch mit
/// Passwort (-pw) und gespeicherter Sitzung (-load); FTP-Seiten als Telnet.
pub fn putty_args_ext(v: &Vars, cmd_file: &Path, with_pass: bool, telnet: bool, session: Option<&str>) -> Vec<String> {
    if telnet {
        return vec!["-telnet".into(), v.host.clone()];
    }
    let mut a = Vec::new();
    if let Some(s) = session {
        a.extend(["-load".to_string(), s.to_string()]);
    }
    a.extend(putty_args(&v.user, &v.host, v.port, &v.key, cmd_file));
    if with_pass && !v.pass.is_empty() {
        a.extend(["-pw".to_string(), v.pass.clone()]);
    }
    a
}

/// Sitzungsname wie PuTTY ihn in der Registrierung ablegt (Leerzeichen und Sonderzeichen als %XX).
pub fn session_key(name: &str) -> String {
    name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Gibt es unter `<schlüssel>\Sessions` eine gespeicherte Sitzung dieses Namens?
#[cfg(windows)]
pub fn session_exists(reg_key: &str, name: &str) -> bool {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
    let path: Vec<u16> = format!("{reg_key}\\Sessions\\{}", session_key(name)).encode_utf16().chain(std::iter::once(0)).collect();
    let mut h: HKEY = std::ptr::null_mut();
    let ok = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut h) } == 0;
    if ok {
        unsafe { RegCloseKey(h) };
    }
    ok
}

#[cfg(not(windows))]
pub fn session_exists(_reg_key: &str, _name: &str) -> bool {
    false
}

/// Pfad für eine POSIX-Shell in einfache Anführungszeichen, `'` als `'\''`.
pub fn quote_sh(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// Was PuTTY nach dem Login ausführt: in den Ordner wechseln, dann eine Login-Shell.
pub fn remote_command(cwd: &str) -> String {
    if cwd.is_empty() {
        "exec $SHELL -l\n".into()
    } else {
        format!("cd {} && exec $SHELL -l\n", quote_sh(cwd))
    }
}

pub fn is_ppk(key_file: &str) -> bool {
    Path::new(key_file).extension().map(|e| e.eq_ignore_ascii_case("ppk")).unwrap_or(false)
}

/// Schlüssel für PuTTY: die .ppk selbst oder eine gleichnamige .ppk neben der OpenSSH-Datei
/// (PuTTY liest mit -i nur .ppk; Fileject selbst nimmt beide).
pub fn putty_key(key_file: &str) -> Option<String> {
    if key_file.is_empty() {
        return None;
    }
    if is_ppk(key_file) {
        return Some(key_file.to_string());
    }
    let p = Path::new(key_file);
    [PathBuf::from(format!("{key_file}.ppk")), p.with_extension("ppk")].into_iter().find(|c| c.is_file()).map(|c| c.to_string_lossy().into_owned())
}

/// Argumente für putty.exe. Das Passwort geht nie mit; `-i` nur mit einer .ppk (putty_key).
pub fn putty_args(user: &str, host: &str, port: u16, key_file: &str, cmd_file: &Path) -> Vec<String> {
    let target = if user.is_empty() { host.to_string() } else { format!("{user}@{host}") };
    let mut v = vec!["-ssh".to_string(), target, "-P".into(), port.to_string()];
    if let Some(k) = putty_key(key_file) {
        v.push("-i".into());
        v.push(k);
    }
    v.extend(["-t".into(), "-m".into(), cmd_file.to_string_lossy().into_owned()]);
    v
}

/// Ist ein PuTTY-Pfad eingetragen, der auf keine Datei zeigt?
pub fn setting_invalid(setting: &str) -> bool {
    let s = setting.trim().trim_matches('"');
    !s.is_empty() && !Path::new(s).is_file()
}

/// Einstellung, dann PATH, dann neben der EXE, dann `<ProgramFiles>\PuTTY`.
pub fn find_putty(setting: &str, exe_dir: &Path, path_var: Option<&str>, program_files: Option<&Path>) -> Option<PathBuf> {
    let set = PathBuf::from(setting.trim().trim_matches('"'));
    if !setting.trim().is_empty() && set.is_file() {
        return Some(set);
    }
    let from_path = path_var
        .into_iter()
        .flat_map(|p| p.split(';'))
        .filter(|d| !d.trim().is_empty())
        .map(|d| PathBuf::from(d.trim().trim_matches('"')).join("putty.exe"));
    let rest = [Some(exe_dir.join("putty.exe")), program_files.map(|p| p.join("PuTTY").join("putty.exe"))].into_iter().flatten();
    from_path.chain(rest).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openssh_key_uses_the_ppk_beside_it() {
        let d = std::env::temp_dir().join(format!("fileject-ppk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let key = d.join("debian-fh");
        std::fs::write(&key, "openssh").unwrap();
        let k = key.to_string_lossy().into_owned();
        assert_eq!(putty_key(&k), None, "ohne .ppk daneben kein -i");
        std::fs::write(d.join("debian-fh.ppk"), "ppk").unwrap();
        let ppk = d.join("debian-fh.ppk").to_string_lossy().into_owned();
        assert_eq!(putty_key(&k), Some(ppk.clone()), "gleichnamige .ppk daneben");
        assert_eq!(putty_key(&ppk), Some(ppk.clone()), ".ppk direkt");
        let a = putty_args("root", "h", 22, &k, Path::new("c.txt"));
        assert!(a.windows(2).any(|w| w[0] == "-i" && w[1] == ppk), "{a:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
    fn vars() -> Vars {
        Vars { host: "h.example".into(), port: 2222, user: "anna".into(), pass: "p w!".into(), path: "/var/www".into(), key: r"C:\k\id.ppk".into(), name: "Kunde A".into() }
    }

    #[test]
    fn patterns_are_filled_in() {
        let run = |c: &str| if c == "echo x" { "x
".to_string() } else { String::new() };
        let out = expand("-ssh !U@!@ -P !# -pw !P -i !K -title \"!N\" cd '!/' !! !`echo x`", &vars(), &[], &run);
        assert_eq!(out, r#"-ssh anna@h.example -P 2222 -pw "p w!" -i C:\k\id.ppk -title "Kunde A" cd '/var/www' ! x"#);
        let tpl = r"-l !?Benutzer?root! -t !?Fenster\?Titel?ok!";
        assert_eq!(prompts(tpl), [("Benutzer".to_string(), "root".to_string()), ("Fenster?Titel".to_string(), "ok".to_string())]);
        assert_eq!(expand(tpl, &vars(), &["admin".into(), "x".into()], &run), "-l admin -t x");
    }

    /// Befehlszeile zerlegen wie CommandLineToArgvW / PuTTY (Anführungszeichen, \").
    fn argv(line: &str) -> Vec<String> {
        let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' {
                let n = chars[i..].iter().take_while(|&&x| x == '\\').count();
                if chars.get(i + n) == Some(&'"') {
                    cur.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        cur.push('"');
                    } else {
                        quoted = !quoted;
                    }
                    i += n + 1;
                } else {
                    cur.extend(std::iter::repeat_n('\\', n));
                    i += n;
                }
                any = true;
                continue;
            }
            match c {
                '"' => {
                    quoted = !quoted;
                    any = true;
                }
                ' ' | '\t' if !quoted => {
                    if any {
                        out.push(std::mem::take(&mut cur));
                        any = false;
                    }
                }
                _ => {
                    cur.push(c);
                    any = true;
                }
            }
            i += 1;
        }
        if any {
            out.push(cur);
        }
        out
    }

    #[test]
    fn values_from_the_server_stay_one_argument() {
        let run = |_: &str| String::new();
        let mut v = vars();
        // Ordnername auf dem Server, der PuTTY eine eigene Option unterschieben will
        v.path = r#"/srv/x" -proxycmd "calc"#.into();
        for tpl in [r#"-ssh !@ -cmd "cd !/""#, "-ssh !@ -cmd !/", "-ssh !@ -cmd '!/'"] {
            let line = expand(tpl, &v, &[], &run);
            let a = argv(&line);
            assert!(!a.iter().any(|x| x == "-proxycmd"), "{tpl} -> {line} -> {a:?}");
            assert_eq!(a.len(), 4, "{tpl} -> {line} -> {a:?}");
            assert!(a[3].contains("-proxycmd") && a[3].contains("/srv/x"), "Wert vollständig in einem Argument: {a:?}");
        }
        v.path = r"/srv/ende".into();
        let a = argv(&expand(r#"-cmd "cd !/" -x"#, &v, &[], &run));
        assert_eq!(a, ["-cmd", r"cd /srv/ende", "-x"], "Backslash am Ende schließt das Anführungszeichen nicht auf");
    }

    #[test]
    fn command_lines_split_and_expand_env() {
        assert_eq!(split_command(r#""C:\Program Files\PuTTY\putty.exe" -ssh x"#), (r"C:\Program Files\PuTTY\putty.exe".to_string(), "-ssh x".to_string()));
        assert_eq!(split_command("kitty.exe"), ("kitty.exe".to_string(), String::new()));
        assert_eq!(split_command(r"C:\Tools\putty.exe -load x"), (r"C:\Tools\putty.exe".to_string(), "-load x".to_string()));
        let env = |k: &str| (k.eq_ignore_ascii_case("ProgramFiles")).then(|| r"C:\Program Files".to_string());
        assert_eq!(expand_env(r"%ProgramFiles%\PuTTY\putty.exe %UNBEKANNT%", &env), r"C:\Program Files\PuTTY\putty.exe %UNBEKANNT%");
    }

    #[test]
    fn default_args_with_password_and_telnet() {
        let f = std::path::Path::new(r"C:\d\c.txt");
        let a = putty_args_ext(&vars(), f, true, false, Some("Kunde A"));
        assert!(a.windows(2).any(|w| w == ["-pw", "p w!"]));
        assert!(a.windows(2).any(|w| w == ["-load", "Kunde A"]));
        let t = putty_args_ext(&vars(), f, false, true, None);
        assert_eq!(t, ["-telnet", "h.example"]);
    }

    #[test]
    fn session_names_escape_like_putty() {
        assert_eq!(session_key("Kunde A/1"), "Kunde%20A%2F1");
    }

    #[test]
    fn invalid_setting_is_reported() {
        assert!(!setting_invalid(""));
        assert!(!setting_invalid("   "));
        assert!(setting_invalid(r"C:\gibt\es\nicht\putty.exe"));
        let exe = std::env::current_exe().unwrap();
        assert!(!setting_invalid(&exe.to_string_lossy()));
    }

    #[test]
    fn quote_sh_cases() {
        assert_eq!(quote_sh("/var/www"), "'/var/www'");
        assert_eq!(quote_sh("/home/user/it's $HOME"), r#"'/home/user/it'\''s $HOME'"#);
        assert_eq!(quote_sh("/srv/Übung mit Leer"), "'/srv/Übung mit Leer'");
    }

    #[test]
    fn args_with_and_without_ppk() {
        let f = Path::new(r"D:\x\putty-cmd.txt");
        assert_eq!(
            putty_args("user", "h.example", 2222, r"C:\k\id.PPK", f),
            ["-ssh", "user@h.example", "-P", "2222", "-i", r"C:\k\id.PPK", "-t", "-m", r"D:\x\putty-cmd.txt"]
        );
        assert_eq!(putty_args("user", "h.example", 22, r"C:\k\id_ed25519", f), ["-ssh", "user@h.example", "-P", "22", "-t", "-m", r"D:\x\putty-cmd.txt"]);
    }

    #[test]
    fn remote_command_cd_then_shell() {
        assert_eq!(remote_command("/var/www"), "cd '/var/www' && exec $SHELL -l\n");
        assert_eq!(remote_command(""), "exec $SHELL -l\n");
    }

    #[test]
    fn find_putty_order() {
        let base = std::env::temp_dir().join(format!("fileject-putty-{}", std::process::id()));
        let (a, b, exe, pf) = (base.join("a"), base.join("b"), base.join("exe"), base.join("pf"));
        for d in [&a, &b, &exe, &pf.join("PuTTY")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let path_var = format!("{};{}", a.display(), b.display());
        let missing = base.join("gibtsnicht.exe");
        // Nichts vorhanden.
        assert_eq!(find_putty("", &exe, Some(&path_var), Some(&pf)), None);
        // Programme-Ordner als letzter Ausweg.
        std::fs::write(pf.join("PuTTY").join("putty.exe"), b"").unwrap();
        assert_eq!(find_putty("", &exe, Some(&path_var), Some(&pf)), Some(pf.join("PuTTY").join("putty.exe")));
        // Neben der EXE vor Programme.
        std::fs::write(exe.join("putty.exe"), b"").unwrap();
        assert_eq!(find_putty("", &exe, Some(&path_var), Some(&pf)), Some(exe.join("putty.exe")));
        // PATH vor der EXE, erster Treffer gewinnt.
        std::fs::write(a.join("putty.exe"), b"").unwrap();
        std::fs::write(b.join("putty.exe"), b"").unwrap();
        assert_eq!(find_putty(&missing.to_string_lossy(), &exe, Some(&path_var), Some(&pf)), Some(a.join("putty.exe")));
        // Gültige Einstellung gewinnt.
        let set = b.join("putty.exe");
        assert_eq!(find_putty(&set.to_string_lossy(), &exe, Some(&path_var), Some(&pf)), Some(set));
        let _ = std::fs::remove_dir_all(&base);
    }
}

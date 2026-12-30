//! Zeitplan: Warteschlange > Planen um und Werkzeuge > Zeitplan
//! über die Windows-Aufgabenplanung.
//!
//! Geplante Aufgaben liegen im Ordner \Fileject\ der Aufgabenplanung und starten Fileject mit
//! `-runqueue=<datei> -oncomplete=<n>`. Angelegt wird über eine XML-Definition (schtasks
//! /XML), damit das Datumsformat des Systems keine Rolle spielt. Die Angaben je Aufgabe
//! stehen zusätzlich in schedule.json, damit sie sich wieder bearbeiten lassen.

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

/// Datum "TT.MM.JJJJ" und Uhrzeit "HH:MM[:SS]".
pub fn parse_when(date: &str, time: &str) -> Option<NaiveDateTime> {
    let d = NaiveDate::parse_from_str(date.trim(), "%d.%m.%Y").ok()?;
    let t = NaiveTime::parse_from_str(time.trim(), "%H:%M:%S").or_else(|_| NaiveTime::parse_from_str(time.trim(), "%H:%M")).ok()?;
    Some(d.and_time(t))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Once,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub name: String,
    pub queue: String,
    /// Bei Abschluss (Warteschlange > Bei Übertragung komplett), ab Werk Fileject beenden.
    pub on_complete: u8,
    pub kind: Kind,
    pub start: NaiveDateTime,
    /// Alle n Tage bzw. Wochen bzw. Monate.
    pub every: u32,
    /// Wochentage: So=1, Mo=2, Di=4, Mi=8, Do=16, Fr=32, Sa=64.
    pub days: u8,
    /// Wiederholen alle n Minuten (0 = nein), bis zum Ende des Tages.
    pub repeat_min: u32,
    pub enabled: bool,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// XML-Definition für schtasks /Create /XML.
pub fn task_xml(t: &Task, exe: &str) -> String {
    let start = t.start.format("%Y-%m-%dT%H:%M:%S");
    let every = t.every.max(1);
    let repeat = if t.repeat_min > 0 { format!("<Repetition><Interval>PT{}M</Interval><Duration>P1D</Duration></Repetition>", t.repeat_min) } else { String::new() };
    let trigger = match t.kind {
        Kind::Once => format!("<TimeTrigger>{repeat}<StartBoundary>{start}</StartBoundary><Enabled>true</Enabled></TimeTrigger>"),
        Kind::Daily => format!("<CalendarTrigger>{repeat}<StartBoundary>{start}</StartBoundary><Enabled>true</Enabled><ScheduleByDay><DaysInterval>{every}</DaysInterval></ScheduleByDay></CalendarTrigger>"),
        Kind::Weekly => {
            let names = [(1, "Sunday"), (2, "Monday"), (4, "Tuesday"), (8, "Wednesday"), (16, "Thursday"), (32, "Friday"), (64, "Saturday")];
            let mut days: String = names.iter().filter(|(b, _)| t.days & b != 0).map(|(_, n)| format!("<{n} />")).collect();
            if days.is_empty() {
                days = format!("<{} />", names[t.start.weekday().num_days_from_sunday() as usize].1);
            }
            format!("<CalendarTrigger>{repeat}<StartBoundary>{start}</StartBoundary><Enabled>true</Enabled><ScheduleByWeek><WeeksInterval>{every}</WeeksInterval><DaysOfWeek>{days}</DaysOfWeek></ScheduleByWeek></CalendarTrigger>")
        }
        Kind::Monthly => {
            let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            let m: String = months.iter().map(|n| format!("<{n} />")).collect();
            format!("<CalendarTrigger>{repeat}<StartBoundary>{start}</StartBoundary><Enabled>true</Enabled><ScheduleByMonth><DaysOfMonth><Day>{}</Day></DaysOfMonth><Months>{m}</Months></ScheduleByMonth></CalendarTrigger>", t.start.day())
        }
    };
    let args = format!("-runqueue=\"{}\" -oncomplete={}", t.queue, t.on_complete);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
<RegistrationInfo><Description>Fileject: {name}</Description></RegistrationInfo>\
<Triggers>{trigger}</Triggers>\
<Principals><Principal id=\"Author\"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><StartWhenAvailable>true</StartWhenAvailable><Enabled>{enabled}</Enabled><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings>\
<Actions Context=\"Author\"><Exec><Command>{exe}</Command><Arguments>{args}</Arguments></Exec></Actions></Task>",
        name = esc(&t.name),
        exe = esc(exe),
        args = esc(&args),
        enabled = t.enabled,
    )
}

/// Eine Zeile aus schtasks /Query /FO CSV /V /NH.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Ordner und Name in der Aufgabenplanung
    pub path: String,
    pub name: String,
    pub next: String,
    pub status: String,
    pub last: String,
    pub result: String,
}

fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// Nur Aufgaben im Ordner \Fileject\ und die unter einem alten Programmnamen, jede einmal.
pub fn parse_query(text: &str) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let f = csv_fields(l);
        let Some(path) = f.get(1).and_then(|n| n.strip_prefix('\\')) else { continue };
        let Some(name) = path.split_once('\\').filter(|(dir, _)| *dir == "Fileject" || crate::edition::OLD_NAMES.contains(dir)).map(|(_, n)| n) else { continue };
        if out.iter().any(|r| r.name == name) {
            continue;
        }
        let g = |k: usize| f.get(k).cloned().unwrap_or_default();
        out.push(Row { path: path.to_string(), name: name.to_string(), next: g(2), status: g(3), last: g(5), result: g(6) });
    }
    out
}

pub fn encode(tasks: &[Task]) -> String {
    serde_json::to_string_pretty(tasks).unwrap_or_default()
}

pub fn decode(s: &str) -> Vec<Task> {
    serde_json::from_str(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn date_and_time_are_read_like_the_pickers() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        assert_eq!(parse_when("16.11.2026", "14:30"), d.and_hms_opt(14, 30, 0));
        assert_eq!(parse_when(" 16.11.2026 ", "14:30:15"), d.and_hms_opt(14, 30, 15));
        assert_eq!(parse_when("16.11.2026", "25:00"), None);
        assert_eq!(parse_when("2026-11-16", "14:30"), None);
    }

    #[test]
    fn task_xml_has_trigger_and_action() {
        let start = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap().and_hms_opt(3, 0, 0).unwrap();
        let mut t = Task { name: "Sicherung".into(), queue: r"C:\Q\a & b.queue".into(), on_complete: 2, kind: Kind::Weekly, start, every: 1, days: 0b0000_0110, repeat_min: 0, enabled: true };
        let x = task_xml(&t, r"C:\Fileject\Fileject.exe");
        assert!(x.contains("<StartBoundary>2026-11-16T03:00:00</StartBoundary>"));
        assert!(x.contains("<ScheduleByWeek>") && x.contains("<Monday />") && x.contains("<Tuesday />") && !x.contains("<Sunday />"));
        assert!(x.contains("<Command>C:\\Fileject\\Fileject.exe</Command>"));
        assert!(x.contains("-runqueue=&quot;C:\\Q\\a &amp; b.queue&quot; -oncomplete=2"), "XML maskiert");
        assert!(x.contains("<Enabled>true</Enabled>"));
        t.kind = Kind::Once;
        t.repeat_min = 30;
        let x = task_xml(&t, "f.exe");
        assert!(x.contains("<TimeTrigger>") && x.contains("<Interval>PT30M</Interval>"));
        t.kind = Kind::Daily;
        t.every = 3;
        assert!(task_xml(&t, "f.exe").contains("<DaysInterval>3</DaysInterval>"));
        t.kind = Kind::Monthly;
        assert!(task_xml(&t, "f.exe").contains("<Day>16</Day>"));
    }

    #[test]
    fn query_rows_from_schtasks_csv() {
        let csv = "\"PC\",\"\\Fileject\\Sicherung\",\"17.11.2026 03:00:00\",\"Bereit\",\"Interaktiv\",\"16.11.2026 03:00:00\",\"0\",\"anna\",\"x\"\r\n\"PC\",\"\\Microsoft\\Andere\",\"N/A\",\"Bereit\",\"\",\"\",\"\",\"\",\"\"\r\n";
        let r = parse_query(csv);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Sicherung");
        assert_eq!(r[0].next, "17.11.2026 03:00:00");
        assert_eq!(r[0].status, "Bereit");
        assert_eq!(r[0].last, "16.11.2026 03:00:00");
        assert_eq!(r[0].result, "0");
        // Aufgaben unter einem alten Programmnamen bleiben sichtbar und behalten ihren Ort
        for dir in crate::edition::OLD_NAMES {
            let old = parse_query(&format!("\"PC\",\"\\{dir}\\Alt\",\"N/A\",\"Bereit\",\"\",\"\",\"\",\"\",\"\"\r\n"));
            assert_eq!((old[0].name.as_str(), old[0].path.clone()), ("Alt", format!("{dir}\\Alt")));
        }
        assert!(parse_query("\"PC\",\"\\Fremd\\Alt\",\"N/A\",\"Bereit\",\"\",\"\",\"\",\"\",\"\"\r\n").is_empty());
    }
}

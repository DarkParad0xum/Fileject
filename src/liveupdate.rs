//! Hilfe > Nach Updates suchen und Einstellungen > LiveUpdate: das Fenster mit den Schritten
//! der Prüfung, der Abruf läuft in einem eigenen Thread (update.rs).

use crate::edition::{UPDATE_EDITABLE, UPDATE_TOKEN, UPDATE_URL};
use crate::i18n::{colon, tr};
use crate::iconui::{bt, Art};
use crate::update::{Creds, Found, Kind, Step};
use egui::{vec2, Color32, RichText};
use std::sync::{Arc, Mutex};

/// Einstellungen für einen Abruf, aus der ini oder dem offenen Einstellungsdialog.
#[derive(Debug, Clone, PartialEq)]
pub struct Cfg {
    pub url: String,
    pub creds: Creds,
    pub beta: bool,
}

impl Cfg {
    /// `get("update/Url")` usw.; das Passwort steht DPAPI-verschlüsselt in update/Pass.
    pub fn from(get: impl Fn(&str) -> Option<String>) -> Cfg {
        let beta = get("update/Beta").as_deref() == Some("1");
        if !UPDATE_EDITABLE {
            return Cfg { url: UPDATE_URL.into(), creds: Creds::default(), beta };
        }
        let url = get("update/Url").filter(|u| !u.trim().is_empty()).unwrap_or_else(|| UPDATE_URL.to_string());
        let creds = Creds { user: get("update/User").unwrap_or_default(), pass: crate::update::unprotect(&get("update/Pass").unwrap_or_default()) };
        Cfg { creds: with_builtin(creds, &url, UPDATE_TOKEN), url, beta }
    }
}

/// Zeigt die Adresse auf das eingebaute Repo?
pub fn is_builtin_repo(url: &str) -> bool {
    let api = |u: &str| crate::update::source(u).map(|s| s.api.to_lowercase());
    api(url).is_some_and(|a| Some(a) == api(UPDATE_URL))
}

/// Ohne eigene Angaben gilt der eingebaute Token; eigene Angaben gehen immer vor. Er gehört nur zum
/// eingebauten Repo, an eine andere Adresse geht er nie.
pub fn with_builtin(c: Creds, url: &str, builtin: Option<&str>) -> Creds {
    match builtin.map(str::trim).filter(|t| !t.is_empty() && is_builtin_repo(url)) {
        Some(t) if c.user.trim().is_empty() && c.pass.is_empty() => Creds { user: String::new(), pass: t.to_string() },
        _ => c,
    }
}

/// Automatisch prüfen (update/Auto)? Ab Werk ja, bei der System-MSI (zentral verteilt) nein.
pub fn auto_on(get: impl Fn(&str) -> Option<String>, kind: Kind) -> bool {
    match get("update/Auto").as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => kind != Kind::SystemMsi,
    }
}

/// Im laufenden Programm wieder fällig? Wenn die letzte Prüfung (Unix-Sekunden in update/Last)
/// mindestens update/Days Tage her ist. Beim Start zählt nur [`auto_on`].
pub fn auto_due(get: impl Fn(&str) -> Option<String>, kind: Kind, now: i64) -> bool {
    let days = get("update/Days").and_then(|d| d.trim().parse::<i64>().ok()).unwrap_or(7).max(1);
    let last = get("update/Last").and_then(|d| d.trim().parse::<i64>().ok()).unwrap_or(0);
    auto_on(&get, kind) && (now - last >= days * 86_400 || last > now)
}

#[derive(Debug, Clone)]
pub enum Phase {
    Checking,
    Current,
    Found(Found),
    Failed(String),
    Installing,
    Done,
    InstallFailed(String),
}

#[derive(Debug)]
pub struct State {
    pub phase: Phase,
    /// Erledigte Schritte und der gerade laufende
    pub done: Vec<Step>,
    pub now: Option<Step>,
}

pub type Shared = Arc<Mutex<State>>;

/// Prüft im Hintergrund; das Fenster und poll lesen `Shared`.
pub fn start_check(cfg: Cfg, ctx: egui::Context) -> Shared {
    let st: Shared = Arc::new(Mutex::new(State { phase: Phase::Checking, done: Vec::new(), now: Some(Step::Connect) }));
    let s2 = st.clone();
    std::thread::spawn(move || {
        let mut step = |s: Step| {
            let mut g = s2.lock().unwrap();
            if let Some(prev) = g.now.replace(s) {
                if prev != s {
                    g.done.push(prev);
                }
            }
            ctx.request_repaint();
        };
        // Ein Absturz darf das Fenster nicht in "In Bearbeitung" stehen lassen
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::update::check(&cfg.url, &cfg.creds, cfg.beta, env!("CARGO_PKG_VERSION"), &mut step))).unwrap_or_else(|p| Err(panic_text(p)));
        let mut g = s2.lock().unwrap();
        g.phase = match r {
            Ok(Some(f)) => {
                if let Some(n) = g.now.take() {
                    g.done.push(n);
                }
                Phase::Found(f)
            }
            Ok(None) => {
                g.done = vec![Step::Connect, Step::Login, Step::Info];
                g.now = None;
                Phase::Current
            }
            Err(e) => Phase::Failed(e),
        };
        ctx.request_repaint();
    });
    st
}

fn start_install(st: &Shared, cfg: &Cfg, found: Found, kind: Kind, ctx: egui::Context) {
    {
        let mut g = st.lock().unwrap();
        g.phase = Phase::Installing;
        g.now = Some(Step::Download);
    }
    let (s2, creds) = (st.clone(), cfg.creds.clone());
    std::thread::spawn(move || {
        let mut step = |s: Step| {
            let mut g = s2.lock().unwrap();
            if let Some(prev) = g.now.replace(s) {
                if prev != s {
                    g.done.push(prev);
                }
            }
            ctx.request_repaint();
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| crate::update::install(&found, &creds, kind, &exe, &mut step)))).unwrap_or_else(|p| Err(panic_text(p)));
        let mut g = s2.lock().unwrap();
        g.phase = match r {
            Ok(()) => {
                if let Some(n) = g.now.take() {
                    g.done.push(n);
                }
                Phase::Done
            }
            Err(e) => Phase::InstallFailed(e),
        };
        ctx.request_repaint();
    });
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    let t = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
    format!("{} {t}", colon("Internal error"))
}

pub struct Dlg {
    pub st: Shared,
    pub cfg: Cfg,
    pub kind: Kind,
}

fn step_label(s: Step) -> String {
    match s {
        Step::Connect => tr("Contacting the server"),
        Step::Login => tr("Reading the list of releases"),
        Step::Info => tr("Downloading update information"),
        Step::Download => tr("Downloading update"),
        Step::Verify => tr("Verifying signature"),
        Step::Install => tr("Installing"),
    }
}

/// Zeichnet das Fenster. Rückgabe: noch offen, und ob nach einer Installation neu zu starten ist.
pub fn show(ctx: &egui::Context, d: &mut Dlg) -> (bool, bool) {
    let title = tr("LiveUpdate");
    let mut open = true;
    let mut restart = false;
    let mut go = false;
    let (phase, done, now) = {
        let g = d.st.lock().unwrap();
        (g.phase.clone(), g.done.clone(), g.now)
    };
    let failed = matches!(phase, Phase::Failed(_) | Phase::InstallFailed(_));
    crate::style::modal(egui::Id::new("liveupdate")).frame(crate::style::dialog_frame()).show(ctx, |ui| {
        let (_, x) = crate::style::dialog_body(ui, Art::Refresh, &title, true, |ui| {
            let pal = crate::style::pal();
            ui.set_width(400.0);
            let head = match &phase {
                Phase::Checking | Phase::Installing => tr("In Progress"),
                Phase::Found(_) => tr("Update available"),
                Phase::Current | Phase::Done => tr("Finished"),
                Phase::Failed(_) | Phase::InstallFailed(_) => tr("Error"),
            };
            egui::Frame::new().fill(pal.header).stroke(egui::Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(head).strong());
            });
            ui.add_space(8.0);
            ui.label(tr("LiveUpdate determines which updates are available."));
            ui.add_space(6.0);
            let installing = matches!(phase, Phase::Installing | Phase::Done | Phase::InstallFailed(_));
            let steps: &[Step] = if installing { &[Step::Connect, Step::Login, Step::Info, Step::Download, Step::Verify, Step::Install] } else { &[Step::Connect, Step::Login, Step::Info] };
            for s in steps {
                let color = if done.contains(s) {
                    Color32::from_rgb(0x2e, 0xcc, 0x40)
                } else if now == Some(*s) && failed {
                    Color32::from_rgb(0xe0, 0x30, 0x30)
                } else if now == Some(*s) {
                    Color32::from_rgb(0xf3, 0x9c, 0x3a)
                } else {
                    Color32::from_gray(0xb8)
                };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().circle(r.center(), 6.0, color, egui::Stroke::new(1.0, Color32::from_gray(0x80)));
                    ui.label(step_label(*s));
                });
            }
            ui.add_space(8.0);
            let own = env!("CARGO_PKG_VERSION");
            match &phase {
                Phase::Current => {
                    ui.label(format!("{} ({own}).", tr("Fileject is up to date")));
                }
                Phase::Found(f) => {
                    let date = chrono::NaiveDate::parse_from_str(f.release.published_at.get(..10).unwrap_or_default(), "%Y-%m-%d").map(|d| d.format("%d.%m.%Y").to_string()).unwrap_or_default();
                    ui.label(RichText::new(format!("{} {} ({}: {date})", tr("New version"), f.manifest.version, tr("Release Date"))).strong());
                    ui.label(format!("{} {own}", colon("Installed")));
                    if !f.release.body.trim().is_empty() {
                        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                            ui.label(f.release.body.trim());
                        });
                    }
                    if d.kind == Kind::SystemMsi {
                        ui.label(RichText::new(tr(crate::update::MANAGED_TEXT)).color(pal.note));
                    }
                }
                Phase::Failed(e) | Phase::InstallFailed(e) => {
                    ui.label(RichText::new(e).color(pal.danger));
                }
                Phase::Done => restart = true,
                _ => {}
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(bt(Art::Exit, tr("Close")).min_size(vec2(84.0, 26.0))).clicked() {
                        open = false;
                    }
                    if matches!(phase, Phase::Found(_)) && d.kind != Kind::SystemMsi && ui.add(bt(Art::Download, tr("Update now")).min_size(vec2(120.0, 26.0))).clicked() {
                        go = true;
                    }
                });
            });
        });
        if x {
            open = false;
        }
    });
    if go {
        if let Phase::Found(f) = phase {
            start_install(&d.st, &d.cfg, f, d.kind, ctx.clone());
        }
    }
    (open && !restart, restart)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini<'a>(v: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| v.iter().find(|(a, _)| *a == k).map(|(_, b)| b.to_string())
    }

    #[test]
    fn checking_is_due_after_the_set_days() {
        let day = 86_400;
        let now = 100 * day;
        assert!(auto_due(ini(&[]), Kind::Portable, now), "nie geprüft: fällig");
        assert!(!auto_due(ini(&[]), Kind::SystemMsi, now), "System-MSI ab Werk aus");
        assert!(auto_due(ini(&[("update/Auto", "1")]), Kind::SystemMsi, now), "eingeschaltet auch dort");
        assert!(!auto_due(ini(&[("update/Auto", "0")]), Kind::UserMsi, now));
        assert!(!auto_due(ini(&[("update/Last", &(now - 6 * day).to_string())]), Kind::Portable, now), "Standard 7 Tage");
        assert!(auto_due(ini(&[("update/Last", &(now - 7 * day).to_string())]), Kind::Portable, now));
        assert!(auto_due(ini(&[("update/Days", "1"), ("update/Last", &(now - day).to_string())]), Kind::UserMsi, now));
        assert!(auto_due(ini(&[("update/Last", &(now + day).to_string())]), Kind::Portable, now), "Uhr verstellt: lieber prüfen");
    }

    #[test]
    fn every_start_checks_unless_switched_off() {
        let now = 100 * 86_400;
        let just_now = now.to_string();
        assert!(auto_on(ini(&[("update/Last", &just_now)]), Kind::Portable), "beim Start auch direkt nach der letzten Prüfung");
        assert!(!auto_on(ini(&[("update/Auto", "0")]), Kind::Portable));
        assert!(!auto_on(ini(&[]), Kind::SystemMsi), "zentral verteilt: ab Werk aus");
        assert!(auto_on(ini(&[("update/Auto", "1")]), Kind::SystemMsi));
    }

    #[test]
    fn the_builtin_token_fills_in_only_when_nothing_is_entered() {
        let none = Creds::default();
        let url = UPDATE_URL;
        assert_eq!(with_builtin(none.clone(), url, Some("eingebaut")), Creds { user: String::new(), pass: "eingebaut".into() });
        assert_eq!(with_builtin(none.clone(), url, None), none, "Bau ohne Token: leer");
        assert_eq!(with_builtin(none.clone(), url, Some("  ")), none, "leerer Token zählt nicht");
        let own = Creds { user: String::new(), pass: "meiner".into() };
        assert_eq!(with_builtin(own.clone(), url, Some("eingebaut")), own, "eigener Token geht vor");
        let login = Creds { user: "anna".into(), pass: String::new() };
        assert_eq!(with_builtin(login.clone(), url, Some("eingebaut")), login, "Benutzer eingetragen: nicht mischen");
    }

    #[test]
    fn the_builtin_token_stays_with_its_repo() {
        let none = Creds::default();
        let at = |url: &str| with_builtin(none.clone(), url, Some("eingebaut")).pass;
        let own = UPDATE_URL;
        assert_eq!(at(own), "eingebaut");
        if !own.contains("github.com") {
            // die Adresse von GitHub wird immer zu https
            assert_eq!(at(&own.replace("https://", "http://")), "", "nie unverschlüsselt");
        }
        assert_eq!(at(&own.replace("/releases", "")), "eingebaut", "dasselbe Repo, anders geschrieben");
        for other in ["https://git.example.com/team/tool/releases", &own.replace("Fileject/", "Anderes/"), &own.replace("://", "://boese.example@"), "murks", ""] {
            assert_eq!(at(other), "", "{other}");
        }
    }

    #[test]
    fn the_settings_give_url_login_and_release_type() {
        let pass = crate::update::protect("tok");
        let all = [("update/Url", "https://git.example.com/a/b/releases"), ("update/User", "anna"), ("update/Pass", pass.as_str()), ("update/Beta", "1")];
        if !UPDATE_EDITABLE {
            assert_eq!(Cfg::from(ini(&all)), Cfg { url: UPDATE_URL.into(), creds: Creds::default(), beta: true }, "feste Adresse, nie eine Anmeldung");
            return;
        }
        assert_eq!(Cfg::from(ini(&all)).url, all[0].1);
        let c = Cfg::from(ini(&[("update/User", ""), ("update/Pass", &pass), ("update/Beta", "1")]));
        assert_eq!(c, Cfg { url: UPDATE_URL.into(), creds: Creds { user: String::new(), pass: "tok".into() }, beta: true });
        assert_eq!(Cfg::from(ini(&[("update/Url", " ")])).url, UPDATE_URL, "leer heißt Standard");
    }
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod algos;
mod app;
mod assoc;
mod backup;
mod bookmarks;
mod charset;
mod clip;
mod commands;
mod compare;
mod data;
mod dav;
mod dialogs;
#[cfg(windows)]
mod dragout;
mod shortcut;
mod edition;
mod editor;
mod exists;
mod files;
mod filters;
mod ftp;
#[cfg(test)]
mod glftpd_live;
mod graph;
mod i18n;
mod ident;
mod icons;
mod iconui;
mod keys;
mod liveupdate;
mod logs;
mod marked;
mod net;
mod prefs;
mod relay;
mod proxy;
mod putty;
mod queuefiles;
mod remote;
mod schedule;
mod search;
mod seltrans;
mod sftp;
mod shellicon;
mod sites;
mod sshkeys;
mod sshview;
mod skip;
mod style;
mod tray;
mod tree;
mod update;
mod vault;
mod winpos;

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use frameject::window;

struct Shell {
    app: app::App,
    /// Testbilder: `--clicks`
    clicks: Clicks,
}

/// Schritte von `--clicks`: wohin, und welche Taste (None zeigt nur hin).
type Clicks = Vec<(egui::Pos2, Option<egui::PointerButton>)>;

/// Bilder je Schritt von `--clicks`, genug für Menüs, die erst im nächsten Bild aufgehen.
const CLICK_FRAMES: u64 = 20;

/// `--clicks=x,y;!x,y;~x,y`: nacheinander klicken, mit ! rechts, mit ~ nur hinzeigen. Unlesbares
/// fällt weg.
fn parse_clicks(s: &str) -> Clicks {
    s.split(';')
        .filter_map(|p| {
            let p = p.trim();
            let button = match p.chars().next()? {
                '~' => None,
                '!' => Some(egui::PointerButton::Secondary),
                _ => Some(egui::PointerButton::Primary),
            };
            let (x, y) = p.trim_start_matches(['~', '!']).split_once(',')?;
            Some((egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?), button))
        })
        .collect()
}

/// Was die Maus bei `--clicks` in diesem Bild tut.
fn click_events(clicks: &[(egui::Pos2, Option<egui::PointerButton>)], frame: u64) -> Vec<egui::Event> {
    let Some((pos, click)) = clicks.get((frame / CLICK_FRAMES) as usize).copied() else { return Vec::new() };
    let press = |pressed| click.map(|button| egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE }).into_iter().collect();
    match frame % CLICK_FRAMES {
        2 => vec![egui::Event::PointerMoved(pos)],
        5 => press(true),
        7 => press(false),
        _ => Vec::new(),
    }
}

/// Erstes Bild gezeichnet: eine Panik danach ist kein Startproblem mehr.
static DREW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl window::WindowApp for Shell {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.clicks.is_empty() {
            return;
        }
        // Die echte Maus darf das Testbild nicht stören
        input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } | egui::Event::PointerGone | egui::Event::MouseMoved(_)));
        input.events.extend(click_events(&self.clicks, self.app.frame));
    }

    /// Läuft vor jedem Bild und auch bei minimiertem oder verstecktem Fenster, sobald ein
    /// Worker weckt: so arbeitet die Warteschlange weiter, wenn niemand hinsieht.
    fn logic(&mut self, ctx: &egui::Context) {
        self.app.follow_system(ctx);
        self.app.poll();
        self.app.tray_tick();
        if self.app.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        DREW.store(true, Ordering::SeqCst);
        self.app.ui(ui);
        self.app.frame += 1;
        if let Some(s) = self.app.screenshot.as_mut() {
            ui.ctx().request_repaint();
            if s.done.load(Ordering::SeqCst) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !s.requested && self.app.frame >= 120.max((self.clicks.len() as u64 + 1) * CLICK_FRAMES) {
                s.requested = true;
                let path = s.path.clone();
                let done = s.done.clone();
                let ctx = ui.ctx().clone();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    save_png(&path, &img);
                    done.store(true, Ordering::SeqCst);
                    ctx.request_repaint();
                })));
            }
        }
    }

    fn on_exit(&mut self) {
        self.app.on_exit();
    }
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let (w, h) = (img.width(), img.height());
    let mut buf = Vec::with_capacity(w * h * 4);
    for p in img.pixels() {
        buf.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
    }
    if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
        let _ = rgba.save(path);
    }
}

/// Fenstersymbol (Titelleiste, Alt+Tab); in der EXE steckt dasselbe Bild als ICO (build.rs).
pub fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(include_bytes!("../assets/fileject.png"), image::ImageFormat::Png).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Release-Werkzeuge für LiveUpdate (make-release.ps1), ohne Fenster
    if let Some(code) = update::release_tool(&args) {
        std::process::exit(code);
    }
    let mut screenshot: Option<PathBuf> = None;
    let mut clicks = Vec::new();
    let mut url = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--screenshot" {
            screenshot = it.next().map(PathBuf::from);
        } else if let Some(c) = a.strip_prefix("--clicks=") {
            clicks = parse_clicks(c);
        } else if a == "--site-manager" {
            std::env::set_var("FILEJECT_OPEN", "sitemanager");
        } else if let Some(n) = a.strip_prefix("--prefs=") {
            std::env::set_var("FILEJECT_OPEN", format!("prefs:{n}"));
        } else if let Some(n) = a.strip_prefix("--site-tab=") {
            std::env::set_var("FILEJECT_OPEN", format!("sitetab:{n}"));
        } else if let Some(n) = a.strip_prefix("--dialog=") {
            std::env::set_var("FILEJECT_OPEN", n);
        } else if let Some(f) = a.strip_prefix("-runqueue=") {
            // Werkzeuge > Zeitplan: Warteschlange laden, abarbeiten, dann -oncomplete
            std::env::set_var("FILEJECT_RUNQUEUE", f.trim_matches('"'));
        } else if let Some(n) = a.strip_prefix("-oncomplete=") {
            std::env::set_var("FILEJECT_ONCOMPLETE", n);
        } else if let Some(s) = a.strip_prefix("-site=") {
            // Desktopverknüpfung: Seite aus dem Seitenmanager, Gruppen mit \ getrennt
            std::env::set_var("FILEJECT_SITE", s.trim_matches('"'));
        } else if a == "--quick-connect" {
            std::env::set_var("FILEJECT_OPEN", "quick");
        } else if a.contains("://") {
            url = Some(a.clone());
        }
    }
    let paths = data::Paths::detect(&args);
    let settings = data::Settings::load(&paths);
    let options = start_options(&settings.ini, screenshot.is_some());
    let interactive = screenshot.is_none();
    if interactive {
        clicks.clear();
    }
    // Gezeichnet wird auf der CPU (src/render), das Fenster kommt aus src/window.rs
    // Eine Panik vor dem ersten Bild (winit, accesskit, App::new) bekommt wie ein Fehler eine
    // Meldung, sonst verschwände die Exe ohne Konsole kommentarlos
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        window::run(options, move |ctx, hwnd| {
            let mut app = app::App::new(ctx, hwnd, paths, screenshot, url);
            // LiveUpdate: Reste wegräumen, fällige Prüfung (nicht beim Fensterbild für Tests)
            if interactive {
                app.update_on_start();
            }
            Box::new(Shell { app, clicks })
        })
    }));
    match run {
        Ok(Ok(())) => std::process::ExitCode::SUCCESS,
        Ok(Err(e)) => {
            startup_error(&e, interactive);
            std::process::ExitCode::FAILURE
        }
        Err(p) => {
            if !DREW.load(Ordering::SeqCst) {
                startup_error(&panic_text(p.as_ref()), interactive);
            }
            std::panic::resume_unwind(p)
        }
    }
}

/// Ohne Konsole sähe niemand die Fehlermeldung, also als Meldungsfenster.
fn startup_error(e: &str, interactive: bool) {
    eprintln!("Error: {e}");
    #[cfg(windows)]
    if interactive {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let text = format!("{}\n\n{e}", i18n::tr("Fileject could not start, the window could not be opened."));
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("Fileject").as_ptr(), MB_OK | MB_ICONERROR) };
    }
    #[cfg(not(windows))]
    let _ = interactive;
}

/// Fensteroptionen beim Start. Das Fensterbild für Tests hängt nicht von der gemerkten Lage ab.
fn start_options(ini: &data::Ini, screenshot: bool) -> window::WindowOptions {
    let (place, maximized) = if screenshot { (None, false) } else { winpos::load(ini) };
    window::WindowOptions {
        title: "Fileject".into(),
        size: winpos::SIZE,
        min_size: [640.0, 480.0],
        place,
        maximized,
        text_size: ini.get_num("main", "TextSize", frameject::view::STANDARD_SIZE),
        icon: window_icon(),
        screenshot_mode: screenshot,
        dark: Some(style::load_choice(ini).palette().dark),
        ..Default::default()
    }
}

/// Text einer Panik (String oder &str), sonst leer.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload.downcast_ref::<String>().cloned().or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn frameject_is_untouched() {
        frameject::copy::check(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/frameject")).unwrap();
    }


    #[test]
    fn clicks_are_parsed_and_played_in_order() {
        let c = parse_clicks("10,20; ~30,40;quatsch;5;!7,8");
        assert_eq!(c, [(pos2(10.0, 20.0), Some(egui::PointerButton::Primary)), (pos2(30.0, 40.0), None), (pos2(7.0, 8.0), Some(egui::PointerButton::Secondary))]);
        let all: Vec<egui::Event> = (0..100).flat_map(|f| click_events(&c, f)).collect();
        assert_eq!(all.len(), 7, "zeigen, drücken, loslassen, zeigen, rechts klicken");
        assert_eq!(all[3], egui::Event::PointerMoved(pos2(30.0, 40.0)));
    }

    #[test]
    fn panic_text_reads_string_and_str() {
        assert_eq!(panic_text(&String::from("kein Fenster")), "kein Fenster");
        assert_eq!(panic_text(&"OleInitialize"), "OleInitialize");
        assert_eq!(panic_text(&42u8), "");
    }

    #[test]
    fn start_options_follow_saved_window() {
        let ini = data::Ini::parse("[main]\r\nLook=nord\r\nTextSize=125\r\n[window]\r\nPlace=50:60:1000:700:96\r\nState=2\r\n");
        let o = start_options(&ini, false);
        assert_eq!((o.place.map(|p| p.to_string()).as_deref(), o.maximized, o.text_size, o.dark), (Some("50:60:1000:700:96"), true, 125, Some(true)));
        assert!(o.icon.is_some(), "Programmsymbol");
        let shot = start_options(&ini, true);
        assert_eq!((shot.place, shot.maximized, shot.screenshot_mode), (None, false, true));
    }

    /// Neue Pakete brauchen ihren Lizenztext: `python tools/licenses.py`.
    #[test]
    fn licenses_match_the_packages() {
        use sha2::{Digest, Sha256};
        let lock = include_str!("../Cargo.lock").replace("\r\n", "\n");
        let value = |line: &str| line.split('"').nth(1).unwrap_or_default().to_string();
        let mut list = String::new();
        for block in lock.split("[[package]]").skip(1) {
            let mut lines = block.trim_start().lines();
            let (name, version) = (value(lines.next().unwrap()), value(lines.next().unwrap()));
            if name != "fileject" && name != "frameject" {
                list += &format!("{name} {version}\n");
            }
        }
        assert_eq!(include_str!("../tools/licenses.stamp").trim(), hex::encode(Sha256::digest(list)), "tools/licenses.py aufrufen");
    }
}

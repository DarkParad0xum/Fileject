//! Infobereich (Einstellungen > Optionen > "In den Infobereich minimieren", F9).
//!
//! Ein eigener Thread hält ein unsichtbares Fenster für die Klicks aufs Symbol. Das
//! Hauptfenster wird versteckt statt minimiert: die Fensterschleife (`window.rs`) ruft
//! `logic()` und `ui()` in beiden Fällen auf, die Warteschlange läuft also weiter.

/// Tooltip am Symbol: mit "Erweiterter Tooltip" der Titelleistentext (Fortschritt), sonst
/// nur der Programmname. Windows nimmt höchstens 127 UTF-16-Zeichen.
pub fn tip(extended: bool, caption: &str) -> Vec<u16> {
    let text = if extended && !caption.is_empty() { caption } else { "Fileject" };
    let mut out = Vec::new();
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let enc = c.encode_utf16(&mut buf);
        if out.len() + enc.len() > 127 {
            break;
        }
        out.extend_from_slice(enc);
    }
    out
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static WND: AtomicIsize = AtomicIsize::new(0);
    static ICON: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static AUTO: AtomicBool = AtomicBool::new(false);
    static SHOWN: AtomicBool = AtomicBool::new(false);
    static QUIT: AtomicBool = AtomicBool::new(false);
    static TIP: Mutex<Vec<u16>> = Mutex::new(Vec::new());
    static CTX: OnceLock<egui::Context> = OnceLock::new();

    const WM_TRAY: u32 = WM_APP + 1;
    const WM_HIDE: u32 = WM_APP + 2;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn main_hwnd() -> HWND {
        MAIN.load(Ordering::SeqCst) as HWND
    }

    pub fn start(main: isize, ctx: egui::Context) {
        if main == 0 || MAIN.swap(main, Ordering::SeqCst) != 0 {
            return;
        }
        let _ = CTX.set(ctx);
        *TIP.lock().unwrap() = super::tip(false, "");
        std::thread::Builder::new().name("tray".into()).spawn(|| unsafe { run() }).ok();
    }

    pub fn set_auto(on: bool) {
        AUTO.store(on, Ordering::SeqCst);
    }

    /// Hauptfenster als Besitzer für Windows-Dialoge (0, solange unbekannt).
    pub fn main_window() -> isize {
        MAIN.load(Ordering::SeqCst)
    }

    pub fn shown() -> bool {
        SHOWN.load(Ordering::SeqCst)
    }

    pub fn set_tip(t: Vec<u16>) {
        let mut cur = TIP.lock().unwrap();
        if *cur != t {
            *cur = t;
            drop(cur);
            if shown() {
                unsafe { notify(NIM_MODIFY) };
            }
        }
    }

    /// Sofort in den Infobereich (F9). `false`, wenn der Tray nicht läuft.
    pub fn hide() -> bool {
        let w = WND.load(Ordering::SeqCst);
        w != 0 && unsafe { PostMessageW(w as HWND, WM_HIDE, 0, 0) } != 0
    }

    /// Wurde im Menü am Symbol "Beenden" gewählt?
    pub fn take_quit() -> bool {
        QUIT.swap(false, Ordering::SeqCst)
    }

    /// Beim Beenden: Symbol entfernen, sonst bleibt es bis zum nächsten Darüberfahren stehen.
    pub fn remove() {
        if SHOWN.swap(false, Ordering::SeqCst) {
            unsafe { notify(NIM_DELETE) };
        }
    }

    unsafe fn icon() -> HICON {
        let have = ICON.load(Ordering::SeqCst);
        if have != 0 {
            return have as HICON;
        }
        // Programmsymbol aus der Exe (build.rs bettet es als Ressource 1 ein)
        let (cx, cy) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let mut h = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR);
        if h.is_null() {
            h = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        ICON.store(h as isize, Ordering::SeqCst);
        h as HICON
    }

    unsafe fn notify(op: u32) {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = WND.load(Ordering::SeqCst) as HWND;
        d.uID = 1;
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = icon();
        let tip = TIP.lock().unwrap();
        let n = tip.len().min(d.szTip.len() - 1);
        d.szTip[..n].copy_from_slice(&tip[..n]);
        Shell_NotifyIconW(op, &d);
    }

    unsafe fn hide_now() {
        if !SHOWN.swap(true, Ordering::SeqCst) {
            notify(NIM_ADD);
        }
        ShowWindowAsync(main_hwnd(), SW_HIDE);
    }

    unsafe fn restore() {
        let main = main_hwnd();
        ShowWindowAsync(main, if IsIconic(main) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(main);
        if SHOWN.swap(false, Ordering::SeqCst) {
            notify(NIM_DELETE);
        }
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }

    unsafe fn menu(h: HWND) {
        let m = CreatePopupMenu();
        let restore_t = wide(&crate::i18n::tr("Restore"));
        let exit_t = wide(&crate::i18n::tr("E&xit"));
        AppendMenuW(m, MF_STRING, 1, restore_t.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(m, MF_STRING, 2, exit_t.as_ptr());
        SetMenuDefaultItem(m, 1, 0);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // sonst schließt das Menü nicht, wenn man daneben klickt
        SetForegroundWindow(h);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, h, std::ptr::null());
        PostMessageW(h, WM_NULL, 0, 0);
        DestroyMenu(m);
        match cmd {
            1 => restore(),
            2 => {
                QUIT.store(true, Ordering::SeqCst);
                restore();
            }
            _ => {}
        }
    }

    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_TIMER => {
                // "In den Infobereich minimieren": minimiertes Fenster verstecken
                let main = main_hwnd();
                if AUTO.load(Ordering::SeqCst) && !shown() && IsIconic(main) != 0 && IsWindowVisible(main) != 0 {
                    hide_now();
                }
                0
            }
            WM_HIDE => {
                hide_now();
                0
            }
            WM_TRAY => {
                match (lp as u32) & 0xFFFF {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(),
                    WM_RBUTTONUP => menu(h),
                    _ => {}
                }
                0
            }
            // Explorer neu gestartet: Symbol wieder eintragen
            m if m != 0 && m == TASKBAR_CREATED.load(Ordering::SeqCst) => {
                if shown() {
                    notify(NIM_ADD);
                }
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }

    unsafe fn run() {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("FilejectTray");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null());
        if h.is_null() {
            return;
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::SeqCst);
        WND.store(h as isize, Ordering::SeqCst);
        SetTimer(h, 1, 250, None);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(windows)]
pub use imp::{hide, main_window, remove, set_auto, set_tip, shown, start, take_quit};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tip_shows_caption_only_when_extended() {
        assert_eq!(String::from_utf16_lossy(&tip(false, "Fileject 45% datei.iso")), "Fileject");
        assert_eq!(String::from_utf16_lossy(&tip(true, "Fileject 45% datei.iso")), "Fileject 45% datei.iso");
        assert_eq!(String::from_utf16_lossy(&tip(true, "")), "Fileject");
    }

    #[test]
    fn tip_is_cut_to_127_units_without_splitting_pairs() {
        let long = "a".repeat(126) + "\u{1F600}" + "bbb";
        let t = tip(true, &long);
        assert!(t.len() <= 127);
        assert_eq!(String::from_utf16(&t).unwrap(), "a".repeat(126));
        assert_eq!(tip(true, &"x".repeat(300)).len(), 127);
    }
}

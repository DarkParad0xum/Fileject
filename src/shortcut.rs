//! Desktopverknüpfung zu einer Seite aus dem Seitenmanager (wie in WinSCP): eine `.lnk`, die
//! Fileject mit `-site="Gruppe\Name"` startet, Fileject verbindet dann sofort. Die Verknüpfung trägt
//! nur den Seitenpfad, Zugangsdaten bleiben in der Seitendatei.

use std::path::{Path, PathBuf};

/// Dateiname ohne Zeichen, die Windows in Namen nicht erlaubt.
pub fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() { "Fileject".into() } else { s }
}

/// Freier Pfad `<dir>\<name>.lnk`, sonst `<name> (2).lnk` usw.: eine vorhandene Verknüpfung
/// gleichen Namens (andere Seite, eigene Datei) wird nie überschrieben.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let mut p = dir.join(format!("{name}.lnk"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{name} ({n}).lnk"));
        n += 1;
    }
    p
}

/// Startargumente für eine Seite.
pub fn args_for(link: &str) -> String {
    format!("-site=\"{link}\"")
}

/// Legt die Verknüpfung `lnk` auf `exe` mit `args` an, Icon und Arbeitsordner von der exe.
pub fn create(lnk: &Path, exe: &Path, args: &str, desc: &str) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let dir = exe.parent().unwrap_or(exe);
    unsafe {
        // Der UI-Thread hat COM schon (OLE für Drag-and-Drop), dann kommt S_FALSE oder ein
        // anderes Modell zurück: beides egal, nur ein eigenes Init wird wieder abgebaut.
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from(args))?;
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            link.SetDescription(&HSTRING::from(desc))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        r.map_err(|e| e.message())
    }
}

/// Desktop des Benutzers, auch wenn er umgeleitet ist (OneDrive, Ordnerumleitung).
pub fn desktop() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fileject-shortcut-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_lose_characters_windows_forbids() {
        assert_eq!(file_name("Kunden: Web/Server?"), "Kunden_ Web_Server_");
        assert_eq!(file_name("a<b>c\"d|e*f\\g"), "a_b_c_d_e_f_g");
        assert_eq!(file_name("Server. "), "Server", "Punkt und Leerzeichen am Ende mag der Explorer nicht");
        assert_eq!(file_name("  "), "Fileject");
    }

    #[test]
    fn an_existing_shortcut_is_never_overwritten() {
        let d = dir("free");
        assert_eq!(free_path(&d, "Web"), d.join("Web.lnk"));
        std::fs::write(d.join("Web.lnk"), b"x").unwrap();
        assert_eq!(free_path(&d, "Web"), d.join("Web (2).lnk"));
        std::fs::write(d.join("Web (2).lnk"), b"x").unwrap();
        assert_eq!(free_path(&d, "Web"), d.join("Web (3).lnk"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_site_goes_into_the_arguments() {
        assert_eq!(args_for("Kunden\\Web Server"), "-site=\"Kunden\\Web Server\"");
    }

    #[test]
    fn a_shortcut_points_at_the_exe_with_the_site() {
        use windows::core::Interface;
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let d = dir("lnk");
        let exe = std::env::current_exe().unwrap();
        let lnk = d.join("Web.lnk");
        // COM steht schon, wie auf dem UI-Thread der App: create() baut dann nur sein eigenes
        // Init ab und nicht COM im ganzen Prozess (gleichzeitige Shell-Aufrufe anderer Tests).
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        create(&lnk, &exe, &args_for("Kunden\\Web"), "Fileject: Kunden - Web").unwrap();
        assert!(lnk.is_file());
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let wide: Vec<u16> = lnk.as_os_str().encode_wide_z();
            link.cast::<IPersistFile>().unwrap().Load(windows::core::PCWSTR(wide.as_ptr()), STGM_READ).unwrap();
            let mut buf = [0u16; 1024];
            link.GetArguments(&mut buf).unwrap();
            assert_eq!(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap()]), "-site=\"Kunden\\Web\"");
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).unwrap();
            let path = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap()]);
            assert_eq!(PathBuf::from(path), exe);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_desktop_exists() {
        assert!(desktop().is_some_and(|d| d.is_dir()));
    }

    trait WideZ {
        fn encode_wide_z(&self) -> Vec<u16>;
    }
    impl WideZ for std::ffi::OsStr {
        fn encode_wide_z(&self) -> Vec<u16> {
            use std::os::windows::ffi::OsStrExt;
            self.encode_wide().chain(Some(0)).collect()
        }
    }
}

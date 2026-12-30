//! Windows-Dateisymbole (Einstellungen > Dateibrowser > "Allgemeine Shell-Symbole"): das kleine
//! Symbol, das auch der Explorer zeigt, als RGBA-Bild.

/// Kleines Shell-Symbol als (Breite, Höhe, RGBA). `real`: das Symbol der Datei selbst (z.B.
/// eine EXE), sonst das allgemeine des Dateityps; `name` ist dann nur für die Endung da.
#[cfg(windows)]
pub fn icon_rgba(name: &str, is_dir: bool, real: bool) -> Option<(usize, usize, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let attrs = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let flags = SHGFI_ICON | SHGFI_SMALLICON | if real { 0 } else { SHGFI_USEFILEATTRIBUTES };
    // SAFETY: Win32-Aufrufe mit gültigen, lokal gehaltenen Puffern; alle Handles werden freigegeben.
    unsafe {
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        if SHGetFileInfoW(wide.as_ptr(), attrs, &mut sfi, std::mem::size_of::<SHFILEINFOW>() as u32, flags) == 0 || sfi.hIcon.is_null() {
            return None;
        }
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(sfi.hIcon, &mut ii) == 0 {
            DestroyIcon(sfi.hIcon);
            return None;
        }
        let read = |bmp: HBITMAP| -> Option<(usize, usize, Vec<u8>)> {
            if bmp.is_null() {
                return None;
            }
            let mut bm: BITMAP = std::mem::zeroed();
            if GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 {
                return None;
            }
            let (w, h) = (bm.bmWidth as usize, bm.bmHeight.unsigned_abs() as usize);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut buf = vec![0u8; w * h * 4];
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let n = GetDIBits(dc, bmp, 0, h as u32, buf.as_mut_ptr() as *mut _, &mut info, DIB_RGB_COLORS);
            DeleteDC(dc);
            (n != 0).then_some((w, h, buf))
        };
        let color = read(ii.hbmColor);
        let mask = read(ii.hbmMask);
        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor);
        }
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask);
        }
        DestroyIcon(sfi.hIcon);
        let (w, h, bgra) = color?;
        let has_alpha = bgra.chunks(4).any(|p| p[3] != 0);
        let mut rgba = Vec::with_capacity(bgra.len());
        for (k, p) in bgra.chunks(4).enumerate() {
            // Ohne Alphakanal: Maske weiß = durchsichtig
            let a = if has_alpha { p[3] } else { mask.as_ref().map(|m| if m.2[k * 4] == 0 { 255 } else { 0 }).unwrap_or(255) };
            rgba.extend_from_slice(&[p[2], p[1], p[0], a]);
        }
        Some((w, h, rgba))
    }
}

#[cfg(not(windows))]
pub fn icon_rgba(_name: &str, _is_dir: bool, _real: bool) -> Option<(usize, usize, Vec<u8>)> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn visible(img: &(usize, usize, Vec<u8>)) -> usize {
        img.2.chunks(4).filter(|p| p[3] > 0).count()
    }

    #[test]
    fn text_file_and_folder_have_icons() {
        // SHGetFileInfo braucht COM; der UI-Thread der App hat es dauerhaft (OLE), der
        // Test-Thread nicht. Ohne Init konnte ein gleichzeitiger Test, der COM abbaut, die
        // Shell-DLLs freigeben und dieser Aufruf ins Leere greifen (Zugriffsverletzung).
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        for (n, dir) in [("liesmich.txt", false), ("Ordner", true)] {
            let img = icon_rgba(n, dir, false).unwrap_or_else(|| panic!("kein Symbol für {n}"));
            assert_eq!((img.0, img.1), (16, 16), "{n}");
            assert_eq!(img.2.len(), 16 * 16 * 4);
            assert!(visible(&img) > 40, "{n}: zu wenig sichtbare Pixel");
        }
    }
}

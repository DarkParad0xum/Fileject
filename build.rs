// Bettet Programmsymbol und Versionsangaben in die Windows-.exe ein.
// Das Symbol erzeugt assets/make_icon.py (python -I assets/make_icon.py assets).
/// Tag, Monat, Jahr zu Tagen seit 1970 (Verfahren von Howard Hinnant, ohne Zusatz-Crate).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

fn main() {
    println!("cargo:rerun-if-changed=assets/fileject.ico");
    // Baudatum für Hilfe > Über; neu, sobald sich am Quelltext etwas ändert
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (y, m, d) = civil((secs / 86_400) as i64);
    println!("cargo:rustc-env=FILEJECT_BUILD_DATE={d:02}.{m:02}.{y}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/fileject.ico");
        res.set("FileDescription", "Fileject");
        res.set("ProductName", "Fileject");
        res.set("OriginalFilename", "Fileject.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Programmsymbol nicht eingebettet: {e}");
        }
    }
}

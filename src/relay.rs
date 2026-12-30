//! Site-to-Site indirekt (protokollunabhängig): vom Quellserver in einen Zwischenordner
//! laden und von dort zum Zielserver hoch. Nötig, wenn ein Server kein FXP kann (SFTP)
//! oder die Seite es so eingestellt hat (Seite > Übertragung > Site-to-Site-Methode).

use std::collections::HashMap;
use std::path::PathBuf;

/// Indirekt, wenn eine der Seiten es will (Methode "1") oder eine Seite SFTP ist.
pub fn use_indirect(src_method: Option<&str>, dst_method: Option<&str>, src_sftp: bool, dst_sftp: bool) -> bool {
    src_sftp || dst_sftp || [src_method, dst_method].iter().any(|m| m.map(str::trim) == Some("1"))
}

#[derive(Debug, PartialEq)]
pub enum Next {
    /// Kein indirekter Auftrag, normal weiter.
    NotRelay,
    /// Download fertig: jetzt die Zwischendatei hochladen.
    Upload(PathBuf),
    /// Fertig oder gescheitert: Zwischendatei löschen, Auftrag normal abschließen.
    Finish(PathBuf),
}

#[derive(Default)]
pub struct Relays {
    /// Auftragsnummer -> (Zwischendatei, Upload läuft schon)
    jobs: HashMap<u64, (PathBuf, bool)>,
}

impl Relays {
    pub fn start(&mut self, id: u64, tmp: PathBuf) {
        self.jobs.insert(id, (tmp, false));
    }

    /// Lädt der Auftrag schon zum Zielserver hoch?
    pub fn uploading(&self, id: u64) -> bool {
        self.jobs.get(&id).is_some_and(|(_, up)| *up)
    }

    /// Ein Auftrag meldet sich fertig.
    pub fn on_done(&mut self, id: u64, ok: bool) -> Next {
        match self.jobs.get_mut(&id) {
            None => Next::NotRelay,
            Some((tmp, uploading)) if ok && !*uploading => {
                *uploading = true;
                Next::Upload(tmp.clone())
            }
            Some(_) => Next::Finish(self.jobs.remove(&id).map(|(t, _)| t).unwrap_or_default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indirect_when_wanted_or_no_fxp_possible() {
        assert!(!use_indirect(None, None, false, false), "zwei FTP-Server: FXP");
        assert!(!use_indirect(Some("0"), None, false, false));
        assert!(use_indirect(Some("1"), None, false, false), "Quelle will indirekt");
        assert!(use_indirect(None, Some("1"), false, false), "Ziel will indirekt");
        assert!(use_indirect(None, None, true, false), "SFTP kann kein FXP");
        assert!(use_indirect(None, None, false, true));
    }

    #[test]
    fn download_then_upload_then_cleanup() {
        let mut r = Relays::default();
        let tmp = PathBuf::from("relay/7_a.bin");
        r.start(7, tmp.clone());
        assert_eq!(r.on_done(7, true), Next::Upload(tmp.clone()), "nach dem Download hoch");
        assert_eq!(r.on_done(7, true), Next::Finish(tmp.clone()), "nach dem Upload aufräumen");
        assert_eq!(r.on_done(7, true), Next::NotRelay, "danach vergessen");
        assert_eq!(r.on_done(8, true), Next::NotRelay, "fremder Auftrag");
    }

    #[test]
    fn failed_download_cleans_up_without_upload() {
        let mut r = Relays::default();
        let tmp = PathBuf::from("relay/9_b.bin");
        r.start(9, tmp.clone());
        assert_eq!(r.on_done(9, false), Next::Finish(tmp));
        assert_eq!(r.on_done(9, true), Next::NotRelay);
    }
}

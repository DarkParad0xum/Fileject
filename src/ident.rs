//! Ident-Dienst (RFC 1413) für Server, die beim Login zurückfragen, wer verbindet
//! (Einstellungen > Verbindung > Ident, Seite > Verbindung > Ident-Benutzer).

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Antwort auf eine Anfrage "<Port beim Server>, <Port bei uns>".
pub fn answer(query: &str, user: &str, system: &str) -> String {
    let ports: Vec<Option<u16>> = query.trim().split(',').map(|p| p.trim().parse().ok()).collect();
    match ports.as_slice() {
        [Some(a), Some(b)] if *a > 0 && *b > 0 => format!("{a}, {b} : USERID : {system} : {user}\r\n"),
        _ => "0, 0 : ERROR : INVALID-PORT\r\n".into(),
    }
}

/// Läuft im Hintergrund, bis der Wert fallen gelassen wird.
pub struct Identd {
    who: Arc<Mutex<(String, String)>>,
    stop: Arc<AtomicBool>,
    port: u16,
}

impl Identd {
    /// An `ip` und `port` lauschen (0.0.0.0 für Server von außen; 0 als Port: frei wählen).
    pub fn start(ip: std::net::IpAddr, port: u16, user: &str, system: &str) -> io::Result<Identd> {
        let l = TcpListener::bind((ip, port))?;
        l.set_nonblocking(true)?;
        let port = l.local_addr()?.port();
        let who = Arc::new(Mutex::new((user.to_string(), system.to_string())));
        let stop = Arc::new(AtomicBool::new(false));
        let (w, st) = (who.clone(), stop.clone());
        std::thread::spawn(move || {
            while !st.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((s, _)) => {
                        let w = w.clone();
                        std::thread::spawn(move || {
                            let _ = serve(s, &w);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        });
        Ok(Identd { who, stop, port })
    }

    pub fn set_user(&self, user: &str, system: &str) {
        *self.who.lock().unwrap() = (user.to_string(), system.to_string());
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Identd {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(s: TcpStream, who: &Mutex<(String, String)>) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = String::new();
    BufReader::new(s.try_clone()?).read_line(&mut line)?;
    let (user, system) = who.lock().unwrap().clone();
    (&s).write_all(answer(&line, &user, &system).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn answers_like_rfc_1413() {
        assert_eq!(answer("6191, 23", "anna", "UNIX"), "6191, 23 : USERID : UNIX : anna\r\n");
        assert_eq!(answer(" 6191 ,23 \r\n", "anna", "WIN32"), "6191, 23 : USERID : WIN32 : anna\r\n");
        assert_eq!(answer("hallo", "anna", "UNIX"), "0, 0 : ERROR : INVALID-PORT\r\n");
        assert_eq!(answer("70000, 23", "anna", "UNIX"), "0, 0 : ERROR : INVALID-PORT\r\n");
    }

    #[test]
    fn service_answers_and_stops() {
        // Nur lokal, damit der Test keine Firewall-Abfrage auslöst
        let d = Identd::start(std::net::Ipv4Addr::LOCALHOST.into(), 0, "anna", "UNIX").unwrap();
        let ask = |port: u16| -> String {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"6191, 23\r\n").unwrap();
            let mut line = String::new();
            BufReader::new(s).read_line(&mut line).unwrap();
            line
        };
        assert_eq!(ask(d.port()), "6191, 23 : USERID : UNIX : anna\r\n");
        d.set_user("bert", "UNIX");
        assert_eq!(ask(d.port()), "6191, 23 : USERID : UNIX : bert\r\n");
        let port = d.port();
        drop(d);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err(), "nach dem Beenden kein Dienst mehr");
    }
}

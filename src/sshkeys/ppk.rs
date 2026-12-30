//! PuTTY-Schlüsseldateien (Format 3): schreiben wie PuTTYgen, lesen nur die Kopfzeilen für die Tabelle.

use russh::keys::ssh_key::PrivateKey;

/// Kopfzeilen einer `.ppk`
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PpkHeader {
    pub algorithm: String,
    pub encrypted: bool,
    pub comment: String,
}

/// Argon2-Durchläufe für verschlüsselte .ppk; PuTTYgen misst sie auf etwa 100 ms ein.
const PPK_PASSES: u32 = 21;

fn put_str(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

/// Privater Teil, wie PuTTY ihn ablegt.
fn ppk_private_blob(key: &PrivateKey) -> Result<Vec<u8>, String> {
    use russh::keys::ssh_key::{private::KeypairData, Mpint};
    let mut b = Vec::new();
    match key.key_data() {
        KeypairData::Ed25519(k) => {
            // PuTTY: Zahl little-endian ohne führende Nullen, also ohne Nullbytes am Ende
            let seed = k.private.to_bytes();
            let n = seed.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            put_str(&mut b, &seed[..n]);
        }
        KeypairData::Ecdsa(k) => {
            let m = Mpint::from_positive_bytes(k.private_key_bytes());
            put_str(&mut b, m.as_bytes());
        }
        KeypairData::Rsa(k) => {
            let r = k.private();
            for m in [r.d(), r.p(), r.q(), r.iqmp()] {
                put_str(&mut b, m.as_bytes());
            }
        }
        _ => return Err(format!("PuTTY: {}", key.algorithm().as_str())),
    }
    Ok(b)
}

fn base64_lines(b: &[u8]) -> (usize, String) {
    use russh::keys::ssh_key::encoding::base64::{Base64, Encoding};
    let s = Base64::encode_string(b);
    let lines: Vec<&str> = s.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    (lines.len(), lines.iter().map(|l| format!("{l}
")).collect())
}

/// Schlüssel als PuTTY-Datei (PPK v3, wie PuTTYgen); mit Passphrase Argon2id und AES-256-CBC.
pub fn to_ppk(key: &PrivateKey, passphrase: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    rand::fill(&mut salt);
    to_ppk_with(key, passphrase, &salt)
}

fn to_ppk_with(key: &PrivateKey, passphrase: &str, salt: &[u8]) -> Result<String, String> {
    let alg = key.algorithm().as_str().to_string();
    let public = key.public_key().to_bytes().map_err(|e| e.to_string())?;
    let mut private = ppk_private_blob(key)?;
    let comment = key.comment().to_string();
    let encryption = if passphrase.is_empty() { "none" } else { "aes256-cbc" };
    let mut mac_key = Vec::new();
    let mut kdf = String::new();
    let mut aes = None;
    if !passphrase.is_empty() {
        // auf volle AES-Blöcke auffüllen, PuTTY nimmt dafür Zufall
        let pad = (16 - private.len() % 16) % 16;
        let mut fill = vec![0u8; pad];
        rand::fill(&mut fill[..]);
        private.extend_from_slice(&fill);
        let params = argon2::Params::new(8192, PPK_PASSES, 1, Some(80)).map_err(|e| e.to_string())?;
        let mut okm = [0u8; 80];
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
            .hash_password_into(passphrase.as_bytes(), salt, &mut okm)
            .map_err(|e| e.to_string())?;
        mac_key = okm[48..80].to_vec();
        aes = Some(okm);
        kdf = format!("Key-Derivation: Argon2id
Argon2-Memory: 8192
Argon2-Passes: {PPK_PASSES}
Argon2-Parallelism: 1
Argon2-Salt: {}
", hex::encode(salt));
    }
    let mut mac_data = Vec::new();
    for part in [alg.as_bytes(), encryption.as_bytes(), comment.as_bytes(), &public, &private] {
        put_str(&mut mac_data, part);
    }
    let mac = ring::hmac::sign(&ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &mac_key), &mac_data);
    if let Some(okm) = aes {
        russh::keys::ssh_key::Cipher::Aes256Cbc.encrypt(&okm[..32], &okm[32..48], &mut private).map_err(|e| e.to_string())?;
    }
    let (pub_n, pub_lines) = base64_lines(&public);
    let (priv_n, priv_lines) = base64_lines(&private);
    Ok(format!(
        "PuTTY-User-Key-File-3: {alg}
Encryption: {encryption}
Comment: {comment}
Public-Lines: {pub_n}
{pub_lines}{kdf}Private-Lines: {priv_n}
{priv_lines}Private-MAC: {}
",
        hex::encode(mac.as_ref())
    ))
}

/// Neben einer OpenSSH-Schlüsseldatei die gleichnamige .ppk für PuTTY anlegen (wie WinSCP).
/// Ok(None): nichts zu tun, weil schon .ppk oder schon eine daneben liegt.
pub fn convert_for_putty(key_file: &str, passphrase: &str) -> Result<Option<std::path::PathBuf>, String> {
    if key_file.trim().is_empty() || crate::putty::is_ppk(key_file) || crate::putty::putty_key(key_file).is_some() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(key_file).map_err(|e| e.to_string())?;
    let encrypted = PrivateKey::from_openssh(&text).map(|k| k.is_encrypted()).unwrap_or_else(|_| text.contains("ENCRYPTED"));
    if encrypted && passphrase.is_empty() {
        return Err(crate::i18n::tr("The key is protected by a passphrase; enter it on the SFTP tab."));
    }
    let key = russh::keys::decode_secret_key(&text, encrypted.then_some(passphrase)).map_err(|e| e.to_string())?;
    let ppk = to_ppk(&key, if encrypted { passphrase } else { "" })?;
    let target = std::path::Path::new(key_file).with_extension("ppk");
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| e.to_string())?;
    f.write_all(ppk.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(target))
}

/// Typ für die Tabelle aus dem Algorithmusnamen der Datei
fn label(algo: &str) -> String {
    match algo {
        "ssh-ed25519" => "ED25519".into(),
        "ssh-rsa" => "RSA".into(),
        "ecdsa-sha2-nistp256" => "ECDSA 256".into(),
        "ecdsa-sha2-nistp384" => "ECDSA 384".into(),
        "ecdsa-sha2-nistp521" => "ECDSA 521".into(),
        other => other.to_uppercase(),
    }
}

/// Nur die Kopfzeilen: Version 2 oder 3, Algorithmus, Verschlüsselung, Kommentar
pub fn ppk_header(text: &str) -> Option<PpkHeader> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().map(|l| l.trim_end_matches('\r'));
    let (head, algo) = lines.next()?.split_once(": ")?;
    if head != "PuTTY-User-Key-File-2" && head != "PuTTY-User-Key-File-3" {
        return None;
    }
    let (mut encrypted, mut comment) = (false, String::new());
    for l in lines.take(4) {
        match l.split_once(": ") {
            Some(("Encryption", v)) => encrypted = v != "none",
            Some(("Comment", v)) => comment = v.to_string(),
            _ => {}
        }
    }
    Some(PpkHeader { algorithm: label(algo), encrypted, comment })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sshkeys::openssh::{encode, generate, KeyType};

    fn fixture(name: &str) -> String {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/ssh-key").join(name);
        std::fs::read_to_string(p).unwrap().replace("
", "
")
    }

    #[test]
    fn ppk_matches_puttygen_byte_for_byte() {
        for name in ["id_ed25519", "id_ecdsa_p256", "id_rsa_3072"] {
            let key = PrivateKey::from_openssh(fixture(name)).unwrap();
            assert_eq!(to_ppk(&key, "").unwrap(), fixture(&format!("{name}.ppk")), "{name}");
        }
    }

    fn seed_of(key: &PrivateKey) -> [u8; 32] {
        match key.key_data() {
            russh::keys::ssh_key::private::KeypairData::Ed25519(k) => k.private.to_bytes(),
            _ => unreachable!(),
        }
    }

    /// Privater ed25519-Teil einer unverschlüsselten .ppk, gelesen wie PuTTY (get_mp_le):
    /// Zahl little-endian, fehlende hohe Bytes am Ende sind Nullen.
    fn putty_seed(ppk: &str) -> [u8; 32] {
        use russh::keys::ssh_key::encoding::base64::{Base64, Encoding};
        let mut it = ppk.lines();
        let n: usize = it.by_ref().find_map(|l| l.strip_prefix("Private-Lines: ")).unwrap().parse().unwrap();
        let blob = Base64::decode_vec(&it.take(n).collect::<String>()).unwrap();
        let len = u32::from_be_bytes(blob[..4].try_into().unwrap()) as usize;
        let mut seed = [0u8; 32];
        seed[..len].copy_from_slice(&blob[4..4 + len]);
        seed
    }

    #[test]
    fn every_random_ed25519_key_survives_as_putty_reads_it() {
        // Endet der Schlüssel auf 00 (etwa jeder 256.), schreibt PuTTY nur 31 Bytes. ssh-key
        // füllt beim Lesen dann vorn statt hinten auf und liest einen anderen Schlüssel; das
        // darf nicht durchrutschen. Maßgeblich ist, wie PuTTY liest.
        use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
        let mut seeds: Vec<[u8; 32]> = Vec::new();
        let mut a = [0x5au8; 32];
        a[31] = 0;
        a[30] = 0;
        seeds.push(a);
        let mut b = [0xc9u8; 32];
        b[31] = 0;
        seeds.push(b);
        seeds.push([0xffu8; 32]);
        for seed in seeds {
            let key = PrivateKey::new(KeypairData::Ed25519(Ed25519Keypair::from_seed(&seed)), "c").unwrap();
            let ppk = to_ppk(&key, "").unwrap();
            assert_eq!(putty_seed(&ppk), seed, "{:02x?}", &seed[28..]);
        }
        for i in 0..300 {
            let key = generate(KeyType::Ed25519, "c").unwrap();
            assert_eq!(putty_seed(&to_ppk(&key, "").unwrap()), seed_of(&key), "Zufallsschlüssel {i}");
        }
    }

    #[test]
    fn encrypted_ppk_opens_only_with_its_passphrase() {
        let key = PrivateKey::from_openssh(fixture("id_ed25519")).unwrap();
        let ppk = to_ppk(&key, "geheim").unwrap();
        assert!(ppk.contains("Encryption: aes256-cbc
") && ppk.contains("Key-Derivation: Argon2id
"));
        let back = PrivateKey::from_ppk(&ppk, Some("geheim".into())).unwrap();
        assert_eq!(back.key_data(), key.key_data());
        assert_eq!(back.comment(), key.comment());
        assert!(PrivateKey::from_ppk(&ppk, Some("falsch".into())).is_err());
    }

    #[test]
    fn conversion_writes_ppk_beside_the_key_once() {
        let dir = std::env::temp_dir().join(format!("fileject-ppk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("server");
        std::fs::write(&key, fixture("id_ed25519")).unwrap();
        let k = key.to_string_lossy();
        let made = convert_for_putty(&k, "").unwrap().unwrap();
        assert_eq!(made, dir.join("server.ppk"));
        assert_eq!(std::fs::read_to_string(&made).unwrap().replace("
", "
"), fixture("id_ed25519.ppk"));
        // liegt schon eine daneben: nichts anfassen
        assert_eq!(convert_for_putty(&k, "").unwrap(), None);
        // eine .ppk selbst und leere Angabe: nichts zu tun
        assert_eq!(convert_for_putty(&made.to_string_lossy(), "").unwrap(), None);
        assert_eq!(convert_for_putty("", "").unwrap(), None);
        // verschlüsselt ohne Passphrase geht nicht, mit schon
        let enc = dir.join("enc");
        // ssh-key liest Schlüssel mit 00 am Ende falsch zurück (siehe oben), also keinen solchen
        let pem = std::iter::repeat_with(|| encode(&generate(KeyType::Ed25519, "c").unwrap(), Some("pw")).unwrap().0)
            .find(|p| PrivateKey::from_openssh(p.as_bytes()).and_then(|k| k.decrypt("pw")).is_ok_and(|k| seed_of(&k)[31] != 0))
            .unwrap();
        std::fs::write(&enc, pem.as_bytes()).unwrap();
        assert!(convert_for_putty(&enc.to_string_lossy(), "").is_err());
        assert!(!dir.join("enc.ppk").exists());
        let made = convert_for_putty(&enc.to_string_lossy(), "pw").unwrap().unwrap();
        assert!(PrivateKey::from_ppk(&std::fs::read_to_string(made).unwrap(), Some("pw".into())).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ppk_header_reads_head_only() {
        let k = generate(KeyType::Ed25519, "kopf").unwrap();
        let plain = to_ppk(&k, "").unwrap();
        assert_eq!(ppk_header(&plain), Some(PpkHeader { algorithm: "ED25519".into(), encrypted: false, comment: "kopf".into() }));
        let locked = to_ppk(&k, "x").unwrap();
        assert!(ppk_header(&locked).unwrap().encrypted);
        let v2 = "PuTTY-User-Key-File-2: ssh-rsa\r\nEncryption: aes256-cbc\r\nComment: alt\r\n";
        assert_eq!(ppk_header(v2), Some(PpkHeader { algorithm: "RSA".into(), encrypted: true, comment: "alt".into() }));
        assert_eq!(ppk_header("hallo"), None);
    }
}

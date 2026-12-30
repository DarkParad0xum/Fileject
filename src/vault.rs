//! Menü Sicherheit: die Seitenverwaltung (sites.json) mit einem Kennwort verschlüsseln.
//!
//! Aufbau: Kennung (`edition::VAULT_ID`), 16 Byte Salz, 12 Byte Nonce, dann AES-256-GCM. Der Schlüssel kommt
//! aus PBKDF2-HMAC-SHA256 mit 200 000 Runden.

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use std::num::NonZeroU32;

const MAGIC: &[u8] = crate::edition::VAULT_ID;
const ROUNDS: u32 = 200_000;

pub fn is_encrypted(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

fn key(pass: &str, salt: &[u8]) -> LessSafeKey {
    let mut k = [0u8; 32];
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(ROUNDS).unwrap_or(NonZeroU32::MIN), salt, pass.as_bytes(), &mut k);
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k).expect("32 Byte Schlüssel"))
}

pub fn encrypt(plain: &[u8], pass: &str) -> Vec<u8> {
    let rng = SystemRandom::new();
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    let _ = rng.fill(&mut salt);
    let _ = rng.fill(&mut nonce);
    let mut buf = plain.to_vec();
    let _ = key(pass, &salt).seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf);
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend(buf);
    out
}

/// Entschlüsseln; falsches Kennwort oder beschädigte Daten sind ein Fehler.
pub fn decrypt(data: &[u8], pass: &str) -> Result<Vec<u8>, ()> {
    let rest = data.strip_prefix(MAGIC).ok_or(())?;
    if rest.len() < 16 + 12 + 16 {
        return Err(());
    }
    let (salt, rest) = rest.split_at(16);
    let (nonce, ct) = rest.split_at(12);
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| ())?;
    let mut buf = ct.to_vec();
    let plain = key(pass, salt).open_in_place(nonce, Aad::empty(), &mut buf).map_err(|_| ())?;
    Ok(plain.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_password() {
        let data = encrypt(br#"{"sites":[]}"#, "geheim");
        assert!(is_encrypted(&data));
        assert!(!is_encrypted(br#"{"sites":[]}"#));
        assert_eq!(decrypt(&data, "geheim").unwrap(), br#"{"sites":[]}"#);
        assert!(decrypt(&data, "falsch").is_err());
        assert!(decrypt(&data[..20], "geheim").is_err(), "abgeschnitten");
        assert_ne!(encrypt(b"x", "a"), encrypt(b"x", "a"), "eigenes Salz und Nonce je Speichern");
    }
}

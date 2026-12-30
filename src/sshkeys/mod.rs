//! SSH-Schlüssel, `config` und `known_hosts`: lesen, erzeugen, bearbeiten, ohne egui.
//! Das Fenster dazu steht in `sshview`.

pub mod config;
pub mod config_edit;
pub mod files;
pub mod keys;
pub mod known_hosts;
pub mod openssh;
pub mod ops;
pub mod ppk;

/// Zufall für Erzeugen und Verschlüsseln
pub fn rng() -> rand::rngs::ThreadRng {
    rand::rng()
}

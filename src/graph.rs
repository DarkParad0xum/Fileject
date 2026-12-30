//! Übertragungsgrafik (Ansicht > Grafik, Einstellungen > Grafik): Geschwindigkeit je Sekunde.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// So viele Sekunden hält die Grafik.
pub const KEEP: usize = 300;

/// Bytes je Sekunde, die neueste hinten.
pub struct Samples {
    pub values: VecDeque<f32>,
    acc: u64,
    since: Instant,
}

impl Samples {
    pub fn new(now: Instant) -> Samples {
        Samples { values: VecDeque::new(), acc: 0, since: now }
    }

    /// Übertragene Bytes seit dem letzten Aufruf.
    pub fn add(&mut self, bytes: u64) {
        self.acc += bytes;
    }

    /// Je volle Sekunde seit dem letzten Wert einen Wert anhängen (die erste mit allem, was
    /// angefallen ist, ausgefallene Sekunden mit 0).
    pub fn tick(&mut self, now: Instant) {
        let secs = now.saturating_duration_since(self.since).as_secs();
        if secs == 0 {
            return;
        }
        for k in 0..secs.min(KEEP as u64) {
            self.values.push_back(if k == 0 { self.acc as f32 } else { 0.0 });
        }
        self.acc = 0;
        self.since += Duration::from_secs(secs);
        while self.values.len() > KEEP {
            self.values.pop_front();
        }
    }

    /// "Nur während verbunden": die Zeit ohne Verbindung zählt nicht.
    pub fn pause(&mut self, now: Instant) {
        self.acc = 0;
        self.since = now;
    }

    pub fn clear(&mut self, now: Instant) {
        self.values.clear();
        self.acc = 0;
        self.since = now;
    }
}

/// Oberer Rand der Skala in Bytes/s: fest (KB/s) oder automatisch auf 1-2-5-Stufen in KB.
pub fn scale_max(values: &[f32], fixed_kb: Option<u64>) -> f32 {
    if let Some(kb) = fixed_kb.filter(|k| *k > 0) {
        return kb as f32 * 1024.0;
    }
    let max = values.iter().copied().fold(0.0f32, f32::max) / 1024.0;
    if max <= 0.0 {
        return 10.0 * 1024.0;
    }
    let mut step = 1.0f32;
    loop {
        for m in [1.0, 2.0, 5.0] {
            if m * step >= max {
                return m * step * 1024.0;
            }
        }
        step *= 10.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_value_per_second() {
        let t0 = Instant::now();
        let mut s = Samples::new(t0);
        s.add(1000);
        s.add(500);
        s.tick(t0 + Duration::from_millis(400));
        assert!(s.values.is_empty(), "noch keine volle Sekunde");
        s.tick(t0 + Duration::from_millis(1100));
        assert_eq!(s.values, [1500.0]);
        s.tick(t0 + Duration::from_millis(3200));
        assert_eq!(s.values, [1500.0, 0.0, 0.0], "Pause zählt als 0");
    }

    #[test]
    fn pause_keeps_values_and_skips_the_time() {
        let t0 = Instant::now();
        let mut s = Samples::new(t0);
        s.add(100);
        s.tick(t0 + Duration::from_secs(1));
        s.pause(t0 + Duration::from_secs(60));
        s.tick(t0 + Duration::from_millis(60_500));
        assert_eq!(s.values, [100.0], "die Minute ohne Verbindung fehlt");
    }

    #[test]
    fn keeps_five_minutes() {
        let t0 = Instant::now();
        let mut s = Samples::new(t0);
        s.tick(t0 + Duration::from_secs(1000));
        assert_eq!(s.values.len(), KEEP);
    }

    #[test]
    fn scale_auto_or_fixed() {
        assert_eq!(scale_max(&[100.0, 2_000.0, 500.0], None), 2_048.0, "auf 1/2/5er-Stufen in KB aufgerundet");
        assert_eq!(scale_max(&[], None), 10_240.0, "leer: 10 KB/s");
        assert_eq!(scale_max(&[5_000_000.0], Some(1000)), 1_024_000.0, "fest in KB/s");
    }
}

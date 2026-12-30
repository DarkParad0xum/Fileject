//! Werkzeuge > Selektive Übertragung: benannte Regelsätze mit Datei- und
//! Ordnerregeln. Die erste passende Regel entscheidet, sonst "Wenn keine Regel zutrifft".
//! Gespeichert in seltrans.json, der aktive Satz unter main/SelTrans.

use crate::skip::{Scope, SkipRule};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub mask: String,
    /// Überspringen (sonst übertragen).
    pub skip: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RuleSet {
    pub name: String,
    pub files: Vec<Rule>,
    pub folders: Vec<Rule>,
    /// Wenn keine Dateiregel zutrifft: überspringen.
    pub files_skip: bool,
    /// Wenn keine Ordnerregel zutrifft: überspringen.
    pub folders_skip: bool,
}

impl RuleSet {
    /// Als Regeln für die Übersprungprüfung, hinter die Übersprungliste zu hängen.
    pub fn to_skip_rules(&self) -> Vec<SkipRule> {
        let mut v: Vec<SkipRule> = self.files.iter().map(|r| SkipRule { scope: Scope::Files, mask: r.mask.clone(), keep: !r.skip }).collect();
        v.extend(self.folders.iter().map(|r| SkipRule { scope: Scope::Folders, mask: r.mask.clone(), keep: !r.skip }));
        v.push(SkipRule { scope: Scope::Files, mask: "*".into(), keep: !self.files_skip });
        v.push(SkipRule { scope: Scope::Folders, mask: "*".into(), keep: !self.folders_skip });
        v
    }
}

pub fn encode(v: &[RuleSet]) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

pub fn decode(s: &str) -> Vec<RuleSet> {
    serde_json::from_str(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skip::skipped;

    fn r(mask: &str, skip: bool) -> Rule {
        Rule { mask: mask.into(), skip }
    }

    #[test]
    fn first_rule_decides_then_the_fallback() {
        let set = RuleSet { name: "Nur Bilder".into(), files: vec![r("*.tmp", true), r("*.jpg", false)], folders: vec![r("Sample", true)], files_skip: true, folders_skip: false };
        let rules = set.to_skip_rules();
        assert!(!skipped(&rules, "a.jpg", false));
        assert!(skipped(&rules, "a.tmp", false));
        assert!(skipped(&rules, "a.txt", false), "keine Regel: Dateien überspringen");
        assert!(skipped(&rules, "Sample", true));
        assert!(!skipped(&rules, "Bilder", true), "keine Regel: Ordner übertragen");
    }

    #[test]
    fn skip_list_goes_first() {
        let mut rules = vec![crate::skip::SkipRule { scope: crate::skip::Scope::Both, mask: "*.jpg".into(), keep: false }];
        rules.extend(RuleSet { name: "x".into(), files: vec![r("*.jpg", false)], folders: vec![], files_skip: false, folders_skip: false }.to_skip_rules());
        assert!(skipped(&rules, "a.jpg", false), "Übersprungliste hat Vorrang");
        assert!(!skipped(&rules, "a.png", false));
    }

    #[test]
    fn sets_round_trip() {
        let v = vec![RuleSet { name: "A".into(), files: vec![r("*.x", true)], folders: vec![], files_skip: false, folders_skip: true }];
        assert_eq!(decode(&encode(&v)), v);
    }
}

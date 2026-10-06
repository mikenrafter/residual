// @component: structure-analysis-pairings
//! Pairings schema — two attractors at opposite poles (north, south) of one
//! labeled dimension. Each attractor belongs to at most one pairing. A pole
//! carries no valence: it is separate from the attractor's positive and
//! negative states.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub id: String,
    pub dimension: String,
    pub north_attractor_id: String,
    pub south_attractor_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pole {
    North,
    South,
}

impl Pole {
    pub fn as_str(self) -> &'static str {
        match self {
            Pole::North => "north",
            Pole::South => "south",
        }
    }
}

/// Where one attractor sits: its pairing, its pole, and the attractor at the
/// opposite pole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoleAssignment<'a> {
    pub pairing: &'a Pairing,
    pub pole: Pole,
    pub partner_id: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingViolation {
    pub pairing_id: String,
    pub message: String,
}

pub fn pole_of<'a>(pairings: &'a [Pairing], attractor_id: &str) -> Option<PoleAssignment<'a>> {
    pairings.iter().find_map(|p| {
        if p.north_attractor_id == attractor_id {
            Some(PoleAssignment {
                pairing: p,
                pole: Pole::North,
                partner_id: p.south_attractor_id.as_str(),
            })
        } else if p.south_attractor_id == attractor_id {
            Some(PoleAssignment {
                pairing: p,
                pole: Pole::South,
                partner_id: p.north_attractor_id.as_str(),
            })
        } else {
            None
        }
    })
}

/// Problems with `candidate` given the `others` already recorded.
pub fn check_pairing(
    candidate: &Pairing,
    others: &[Pairing],
    attractor_ids: &HashSet<String>,
) -> Vec<String> {
    let mut problems = Vec::new();
    if candidate.dimension.trim().is_empty() {
        problems.push("dimension must not be blank".to_string());
    }
    if candidate.north_attractor_id == candidate.south_attractor_id {
        problems.push(format!(
            "attractor '{}' cannot sit at both poles",
            candidate.north_attractor_id
        ));
    }
    for (pole, attractor_id) in [
        (Pole::North, &candidate.north_attractor_id),
        (Pole::South, &candidate.south_attractor_id),
    ] {
        if !attractor_ids.contains(attractor_id) {
            problems.push(format!(
                "{} attractor '{}' not found",
                pole.as_str(),
                attractor_id
            ));
            continue;
        }
        if let Some(existing) = others
            .iter()
            .filter(|p| p.id != candidate.id)
            .find_map(|p| pole_of(std::slice::from_ref(p), attractor_id))
        {
            problems.push(format!(
                "attractor '{}' is already paired in {} ({}); each attractor belongs to at most one pairing",
                attractor_id, existing.pairing.id, existing.pairing.dimension
            ));
        }
    }
    problems
}

/// Integrity problems across all pairings. A clash between two pairings is
/// reported once, on the later row.
pub fn validate(pairings: &[Pairing], attractor_ids: &HashSet<String>) -> Vec<PairingViolation> {
    pairings
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            check_pairing(p, &pairings[..i], attractor_ids)
                .into_iter()
                .map(|message| PairingViolation {
                    pairing_id: p.id.clone(),
                    message,
                })
        })
        .collect()
}

/// Why a candidate pairing was turned down. `SlotTaken` means the pair fit
/// but one attractor already sat in another pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismissalReason {
    Weak,
    SlotTaken,
}

impl DismissalReason {
    pub fn as_str(self) -> &'static str {
        match self {
            DismissalReason::Weak => "weak",
            DismissalReason::SlotTaken => "slot-taken",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "weak" => Some(DismissalReason::Weak),
            "slot-taken" => Some(DismissalReason::SlotTaken),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dismissal {
    pub north_attractor_id: String,
    pub south_attractor_id: String,
    pub reason: DismissalReason,
}

/// Slot-taken dismissals at which an attractor is flagged for revisiting the
/// one-pairing limit.
pub const REVISIT_SLOT_TAKEN_THRESHOLD: usize = 2;

pub fn slot_taken_count(dismissals: &[Dismissal], attractor_id: &str) -> usize {
    dismissals
        .iter()
        .filter(|d| d.reason == DismissalReason::SlotTaken)
        .filter(|d| d.north_attractor_id == attractor_id || d.south_attractor_id == attractor_id)
        .count()
}

/// Attractor ids with at least `REVISIT_SLOT_TAKEN_THRESHOLD` slot-taken
/// dismissals, sorted.
pub fn revisit_candidates(dismissals: &[Dismissal]) -> Vec<String> {
    let ids: std::collections::BTreeSet<&str> = dismissals
        .iter()
        .flat_map(|d| [d.north_attractor_id.as_str(), d.south_attractor_id.as_str()])
        .collect();
    ids.into_iter()
        .filter(|id| slot_taken_count(dismissals, id) >= REVISIT_SLOT_TAKEN_THRESHOLD)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairing(id: &str, north: &str, south: &str) -> Pairing {
        Pairing {
            id: id.to_string(),
            dimension: "machine capability relative to the operator".to_string(),
            north_attractor_id: north.to_string(),
            south_attractor_id: south.to_string(),
        }
    }

    fn ids(list: &[&str]) -> HashSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn valid_pairing_has_no_violations() {
        let pairings = vec![pairing("AP-01", "A-22", "A-16")];
        assert!(validate(&pairings, &ids(&["A-16", "A-22"])).is_empty());
    }

    #[test]
    fn rejects_pairing_naming_missing_attractor() {
        let pairings = vec![pairing("AP-01", "A-22", "A-99")];
        let violations = validate(&pairings, &ids(&["A-16", "A-22"]));
        assert_eq!(violations.len(), 1, "got {violations:?}");
        assert_eq!(violations[0].pairing_id, "AP-01");
        assert!(violations[0].message.contains("A-99"), "got {violations:?}");
    }

    #[test]
    fn rejects_attractor_in_two_pairings() {
        let pairings = vec![
            pairing("AP-01", "A-22", "A-16"),
            pairing("AP-02", "A-16", "A-03"),
        ];
        let violations = validate(&pairings, &ids(&["A-03", "A-16", "A-22"]));
        assert_eq!(violations.len(), 1, "got {violations:?}");
        assert_eq!(violations[0].pairing_id, "AP-02");
        assert!(violations[0].message.contains("A-16"), "got {violations:?}");
        assert!(
            violations[0].message.contains("AP-01"),
            "got {violations:?}"
        );
    }

    #[test]
    fn rejects_same_attractor_at_both_poles() {
        let pairings = vec![pairing("AP-01", "A-16", "A-16")];
        let violations = validate(&pairings, &ids(&["A-16"]));
        assert_eq!(violations.len(), 1, "got {violations:?}");
        assert!(
            violations[0].message.contains("both poles"),
            "got {violations:?}"
        );
    }

    #[test]
    fn rejects_empty_dimension() {
        let mut p = pairing("AP-01", "A-22", "A-16");
        p.dimension = "  ".to_string();
        let violations = validate(&[p], &ids(&["A-16", "A-22"]));
        assert_eq!(violations.len(), 1, "got {violations:?}");
        assert!(
            violations[0].message.contains("dimension"),
            "got {violations:?}"
        );
    }

    #[test]
    fn pole_of_reports_north_or_south_with_partner() {
        let pairings = vec![pairing("AP-01", "A-22", "A-16")];
        let north = pole_of(&pairings, "A-22").expect("A-22 is paired");
        assert_eq!(north.pole, Pole::North);
        assert_eq!(north.partner_id, "A-16");
        assert_eq!(north.pairing.id, "AP-01");
        let south = pole_of(&pairings, "A-16").expect("A-16 is paired");
        assert_eq!(south.pole, Pole::South);
        assert_eq!(south.partner_id, "A-22");
    }

    #[test]
    fn pole_of_none_for_unpaired() {
        let pairings = vec![pairing("AP-01", "A-22", "A-16")];
        assert!(pole_of(&pairings, "A-19").is_none());
    }

    fn dismissal(north: &str, south: &str, reason: DismissalReason) -> Dismissal {
        Dismissal {
            north_attractor_id: north.to_string(),
            south_attractor_id: south.to_string(),
            reason,
        }
    }

    #[test]
    fn dismissal_reason_parses_weak_and_slot_taken_only() {
        assert_eq!(DismissalReason::parse("weak"), Some(DismissalReason::Weak));
        assert_eq!(
            DismissalReason::parse("slot-taken"),
            Some(DismissalReason::SlotTaken)
        );
        assert_eq!(DismissalReason::parse("bad"), None);
        assert_eq!(DismissalReason::parse(""), None);
    }

    #[test]
    fn slot_taken_count_counts_either_pole() {
        let dismissals = vec![
            dismissal("A-16", "A-03", DismissalReason::SlotTaken),
            dismissal("A-05", "A-16", DismissalReason::SlotTaken),
            dismissal("A-05", "A-06", DismissalReason::SlotTaken),
        ];
        assert_eq!(slot_taken_count(&dismissals, "A-16"), 2);
        assert_eq!(slot_taken_count(&dismissals, "A-06"), 1);
    }

    #[test]
    fn revisit_flags_attractor_with_two_slot_taken() {
        let dismissals = vec![
            dismissal("A-16", "A-03", DismissalReason::SlotTaken),
            dismissal("A-05", "A-16", DismissalReason::SlotTaken),
        ];
        assert_eq!(revisit_candidates(&dismissals), vec!["A-16".to_string()]);
    }

    #[test]
    fn revisit_skips_one_slot_taken() {
        let dismissals = vec![dismissal("A-16", "A-03", DismissalReason::SlotTaken)];
        assert!(revisit_candidates(&dismissals).is_empty());
    }

    #[test]
    fn revisit_ignores_weak_dismissals() {
        let dismissals = vec![
            dismissal("A-16", "A-03", DismissalReason::Weak),
            dismissal("A-05", "A-16", DismissalReason::Weak),
            dismissal("A-16", "A-07", DismissalReason::SlotTaken),
        ];
        assert_eq!(slot_taken_count(&dismissals, "A-16"), 1);
        assert!(revisit_candidates(&dismissals).is_empty());
    }
}

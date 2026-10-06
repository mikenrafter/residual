// @component: verification
use crate::cli::VerifyCheck;
use crate::config::Config;
use anyhow::{bail, Result};
use std::time::{Duration, Instant};

pub const OUTCOME_VERIFY_SLOW_SECS: u64 = 2;

pub fn slow_outcome_verify_warning(elapsed: Duration) -> Option<String> {
    if elapsed.as_secs() >= OUTCOME_VERIFY_SLOW_SECS {
        Some(format!(
            "WARN: outcome validation took {:.2}s (≥{}s) — slow verify may drive hook bypass (S-06)",
            elapsed.as_secs_f64(),
            OUTCOME_VERIFY_SLOW_SECS
        ))
    } else {
        None
    }
}

fn print_slow_outcome_warning(elapsed: Duration) {
    if let Some(warn) = slow_outcome_verify_warning(elapsed) {
        println!("{warn}");
    }
}

pub fn run(cfg: &Config, check: VerifyCheck) -> Result<()> {
    match check {
        VerifyCheck::Outcomes => {
            let started = Instant::now();
            let violations = check_outcomes(cfg)?;
            print_slow_outcome_warning(started.elapsed());
            if violations.is_empty() {
                println!("OK: all outcomes reference at least one terminology term.");
            } else {
                for v in &violations {
                    println!(
                        "VIOLATION [{}] {}: {} — {}",
                        v.source, v.id, v.outcome_str, v.reason
                    );
                }
                bail!("{} outcome violation(s) found.", violations.len());
            }
        }
        VerifyCheck::Links => {
            let violations = check_links(cfg)?;
            if violations.is_empty() {
                println!("OK: all attractor links are valid.");
            } else {
                for v in &violations {
                    println!("VIOLATION [{}] {}: {}", v.source, v.id, v.message);
                }
                bail!("{} link violation(s) found.", violations.len());
            }
        }
        VerifyCheck::All => {
            let started = Instant::now();
            let outcome_violations = check_outcomes(cfg)?;
            print_slow_outcome_warning(started.elapsed());
            let link_violations = check_links(cfg)?;
            let total = outcome_violations.len() + link_violations.len();
            for v in &outcome_violations {
                println!(
                    "OUTCOME VIOLATION [{}] {}: {} — {}",
                    v.source, v.id, v.outcome_str, v.reason
                );
            }
            for v in &link_violations {
                println!("LINK VIOLATION [{}] {}: {}", v.source, v.id, v.message);
            }
            print_tag_warnings(cfg);
            print_monoculture_warning(cfg);
            crate::storage::defense::verify_meta_isolation(&cfg.residual_dir)?;
            if total == 0 {
                println!("OK: all checks passed.");
            } else {
                bail!("{} total violation(s) found.", total);
            }
        }
        VerifyCheck::CommitMsg { .. } => {
            anyhow::bail!("verify commit-msg is handled by the CLI dispatcher; call residual verify commit-msg directly");
        }
        VerifyCheck::WalkReminder { .. } => {
            anyhow::bail!("verify walk-reminder is handled by verification::run_walk_reminder");
        }
    }
    Ok(())
}

/// Non-fatal: warn on tag-shaped comments (`@stressor:`/`@purpose:`/`@component:`)
/// that don't resolve to a known force shortname or component — dangling tags
/// are suggestions gone stale, not a reason to block a commit (S-06).
fn print_tag_warnings(cfg: &Config) {
    let root = &cfg.repo_root;
    let Ok(tags) = crate::tags::scan_dir(&root.to_string_lossy()) else {
        return;
    };
    let Ok(report) = crate::tags::scan_report(cfg, &tags) else {
        return;
    };
    for d in &report.dangling {
        println!(
            "WARNING: {}:{} {} '{}' does not match any known stressor, purpose, or component",
            d.file,
            d.line,
            d.kind.marker(),
            d.id
        );
    }
}

/// Warning text when two or more personas declare a vendor family and every
/// declared family is the same (ai-model-monoculture); `None` otherwise.
pub fn vendor_monoculture_warning(
    personas: &[crate::storage::personas::Persona],
) -> Option<String> {
    let mut families: Vec<&str> = personas
        .iter()
        .filter_map(|p| p.vendor_family.as_deref())
        .filter(|f| !f.is_empty())
        .collect();
    if families.len() < 2 {
        return None;
    }
    families.sort_unstable();
    families.dedup();
    match families.as_slice() {
        [family] => Some(format!(
            "WARNING: ai-model-monoculture: every persona with a vendor family uses '{family}'; \
             draw personas from different vendor families so the walk does not share one model's blind spots"
        )),
        _ => None,
    }
}

/// Non-fatal: print the vendor-family monoculture warning, if any.
fn print_monoculture_warning(cfg: &Config) {
    let Ok(dir) = crate::storage::metadata_dir(cfg) else {
        return;
    };
    let Ok(personas) = crate::storage::personas::load_all(&dir) else {
        return;
    };
    if let Some(warning) = vendor_monoculture_warning(&personas) {
        println!("{warning}");
    }
}

pub fn check_outcomes(cfg: &Config) -> Result<Vec<OutcomeViolation>> {
    let dir = crate::storage::metadata_dir(cfg)?;
    let stressors = crate::storage::stressors::load(&dir)?;
    let purposes = crate::storage::purposes::load(&dir)?;
    let term_index = crate::storage::terminology::term_index(&dir)?;

    let mut violations = Vec::new();

    for stressor in &stressors {
        for raw_outcome in stressor.outcomes.split('|') {
            let raw_outcome = raw_outcome.trim();
            if raw_outcome.is_empty() {
                continue;
            }
            match parse_outcome(raw_outcome) {
                None => {
                    violations.push(OutcomeViolation {
                        source: "stressor".to_string(),
                        id: stressor.id.clone(),
                        outcome_str: raw_outcome.to_string(),
                        reason: "outcome must have at least subject verb predicate (3 words)"
                            .to_string(),
                    });
                }
                Some(parts) => {
                    if !outcome_uses_terminology(raw_outcome, &parts, &term_index) {
                        violations.push(OutcomeViolation {
                            source: "stressor".to_string(),
                            id: stressor.id.clone(),
                            outcome_str: raw_outcome.to_string(),
                            reason: "no word in this outcome matches the project terminology"
                                .to_string(),
                        });
                    }
                }
            }
        }
    }

    for purpose in &purposes {
        for raw_outcome in purpose.outcomes.split('|') {
            let raw_outcome = raw_outcome.trim();
            if raw_outcome.is_empty() {
                continue;
            }
            match parse_outcome(raw_outcome) {
                None => {
                    violations.push(OutcomeViolation {
                        source: "purpose".to_string(),
                        id: purpose.id.clone(),
                        outcome_str: raw_outcome.to_string(),
                        reason: "outcome must have at least subject verb predicate (3 words)"
                            .to_string(),
                    });
                }
                Some(parts) => {
                    if !outcome_uses_terminology(raw_outcome, &parts, &term_index) {
                        violations.push(OutcomeViolation {
                            source: "purpose".to_string(),
                            id: purpose.id.clone(),
                            outcome_str: raw_outcome.to_string(),
                            reason: "no word in this outcome matches the project terminology"
                                .to_string(),
                        });
                    }
                }
            }
        }
    }

    Ok(violations)
}

pub fn check_links(cfg: &Config) -> Result<Vec<LinkViolation>> {
    let dir = crate::storage::metadata_dir(cfg)?;
    let stressors = crate::storage::stressors::load(&dir)?;
    let purposes = crate::storage::purposes::load(&dir)?;
    let attractors = crate::storage::attractors::load(&dir)?;
    let attractor_ids: std::collections::HashSet<String> =
        attractors.iter().map(|a| a.id.clone()).collect();

    let mut violations = Vec::new();

    for stressor in &stressors {
        if !stressor.attractor_id.is_empty() && !attractor_ids.contains(&stressor.attractor_id) {
            violations.push(LinkViolation {
                source: "stressor".to_string(),
                id: stressor.id.clone(),
                message: format!("missing attractor '{}'", stressor.attractor_id),
            });
        }
        if stressor.shortname.is_empty() {
            violations.push(LinkViolation {
                source: "stressor".to_string(),
                id: stressor.id.clone(),
                message: "missing shortname (use --shortname when adding)".to_string(),
            });
        }
    }

    for purpose in &purposes {
        if !purpose.attractor_id.is_empty() && !attractor_ids.contains(&purpose.attractor_id) {
            violations.push(LinkViolation {
                source: "purpose".to_string(),
                id: purpose.id.clone(),
                message: format!("missing attractor '{}'", purpose.attractor_id),
            });
        }
        if purpose.shortname.is_empty() {
            violations.push(LinkViolation {
                source: "purpose".to_string(),
                id: purpose.id.clone(),
                message: "missing shortname (use --shortname when adding)".to_string(),
            });
        }
    }

    let residues = crate::storage::format::read_residues(&dir)?;
    let registry = crate::structure::definition::components::load(&dir)?;
    let mut force_ids = std::collections::HashSet::new();
    for s in &stressors {
        force_ids.insert(s.id.clone());
    }
    for p in &purposes {
        force_ids.insert(p.id.clone());
    }
    let component_names: std::collections::HashSet<String> =
        registry.iter().map(|c| c.name.clone()).collect();

    for residue in &residues {
        if !residue.force_id.is_empty() && !force_ids.contains(&residue.force_id) {
            violations.push(LinkViolation {
                source: "residue".to_string(),
                id: residue.id.clone(),
                message: format!("force_id '{}' not found", residue.force_id),
            });
        }
        // whole-system-residue uses a virtual component outside the registry (A-07).
        if crate::structure::analysis::residues::is_whole_system_residue(residue) {
            continue;
        }
        if !residue.component_id.is_empty() && !component_names.contains(&residue.component_id) {
            violations.push(LinkViolation {
                source: "residue".to_string(),
                id: residue.id.clone(),
                message: format!(
                    "component_id '{}' not found in components.csv",
                    residue.component_id
                ),
            });
        }
    }

    let pairings = crate::storage::pairings::load(&dir)?;
    for v in crate::structure::analysis::pairings::validate(&pairings, &attractor_ids) {
        violations.push(LinkViolation {
            source: "pairing".to_string(),
            id: v.pairing_id,
            message: v.message,
        });
    }

    for d in crate::storage::pairing_dismissals::load(&dir)? {
        for id in [&d.north_attractor_id, &d.south_attractor_id] {
            if !attractor_ids.contains(id) {
                violations.push(LinkViolation {
                    source: "pairing-dismissal".to_string(),
                    id: format!("{}/{}", d.north_attractor_id, d.south_attractor_id),
                    message: format!("missing attractor '{}'", id),
                });
            }
        }
    }

    let persona_names: std::collections::HashSet<String> =
        crate::storage::personas::list_names(&dir)?
            .into_iter()
            .collect();
    for row in crate::storage::provenance::load(&dir)? {
        if !force_ids.contains(&row.force_id) {
            violations.push(LinkViolation {
                source: "provenance".to_string(),
                id: row.force_id.clone(),
                message: format!("force_id '{}' not found", row.force_id),
            });
        }
        for persona in &row.personas {
            if !persona_names.contains(persona) {
                violations.push(LinkViolation {
                    source: "provenance".to_string(),
                    id: row.force_id.clone(),
                    message: format!(
                        "persona '{}' named for force '{}' not found in personas/",
                        persona, row.force_id
                    ),
                });
            }
        }
    }

    Ok(violations)
}

pub fn parse_outcome(outcome_str: &str) -> Option<OutcomeParts> {
    let words: Vec<&str> = outcome_str.split_whitespace().collect();
    if words.len() < 3 {
        return None;
    }
    let subject = words[0].to_string();
    let verb = words[1].to_string();
    let predicate = words[2..].join(" ");
    Some(OutcomeParts {
        subject,
        verb,
        predicates: vec![predicate],
    })
}

pub struct OutcomeParts {
    pub subject: String,
    pub verb: String,
    pub predicates: Vec<String>,
}

pub struct OutcomeViolation {
    pub source: String,
    pub id: String,
    pub outcome_str: String,
    pub reason: String,
}

pub struct LinkViolation {
    pub source: String,
    pub id: String,
    pub message: String,
}

/// Check if any word or phrase in the outcome touches the terminology index.
pub fn outcome_uses_terminology(
    outcome_str: &str,
    parts: &OutcomeParts,
    index: &crate::storage::terminology::TermIndex,
) -> bool {
    if index.words.contains(&parts.subject.to_lowercase()) {
        return true;
    }
    if index.words.contains(&parts.verb.to_lowercase()) {
        return true;
    }
    for predicate in &parts.predicates {
        for word in predicate.split_whitespace() {
            if index.words.contains(&word.to_lowercase()) {
                return true;
            }
        }
    }
    let lower = outcome_str.to_lowercase();
    for phrase in &index.phrases {
        if phrase.len() >= 3 && lower.contains(phrase.as_str()) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::storage::attractors;
    use crate::storage::format;
    use crate::storage::stressors;
    use crate::storage::terminology::TermIndex;
    use crate::structure::analysis::residues::Residue;
    use crate::structure::definition::lexicon::Term as LexTerm;
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    /// Phase 2: `verify all` must call `storage::defense::verify_meta_isolation`.
    /// Fixture is otherwise clean so outcomes/links would pass without that check.
    #[test]
    fn verify_all_fails_when_ms_id_contaminates_main_stressors() {
        let dir = tempdir().unwrap();
        let residual = dir.path();
        let cfg = cfg_for(residual);

        attractors::append(
            residual,
            crate::structure::analysis::attractors::Attractor::new("A-01", "X", "ok", "bad"),
        )
        .unwrap();
        format::append_lexicon(
            residual,
            LexTerm {
                term: "operator".into(),
                definition: "human".into(),
                domain: "".into(),
                aliases: "".into(),
            },
        )
        .unwrap();
        std::fs::write(
            residual.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n\
MS-01,contamination,meta bleed into main,none,operator records meta force wrongly,A-01\n",
        )
        .unwrap();
        std::fs::write(
            residual.join("purposes.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n",
        )
        .unwrap();

        // Sanity: isolation helper alone already detects contamination.
        let iso = crate::storage::defense::verify_meta_isolation(residual);
        assert!(iso.is_err(), "fixture must trip verify_meta_isolation");

        let err = run(&cfg, VerifyCheck::All).expect_err(
            "verify all must fail when main stressors.csv contains MS-* (meta isolation)",
        );
        let msg = err.to_string();
        assert!(
            msg.contains("meta") || msg.contains("MS-") || msg.contains("contamination"),
            "verify all must surface a meta-contamination message, got: {msg}"
        );
    }

    // @stressor: ceremony-lockout
    #[test]
    fn verify_all_passes_after_direct_ledger_writes_without_running_any_skill() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            &cfg.residual_dir,
            crate::structure::analysis::attractors::Attractor::new("A-01", "X", "ok", "bad"),
        )
        .unwrap();
        format::append_lexicon(
            &cfg.residual_dir,
            LexTerm {
                term: "operator".into(),
                definition: "human".into(),
                domain: "".into(),
                aliases: "".into(),
            },
        )
        .unwrap();
        stressors::append(
            &cfg.residual_dir,
            stressors::Stressor {
                id: "S-01".into(),
                shortname: "mid-session-capture".into(),
                description: "p".into(),
                attractor_id: "A-01".into(),
                naive_change: "none".into(),
                outcomes: "operator records stressor mid-session".into(),
            },
        )
        .unwrap();
        assert!(run(&cfg, VerifyCheck::All).is_ok());
    }

    #[test]
    fn parse_outcome_basic() {
        let parts = parse_outcome("system handles auth via tokens").unwrap();
        assert_eq!(parts.subject, "system");
        assert_eq!(parts.verb, "handles");
        assert!(
            parts.predicates.iter().any(|p| p.contains("auth")),
            "predicates should contain 'auth', got {:?}",
            parts.predicates
        );
    }

    #[test]
    fn parse_outcome_empty_returns_none() {
        assert!(parse_outcome("").is_none());
    }

    #[test]
    fn outcome_uses_terminology_match() {
        let parts = OutcomeParts {
            subject: "system".to_string(),
            verb: "handles".to_string(),
            predicates: vec!["auth".to_string()],
        };
        let index = TermIndex {
            words: ["auth".to_string()].into_iter().collect(),
            phrases: vec![],
        };
        assert!(outcome_uses_terminology(
            "system handles auth",
            &parts,
            &index
        ));
    }

    #[test]
    fn outcome_uses_terminology_no_match() {
        let parts = OutcomeParts {
            subject: "system".to_string(),
            verb: "does".to_string(),
            predicates: vec!["something".to_string()],
        };
        let index = TermIndex {
            words: ["auth".to_string()].into_iter().collect(),
            phrases: vec![],
        };
        assert!(!outcome_uses_terminology(
            "system does something",
            &parts,
            &index
        ));
    }

    #[test]
    fn outcome_uses_terminology_phrase_alias_match() {
        let parts = OutcomeParts {
            subject: "operator".to_string(),
            verb: "cites".to_string(),
            predicates: vec!["this example has a dash in it here".to_string()],
        };
        let index = TermIndex {
            words: std::collections::HashSet::new(),
            phrases: vec!["this example has a dash in it".to_string()],
        };
        assert!(outcome_uses_terminology(
            "operator cites this example has a dash in it here",
            &parts,
            &index
        ));
    }

    #[test]
    fn outcome_uses_terminology_phrase_match() {
        let parts = OutcomeParts {
            subject: "operator".to_string(),
            verb: "reads".to_string(),
            predicates: vec!["commit history using defined outcome".to_string()],
        };
        let index = TermIndex {
            words: ["operator".to_string(), "reads".to_string()]
                .into_iter()
                .collect(),
            phrases: vec!["defined outcome".to_string()],
        };
        assert!(outcome_uses_terminology(
            "operator reads commit history using defined outcome",
            &parts,
            &index
        ));
    }

    #[test]
    fn slow_outcome_verify_warning_emits_at_threshold() {
        let msg = slow_outcome_verify_warning(Duration::from_secs(2)).unwrap();
        assert!(msg.contains("WARN"));
        assert!(msg.contains("S-06"));
    }

    #[test]
    fn slow_outcome_verify_warning_silent_below_threshold() {
        assert!(slow_outcome_verify_warning(Duration::from_millis(500)).is_none());
    }

    #[test]
    fn check_outcomes_empty_terminology_does_not_error() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test stressor".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system handles auth".to_string(),
            },
        )
        .unwrap();
        let result = check_outcomes(&cfg);
        assert!(
            result.is_ok(),
            "check_outcomes should not error on empty terminology"
        );
    }

    #[test]
    fn check_outcomes_valid_outcome_no_violations() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        format::append_lexicon(
            dir.path(),
            LexTerm {
                term: "auth".into(),
                definition: "authentication".into(),
                domain: "core".into(),
                aliases: "".into(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test stressor".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system handles auth".to_string(),
            },
        )
        .unwrap();
        let violations = check_outcomes(&cfg).unwrap();
        assert!(
            violations.is_empty(),
            "expected no violations for valid outcome"
        );
    }

    #[test]
    fn check_outcomes_no_matching_term_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        format::append_lexicon(
            dir.path(),
            LexTerm {
                term: "auth".into(),
                definition: "authentication".into(),
                domain: "core".into(),
                aliases: "".into(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test stressor".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "widget frobs blorple".to_string(),
            },
        )
        .unwrap();
        let violations = check_outcomes(&cfg).unwrap();
        assert!(
            !violations.is_empty(),
            "expected violation for outcome with no terminology match"
        );
    }

    #[test]
    fn check_links_missing_attractor_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test".to_string(),
                attractor_id: "A-99".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system does x".to_string(),
            },
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        assert!(
            !violations.is_empty(),
            "expected violation for nonexistent attractor"
        );
        assert_eq!(violations[0].message, "missing attractor 'A-99'");
    }

    #[test]
    fn check_links_existing_attractor_no_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            dir.path(),
            attractors::Attractor {
                id: "A-01".to_string(),
                name: "Stability".to_string(),
                description: "stable".to_string(),
                positive_state: "active".to_string(),
                negative_state: "unstable".to_string(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: "auth-overload".to_string(),
                description: "test".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system does x".to_string(),
            },
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        assert!(
            violations.is_empty(),
            "expected no violations when attractor exists"
        );
    }

    #[test]
    fn check_links_bad_residue_force_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        crate::storage::format::write_residues(
            dir.path(),
            &[Residue {
                id: "R-01".to_string(),
                force_id: "S-99".to_string(),
                component_id: "cli".to_string(),
                status: "proposed".to_string(),
                notes: String::new(),
            }],
        )
        .unwrap();
        std::fs::write(
            dir.path().join("components.csv"),
            "name,description,status,architecture_set\ncli,desc,proposed,baseline\n",
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        assert!(violations
            .iter()
            .any(|v| v.source == "residue" && v.message.contains("S-99")));
    }

    fn seed_pairing_attractors(dir: &std::path::Path, ids: &[&str]) {
        for id in ids {
            attractors::append(
                dir,
                crate::structure::analysis::attractors::Attractor::new(
                    *id,
                    format!("Name {id}"),
                    "ok",
                    "bad",
                ),
            )
            .unwrap();
        }
    }

    fn write_pairings(dir: &std::path::Path, rows: &str) {
        std::fs::write(
            dir.join("pairings.csv"),
            format!("id,dimension,north_attractor_id,south_attractor_id\n{rows}"),
        )
        .unwrap();
    }

    #[test]
    fn check_links_pairing_missing_attractor_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_pairing_attractors(dir.path(), &["A-22"]);
        write_pairings(dir.path(), "AP-01,operator reach,A-22,A-99\n");
        let violations = check_links(&cfg).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.source == "pairing" && v.id == "AP-01" && v.message.contains("A-99")),
            "got {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn check_links_attractor_in_two_pairings_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_pairing_attractors(dir.path(), &["A-03", "A-16", "A-22"]);
        write_pairings(
            dir.path(),
            "AP-01,operator reach,A-22,A-16\nAP-02,other axis,A-16,A-03\n",
        );
        let violations = check_links(&cfg).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.source == "pairing" && v.id == "AP-02" && v.message.contains("AP-01")),
            "got {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn check_links_dismissal_missing_attractor_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_pairing_attractors(dir.path(), &["A-02"]);
        std::fs::write(
            dir.path().join("pairing-dismissals.csv"),
            "north_attractor_id,south_attractor_id,reason\nA-02,A-99,weak\n",
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        assert!(
            violations
                .iter()
                .any(|v| v.source == "pairing-dismissal" && v.message.contains("A-99")),
            "got {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn check_links_unpaired_attractors_no_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_pairing_attractors(dir.path(), &["A-16", "A-19", "A-22"]);
        write_pairings(dir.path(), "AP-01,operator reach,A-22,A-16\n");
        let violations = check_links(&cfg).unwrap();
        assert!(
            violations.iter().all(|v| v.source != "pairing"),
            "pairing is optional; A-19 unpaired must not violate, got {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn verify_all_fails_when_outcomes_invalid() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        format::append_lexicon(
            dir.path(),
            LexTerm {
                term: "operator".into(),
                definition: "human or agent".into(),
                domain: "tool".into(),
                aliases: "".into(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "widget frobs blorple".to_string(),
            },
        )
        .unwrap();
        let err = run(&cfg, VerifyCheck::All).unwrap_err();
        assert!(
            err.to_string().contains("violation"),
            "expected verify all to fail, got {err}"
        );
    }

    // --- shortname verify tests (RED: check_links does not yet flag empty shortnames) ---

    #[test]
    fn check_links_flags_empty_shortname_stressor() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            dir.path(),
            attractors::Attractor {
                id: "A-01".to_string(),
                name: "Stability".to_string(),
                description: "stable".to_string(),
                positive_state: "coherent".to_string(),
                negative_state: "collapse".to_string(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                description: "stressor without shortname".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system does x".to_string(),
                shortname: "".to_string(),
            },
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        let shortname_violation = violations
            .iter()
            .find(|v| v.source == "stressor" && v.id == "S-01" && v.message.contains("shortname"));
        assert!(
            shortname_violation.is_some(),
            "expected a shortname violation for S-01 with empty shortname, got: {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn check_links_passes_nonempty_shortname() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            dir.path(),
            attractors::Attractor {
                id: "A-01".to_string(),
                name: "Stability".to_string(),
                description: "stable".to_string(),
                positive_state: "coherent".to_string(),
                negative_state: "collapse".to_string(),
            },
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                description: "stressor with shortname".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system does x".to_string(),
                shortname: "cli-bypass".to_string(),
            },
        )
        .unwrap();
        let violations = check_links(&cfg).unwrap();
        let shortname_violation = violations
            .iter()
            .find(|v| v.source == "stressor" && v.id == "S-01" && v.message.contains("shortname"));
        assert!(
            shortname_violation.is_none(),
            "expected no shortname violation for S-01 with non-empty shortname, got: {:?}",
            violations
                .iter()
                .map(|v| format!("[{}] {}: {}", v.source, v.id, v.message))
                .collect::<Vec<_>>()
        );
    }

    fn family_persona(name: &str, family: Option<&str>) -> crate::storage::personas::Persona {
        crate::storage::personas::Persona {
            name: name.to_string(),
            vendor_family: family.map(|f| f.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn vendor_monoculture_warns_when_two_personas_share_one_family() {
        let warn = vendor_monoculture_warning(&[
            family_persona("alice", Some("anthropic")),
            family_persona("bob", Some("anthropic")),
            family_persona("carol", None),
        ])
        .expect("two equal families must warn");
        assert!(warn.contains("ai-model-monoculture"), "got {warn}");
        assert!(warn.contains("anthropic"), "got {warn}");
    }

    #[test]
    fn vendor_monoculture_is_silent_for_mixed_or_sparse_families() {
        // Guard the positive case first so a stub that never warns cannot pass.
        assert!(vendor_monoculture_warning(&[
            family_persona("a", Some("x")),
            family_persona("b", Some("x")),
        ])
        .is_some());
        assert_eq!(
            vendor_monoculture_warning(&[
                family_persona("a", Some("anthropic")),
                family_persona("b", Some("openai")),
            ]),
            None
        );
        assert_eq!(
            vendor_monoculture_warning(&[
                family_persona("a", Some("anthropic")),
                family_persona("b", None),
            ]),
            None
        );
        assert_eq!(vendor_monoculture_warning(&[]), None);
    }

    fn seed_one_stressor(dir: &std::path::Path) {
        attractors::append(
            dir,
            attractors::Attractor {
                id: "A-01".to_string(),
                name: "Stability".to_string(),
                description: "stable".to_string(),
                positive_state: "active".to_string(),
                negative_state: "unstable".to_string(),
            },
        )
        .unwrap();
        stressors::append(
            dir,
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: "auth-overload".to_string(),
                description: "test".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system does x".to_string(),
            },
        )
        .unwrap();
    }

    fn write_provenance(dir: &std::path::Path, rows: &str) {
        std::fs::write(
            dir.join("provenance.csv"),
            format!("force_id,proposed_by,approved_by,personas\n{rows}"),
        )
        .unwrap();
    }

    #[test]
    fn check_links_provenance_missing_force_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_one_stressor(dir.path());
        write_provenance(dir.path(), "S-01,claude,operator,\nS-99,claude,operator,\n");
        let violations = check_links(&cfg).unwrap();
        let v = violations
            .iter()
            .find(|v| v.source == "provenance")
            .expect("provenance row naming a missing force must violate");
        assert_eq!(v.id, "S-99");
        assert!(v.message.contains("S-99"), "got {}", v.message);
    }

    #[test]
    fn check_links_provenance_missing_persona_is_violation() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_one_stressor(dir.path());
        crate::storage::personas::create(
            dir.path(),
            crate::storage::personas::Persona {
                name: "alice".to_string(),
                role: "r".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
        write_provenance(dir.path(), "S-01,claude,operator,alice|ghost\n");
        let violations = check_links(&cfg).unwrap();
        let v = violations
            .iter()
            .find(|v| v.source == "provenance")
            .expect("provenance row naming a missing persona must violate");
        assert_eq!(v.id, "S-01");
        assert!(v.message.contains("ghost"), "got {}", v.message);
        assert!(
            violations
                .iter()
                .filter(|v| v.source == "provenance")
                .count()
                == 1,
            "alice exists; only ghost violates"
        );
    }
}

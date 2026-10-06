// @component: skills-phases, skills-defense-walk
use crate::config::Config;
use anyhow::Result;

pub fn build(cfg: &Config, skill_name: &str) -> Result<String> {
    let dir = crate::storage::metadata_dir(cfg)?;

    let attractors = crate::storage::attractors::load(&dir).unwrap_or_default();
    let stressors = crate::storage::stressors::load(&dir).unwrap_or_default();
    let purposes = crate::storage::purposes::load(&dir).unwrap_or_default();
    let terms = crate::storage::format::read_lexicon(&dir).unwrap_or_default();
    let personas = crate::storage::personas::load_all(&dir).unwrap_or_default();
    let dismissals = crate::storage::pairing_dismissals::load(&dir).unwrap_or_default();
    let pairings = crate::storage::pairings::load(&dir).unwrap_or_default();

    // NKP summary from residues.csv (v4 canonical coupling source).
    let nkp = crate::nkp::matrix::NkpMatrix::build_from_dir(&dir).unwrap_or_else(|_| {
        crate::nkp::matrix::NkpMatrix {
            force_ids: vec![],
            attractor_ids: vec![],
            components: vec![],
            cells: vec![],
        }
    });
    let n = nkp.n();
    let k = nkp.k();
    let k_per_n = if n == 0 { 0.0 } else { k as f64 / n as f64 };

    let want_attractors;
    let want_stressors;
    let want_purposes;
    let want_terminology;
    let want_personas;
    let want_nkp;
    let want_defense;

    match skill_name {
        "purpose-walk" => {
            want_attractors = true;
            want_stressors = false;
            want_purposes = true;
            want_terminology = true;
            want_personas = false;
            want_nkp = false;
            want_defense = false;
        }
        "stressor-walk" => {
            want_attractors = true;
            want_stressors = true;
            want_purposes = true;
            want_terminology = true;
            want_personas = true;
            want_nkp = false;
            want_defense = false;
        }
        "integrate" => {
            want_attractors = true;
            want_stressors = true;
            want_purposes = true;
            want_terminology = true;
            want_personas = false;
            want_nkp = true;
            want_defense = false;
        }
        "fmea" | "atam" => {
            want_attractors = true;
            want_stressors = true;
            want_purposes = true;
            want_terminology = true;
            want_personas = true;
            want_nkp = true;
            want_defense = false;
        }
        "naive-draft" => {
            want_attractors = false;
            want_stressors = false;
            want_purposes = true;
            want_terminology = true;
            want_personas = false;
            want_nkp = false;
            want_defense = false;
        }
        "defense-walk" => {
            want_attractors = false;
            want_stressors = false;
            want_purposes = false;
            want_terminology = false;
            want_personas = false;
            want_nkp = false;
            want_defense = true;
        }
        _ => {
            // default: everything
            want_attractors = true;
            want_stressors = true;
            want_purposes = true;
            want_terminology = true;
            want_personas = true;
            want_nkp = true;
            want_defense = false;
        }
    }

    let mut out = String::new();
    out.push_str(&format!("# Residual Context — {}\n\n", skill_name));
    if !want_defense {
        if let Some(bootstrap) =
            bootstrap_status_section(attractors.len(), stressors.len(), purposes.len())
        {
            out.push_str(&bootstrap);
        }
        out.push_str(&verify_status_section(cfg)?);
    }
    out.push_str(
        "## Fluent capture\n\
         Metadata (`residual add stressor|purpose|attractor|term|persona`) works in **any order**, \
         at **any phase**, without invoking a skill. Skills are **selectable analytical lenses** — \
         not mandatory gates. `verify all` enforces structure, not ceremony order.\n\n",
    );
    if want_personas {
        let persona_names: Vec<&str> = personas.iter().map(|p| p.name.as_str()).collect();
        if matches!(skill_name, "stressor-walk" | "fmea" | "atam") {
            if let Err(e) = crate::verification::check_personas_adequacy(&persona_names) {
                out.push_str(&format!(
                    "> **Persona note:** {} — add personas when ready; capture is not blocked.\n\n",
                    e
                ));
            }
        }
    }

    if want_attractors {
        out.push_str("## Attractors\n");
        out.push_str("| id | name | pole | positive_state | negative_state |\n");
        out.push_str("|---|---|---|---|---|\n");
        for a in &attractors {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                a.id,
                a.name,
                pole_cell(&pairings, &a.id),
                a.positive_state,
                a.negative_state
            ));
        }
        out.push('\n');
        out.push_str(&unpaired_attractors_section(&attractors, &pairings));
        out.push_str(&pairing_dismissals_section(&attractors, &dismissals));
    }

    if want_stressors {
        out.push_str("## Stressors\n");
        out.push_str("| id | shortname | description | attractor_id |\n");
        out.push_str("|---|---|---|---|\n");
        for s in &stressors {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                s.id, s.shortname, s.description, s.attractor_id
            ));
        }
        out.push('\n');
    }

    if want_purposes {
        out.push_str("## Purposes\n");
        out.push_str("| id | description | attractor_id | naive_change | outcomes |\n");
        out.push_str("|---|---|---|---|---|\n");
        for p in &purposes {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                p.id, p.description, p.attractor_id, p.naive_change, p.outcomes
            ));
        }
        out.push('\n');
    }

    if want_terminology {
        out.push_str("## Terminology\n");
        out.push_str("| term | definition |\n");
        out.push_str("|---|---|\n");
        for t in &terms {
            out.push_str(&format!("| {} | {} |\n", t.term, t.definition));
        }
        out.push('\n');
    }

    if want_personas {
        out.push_str("## Personas\n");
        if personas.is_empty() {
            out.push_str("none\n");
        } else {
            for p in &personas {
                out.push_str(&format!("- {} (role: {})\n", p.name, p.role));
            }
        }
        out.push('\n');
        out.push_str(&persona_instantiation_section(&personas));
    }

    if matches!(skill_name, "stressor-walk" | "purpose-walk") {
        let unrecorded = forces_without_proposer(&dir, &stressors, &purposes);
        if let Some(section) = provenance_section(unrecorded) {
            out.push_str(&section);
        }
    }

    if want_nkp {
        out.push_str("## NKP Summary\n");
        out.push_str(&format!("N={}, K={}, K/N={:.2}\n", n, k, k_per_n));
        out.push('\n');
    }

    if want_defense {
        out.push_str(&defense_summary_section(&dir)?);
    }

    if skill_name == "integrate" {
        out.push_str(&worktree_branches_section(cfg));
    }

    crate::skills::guru::inject_for_skill(skill_name, &out)
}

/// `## Persona instantiation`: what backs each persona (model, vendor family,
/// standing, context) plus advisory notes. Empty when there are no personas.
fn persona_instantiation_section(personas: &[crate::storage::personas::Persona]) -> String {
    if personas.is_empty() {
        return String::new();
    }
    fn cell(v: &Option<String>) -> &str {
        v.as_deref().filter(|v| !v.is_empty()).unwrap_or("—")
    }
    let mut out = String::from("## Persona instantiation\n");
    out.push_str("| name | model | vendor_family | standing | context |\n");
    out.push_str("|---|---|---|---|---|\n");
    for p in personas {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            p.name,
            cell(&p.model),
            cell(&p.vendor_family),
            cell(&p.standing),
            cell(&p.context)
        ));
    }
    out.push('\n');
    if !personas
        .iter()
        .any(|p| p.standing.as_deref() == Some("devil's-advocate"))
    {
        out.push_str(
            "No persona has the standing `devil's-advocate`; give one persona that standing \
             (`residual update persona --name <name> --standing devil's-advocate`).\n",
        );
    }
    if personas
        .iter()
        .any(|p| p.context.as_deref() != Some("isolated"))
    {
        out.push_str(
            "Some personas run inline or have no context set; run each as an isolated subagent \
             and record it (`residual update persona --name <name> --context isolated`).\n",
        );
    }
    out.push('\n');
    out
}

/// Unmerged per-worktree metadata branches with a merge hint each.
///
/// Empty when the sidecar is disabled, nothing is unmerged, or git listing
/// fails — `skill data` must keep working outside a healthy repo.
fn worktree_branches_section(cfg: &Config) -> String {
    use crate::storage::git_sidecar::{worktree_branches, SidecarConfig};

    let Ok(sidecar) = SidecarConfig::from_config_file(&cfg.config_path) else {
        return String::new();
    };
    if !sidecar.enabled {
        return String::new();
    }
    let Ok(branches) = worktree_branches(&cfg.repo_root, &sidecar) else {
        return String::new();
    };
    let unmerged: Vec<_> = branches.iter().filter(|b| !b.merged).collect();
    if unmerged.is_empty() {
        return String::new();
    }
    let mut out = String::from("## Unmerged worktree metadata branches\n");
    for b in unmerged {
        out.push_str(&format!(
            "- `{}` (base `{}`) — merge with `residual branch merge-worktree {}`\n",
            b.branch, b.base, b.worktree
        ));
    }
    out.push('\n');
    out
}

/// Pole cell for the attractor table, derived from pairings.csv:
/// `north · AP-01 · <dimension>`, or `—` when unpaired.
fn pole_cell(pairings: &[crate::storage::pairings::Pairing], attractor_id: &str) -> String {
    match crate::structure::analysis::pairings::pole_of(pairings, attractor_id) {
        Some(at) => format!(
            "{} · {} · {}",
            at.pole.as_str(),
            at.pairing.id,
            at.pairing.dimension
        ),
        None => "—".to_string(),
    }
}

/// Unpaired attractors as pairing candidates. Empty when every attractor is
/// paired or there are none.
fn unpaired_attractors_section(
    attractors: &[crate::storage::attractors::Attractor],
    pairings: &[crate::storage::pairings::Pairing],
) -> String {
    let unpaired: Vec<_> = attractors
        .iter()
        .filter(|a| crate::structure::analysis::pairings::pole_of(pairings, &a.id).is_none())
        .collect();
    if unpaired.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "## Unpaired attractors\n\
         Candidates for a pairing when another attractor describes the opposite extreme of one condition; pairing is optional.\n",
    );
    for a in unpaired {
        out.push_str(&format!("- {} {}\n", a.id, a.name));
    }
    out.push('\n');
    out
}

/// Dismissed candidate pairings, plus a revisit note for any attractor whose
/// slot-taken dismissals reach the threshold. Empty when nothing was dismissed.
/// Stressors and purposes with no provenance row, or a row whose `proposed_by`
/// is empty. An absent provenance.csv counts every force.
fn forces_without_proposer(
    dir: &std::path::Path,
    stressors: &[crate::storage::stressors::Stressor],
    purposes: &[crate::storage::purposes::Purpose],
) -> usize {
    let rows = crate::storage::provenance::load(dir).unwrap_or_default();
    let has_proposer = |id: &str| {
        rows.iter()
            .any(|r| r.force_id == id && !r.proposed_by.trim().is_empty())
    };
    stressors.iter().filter(|s| !has_proposer(&s.id)).count()
        + purposes.iter().filter(|p| !has_proposer(&p.id)).count()
}

/// `## Provenance` note for the walks; `None` when every force has a proposer.
fn provenance_section(unrecorded: usize) -> Option<String> {
    if unrecorded == 0 {
        return None;
    }
    let who = if unrecorded == 1 {
        "1 force has no recorded proposer".to_string()
    } else {
        format!("{unrecorded} forces have no recorded proposer")
    };
    Some(format!(
        "## Provenance\n{who}. Pass `--proposed-by <mind>` (and `--approved-by`, `--persona`) when adding forces; \
         record it later with `residual update provenance --force <shortname> --proposed-by <mind>`.\n\n"
    ))
}

fn pairing_dismissals_section(
    attractors: &[crate::storage::attractors::Attractor],
    dismissals: &[crate::storage::pairing_dismissals::Dismissal],
) -> String {
    use crate::structure::analysis::pairings::{revisit_candidates, slot_taken_count};
    if dismissals.is_empty() {
        return String::new();
    }
    let label = |id: &str| match attractors.iter().find(|a| a.id == id) {
        Some(a) => format!("{} {}", a.id, a.name),
        None => id.to_string(),
    };
    let mut out = String::from("## Pairing dismissals\n");
    out.push_str("| north | south | reason |\n");
    out.push_str("|---|---|---|\n");
    for d in dismissals {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            label(&d.north_attractor_id),
            label(&d.south_attractor_id),
            d.reason.as_str()
        ));
    }
    out.push('\n');
    let revisit = revisit_candidates(dismissals);
    for id in &revisit {
        out.push_str(&format!(
            "> **Revisit:** {} has {} slot-taken dismissals; the one-pairing limit may be hiding a second dimension for it.\n",
            label(id),
            slot_taken_count(dismissals, id)
        ));
    }
    if !revisit.is_empty() {
        out.push('\n');
    }
    out
}

fn defense_summary_section(residual_dir: &std::path::Path) -> Result<String> {
    let meta_stressors =
        crate::storage::defense::meta_stressors::load(residual_dir).unwrap_or_default();

    let mut out = String::from("## Defense ledger summary\n\n");
    out.push_str(
        "Defense-layer meta forces and artifacts — isolated from the main ledger (MS-/MA-/MP-). \
         Route only vetted `defense/pitches/` artifacts to hostile channels; block raw walk internals.\n\n",
    );
    out.push_str("### Meta-stressors\n");
    if meta_stressors.is_empty() {
        out.push_str("none\n");
    } else {
        out.push_str("| shortname | description |\n");
        out.push_str("|---|---|\n");
        for s in &meta_stressors {
            out.push_str(&format!("| {} | {} |\n", s.shortname, s.description));
        }
    }
    out.push('\n');
    Ok(out)
}

fn bootstrap_status_section(
    n_attractors: usize,
    n_stressors: usize,
    n_purposes: usize,
) -> Option<String> {
    let mut issues: Vec<String> = Vec::new();
    if n_attractors == 0 {
        issues.push("0 attractors".to_string());
    }
    if n_stressors == 0 {
        issues.push("0 stressors".to_string());
    }
    if n_purposes == 0 {
        issues.push("0 purposes".to_string());
    }
    if n_attractors > n_stressors && n_stressors > 0 {
        issues.push(format!(
            "{n_attractors} attractor(s) but only {n_stressors} stressor(s) — stress space underexplored"
        ));
    }

    if issues.is_empty() {
        return None;
    }

    let mut out = String::from("## Bootstrap Required\n\n");
    out.push_str("Ledger is uninitialized or underspecified:\n");
    for issue in &issues {
        out.push_str(&format!("- {issue}\n"));
    }
    out.push_str(
        "\n**Do not begin skill analysis until the three primitives exist.**\n\n\
         **Attractor** — A recurring *system state*, not a mission statement. \
         Describe two sides of the same coin: what the system does when healthy (`positive_state`) \
         and what it looks like when broken (`negative_state`). \
         One attractor per stable behavioral mode — do not bundle multiple concerns. \
         If the description lists distinct goals joined by \"and\", it is probably several attractors.\n\n\
         **Stressors** — Forces that push the system from the positive attractor toward the negative. \
         Coherence matters, not likelihood. \
         Archaeological source: `git log --stat --oneline | head -40` reveals wide-spanning commits \
         (component coupling the original architecture was naive to) and recurring churn on the same files \
         (rework the design did not anticipate). These stressors are already in the history.\n\n\
         **Purposes** — Behavioral contracts that must hold for the attractor to remain stable. \
         Each purpose is a feature or behavior that, if absent or broken, moves the system toward its \
         negative attractor state.\n\n\
         ### Bootstrapping steps (Socratic — propose each for approval before `residual add`)\n\n\
         1. Ask the user to describe the core system capability. Separate the healthy state from the \
         broken state — that is the attractor. Do not write a mission statement.\n\
         2. Run `git log --stat --oneline | head -40` to surface architectural complexity signals.\n\
         3. Present the proposed attractor (positive + negative state) for user approval before \
         `residual add attractor`.\n\
         4. Elicit stressors from archaeological evidence and user discussion; propose each before recording.\n\
         5. Derive purposes from the attractor positive state; propose each before recording.\n\n",
    );
    Some(out)
}

/// Socratic verify guidance: strict → fix with operator first; else note and proceed.
fn verify_status_section(cfg: &Config) -> Result<String> {
    let outcome_violations = crate::verify::check_outcomes(cfg).unwrap_or_default();
    let link_violations = crate::verify::check_links(cfg).unwrap_or_default();
    let total = outcome_violations.len() + link_violations.len();
    let strict = cfg.validation.strict;

    let mut out = String::new();
    out.push_str("## Verify status\n");
    out.push_str(&format!(
        "Policy: `super_strict` / validation.strict = **{}**\n\n",
        strict
    ));

    if total == 0 {
        out.push_str("Ledger checks passed. Proceed Socratically with the skill.\n\n");
        return Ok(out);
    }

    out.push_str(&format!(
        "**{total}** verify finding(s) ({} outcome, {} link):\n",
        outcome_violations.len(),
        link_violations.len()
    ));
    for v in outcome_violations.iter().take(8) {
        out.push_str(&format!(
            "- outcome [{}] {}: {} — {}\n",
            v.source, v.id, v.outcome_str, v.reason
        ));
    }
    for v in link_violations.iter().take(8) {
        out.push_str(&format!("- link [{}] {}: {}\n", v.source, v.id, v.message));
    }
    if total > 16 {
        out.push_str(&format!(
            "- …and {} more (run `residual verify all`)\n",
            total - 16
        ));
    }
    out.push('\n');

    if strict {
        out.push_str(
            "**Strict mode — fix before analysis.** Work Socratically with the operator: \
             propose concrete `residual add` / edits that clear these findings, wait for approval, \
             re-run `residual verify all`, then continue the skill. Do not invent architecture on a broken baseline.\n\n",
        );
    } else {
        out.push_str(
            "**Advisory mode — note and proceed.** Surface these findings to the operator, then jump into the skill. \
             Repair when ready; capture is not blocked. Still Socratic: gather freely, modify only with approval.\n\n",
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::storage::{format, stressors};
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    #[test]
    fn build_naive_draft_includes_purposes_section() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = build(&cfg, "naive-draft").unwrap();
        assert!(
            out.contains("## Purposes"),
            "naive-draft context must include Purposes"
        );
    }

    #[test]
    fn build_naive_draft_excludes_stressors_section() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = build(&cfg, "naive-draft").unwrap();
        assert!(
            !out.contains("## Stressors"),
            "naive-draft context must not include Stressors"
        );
    }

    #[test]
    fn build_unknown_skill_returns_all_sections() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = build(&cfg, "unknown-skill").unwrap();
        assert!(
            out.contains("## Purposes"),
            "unknown skill should include Purposes"
        );
        assert!(
            out.contains("## Stressors"),
            "unknown skill should include Stressors"
        );
        assert!(
            out.contains("## Attractors"),
            "unknown skill should include Attractors"
        );
    }

    // RED TEST: documents flaw — N in context.rs counts all entities (attractors+stressors+purposes)
    // but NKP N should be unique components. The matrix::NkpMatrix::n() counts stressors+components.
    // This test fails until the N computation in context.rs is corrected.
    #[test]
    fn nkp_summary_n_reflects_components_not_entity_count() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        format::append_lexicon(
            dir.path(),
            crate::structure::definition::lexicon::Term {
                term: "auth".into(),
                definition: "authentication".into(),
                domain: "".into(),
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
                attractor_id: "".to_string(),
                naive_change: "none".to_string(),
                outcomes: "system handles auth".to_string(),
            },
        )
        .unwrap();
        crate::storage::residues::append(
            dir.path(),
            crate::structure::analysis::residues::Residue::coupling("R-01", "S-01", "auth"),
        )
        .unwrap();
        crate::storage::residues::append(
            dir.path(),
            crate::structure::analysis::residues::Residue::coupling("R-02", "S-01", "db"),
        )
        .unwrap();
        let out = build(&cfg, "integrate").unwrap();
        assert!(
            out.contains("N=3,") || out.contains("N=2,"),
            "expected N to reflect component+stressor count (2 or 3), got context: {}",
            &out[out.find("NKP").unwrap_or(0)..out.len().min(out.find("NKP").unwrap_or(0) + 80)]
        );
    }

    #[test]
    fn bootstrap_required_when_ledger_empty() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = build(&cfg, "naive-draft").unwrap();
        assert!(
            out.contains("## Bootstrap Required"),
            "empty ledger must emit bootstrap section"
        );
        assert!(out.contains("0 purposes"), "must flag missing purposes");
    }

    #[test]
    fn bootstrap_absent_when_ledger_populated() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        crate::storage::attractors::append(
            dir.path(),
            crate::structure::analysis::attractors::Attractor::new(
                "A-01",
                "healthy system",
                "system runs",
                "system down",
            ),
        )
        .unwrap();
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".into(),
                shortname: "load".into(),
                description: "high load".into(),
                attractor_id: "A-01".into(),
                naive_change: "none".into(),
                outcomes: "system handles load".into(),
            },
        )
        .unwrap();
        crate::storage::purposes::append(
            dir.path(),
            crate::storage::purposes::Purpose {
                id: "P-01".into(),
                shortname: "serve".into(),
                description: "serve requests".into(),
                attractor_id: "A-01".into(),
                naive_change: "request handling".into(),
                outcomes: "system serves requests".into(),
            },
        )
        .unwrap();
        let out = build(&cfg, "naive-draft").unwrap();
        assert!(
            !out.contains("## Bootstrap Required"),
            "populated ledger must not emit bootstrap section"
        );
    }

    #[test]
    fn bootstrap_present_when_attractors_exceed_stressors() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        for i in 1..=2 {
            crate::storage::attractors::append(
                dir.path(),
                crate::structure::analysis::attractors::Attractor::new(
                    format!("A-0{i}"),
                    format!("state {i}"),
                    "up",
                    "down",
                ),
            )
            .unwrap();
        }
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".into(),
                shortname: "load".into(),
                description: "load".into(),
                attractor_id: "A-01".into(),
                naive_change: "none".into(),
                outcomes: "system handles load".into(),
            },
        )
        .unwrap();
        let out = build(&cfg, "integrate").unwrap();
        assert!(
            out.contains("## Bootstrap Required"),
            "attractors > stressors must emit bootstrap"
        );
        assert!(
            out.contains("underexplored"),
            "must flag underexplored stress space"
        );
    }

    #[test]
    fn build_includes_verify_status_strict_guidance() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        // Invalid outcome (no terminology) → findings under strict.
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test".to_string(),
                attractor_id: "".to_string(),
                naive_change: "none".to_string(),
                outcomes: "widget frobs blorple".to_string(),
            },
        )
        .unwrap();
        crate::storage::residues::append(
            dir.path(),
            crate::structure::analysis::residues::Residue::coupling("R-01", "S-01", "x"),
        )
        .unwrap();
        let out = build(&cfg, "purpose-walk").unwrap();
        assert!(
            out.contains("## Verify status"),
            "expected verify status section"
        );
        assert!(
            out.contains("Strict mode") || out.contains("fix before"),
            "strict config should instruct fix-before-analysis, got: {}",
            &out[..out.len().min(400)]
        );
    }

    #[test]
    fn build_stressor_walk_succeeds_without_personas() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        assert!(
            build(&cfg, "stressor-walk").is_ok(),
            "stressor-walk context should build even with zero personas recorded"
        );
    }

    // @stressor: phase-rigidity-assumption
    #[test]
    fn build_includes_fluent_capture_preamble() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = build(&cfg, "integrate").unwrap();
        assert!(
            out.contains("Fluent capture") || out.to_lowercase().contains("any phase"),
            "expected Fluent capture preamble in skill data context"
        );
    }

    // @stressor: software-only-zag
    #[test]
    fn build_includes_whole_system_reminder_for_relevant_skills() {
        for name in ["stressor-walk", "fmea", "integrate"] {
            let dir = tempdir().unwrap();
            let cfg = cfg_for(dir.path());
            let out = build(&cfg, name).unwrap();
            assert!(
                out.to_lowercase().contains("whole-system"),
                "{name} skill-data context should remind whole-system-residue"
            );
        }
    }

    #[test]
    fn build_includes_verify_status_advisory_when_not_strict() {
        let dir = tempdir().unwrap();
        let mut cfg = cfg_for(dir.path());
        cfg.validation.strict = false;
        stressors::append(
            dir.path(),
            stressors::Stressor {
                id: "S-01".to_string(),
                shortname: String::new(),
                description: "test".to_string(),
                attractor_id: "".to_string(),
                naive_change: "none".to_string(),
                outcomes: "widget frobs blorple".to_string(),
            },
        )
        .unwrap();
        crate::storage::residues::append(
            dir.path(),
            crate::structure::analysis::residues::Residue::coupling("R-01", "S-01", "x"),
        )
        .unwrap();
        let out = build(&cfg, "purpose-walk").unwrap();
        assert!(
            out.contains("Advisory mode") || out.contains("note and proceed"),
            "non-strict should advise note-and-proceed, got: {}",
            &out[..out.len().min(400)]
        );
    }

    #[test]
    fn build_defense_walk_includes_defense_summary_excludes_main_meta_bleed() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        std::fs::create_dir_all(residual.join("defense")).unwrap();
        std::fs::write(
            residual.join("defense/meta-stressors.csv"),
            "id,shortname,description\nMS-01,meta-only,Defense stressor\n",
        )
        .unwrap();
        std::fs::write(
            residual.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n\
S-01,main-only,Main ledger,,,A-01\n",
        )
        .unwrap();

        let cfg = cfg_for(&residual);
        let out = build(&cfg, "defense-walk").unwrap();
        assert!(
            out.contains("## Defense") || out.contains("defense summary") || out.contains("MS-01"),
            "defense-walk skill-data must include defense ledger summary"
        );
        assert!(
            !out.contains("main-only") && !out.contains("S-01"),
            "defense-walk must exclude main-only meta bleed from stressors section, got: {}",
            &out[..out.len().min(500)]
        );
    }

    fn seed_paired_ledger(dir: &std::path::Path) {
        for (id, name) in [
            ("A-01", "Powerful Model Availability"),
            ("A-02", "Decision Ownership"),
            ("A-03", "Context Window"),
        ] {
            crate::storage::attractors::append(
                dir,
                crate::storage::attractors::Attractor::new(id, name, "ok", "bad"),
            )
            .unwrap();
        }
        crate::storage::pairings::add(
            dir,
            "machine capability relative to the operator",
            "A-02",
            "A-01",
        )
        .unwrap();
    }

    #[test]
    fn attractor_table_shows_pole_from_pairings() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_paired_ledger(dir.path());
        let out = build(&cfg, "stressor-walk").unwrap();
        assert!(
            out.contains("| id | name | pole | positive_state | negative_state |"),
            "got {out}"
        );
        assert!(
            out.contains("| A-02 | Decision Ownership | north · AP-01 · machine capability relative to the operator |"),
            "got {out}"
        );
        assert!(
            out.contains("| A-01 | Powerful Model Availability | south · AP-01 · machine capability relative to the operator |"),
            "got {out}"
        );
        assert!(out.contains("| A-03 | Context Window | — |"), "got {out}");
        let attractors_csv = std::fs::read_to_string(dir.path().join("attractors.csv")).unwrap();
        assert!(
            !attractors_csv.contains("north") && !attractors_csv.contains("AP-01"),
            "poles live only in pairings.csv"
        );
    }

    #[test]
    fn unpaired_attractors_listed_as_candidates() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_paired_ledger(dir.path());
        let out = build(&cfg, "purpose-walk").unwrap();
        let section = out
            .split("## Unpaired attractors")
            .nth(1)
            .expect("unpaired section present");
        let section = section.split("\n## ").next().unwrap_or(section);
        assert!(section.contains("A-03 Context Window"), "got {section}");
        assert!(
            !section.contains("A-01"),
            "paired attractors not listed: {section}"
        );
        assert!(
            section.contains("optional"),
            "pairing is optional: {section}"
        );
    }

    #[test]
    fn unpaired_section_absent_when_all_paired() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        for (id, name) in [
            ("A-01", "Powerful Model Availability"),
            ("A-02", "Decision Ownership"),
        ] {
            crate::storage::attractors::append(
                dir.path(),
                crate::storage::attractors::Attractor::new(id, name, "ok", "bad"),
            )
            .unwrap();
        }
        crate::storage::pairings::add(
            dir.path(),
            "machine capability relative to the operator",
            "A-02",
            "A-01",
        )
        .unwrap();
        let out = build(&cfg, "stressor-walk").unwrap();
        assert!(!out.contains("## Unpaired attractors"), "got {out}");
    }

    #[test]
    fn naive_draft_has_no_pole_column_or_unpaired_section() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_paired_ledger(dir.path());
        let out = build(&cfg, "naive-draft").unwrap();
        assert!(!out.contains("| pole |"));
        assert!(!out.contains("## Unpaired attractors"));
    }

    // S-76 worktree-metadata-split (rg-red)
    const SIDECAR_ON: &str = "format_version = \"v4\"\n[storage]\ngit_sidecar_enabled = true\n";
    const SIDECAR_OFF: &str = "format_version = \"v4\"\n[storage]\n";
    const WT_BRANCH: &str = "residual/metadata--wt-feat-wt";
    const WT_HEADING: &str = "## Unmerged worktree metadata branches";

    /// Repo with sidecar enabled, a trunk, and one worktree branch that has diverged.
    fn repo_with_unmerged_worktree_branch() -> (tempfile::TempDir, Config) {
        use crate::storage::git_sidecar::testutil::{git_ok, init_repo_with_commit};
        use crate::storage::git_sidecar::{
            persist_metadata_to_branch, read_sidecar_metadata, SidecarConfig,
        };

        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        init_repo_with_commit(&repo);
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(repo.join("residual/config.toml"), SIDECAR_ON).unwrap();
        let cfg = cfg_for(&repo.join("residual"));

        let sc = SidecarConfig::from_config_file(&cfg.config_path).unwrap();
        read_sidecar_metadata(&repo, &sc).unwrap(); // bootstraps trunk
        git_ok(&repo, &["branch", WT_BRANCH, &sc.branch]);
        let changed = tempdir().unwrap();
        std::fs::write(
            changed.path().join("stressors.csv"),
            "changed-in-worktree\n",
        )
        .unwrap();
        persist_metadata_to_branch(&repo, WT_BRANCH, changed.path(), "wt change").unwrap();
        (dir, cfg)
    }

    #[test]
    fn integrate_context_lists_unmerged_worktree_branches_with_a_merge_hint() {
        use crate::storage::git_sidecar::testutil::git_ok;
        let (_d, cfg) = repo_with_unmerged_worktree_branch();

        let out = build(&cfg, "integrate").unwrap();
        assert!(out.contains(WT_HEADING), "missing section in:\n{out}");
        let line = out
            .lines()
            .find(|l| l.contains(WT_BRANCH))
            .unwrap_or_else(|| panic!("no line naming {WT_BRANCH} in:\n{out}"));
        assert!(
            line.replace(WT_BRANCH, "").contains("residual/metadata"),
            "line must also name the base branch, got: {line}"
        );
        assert!(
            line.contains("residual branch merge-worktree feat-wt"),
            "line must carry the merge hint, got: {line}"
        );

        // Once merged into the base (fast-forward stand-in), the section disappears.
        git_ok(
            &cfg.repo_root,
            &["branch", "-f", "residual/metadata", WT_BRANCH],
        );
        let merged = build(&cfg, "integrate").unwrap();
        assert!(
            !merged.contains(WT_HEADING),
            "section must be omitted when nothing is unmerged, got:\n{merged}"
        );
    }

    #[test]
    fn worktree_section_is_omitted_when_sidecar_is_disabled_or_skill_is_not_integrate() {
        let (_d, cfg) = repo_with_unmerged_worktree_branch();
        assert!(build(&cfg, "integrate").unwrap().contains(WT_HEADING));
        assert!(
            !build(&cfg, "naive-draft").unwrap().contains(WT_HEADING),
            "only the integrate skill surfaces worktree branches"
        );

        std::fs::write(&cfg.config_path, SIDECAR_OFF).unwrap();
        assert!(
            !build(&cfg, "integrate").unwrap().contains(WT_HEADING),
            "sidecar disabled must omit the section"
        );
    }

    // persona-records: provenance note.
    fn seed_forces_without_provenance(dir: &std::path::Path) {
        for (id, short) in [("S-01", "one"), ("S-02", "two")] {
            stressors::append(
                dir,
                stressors::Stressor {
                    id: id.to_string(),
                    shortname: short.to_string(),
                    description: "d".to_string(),
                    attractor_id: "A-01".to_string(),
                    naive_change: "n".to_string(),
                    outcomes: String::new(),
                },
            )
            .unwrap();
        }
        crate::storage::purposes::append(
            dir,
            crate::storage::purposes::Purpose {
                id: "P-01".to_string(),
                shortname: "goal".to_string(),
                description: "d".to_string(),
                attractor_id: "A-01".to_string(),
                naive_change: "n".to_string(),
                outcomes: String::new(),
            },
        )
        .unwrap();
    }

    fn write_provenance_rows(dir: &std::path::Path, rows: &str) {
        std::fs::write(
            dir.join("provenance.csv"),
            format!("force_id,proposed_by,approved_by,personas\n{rows}"),
        )
        .unwrap();
    }

    #[test]
    fn walks_report_forces_with_no_recorded_proposer() {
        for skill in ["stressor-walk", "purpose-walk"] {
            let dir = tempdir().unwrap();
            let cfg = cfg_for(dir.path());
            seed_forces_without_provenance(dir.path());
            // S-01 recorded; S-02 has a row with empty proposer; P-01 has no row.
            write_provenance_rows(dir.path(), "S-01,claude,operator,\nS-02,,operator,\n");
            let out = build(&cfg, skill).unwrap();
            assert!(out.contains("## Provenance"), "{skill}: got {out}");
            assert!(
                out.contains("2 forces have no recorded proposer"),
                "{skill}: got {out}"
            );
        }
    }

    #[test]
    fn walks_count_every_force_when_provenance_csv_is_absent() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_forces_without_provenance(dir.path());
        let out = build(&cfg, "stressor-walk").unwrap();
        assert!(
            out.contains("3 forces have no recorded proposer"),
            "got {out}"
        );
    }

    #[test]
    fn provenance_note_is_omitted_once_every_proposer_is_recorded() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        seed_forces_without_provenance(dir.path());
        let before = build(&cfg, "stressor-walk").unwrap();
        assert!(before.contains("## Provenance"), "precondition: {before}");
        write_provenance_rows(
            dir.path(),
            "S-01,claude,operator,\nS-02,claude,operator,\nP-01,operator,operator,\n",
        );
        for skill in ["stressor-walk", "purpose-walk"] {
            let out = build(&cfg, skill).unwrap();
            assert!(!out.contains("## Provenance"), "{skill}: got {out}");
            assert!(!out.contains("no recorded proposer"), "{skill}: got {out}");
        }
    }

    // persona-instantiation: table and notes.
    fn section(out: &str, heading: &str) -> String {
        let Some(start) = out.find(heading) else {
            return String::new();
        };
        let rest = &out[start..];
        match rest[heading.len()..].find("\n## ") {
            Some(end) => rest[..heading.len() + end].to_string(),
            None => rest.to_string(),
        }
    }

    /// Non-table, non-heading lines of a section: the advisory notes.
    fn note_lines(section: &str) -> Vec<String> {
        section
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty() && !l.starts_with('|'))
            .map(|l| l.to_string())
            .collect()
    }

    fn add_instantiated_persona(
        dir: &std::path::Path,
        name: &str,
        fields: Option<(&str, &str, &str, &str)>,
    ) {
        let mut persona = crate::storage::personas::Persona {
            name: name.to_string(),
            role: "r".to_string(),
            ..Default::default()
        };
        if let Some((model, family, standing, context)) = fields {
            persona.model = Some(model.to_string());
            persona.vendor_family = Some(family.to_string());
            persona.standing = Some(standing.to_string());
            persona.context = Some(context.to_string());
        }
        crate::storage::personas::create(dir, persona).unwrap();
    }

    /// Persona files written directly so these tests do not depend on `create`.
    fn write_persona_file(dir: &std::path::Path, name: &str, extra_front_matter: &str) {
        std::fs::create_dir_all(dir.join("personas")).unwrap();
        std::fs::write(
            dir.join("personas").join(format!("{name}.md")),
            format!("---\nrole: \"r\"\nconcerns: \"\"\ndesires: \"\"\n{extra_front_matter}---\n"),
        )
        .unwrap();
    }

    #[test]
    fn stressor_walk_lists_persona_instantiation_table_with_dashes_for_unset() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        write_persona_file(
            dir.path(),
            "alice",
            "model: \"opus\"\nvendor_family: \"anthropic\"\nstanding: \"devil's-advocate\"\ncontext: \"isolated\"\n",
        );
        write_persona_file(dir.path(), "bob", "");
        let out = build(&cfg, "stressor-walk").unwrap();
        let sec = section(&out, "## Persona instantiation");
        assert!(!sec.is_empty(), "missing section, got {out}");
        assert!(
            sec.contains("| name | model | vendor_family | standing | context |"),
            "got {sec}"
        );
        assert!(
            sec.contains("| alice | opus | anthropic | devil's-advocate | isolated |"),
            "got {sec}"
        );
        assert!(sec.contains("| bob | — | — | — | — |"), "got {sec}");
    }

    #[test]
    fn instantiation_notes_ask_for_devils_advocate_when_none_has_the_standing() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        write_persona_file(
            dir.path(),
            "alice",
            "standing: \"skeptic\"\ncontext: \"isolated\"\n",
        );
        let out = build(&cfg, "stressor-walk").unwrap();
        let notes = note_lines(&section(&out, "## Persona instantiation"));
        assert!(
            notes.iter().any(|l| l.contains("devil's-advocate")),
            "got {notes:?}"
        );
        assert!(
            !notes.iter().any(|l| l.contains("isolated subagent")),
            "all personas isolated, got {notes:?}"
        );
    }

    #[test]
    fn instantiation_notes_ask_for_isolated_subagents_when_context_inline_or_unset() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        write_persona_file(
            dir.path(),
            "alice",
            "standing: \"devil's-advocate\"\ncontext: \"isolated\"\n",
        );
        write_persona_file(dir.path(), "bob", "context: \"inline\"\n");
        write_persona_file(dir.path(), "carol", "");
        let out = build(&cfg, "stressor-walk").unwrap();
        let notes = note_lines(&section(&out, "## Persona instantiation"));
        assert!(
            notes.iter().any(|l| l.contains("isolated subagent")),
            "got {notes:?}"
        );
        assert!(
            !notes.iter().any(|l| l.contains("devil's-advocate")),
            "alice has the standing, got {notes:?}"
        );
    }

    #[test]
    fn instantiation_has_no_notes_when_covered() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        add_instantiated_persona(
            dir.path(),
            "alice",
            Some(("opus", "anthropic", "devil's-advocate", "isolated")),
        );
        let out = build(&cfg, "stressor-walk").unwrap();
        let sec = section(&out, "## Persona instantiation");
        assert!(!sec.is_empty(), "missing section, got {out}");
        assert!(note_lines(&sec).is_empty(), "got {sec}");
    }

    #[test]
    fn provenance_section_counts_and_is_silent_at_zero() {
        assert_eq!(provenance_section(0), None);
        let one = provenance_section(1).unwrap();
        assert!(
            one.contains("1 force has no recorded proposer"),
            "got {one}"
        );
        let many = provenance_section(4).unwrap();
        assert!(many.starts_with("## Provenance\n"), "got {many}");
        assert!(
            many.contains("4 forces have no recorded proposer"),
            "got {many}"
        );
        assert!(many.contains("--proposed-by"), "got {many}");
    }
}

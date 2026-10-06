// @component: skills-guru
//! Skills guru — embedded snippet registry keyed by topic.

use anyhow::Result;

pub const TOPIC_ATTRACTORS: &str = "attractors";
pub const TOPIC_STRESSORS: &str = "stressors";
pub const TOPIC_PURPOSES: &str = "purposes";
pub const TOPIC_PERSONAS: &str = "personas";
pub const TOPIC_WHOLE_SYSTEM_RESIDUE: &str = "whole-system-residue";
pub const TOPIC_WALK_REMINDER: &str = "walk-reminder";
pub const TOPIC_ERGODIC_BOUNDARY: &str = "ergodic-boundary";
pub const TOPIC_PAIRINGS: &str = "pairings";
pub const TOPIC_LEDGER: &str = "ledger";

const SNIPPET_ATTRACTORS: &str = include_str!("snippets/attractors.md");
const SNIPPET_STRESSORS: &str = include_str!("snippets/stressors.md");
const SNIPPET_PURPOSES: &str = include_str!("snippets/purposes.md");
const SNIPPET_PERSONAS: &str = include_str!("snippets/personas.md");
const SNIPPET_WHOLE_SYSTEM_RESIDUE: &str = include_str!("snippets/whole-system-residue.md");
const SNIPPET_WALK_REMINDER: &str = include_str!("snippets/walk-reminder.md");
const SNIPPET_ERGODIC_BOUNDARY: &str = include_str!("snippets/ergodic-boundary.md");
const SNIPPET_PAIRINGS: &str = include_str!("snippets/pairings.md");

/// Guru block for a topic, if any.
pub fn block_for_topic(topic: &str) -> Option<&'static str> {
    match topic {
        TOPIC_ATTRACTORS => Some(SNIPPET_ATTRACTORS),
        TOPIC_STRESSORS => Some(SNIPPET_STRESSORS),
        TOPIC_PURPOSES => Some(SNIPPET_PURPOSES),
        TOPIC_PERSONAS => Some(SNIPPET_PERSONAS),
        TOPIC_WHOLE_SYSTEM_RESIDUE => Some(SNIPPET_WHOLE_SYSTEM_RESIDUE),
        TOPIC_WALK_REMINDER => Some(SNIPPET_WALK_REMINDER),
        TOPIC_ERGODIC_BOUNDARY => Some(SNIPPET_ERGODIC_BOUNDARY),
        TOPIC_PAIRINGS => Some(SNIPPET_PAIRINGS),
        // Shared with SKILL.md files that carry `{{shared:ledger}}`.
        TOPIC_LEDGER => Some(crate::skills::shared::LEDGER),
        _ => None,
    }
}

/// Topics whose guru blocks attach to a skill's skill-data output.
pub fn topics_for_skill(skill_name: &str) -> &'static [&'static str] {
    match skill_name {
        "purpose-walk" => &[
            TOPIC_ATTRACTORS,
            TOPIC_PAIRINGS,
            TOPIC_PURPOSES,
            TOPIC_ERGODIC_BOUNDARY,
        ],
        "stressor-walk" => &[
            TOPIC_ATTRACTORS,
            TOPIC_PAIRINGS,
            TOPIC_STRESSORS,
            TOPIC_PURPOSES,
            TOPIC_PERSONAS,
            TOPIC_WHOLE_SYSTEM_RESIDUE,
            TOPIC_ERGODIC_BOUNDARY,
        ],
        "naive-draft" => &[TOPIC_PURPOSES, TOPIC_ERGODIC_BOUNDARY],
        "integrate" => &[
            TOPIC_ATTRACTORS,
            TOPIC_PAIRINGS,
            TOPIC_STRESSORS,
            TOPIC_PURPOSES,
            TOPIC_WHOLE_SYSTEM_RESIDUE,
            TOPIC_ERGODIC_BOUNDARY,
        ],
        "fmea" | "atam" => &[
            TOPIC_ATTRACTORS,
            TOPIC_PAIRINGS,
            TOPIC_STRESSORS,
            TOPIC_PURPOSES,
            TOPIC_PERSONAS,
            TOPIC_WHOLE_SYSTEM_RESIDUE,
            TOPIC_ERGODIC_BOUNDARY,
        ],
        _ => &[
            TOPIC_ATTRACTORS,
            TOPIC_PAIRINGS,
            TOPIC_STRESSORS,
            TOPIC_PURPOSES,
            TOPIC_PERSONAS,
            TOPIC_WHOLE_SYSTEM_RESIDUE,
            TOPIC_ERGODIC_BOUNDARY,
            TOPIC_LEDGER,
        ],
    }
}

/// Inject guru blocks into skill-data context for the given skill.
pub fn inject_for_skill(skill_name: &str, context: &str) -> Result<String> {
    let topics = topics_for_skill(skill_name);
    if topics.is_empty() {
        return Ok(context.to_string());
    }

    let mut out = context.to_string();
    out.push_str("\n## Guru\n\n");
    for (i, topic) in topics.iter().enumerate() {
        if let Some(block) = block_for_topic(topic) {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!("### {topic}\n\n"));
            out.push_str(block);
            if !block.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    Ok(out)
}

/// Token estimate for guru blocks attached to a skill.
pub fn token_estimate_for_skill(skill_name: &str) -> usize {
    topics_for_skill(skill_name)
        .iter()
        .filter_map(|topic| block_for_topic(topic))
        .map(crate::skills::estimate_tokens)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::skills::context;
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    #[test]
    fn stressor_walk_skill_data_contains_guru_whole_system_block() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = context::build(&cfg, "stressor-walk").unwrap();
        assert!(
            out.contains("## Guru") || out.contains("whole-system-residue"),
            "stressor-walk skill-data must include guru block for whole-system-residue topic"
        );
        let block = block_for_topic(TOPIC_WHOLE_SYSTEM_RESIDUE);
        assert!(
            block.is_some(),
            "guru registry must define whole-system-residue topic"
        );
    }

    #[test]
    fn naive_draft_skill_data_excludes_stressor_only_guru_blocks() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = context::build(&cfg, "naive-draft").unwrap();
        assert!(
            !out.contains("## Stressors") && !out.contains("stressor-walk guru"),
            "naive-draft must exclude stressor-only guru blocks"
        );
        if let Some(block) = block_for_topic("stressors") {
            assert!(
                !out.contains(block),
                "naive-draft context must not contain stressors guru snippet"
            );
        }
    }

    #[test]
    fn stressor_walk_skill_data_contains_ergodic_boundary_block() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = context::build(&cfg, "stressor-walk").unwrap();
        assert!(
            out.contains("ergodic-boundary"),
            "stressor-walk skill-data must include the ergodic-boundary guru topic"
        );
        let block = block_for_topic(TOPIC_ERGODIC_BOUNDARY);
        assert!(
            block.is_some(),
            "guru registry must define ergodic-boundary topic"
        );
        assert!(block.unwrap().contains("component dynamic"));
    }

    #[test]
    fn skill_list_includes_guru_token_estimate() {
        let estimate = token_estimate_for_skill("stressor-walk");
        assert!(
            estimate > 0,
            "skill list must report non-zero guru token estimate for stressor-walk"
        );
        let list = crate::skills::list_all_text();
        assert!(
            list.contains("guru") || list.contains("GURU") || list.contains("+guru"),
            "skill list output must include guru token estimate column or suffix"
        );
    }

    #[test]
    fn pairings_block_covers_poles_dimension_and_dismissal() {
        let block = block_for_topic(TOPIC_PAIRINGS).expect("guru must define pairings topic");
        for word in [
            "pole",
            "dimension",
            "pairing",
            "valence",
            "residual add pairing",
            "residual dismiss pairing",
        ] {
            assert!(block.contains(word), "pairings block must mention '{word}'");
        }
    }

    #[test]
    fn ledger_block_is_the_shared_fragment() {
        assert_eq!(
            block_for_topic(TOPIC_LEDGER),
            Some(crate::skills::shared::LEDGER)
        );
    }

    #[test]
    fn walk_and_review_skills_attach_pairings_topic() {
        for skill in ["stressor-walk", "purpose-walk", "integrate", "fmea", "atam"] {
            assert!(
                topics_for_skill(skill).contains(&TOPIC_PAIRINGS),
                "{skill} must attach the pairings guru topic"
            );
        }
        assert!(!topics_for_skill("naive-draft").contains(&TOPIC_PAIRINGS));
    }

    /// The ledger fragment reaches every skill exactly once: through its
    /// SKILL.md marker, or else through the guru.
    #[test]
    fn ledger_topic_attaches_only_where_skill_md_lacks_it() {
        for (name, content, _) in crate::skills::SKILLS {
            let in_skill_md = content.contains(crate::skills::shared::LEDGER_MARKER);
            assert_eq!(
                topics_for_skill(name).contains(&TOPIC_LEDGER),
                !in_skill_md,
                "{name}: ledger via SKILL.md={in_skill_md}"
            );
        }
    }

    #[test]
    fn stressor_walk_skill_data_contains_pairings_block() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        let out = context::build(&cfg, "stressor-walk").unwrap();
        assert!(out.contains("### pairings"), "got {out}");
    }
}

// @component: skills-phases
use crate::config::Config;
use anyhow::{Context, Result};

pub mod context;
pub mod defense_walk;
pub mod guru;
pub mod hooks;
pub mod install;
pub mod installer;
pub mod persona_instantiation;
pub mod personas;
pub mod phases;
// Modeled component (actual in the ledger) not yet wired into the CLI.
#[allow(dead_code)]
pub mod research;
pub mod shared;

pub const SKILLS: &[(&str, &str, u32)] = &[
    (
        "framework",
        include_str!("definitions/framework/SKILL.md"),
        0,
    ),
    (
        "purpose-walk",
        include_str!("definitions/purpose_walk/SKILL.md"),
        0,
    ),
    (
        "naive-draft",
        include_str!("definitions/naive_draft/SKILL.md"),
        0,
    ),
    (
        "stressor-walk",
        include_str!("definitions/stressor_walk/SKILL.md"),
        0,
    ),
    (
        "integrate",
        include_str!("definitions/integrate/SKILL.md"),
        0,
    ),
    ("fmea", include_str!("definitions/fmea/SKILL.md"), 0),
    ("atam", include_str!("definitions/atam/SKILL.md"), 0),
    (
        "tdd-implement",
        include_str!("definitions/tdd_implement/SKILL.md"),
        0,
    ),
    (
        "defense-walk",
        include_str!("definitions/defense_walk/SKILL.md"),
        0,
    ),
];

pub fn find(name: &str) -> Option<(&'static str, u32)> {
    SKILLS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, content, version)| (*content, *version))
}

/// Skill body as served by `skill show`, with shared fragments expanded.
pub fn rendered(name: &str) -> Option<String> {
    find(name).map(|(content, _)| shared::render(content))
}

pub fn show(name: &str, version_only: bool) -> Result<()> {
    let (_, version) = find(name).with_context(|| format!("skill '{}' not found", name))?;
    if version_only {
        println!("{}", version);
    } else {
        print!("{}", rendered(name).unwrap_or_default());
    }
    Ok(())
}

pub fn data(cfg: &Config, name: &str) -> Result<()> {
    // Verify the skill exists first
    if find(name).is_none() {
        anyhow::bail!("skill '{}' not found", name);
    }
    let output = context::build(cfg, name)?;
    print!("{}", output);
    Ok(())
}

pub fn list_all() -> Result<()> {
    print!("{}", list_all_text());
    Ok(())
}

pub(crate) fn list_all_text() -> String {
    let mut out = String::new();
    out.push_str(
        "Skills are selectable analytical lenses (a-la-carte) — invoke only the steps your workflow needs.\n\n"
    );
    out.push_str(&format!(
        "{:<20} {:>7}  {:>12}  {:>10}\n",
        "SKILL", "VERSION", "TOKENS (~)", "GURU (~)"
    ));
    out.push_str(&format!("{}\n", "-".repeat(58)));
    for (name, content, version) in SKILLS {
        let tokens = estimate_tokens(&shared::render(content));
        let guru = guru::token_estimate_for_skill(name);
        if guru > 0 {
            out.push_str(&format!(
                "{:<20} {:>7}  {:>12}  +guru {:>4}\n",
                name, version, tokens, guru
            ));
        } else {
            out.push_str(&format!(
                "{:<20} {:>7}  {:>12}  {:>10}\n",
                name, version, tokens, guru
            ));
        }
    }
    out
}

/// Rough token estimate: ~0.75 tokens per character (conservative)
pub fn estimate_tokens(content: &str) -> usize {
    (content.len() as f64 * 0.75) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_purpose_walk_returns_some_with_title() {
        let result = find("purpose-walk");
        assert!(result.is_some(), "expected Some for 'purpose-walk'");
        let (content, _version) = result.unwrap();
        assert!(
            content.contains("Purpose Walk"),
            "expected 'Purpose Walk' in content, got: {}",
            &content[..content.len().min(200)]
        );
    }

    #[test]
    fn find_nonexistent_returns_none() {
        assert!(find("nonexistent-skill").is_none());
    }

    #[test]
    fn estimate_tokens_empty_string() {
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn estimate_tokens_hello_world() {
        // "hello world" = 11 chars → 11 * 0.75 = 8
        let tokens = estimate_tokens("hello world");
        assert!(
            (6..=10).contains(&tokens),
            "expected ~8 tokens (±2), got {}",
            tokens
        );
    }

    #[test]
    fn all_skills_present() {
        let names: Vec<&str> = SKILLS.iter().map(|(n, _, _)| *n).collect();
        for expected in &[
            "framework",
            "purpose-walk",
            "naive-draft",
            "stressor-walk",
            "integrate",
            "fmea",
            "atam",
            "tdd-implement",
            "defense-walk",
        ] {
            assert!(names.contains(expected), "missing skill: {}", expected);
        }
        assert_eq!(SKILLS.len(), 9, "expected exactly 9 skills");
    }

    // @stressor: ceremony-lockout
    #[test]
    fn list_all_text_marks_skills_as_selectable_steps() {
        let text = list_all_text().to_lowercase();
        assert!(
            text.contains("selectable") || text.contains("a-la-carte") || text.contains("lens"),
            "skill list should communicate a-la-carte / selectable-lens nature, got: {}",
            &text[..text.len().min(200)]
        );
    }

    // @stressor: phase-rigidity-assumption
    #[test]
    fn purpose_walk_content_describes_analytical_lens() {
        let (content, _version) = find("purpose-walk").unwrap();
        let lower = content.to_lowercase();
        assert!(
            lower.contains("a-la-carte")
                || lower.contains("analytical lens")
                || lower.contains("optional"),
            "purpose-walk content should describe itself as an optional analytical lens"
        );
    }

    #[test]
    fn purpose_walk_content_uses_outcome_not_trait_terminology() {
        let (content, _version) = find("purpose-walk").unwrap();
        let lower = content.to_lowercase();
        assert!(
            lower.contains("outcome"),
            "expected 'outcome' terminology in purpose-walk content"
        );
        assert!(
            !lower.contains(" trait") && !lower.contains("traits"),
            "purpose-walk content must not use legacy 'trait' terminology"
        );
    }

    // @stressor: software-only-zag
    #[test]
    fn skill_content_reminds_whole_system_for_relevant_skills() {
        for name in ["stressor-walk", "fmea", "integrate"] {
            let (content, _version) = find(name).unwrap();
            assert!(
                content.to_lowercase().contains("whole-system"),
                "{name} skill content should remind whole-system-residue"
            );
        }
    }

    const LEDGER_SKILLS: &[&str] = &[
        "atam",
        "fmea",
        "integrate",
        "naive-draft",
        "purpose-walk",
        "stressor-walk",
    ];

    #[test]
    fn no_skill_hardcodes_ledger_line() {
        for (name, content, _) in SKILLS {
            assert!(
                !content.contains("- **Ledger** —"),
                "{name} SKILL.md must use {} instead of its own ledger line",
                shared::LEDGER_MARKER
            );
        }
    }

    #[test]
    fn skills_sharing_ledger_render_shared_fragment() {
        for name in LEDGER_SKILLS {
            let out = rendered(name).expect("skill exists");
            assert!(
                out.contains(shared::LEDGER.trim_end()),
                "{name} must render the shared ledger"
            );
            assert!(
                !out.contains("{{shared:"),
                "{name} left a marker unexpanded"
            );
        }
    }

    #[test]
    fn skill_versions_bumped_for_pairings() {
        let expected = [("atam", 4), ("fmea", 4), ("integrate", 5)];
        for (name, version) in expected {
            let (content, _) = find(name).expect("skill exists");
            assert_eq!(
                install::parse_version_from_front_matter(content),
                Some(version),
                "{name} version"
            );
        }
    }

    /// The walks gained persona-instantiation guidance after the pairings bump.
    #[test]
    fn skill_versions_bumped_for_persona_instantiation() {
        for (name, version) in [("stressor-walk", 7), ("purpose-walk", 6)] {
            let (content, _) = find(name).expect("skill exists");
            assert_eq!(
                install::parse_version_from_front_matter(content),
                Some(version),
                "{name} version"
            );
        }
    }

    /// Implementation guidance gained the one-module-per-component rule.
    #[test]
    fn implementation_skills_require_one_module_per_component() {
        for (name, version) in [("naive-draft", 5), ("tdd-implement", 1)] {
            let (content, _) = find(name).expect("skill exists");
            assert_eq!(
                install::parse_version_from_front_matter(content),
                Some(version),
                "{name} version"
            );
            let lower = content.to_lowercase();
            for needle in [
                "own module",
                "@component:",
                "two components",
                "raise it with the operator",
            ] {
                assert!(lower.contains(needle), "{name} must mention {needle}");
            }
        }
    }

    #[test]
    fn stressor_walk_guides_isolated_staged_personas() {
        let out = rendered("stressor-walk").expect("skill exists");
        let lower = out.to_lowercase();
        for needle in [
            "isolated subagent",
            "handled/unhandled",
            "devil's-advocate",
            "deliberately disconnected",
            "skepticisms",
            "attractor review",
            "full force review",
        ] {
            assert!(
                lower.contains(needle),
                "stressor-walk must mention {needle}"
            );
        }
        for flag in ["--persona", "--proposed-by", "--approved-by"] {
            assert!(out.contains(flag), "stressor-walk must name {flag}");
        }
    }

    #[test]
    fn purpose_walk_guides_isolated_personas_that_confirm_or_invert() {
        let out = rendered("purpose-walk").expect("skill exists");
        let lower = out.to_lowercase();
        for needle in [
            "isolated subagent",
            "devil's-advocate",
            "negative attractor",
            "confirmed",
            "inverts",
        ] {
            assert!(lower.contains(needle), "purpose-walk must mention {needle}");
        }
        for flag in ["--persona", "--proposed-by", "--approved-by"] {
            assert!(out.contains(flag), "purpose-walk must name {flag}");
        }
    }

    #[test]
    fn walks_prompt_for_opposite_pole() {
        for name in ["stressor-walk", "purpose-walk"] {
            let out = rendered(name).expect("skill exists");
            assert!(
                out.contains("opposite pole"),
                "{name} must prompt for the opposite pole"
            );
            assert!(
                out.contains("residual add pairing"),
                "{name} must name add pairing"
            );
            assert!(
                out.contains("residual dismiss pairing"),
                "{name} must name dismiss pairing"
            );
        }
    }
}

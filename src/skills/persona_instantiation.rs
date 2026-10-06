// @component: persona-instantiation
//! Persona instantiation: what backs each persona voice (model, vendor family,
//! standing, context) — front-matter fields, validation, the `skill data`
//! table, and the vendor-monoculture warning. The record itself lives in
//! `personas`.

use super::personas::{Persona, PersonaPatch};
use anyhow::Result;

/// Valid values for a persona's `context`.
const CONTEXTS: [&str; 2] = ["isolated", "inline"];

pub fn validate_context(context: Option<&str>) -> Result<()> {
    match context {
        Some(c) if !CONTEXTS.contains(&c) => {
            anyhow::bail!("invalid context '{c}': must be one of isolated, inline")
        }
        _ => Ok(()),
    }
}

/// Front-matter lines for the instantiation fields that are set.
pub fn front_matter(persona: &Persona) -> String {
    let mut out = String::new();
    for (key, value) in [
        ("model", &persona.model),
        ("vendor_family", &persona.vendor_family),
        ("standing", &persona.standing),
        ("context", &persona.context),
    ] {
        if let Some(v) = value.as_deref().filter(|v| !v.is_empty()) {
            out.push_str(&format!("{key}: \"{v}\"\n"));
        }
    }
    out
}

/// Apply the instantiation fields of a patch; `None` leaves the stored value.
pub fn apply_patch(persona: &mut Persona, patch: &PersonaPatch) {
    if patch.model.is_some() {
        persona.model = patch.model.clone();
    }
    if patch.vendor_family.is_some() {
        persona.vendor_family = patch.vendor_family.clone();
    }
    if patch.standing.is_some() {
        persona.standing = patch.standing.clone();
    }
    if patch.context.is_some() {
        persona.context = patch.context.clone();
    }
}

/// Parse one trimmed front-matter line into an instantiation field. Returns
/// whether the line was an instantiation field.
pub fn parse_line(persona: &mut Persona, trimmed: &str) -> bool {
    if let Some(rest) = trimmed.strip_prefix("model:") {
        persona.model = field_value(rest);
    } else if let Some(rest) = trimmed.strip_prefix("vendor_family:") {
        persona.vendor_family = field_value(rest);
    } else if let Some(rest) = trimmed.strip_prefix("standing:") {
        persona.standing = field_value(rest);
    } else if let Some(rest) = trimmed.strip_prefix("context:") {
        persona.context = field_value(rest);
    } else {
        return false;
    }
    true
}

/// Unquoted front-matter value; empty means unset.
fn field_value(raw: &str) -> Option<String> {
    let v = raw.trim().trim_matches('"');
    (!v.is_empty()).then(|| v.to_string())
}

/// `## Persona instantiation`: what backs each persona (model, vendor family,
/// standing, context) plus advisory notes. Empty when there are no personas.
pub fn section(personas: &[Persona]) -> String {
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

/// Warning text when two or more personas declare a vendor family and every
/// declared family is the same (ai-model-monoculture); `None` otherwise.
pub fn vendor_monoculture_warning(personas: &[Persona]) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::skills::context::build;
    use crate::skills::personas::{create, load_all, update};
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    fn make_persona(name: &str) -> Persona {
        Persona {
            name: name.to_string(),
            role: "engineer".to_string(),
            concerns: "performance".to_string(),
            desires: "reliability".to_string(),
            ..Default::default()
        }
    }

    fn instantiated(name: &str, context: &str) -> Persona {
        Persona {
            name: name.to_string(),
            role: "reviewer".to_string(),
            model: Some("opus".to_string()),
            vendor_family: Some("anthropic".to_string()),
            standing: Some("devil's-advocate".to_string()),
            context: Some(context.to_string()),
            ..Default::default()
        }
    }

    // persona-instantiation: model, vendor_family, standing, context.
    #[test]
    fn instantiation_fields_round_trip_through_create_and_load() {
        for context in ["isolated", "inline"] {
            let dir = tempdir().unwrap();
            create(dir.path(), instantiated("carol", context)).unwrap();
            let loaded = load_all(dir.path()).unwrap();
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].model.as_deref(), Some("opus"));
            assert_eq!(loaded[0].vendor_family.as_deref(), Some("anthropic"));
            assert_eq!(loaded[0].standing.as_deref(), Some("devil's-advocate"));
            assert_eq!(loaded[0].context.as_deref(), Some(context));
            assert_eq!(loaded[0].role, "reviewer");
        }
    }

    #[test]
    fn unset_instantiation_fields_stay_none() {
        let dir = tempdir().unwrap();
        create(dir.path(), make_persona("alice")).unwrap();
        let loaded = load_all(dir.path()).unwrap();
        assert_eq!(loaded[0].model, None);
        assert_eq!(loaded[0].vendor_family, None);
        assert_eq!(loaded[0].standing, None);
        assert_eq!(loaded[0].context, None);
        // The proof that None is real, not a parser that ignores the fields:
        create(dir.path(), instantiated("bob", "inline")).unwrap();
        let bob = load_all(dir.path())
            .unwrap()
            .into_iter()
            .find(|p| p.name == "bob")
            .unwrap();
        assert_eq!(bob.model.as_deref(), Some("opus"));
    }

    #[test]
    fn update_changes_only_given_instantiation_fields() {
        let dir = tempdir().unwrap();
        create(dir.path(), instantiated("carol", "isolated")).unwrap();
        update(
            dir.path(),
            "carol",
            PersonaPatch {
                model: Some("gpt-5".to_string()),
                vendor_family: Some("openai".to_string()),
                context: Some("inline".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let carol = load_all(dir.path()).unwrap().remove(0);
        assert_eq!(carol.model.as_deref(), Some("gpt-5"));
        assert_eq!(carol.vendor_family.as_deref(), Some("openai"));
        assert_eq!(carol.context.as_deref(), Some("inline"));
        assert_eq!(
            carol.standing.as_deref(),
            Some("devil's-advocate"),
            "unspecified standing must be unchanged"
        );
        assert_eq!(carol.role, "reviewer");
    }

    #[test]
    fn create_rejects_invalid_context_without_writing() {
        let dir = tempdir().unwrap();
        let err = create(dir.path(), instantiated("carol", "sideways")).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("isolated") && msg.contains("inline"),
            "error must name the valid contexts, got {msg}"
        );
        assert!(
            !dir.path().join("personas/carol.md").exists(),
            "no persona file on rejected context"
        );
    }

    #[test]
    fn update_rejects_invalid_context_without_changing_file() {
        let dir = tempdir().unwrap();
        create(dir.path(), instantiated("carol", "isolated")).unwrap();
        let path = dir.path().join("personas/carol.md");
        let before = std::fs::read_to_string(&path).unwrap();
        let err = update(
            dir.path(),
            "carol",
            PersonaPatch {
                context: Some("sideways".to_string()),
                role: Some("changed".to_string()),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("isolated"), "got {err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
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

    fn family_persona(name: &str, family: Option<&str>) -> Persona {
        Persona {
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
}

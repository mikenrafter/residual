// @component: persona-records
//! Persona records: the `personas/<name>.md` files (role, concerns, desires),
//! their legacy `stressor_ids` strip, and the walk's provenance note. How a
//! persona is instantiated lives in `persona_instantiation`.

use super::persona_instantiation as instantiation;
use anyhow::Result;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Persona {
    pub name: String,
    pub role: String,
    pub concerns: String,
    pub desires: String,
    /// Legacy front-matter link to forces; read for migration only. Force
    /// attribution now lives in provenance.csv.
    pub stressor_ids: Vec<String>,
    /// Model that voices this persona (persona-instantiation).
    pub model: Option<String>,
    /// Vendor family of that model; equal families across personas are a
    /// monoculture signal.
    pub vendor_family: Option<String>,
    /// Role in the walk, e.g. `devil's-advocate`.
    pub standing: Option<String>,
    /// `isolated` (own subagent) or `inline` (same context as the walker).
    pub context: Option<String>,
}

/// Optional field changes for [`update`]; `None` leaves the stored value.
#[derive(Debug, Clone, Default)]
pub struct PersonaPatch {
    pub role: Option<String>,
    pub concerns: Option<String>,
    pub desires: Option<String>,
    pub model: Option<String>,
    pub vendor_family: Option<String>,
    pub standing: Option<String>,
    pub context: Option<String>,
}

pub fn create(residual_dir: &Path, persona: Persona) -> Result<()> {
    instantiation::validate_context(persona.context.as_deref())?;
    let personas_dir = residual_dir.join("personas");
    std::fs::create_dir_all(&personas_dir)?;
    let path = personas_dir.join(format!("{}.md", persona.name));
    // Force attribution lives in provenance.csv; `stressor_ids` is never written.
    let mut content = format!(
        "---\nrole: \"{}\"\nconcerns: \"{}\"\ndesires: \"{}\"\n",
        persona.role, persona.concerns, persona.desires
    );
    content.push_str(&instantiation::front_matter(&persona));
    content.push_str("---\n");
    std::fs::write(&path, content)?;
    Ok(())
}

/// Update fields on an existing persona in place, keyed by name; unspecified
/// fields are unchanged. Errors on unknown name, with no partial writes.
pub fn update(residual_dir: &Path, name: &str, patch: PersonaPatch) -> Result<()> {
    let path = residual_dir.join("personas").join(format!("{name}.md"));
    if !path.exists() {
        anyhow::bail!("persona '{name}' does not exist");
    }
    let content = std::fs::read_to_string(&path)?;
    let mut persona = parse_persona(&content, name.to_string());
    instantiation::apply_patch(&mut persona, &patch);
    if let Some(v) = patch.role {
        persona.role = v;
    }
    if let Some(v) = patch.concerns {
        persona.concerns = v;
    }
    if let Some(v) = patch.desires {
        persona.desires = v;
    }
    // `create` validates the context before writing, so a bad patch leaves
    // the file untouched.
    create(residual_dir, persona)
}

/// Remove the legacy `stressor_ids` key (and its list items) from every
/// persona file's front matter, leaving all other fields as written. Returns
/// the number of files changed; files without the key are not rewritten.
pub fn strip_legacy_stressor_ids(residual_dir: &Path) -> Result<usize> {
    let personas_dir = residual_dir.join("personas");
    if !personas_dir.exists() {
        return Ok(0);
    }
    let mut changed = 0;
    for entry in std::fs::read_dir(&personas_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let content = std::fs::read_to_string(&path)?;
        let stripped = strip_stressor_ids_block(&content);
        if stripped != content {
            std::fs::write(&path, stripped)?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Drop `stressor_ids:` and its `- item` lines from the front-matter block.
fn strip_stressor_ids_block(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut fences_seen = 0;
    let mut skipping = false;
    for line in content.split_inclusive('\n') {
        let normalized = normalize_key_line(line.trim());
        let trimmed = normalized.as_ref();
        if trimmed == "---" {
            fences_seen += 1;
            skipping = false;
        } else if fences_seen == 1 {
            if let Some(rest) = trimmed.strip_prefix("stressor_ids:") {
                // An inline list ends on its own line; a block list continues.
                skipping = !rest.trim_start().starts_with('[');
                continue;
            }
            if skipping && trimmed.starts_with("- ") {
                continue;
            }
            skipping = false;
        }
        out.push_str(line);
    }
    out
}

pub fn load_all(residual_dir: &Path) -> Result<Vec<Persona>> {
    let personas_dir = residual_dir.join("personas");
    if !personas_dir.exists() {
        return Ok(vec![]);
    }
    let mut result = Vec::new();
    for entry in std::fs::read_dir(&personas_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let content = std::fs::read_to_string(&path)?;
        let persona = parse_persona(&content, name);
        result.push(persona);
    }
    Ok(result)
}

pub fn list_names(residual_dir: &Path) -> Result<Vec<String>> {
    let personas_dir = residual_dir.join("personas");
    if !personas_dir.exists() {
        return Ok(vec![]);
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&personas_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            names.push(stem.to_string());
        }
    }
    Ok(names)
}

/// Rewrite a TOML-style `key = value` front-matter line as `key: value`, so
/// files written in either style parse the same way. Other lines pass through.
fn normalize_key_line(trimmed: &str) -> std::borrow::Cow<'_, str> {
    if let Some((key, value)) = trimmed.split_once('=') {
        let key = key.trim_end();
        if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return std::borrow::Cow::Owned(format!("{key}: {}", value.trim_start()));
        }
    }
    std::borrow::Cow::Borrowed(trimmed)
}

fn parse_persona(content: &str, name: String) -> Persona {
    let mut persona = Persona {
        name,
        ..Default::default()
    };

    // Extract front-matter between --- delimiters
    let inner = if let Some(after) = content.strip_prefix("---") {
        if let Some(end) = after.find("---") {
            &after[..end]
        } else {
            ""
        }
    } else {
        ""
    };

    let mut in_stressor_ids = false;
    for line in inner.lines() {
        let normalized = normalize_key_line(line.trim());
        let trimmed = normalized.as_ref();
        if let Some(rest) = trimmed.strip_prefix("role:") {
            persona.role = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("concerns:") {
            persona.concerns = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("desires:") {
            persona.desires = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if instantiation::parse_line(&mut persona, trimmed) {
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("stressor_ids:") {
            match rest.trim().strip_prefix('[') {
                Some(items) => {
                    persona.stressor_ids = items
                        .trim_end_matches(']')
                        .split(',')
                        .map(|id| id.trim().trim_matches('"').to_string())
                        .filter(|id| !id.is_empty())
                        .collect();
                }
                None => in_stressor_ids = true,
            }
        } else if in_stressor_ids && trimmed.starts_with("- ") {
            let id = trimmed[2..].trim().trim_matches('"').to_string();
            if !id.is_empty() {
                persona.stressor_ids.push(id);
            }
        } else if !trimmed.is_empty() && !trimmed.starts_with('-') {
            in_stressor_ids = false;
        }
    }

    persona
}

/// Stressors and purposes with no provenance row, or a row whose `proposed_by`
/// is empty. An absent provenance.csv counts every force.
pub(super) fn forces_without_proposer(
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
pub(super) fn provenance_section(unrecorded: usize) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::skills::context::build;
    use crate::storage::stressors;
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    const TOML_STYLE: &str = "---\nrole = \"Software Architect\"\nconcerns = \"Ceremony without value\"\ndesires = \"Fast iteration\"\nmodel = \"claude-opus-5-5\"\nstressor_ids = [\"S-01\", \"S-02\", \"S-05\"]\n---\n\n# Architect Persona\n";

    #[test]
    fn parses_toml_style_front_matter() {
        let p = parse_persona(TOML_STYLE, "architect".to_string());
        assert_eq!(p.role, "Software Architect");
        assert_eq!(p.concerns, "Ceremony without value");
        assert_eq!(p.desires, "Fast iteration");
        assert_eq!(p.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(p.stressor_ids, vec!["S-01", "S-02", "S-05"]);
    }

    #[test]
    fn strip_removes_inline_stressor_ids_and_keeps_other_fields() {
        let stripped = strip_stressor_ids_block(TOML_STYLE);
        assert!(!stripped.contains("stressor_ids"), "got {stripped}");
        let p = parse_persona(&stripped, "architect".to_string());
        assert_eq!(p.role, "Software Architect");
        assert_eq!(p.model.as_deref(), Some("claude-opus-5-5"));
        assert!(stripped.contains("# Architect Persona"));
    }

    fn make_persona(name: &str) -> Persona {
        Persona {
            name: name.to_string(),
            role: "engineer".to_string(),
            concerns: "performance".to_string(),
            desires: "reliability".to_string(),
            stressor_ids: vec!["S-01".to_string(), "S-02".to_string()],
            ..Default::default()
        }
    }

    #[test]
    fn create_writes_persona_file() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("personas")).unwrap();
        create(dir.path(), make_persona("alice")).unwrap();
        let path = dir.path().join("personas/alice.md");
        assert!(path.exists(), "persona file not created");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("role:"), "missing role field");
    }

    #[test]
    fn list_names_finds_created_persona() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("personas")).unwrap();
        create(dir.path(), make_persona("alice")).unwrap();
        let names = list_names(dir.path()).unwrap();
        assert!(names.iter().any(|n| n == "alice"), "alice not in list");
    }

    #[test]
    fn load_all_parses_persona() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("personas")).unwrap();
        create(dir.path(), make_persona("alice")).unwrap();
        let personas = load_all(dir.path()).unwrap();
        assert_eq!(personas.len(), 1);
        assert_eq!(personas[0].name, "alice");
        assert_eq!(personas[0].role, "engineer");
    }

    // persona-records: attribution moved to provenance.csv, so new and updated
    // persona files carry no stressor_ids.
    #[test]
    fn create_writes_no_stressor_ids() {
        let dir = tempdir().unwrap();
        create(dir.path(), make_persona("alice")).unwrap();
        let content = std::fs::read_to_string(dir.path().join("personas/alice.md")).unwrap();
        assert!(
            !content.contains("stressor_ids"),
            "new persona must not carry stressor_ids, got {content}"
        );
    }

    #[test]
    fn update_drops_legacy_stressor_ids_but_parse_still_reads_them() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("personas")).unwrap();
        let path = dir.path().join("personas/alice.md");
        std::fs::write(
            &path,
            "---\nrole: \"engineer\"\nconcerns: \"c\"\ndesires: \"d\"\nstressor_ids:\n  - \"S-01\"\n  - \"S-03\"\n---\n",
        )
        .unwrap();
        let loaded = load_all(dir.path()).unwrap();
        assert_eq!(loaded[0].stressor_ids, vec!["S-01", "S-03"]);
        update(
            dir.path(),
            "alice",
            PersonaPatch {
                role: Some("lead".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("lead"), "role not updated: {content}");
        assert!(
            !content.contains("stressor_ids"),
            "updated persona must drop stressor_ids, got {content}"
        );
    }

    #[test]
    fn strip_legacy_stressor_ids_removes_key_and_items_only() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("personas")).unwrap();
        let path = dir.path().join("personas/alice.md");
        std::fs::write(
            &path,
            "---\nrole: \"engineer\"\nstressor_ids:\n  - \"S-01\"\n  - \"S-02\"\nconcerns: \"c\"\n---\nbody - kept\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("personas/bob.md"),
            "---\nrole: \"r\"\nstressor_ids: []\n---\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("personas/carol.md"),
            "---\nrole: \"r\"\n---\n",
        )
        .unwrap();
        assert_eq!(strip_legacy_stressor_ids(dir.path()).unwrap(), 2);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "---\nrole: \"engineer\"\nconcerns: \"c\"\n---\nbody - kept\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("personas/bob.md")).unwrap(),
            "---\nrole: \"r\"\n---\n"
        );
        assert_eq!(strip_legacy_stressor_ids(dir.path()).unwrap(), 0);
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

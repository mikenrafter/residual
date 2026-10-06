// @component: skills-walk-personas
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

/// Valid values for a persona's `context`.
const CONTEXTS: [&str; 2] = ["isolated", "inline"];

fn validate_context(context: Option<&str>) -> Result<()> {
    match context {
        Some(c) if !CONTEXTS.contains(&c) => {
            anyhow::bail!("invalid context '{c}': must be one of isolated, inline")
        }
        _ => Ok(()),
    }
}

pub fn create(residual_dir: &Path, persona: Persona) -> Result<()> {
    validate_context(persona.context.as_deref())?;
    let personas_dir = residual_dir.join("personas");
    std::fs::create_dir_all(&personas_dir)?;
    let path = personas_dir.join(format!("{}.md", persona.name));
    // Force attribution lives in provenance.csv; `stressor_ids` is never written.
    let mut content = format!(
        "---\nrole: \"{}\"\nconcerns: \"{}\"\ndesires: \"{}\"\n",
        persona.role, persona.concerns, persona.desires
    );
    for (key, value) in [
        ("model", &persona.model),
        ("vendor_family", &persona.vendor_family),
        ("standing", &persona.standing),
        ("context", &persona.context),
    ] {
        if let Some(v) = value.as_deref().filter(|v| !v.is_empty()) {
            content.push_str(&format!("{key}: \"{v}\"\n"));
        }
    }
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
    if let Some(v) = patch.role {
        persona.role = v;
    }
    if let Some(v) = patch.concerns {
        persona.concerns = v;
    }
    if let Some(v) = patch.desires {
        persona.desires = v;
    }
    if patch.model.is_some() {
        persona.model = patch.model;
    }
    if patch.vendor_family.is_some() {
        persona.vendor_family = patch.vendor_family;
    }
    if patch.standing.is_some() {
        persona.standing = patch.standing;
    }
    if patch.context.is_some() {
        persona.context = patch.context;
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
        let trimmed = line.trim();
        if trimmed == "---" {
            fences_seen += 1;
            skipping = false;
        } else if fences_seen == 1 {
            if trimmed.starts_with("stressor_ids:") {
                skipping = true;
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

fn parse_persona(content: &str, name: String) -> Persona {
    let mut role = String::new();
    let mut concerns = String::new();
    let mut desires = String::new();
    let mut stressor_ids = Vec::new();
    let mut model = None;
    let mut vendor_family = None;
    let mut standing = None;
    let mut context = None;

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
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("role:") {
            role = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("concerns:") {
            concerns = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("desires:") {
            desires = rest.trim().trim_matches('"').to_string();
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("model:") {
            model = field_value(rest);
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("vendor_family:") {
            vendor_family = field_value(rest);
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("standing:") {
            standing = field_value(rest);
            in_stressor_ids = false;
        } else if let Some(rest) = trimmed.strip_prefix("context:") {
            context = field_value(rest);
            in_stressor_ids = false;
        } else if trimmed.starts_with("stressor_ids:") {
            in_stressor_ids = true;
        } else if in_stressor_ids && trimmed.starts_with("- ") {
            let id = trimmed[2..].trim().trim_matches('"').to_string();
            if !id.is_empty() {
                stressor_ids.push(id);
            }
        } else if !trimmed.is_empty() && !trimmed.starts_with('-') {
            in_stressor_ids = false;
        }
    }

    Persona {
        name,
        role,
        concerns,
        desires,
        stressor_ids,
        model,
        vendor_family,
        standing,
        context,
    }
}

/// Unquoted front-matter value; empty means unset.
fn field_value(raw: &str) -> Option<String> {
    let v = raw.trim().trim_matches('"');
    (!v.is_empty()).then(|| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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

    fn instantiated(name: &str, context: &str) -> Persona {
        Persona {
            name: name.to_string(),
            role: "reviewer".to_string(),
            stressor_ids: vec![],
            model: Some("opus".to_string()),
            vendor_family: Some("anthropic".to_string()),
            standing: Some("devil's-advocate".to_string()),
            context: Some(context.to_string()),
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
}

// @component: skills-defense-personas
//! Defense persona — markdown artifacts under `defense-personas`.

use super::artifacts::{list_md_stems, write_md};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn persona_path(residual_dir: &Path, name: &str) -> PathBuf {
    residual_dir
        .join("defense-personas")
        .join(format!("{name}.md"))
}

pub fn write_persona(residual_dir: &Path, name: &str, body: &str) -> Result<PathBuf> {
    write_md(persona_path(residual_dir, name), body)
}

pub fn list_personas(residual_dir: &Path) -> Result<Vec<String>> {
    list_md_stems(&residual_dir.join("defense-personas"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::defense::init_tree;
    use tempfile::tempdir;

    #[test]
    fn write_defense_persona_lands_under_defense_personas() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        init_tree(&residual).unwrap();

        let path = write_persona(&residual, "hostile-auditor", "# Hostile auditor\n")
            .expect("write_persona must succeed");
        assert_eq!(path, persona_path(&residual, "hostile-auditor"));
        assert!(
            path.is_file(),
            "persona markdown must exist at {}",
            path.display()
        );
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("Hostile auditor"));
    }
}

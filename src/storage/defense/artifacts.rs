// @component: structure-defense-analysis
//! Defense markdown artifacts — shared write/list helpers and layout tests for
//! personas, strategy, progress, and pitches (each kind has its own module).

use anyhow::Result;
use std::path::{Path, PathBuf};

pub(super) fn write_md(path: PathBuf, body: &str) -> Result<PathBuf> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, body)?;
    Ok(path)
}

pub(super) fn list_md_stems(dir: &Path) -> Result<Vec<String>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            names.push(stem.to_string());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use crate::storage::defense::init_tree;
    use crate::storage::defense::{personas, pitches, progress, strategy};
    use tempfile::tempdir;

    #[test]
    fn write_strategy_progress_pitch_land_under_defense_dirs() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        init_tree(&residual).unwrap();

        let strategy = strategy::write_strategy(&residual, "alpha", "# Strategy\n").unwrap();
        let progress = progress::write_progress(&residual, "week-1", "# Progress\n").unwrap();
        let pitch = pitches::write_pitch(&residual, "exec-summary", "# Pitch\n").unwrap();

        assert_eq!(strategy, strategy::strategy_path(&residual, "alpha"));
        assert_eq!(progress, progress::progress_path(&residual, "week-1"));
        assert_eq!(pitch, pitches::pitch_path(&residual, "exec-summary"));
        assert!(strategy.is_file());
        assert!(progress.is_file());
        assert!(pitch.is_file());
    }

    #[test]
    fn list_defense_artifacts_surfaces_written_names() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        init_tree(&residual).unwrap();

        personas::write_persona(&residual, "voice-a", "a").unwrap();
        strategy::write_strategy(&residual, "s1", "s").unwrap();
        progress::write_progress(&residual, "p1", "p").unwrap();
        pitches::write_pitch(&residual, "pitch-1", "x").unwrap();

        let personas = personas::list_personas(&residual).unwrap();
        let strategies = strategy::list_strategies(&residual).unwrap();
        let progress = progress::list_progress(&residual).unwrap();
        let pitches = pitches::list_pitches(&residual).unwrap();

        assert!(
            personas.iter().any(|n| n.contains("voice-a")),
            "{personas:?}"
        );
        assert!(
            strategies.iter().any(|n| n.contains("s1")),
            "{strategies:?}"
        );
        assert!(progress.iter().any(|n| n.contains("p1")), "{progress:?}");
        assert!(pitches.iter().any(|n| n.contains("pitch-1")), "{pitches:?}");
    }
}

// @component: structure-defense-pitches
//! Defense pitch — markdown artifacts under `defense/pitches`.

use super::artifacts::{list_md_stems, write_md};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn pitch_path(residual_dir: &Path, name: &str) -> PathBuf {
    residual_dir
        .join("defense/pitches")
        .join(format!("{name}.md"))
}

pub fn write_pitch(residual_dir: &Path, name: &str, body: &str) -> Result<PathBuf> {
    write_md(pitch_path(residual_dir, name), body)
}

pub fn list_pitches(residual_dir: &Path) -> Result<Vec<String>> {
    list_md_stems(&residual_dir.join("defense/pitches"))
}

// @component: structure-defense-progress
//! Defense progress — markdown artifacts under `defense/progress`.

use super::artifacts::{list_md_stems, write_md};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn progress_path(residual_dir: &Path, name: &str) -> PathBuf {
    residual_dir
        .join("defense/progress")
        .join(format!("{name}.md"))
}

pub fn write_progress(residual_dir: &Path, name: &str, body: &str) -> Result<PathBuf> {
    write_md(progress_path(residual_dir, name), body)
}

pub fn list_progress(residual_dir: &Path) -> Result<Vec<String>> {
    list_md_stems(&residual_dir.join("defense/progress"))
}

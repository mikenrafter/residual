// @component: structure-defense-strategy
//! Defense strategy — markdown artifacts under `defense/strategy`.

use super::artifacts::{list_md_stems, write_md};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn strategy_path(residual_dir: &Path, name: &str) -> PathBuf {
    residual_dir
        .join("defense/strategy")
        .join(format!("{name}.md"))
}

pub fn write_strategy(residual_dir: &Path, name: &str, body: &str) -> Result<PathBuf> {
    write_md(strategy_path(residual_dir, name), body)
}

pub fn list_strategies(residual_dir: &Path) -> Result<Vec<String>> {
    list_md_stems(&residual_dir.join("defense/strategy"))
}

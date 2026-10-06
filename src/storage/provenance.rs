//! provenance.csv — who proposed and who approved each force (stressor or
//! purpose), and which personas spoke for it. One row per force id. Empty
//! `proposed_by` / `approved_by` means unrecorded; `personas` is a
//! `|`-separated list of persona names and may be empty. Absent file means no
//! provenance recorded.

#![allow(dead_code)] // rg-red stub: callers are wired in the green phase

use anyhow::Result;
use std::path::Path;

pub const CSV_NAME: &str = "provenance.csv";
pub const HEADER: &str = "force_id,proposed_by,approved_by,personas";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Provenance {
    pub force_id: String,
    pub proposed_by: String,
    pub approved_by: String,
    pub personas: Vec<String>,
}

pub fn load(_residual_dir: &Path) -> Result<Vec<Provenance>> {
    // rg-red stub
    anyhow::bail!("unimplemented: provenance::load")
}

pub fn write_all(_residual_dir: &Path, _rows: &[Provenance]) -> Result<()> {
    // rg-red stub
    anyhow::bail!("unimplemented: provenance::write_all")
}

/// Write the header-only file when absent; existing rows are untouched.
pub fn ensure_file(_residual_dir: &Path) -> Result<()> {
    // rg-red stub
    anyhow::bail!("unimplemented: provenance::ensure_file")
}

/// Insert the row, or replace the existing row with the same `force_id`.
pub fn upsert(_residual_dir: &Path, _row: Provenance) -> Result<()> {
    // rg-red stub
    anyhow::bail!("unimplemented: provenance::upsert")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn row(id: &str, proposed: &str, approved: &str, personas: &[&str]) -> Provenance {
        Provenance {
            force_id: id.to_string(),
            proposed_by: proposed.to_string(),
            approved_by: approved.to_string(),
            personas: personas.iter().map(|p| p.to_string()).collect(),
        }
    }

    #[test]
    fn load_missing_file_is_empty() {
        let dir = tempdir().unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn write_all_writes_header_and_pipe_joined_personas() {
        let dir = tempdir().unwrap();
        write_all(
            dir.path(),
            &[row("S-01", "claude", "operator", &["alice", "bob"])],
        )
        .unwrap();
        let text = std::fs::read_to_string(dir.path().join(CSV_NAME)).unwrap();
        assert!(text.starts_with(HEADER), "got {text}");
        assert!(
            text.contains("S-01,claude,operator,alice|bob"),
            "got {text}"
        );
    }

    #[test]
    fn round_trips_rows_including_empty_fields() {
        let dir = tempdir().unwrap();
        let rows = vec![
            row("S-01", "claude", "operator", &["alice", "bob"]),
            row("S-02", "", "", &[]),
            row("P-01", "", "operator", &[]),
        ];
        write_all(dir.path(), &rows).unwrap();
        assert_eq!(load(dir.path()).unwrap(), rows);
    }

    #[test]
    fn round_trips_commas_and_quotes() {
        let dir = tempdir().unwrap();
        let rows = vec![row(
            "S-01",
            "claude, \"opus\" build",
            "ops, \"on call\"",
            &["a, b", "say \"hi\""],
        )];
        write_all(dir.path(), &rows).unwrap();
        assert_eq!(load(dir.path()).unwrap(), rows);
    }

    #[test]
    fn ensure_file_creates_header_only_file() {
        let dir = tempdir().unwrap();
        ensure_file(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(CSV_NAME)).unwrap(),
            format!("{HEADER}\n")
        );
    }

    #[test]
    fn ensure_file_keeps_existing_rows() {
        let dir = tempdir().unwrap();
        let body = format!("{HEADER}\nS-01,claude,operator,alice\n");
        std::fs::write(dir.path().join(CSV_NAME), &body).unwrap();
        ensure_file(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(CSV_NAME)).unwrap(),
            body
        );
    }

    #[test]
    fn upsert_inserts_new_row() {
        let dir = tempdir().unwrap();
        upsert(dir.path(), row("S-01", "claude", "", &["alice"])).unwrap();
        upsert(dir.path(), row("S-02", "", "operator", &[])).unwrap();
        assert_eq!(
            load(dir.path()).unwrap(),
            vec![
                row("S-01", "claude", "", &["alice"]),
                row("S-02", "", "operator", &[])
            ]
        );
    }

    #[test]
    fn upsert_replaces_row_with_same_force_id_and_keeps_others() {
        let dir = tempdir().unwrap();
        write_all(
            dir.path(),
            &[
                row("S-01", "claude", "", &["alice"]),
                row("S-02", "codex", "operator", &[]),
            ],
        )
        .unwrap();
        upsert(dir.path(), row("S-01", "claude", "operator", &["bob"])).unwrap();
        assert_eq!(
            load(dir.path()).unwrap(),
            vec![
                row("S-01", "claude", "operator", &["bob"]),
                row("S-02", "codex", "operator", &[])
            ]
        );
    }
}

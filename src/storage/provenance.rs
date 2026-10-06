// @component: persona-records
//! provenance.csv — who proposed and who approved each force (stressor or
//! purpose), and which personas spoke for it. One row per force id. Empty
//! `proposed_by` / `approved_by` means unrecorded; `personas` is a
//! `|`-separated list of persona names and may be empty. Absent file means no
//! provenance recorded.

use anyhow::Result;
use std::path::Path;

pub const CSV_NAME: &str = "provenance.csv";
pub const HEADER: &str = "force_id,proposed_by,approved_by,personas";

/// Separator between persona names in the `personas` column.
const PERSONA_SEP: char = '|';

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Provenance {
    pub force_id: String,
    pub proposed_by: String,
    pub approved_by: String,
    pub personas: Vec<String>,
}

/// Load every row; an absent file is an empty list.
pub fn load(residual_dir: &Path) -> Result<Vec<Provenance>> {
    let path = residual_dir.join(CSV_NAME);
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_path(&path)?;
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        out.push(Provenance {
            force_id: rec.get(0).unwrap_or("").to_string(),
            proposed_by: rec.get(1).unwrap_or("").to_string(),
            approved_by: rec.get(2).unwrap_or("").to_string(),
            personas: rec
                .get(3)
                .unwrap_or("")
                .split(PERSONA_SEP)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect(),
        });
    }
    Ok(out)
}

pub fn write_all(residual_dir: &Path, rows: &[Provenance]) -> Result<()> {
    let mut buf = HEADER.to_string();
    buf.push('\n');
    for r in rows {
        let personas = r.personas.join(&PERSONA_SEP.to_string());
        let mut row = Vec::new();
        {
            let mut wtr = csv::WriterBuilder::new()
                .has_headers(false)
                .from_writer(&mut row);
            wtr.write_record([
                r.force_id.as_str(),
                r.proposed_by.as_str(),
                r.approved_by.as_str(),
                personas.as_str(),
            ])?;
            wtr.flush()?;
        }
        buf.push_str(std::str::from_utf8(&row)?);
    }
    std::fs::write(residual_dir.join(CSV_NAME), buf)?;
    Ok(())
}

/// Write the header-only file when absent; existing rows are untouched.
pub fn ensure_file(residual_dir: &Path) -> Result<()> {
    if residual_dir.join(CSV_NAME).exists() {
        return Ok(());
    }
    write_all(residual_dir, &[])
}

/// Insert the row, or replace the existing row with the same `force_id`.
pub fn upsert(residual_dir: &Path, row: Provenance) -> Result<()> {
    let mut all = load(residual_dir)?;
    match all.iter_mut().find(|r| r.force_id == row.force_id) {
        Some(existing) => *existing = row,
        None => all.push(row),
    }
    write_all(residual_dir, &all)
}

/// Drop the row for `force_id`, if any (used when a force is removed).
pub fn remove(residual_dir: &Path, force_id: &str) -> Result<()> {
    let all = load(residual_dir)?;
    if !all.iter().any(|r| r.force_id == force_id) {
        return Ok(());
    }
    let kept: Vec<Provenance> = all.into_iter().filter(|r| r.force_id != force_id).collect();
    write_all(residual_dir, &kept)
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

    #[test]
    fn remove_drops_only_the_named_row() {
        let dir = tempdir().unwrap();
        write_all(
            dir.path(),
            &[
                row("S-01", "claude", "", &[]),
                row("S-02", "", "operator", &[]),
            ],
        )
        .unwrap();
        remove(dir.path(), "S-01").unwrap();
        remove(dir.path(), "S-99").unwrap();
        assert_eq!(
            load(dir.path()).unwrap(),
            vec![row("S-02", "", "operator", &[])]
        );
    }
}

// @component: structure-analysis-pairings
//! pairing-dismissals.csv — candidate pairings the operator turned down, with
//! a reason (weak | slot-taken). Absent file means no dismissals.

use anyhow::Result;
use std::path::Path;

pub use crate::structure::analysis::pairings::{Dismissal, DismissalReason};

pub const CSV_NAME: &str = "pairing-dismissals.csv";
pub const HEADER: &str = "north_attractor_id,south_attractor_id,reason";

pub fn load(residual_dir: &Path) -> Result<Vec<Dismissal>> {
    let path = residual_dir.join(CSV_NAME);
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_path(&path)?;
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        let raw_reason = rec.get(2).unwrap_or("");
        let Some(reason) = DismissalReason::parse(raw_reason) else {
            anyhow::bail!(
                "{CSV_NAME}: unknown reason '{raw_reason}' (expected weak or slot-taken)"
            );
        };
        out.push(Dismissal {
            north_attractor_id: rec.get(0).unwrap_or("").to_string(),
            south_attractor_id: rec.get(1).unwrap_or("").to_string(),
            reason,
        });
    }
    Ok(out)
}

pub fn write_all(residual_dir: &Path, dismissals: &[Dismissal]) -> Result<()> {
    let mut buf = HEADER.to_string();
    buf.push('\n');
    for d in dismissals {
        let mut row = Vec::new();
        {
            let mut wtr = csv::WriterBuilder::new()
                .has_headers(false)
                .from_writer(&mut row);
            wtr.write_record([
                d.north_attractor_id.as_str(),
                d.south_attractor_id.as_str(),
                d.reason.as_str(),
            ])?;
            wtr.flush()?;
        }
        buf.push_str(std::str::from_utf8(&row)?);
    }
    std::fs::write(residual_dir.join(CSV_NAME), buf)?;
    Ok(())
}

/// Write the header-only file when absent; existing dismissals are untouched.
pub fn ensure_file(residual_dir: &Path) -> Result<()> {
    if residual_dir.join(CSV_NAME).exists() {
        return Ok(());
    }
    write_all(residual_dir, &[])
}

/// Record a dismissal between two existing attractors (by A-nn id). Errors
/// with no write when either attractor is missing.
pub fn append(residual_dir: &Path, dismissal: Dismissal) -> Result<()> {
    let attractors = crate::storage::attractors::load(residual_dir)?;
    for id in [&dismissal.north_attractor_id, &dismissal.south_attractor_id] {
        if !attractors.iter().any(|a| &a.id == id) {
            anyhow::bail!("attractor '{}' not found", id);
        }
    }
    let mut all = load(residual_dir)?;
    all.push(dismissal);
    write_all(residual_dir, &all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::attractors::{self, Attractor};
    use tempfile::tempdir;

    fn dismissal(north: &str, south: &str, reason: DismissalReason) -> Dismissal {
        Dismissal {
            north_attractor_id: north.to_string(),
            south_attractor_id: south.to_string(),
            reason,
        }
    }

    fn seed_attractors(dir: &Path, ids: &[&str]) {
        for id in ids {
            attractors::append(dir, Attractor::new(*id, format!("Name {id}"), "ok", "bad"))
                .unwrap();
        }
    }

    #[test]
    fn load_missing_file_is_empty() {
        let dir = tempdir().unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn round_trips_rows() {
        let dir = tempdir().unwrap();
        let rows = vec![
            dismissal("A-02", "A-03", DismissalReason::Weak),
            dismissal("A-03", "A-01", DismissalReason::SlotTaken),
        ];
        write_all(dir.path(), &rows).unwrap();
        let text = std::fs::read_to_string(dir.path().join(CSV_NAME)).unwrap();
        assert!(text.starts_with(HEADER), "got {text}");
        assert!(text.contains("A-03,A-01,slot-taken"), "got {text}");
        assert_eq!(load(dir.path()).unwrap(), rows);
    }

    #[test]
    fn load_rejects_unknown_reason() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join(CSV_NAME),
            format!("{HEADER}\nA-02,A-03,maybe\n"),
        )
        .unwrap();
        let err = load(dir.path()).unwrap_err();
        assert!(err.to_string().contains("maybe"), "got {err}");
    }

    #[test]
    fn append_adds_row() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-02", "A-03"]);
        append(dir.path(), dismissal("A-02", "A-03", DismissalReason::Weak)).unwrap();
        assert_eq!(
            load(dir.path()).unwrap(),
            vec![dismissal("A-02", "A-03", DismissalReason::Weak)]
        );
    }

    #[test]
    fn append_rejects_unknown_attractor() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-02"]);
        let err = append(dir.path(), dismissal("A-02", "A-99", DismissalReason::Weak)).unwrap_err();
        assert!(err.to_string().contains("A-99"), "got {err}");
        assert!(
            !dir.path().join(CSV_NAME).exists(),
            "no write on rejected append"
        );
    }

    #[test]
    fn ensure_file_keeps_existing_rows() {
        let dir = tempdir().unwrap();
        let body = format!("{HEADER}\nA-02,A-03,weak\n");
        std::fs::write(dir.path().join(CSV_NAME), &body).unwrap();
        ensure_file(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(CSV_NAME)).unwrap(),
            body
        );
    }
}

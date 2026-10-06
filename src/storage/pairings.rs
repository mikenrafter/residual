// @component: structure-analysis-pairings
//! pairings.csv — attractor pairings (AP-nn). Absent file means no pairings.

use anyhow::Result;
use std::collections::HashSet;
use std::path::Path;

use crate::structure::analysis::pairings::check_pairing;
pub use crate::structure::analysis::pairings::Pairing;

pub const CSV_NAME: &str = "pairings.csv";
pub const HEADER: &str = "id,dimension,north_attractor_id,south_attractor_id";

pub fn load(residual_dir: &Path) -> Result<Vec<Pairing>> {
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
        out.push(Pairing {
            id: rec.get(0).unwrap_or("").to_string(),
            dimension: rec.get(1).unwrap_or("").to_string(),
            north_attractor_id: rec.get(2).unwrap_or("").to_string(),
            south_attractor_id: rec.get(3).unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

pub fn write_all(residual_dir: &Path, pairings: &[Pairing]) -> Result<()> {
    let mut buf = HEADER.to_string();
    buf.push('\n');
    for p in pairings {
        let mut row = Vec::new();
        {
            let mut wtr = csv::WriterBuilder::new()
                .has_headers(false)
                .from_writer(&mut row);
            wtr.write_record([
                p.id.as_str(),
                p.dimension.as_str(),
                p.north_attractor_id.as_str(),
                p.south_attractor_id.as_str(),
            ])?;
            wtr.flush()?;
        }
        buf.push_str(std::str::from_utf8(&row)?);
    }
    std::fs::write(residual_dir.join(CSV_NAME), buf)?;
    Ok(())
}

/// Write the header-only file when absent; existing pairings are untouched.
pub fn ensure_file(residual_dir: &Path) -> Result<()> {
    if residual_dir.join(CSV_NAME).exists() {
        return Ok(());
    }
    write_all(residual_dir, &[])
}

pub fn next_id(pairings: &[Pairing]) -> String {
    let max = pairings
        .iter()
        .filter_map(|p| p.id.strip_prefix("AP-").and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    format!("AP-{:02}", max + 1)
}

fn ensure_valid(residual_dir: &Path, candidate: &Pairing, all: &[Pairing]) -> Result<()> {
    let attractor_ids: HashSet<String> = crate::storage::attractors::load(residual_dir)?
        .into_iter()
        .map(|a| a.id)
        .collect();
    let problems = check_pairing(candidate, all, &attractor_ids);
    if !problems.is_empty() {
        anyhow::bail!("pairing {} rejected: {}", candidate.id, problems.join("; "));
    }
    Ok(())
}

/// Record a new pairing between two existing attractors (by A-nn id).
/// Errors with no write when either attractor is missing, already paired, or
/// both poles name the same attractor.
pub fn add(
    residual_dir: &Path,
    dimension: &str,
    north_attractor_id: &str,
    south_attractor_id: &str,
) -> Result<Pairing> {
    let mut all = load(residual_dir)?;
    let pairing = Pairing {
        id: next_id(&all),
        dimension: dimension.to_string(),
        north_attractor_id: north_attractor_id.to_string(),
        south_attractor_id: south_attractor_id.to_string(),
    };
    ensure_valid(residual_dir, &pairing, &all)?;
    all.push(pairing.clone());
    write_all(residual_dir, &all)?;
    Ok(pairing)
}

/// Update fields on an existing pairing; unspecified fields are unchanged.
/// Errors on unknown id or a broken pairing, with no partial writes.
pub fn update(
    residual_dir: &Path,
    id: &str,
    dimension: Option<String>,
    north_attractor_id: Option<String>,
    south_attractor_id: Option<String>,
) -> Result<()> {
    let mut all = load(residual_dir)?;
    let Some(index) = all.iter().position(|p| p.id == id) else {
        anyhow::bail!("pairing id '{}' not found", id);
    };
    let mut updated = all[index].clone();
    if let Some(v) = dimension {
        updated.dimension = v;
    }
    if let Some(v) = north_attractor_id {
        updated.north_attractor_id = v;
    }
    if let Some(v) = south_attractor_id {
        updated.south_attractor_id = v;
    }
    ensure_valid(residual_dir, &updated, &all)?;
    all[index] = updated;
    write_all(residual_dir, &all)
}

pub fn remove(residual_dir: &Path, id: &str) -> Result<()> {
    let mut all = load(residual_dir)?;
    let before = all.len();
    all.retain(|p| p.id != id);
    if all.len() == before {
        anyhow::bail!("pairing id '{}' not found", id);
    }
    write_all(residual_dir, &all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::attractors::{self, Attractor};
    use tempfile::tempdir;

    const DIMENSION: &str = "machine capability relative to the operator";

    fn pairing(id: &str, north: &str, south: &str) -> Pairing {
        Pairing {
            id: id.to_string(),
            dimension: DIMENSION.to_string(),
            north_attractor_id: north.to_string(),
            south_attractor_id: south.to_string(),
        }
    }

    fn seed_attractors(dir: &Path, ids: &[&str]) {
        for id in ids {
            attractors::append(dir, Attractor::new(*id, format!("Name {id}"), "ok", "bad"))
                .unwrap();
        }
    }

    fn csv_text(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(CSV_NAME)).unwrap_or_default()
    }

    #[test]
    fn load_missing_file_is_empty() {
        let dir = tempdir().unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn round_trips_dimension_with_commas_and_quotes() {
        let dir = tempdir().unwrap();
        let mut p = pairing("AP-01", "A-22", "A-16");
        p.dimension = "capability, \"relative\" to the operator".to_string();
        write_all(dir.path(), &[p.clone()]).unwrap();
        assert!(csv_text(dir.path()).starts_with(HEADER));
        assert_eq!(load(dir.path()).unwrap(), vec![p]);
    }

    #[test]
    fn next_id_empty_is_ap01() {
        assert_eq!(next_id(&[]), "AP-01");
    }

    #[test]
    fn next_id_after_ap03_is_ap04() {
        let pairings = vec![
            pairing("AP-01", "A-01", "A-02"),
            pairing("AP-03", "A-03", "A-04"),
        ];
        assert_eq!(next_id(&pairings), "AP-04");
    }

    #[test]
    fn add_records_pairing_with_next_id() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-16", "A-22"]);
        let added = add(dir.path(), DIMENSION, "A-22", "A-16").unwrap();
        assert_eq!(added, pairing("AP-01", "A-22", "A-16"));
        assert_eq!(load(dir.path()).unwrap(), vec![added]);
    }

    #[test]
    fn add_rejects_unknown_attractor() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-22"]);
        let err = add(dir.path(), DIMENSION, "A-22", "A-99").unwrap_err();
        assert!(err.to_string().contains("A-99"), "got {err}");
        assert!(csv_text(dir.path()).is_empty(), "no write on rejected add");
    }

    #[test]
    fn add_rejects_already_paired() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-03", "A-16", "A-22"]);
        write_all(dir.path(), &[pairing("AP-01", "A-22", "A-16")]).unwrap();
        let before = csv_text(dir.path());
        let err = add(dir.path(), "other axis", "A-03", "A-16").unwrap_err();
        assert!(err.to_string().contains("AP-01"), "got {err}");
        assert_eq!(csv_text(dir.path()), before, "file unchanged");
    }

    #[test]
    fn add_rejects_same_attractor_both_poles() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-16"]);
        let err = add(dir.path(), DIMENSION, "A-16", "A-16").unwrap_err();
        assert!(err.to_string().contains("both poles"), "got {err}");
        assert!(csv_text(dir.path()).is_empty(), "no write on rejected add");
    }

    #[test]
    fn update_changes_only_given_fields() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-16", "A-22"]);
        write_all(dir.path(), &[pairing("AP-01", "A-22", "A-16")]).unwrap();
        update(
            dir.path(),
            "AP-01",
            Some("operator reach".to_string()),
            None,
            None,
        )
        .unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded[0].dimension, "operator reach");
        assert_eq!(loaded[0].north_attractor_id, "A-22");
        assert_eq!(loaded[0].south_attractor_id, "A-16");
    }

    #[test]
    fn update_rejects_pole_already_paired_elsewhere() {
        let dir = tempdir().unwrap();
        seed_attractors(dir.path(), &["A-01", "A-02", "A-16", "A-22"]);
        write_all(
            dir.path(),
            &[
                pairing("AP-01", "A-22", "A-16"),
                pairing("AP-02", "A-01", "A-02"),
            ],
        )
        .unwrap();
        let before = csv_text(dir.path());
        let err = update(dir.path(), "AP-02", None, Some("A-22".to_string()), None).unwrap_err();
        assert!(err.to_string().contains("AP-01"), "got {err}");
        assert_eq!(csv_text(dir.path()), before, "file unchanged");
    }

    #[test]
    fn update_unknown_id_errors() {
        let dir = tempdir().unwrap();
        let err = update(dir.path(), "AP-09", Some("x".to_string()), None, None).unwrap_err();
        assert!(err.to_string().contains("AP-09"), "got {err}");
    }

    #[test]
    fn remove_deletes_row() {
        let dir = tempdir().unwrap();
        write_all(
            dir.path(),
            &[
                pairing("AP-01", "A-22", "A-16"),
                pairing("AP-02", "A-01", "A-02"),
            ],
        )
        .unwrap();
        remove(dir.path(), "AP-01").unwrap();
        assert_eq!(
            load(dir.path()).unwrap(),
            vec![pairing("AP-02", "A-01", "A-02")]
        );
    }

    #[test]
    fn remove_unknown_id_errors() {
        let dir = tempdir().unwrap();
        let err = remove(dir.path(), "AP-09").unwrap_err();
        assert!(err.to_string().contains("AP-09"), "got {err}");
    }
}

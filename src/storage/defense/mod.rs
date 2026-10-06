// @component: structure-defense-analysis
//! Defense ledger — meta force namespaces isolated from main ledger.

pub mod artifacts;
pub mod meta_attractors;
pub mod meta_purposes;
pub mod meta_stressors;
pub mod personas;
pub mod pitches;
pub mod progress;
pub mod strategy;

use anyhow::{bail, Result};
use std::fs;
use std::path::Path;

use crate::structure::defense::scan_main_ledger_contamination;

const META_STRESSORS_HEADER: &str = "id,shortname,description";
const META_ATTRACTORS_HEADER: &str = "id,name,description,positive_state,negative_state";
const META_PURPOSES_HEADER: &str = "id,shortname,description,naive_change,outcomes,attractor_id";

/// Initialize defense/ tree on effective (sidecar) residual directory.
pub fn init_tree(residual_dir: &Path) -> Result<()> {
    let defense = residual_dir.join("defense");
    fs::create_dir_all(defense.join("strategy"))?;
    fs::create_dir_all(defense.join("progress"))?;
    fs::create_dir_all(defense.join("pitches"))?;
    fs::create_dir_all(residual_dir.join("defense-personas"))?;

    let csvs: &[(&str, &str)] = &[
        ("defense/meta-stressors.csv", META_STRESSORS_HEADER),
        ("defense/meta-attractors.csv", META_ATTRACTORS_HEADER),
        ("defense/meta-purposes.csv", META_PURPOSES_HEADER),
    ];
    for (rel, header) in csvs {
        let path = residual_dir.join(rel);
        if !path.exists() {
            fs::write(&path, format!("{header}\n"))?;
        }
    }
    Ok(())
}

/// Verify MS-/MA-/MP- ids never appear in main ledger CSVs.
pub fn verify_meta_isolation(residual_dir: &Path) -> Result<()> {
    let hits = scan_main_ledger_contamination(residual_dir)?;
    if hits.is_empty() {
        return Ok(());
    }
    bail!(
        "meta force id contamination in main ledger: {}",
        hits.join("; ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::defense::meta_stressors::{append, list, MetaStressor};
    use tempfile::tempdir;

    #[test]
    fn meta_stressor_add_list_round_trip() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        init_tree(&residual).unwrap();

        append(
            &residual,
            MetaStressor {
                id: "MS-01".into(),
                shortname: "meta-force-landscape".into(),
                description: "Defense-layer stressor".into(),
            },
        )
        .unwrap();

        let items = list(&residual).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "MS-01");
        assert_eq!(items[0].shortname, "meta-force-landscape");
    }

    #[test]
    fn meta_stressor_never_written_to_main_stressors_csv() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        std::fs::create_dir_all(&residual).unwrap();
        std::fs::write(
            residual.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n",
        )
        .unwrap();
        init_tree(&residual).unwrap();

        append(
            &residual,
            MetaStressor {
                id: "MS-01".into(),
                shortname: "meta-only".into(),
                description: "Defense only".into(),
            },
        )
        .unwrap();

        let main = std::fs::read_to_string(residual.join("stressors.csv")).unwrap();
        assert!(
            !main.contains("MS-01") && !main.contains("MS-"),
            "MS-* must never appear in main stressors.csv, got: {main}"
        );
    }

    #[test]
    fn verify_fails_when_ms_id_in_main_stressors_csv() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        std::fs::create_dir_all(&residual).unwrap();
        std::fs::write(
            residual.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n\
MS-01,contamination,bleed,none,,A-01\n",
        )
        .unwrap();

        let err = verify_meta_isolation(&residual).unwrap_err();
        assert!(
            err.to_string().contains("MS-") || err.to_string().contains("meta"),
            "verify must fail on MS- id in main stressors.csv"
        );
    }

    #[test]
    fn init_creates_defense_tree_on_effective_dir() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        std::fs::create_dir_all(&residual).unwrap();

        init_tree(&residual).unwrap();

        assert!(residual.join("defense").is_dir());
        assert!(residual.join("defense/meta-stressors.csv").exists());
    }

    /// Contract: list helpers surface meta forces (MS/MA/MP) for defense list CLI.
    #[test]
    fn list_meta_forces_surfaces_ms_ma_mp() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        init_tree(&residual).unwrap();

        meta_stressors::append(
            &residual,
            MetaStressor {
                id: "MS-01".into(),
                shortname: "ms".into(),
                description: "d".into(),
            },
        )
        .unwrap();

        crate::storage::defense::meta_attractors::append(
            &residual,
            crate::storage::defense::meta_attractors::MetaAttractor {
                id: "MA-01".into(),
                name: "ma".into(),
                description: "d".into(),
                positive_state: "p".into(),
                negative_state: "n".into(),
            },
        )
        .expect("meta_attractors append required for list contract");

        crate::storage::defense::meta_purposes::append(
            &residual,
            crate::storage::defense::meta_purposes::MetaPurpose {
                id: "MP-01".into(),
                shortname: "mp".into(),
                description: "d".into(),
                naive_change: "n".into(),
                outcomes: "".into(),
                attractor_id: "MA-01".into(),
            },
        )
        .expect("meta_purposes append required for list contract");

        let ms = meta_stressors::list(&residual).unwrap();
        let ma = crate::storage::defense::meta_attractors::list(&residual).unwrap();
        let mp = crate::storage::defense::meta_purposes::list(&residual).unwrap();
        assert_eq!(ms[0].id, "MS-01");
        assert_eq!(ma[0].id, "MA-01");
        assert_eq!(mp[0].id, "MP-01");
    }
}

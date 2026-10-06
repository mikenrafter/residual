// @component: structure-analysis
//! Structure.Analysis — NKP + tag-scan + force/residue schemas.
//! Phase-skill prose (architecture evaluation methods) lives in skills-phases.

pub mod attractors;
// Modeled component (actual in the ledger) not yet wired into the CLI.
#[allow(dead_code)]
pub mod force;
pub mod nkp;
// Modeled component (actual in the ledger) not yet wired into the CLI.
#[allow(dead_code)]
pub mod outsiders;
pub mod pairings;
// Modeled component (actual in the ledger) not yet wired into the CLI.
#[allow(dead_code)]
pub mod purposes;
pub mod residues;
// Modeled component (actual in the ledger) not yet wired into the CLI.
#[allow(dead_code)]
pub mod stressors;
pub mod tag_scan;

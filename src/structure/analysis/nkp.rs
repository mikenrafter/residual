// @component: structure-analysis
//! NKP numeric entrypoints (analysis layer).
//! Phase-skill prose for architecture evaluation methods lives under skills::phases.

use crate::cli::MatrixOp;
use crate::config::Config;
use anyhow::Result;

pub fn run(cfg: &Config, op: MatrixOp) -> Result<()> {
    crate::nkp::run(cfg, op)
}

const FISSION_THRESHOLD_MIN: usize = 4;
const FISSION_THRESHOLD_MAX: usize = 30;
const FISSION_THRESHOLD_LOG2_SCALE: f64 = 2.5;

/// Column total a component must exceed to be a fission candidate, given the
/// number of coupled forces N: `round(2.5 · log2 N)` clamped to [4, 30].
/// Grows logarithmically so large ledgers still surface overloaded components.
pub fn fission_threshold(force_count: usize) -> usize {
    if force_count < 2 {
        return FISSION_THRESHOLD_MIN;
    }
    let scaled = (FISSION_THRESHOLD_LOG2_SCALE * (force_count as f64).log2()).round() as usize;
    scaled.clamp(FISSION_THRESHOLD_MIN, FISSION_THRESHOLD_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fission_threshold_floors_at_min_for_small_ledgers() {
        assert_eq!(fission_threshold(0), 4);
        assert_eq!(fission_threshold(1), 4);
        assert_eq!(fission_threshold(2), 4);
        assert_eq!(fission_threshold(3), 4);
    }

    #[test]
    fn fission_threshold_scales_logarithmically() {
        assert_eq!(fission_threshold(10), 8);
        assert_eq!(fission_threshold(50), 14);
        assert_eq!(fission_threshold(102), 17);
        assert_eq!(fission_threshold(1000), 25);
    }

    #[test]
    fn fission_threshold_caps_at_max_for_huge_ledgers() {
        assert_eq!(fission_threshold(4096), 30);
        assert_eq!(fission_threshold(1_000_000), 30);
    }
}

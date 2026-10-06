// @component: skills-defense-walk
//! Defense-walk skill data: the defense ledger summary that `skill data
//! defense-walk` serves in place of the main-ledger sections.

use anyhow::Result;

pub fn summary_section(residual_dir: &std::path::Path) -> Result<String> {
    let meta_stressors =
        crate::storage::defense::meta_stressors::load(residual_dir).unwrap_or_default();

    let mut out = String::from("## Defense ledger summary\n\n");
    out.push_str(
        "Defense-layer meta forces and artifacts — isolated from the main ledger (MS-/MA-/MP-). \
         Route only vetted `defense/pitches/` artifacts to hostile channels; block raw walk internals.\n\n",
    );
    out.push_str("### Meta-stressors\n");
    if meta_stressors.is_empty() {
        out.push_str("none\n");
    } else {
        out.push_str("| shortname | description |\n");
        out.push_str("|---|---|\n");
        for s in &meta_stressors {
            out.push_str(&format!("| {} | {} |\n", s.shortname, s.description));
        }
    }
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::config::Config;
    use crate::skills::context::build;
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    #[test]
    fn build_defense_walk_includes_defense_summary_excludes_main_meta_bleed() {
        let dir = tempdir().unwrap();
        let residual = dir.path().join("residual");
        std::fs::create_dir_all(residual.join("defense")).unwrap();
        std::fs::write(
            residual.join("defense/meta-stressors.csv"),
            "id,shortname,description\nMS-01,meta-only,Defense stressor\n",
        )
        .unwrap();
        std::fs::write(
            residual.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n\
S-01,main-only,Main ledger,,,A-01\n",
        )
        .unwrap();

        let cfg = cfg_for(&residual);
        let out = build(&cfg, "defense-walk").unwrap();
        assert!(
            out.contains("## Defense") || out.contains("defense summary") || out.contains("MS-01"),
            "defense-walk skill-data must include defense ledger summary"
        );
        assert!(
            !out.contains("main-only") && !out.contains("S-01"),
            "defense-walk must exclude main-only meta bleed from stressors section, got: {}",
            &out[..out.len().min(500)]
        );
    }
}

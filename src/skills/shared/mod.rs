//! Shared skill fragments — one source for details several SKILL.md files and
//! guru topics repeat. A SKILL.md pulls a fragment in with a marker line such
//! as `{{shared:ledger}}`; `render` expands markers at `skill show` time.

/// Ledger file list: which CSVs and files make up the residual metadata.
pub const LEDGER: &str = include_str!("ledger.md");

pub const LEDGER_MARKER: &str = "{{shared:ledger}}";

/// Expand every shared-fragment marker in a SKILL.md body.
pub fn render(content: &str) -> String {
    content.replace(LEDGER_MARKER, LEDGER.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_replaces_ledger_marker_with_shared_fragment() {
        let out = render("## Model\n{{shared:ledger}}\n## Rules\n");
        assert!(out.contains(LEDGER.trim_end()), "got {out}");
        assert!(!out.contains("{{shared:"), "marker left behind: {out}");
        assert!(out.contains("## Rules"), "surrounding text kept: {out}");
    }

    #[test]
    fn ledger_fragment_lists_pairing_files() {
        assert!(LEDGER.contains("`pairings.csv`"), "got {LEDGER}");
        assert!(LEDGER.contains("`pairing-dismissals.csv`"), "got {LEDGER}");
        assert!(
            LEDGER.contains("pole"),
            "pairings.csv holds each attractor's pole: {LEDGER}"
        );
    }
}

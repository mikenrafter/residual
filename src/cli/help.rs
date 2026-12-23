// @component: cli-help
//! cli-help — completions / man / generate help artifacts.
//! Owned by the cli-help component; not skills-installer.

use anyhow::Result;

pub fn generate_completions() -> Result<()> {
    print!(
        r#"# residual fish completions
complete -c residual -f
complete -c residual -n '__fish_use_subcommand' -a 'init' -d 'Initialize residual/ directory'
complete -c residual -n '__fish_use_subcommand' -a 'evidence' -d 'Capture real stressor encounters'
complete -c residual -n '__fish_seen_subcommand_from evidence' -a 'uncaptured'
complete -c residual -n '__fish_use_subcommand' -a 'probe' -d 'Compare stressor mapping evidence'
complete -c residual -n '__fish_seen_subcommand_from probe' -a 'import compare map expire prune suggest rename'
complete -c residual -n '__fish_use_subcommand' -a 'add' -d 'Add entries'
complete -c residual -n '__fish_use_subcommand' -a 'remove' -d 'Remove entries'
complete -c residual -n '__fish_use_subcommand' -a 'dismiss' -d 'Record dismissed candidates'
complete -c residual -n '__fish_seen_subcommand_from dismiss' -a 'pairing'
complete -c residual -n '__fish_use_subcommand' -a 'purpose' -d 'Purpose force commands'
complete -c residual -n '__fish_use_subcommand' -a 'stressor' -d 'Stressor force commands'
complete -c residual -n '__fish_use_subcommand' -a 'write' -d 'Authorize metadata writes'
complete -c residual -n '__fish_use_subcommand' -a 'list' -d 'List entries'
complete -c residual -n '__fish_use_subcommand' -a 'verify' -d 'Verify data integrity'
complete -c residual -n '__fish_use_subcommand' -a 'matrix' -d 'NKP matrix operations'
complete -c residual -n '__fish_use_subcommand' -a 'skill' -d 'Phase + installer skills'
complete -c residual -n '__fish_use_subcommand' -a 'tag' -d 'Tag operations'
complete -c residual -n '__fish_use_subcommand' -a 'generate' -d 'Generate artifacts'
complete -c residual -n '__fish_use_subcommand' -a 'migrate' -d 'Migrate legacy residual/ layout'
complete -c residual -n '__fish_use_subcommand' -a 'config' -d 'Show configuration'
complete -c residual -n '__fish_use_subcommand' -a 'branch' -d 'Metadata branch operations'
complete -c residual -n '__fish_seen_subcommand_from skill' -a 'show data list install check-install'
complete -c residual -n '__fish_seen_subcommand_from skill' -a 'purpose-walk naive-draft stressor-walk integrate fmea atam tdd-implement defense-walk'
complete -c residual -n '__fish_seen_subcommand_from skill' -l agent -a 'claude cursor copilot agnostic'
complete -c residual -n '__fish_seen_subcommand_from skill' -l global -d 'Install user-wide'
complete -c residual -n '__fish_seen_subcommand_from add' -a 'probe stressor residue purpose attractor pairing term persona iteration component meta-stressor meta-attractor meta-purpose defense-persona defense-strategy defense-progress defense-pitch'
complete -c residual -n '__fish_seen_subcommand_from add' -l persona -d 'Persona whose perspective produced the force (repeatable)'
complete -c residual -n '__fish_seen_subcommand_from add' -l proposed-by -d 'Mind that proposed the force'
complete -c residual -n '__fish_seen_subcommand_from add' -l approved-by -d 'Mind that approved the force'
complete -c residual -n '__fish_seen_subcommand_from add' -l model -d 'Model that voices the persona'
complete -c residual -n '__fish_seen_subcommand_from add' -l vendor-family -d 'Vendor family of the persona model (warns on a single family)'
complete -c residual -n '__fish_seen_subcommand_from add' -l standing -d "Persona standing in the walk, e.g. devil's-advocate"
complete -c residual -n '__fish_seen_subcommand_from add' -l context -a 'isolated inline' -d 'How the persona runs'
complete -c residual -n '__fish_seen_subcommand_from remove' -a 'probe stressor purpose residue term pairing'
complete -c residual -n '__fish_seen_subcommand_from purpose' -a 'remove'
complete -c residual -n '__fish_seen_subcommand_from stressor' -a 'remove'
complete -c residual -n '__fish_seen_subcommand_from write' -a 'authorize'
complete -c residual -n '__fish_seen_subcommand_from list' -a 'probes stressors residues purposes attractors pairings terminology personas iterations meta-stressors meta-attractors meta-purposes defense-personas defense-strategies defense-progress defense-pitches'
complete -c residual -n '__fish_use_subcommand' -a 'walk' -d 'Record architecture walk cadence'
complete -c residual -n '__fish_seen_subcommand_from verify' -a 'outcomes links all walk-reminder commit-msg'
complete -c residual -n '__fish_seen_subcommand_from walk' -a 'record'
complete -c residual -n '__fish_seen_subcommand_from migrate' -a 'provenance'
complete -c residual -n '__fish_seen_subcommand_from migrate' -l history-scanned -d 'Confirm the Entire history scan before provenance backfill'
complete -c residual -n '__fish_use_subcommand' -a 'hook' -d 'Agent lifecycle hooks (skill-hooks)'
complete -c residual -n '__fish_seen_subcommand_from hook' -a 'pre-compaction post-compaction periodic-turn'
complete -c residual -n '__fish_use_subcommand' -a 'commit' -d 'Check/suggest commit messages'
complete -c residual -n '__fish_seen_subcommand_from commit' -a 'check suggest template'
complete -c residual -n '__fish_seen_subcommand_from matrix' -a 'show calc criticality ri fusion fission'
complete -c residual -n '__fish_seen_subcommand_from tag' -a 'scan report'
complete -c residual -n '__fish_seen_subcommand_from generate' -a 'completions man hook'
complete -c residual -n '__fish_seen_subcommand_from branch' -a 'init edit save merge merge-worktree sync-commit'
complete -c residual -n '__fish_seen_subcommand_from branch' -l commit-msg -d 'Commit message for save/merge/merge-worktree'
complete -c residual -n '__fish_seen_subcommand_from branch' -l push -d 'Push the resulting metadata branch'
"#
    );
    Ok(())
}

pub fn generate_man() -> Result<()> {
    print!("{MAN_TEXT}");
    Ok(())
}

const MAN_TEXT: &str = r#".TH RESIDUAL 1 "2026" "residual 0.1.0" "NKP Residuality CLI"
.SH NAME
residual \- NKP Residuality architecture CLI
.SH SYNOPSIS
.B residual
[\fICOMMAND\fR] [\fIOPTIONS\fR]
.SH DESCRIPTION
\fBresidual\fR is a command-line tool for applying NKP (N-K-P) Residuality theory
to software architecture. It tracks stressors, attractors, purposes, and terminology,
and provides skills (AI prompts) for structured architectural reasoning.
.PP
\fBFluent entry:\fR metadata capture via \fBadd\fR works in any order at any phase —
skills are selectable analytical lenses, not mandatory gates.
\fBverify all\fR enforces structure, not ceremony order.
.SH COMMANDS
.TP
.B init
Initialize the residual/ directory in the current project.
.TP
.B add \fITARGET\fR
Add a new entry. Targets: stressor, residue, purpose, attractor, term, persona, iteration.
\fBadd stressor\fR and \fBadd purpose\fR take \-\-persona, \-\-proposed\-by and \-\-approved\-by
to record provenance. \fBadd persona\fR takes \-\-model, \-\-vendor\-family, \-\-standing
and \-\-context (isolated or inline).
.TP
.B update provenance \-\-force \fIFORCE\fR
Change who proposed/approved a force and which personas voiced it.
.TP
.B list \fITARGET\fR
List entries. Targets: stressors, residues, purposes, attractors, terminology, personas, iterations.
.TP
.B verify \fICHECK\fR
Verify data integrity. Checks: outcomes, links, all, commit-msg. Policy from storage-config.
.TP
.B matrix \fIOP\fR
NKP matrix operations: show, calc, criticality, ri, fusion, fission.
.TP
.B skill list / show / data
Phase skills (skills-phases). Includes ATAM/FMEA prose.
.TP
.B skill install / check-install
Installer (skills-installer). \fIskill-check\fR remains an alias.
.TP
.B tag scan [\fIPATH\fR]
Scan source files for @stressor:/@purpose:/@component: tags (suggestions).
.TP
.B generate completions / man
Owned by cli-help.
.TP
.B generate hook
Write pre-commit and commit-msg hooks (verification-git-hook).
.TP
.B commit check / suggest / template
Validate or compose commit subjects using project vocabulary.
.TP
.B migrate [\-\-force]
Migrate residual/ from legacy on-disk shape (naive→v3, v3→v4 coupling lift).
.TP
.B migrate provenance [\-\-history\-scanned]
Backfill provenance.csv (who proposed/approved each force). Prints Entire
history-scan guidance and writes nothing until \-\-history\-scanned is given.
.TP
.B hook pre-compaction / post-compaction / periodic-turn
Agent lifecycle hooks (skill-hooks): compact pre-compaction prompt, post-compaction
skills-guru reminder, and cadence-gated periodic-turn topic suggestions. Does not
register with any agent's config.
.TP
.B config
Show the current configuration.
.SH FILES
\fI$PROJECT/residual/\fR
The project's residual data directory.
.SH AUTHOR
Mike Nrafter
"#;

#[cfg(test)]
mod tests {
    use super::*;

    // @stressor: phase-rigidity-assumption
    #[test]
    fn man_text_leads_with_fluent_entry_model() {
        let lower = MAN_TEXT.to_lowercase();
        let description_pos = lower.find(".sh description").unwrap_or(0);
        let fluent_pos = lower.find("fluent").or_else(|| lower.find("a-la-carte"));
        assert!(
            fluent_pos.is_some_and(|p| p <= description_pos + 800),
            "expected fluent/a-la-carte mention near the top of the man page"
        );
    }
}

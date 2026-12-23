//! Probe evidence owns prediction snapshots, observed coupling, and measured change costs.
use super::{components, residues, stressors};
use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Approach {
    #[default]
    Blind,
    Designed,
    Encounter,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Survives,
    Breaks,
    Inconclusive,
}
#[derive(Args)]
pub struct ProbeArgs {
    #[arg(skip)]
    pub config_path: Option<std::path::PathBuf>,
    /// Model used for this run; required for blind and designed probes.
    #[arg(long)]
    pub model: Option<String>,
    /// Model effort label used for this run; required for probes.
    #[arg(long)]
    pub effort: Option<String>,
    /// Age limit in days; overrides the project default for this run.
    #[arg(long)]
    pub max_age_days: Option<u32>,
    /// Reason historical evidence has been superseded.
    #[arg(long)]
    pub superseded_reason: Option<String>,
    /// Repo containing the experiment branch; defaults to the current git repo.
    #[arg(long)]
    pub repo: Option<std::path::PathBuf>,
    /// Ref of the system being tested, snapshotted as its base commit.
    #[arg(long)]
    pub system_ref: Option<String>,
    /// Expire at the start of this local date (YYYY-MM-DD).
    #[arg(long)]
    pub expires: Option<String>,
    /// Commit range or PR ref for real development evidence.
    #[arg(long)]
    pub work_ref: Option<String>,
    /// Development workflow label for an encounter, such as build-loop structural.
    #[arg(long)]
    pub development_style: Option<String>,
    /// Mark an encounter superseded; requires --superseded-reason.
    #[arg(long)]
    pub superseded: bool,
    /// Unique evidence name within the ledger and probe repository.
    #[arg(long)]
    pub shortname: String,
    /// Registered stressor shortname; required when adding evidence.
    #[arg(long)]
    pub stressor: Option<String>,
    /// System label being measured, such as pilot or design:split.
    #[arg(long)]
    pub system: Option<String>,
    /// Throwaway branch or commit ref. Record the condition before running it.
    #[arg(long)]
    pub git_ref: Option<String>,
    /// Condition that would break the system; record before running a probe.
    #[arg(long)]
    pub break_condition: Option<String>,
    /// Evidence kind: blind probe, designed probe, or real-work encounter.
    #[arg(long, visible_alias = "kind", value_enum)]
    pub approach: Option<Approach>,
    /// Path or ref to the note written before a designed change.
    #[arg(long)]
    pub design_note: Option<String>,
    /// Observed outcome; omitted means the result is pending.
    #[arg(long, value_enum)]
    pub verdict: Option<Verdict>,
    /// Observation or reviewer notes.
    #[arg(long)]
    pub notes: Option<String>,
    /// Observed components; repeats. Omitted means not measured yet.
    #[arg(long)]
    pub touched_component: Vec<String>,
    /// Repository-relative changed paths; map via `probe map`. Repeats.
    #[arg(long)]
    pub touched_path: Vec<String>,
    /// Record a measured empty touched set.
    #[arg(long)]
    pub observed_empty: bool,
    /// Measured number of changed files; omitted means absent.
    #[arg(long)]
    pub files_changed: Option<u64>,
    /// Measured number of touched modules; omitted means absent.
    #[arg(long)]
    pub modules_touched: Option<u64>,
    /// Measured number of changed signatures; omitted means absent.
    #[arg(long)]
    pub signatures_changed: Option<u64>,
    /// Measured number of ownership boundaries crossed; omitted means absent.
    #[arg(long)]
    pub owners_crossed: Option<u64>,
    /// Measured number of broken tests; omitted means absent.
    #[arg(long)]
    pub tests_broken: Option<u64>,
    /// Reviewer's short assessment of a designed probe.
    #[arg(long)]
    pub legibility: Option<String>,
    /// Optional reviewer score for a designed probe, from 1 to 5.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))]
    pub legibility_score: Option<u8>,
}
#[derive(Subcommand)]
pub enum ProbeOp {
    #[command(hide = true)]
    BranchCheck,
    /// Rename a probe branch atomically, or reattach evidence to an existing branch.
    Rename {
        /// Evidence shortname whose retained commit is being reattached.
        shortname: String,
        /// Destination branch name (created by moving the current probe branch if absent).
        new_ref: String,
        /// Acknowledge discarding retained work or selecting a protected branch.
        #[arg(long)]
        force: bool,
    },
    /// Suggest specific experiments from missing or aging evidence and mapping misses.
    Suggest {
        #[arg(long, default_value_t = 2)]
        max: usize,
        #[arg(long)]
        system: Option<String>,
    },
    /// Mark a probe expired; retain its commit until explicit pruning.
    Expire {
        shortname: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        force: bool,
    },
    /// Preview expired probes and unresolved misses; --apply removes records and pins.
    Prune {
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        force: bool,
    },
    #[command(hide = true)]
    Guard { state: String },
    /// Replace one observation from flat counters or a checkset JSON report.
    Import {
        /// Flat counter object or checkset change-cost envelope file.
        json: std::path::PathBuf,
        /// Evidence record receiving this complete observation.
        #[arg(long)]
        shortname: String,
        /// Acknowledge a report-head mismatch or session drift.
        #[arg(long)]
        force: bool,
    },
    /// Compare mapping evidence first, then measured cost, across systems and approaches.
    Compare { stressor: String },
    /// Add a path glob for a registered component, stored in component_paths.csv.
    Map {
        #[arg(long)]
        component: String,
        #[arg(long)]
        glob: String,
        #[arg(long)]
        force: bool,
    },
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    pub files_changed: Option<u64>,
    pub modules_touched: Option<u64>,
    pub signatures_changed: Option<u64>,
    pub owners_crossed: Option<u64>,
    pub tests_broken: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub superseded_reason: Option<String>,
    #[serde(default)]
    pub git: super::probe_git::GitEvidence,
    #[serde(default)]
    pub work_ref: Option<String>,
    #[serde(default)]
    pub development_style: Option<String>,
    #[serde(default)]
    pub superseded: bool,
    pub shortname: String,
    pub stressor_id: String,
    pub system: String,
    pub git_ref: String,
    pub break_condition: String,
    #[serde(default)]
    pub approach: Approach,
    pub design_note: Option<String>,
    pub predicted: BTreeSet<String>,
    pub touched: Option<BTreeSet<String>>,
    pub unmapped_paths: BTreeSet<String>,
    #[serde(default)]
    pub unmapped_modules: BTreeSet<String>,
    #[serde(default)]
    pub touched_paths: Option<BTreeSet<String>>,
    #[serde(default)]
    pub touched_modules: Option<BTreeSet<String>>,
    #[serde(default)]
    pub signatures: Option<Vec<String>>,
    #[serde(default)]
    pub unparsed: Vec<serde_json::Value>,
    #[serde(default)]
    pub unowned: Vec<String>,
    #[serde(default)]
    pub provenance_unchecked: bool,
    #[serde(default)]
    pub report_base: Option<String>,
    #[serde(default)]
    pub report_head: Option<String>,
    pub cost: Cost,
    pub verdict: Option<Verdict>,
    pub notes: String,
    pub legibility: Option<String>,
    pub legibility_score: Option<u8>,
}
#[derive(Serialize, Deserialize)]
struct ProbeRow {
    shortname: String,
    evidence: String,
}
#[derive(Serialize)]
pub struct Mapping {
    hits: BTreeSet<String>,
    misses: BTreeSet<String>,
    over_coupling: BTreeSet<String>,
}
impl Probe {
    pub fn mapping(&self) -> Option<Mapping> {
        self.touched.as_ref().map(|touched| Mapping {
            hits: self.predicted.intersection(touched).cloned().collect(),
            misses: touched.difference(&self.predicted).cloned().collect(),
            over_coupling: self.predicted.difference(touched).cloned().collect(),
        })
    }
}
pub fn load(dir: &Path) -> Result<Vec<Probe>> {
    let path = dir.join("probes.csv");
    if !path.exists() {
        return Ok(vec![]);
    }
    csv::Reader::from_path(path)?
        .deserialize::<ProbeRow>()
        .map(|row| {
            let row = row?;
            let mut probe: Probe = serde_json::from_str(&row.evidence)?;
            super::probe_git::overlay_ref(&mut probe);
            anyhow::ensure!(
                probe.shortname == row.shortname,
                "probe row key disagrees with evidence"
            );
            Ok(probe)
        })
        .collect()
}
pub(super) fn write(dir: &Path, probes: &[Probe]) -> Result<()> {
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(Vec::new());
    writer.write_record(["shortname", "evidence"])?;
    for p in probes {
        writer.serialize(ProbeRow {
            shortname: p.shortname.clone(),
            evidence: serde_json::to_string(p)?,
        })?;
    }
    let bytes = writer.into_inner()?;
    std::fs::write(dir.join("probes.csv.tmp"), bytes)?;
    std::fs::rename(dir.join("probes.csv.tmp"), dir.join("probes.csv"))?;
    Ok(())
}
fn stressor_id(dir: &Path, name: &str) -> Result<String> {
    stressors::load(dir)?
        .into_iter()
        .find(|s| s.shortname == name)
        .map(|s| s.id)
        .with_context(|| format!("unknown stressor '{name}'; add a stressor first"))
}
fn prediction(dir: &Path, id: &str) -> Result<BTreeSet<String>> {
    Ok(residues::load(dir)?
        .into_iter()
        .filter(|r| r.force_id == id && r.is_coupled())
        .map(|r| r.component_id)
        .collect())
}
fn require_label(name: &str, flag: &str) -> Result<()> {
    anyhow::ensure!(
        !name.trim().is_empty() && !name.contains(['\n', '\r', '\t']),
        "{flag} must be a nonblank single-line label"
    );
    Ok(())
}
fn validate_components(dir: &Path, names: &BTreeSet<String>) -> Result<()> {
    let known: BTreeSet<_> = components::load(dir)?
        .into_iter()
        .map(|c| c.name)
        .chain(std::iter::once("whole-system".into()))
        .collect();
    for name in names {
        anyhow::ensure!(
            known.contains(name),
            "unknown component '{name}'; add component first"
        );
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
pub(super) struct PathMapping {
    pub component: String,
    pub glob: String,
}
pub(super) fn path_mappings(dir: &Path) -> Result<Vec<PathMapping>> {
    let path = dir.join("component_paths.csv");
    if !path.exists() {
        return Ok(vec![]);
    }
    csv::Reader::from_path(path)?
        .deserialize()
        .map(|r| Ok(r?))
        .collect()
}
pub(super) fn glob_regex(glob: &str) -> Result<regex::Regex> {
    // Only *, ** and ? are supported; escaping every other character keeps the grammar explicit.
    let mut pattern = String::from("^");
    let mut chars = glob.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    chars.next();
                    pattern.push_str("(?:.*/)?");
                } else {
                    pattern.push_str(".*");
                }
            }
            '*' => pattern.push_str("[^/]*"),
            '?' => pattern.push_str("[^/]"),
            _ => pattern.push_str(&regex::escape(&c.to_string())),
        }
    }
    pattern.push('$');
    Ok(regex::Regex::new(&pattern)?)
}
pub fn map(dir: &Path, component: String, glob: String) -> Result<()> {
    validate_components(dir, &BTreeSet::from([component.clone()]))?;
    require_label(&glob, "--glob")?;
    glob_regex(&glob)?;
    let confirmation = format!("Mapped {glob} to {component}");
    let mut mappings = path_mappings(dir)?;
    if !mappings
        .iter()
        .any(|m| m.component == component && m.glob == glob)
    {
        mappings.push(PathMapping { component, glob });
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    for m in mappings {
        writer.serialize(m)?;
    }
    std::fs::write(dir.join("component_paths.csv"), writer.into_inner()?)?;
    println!("{confirmation}");
    Ok(())
}
pub fn save(dir: &Path, args: ProbeArgs, adding: bool) -> Result<()> {
    let mut probes = load(dir)?;
    require_label(&args.shortname, "--shortname")?;
    let index = probes.iter().position(|p| p.shortname == args.shortname);
    let mut p = if adding {
        anyhow::ensure!(index.is_none(), "probe '{}' already exists", args.shortname);
        let id = stressor_id(
            dir,
            args.stressor
                .as_deref()
                .context("add probe requires --stressor")?,
        )?;
        Probe {
            model: None,
            effort: None,
            superseded_reason: None,
            git: super::probe_git::GitEvidence::default(),
            work_ref: None,
            development_style: None,
            superseded: false,
            shortname: args.shortname.clone(),
            predicted: prediction(dir, &id)?,
            stressor_id: id,
            system: args.system.clone().context("add probe requires --system")?,
            break_condition: if args.approach == Some(Approach::Encounter) {
                args.break_condition.clone().unwrap_or_default()
            } else {
                args.break_condition
                    .clone()
                    .context("add probe requires --break-condition before the run")?
            },
            git_ref: String::new(),
            approach: args.approach.unwrap_or_default(),
            design_note: None,
            unmapped_modules: BTreeSet::new(),
            touched_paths: None,
            touched_modules: None,
            signatures: None,
            unparsed: vec![],
            unowned: vec![],
            provenance_unchecked: false,
            report_base: None,
            report_head: None,
            touched: None,
            unmapped_paths: BTreeSet::new(),
            cost: Cost::default(),
            verdict: None,
            notes: String::new(),
            legibility: None,
            legibility_score: None,
        }
    } else {
        let p = probes[index.context("evidence not found; use list probes")?].clone();
        anyhow::ensure!(
            args.stressor.is_none() && args.system.is_none() && args.approach.is_none(),
            "stressor, system and approach are immutable; record a new probe"
        );
        anyhow::ensure!(
            p.verdict.is_none() || (args.break_condition.is_none() && args.design_note.is_none()),
            "completed probe condition and design note are immutable; record a new probe"
        );
        p
    };
    require_label(&p.system, "--system")?;
    if let Some(v) = args.work_ref {
        p.work_ref = Some(v);
    }
    if let Some(v) = args.development_style {
        p.development_style = Some(v);
    }
    if let Some(v) = args.model {
        p.model = Some(v);
    }
    if let Some(v) = args.effort {
        p.effort = Some(v);
    }
    if let Some(v) = args.superseded_reason {
        p.superseded_reason = Some(v);
    }
    if args.superseded {
        anyhow::ensure!(
            p.superseded_reason
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty()),
            "--superseded requires --superseded-reason"
        );
        p.superseded = true;
    }
    if p.approach != Approach::Encounter {
        anyhow::ensure!(
            p.model.as_ref().is_some_and(|v| !v.trim().is_empty())
                && p.effort.as_ref().is_some_and(|v| !v.trim().is_empty()),
            "blind and designed probes require --model and --effort"
        );
    }
    if p.approach == Approach::Encounter {
        anyhow::ensure!(
            p.work_ref.as_ref().is_some_and(|v| !v.trim().is_empty())
                && p.development_style
                    .as_ref()
                    .is_some_and(|v| !v.trim().is_empty()),
            "encounter requires --work-ref and --development-style"
        );
        anyhow::ensure!(
            args.git_ref.is_none(),
            "encounters use --work-ref, not a throwaway --git-ref"
        );
    } else {
        anyhow::ensure!(
            p.work_ref.is_none() && p.development_style.is_none() && !p.superseded,
            "work refs, development styles and supersession apply to encounters"
        );
    }
    if let Some(v) = args.git_ref {
        p.git.commit = None;
        p.git.branch = None;
        p.git_ref = v;
    }
    if let Some(v) = args.break_condition {
        p.break_condition = v;
    }
    if let Some(v) = args.design_note {
        p.design_note = Some(v);
    }
    if p.approach == Approach::Designed {
        anyhow::ensure!(
            p.design_note.as_ref().is_some_and(|v| !v.trim().is_empty()),
            "designed probe requires --design-note written before the change"
        );
    } else {
        anyhow::ensure!(
            args.legibility.is_none() && args.legibility_score.is_none(),
            "legibility applies only to designed probes"
        );
    }
    if let Some(v) = args.verdict {
        if let Some(repo) = &p.git.repo {
            if let Ok(commit) = git_output(
                repo,
                &[
                    "rev-parse",
                    "--verify",
                    &format!("{}^{{commit}}", p.git_ref),
                ],
            ) {
                p.git.commit = Some(commit);
            }
        }
        p.verdict = Some(v);
    }
    if let Some(v) = args.notes {
        p.notes = v;
    }
    if let Some(v) = args.legibility {
        p.legibility = Some(v);
    }
    if let Some(v) = args.legibility_score {
        p.legibility_score = Some(v);
    }
    if args.observed_empty || !args.touched_component.is_empty() || !args.touched_path.is_empty() {
        anyhow::ensure!(
            !args.observed_empty
                || (args.touched_component.is_empty() && args.touched_path.is_empty()),
            "--observed-empty cannot be combined with touched components or paths"
        );
        let mut touched: BTreeSet<String> = args.touched_component.into_iter().collect();
        let paths: BTreeSet<_> = args.touched_path.into_iter().collect();
        let (mapped, unmapped) = map_observations(dir, &paths)?;
        touched.extend(mapped);
        p.unmapped_paths = unmapped;
        p.unmapped_modules.clear();
        p.touched_paths = Some(paths);
        p.touched_modules = None;
        validate_components(dir, &touched)?;
        p.touched = Some(touched);
    }
    merge_cost(
        &mut p.cost,
        Cost {
            files_changed: args.files_changed,
            modules_touched: args.modules_touched,
            signatures_changed: args.signatures_changed,
            owners_crossed: args.owners_crossed,
            tests_broken: args.tests_broken,
        },
    );
    if let Some(days) = args.max_age_days {
        p.git.max_age_days = Some(days);
    }
    super::probe_git::prepare(
        dir,
        &mut p,
        args.repo,
        args.system_ref,
        args.expires,
        args.config_path.as_deref(),
    )?;
    super::probe_git::sync(dir, &p)?;
    if let Some(index) = index {
        probes[index] = p;
    } else {
        probes.push(p);
    }
    write(dir, &probes)?;
    if adding {
        println!(
            "Added {} {}",
            if args.approach == Some(Approach::Encounter) {
                "encounter"
            } else {
                "probe"
            },
            args.shortname
        );
    }
    Ok(())
}
fn merge_cost(old: &mut Cost, new: Cost) {
    if new.files_changed.is_some() {
        old.files_changed = new.files_changed;
    }
    if new.modules_touched.is_some() {
        old.modules_touched = new.modules_touched;
    }
    if new.signatures_changed.is_some() {
        old.signatures_changed = new.signatures_changed;
    }
    if new.owners_crossed.is_some() {
        old.owners_crossed = new.owners_crossed;
    }
    if new.tests_broken.is_some() {
        old.tests_broken = new.tests_broken;
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CostReport {
    files_changed: Option<u64>,
    modules_touched: Option<u64>,
    signatures_changed: Option<u64>,
    owners_crossed: Option<u64>,
    tests_broken: Option<u64>,
    paths: Option<BTreeSet<String>>,
    modules: Option<BTreeSet<String>>,
    signatures: Option<Vec<String>>,
    unparsed: Option<Vec<serde_json::Value>>,
    base: Option<String>,
    head: Option<String>,
    diff: Option<String>,
    #[serde(rename = "schema")]
    _schema: Option<serde_json::Value>,
    #[serde(rename = "repo")]
    _repo: Option<String>,
    #[serde(rename = "owners")]
    _owners: Option<Vec<String>>,
    #[serde(rename = "unowned")]
    unowned: Option<Vec<String>>,
}
fn map_observations(
    dir: &Path,
    paths: &BTreeSet<String>,
) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mappings = path_mappings(dir)?
        .into_iter()
        .map(|m| Ok((m.component, glob_regex(&m.glob)?)))
        .collect::<Result<Vec<_>>>()?;
    let mut touched = BTreeSet::new();
    let mut unmapped = BTreeSet::new();
    for path in paths {
        anyhow::ensure!(
            !Path::new(path).is_absolute() && !path.split('/').any(|v| v == ".."),
            "touched paths/modules must be repository-relative"
        );
        let matches: BTreeSet<_> = mappings
            .iter()
            .filter(|(_, pattern)| pattern.is_match(path))
            .map(|(c, _)| c.clone())
            .collect();
        if matches.is_empty() {
            unmapped.insert(path.clone());
        }
        touched.extend(matches);
    }
    validate_components(dir, &touched)?;
    Ok((touched, unmapped))
}
fn module_covered_by_paths(probe: &Probe, module: &str) -> bool {
    let Some(paths) = &probe.touched_paths else {
        return false;
    };
    let members: Vec<_> = paths
        .iter()
        .filter(|path| {
            let parts: Vec<_> = path.split('/').collect();
            let name = if parts.len() > 2 && matches!(parts[0], "lib" | "src") {
                parts[1]
            } else if parts.len() > 1 {
                parts[0]
            } else {
                "."
            };
            name == module
        })
        .collect();
    !members.is_empty()
        && members
            .iter()
            .all(|path| !probe.unmapped_paths.contains(*path))
}

pub fn import(dir: &Path, name: &str, report: &Path, force: bool) -> Result<()> {
    let report: CostReport = serde_json::from_slice(&std::fs::read(report)?)?;
    let new = Cost {
        files_changed: report.files_changed,
        modules_touched: report.modules_touched,
        signatures_changed: report.signatures_changed,
        owners_crossed: report.owners_crossed,
        tests_broken: report.tests_broken,
    };
    anyhow::ensure!(
        new.files_changed.is_some()
            || new.modules_touched.is_some()
            || new.signatures_changed.is_some()
            || new.owners_crossed.is_some()
            || new.tests_broken.is_some()
            || report.paths.is_some()
            || report.modules.is_some()
            || report.signatures.is_some(),
        "report must contain measured counters or evidence arrays"
    );
    let mut probes = load(dir)?;
    let p = probes
        .iter_mut()
        .find(|p| p.shortname == name)
        .context("evidence not found; use list probes")?;
    anyhow::ensure!(
        report.diff.as_deref().is_none_or(|v| v == "merge-base"),
        "report diff must be merge-base"
    );
    if let Some(head) = &report.head {
        let encounter_head = p.work_ref.as_deref().and_then(|reference| {
            git_output(
                dir,
                &[
                    "rev-parse",
                    "--verify",
                    &format!(
                        "{}^{{commit}}",
                        reference.rsplit("..").next().unwrap_or(reference)
                    ),
                ],
            )
            .ok()
        });
        let tip = p
            .git
            .repo
            .as_ref()
            .zip(p.git.branch.as_ref())
            .and_then(|(repo, branch)| {
                git_output(
                    repo,
                    &["rev-parse", "--verify", &format!("{branch}^{{commit}}")],
                )
                .ok()
            });
        anyhow::ensure!(force || p.git.commit.as_ref() == Some(head) || tip.as_ref() == Some(head) || (p.approach == Approach::Encounter && encounter_head.as_ref() == Some(head)),
            "report head {head} does not match evidence {} recorded commit or branch tip; use --force to acknowledge this mismatch",
            p.shortname);
    }
    // An import represents one observation; missing measurements stay absent.
    p.provenance_unchecked =
        report.head.is_none() && (report._schema.is_some() || report.paths.is_some());
    p.unparsed = report.unparsed.unwrap_or_default();
    p.unowned = report.unowned.unwrap_or_default();
    p.cost = new;
    p.report_base = report.base;
    p.report_head = report.head;
    p.touched_paths = report.paths;
    p.touched_modules = report.modules;
    p.signatures = report.signatures;
    p.touched = None;
    p.unmapped_paths.clear();
    p.unmapped_modules.clear();
    if p.touched_paths.is_some() || p.touched_modules.is_some() {
        let (mut touched, unmatched_paths) =
            map_observations(dir, p.touched_paths.as_ref().unwrap_or(&BTreeSet::new()))?;
        let (modules, unmatched_modules) =
            map_observations(dir, p.touched_modules.as_ref().unwrap_or(&BTreeSet::new()))?;
        touched.extend(modules);
        p.touched = Some(touched);
        p.unmapped_paths = unmatched_paths;
        p.unmapped_modules = unmatched_modules
            .into_iter()
            .filter(|module| !module_covered_by_paths(p, module))
            .collect();
    }
    super::probe_git::prepare(dir, p, None, None, None, None)?;
    super::probe_git::sync(dir, p)?;
    let files = p
        .cost
        .files_changed
        .map(|n| n.to_string())
        .unwrap_or("?".into());
    let modules = p
        .cost
        .modules_touched
        .map(|n| n.to_string())
        .unwrap_or("?".into());
    write(dir, &probes)?;
    println!("Imported cost into {name}: {files} files, {modules} modules");
    Ok(())
}

pub fn remove(dir: &Path, name: &str) -> Result<()> {
    let mut probes = load(dir)?;
    let index = probes
        .iter()
        .position(|p| p.shortname == name)
        .context("evidence not found; use list probes")?;
    super::probe_git::unpin(dir, &probes[index])?;
    probes.remove(index);
    write(dir, &probes)
}
pub fn list(dir: &Path, stressor: Option<&str>, system: Option<&str>, json: bool) -> Result<()> {
    let id = stressor.map(|s| stressor_id(dir, s)).transpose()?;
    let probes: Vec<_> = load(dir)?
        .into_iter()
        .filter(|p| {
            id.as_ref().is_none_or(|id| p.stressor_id == *id)
                && system.is_none_or(|s| p.system == s)
        })
        .collect();
    if json {
        let values = probes
            .iter()
            .map(|p| {
                let mut v = serde_json::to_value(p)?;
                v["mapping"] = serde_json::to_value(p.mapping())?;
                let freshness = super::probe_git::freshness(p);
                v["state"] = serde_json::to_value(freshness.state)?;
                v["freshness"] = serde_json::to_value(freshness)?;
                Ok(v)
            })
            .collect::<Result<Vec<_>>>()?;
        println!("{}", serde_json::to_string_pretty(&values)?);
    } else {
        print_comparison(probes);
    }
    Ok(())
}
fn names(set: &BTreeSet<String>) -> String {
    if set.is_empty() {
        "-".into()
    } else {
        set.iter().cloned().collect::<Vec<_>>().join(",")
    }
}
fn print_comparison(mut probes: Vec<Probe>) {
    probes.sort_by_key(|p| {
        (
            p.system.clone(),
            if p.superseded {
                3
            } else {
                match p.approach {
                    Approach::Encounter => 0,
                    Approach::Designed => 1,
                    Approach::Blind => 2,
                }
            },
            p.shortname.clone(),
        )
    });
    println!("system\tevidence\tapproach\thits\tmisses\tover-coupling\tunmapped-paths\tunmapped-modules\tfiles_changed\tmodules_touched\tsignatures_changed\towners_crossed\ttests_broken\tverdict\tstate\tfreshness-reasons");
    for p in probes {
        let (hits, misses, over) = p
            .mapping()
            .map(|m| (names(&m.hits), names(&m.misses), names(&m.over_coupling)))
            .unwrap_or(("?".into(), "?".into(), "?".into()));
        let count = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or("?".into());
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p.system,
            p.shortname,
            match p.approach {
                Approach::Encounter => "encounter",
                Approach::Designed => "designed",
                Approach::Blind => "blind",
            },
            hits,
            misses,
            over,
            names(&p.unmapped_paths),
            names(&p.unmapped_modules),
            count(p.cost.files_changed),
            count(p.cost.modules_touched),
            count(p.cost.signatures_changed),
            count(p.cost.owners_crossed),
            count(p.cost.tests_broken),
            p.verdict
                .map(|v| match v {
                    Verdict::Survives => "survives",
                    Verdict::Breaks => "breaks",
                    Verdict::Inconclusive => "inconclusive",
                })
                .unwrap_or("pending"),
            super::probe_git::state(&p).unwrap_or("unknown"),
            evidence_notes(&p).join("; ")
        );
    }
}
fn evidence_notes(p: &Probe) -> Vec<String> {
    let mut notes: Vec<_> = super::probe_git::freshness(p)
        .reasons
        .iter()
        .map(|r| format!("{}: {}", r.kind, r.reason))
        .collect();
    if !p.unparsed.is_empty() {
        notes.push(format!(
            "signatures incomplete: {}",
            serde_json::to_string(&p.unparsed).unwrap_or_default()
        ));
    }
    if p.provenance_unchecked {
        notes.push("provenance was not checked: report has no head".into());
    }
    if !p.unowned.is_empty() {
        notes.push(format!(
            "owners {} ({} files unowned)",
            p.cost
                .owners_crossed
                .map(|n| n.to_string())
                .unwrap_or("?".into()),
            p.unowned.len()
        ));
    }
    notes
}
pub fn warnings(dir: &Path) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    let stressors = stressors::load(dir)?;
    let mut all = load(dir)?;
    all.sort_by_key(|p| {
        if p.approach == Approach::Encounter {
            0
        } else if p.approach == Approach::Designed {
            1
        } else {
            2
        }
    });
    for p in all.into_iter().filter(|p| !p.superseded) {
        let kind = if p.approach == Approach::Encounter {
            "encounter"
        } else {
            "probe"
        };
        for note in evidence_notes(&p) {
            if note.starts_with("signatures incomplete")
                || note.starts_with("provenance")
                || note.starts_with("owners ")
            {
                warnings.push(format!("{kind} {}: {note}", p.shortname));
            }
        }
        let freshness = super::probe_git::freshness(&p);
        for reason in freshness.reasons {
            let state = if freshness.state == reason.kind {
                reason.kind.clone()
            } else {
                format!("{} / {}", freshness.state, reason.kind)
            };
            warnings.push(format!(
                "{kind} {}: {}: {}",
                p.shortname, state, reason.reason
            ));
        }
        if p.approach != Approach::Encounter
            && (p.model.as_ref().is_none_or(|v| v.trim().is_empty())
                || p.effort.as_ref().is_none_or(|v| v.trim().is_empty()))
        {
            warnings.push(format!(
                "{kind} {}: model or effort not recorded",
                p.shortname
            ));
        }
        if p.approach != Approach::Encounter && p.break_condition.trim().is_empty() {
            warnings.push(format!("{kind} {}: empty break condition", p.shortname));
        }
        if p.approach != Approach::Encounter && p.verdict.is_some() && p.git_ref.trim().is_empty() {
            warnings.push(format!("{kind} {}: verdict has no git ref", p.shortname));
        }
        if p.approach == Approach::Designed
            && p.design_note.as_ref().is_none_or(|v| v.trim().is_empty())
        {
            warnings.push(format!(
                "{kind} {}: designed approach has no design note",
                p.shortname
            ));
        }
        let current = prediction(dir, &p.stressor_id)?;
        if let Some(mapping) = p.mapping() {
            for component in mapping.misses.difference(&current) {
                let name = stressors
                    .iter()
                    .find(|s| s.id == p.stressor_id)
                    .map(|s| s.shortname.as_str())
                    .unwrap_or(&p.stressor_id);
                let others = residues::load(dir)?
                    .into_iter()
                    .filter(|r| {
                        r.component_id == *component
                            && r.is_coupled()
                            && r.force_id != p.stressor_id
                    })
                    .filter_map(|r| {
                        stressors
                            .iter()
                            .find(|s| s.id == r.force_id)
                            .map(|s| s.shortname.clone())
                    })
                    .collect::<BTreeSet<_>>();
                warnings.push(format!("{kind} {}: possible hyperliminal coupling at component {} (other stressors: {})", p.shortname, component, if others.is_empty() { "none mapped".into() } else { names(&others) }));
                warnings.push(format!(
                    "{kind} {} / component {} / stressor {} / system {}: unresolved mapping miss",
                    p.shortname, component, name, p.system
                ));
            }
        }
        for module in &p.unmapped_modules {
            if module_covered_by_paths(&p, module) {
                continue;
            }
            warnings.push(format!(
                "{kind} {}: unmapped touched module {module}; use probe map with a module glob",
                p.shortname
            ));
        }
        for path in &p.unmapped_paths {
            warnings.push(format!(
                "{kind} {}: unmapped touched path {path}; use probe map",
                p.shortname
            ));
        }
    }
    Ok(warnings)
}
pub fn run(cfg: &crate::config::Config, op: ProbeOp) -> Result<()> {
    if let ProbeOp::BranchCheck = op {
        anyhow::ensure!(
            super::probe_git::is_probe_branch(cfg)?,
            "current branch is not a recorded probe or configured probe-prefix branch"
        );
        return Ok(());
    }
    if let ProbeOp::Suggest { max, system } = op {
        return suggest(
            &super::metadata_dir(cfg)?,
            system.as_deref(),
            max,
            &cfg.config_path,
        );
    }
    if let ProbeOp::Prune { apply: false, .. } = op {
        return prune(&super::metadata_dir(cfg)?, false, false);
    }

    if let ProbeOp::Compare { stressor } = op {
        return list(&super::metadata_dir(cfg)?, Some(&stressor), None, false);
    }
    let force = match &op {
        ProbeOp::Expire { force, .. }
        | ProbeOp::Prune { force, .. }
        | ProbeOp::Import { force, .. }
        | ProbeOp::Map { force, .. }
        | ProbeOp::Rename { force, .. } => *force,
        _ => false,
    };
    super::write_authorization::require(cfg)?;
    let dir = super::metadata_dir_for_mutation(cfg)?;
    let session = super::integrity::sessions::begin_mutation(&dir, force)?;
    match op {
        ProbeOp::Expire {
            shortname, reason, ..
        } => expire(&dir, &shortname, &reason)?,
        ProbeOp::Prune { apply, force } => prune(&dir, apply, force)?,
        ProbeOp::Rename {
            shortname,
            new_ref,
            force,
        } => {
            let mut records = load(&dir)?;
            let p = records
                .iter_mut()
                .find(|p| p.shortname == shortname)
                .context("evidence not found")?;
            anyhow::ensure!(
                p.approach != Approach::Encounter,
                "encounters have no probe branch"
            );
            let repo = p.git.repo.as_ref().context("probe has no repository")?;
            let branch = if new_ref.starts_with("refs/heads/") {
                new_ref.clone()
            } else {
                format!("refs/heads/{new_ref}")
            };
            anyhow::ensure!(
                git_output(repo, &["check-ref-format", &branch]).is_ok(),
                "invalid destination branch {new_ref}; use a valid branch name"
            );
            let existing = git_output(
                repo,
                &["rev-parse", "--verify", &format!("{branch}^{{commit}}")],
            )
            .ok();
            let moving = existing.is_none();
            let old_branch = p.git.branch.as_ref();
            let tip = existing.or_else(|| old_branch.and_then(|old| {
                git_output(repo, &["rev-parse", "--verify", &format!("{old}^{{commit}}")]).ok()
            })).with_context(|| format!("destination {new_ref} and the former probe branch are unavailable; create the branch at the retained commit, then run residual probe rename {shortname} {new_ref}"))?;
            let retained = super::probe_git::retained_commit(repo, &p.shortname);
            let protected =
                super::probe_git::protected_ref(repo, p.git.system_ref.as_deref(), &branch);
            let discards = retained
                .as_ref()
                .is_some_and(|old| !super::probe_git::descends_from(repo, old, &tip));
            anyhow::ensure!(force || (!protected && !discards),"ref {branch} is protected or would discard retained work; use --force to acknowledge the consequence");
            if force && discards {
                println!(
                    "Replacing retained commit {} with {tip}; retained work may become unreachable",
                    retained.as_deref().unwrap_or("unknown")
                );
                git_output(
                    repo,
                    &[
                        "update-ref",
                        &format!("refs/residual/probes/{}", p.shortname),
                        &tip,
                    ],
                )?;
            }
            if force && protected {
                println!(
                    "Reattaching to protected ref {branch}; commit verification remains enabled"
                );
            }
            if moving {
                move_probe_branch(
                    repo,
                    old_branch.context("probe has no current branch")?,
                    &branch,
                    &tip,
                )?;
            }
            let confirmation = format!("Reattached probe {shortname} to {branch}");
            p.git_ref = branch.clone();
            p.git.branch = Some(branch);
            p.git.commit = None;
            super::probe_git::prepare(&dir, p, None, None, None, Some(&cfg.config_path))?;
            super::probe_git::sync(&dir, p).with_context(|| {
                if moving {
                    format!("branch already moved to {new_ref}; re-run residual probe rename {shortname} {new_ref} to finish updating the index")
                } else {
                    format!("probe index was not updated; re-run residual probe rename {shortname} {new_ref}")
                }
            })?;
            write(&dir, &records)?;
            println!("{confirmation}");
        }
        ProbeOp::BranchCheck => bail!("branch checks are read-only"),
        ProbeOp::Suggest { .. } => bail!("suggestions are read-only"),
        ProbeOp::Guard { .. } => bail!("guard is dispatched before metadata loading"),
        ProbeOp::Import {
            json,
            shortname,
            force,
        } => import(&dir, &shortname, &json, force)?,
        ProbeOp::Map {
            component, glob, ..
        } => map(&dir, component, glob)?,
        ProbeOp::Compare { .. } => bail!("comparison is read-only"),
    }
    session.commit()?;
    super::git_sidecar::persist_if_sidecar(cfg, &dir)
}

#[derive(Subcommand)]
pub enum EvidenceOp {
    /// List force-named commits without recorded encounters (latest 256 by default).
    #[command(alias = "suggest")]
    Uncaptured {
        #[arg(long)]
        range: Option<String>,
    },
}
pub fn suggest_evidence(cfg: &crate::config::Config, op: EvidenceOp) -> Result<()> {
    let EvidenceOp::Uncaptured { range } = op;
    let dir = super::metadata_dir(cfg)?;
    let forces = stressors::load(&dir)?;
    let evidence = load(&dir)?;
    let mut covered = BTreeSet::new();
    for p in evidence
        .into_iter()
        .filter(|p| p.approach == Approach::Encounter)
    {
        if let Some(reference) = p.work_ref {
            if let Ok(commits) = if reference.contains("..") {
                git_output(&cfg.repo_root, &["rev-list", &reference])
            } else {
                git_output(
                    &cfg.repo_root,
                    &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
                )
            } {
                covered.extend(commits.lines().map(str::to_owned));
            }
        }
    }
    let patterns = forces
        .iter()
        .map(|stressor| {
            regex::Regex::new(&format!(
                r"(^|[^a-zA-Z0-9_-]){}($|[^a-zA-Z0-9_-])",
                regex::escape(&stressor.shortname)
            ))
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut args = vec!["log", "--format=%H%x09%s"];
    if range.is_none() {
        args.push("--max-count=256");
    }
    args.extend([range.as_deref().unwrap_or("HEAD"), "--"]);
    let log = git_output(&cfg.repo_root, &args)?;
    for line in log.lines() {
        let Some((oid, subject)) = line.split_once('\t') else {
            continue;
        };
        if covered.contains(oid) {
            continue;
        }
        let force_id =
            crate::verification::commit_msg::parse_force_subject(subject).map(|(_, id, _)| id);
        for (stressor, pattern) in forces.iter().zip(&patterns) {
            let named_by_id = force_id
                .as_ref()
                .is_some_and(|id| id.eq_ignore_ascii_case(&stressor.id));
            if !stressor.shortname.is_empty() && (named_by_id || pattern.is_match(subject)) {
                println!("{}\t{}\t{}", oid, stressor.shortname, subject);
            }
        }
    }
    Ok(())
}
pub(super) fn git_output(repo: &Path, args: &[&str]) -> Result<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

fn expire(dir: &Path, name: &str, reason: &str) -> Result<()> {
    let mut probes = load(dir)?;
    let p = probes
        .iter_mut()
        .find(|p| p.shortname == name)
        .context("probe not found")?;
    anyhow::ensure!(
        p.approach != Approach::Encounter,
        "encounters are history; use update evidence --superseded"
    );
    require_label(reason, "--reason")?;
    p.git.expiry_reason = Some(reason.to_owned());
    p.git.expires = Some(chrono::Local::now().date_naive().to_string());
    super::probe_git::sync(dir, p)?;
    write(dir, &probes)
}
fn unresolved_misses(dir: &Path, p: &Probe) -> Result<BTreeSet<String>> {
    let current = prediction(dir, &p.stressor_id)?;
    Ok(p.mapping()
        .map(|m| m.misses.difference(&current).cloned().collect())
        .unwrap_or_default())
}
fn prune(dir: &Path, apply: bool, force: bool) -> Result<()> {
    let probes = load(dir)?;
    // Preflight the whole operation before removing any pins or records.
    let mut blocked = Vec::new();
    for p in &probes {
        if super::probe_git::state(p)? != "expired" {
            continue;
        }
        let misses = unresolved_misses(dir, p)?;
        if !apply {
            println!("Would prune {}", p.shortname);
        }
        if !misses.is_empty() {
            println!(
                "  unresolved mapping misses: {}; possible hyperliminal coupling: {}",
                names(&misses),
                names(&misses)
            );
            blocked.push(p.shortname.clone());
        }
    }
    anyhow::ensure!(!apply || force || blocked.is_empty(),
        "expired probes have unresolved mapping misses: {}; resolve them in the matrix or use --force to discard this evidence", blocked.join(","));
    if apply {
        let mut keep = Vec::new();
        for p in probes {
            if super::probe_git::state(&p)? == "expired" {
                super::probe_git::unpin(dir, &p)?;
                println!("Pruned {}", p.shortname);
            } else {
                keep.push(p);
            }
        }
        write(dir, &keep)?;
    }
    Ok(())
}

pub fn suggest(dir: &Path, system: Option<&str>, max: usize, config_path: &Path) -> Result<()> {
    let all = load(dir)?;
    let mut systems: BTreeSet<String> = all.iter().map(|p| p.system.clone()).collect();
    if let Some(system) = system {
        systems = BTreeSet::from([system.to_owned()]);
    }
    if systems.is_empty() {
        systems.insert(super::config::probe_default_system(config_path)?);
    }
    let mut ranked = Vec::new();
    let stressors = stressors::load(dir)?;
    let residues = residues::load(dir)?;
    for stressor in &stressors {
        let predicted = prediction(dir, &stressor.id)?;
        for system in &systems {
            let runs: Vec<_> = all
                .iter()
                .filter(|p| p.stressor_id == stressor.id && p.system == *system && !p.superseded)
                .collect();
            let misses = runs
                .iter()
                .filter_map(|p| p.touched.as_ref())
                .flatten()
                .filter(|c| !predicted.contains(*c))
                .cloned()
                .collect::<BTreeSet<_>>()
                .len();
            if runs.iter().any(|p| {
                p.approach == Approach::Encounter && (p.touched.is_some() || p.verdict.is_some())
            }) && misses == 0
            {
                continue;
            }
            let mut inputs = Vec::new();
            let encounter_misses = runs
                .iter()
                .filter(|p| p.approach == Approach::Encounter)
                .filter_map(|p| p.touched.as_ref())
                .flatten()
                .filter(|c| !predicted.contains(*c))
                .cloned()
                .collect::<BTreeSet<_>>()
                .len();
            let attractors = residues
                .iter()
                .filter(|r| r.is_coupled() && predicted.contains(&r.component_id))
                .filter_map(|r| {
                    stressors
                        .iter()
                        .find(|s| s.id == r.force_id)
                        .map(|s| s.attractor_id.clone())
                })
                .chain(std::iter::once(stressor.attractor_id.clone()))
                .collect::<BTreeSet<_>>()
                .len();
            let pending_encounter = !runs.is_empty()
                && runs.iter().all(|p| {
                    p.approach == Approach::Encounter && p.touched.is_none() && p.verdict.is_none()
                });
            let base = if pending_encounter {
                inputs.push("encounter awaiting observation or verdict".to_owned());
                100
            } else if runs.is_empty() {
                inputs.push("no evidence".to_owned());
                100
            } else {
                let fresh: Vec<_> = runs
                    .iter()
                    .map(|p| super::probe_git::freshness(p))
                    .collect();
                if fresh.iter().all(|f| f.state == "expired") {
                    inputs.push("all evidence expired".into());
                    90
                } else if fresh
                    .iter()
                    .all(|f| matches!(f.state, "stale" | "expired" | "unknown" | "not tracked"))
                {
                    inputs.push("evidence stale".into());
                    80
                } else if runs.iter().any(|p| {
                    let today = chrono::Local::now().date_naive();
                    let explicit = p
                        .git
                        .expires
                        .as_ref()
                        .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
                    let age_limit = p
                        .git
                        .created
                        .as_ref()
                        .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                        .zip(p.git.max_age_days)
                        .and_then(|(d, n)| d.checked_add_days(chrono::Days::new(u64::from(n))));
                    explicit
                        .into_iter()
                        .chain(age_limit)
                        .any(|d| (0..=7).contains(&(d - today).num_days()))
                }) {
                    inputs.push("expiry within 7 days".into());
                    70
                } else {
                    0
                }
            };
            for p in &runs {
                for r in super::probe_git::freshness(p).reasons {
                    inputs.push(format!("{} {}: {}", p.shortname, r.kind, r.reason));
                }
            }
            if base == 0 && misses == 0 {
                continue;
            }
            let score = base + misses * 20 + encounter_misses * 40 + predicted.len() + attractors;
            inputs.push(format!("base={base}; unresolved-misses={misses} x20; encounter-misses={encounter_misses} x40; components={}; attractors={attractors}; attractor={}", predicted.len(), stressor.attractor_id));
            ranked.push((
                score,
                stressor.shortname.clone(),
                system.clone(),
                inputs.join("; "),
            ));
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (score, stressor, system, reason) in ranked.into_iter().take(max) {
        println!("{}\t{}\tscore={}\t{}", stressor, system, score, reason);
    }
    Ok(())
}

/// Use one paired transaction so the protection hook can distinguish this rename
/// from deletion. Preserve every worktree's symbolic HEAD that named the old ref.
fn move_probe_branch(repo: &Path, old: &str, new: &str, tip: &str) -> Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let worktrees = git_output(repo, &["worktree", "list", "--porcelain", "-z"])?;
    let mut path = None;
    let mut heads = Vec::new();
    for field in worktrees.split('\0') {
        if let Some(value) = field.strip_prefix("worktree ") {
            path = Some(value);
        }
        if field.strip_prefix("branch ") == Some(old) {
            if let Some(path) = path {
                heads.push(path);
            }
        }
    }
    for record in worktrees.split("\0\0") {
        let Some(path) = record
            .split('\0')
            .find_map(|field| field.strip_prefix("worktree "))
        else {
            continue;
        };
        let Some(admin) = probe_worktree_admin(repo, path) else {
            eprintln!("residual: worktree {path} is unavailable; restore it and check for an unfinished rebase before continuing work");
            continue;
        };
        for state in ["rebase-merge/head-name", "rebase-apply/head-name"] {
            let location = admin.join(state);
            anyhow::ensure!(
                std::fs::read_to_string(location)
                    .ok()
                    .is_none_or(|name| name.trim() != old),
                "cannot rename {old} during a rebase; finish or abort the rebase first"
            );
        }
    }
    let mut child = Command::new("git")
        .env("RESIDUAL_PROBE_RENAME", format!("{old}\n{new}\n{tip}"))
        .args(["update-ref", "--stdin"])
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    write!(
        child
            .stdin
            .take()
            .context("Git transaction stdin unavailable")?,
        "start\ncreate {new} {tip}\ndelete {old} {tip}\nprepare\ncommit\n"
    )?;
    let output = child.wait_with_output()?;
    anyhow::ensure!(
        output.status.success(),
        "probe rename transaction refused: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for path in heads {
        let Some(admin) = probe_worktree_admin(repo, path) else {
            eprintln!("residual: branch moved to {new}, but HEAD for unavailable worktree {path} was not updated; restore it and run git symbolic-ref HEAD {new} there");
            continue;
        };
        git_output(
            repo,
            &[
                "--git-dir",
                &admin.to_string_lossy(),
                "symbolic-ref",
                "HEAD",
                new,
            ],
        )
        .with_context(|| {
            format!(
                "branch moved to {new}; restore HEAD in {path} with git symbolic-ref HEAD {new}"
            )
        })?;
    }
    Ok(())
}

/// Registered worktree metadata survives temporary loss of its checkout directory.
fn probe_worktree_admin(repo: &Path, path: &str) -> Option<std::path::PathBuf> {
    let common = git_output(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok()?;
    if let Ok(entries) = std::fs::read_dir(Path::new(&common).join("worktrees")) {
        for entry in entries.flatten() {
            if std::fs::read_to_string(entry.path().join("gitdir"))
                .ok()
                .is_some_and(|backlink| {
                    // Git anchors relative backlinks at this admin directory. Resolve
                    // lexically because the checkout itself may be temporarily absent.
                    let backlink = Path::new(backlink.trim());
                    let absolute = if backlink.is_absolute() {
                        backlink.to_path_buf()
                    } else {
                        entry.path().join(backlink)
                    };
                    // Lexical `..` ignores symlinks; manually edited symlink crossings
                    // can miss this match and fall through to the warning path.
                    let mut normalized = std::path::PathBuf::new();
                    for component in absolute.components() {
                        match component {
                            std::path::Component::ParentDir => {
                                normalized.pop();
                            }
                            std::path::Component::CurDir => {}
                            component => normalized.push(component.as_os_str()),
                        }
                    }
                    normalized.parent() == Some(Path::new(path))
                })
            {
                return Some(entry.path());
            }
        }
    }
    git_output(Path::new(path), &["rev-parse", "--absolute-git-dir"])
        .ok()
        .map(Into::into)
}

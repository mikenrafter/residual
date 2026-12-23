//! Probe evidence owns prediction snapshots, observed coupling, and measured change costs.
use std::{collections::BTreeSet, path::Path};
use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use super::{components, residues, stressors};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Approach { #[default] Blind, Designed }
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Verdict { Survives, Breaks, Inconclusive }
#[derive(Args)]
pub struct ProbeArgs {
    #[arg(long)] pub shortname: String,
    #[arg(long)] pub stressor: Option<String>,
    #[arg(long)] pub system: Option<String>,
    /// Throwaway branch or commit ref. Record the condition before running it.
    #[arg(long)] pub git_ref: Option<String>,
    #[arg(long)] pub break_condition: Option<String>,
    #[arg(long, value_enum)] pub approach: Option<Approach>,
    /// Path or ref to the note written before a designed change.
    #[arg(long)] pub design_note: Option<String>,
    #[arg(long, value_enum)] pub verdict: Option<Verdict>,
    #[arg(long)] pub notes: Option<String>,
    /// Observed components; repeats. Omitted means not measured yet.
    #[arg(long)] pub touched_component: Vec<String>,
    /// Repository-relative changed paths; map via `probe map`. Repeats.
    #[arg(long)] pub touched_path: Vec<String>,
    /// Record a measured empty touched set.
    #[arg(long)] pub observed_empty: bool,
    #[arg(long)] pub files_changed: Option<u64>,
    #[arg(long)] pub modules_touched: Option<u64>,
    #[arg(long)] pub signatures_changed: Option<u64>,
    #[arg(long)] pub owners_crossed: Option<u64>,
    #[arg(long)] pub tests_broken: Option<u64>,
    /// Reviewer's short assessment of a designed probe.
    #[arg(long)] pub legibility: Option<String>,
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=5))] pub legibility_score: Option<u8>,
}
#[derive(Subcommand)]
pub enum ProbeOp {
    /// Import any of the five documented cost counters from JSON.
    Import { json: std::path::PathBuf, #[arg(long)] shortname: String, #[arg(long)] force: bool },
    /// Compare mapping evidence first, then measured cost, across systems and approaches.
    Compare { stressor: String },
    /// Add a path glob for a registered component, stored in component_paths.csv.
    Map { #[arg(long)] component: String, #[arg(long)] glob: String, #[arg(long)] force: bool },
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    pub files_changed: Option<u64>, pub modules_touched: Option<u64>,
    pub signatures_changed: Option<u64>, pub owners_crossed: Option<u64>, pub tests_broken: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    pub shortname: String, pub stressor_id: String, pub system: String,
    pub git_ref: String, pub break_condition: String,
    #[serde(default)] pub approach: Approach,
    pub design_note: Option<String>, pub predicted: BTreeSet<String>,
    pub touched: Option<BTreeSet<String>>, pub unmapped_paths: BTreeSet<String>,
    pub cost: Cost, pub verdict: Option<Verdict>, pub notes: String,
    pub legibility: Option<String>, pub legibility_score: Option<u8>,
}
#[derive(Serialize, Deserialize)]
struct ProbeRow { shortname: String, evidence: String }
#[derive(Serialize)]
pub struct Mapping { hits: BTreeSet<String>, misses: BTreeSet<String>, over_coupling: BTreeSet<String> }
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
    if !path.exists() { return Ok(vec![]) }
    csv::Reader::from_path(path)?.deserialize::<ProbeRow>().map(|row| {
        let row = row?;
        let probe: Probe = serde_json::from_str(&row.evidence)?;
        anyhow::ensure!(probe.shortname == row.shortname, "probe row key disagrees with evidence");
        Ok(probe)
    }).collect()
}
fn write(dir: &Path, probes: &[Probe]) -> Result<()> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(["shortname", "evidence"])?;
    for p in probes { writer.serialize(ProbeRow { shortname: p.shortname.clone(), evidence: serde_json::to_string(p)? })?; }
    let bytes = writer.into_inner()?;
    std::fs::write(dir.join("probes.csv.tmp"), bytes)?;
    std::fs::rename(dir.join("probes.csv.tmp"), dir.join("probes.csv"))?;
    Ok(())
}
fn stressor_id(dir: &Path, name: &str) -> Result<String> {
    stressors::load(dir)?.into_iter().find(|s| s.shortname == name).map(|s| s.id)
        .with_context(|| format!("unknown stressor '{name}'; add a stressor first"))
}
fn prediction(dir: &Path, id: &str) -> Result<BTreeSet<String>> {
    Ok(residues::load(dir)?.into_iter().filter(|r| r.force_id == id && r.is_coupled()).map(|r| r.component_id).collect())
}
fn require_label(name: &str, flag: &str) -> Result<()> {
    anyhow::ensure!(!name.trim().is_empty() && !name.contains(['\n', '\r', '\t']), "{flag} must be a nonblank single-line label"); Ok(())
}
fn validate_components(dir: &Path, names: &BTreeSet<String>) -> Result<()> {
    let known: BTreeSet<_> = components::load(dir)?.into_iter().map(|c| c.name).chain(std::iter::once("whole-system".into())).collect();
    for name in names { anyhow::ensure!(known.contains(name), "unknown component '{name}'; add component first"); }
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct PathMapping { component: String, glob: String }
fn path_mappings(dir: &Path) -> Result<Vec<PathMapping>> {
    let path = dir.join("component_paths.csv");
    if !path.exists() { return Ok(vec![]) }
    csv::Reader::from_path(path)?.deserialize().map(|r| Ok(r?)).collect()
}
fn glob_regex(glob: &str) -> Result<regex::Regex> {
    // Only *, ** and ? are supported; escaping every other character keeps the grammar explicit.
    let mut pattern = String::from("^");
    let mut chars = glob.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                if chars.peek() == Some(&'/') { chars.next(); pattern.push_str("(?:.*/)?"); }
                else { pattern.push_str(".*"); }
            }
            '*' => pattern.push_str("[^/]*"), '?' => pattern.push_str("[^/]"),
            _ => pattern.push_str(&regex::escape(&c.to_string())),
        }
    }
    pattern.push('$'); Ok(regex::Regex::new(&pattern)?)
}
pub fn map(dir: &Path, component: String, glob: String) -> Result<()> {
    validate_components(dir, &BTreeSet::from([component.clone()]))?;
    require_label(&glob, "--glob")?;
    glob_regex(&glob)?;
    let mut mappings = path_mappings(dir)?;
    if !mappings.iter().any(|m| m.component == component && m.glob == glob) { mappings.push(PathMapping { component, glob }); }
    let mut writer = csv::Writer::from_writer(Vec::new());
    for m in mappings { writer.serialize(m)?; }
    std::fs::write(dir.join("component_paths.csv"), writer.into_inner()?)?; Ok(())
}
pub fn save(dir: &Path, args: ProbeArgs, adding: bool) -> Result<()> {
    let mut probes = load(dir)?;
    require_label(&args.shortname, "--shortname")?;
    let index = probes.iter().position(|p| p.shortname == args.shortname);
    let mut p = if adding {
        anyhow::ensure!(index.is_none(), "probe '{}' already exists", args.shortname);
        let id = stressor_id(dir, args.stressor.as_deref().context("add probe requires --stressor")?)?;
        Probe {
            shortname: args.shortname.clone(), predicted: prediction(dir, &id)?, stressor_id: id,
            system: args.system.clone().context("add probe requires --system")?,
            break_condition: args.break_condition.clone().context("add probe requires --break-condition before the run")?,
            git_ref: String::new(), approach: args.approach.unwrap_or_default(), design_note: None,
            touched: None, unmapped_paths: BTreeSet::new(), cost: Cost::default(), verdict: None,
            notes: String::new(), legibility: None, legibility_score: None,
        }
    } else {
        let p = probes[index.context("probe not found; use list probes")?].clone();
        anyhow::ensure!(args.stressor.is_none() && args.system.is_none() && args.approach.is_none(), "stressor, system and approach are immutable; record a new probe");
        anyhow::ensure!(p.verdict.is_none() || (args.break_condition.is_none() && args.design_note.is_none()), "completed probe condition and design note are immutable; record a new probe");
        p
    };
    require_label(&p.system, "--system")?;
    if let Some(v) = args.git_ref { p.git_ref = v; }
    if let Some(v) = args.break_condition { p.break_condition = v; }
    if let Some(v) = args.design_note { p.design_note = Some(v); }
    if p.approach == Approach::Designed {
        anyhow::ensure!(p.design_note.as_ref().is_some_and(|v| !v.trim().is_empty()), "designed probe requires --design-note written before the change");
    } else {
        anyhow::ensure!(args.legibility.is_none() && args.legibility_score.is_none(), "legibility applies only to designed probes");
    }
    if let Some(v) = args.verdict { p.verdict = Some(v); }
    if let Some(v) = args.notes { p.notes = v; }
    if let Some(v) = args.legibility { p.legibility = Some(v); }
    if let Some(v) = args.legibility_score { p.legibility_score = Some(v); }
    if args.observed_empty || !args.touched_component.is_empty() || !args.touched_path.is_empty() {
        anyhow::ensure!(!args.observed_empty || (args.touched_component.is_empty() && args.touched_path.is_empty()), "--observed-empty cannot be combined with touched components or paths");
        let mut touched: BTreeSet<String> = args.touched_component.into_iter().collect();
        let mappings = path_mappings(dir)?.into_iter().map(|m| Ok((m.component, glob_regex(&m.glob)?))).collect::<Result<Vec<_>>>()?;
        p.unmapped_paths.clear();
        for path in args.touched_path {
            anyhow::ensure!(!Path::new(&path).is_absolute() && !path.split('/').any(|v| v == ".."), "touched paths must be repository-relative");
            let matches: Vec<_> = mappings.iter().filter(|(_, pattern)| pattern.is_match(&path)).map(|(c, _)| c.clone()).collect();
            if matches.is_empty() { p.unmapped_paths.insert(path); }
            touched.extend(matches);
        }
        validate_components(dir, &touched)?;
        p.touched = Some(touched);
    }
    merge_cost(&mut p.cost, Cost { files_changed: args.files_changed, modules_touched: args.modules_touched, signatures_changed: args.signatures_changed, owners_crossed: args.owners_crossed, tests_broken: args.tests_broken });
    if let Some(index) = index { probes[index] = p; } else { probes.push(p); }
    write(dir, &probes)
}
fn merge_cost(old: &mut Cost, new: Cost) {
    if new.files_changed.is_some() { old.files_changed = new.files_changed; }
    if new.modules_touched.is_some() { old.modules_touched = new.modules_touched; }
    if new.signatures_changed.is_some() { old.signatures_changed = new.signatures_changed; }
    if new.owners_crossed.is_some() { old.owners_crossed = new.owners_crossed; }
    if new.tests_broken.is_some() { old.tests_broken = new.tests_broken; }
}
pub fn import(dir: &Path, name: &str, report: &Path) -> Result<()> {
    let new: Cost = serde_json::from_slice(&std::fs::read(report)?)?;
    anyhow::ensure!(new.files_changed.is_some() || new.modules_touched.is_some() || new.signatures_changed.is_some() || new.owners_crossed.is_some() || new.tests_broken.is_some(), "report must contain at least one measured cost counter");
    let mut probes = load(dir)?;
    let p = probes.iter_mut().find(|p| p.shortname == name).context("probe not found; use list probes")?;
    merge_cost(&mut p.cost, new); write(dir, &probes)
}
pub fn remove(dir: &Path, name: &str) -> Result<()> {
    let mut probes = load(dir)?;
    let index = probes.iter().position(|p| p.shortname == name).context("probe not found; use list probes")?;
    probes.remove(index); write(dir, &probes)
}
pub fn list(dir: &Path, stressor: Option<&str>, system: Option<&str>, json: bool) -> Result<()> {
    let id = stressor.map(|s| stressor_id(dir, s)).transpose()?;
    let probes: Vec<_> = load(dir)?.into_iter().filter(|p| id.as_ref().is_none_or(|id| p.stressor_id == *id) && system.is_none_or(|s| p.system == s)).collect();
    if json {
        let values = probes.iter().map(|p| {
            let mut v = serde_json::to_value(p)?;
            v["mapping"] = serde_json::to_value(p.mapping())?;
            Ok(v)
        }).collect::<Result<Vec<_>>>()?;
        println!("{}", serde_json::to_string_pretty(&values)?);
    } else { print_comparison(probes); }
    Ok(())
}
fn names(set: &BTreeSet<String>) -> String { if set.is_empty() { "-".into() } else { set.iter().cloned().collect::<Vec<_>>().join(",") } }
fn print_comparison(mut probes: Vec<Probe>) {
    probes.sort_by_key(|p| (p.system.clone(), if p.approach == Approach::Designed { 0 } else { 1 }, p.shortname.clone()));
    println!("system\tprobe\tapproach\thits\tmisses\tover-coupling\tunmapped-paths\tfiles_changed\tmodules_touched\tsignatures_changed\towners_crossed\ttests_broken\tverdict");
    for p in probes {
        let (hits, misses, over) = p.mapping().map(|m| (names(&m.hits), names(&m.misses), names(&m.over_coupling))).unwrap_or(("?".into(), "?".into(), "?".into()));
        let count = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or("?".into());
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", p.system, p.shortname, if p.approach == Approach::Designed { "designed" } else { "blind" }, hits, misses, over, names(&p.unmapped_paths), count(p.cost.files_changed), count(p.cost.modules_touched), count(p.cost.signatures_changed), count(p.cost.owners_crossed), count(p.cost.tests_broken), p.verdict.map(|v| match v { Verdict::Survives => "survives", Verdict::Breaks => "breaks", Verdict::Inconclusive => "inconclusive" }).unwrap_or("pending"));
    }
}
pub fn warnings(dir: &Path) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    let stressors = stressors::load(dir)?;
    for p in load(dir)? {
        if p.break_condition.trim().is_empty() { warnings.push(format!("probe {}: empty break condition", p.shortname)); }
        if p.verdict.is_some() && p.git_ref.trim().is_empty() { warnings.push(format!("probe {}: verdict has no git ref", p.shortname)); }
        if p.approach == Approach::Designed && p.design_note.as_ref().is_none_or(|v| v.trim().is_empty()) { warnings.push(format!("probe {}: designed approach has no design note", p.shortname)); }
        let current = prediction(dir, &p.stressor_id)?;
        if let Some(mapping) = p.mapping() {
            for component in mapping.misses.difference(&current) {
                let name = stressors.iter().find(|s| s.id == p.stressor_id).map(|s| s.shortname.as_str()).unwrap_or(&p.stressor_id);
                warnings.push(format!("probe {} / component {} / stressor {} / system {}: unresolved mapping miss", p.shortname, component, name, p.system));
            }
        }
        for path in &p.unmapped_paths { warnings.push(format!("probe {}: unmapped touched path {path}; use probe map", p.shortname)); }
    }
    Ok(warnings)
}
pub fn run(cfg: &crate::config::Config, op: ProbeOp) -> Result<()> {
    if let ProbeOp::Compare { stressor } = op { return list(&super::metadata_dir(cfg)?, Some(&stressor), None, false) }
    let force = match &op { ProbeOp::Import { force, .. } | ProbeOp::Map { force, .. } => *force, _ => false };
    super::write_authorization::require(cfg)?;
    let dir = super::metadata_dir_for_mutation(cfg)?;
    let session = super::integrity::sessions::begin_mutation(&dir, force)?;
    match op {
        ProbeOp::Import { json, shortname, .. } => import(&dir, &shortname, &json)?,
        ProbeOp::Map { component, glob, .. } => map(&dir, component, glob)?,
        ProbeOp::Compare { .. } => bail!("comparison is read-only"),
    }
    session.commit()?;
    super::git_sidecar::persist_if_sidecar(cfg, &dir)
}

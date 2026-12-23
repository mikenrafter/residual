//! Owns retained probe commits and the common-git-dir branch protection index.
use super::probes::{self, Approach, Probe};
use anyhow::{Context, Result};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GitEvidence {
    /// Repository-level ledger identity travels with evidence across linked worktrees.
    #[serde(default)]
    pub ledger_id: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub max_age_days: Option<u32>,
    #[serde(default)]
    pub expiry_reason: Option<String>,
    pub repo: Option<PathBuf>,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub system_ref: Option<String>,
    pub system_base: Option<String>,
    pub expires: Option<String>,
    #[serde(default)]
    pub component_globs: BTreeSet<String>,
    #[serde(default)]
    pub component_tracking: BTreeMap<String, BTreeSet<String>>,
}
#[derive(Serialize, Deserialize)]
struct IndexEntry {
    shortname: String,
    branch: String,
    expires: Option<String>,
    source: String,
    #[serde(default)]
    command_dir: Option<PathBuf>,
    #[serde(default)]
    created: Option<String>,
    #[serde(default)]
    max_age_days: Option<u32>,
}
fn common(repo: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(probes::git_output(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?))
}
fn ledger_identity(dir: &Path) -> Result<String> {
    let dir = dir.canonicalize()?;
    let Ok(repository) = common(&dir) else {
        return Ok(format!("directory:{}", dir.display()));
    };
    if dir.ends_with("residual-sidecar-checkout") {
        return Ok(format!("{}::sidecar", repository.display()));
    }
    let root = probes::git_output(&dir, &["rev-parse", "--show-toplevel"])?;
    Ok(format!(
        "{}::inline:{}",
        repository.display(),
        dir.strip_prefix(root)?.display()
    ))
}
fn owns_entry(entry: &IndexEntry, source: &str) -> bool {
    entry.source == source
        // Migrate indexes generated before repository-level identities existed.
        || ledger_identity(Path::new(&entry.source)).is_ok_and(|id| id == source)
}
fn source_ref(repo: &Path, p: &Probe, configured: Option<String>) -> Result<String> {
    if let Some(reference) = configured {
        return Ok(reference);
    }
    let head = probes::git_output(repo, &["symbolic-ref", "--quiet", "HEAD"]).ok();
    if head.is_some() && head != p.git.branch {
        return Ok(head.unwrap_or_default());
    }
    let mut candidates: Vec<_> = probes::git_output(
        repo,
        &["for-each-ref", "--format=%(refname)", "refs/heads/"],
    )?
    .lines()
    .map(str::to_owned)
    .filter(|r| Some(r) != p.git.branch.as_ref())
    .collect();
    candidates.sort_by_key(|r| {
        (
            match r.as_str() {
                "refs/heads/main" => 0,
                "refs/heads/master" => 1,
                _ => 2,
            },
            r.clone(),
        )
    });
    let base = p
        .git
        .commit
        .as_deref()
        .context("probe has no base commit")?;
    for candidate in candidates {
        if probes::git_output(repo, &["merge-base", base, &candidate]).is_ok() {
            return Ok(candidate);
        }
    }
    // A repository with no other branch can only track the recorded immutable base.
    Ok(base.to_owned())
}
pub fn prepare(
    dir: &Path,
    p: &mut Probe,
    repo: Option<PathBuf>,
    system_ref: Option<String>,
    expires: Option<String>,
    config_path: Option<&Path>,
) -> Result<()> {
    let recording = p.git.created.is_none();
    if p.git.created.is_none() {
        p.git.created = Some(Local::now().date_naive().to_string());
    }
    if p.git.max_age_days.is_none() {
        p.git.max_age_days = Some(super::config::probe_max_age_days(
            config_path.unwrap_or(&dir.join("config.toml")),
        )?);
    }
    if let Some(date) = expires {
        NaiveDate::parse_from_str(&date, "%Y-%m-%d").context("--expires requires YYYY-MM-DD")?;
        p.git.expires = Some(date);
    }
    if p.approach == Approach::Encounter {
        anyhow::ensure!(
            p.git.expires.is_none(),
            "encounters are history and cannot expire; use --superseded"
        );
        return Ok(());
    }
    if let Some(repo) = repo {
        p.git.repo = Some(repo.canonicalize()?);
    }
    if p.git.repo.is_none() {
        if let Ok(root) = probes::git_output(Path::new("."), &["rev-parse", "--show-toplevel"]) {
            p.git.repo = Some(PathBuf::from(root));
        }
    }
    let Some(repo) = &p.git.repo else {
        return Ok(());
    };
    let repo = repo.clone();
    p.git.repo = Some(common(&repo)?);
    if p.git.ledger_id.is_none() {
        p.git.ledger_id = Some(ledger_identity(dir)?);
    }
    let repo = &repo;
    probes::git_output(
        repo,
        &[
            "check-ref-format",
            &format!("refs/residual/probes/{}", p.shortname),
        ],
    )?;
    if p.git.commit.is_none() && !p.git_ref.trim().is_empty() {
        p.git.commit = Some(probes::git_output(
            repo,
            &[
                "rev-parse",
                "--verify",
                &format!("{}^{{commit}}", p.git_ref),
            ],
        )?);
        let branch = probes::git_output(repo, &["rev-parse", "--symbolic-full-name", &p.git_ref])?;
        p.git.branch = branch.starts_with("refs/heads/").then_some(branch);
    }
    if let Some(branch) = &p.git.branch {
        if let Ok(tip) = probes::git_output(
            repo,
            &["rev-parse", "--verify", &format!("{branch}^{{commit}}")],
        )
        .or_else(|_| {
            probes::git_output(
                repo,
                &[
                    "rev-parse",
                    "--verify",
                    &format!("refs/residual/probes/{}", p.shortname),
                ],
            )
        }) {
            p.git.commit = Some(tip);
        }
    }
    if let Some(reference) = system_ref {
        p.git.system_ref = Some(reference);
    }
    if p.git.system_ref.is_none() || p.git.system_ref.as_deref() == Some("HEAD") {
        p.git.system_ref = Some(source_ref(
            repo,
            p,
            super::config::probe_system_ref(config_path.unwrap_or(&dir.join("config.toml")))?,
        )?);
    }
    if p.git.system_base.is_none() {
        if let Some(reference) = &p.git.system_ref {
            let symbolic =
                probes::git_output(repo, &["rev-parse", "--symbolic-full-name", reference])?;
            if symbolic.starts_with("refs/") {
                anyhow::ensure!(Some(&symbolic) != p.git.branch.as_ref(),
                    "--system-ref must name the source system, not the probe branch; set --system-ref REF");
                p.git.system_ref = Some(symbolic);
            } else if reference == "HEAD" {
                p.git.system_ref = Some(probes::git_output(repo, &["rev-parse", "HEAD"])?);
            }
        }
        if let Some(reference) = &p.git.system_ref {
            p.git.system_base = Some(probes::git_output(
                repo,
                &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
            )?);
        }
    }
    let relevant: BTreeSet<_> = p
        .predicted
        .iter()
        .chain(p.touched.iter().flatten())
        .collect();
    let mappings = probes::path_mappings(dir)?;
    let legacy_snapshot = !recording && p.git.component_tracking.is_empty();
    for component in relevant {
        let globs = p
            .git
            .component_tracking
            .entry(component.clone())
            .or_insert_with(|| {
                if legacy_snapshot {
                    BTreeSet::new()
                } else {
                    mappings
                        .iter()
                        .filter(|m| m.component == *component)
                        .map(|m| m.glob.clone())
                        .collect()
                }
            });
        p.git.component_globs.extend(globs.iter().cloned());
    }
    Ok(())
}
#[derive(Serialize)]
pub struct Staleness {
    pub kind: String,
    pub reason: String,
    pub paths: Vec<String>,
}
#[derive(Serialize)]
pub struct Freshness {
    pub state: &'static str,
    pub reasons: Vec<Staleness>,
}
pub fn freshness(p: &Probe) -> Freshness {
    let mut report = Freshness {
        state: "live",
        reasons: vec![],
    };
    if p.superseded {
        report.state = "superseded";
        report.reasons.push(Staleness {
            kind: "superseded".into(),
            reason: p
                .superseded_reason
                .clone()
                .unwrap_or("reason not recorded".into()),
            paths: vec![],
        });
        return report;
    }
    if p.approach == Approach::Encounter {
        report.state = "historical";
        return report;
    }
    if p.git.repo.is_some() {
        let untracked: BTreeSet<_> = p
            .predicted
            .iter()
            .chain(p.touched.iter().flatten())
            .filter(|c| {
                p.git
                    .component_tracking
                    .get(*c)
                    .is_none_or(BTreeSet::is_empty)
            })
            .cloned()
            .collect();
        if !untracked.is_empty() {
            report.state = "not tracked";
            report.reasons.push(Staleness {
                kind: "not tracked".into(),
                reason: format!(
                    "components without path globs at record time: {}",
                    untracked.into_iter().collect::<Vec<_>>().join(",")
                ),
                paths: vec![],
            });
        }
    }
    if expired(p.git.expires.as_deref()).unwrap_or(false) {
        report.state = "expired";
        report.reasons.push(Staleness {
            kind: "expired".into(),
            reason: p.git.expiry_reason.clone().unwrap_or_else(|| {
                format!(
                    "expiry date {} reached",
                    p.git.expires.as_deref().unwrap_or("unknown")
                )
            }),
            paths: vec![],
        });
    }
    if let (Some(created), Some(max_age)) = (&p.git.created, p.git.max_age_days) {
        if let Ok(created) = NaiveDate::parse_from_str(created, "%Y-%m-%d") {
            let age = (Local::now().date_naive() - created).num_days();
            if age >= i64::from(max_age) {
                if matches!(report.state, "live" | "not tracked") {
                    report.state = "stale";
                }
                report.reasons.push(Staleness {
                    kind: "aged".into(),
                    reason: format!("{} days old; max age {} days", age, max_age),
                    paths: vec![],
                });
            }
        }
    }
    if let (Some(repo), Some(base), Some(reference)) =
        (&p.git.repo, &p.git.system_base, &p.git.system_ref)
    {
        let changed = probes::git_output(repo, &["diff", "--name-only", base, reference, "--"]);
        match changed {
            Ok(changed) => {
                let patterns: Vec<_> = p
                    .git
                    .component_globs
                    .iter()
                    .filter_map(|g| probes::glob_regex(g).ok())
                    .collect();
                let paths: Vec<_> = changed
                    .lines()
                    .filter(|path| patterns.iter().any(|pattern| pattern.is_match(path)))
                    .map(str::to_owned)
                    .collect();
                if !paths.is_empty() {
                    if matches!(report.state, "live" | "not tracked") {
                        report.state = "stale";
                    }
                    report.reasons.push(Staleness {
                        kind: "code-changed".into(),
                        reason: format!(
                            "{} moved from {}; component paths changed: {}",
                            reference,
                            base,
                            paths.join(",")
                        ),
                        paths,
                    });
                }
            }
            Err(_) => {
                if matches!(report.state, "live" | "not tracked") {
                    report.state = "unknown";
                }
                report.reasons.push(Staleness {
                    kind: "unavailable".into(),
                    reason: format!("system ref {reference} or recorded base {base} is unavailable; restore the ref or record a new probe"),
                    paths: vec![],
                });
            }
        }
    }
    report
}
pub fn state(p: &Probe) -> Result<&'static str> {
    Ok(freshness(p).state)
}

fn expired(date: Option<&str>) -> Result<bool> {
    date.map(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").map(|v| v <= Local::now().date_naive()))
        .transpose()
        .map(|v| v.unwrap_or(false))
        .map_err(Into::into)
}
fn index_entries(repo: &Path) -> Result<Vec<IndexEntry>> {
    let path = common(repo)?.join("residual-probes-index.json");
    if !path.exists() {
        return Ok(vec![]);
    }
    Ok(serde_json::from_slice(&std::fs::read(&path)?).with_context(|| format!("invalid probe index {}; restore its backup, or remove it and re-save every ledger probe with residual update probe --shortname NAME",path.display()))?)
}
fn write_index(repo: &Path, entries: &[IndexEntry]) -> Result<()> {
    let path = common(repo)?.join("residual-probes-index.json");
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(entries)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

struct IndexLock {
    _file: std::fs::File,
}
impl IndexLock {
    fn acquire(repo: &Path) -> Result<Self> {
        let path = common(repo)?.join("residual-probes-index.lock");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        file.try_lock().with_context(|| {
            format!(
                "probe index busy at {}; retry after the other mutation completes",
                path.display()
            )
        })?;
        Ok(Self { _file: file })
    }
}

pub fn sync(dir: &Path, p: &Probe) -> Result<()> {
    if p.approach == Approach::Encounter {
        return Ok(());
    }
    let Some(repo) = &p.git.repo else {
        return Ok(());
    };
    let _lock = IndexLock::acquire(repo)?;
    let mut entries = index_entries(repo)?;
    let source = p
        .git
        .ledger_id
        .clone()
        .map(Ok)
        .unwrap_or_else(|| ledger_identity(dir))?;
    anyhow::ensure!(
        !entries
            .iter()
            .any(|e| e.shortname == p.shortname && !owns_entry(e, &source)),
        "probe shortname '{}' is already retained by another ledger in this repo",
        p.shortname
    );
    // Never rewind a pin to the commit recorded before the branch acquired more work.
    let tip = p.git.branch.as_ref().and_then(|branch| {
        probes::git_output(
            repo,
            &["rev-parse", "--verify", &format!("{branch}^{{commit}}")],
        )
        .ok()
    });
    // A deleted branch can leave newer work in the hook-maintained pin than the CSV.
    let retained = if p.git.branch.is_some() && tip.is_none() {
        probes::git_output(
            repo,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/residual/probes/{}", p.shortname),
            ],
        )
        .ok()
    } else {
        None
    };
    if let Some(commit) = tip.as_ref().or(retained.as_ref()).or(p.git.commit.as_ref()) {
        probes::git_output(
            repo,
            &[
                "update-ref",
                &format!("refs/residual/probes/{}", p.shortname),
                commit,
            ],
        )?;
    }
    entries.retain(|e| !(e.shortname == p.shortname && owns_entry(e, &source)));
    if let Some(branch) = &p.git.branch {
        entries.push(IndexEntry {
            shortname: p.shortname.clone(),
            branch: branch.clone(),
            expires: p.git.expires.clone(),
            source,
            command_dir: Some(std::env::current_dir()?),
            created: p.git.created.clone(),
            max_age_days: p.git.max_age_days,
        });
    }
    write_index(repo, &entries)
}
pub fn unpin(dir: &Path, p: &Probe) -> Result<()> {
    if p.approach == Approach::Encounter {
        return Ok(());
    }
    let Some(repo) = &p.git.repo else {
        return Ok(());
    };
    let source = p
        .git
        .ledger_id
        .clone()
        .map(Ok)
        .unwrap_or_else(|| ledger_identity(dir))?;
    let _lock = IndexLock::acquire(repo)?;
    let mut entries = index_entries(repo)?;
    anyhow::ensure!(
        !entries
            .iter()
            .any(|e| e.shortname == p.shortname && !owns_entry(e, &source)),
        "probe pin belongs to another ledger"
    );
    probes::git_output(
        repo,
        &[
            "update-ref",
            "-d",
            &format!("refs/residual/probes/{}", p.shortname),
        ],
    )?;
    entries.retain(|e| !(e.shortname == p.shortname && owns_entry(e, &source)));
    write_index(repo, &entries)
}
/// The dispatcher reserves exit 3 for a confirmed live-branch deletion in block mode.
/// All operational failures are warnings: Git must remain usable after upgrades or corruption.
pub fn guard(transaction_state: &str) -> Result<()> {
    match guard_transaction(transaction_state) {
        Ok(true) => std::process::exit(3),
        Ok(false) => {}
        Err(error) => eprintln!("residual: probe hook unavailable: {error}; allowing transaction"),
    }
    Ok(())
}
fn live(e: &IndexEntry) -> bool {
    !expired(e.expires.as_deref()).unwrap_or(true)
        && !e
            .created
            .as_ref()
            .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
            .zip(e.max_age_days)
            .is_some_and(|(d, n)| (Local::now().date_naive() - d).num_days() >= i64::from(n))
}
fn reattach_record(repo: &Path, e: &IndexEntry, branch: &str, commit: &str) -> Result<()> {
    let original = std::env::current_dir()?;
    let directory = e
        .command_dir
        .as_deref()
        .filter(|p| p.is_dir())
        .unwrap_or(repo);
    std::env::set_current_dir(directory)?;
    let cfg = crate::config::load();
    std::env::set_current_dir(original)?;
    let cfg = cfg?;
    let dir = super::metadata_dir_for_mutation(&cfg)?;
    let session = super::integrity::sessions::begin_mutation(&dir, false)?;
    let mut records = probes::load(&dir)?;
    let p = records
        .iter_mut()
        .find(|p| p.shortname == e.shortname)
        .context("retained evidence record missing")?;
    p.git_ref = branch.into();
    p.git.branch = Some(branch.into());
    p.git.commit = Some(commit.into());
    p.git.repo = Some(common(repo)?);
    probes::write(&dir, &records)?;
    session.commit()?;
    super::git_sidecar::persist_if_sidecar(&cfg, &dir)
}
fn guard_transaction(transaction_state: &str) -> Result<bool> {
    if !matches!(transaction_state, "prepared" | "committed") {
        return Ok(false);
    }
    let repo = std::env::current_dir()?;
    let mut entries = index_entries(&repo)?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let events: Vec<Vec<&str>> = input
        .lines()
        .map(|line| line.split_whitespace().collect())
        .filter(|v: &Vec<&str>| v.len() == 3)
        .collect();
    if transaction_state == "committed" {
        let mut changed = false;
        for e in &mut entries {
            if !e.branch.is_empty()
                && probes::git_output(&repo, &["rev-parse", "--verify", &e.branch]).is_err()
            {
                e.branch.clear();
                changed = true;
            }
        }
        for fields in &events {
            if !fields[2].starts_with("refs/heads/") || fields[1].bytes().all(|c| c == b'0') {
                continue;
            }
            let candidates: Vec<usize> = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| live(e))
                .filter(|(_, e)| {
                    probes::git_output(
                        &repo,
                        &[
                            "rev-parse",
                            "--verify",
                            &format!("refs/residual/probes/{}", e.shortname),
                        ],
                    )
                    .is_ok_and(|pin| {
                        pin == fields[0]
                            || (fields[0].bytes().all(|c| c == b'0')
                                && pin == fields[1]
                                && events
                                    .iter()
                                    .any(|v| v[1].bytes().all(|c| c == b'0') && v[0] == pin))
                    })
                })
                .map(|(i, _)| i)
                .collect();
            if !candidates.iter().any(|i| entries[*i].branch.is_empty()) {
                continue;
            }
            if candidates.len() > 1 {
                eprintln!(
                    "residual: ambiguous retained probes; use residual probe rename PROBE NEW-REF"
                );
                continue;
            }
            if let Some(&i) = candidates.first() {
                reattach_record(&repo, &entries[i], fields[2], fields[1])?;
                entries[i].branch = fields[2].into();
                changed = true;
            }
        }
        if changed {
            write_index(&repo, &entries)?;
        }
    }
    let mut live_deletion = false;
    for line in input.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 3 || !fields[2].starts_with("refs/heads/") {
            continue;
        }
        let deleting = !fields[1].is_empty() && fields[1].bytes().all(|c| c == b'0');
        for e in entries.iter().filter(|e| e.branch == fields[2]) {
            let pin = format!("refs/residual/probes/{}", e.shortname);
            if transaction_state == "committed" && !deleting {
                probes::git_output(&repo, &["update-ref", &pin, fields[1]])?;
            }
            if transaction_state != "prepared" || !deleting {
                continue;
            }
            // Packed-ref pruning removes only the loose copy. Real packed deletions
            // also issue an unconditional (zero-old) packed transaction.
            if !fields[0].bytes().all(|c| c == b'0')
                && std::fs::read_to_string(common(&repo)?.join("packed-refs"))
                    .unwrap_or_default()
                    .lines()
                    .any(|line| {
                        line.split_once(' ')
                            .is_some_and(|(oid, r)| oid == fields[0] && r == fields[2])
                    })
            {
                continue;
            }
            if events.iter().any(|v| {
                v[2] != fields[2]
                    && v[2].starts_with("refs/heads/")
                    && v[1] == fields[0]
                    && v[0].bytes().all(|c| c == b'0')
            }) {
                continue;
            }

            // Unconditional deletes can report an all-zero old OID (Git 2.55).
            let deleted_tip = if fields[0].bytes().all(|c| c == b'0') {
                probes::git_output(&repo, &["rev-parse", "--verify", fields[2]]).ok()
            } else {
                Some(fields[0].to_owned())
            };
            // Refresh before deletion too: this retains work made before hook installation.
            let retained = probes::git_output(&repo, &["rev-parse", "--verify", &pin]);
            let retained =
                if deleted_tip.is_none() || retained.as_ref().ok() == deleted_tip.as_ref() {
                    retained
                } else {
                    probes::git_output(
                        &repo,
                        &[
                            "update-ref",
                            &pin,
                            deleted_tip.as_deref().unwrap_or_default(),
                        ],
                    )
                    .and_then(|_| probes::git_output(&repo, &["rev-parse", "--verify", &pin]))
                };
            let aged = e
                .created
                .as_ref()
                .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                .zip(e.max_age_days)
                .is_some_and(|(date, days)| {
                    (Local::now().date_naive() - date).num_days() >= i64::from(days)
                });
            if expired(e.expires.as_deref())? || aged {
                continue;
            }
            let retention = match retained {
                Ok(sha) => format!(
                    "pinned commit {sha} ({})",
                    if deleted_tip.as_ref() == Some(&sha) {
                        "matches deleted tip"
                    } else if deleted_tip.is_none() {
                        "deleted tip unavailable"
                    } else {
                        "differs from deleted tip"
                    }
                ),
                Err(error) => format!("commit could not be pinned: {error}"),
            };
            eprintln!(
                "residual: branch {} was deleted or renamed; {} stays pinned for live probe {}",
                e.branch, retention, e.shortname
            );
            live_deletion = true;
        }
    }
    Ok(live_deletion
        && probes::git_output(
            &repo,
            &["config", "--bool", "--get", "residual.probes.blockDelete"],
        )
        .ok()
        .as_deref()
            == Some("true"))
}
pub fn install_hook(hooks: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = hooks.join("reference-transaction");
    let before = hooks.join("reference-transaction.before-residual");
    const MARKER: &str = "# residual probe reference-transaction dispatcher";
    if path.exists() && !std::fs::read_to_string(&path)?.contains(MARKER) {
        anyhow::ensure!(
            !before.exists(),
            "{} already exists; reconcile existing hook before installing",
            before.display()
        );
        std::fs::rename(&path, &before)?;
    }
    let body = r#"#!/bin/sh
# residual probe reference-transaction dispatcher
common=$(git rev-parse --git-common-dir 2>/dev/null) || exit 0
before="$0.before-residual"
index_file="$common/residual-probes-index.json"
if [ -x "$before" ]; then
  input_file=$(mktemp) || exit 0
  trap 'rm -f "$input_file"' EXIT HUP INT TERM
  cat > "$input_file" || exit 0
  "$before" "$@" < "$input_file" || exit $?
  input=$(cat "$input_file") || exit 0
else
  case "$1" in prepared|committed) ;; *) exit 0 ;; esac
  [ -s "$index_file" ] || exit 0
  index=$(cat "$index_file" 2>/dev/null) || exit 0
  case "$index" in *'"branch":'*) ;; *) exit 0 ;; esac
  input=$(cat) || exit 0
fi
case "$1" in prepared|committed) ;; *) exit 0 ;; esac
index=${index:-$(cat "$index_file" 2>/dev/null)}
case "$index" in *'"branch":'*) ;; *) exit 0 ;; esac
relevant=false
while read -r old new ref; do
  case "$ref" in refs/heads/*) ;; *) continue ;; esac
  case "$new" in
    *[!0]*|"")
      [ "$1" = committed ] || continue
      case "$index" in *'"branch":""'*|*"\"branch\":\"$ref\""*) relevant=true; break ;; esac ;;
    *) relevant=true; break ;;
  esac
done <<EOF
$input
EOF
[ "$relevant" = true ] || exit 0
printf '%s\n' "$input" | residual probe guard "$1"
status=$?
[ "$1" = prepared ] && [ "$status" = 3 ] && exit 1
exit 0
"#;
    std::fs::write(&path, body)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

pub fn is_probe_branch(cfg: &crate::config::Config) -> Result<bool> {
    let Ok(branch) = probes::git_output(&cfg.repo_root, &["symbolic-ref", "--quiet", "HEAD"])
    else {
        return Ok(false);
    };
    let prefix = super::config::probe_branch_prefix(&cfg.config_path)?;
    if !prefix.is_empty()
        && branch
            .strip_prefix("refs/heads/")
            .is_some_and(|name| name.starts_with(&prefix))
    {
        return Ok(true);
    }
    Ok(index_entries(&cfg.repo_root)?
        .iter()
        .any(|entry| entry.branch == branch))
}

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
    pub branch_prefix: Option<String>,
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
#[derive(Clone, Serialize, Deserialize)]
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
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    system_ref: Option<String>,
    #[serde(default)]
    system_base: Option<String>,
    #[serde(default)]
    detached_from: Option<String>,
    #[serde(default)]
    detached_refs: BTreeSet<String>,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    retired: bool,
    #[serde(default)]
    last_warning: Option<(String, i64)>,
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
pub fn protected_ref(repo: &Path, system: Option<&str>, branch: &str) -> bool {
    if matches!(branch, "refs/heads/main" | "refs/heads/master") || system == Some(branch) {
        return true;
    }
    let configured = probes::git_output(repo, &["config", "--get", "init.defaultBranch"]).ok();
    if configured.is_some_and(|b| branch == format!("refs/heads/{b}")) {
        return true;
    }
    probes::git_output(
        repo,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|r| r.strip_prefix("refs/remotes/origin/").map(str::to_owned))
    .is_some_and(|b| branch == format!("refs/heads/{b}"))
}
fn branches(repo: &Path) -> BTreeSet<String> {
    probes::git_output(
        repo,
        &["for-each-ref", "--format=%(refname)", "refs/heads/"],
    )
    .unwrap_or_default()
    .lines()
    .map(str::to_owned)
    .collect()
}
pub fn retained_commit(repo: &Path, name: &str) -> Option<String> {
    probes::git_output(
        repo,
        &[
            "rev-parse",
            "--verify",
            &format!("refs/residual/probes/{name}"),
        ],
    )
    .ok()
}
pub fn descends_from(repo: &Path, old: &str, new: &str) -> bool {
    probes::git_output(repo, &["merge-base", "--is-ancestor", old, new]).is_ok()
}
fn safe_tip(repo: &Path, name: &str, proposed: Option<String>) -> Option<String> {
    let retained = retained_commit(repo, name);
    match (retained, proposed) {
        (Some(old), Some(new)) if !descends_from(repo, &old, &new) => {
            eprintln!("residual: keeping retained commit {old} for probe {name}; branch tip {new} is not its descendant (branch may have been reused); use probe rename --force only to discard retained work");
            Some(old)
        }
        (_, Some(new)) => Some(new),
        (old, None) => old,
    }
}
/// Overlay hook index changes for reads; only authorized ledger mutations persist them.
pub(super) fn overlay_ref(p: &mut Probe) {
    let Some(repo) = &p.git.repo else {
        return;
    };
    let Ok(entries) = index_entries(repo) else {
        return;
    };
    if let Some(e) = entries.iter().find(|e| {
        e.shortname == p.shortname
            && !e.retired
            && p.git.ledger_id.as_ref().is_none_or(|id| owns_entry(e, id))
    }) {
        if e.branch.is_empty() {
            p.git.branch = None;
        } else if e.pending {
            p.git_ref = e.branch.clone();
            p.git.branch = Some(e.branch.clone());
        }
        if e.pending || e.branch.is_empty() {
            if let Some(pin) = retained_commit(repo, &p.shortname) {
                p.git.commit = Some(pin);
            }
        }
    }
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
    if p.git.branch_prefix.is_none() {
        p.git.branch_prefix = Some(super::config::probe_branch_prefix(
            config_path.unwrap_or(&dir.join("config.toml")),
        )?);
    }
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
    p.git.repo = Some(common(&repo).with_context(|| format!("probe repository {} is unavailable; use residual update probe --shortname {} --repo PATH", repo.display(),p.shortname))?);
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
            p.git.commit = safe_tip(repo, &p.shortname, Some(tip));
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
    serde_json::from_slice(&std::fs::read(&path)?).with_context(|| format!("invalid probe index {}; restore its backup, or remove it and re-save every ledger probe with residual update probe --shortname NAME",path.display()))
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
        Self::acquire_for(repo, std::time::Duration::ZERO)
    }
    fn wait(repo: &Path) -> Result<Self> {
        Self::acquire_for(repo, std::time::Duration::from_secs(5))
    }
    fn acquire_for(repo: &Path, timeout: std::time::Duration) -> Result<Self> {
        let path = common(repo)?.join("residual-probes-index.lock");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let start = std::time::Instant::now();
        let acquired = loop {
            match file.try_lock() {
                Ok(()) => break Ok(()),
                Err(error) if start.elapsed() >= timeout => break Err(error),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        };
        acquired.with_context(|| {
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
    let _lock = IndexLock::wait(repo)?;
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
    if p.git.branch.is_none() && !p.git_ref.is_empty() {
        let former = p.git_ref.strip_prefix("refs/heads/").unwrap_or(&p.git_ref);
        if let Ok(tip) = probes::git_output(
            repo,
            &["rev-parse", "--verify", &format!("refs/heads/{former}")],
        ) {
            // Diagnose reuse without assigning that ref to detached evidence.
            let _ = safe_tip(repo, &p.shortname, Some(tip));
        }
    }
    let proposed = p
        .git
        .branch
        .as_ref()
        .and_then(|branch| probes::git_output(repo, &["rev-parse", "--verify", branch]).ok())
        .or(p.git.commit.clone());
    if let Some(commit) = safe_tip(repo, &p.shortname, proposed) {
        probes::git_output(
            repo,
            &[
                "update-ref",
                &format!("refs/residual/probes/{}", p.shortname),
                &commit,
            ],
        )?;
    }
    let previous = entries
        .iter()
        .find(|e| e.shortname == p.shortname && owns_entry(e, &source))
        .cloned();
    entries.retain(|e| !(e.shortname == p.shortname && owns_entry(e, &source)));
    if p.git.branch.is_some() || previous.is_some() {
        entries.push(IndexEntry {
            shortname: p.shortname.clone(),
            branch: p.git.branch.clone().unwrap_or_default(),
            expires: p.git.expires.clone(),
            source,
            command_dir: Some(std::env::current_dir()?),
            created: p.git.created.clone(),
            max_age_days: p.git.max_age_days,
            prefix: p.git.branch_prefix.clone().unwrap_or("probe/".into()),
            system_ref: p.git.system_ref.clone(),
            system_base: p.git.system_base.clone(),
            detached_from: previous
                .as_ref()
                .and_then(|e| e.detached_from.clone())
                .filter(|_| p.git.branch.is_none()),
            detached_refs: previous
                .as_ref()
                .filter(|e| !e.retired && p.git.branch.is_none())
                .map(|e| e.detached_refs.clone())
                .unwrap_or_default(),
            pending: false,
            retired: false,
            last_warning: None,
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
    for e in &mut entries {
        if e.shortname == p.shortname && owns_entry(e, &source) {
            e.retired = true;
        }
    }
    write_index(repo, &entries)
}
/// Reserve exit 3 for a confirmed live branch deletion under block policy.
pub fn guard(transaction_state: &str) -> Result<()> {
    match guard_transaction(transaction_state) {
        Ok(true) => std::process::exit(3),
        Ok(false) => {}
        Err(error) => {
            if first_hook_error() {
                eprintln!("residual: probe hook unavailable: {error}; allowing transaction");
            }
        }
    }
    Ok(())
}
// A Git command may invoke several hook processes. Keep their error marker
// separate from the index lock so reporting works during index contention too.
fn first_hook_error() -> bool {
    let Some(operation) = std::env::var("RESIDUAL_PROBE_OPERATION")
        .ok()
        .and_then(|id| id.parse::<u32>().ok())
    else {
        return true;
    };
    let Ok(repo) =
        std::env::current_dir().and_then(|path| common(&path).map_err(std::io::Error::other))
    else {
        return true;
    };
    let directory = repo.join("residual-hook-errors");
    if std::fs::create_dir_all(&directory).is_err() {
        return true;
    }
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            if entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age.as_secs() > 60)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(operation.to_string()))
    {
        Ok(_) => true,
        Err(error) => error.kind() != std::io::ErrorKind::AlreadyExists,
    }
}
fn live(e: &IndexEntry) -> bool {
    !e.retired
        && !expired(e.expires.as_deref()).unwrap_or(true)
        && e.created
            .as_ref()
            .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
            .zip(e.max_age_days)
            .is_none_or(|(d, n)| (Local::now().date_naive() - d).num_days() < i64::from(n))
}
fn block_policy(repo: &Path) -> bool {
    probes::git_output(
        repo,
        &["config", "--bool", "--get", "residual.probes.blockDelete"],
    )
    .ok()
    .as_deref()
    .map(|v| v == "true")
    .unwrap_or_else(|| std::env::var("RESIDUAL_PROBE_BLOCK_DEFAULT").as_deref() == Ok("1"))
}
fn zero(oid: &str) -> bool {
    !oid.is_empty() && oid.bytes().all(|c| c == b'0')
}
fn paired_rename(fields: &[&str], events: &[Vec<&str>]) -> bool {
    !zero(fields[0])
        && events.iter().any(|v| {
            v[2] != fields[2] && v[2].starts_with("refs/heads/") && v[1] == fields[0] && zero(v[0])
        })
}
// Packed refs emit a nested delete-only transaction even inside an atomic rename.
// The CLI supplies exact process-scoped intent so only that expected delete is exempt.
fn explicit_rename(repo: &Path, fields: &[&str]) -> bool {
    let Ok(intent) = std::env::var("RESIDUAL_PROBE_RENAME") else {
        return false;
    };
    let values: Vec<_> = intent.lines().collect();
    values.len() == 3
        && values[0] == fields[2]
        && values[1] != fields[2]
        && values[1].starts_with("refs/heads/")
        && probes::git_output(repo, &["check-ref-format", values[1]]).is_ok()
        && (fields[0] == values[2]
            || (zero(fields[0])
                && probes::git_output(repo, &["rev-parse", "--verify", fields[2]])
                    .is_ok_and(|tip| tip == values[2])))
}
fn real_delete(repo: &Path, fields: &[&str], events: &[Vec<&str>]) -> Result<bool> {
    if !fields[2].starts_with("refs/heads/")
        || !zero(fields[1])
        || paired_rename(fields, events)
        || explicit_rename(repo, fields)
    {
        return Ok(false);
    }
    // Packing removes a loose copy while preserving the identical packed ref.
    // Actual packed deletion also emits an unconditional (zero-old) transaction.
    Ok(zero(fields[0])
        || !std::fs::read_to_string(common(repo)?.join("packed-refs"))
            .unwrap_or_default()
            .lines()
            .any(|line| {
                line.split_once(' ')
                    .is_some_and(|(oid, r)| oid == fields[0] && r == fields[2])
            }))
}
fn block_message(e: &IndexEntry, detail: &str) {
    let branch = e.branch.strip_prefix("refs/heads/").unwrap_or(&e.branch);
    let destination = format!(
        "{}{}-renamed",
        if e.prefix.is_empty() {
            "probe/"
        } else {
            &e.prefix
        },
        e.shortname
    );
    eprintln!("residual: blocked: {branch} is a live probe branch ({detail}); to rename it, run `residual probe rename {} {destination}`; to delete it, run `residual probe expire {} --reason REASON`", e.shortname, e.shortname);
}
fn guard_transaction(transaction_state: &str) -> Result<bool> {
    if !matches!(transaction_state, "prepared" | "committed") {
        return Ok(false);
    }
    let repo = std::env::current_dir()?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let events: Vec<Vec<&str>> = input
        .lines()
        .map(|line| line.split_whitespace().collect())
        .filter(|v: &Vec<&str>| v.len() == 3)
        .collect();
    let block = block_policy(&repo);
    let acquisition = if transaction_state == "committed" {
        IndexLock::wait(&repo)
    } else {
        IndexLock::acquire(&repo)
    };
    let _lock = match acquisition {
        Ok(lock) => lock,
        Err(error) => {
            // The index is atomically replaced, so a read-only snapshot is safe under contention.
            // No operational failure may block an unconfirmed or unrelated transaction.
            if transaction_state == "prepared" && block {
                let entries = index_entries(&repo)?;
                for fields in &events {
                    if real_delete(&repo, fields, &events)? {
                        if let Some(e) = entries.iter().find(|e| live(e) && e.branch == fields[2]) {
                            block_message(
                                e,
                                "probe index busy; retry after the other mutation completes",
                            );
                            return Ok(true);
                        }
                    }
                }
            }
            if transaction_state == "prepared" {
                return Ok(false);
            }
            let recoveries: Vec<_> = index_entries(&repo).unwrap_or_default().iter()
                .filter(|e| live(e) && events.iter().any(|v| v[2] == e.branch && !zero(v[1])))
                .map(|e| format!("pin was not updated for {}; recover with residual probe rename {} {} --force", e.shortname, e.shortname, e.branch.strip_prefix("refs/heads/").unwrap_or(&e.branch)))
                .collect();
            if !recoveries.is_empty() {
                let recovery = format!("{error}; {}", recoveries.join("; "));
                return Err(error).context(recovery);
            }
            return Err(error);
        }
    };
    let mut entries = index_entries(&repo)?;
    if transaction_state == "committed" {
        let mut changed = false;
        for e in &mut entries {
            if live(e)
                && !e.branch.is_empty()
                && probes::git_output(&repo, &["rev-parse", "--verify", &e.branch]).is_err()
            {
                e.detached_from = Some(std::mem::take(&mut e.branch));
                e.detached_refs = branches(&repo)
                    .into_iter()
                    .filter(|r| {
                        !events
                            .iter()
                            .any(|v| zero(v[0]) && !zero(v[1]) && v[2] == r)
                    })
                    .collect();
                e.pending = true;
                changed = true;
            }
        }
        for fields in &events {
            if !fields[2].starts_with("refs/heads/") || zero(fields[1]) {
                continue;
            }
            let candidates: Vec<usize> = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| live(e))
                .filter(|(_, e)| {
                    (e.detached_from.as_deref() == Some(fields[2])
                        || (!e.prefix.is_empty()
                            && fields[2]
                                .strip_prefix("refs/heads/")
                                .is_some_and(|r| r.starts_with(&e.prefix))))
                        && (!e.detached_refs.contains(fields[2])
                            || events.iter().any(|v| zero(v[1]) && v[0] == fields[1]))
                        && !protected_ref(&repo, e.system_ref.as_deref(), fields[2])
                })
                .filter(|(_, e)| {
                    retained_commit(&repo, &e.shortname).is_some_and(|pin| {
                        pin == fields[0]
                            || (zero(fields[0])
                                && pin == fields[1]
                                && (e.detached_from.as_deref() == Some(fields[2])
                                    || events.iter().any(|v| zero(v[1]) && v[0] == pin)))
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
                let e = &entries[i];
                let same_name = e.detached_from.as_deref() == Some(fields[2]);
                let atomic = events.iter().any(|v| zero(v[1]) && v[0] == fields[1]);
                let has_work = retained_commit(&repo, &e.shortname)
                    .zip(e.system_base.as_ref())
                    .is_some_and(|(pin, base)| pin != *base);
                // Shared source content alone cannot identify a renamed experiment.
                if !same_name && !atomic && !has_work {
                    continue;
                }
                eprintln!("residual: reattached probe {} to {}; ledger update deferred until an authorized residual mutation", e.shortname, fields[2]);
                entries[i].branch = fields[2].into();
                entries[i].detached_refs.clear();
                entries[i].detached_from = None;
                entries[i].pending = true;
                changed = true;
            }
        }
        if changed {
            write_index(&repo, &entries)?;
        }
    }
    let mut live_deletion = false;
    let mut warnings_changed = false;
    let operation = std::env::var("RESIDUAL_PROBE_OPERATION").unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    for fields in &events {
        if !fields[2].starts_with("refs/heads/") {
            continue;
        }
        for e in entries
            .iter_mut()
            .filter(|e| e.branch == fields[2] && live(e))
        {
            let pin = format!("refs/residual/probes/{}", e.shortname);
            if transaction_state == "committed"
                && !zero(fields[1])
                && !protected_ref(&repo, e.system_ref.as_deref(), fields[2])
            {
                // Git supplied the expected previous tip: this is a rewrite of the
                // same recorded ref, not adoption of a ref after absence.
                let commit = if zero(fields[0])
                    || retained_commit(&repo, &e.shortname).as_deref() == Some(fields[0])
                {
                    Some(fields[1].to_owned())
                } else {
                    safe_tip(&repo, &e.shortname, Some(fields[1].into()))
                };
                if let Some(commit) = commit {
                    if zero(fields[0]) {
                        if let Some(old) = retained_commit(&repo, &e.shortname) {
                            if !descends_from(&repo, &old, &commit) {
                                eprintln!("Replacing retained commit {old} with {commit}; retained work may become unreachable");
                            }
                        }
                    }
                    probes::git_output(&repo, &["update-ref", &pin, &commit])?;
                }
            }
            if transaction_state != "prepared" || !real_delete(&repo, fields, &events)? {
                continue;
            }
            let duplicate = !operation.is_empty()
                && e.last_warning
                    .as_ref()
                    .is_some_and(|(id, time)| id == &operation && now - *time < 30);
            live_deletion = true;
            if block {
                if !duplicate {
                    let tip = if zero(fields[0]) {
                        probes::git_output(&repo, &["rev-parse", "--verify", fields[2]]).ok()
                    } else {
                        Some(fields[0].to_owned())
                    };
                    let detail = retained_commit(&repo, &e.shortname)
                        .map(|sha| {
                            format!(
                                "pinned commit {sha}; {} current tip",
                                if tip.as_ref() == Some(&sha) {
                                    "matches"
                                } else {
                                    "differs from"
                                }
                            )
                        })
                        .unwrap_or_else(|| "no retained commit is available".into());
                    block_message(e, &detail);
                }
            } else {
                let deleted_tip = if zero(fields[0]) {
                    probes::git_output(&repo, &["rev-parse", "--verify", fields[2]]).ok()
                } else {
                    Some(fields[0].to_owned())
                };
                if let Some(target) = safe_tip(&repo, &e.shortname, deleted_tip.clone()) {
                    if retained_commit(&repo, &e.shortname).as_ref() != Some(&target) {
                        probes::git_output(&repo, &["update-ref", &pin, &target])?;
                    }
                }
                let retention = retained_commit(&repo, &e.shortname)
                    .map(|sha| {
                        format!(
                            "pinned commit {sha} ({})",
                            if deleted_tip.as_ref() == Some(&sha) {
                                "matches deleted tip"
                            } else {
                                "differs from deleted tip"
                            }
                        )
                    })
                    .unwrap_or_else(|| "commit could not be pinned".into());
                if !duplicate {
                    eprintln!("residual: branch {} was deleted or renamed; {} stays pinned for live probe {}", e.branch, retention, e.shortname);
                }
            }
            if !duplicate {
                e.last_warning = Some((operation.clone(), now));
                warnings_changed = true;
            }
        }
    }
    if warnings_changed {
        write_index(&repo, &entries)?;
    }
    Ok(live_deletion && block)
}

pub fn install_hook(hooks: &Path, block_default: bool) -> Result<()> {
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
case "$1" in prepared|committed) ;; *)
  if [ -x "$0.before-residual" ]; then exec "$0.before-residual" "$@"; fi
  exit 0 ;;
esac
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
  case "$index" in *'"retired":false'*) ;; *'"retired":'*) exit 0 ;; *'"branch":'*) ;; *) exit 0 ;; esac
  input=$(cat) || exit 0
fi
case "$1" in prepared|committed) ;; *) exit 0 ;; esac
index=${index:-$(cat "$index_file" 2>/dev/null)}
case "$index" in *'"retired":false'*) ;; *'"retired":'*) exit 0 ;; *'"branch":'*) ;; *) exit 0 ;; esac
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
printf '%s\n' "$input" | RESIDUAL_PROBE_BLOCK_DEFAULT=@DEFAULT@ RESIDUAL_PROBE_OPERATION="$PPID" residual probe guard "$1"
status=$?
[ "$1" = prepared ] && [ "$status" = 3 ] && exit 1
exit 0
"#;
    let body = body.replace("@DEFAULT@", if block_default { "1" } else { "0" });
    std::fs::write(&path, body)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

pub fn is_probe_branch(cfg: &crate::config::Config) -> Result<bool> {
    let Ok(branch) = probes::git_output(&cfg.repo_root, &["symbolic-ref", "--quiet", "HEAD"])
    else {
        return Ok(false);
    };
    let entries = index_entries(&cfg.repo_root)?;
    if protected_ref(&cfg.repo_root, None, &branch)
        || entries
            .iter()
            .any(|e| e.system_ref.as_deref() == Some(&branch))
    {
        return Ok(false);
    }
    let matching: Vec<_> = entries.iter().filter(|e| e.branch == branch).collect();
    if !matching.is_empty() {
        return Ok(matching
            .iter()
            .any(|e| live(e) && !protected_ref(&cfg.repo_root, e.system_ref.as_deref(), &branch)));
    }
    if entries
        .iter()
        .any(|e| e.branch.is_empty() && e.detached_refs.contains(&branch))
    {
        return Ok(false);
    }
    let prefix = super::config::probe_branch_prefix(&cfg.config_path)?;
    Ok(!prefix.is_empty()
        && branch
            .strip_prefix("refs/heads/")
            .is_some_and(|r| r.starts_with(&prefix)))
}

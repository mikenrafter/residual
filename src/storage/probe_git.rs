//! Owns retained probe commits and the common-git-dir branch protection index.
use super::probes::{self, Approach, Probe};
use anyhow::{Context, Result};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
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
    if dir.ends_with("residual-sidecar-checkout") {
        return Ok("sidecar".into());
    }
    let root = probes::git_output(&dir, &["rev-parse", "--show-toplevel"])?;
    Ok(format!("inline:{}", dir.strip_prefix(root)?.display()))
}
fn owns_entry(entry: &IndexEntry, source: &str) -> bool {
    entry.source == source
        // Migrate indexes generated before repository-level identities existed.
        || ledger_identity(Path::new(&entry.source)).is_ok_and(|id| id == source)
}
pub fn prepare(
    dir: &Path,
    p: &mut Probe,
    repo: Option<PathBuf>,
    system_ref: Option<String>,
    expires: Option<String>,
    config_path: Option<&Path>,
) -> Result<()> {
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
    let repo = common(repo)?;
    p.git.repo = Some(repo.clone());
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
    if let Some(reference) = system_ref {
        p.git.system_ref = Some(reference);
    }
    if p.git.system_ref.is_none() {
        p.git.system_ref = Some("HEAD".into());
    }
    if p.git.system_base.is_none() {
        if let Some(reference) = &p.git.system_ref {
            let symbolic =
                probes::git_output(repo, &["rev-parse", "--symbolic-full-name", reference])?;
            if symbolic.starts_with("refs/") {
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
    for mapping in probes::path_mappings(dir)? {
        if relevant.contains(&mapping.component) {
            p.git.component_globs.insert(mapping.glob);
        }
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
                if report.state == "live" {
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
                    if report.state == "live" {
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
            Err(e) => {
                if report.state == "live" {
                    report.state = "unknown";
                }
                report.reasons.push(Staleness {
                    kind: "unavailable".into(),
                    reason: e.to_string(),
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
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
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
    let source = p.git.ledger_id.clone().map(Ok).unwrap_or_else(|| ledger_identity(dir))?;
    anyhow::ensure!(
        !entries
            .iter()
            .any(|e| e.shortname == p.shortname && !owns_entry(e, &source)),
        "probe shortname '{}' is already retained by another ledger in this repo",
        p.shortname
    );
    if let Some(commit) = &p.git.commit {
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
    let source = p.git.ledger_id.clone().map(Ok).unwrap_or_else(|| ledger_identity(dir))?;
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
pub fn guard(transaction_state: &str) -> Result<()> {
    if transaction_state != "prepared" {
        return Ok(());
    }
    let repo = std::env::current_dir()?;
    let entries = index_entries(&repo)?;
    if entries.is_empty() {
        return Ok(());
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let mut warned = false;
    for line in input.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 3 || fields[1].is_empty() || !fields[1].bytes().all(|c| c == b'0') {
            continue;
        }
        for e in &entries {
            if e.branch == fields[2]
                && !expired(e.expires.as_deref())?
                && !e
                    .created
                    .as_ref()
                    .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                    .zip(e.max_age_days)
                    .is_some_and(|(date, days)| {
                        (Local::now().date_naive() - date).num_days() >= i64::from(days)
                    })
            {
                let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
                let directory = e.command_dir.as_deref().unwrap_or(Path::new("."));
                eprintln!("residual: branch {} is used by live probe {}; retained commit is pinned. Expire it with: cd {} && residual probe expire {} --reason REASON", e.branch, e.shortname, quote(&directory.to_string_lossy()), quote(&e.shortname));
                warned = true;
            }
        }
    }
    if warned
        && probes::git_output(
            &repo,
            &["config", "--bool", "--get", "residual.probes.blockDelete"],
        )
        .ok()
        .as_deref()
            == Some("true")
    {
        anyhow::bail!("live probe branch deletion blocked by residual.probes.blockDelete")
    }
    Ok(())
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
    let executable = std::env::current_exe()?;
    let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let shell = which::which("sh")?;
    let body = format!("#!{}\n{}\ninput=$(mktemp) || exit 1\ntrap 'rm -f \"$input\"' EXIT HUP INT TERM\ncat > \"$input\"\nif [ -x {} ]; then\n  {} \"$@\" < \"$input\" || exit $?\nfi\n{} probe guard \"$1\" < \"$input\"\n", shell.display(), MARKER, quote(&before), quote(&before), quote(&executable));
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

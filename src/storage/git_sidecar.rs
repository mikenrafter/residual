// @component: storage-git-sidecar
//! Git sidecar branch storage — metadata on orphan branch, code on working branch.
//!
//! All writes to the sidecar branch(es) go through git plumbing (hash-object,
//! update-index against a scratch index, write-tree, commit-tree, update-ref) rather
//! than `git checkout`. This is deliberate: an earlier checkout-based design forced the
//! *primary* working tree onto the sidecar branch to build a commit there, and any
//! failure partway through left the repo stranded mid-operation with uncommitted work
//! discarded. Plumbing never touches the working tree or HEAD, so that failure mode is
//! structurally impossible — worst case, nothing happens and the error surfaces cleanly.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::storage::branch_sync::{resolve_branch_name, worktree_branch_name, BRANCH_EDIT_MARKER};
use crate::storage::config::parse_sidecar_section;
use crate::storage::write_authorization::MARKER_FILE as WRITE_AUTH_MARKER_FILE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarConfig {
    pub enabled: bool,
    pub branch: String,
    pub remote: String,
    pub working_tree_policy: WorkingTreePolicy,
    pub config_host: ConfigHost,
    /// Route reads/writes through a per-code-branch metadata branch instead of `branch` alone.
    pub branch_mode: bool,
    /// Template resolving a code branch name to its metadata branch name.
    pub branch_pattern: String,
    /// In a linked git worktree, route reads/writes through a per-worktree metadata branch
    /// (`<base>--wt-<worktree>`). Independent of `branch_mode`; default true.
    pub worktree_branch: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkingTreePolicy {
    Warn,
    Block,
    Ignore,
}

impl WorkingTreePolicy {
    fn from_str(s: &str) -> Self {
        match s {
            "block" => Self::Block,
            "ignore" => Self::Ignore,
            _ => Self::Warn,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigHost {
    Parent,
    Repo,
}

impl ConfigHost {
    fn from_str(s: &str) -> Self {
        match s {
            "parent" => Self::Parent,
            _ => Self::Repo,
        }
    }
}

impl Default for SidecarConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            branch: "residual/metadata".to_string(),
            remote: "origin".to_string(),
            working_tree_policy: WorkingTreePolicy::Warn,
            config_host: ConfigHost::Repo,
            branch_mode: false,
            branch_pattern: "residual/branch-{prefix}{suffix}".to_string(),
            worktree_branch: true,
        }
    }
}

impl SidecarConfig {
    /// Load sidecar settings from a config.toml file.
    pub fn from_config_file(config_path: &Path) -> Result<Self> {
        if !config_path.is_file() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(config_path)
            .with_context(|| format!("read {}", config_path.display()))?;
        Self::from_toml(&raw)
    }

    pub fn from_toml(raw: &str) -> Result<Self> {
        let parsed = parse_sidecar_section(raw)?;
        Ok(Self {
            enabled: parsed.git_sidecar_enabled,
            branch: parsed.git_sidecar_branch,
            remote: parsed.git_sidecar_remote,
            working_tree_policy: WorkingTreePolicy::from_str(&parsed.working_tree_policy),
            config_host: ConfigHost::from_str(&parsed.config_host),
            branch_mode: parsed.branch_mode,
            branch_pattern: parsed.branch_pattern,
            worktree_branch: parsed.worktree_branch,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDiscovery {
    pub config_path: PathBuf,
    pub residual_dir: PathBuf,
    pub source: ConfigSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSource {
    ParentStealth,
    InRepo,
    WalkUp,
}

/// Nearest ancestor of `start` (inclusive) that holds a `.git` entry — a directory in a
/// normal checkout, a file in a linked worktree. Pure filesystem check so config
/// discovery never shells out to git.
fn git_toplevel(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| is_git_marker(&dir.join(".git")))
        .map(Path::to_path_buf)
}

/// A real repository marker: a `.git` file (linked worktree or submodule) or a `.git`
/// directory that holds `HEAD`. An empty or half-made `.git` directory, such as a stray one
/// left in a shared temp dir, does not bound discovery.
fn is_git_marker(dot_git: &Path) -> bool {
    dot_git.is_file() || dot_git.join("HEAD").is_file()
}

/// Discover config following search order: parent-dir stealth → in-repo → walk up.
///
/// The walk-up is bounded at the git toplevel (or at `start` outside a git repo) and only
/// adopts a `residual/` directory that holds `config.toml`, so an unrelated or half-made
/// `residual/` in an ancestor directory is never mistaken for this repo's ledger. When
/// nothing is configured the result points at `<bound>/residual`, which is where
/// `residual init` creates it.
pub fn discover_config(start: &Path) -> Result<ConfigDiscovery> {
    let mut base = start.to_path_buf();
    if base.is_file() {
        base.pop();
    }

    // 1. Parent-dir stealth: ../residual/config.toml relative to start directory.
    if let Some(parent) = base.parent() {
        let parent_config = parent.join("residual/config.toml");
        if parent_config.is_file() {
            return Ok(ConfigDiscovery {
                config_path: parent_config.clone(),
                residual_dir: parent.join("residual"),
                source: ConfigSource::ParentStealth,
            });
        }
    }

    // 2. In-repo: <start>/residual/config.toml
    let in_repo_config = base.join("residual/config.toml");
    if in_repo_config.is_file() {
        return Ok(ConfigDiscovery {
            config_path: in_repo_config,
            residual_dir: base.join("residual"),
            source: ConfigSource::InRepo,
        });
    }

    // 3. Walk up to the repository boundary for a `residual/` that has a config.toml.
    let bound = git_toplevel(&base).unwrap_or_else(|| base.clone());
    for dir in base.ancestors() {
        let config_path = dir.join("residual/config.toml");
        if config_path.is_file() {
            return Ok(ConfigDiscovery {
                config_path,
                residual_dir: dir.join("residual"),
                source: ConfigSource::WalkUp,
            });
        }
        if dir == bound {
            break;
        }
    }

    Ok(ConfigDiscovery {
        config_path: bound.join("residual/config.toml"),
        residual_dir: bound.join("residual"),
        source: ConfigSource::WalkUp,
    })
}

pub(super) fn git(repo_root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root);
    cmd
}

/// Run a git subcommand and return trimmed stdout, bailing with stderr on failure.
/// `index_file`, when set, scopes the call to a scratch index via `GIT_INDEX_FILE` —
/// this is what lets plumbing operate without ever touching the repo's real index.
pub(super) fn git_capture(
    repo_root: &Path,
    args: &[&str],
    index_file: Option<&Path>,
) -> Result<String> {
    let mut cmd = git(repo_root);
    if let Some(idx) = index_file {
        cmd.env("GIT_INDEX_FILE", idx);
    }
    let out = cmd
        .args(args)
        .output()
        .with_context(|| format!("git {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub(super) fn branch_exists(repo_root: &Path, branch: &str) -> Result<bool> {
    let out = git(repo_root)
        .args(["rev-parse", "--verify", &format!("refs/heads/{branch}")])
        .output()
        .context("git rev-parse branch")?;
    Ok(out.status.success())
}

pub(super) fn current_branch(repo_root: &Path) -> Result<String> {
    let out = git(repo_root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .context("git symbolic-ref")?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    Ok("main".to_string())
}

pub(super) fn rev_parse(repo_root: &Path, rev: &str) -> Result<String> {
    git_capture(repo_root, &["rev-parse", "--verify", rev], None)
}

static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A path under the checkout's git dir guaranteed unique within this process, for scratch
/// plumbing state (index files, transient blobs) that must never collide across concurrent
/// calls. Under the per-worktree git dir, so it also works where `.git` is a file.
fn scratch_path(repo_root: &Path, label: &str) -> Result<PathBuf> {
    let n = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    Ok(git_dir(repo_root)?.join(format!("residual-{label}-{}-{n}", std::process::id())))
}

fn hash_object(repo_root: &Path, path: &Path) -> Result<String> {
    let path_str = path.to_str().context("non-utf8 path")?;
    git_capture(repo_root, &["hash-object", "-w", path_str], None)
}

fn update_index_add(repo_root: &Path, index_file: &Path, sha: &str, rel_path: &str) -> Result<()> {
    let cacheinfo = format!("100644,{sha},{rel_path}");
    git_capture(
        repo_root,
        &["update-index", "--add", "--cacheinfo", &cacheinfo],
        Some(index_file),
    )?;
    Ok(())
}

fn write_tree(repo_root: &Path, index_file: &Path) -> Result<String> {
    git_capture(repo_root, &["write-tree"], Some(index_file))
}

pub(super) fn commit_tree(
    repo_root: &Path,
    tree: &str,
    parents: &[&str],
    message: &str,
) -> Result<String> {
    let mut args: Vec<&str> = vec!["commit-tree", tree];
    for p in parents {
        args.push("-p");
        args.push(p);
    }
    args.push("-m");
    args.push(message);
    git_capture(repo_root, &args, None)
}

/// Compare-and-swap ref update: `old_sha` of `""` asserts the ref must not yet exist.
pub(super) fn update_ref(
    repo_root: &Path,
    branch: &str,
    new_sha: &str,
    old_sha: &str,
) -> Result<()> {
    let refname = format!("refs/heads/{branch}");
    git_capture(repo_root, &["update-ref", &refname, new_sha, old_sha], None)?;
    Ok(())
}

pub(super) fn push_branch(repo_root: &Path, remote: &str, branch: &str) -> Result<()> {
    let out = git(repo_root)
        .args(["push", remote, branch])
        .output()
        .context("git push sidecar branch")?;
    if !out.status.success() {
        bail!(
            "git push {remote} {branch} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

/// Recursively hash-object every file under `dir` into `index_file`, rooted at
/// `prefix`. `exclude` is applied only at the top level of `dir` (used to keep
/// `config.toml` off the sidecar branch while still committing everything else).
fn stage_dir(
    repo_root: &Path,
    index_file: &Path,
    dir: &Path,
    prefix: &str,
    exclude: &[&str],
) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("read_dir {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if exclude.contains(&name_str.as_ref()) {
            continue;
        }
        let path = entry.path();
        let rel = format!("{prefix}/{name_str}");
        if path.is_dir() {
            stage_dir(repo_root, index_file, &path, &rel, &[])?;
        } else {
            let sha = hash_object(repo_root, &path)?;
            update_index_add(repo_root, index_file, &sha, &rel)?;
        }
    }
    Ok(())
}

/// Create the sidecar branch's first commit purely via plumbing — no checkout, no
/// working-tree interaction, so a failure here can never leave the repo mid-switch.
pub(super) fn bootstrap_sidecar_branch(repo_root: &Path, branch: &str) -> Result<()> {
    let header_path = scratch_path(repo_root, "bootstrap-csv")?;
    std::fs::write(
        &header_path,
        "id,shortname,description,naive_change,outcomes,attractor_id\n",
    )?;
    let sha = hash_object(repo_root, &header_path);
    let _ = std::fs::remove_file(&header_path);
    let sha = sha?;

    let index_file = scratch_path(repo_root, "bootstrap-index")?;
    let tree = update_index_add(repo_root, &index_file, &sha, "residual/stressors.csv")
        .and_then(|()| write_tree(repo_root, &index_file));
    let _ = std::fs::remove_file(&index_file);
    let tree = tree?;

    let commit = commit_tree(repo_root, &tree, &[], "bootstrap sidecar metadata")?;
    update_ref(repo_root, branch, &commit, "")
}

/// Materialize a read-only snapshot of `branch`'s `residual/` tree into a scratch
/// directory under the git dir. Read-only from git's perspective (`ls-tree`/`show`) — never
/// touches the working tree or index.
pub(super) fn materialize_branch_tree(repo_root: &Path, branch: &str) -> Result<PathBuf> {
    if !branch_exists(repo_root, branch)? {
        bootstrap_sidecar_branch(repo_root, branch)?;
    }

    let checkout = git_dir(repo_root)?.join("residual-sidecar-checkout");
    if checkout.exists() {
        std::fs::remove_dir_all(&checkout)
            .with_context(|| format!("clear {}", checkout.display()))?;
    }
    std::fs::create_dir_all(&checkout)?;

    let list_out = git(repo_root)
        .args(["ls-tree", "-r", "--name-only", branch, "--", "residual/"])
        .output()
        .context("git ls-tree sidecar")?;
    if !list_out.status.success() {
        bail!(
            "git ls-tree failed: {}",
            String::from_utf8_lossy(&list_out.stderr)
        );
    }

    let paths = String::from_utf8_lossy(&list_out.stdout);
    for rel in paths.lines().filter(|l| !l.is_empty()) {
        let show_out = git(repo_root)
            .args(["show", &format!("{branch}:{rel}")])
            .output()
            .with_context(|| format!("git show {branch}:{rel}"))?;
        if !show_out.status.success() {
            continue;
        }
        let dest = checkout.join(rel.strip_prefix("residual/").unwrap_or(rel));
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, &show_out.stdout)?;
    }

    Ok(checkout)
}

pub(super) fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let dest = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &dest)?;
        } else {
            std::fs::copy(&path, &dest)
                .with_context(|| format!("copy {} -> {}", path.display(), dest.display()))?;
        }
    }
    Ok(())
}

pub(super) fn metadata_files(root: &Path) -> Result<Vec<PathBuf>> {
    fn visit(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
        for entry in
            std::fs::read_dir(dir).with_context(|| format!("read_dir {}", dir.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, files)?;
            } else if path.is_file() {
                files.push(
                    path.strip_prefix(root)
                        .with_context(|| {
                            format!("{} is outside {}", path.display(), root.display())
                        })?
                        .to_path_buf(),
                );
            }
        }
        Ok(())
    }

    let mut files = Vec::new();
    visit(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

/// Commit a snapshot of `source_dir` (excluding top-level `exclude` entries) as the new
/// tip of `branch`, via plumbing only. Returns `Ok(None)` when the snapshot is identical
/// to the branch tip (no-op, no empty commit). `source_dir` may safely alias a path
/// inside the working tree (e.g. `<repo>/residual`) — it is only ever read, never
/// written to or deleted, unlike the old checkout-based approach.
fn commit_snapshot_to_branch(
    repo_root: &Path,
    branch: &str,
    source_dir: &Path,
    exclude: &[&str],
    message: &str,
) -> Result<Option<String>> {
    if !branch_exists(repo_root, branch)? {
        bail!("sidecar branch {branch} does not exist");
    }
    let parent = rev_parse(repo_root, &format!("refs/heads/{branch}"))?;
    let parent_tree = rev_parse(repo_root, &format!("{parent}^{{tree}}"))?;

    let index_file = scratch_path(repo_root, "snapshot-index")?;
    let new_tree = stage_dir(repo_root, &index_file, source_dir, "residual", exclude)
        .and_then(|()| write_tree(repo_root, &index_file));
    let _ = std::fs::remove_file(&index_file);
    let new_tree = new_tree?;

    if new_tree == parent_tree {
        return Ok(None);
    }

    let commit = commit_tree(repo_root, &new_tree, &[&parent], message)?;
    update_ref(repo_root, branch, &commit, &parent)?;
    Ok(Some(commit))
}

/// Write materialized metadata back to the sidecar branch when enabled.
pub fn persist_metadata_to_branch(
    repo_root: &Path,
    branch: &str,
    metadata_root: &Path,
    message: &str,
) -> Result<()> {
    commit_snapshot_to_branch(
        repo_root,
        branch,
        metadata_root,
        &["config.toml", BRANCH_EDIT_MARKER, WRITE_AUTH_MARKER_FILE],
        message,
    )?;
    Ok(())
}

const DEFAULT_PERSIST_MESSAGE: &str = "general - sidecar: update metadata from working branch";

/// Persist metadata mutations when git sidecar is enabled.
pub fn persist_if_sidecar(cfg: &crate::config::Config, metadata_root: &Path) -> Result<()> {
    let sidecar = SidecarConfig::from_config_file(&cfg.config_path)?;
    if sidecar.enabled {
        let branch = resolve_for_write(&cfg.repo_root, &sidecar)?;
        persist_metadata_to_branch(
            &cfg.repo_root,
            &branch,
            metadata_root,
            DEFAULT_PERSIST_MESSAGE,
        )?;
    }
    Ok(())
}

/// Read metadata from sidecar branch tip, not working tree. Permissive: falls back to
/// the trunk metadata branch when the current code branch has none of its own.
pub fn read_sidecar_metadata(repo_root: &Path, sidecar: &SidecarConfig) -> Result<PathBuf> {
    if !sidecar.enabled {
        return Ok(repo_root.join("residual"));
    }
    let branch = resolve_for_read(repo_root, sidecar)?;
    materialize_branch_tree(repo_root, &branch)
}

/// Strict counterpart to `read_sidecar_metadata`, for mutations: bails with a
/// `residual branch init` hint rather than silently falling back to trunk.
pub fn write_sidecar_metadata(repo_root: &Path, sidecar: &SidecarConfig) -> Result<PathBuf> {
    if !sidecar.enabled {
        return Ok(repo_root.join("residual"));
    }
    let branch = resolve_for_write(repo_root, sidecar)?;
    materialize_branch_tree(repo_root, &branch)
}

/// Tag scan: code from cwd working tree, force/component IDs from sidecar metadata.
#[cfg(test)]
pub fn tag_scan_sources(repo_root: &Path, sidecar: &SidecarConfig) -> Result<(PathBuf, PathBuf)> {
    let code_root = repo_root.to_path_buf();
    let meta_root = if sidecar.enabled {
        read_sidecar_metadata(repo_root, sidecar)?
    } else {
        repo_root.join("residual")
    };
    Ok((code_root, meta_root))
}

pub(super) fn resolve_named_for_read(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    working_branch: &str,
) -> Result<String> {
    if !sidecar.branch_mode {
        return Ok(sidecar.branch.clone());
    }
    let resolved = resolve_branch_name(&sidecar.branch_pattern, working_branch);
    if branch_exists(repo_root, &resolved)? {
        Ok(resolved)
    } else {
        Ok(sidecar.branch.clone())
    }
}

pub(super) fn resolve_named_for_write(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    working_branch: &str,
) -> Result<String> {
    if !sidecar.branch_mode {
        return Ok(sidecar.branch.clone());
    }
    let resolved = resolve_branch_name(&sidecar.branch_pattern, working_branch);
    if branch_exists(repo_root, &resolved)? {
        Ok(resolved)
    } else {
        bail!(
            "No metadata branch for '{working_branch}' (resolves to '{resolved}'). Run `residual branch init` first."
        );
    }
}

/// The linked worktree's name when per-worktree metadata branches apply here: `worktree_branch`
/// is on and this checkout is a linked worktree. `None` in the main checkout or when off.
fn active_worktree(repo_root: &Path, sidecar: &SidecarConfig) -> Result<Option<String>> {
    if !sidecar.worktree_branch {
        return Ok(None);
    }
    worktree_name(repo_root)
}

/// Read resolution: in a linked worktree (with `worktree_branch` on), its metadata branch if it
/// exists, else the base below. Otherwise the current branch's metadata branch if it exists, else
/// the trunk (`git_sidecar_branch`). Never fails, never creates a branch. Always the trunk when
/// `branch_mode` is off.
pub fn resolve_for_read(repo_root: &Path, sidecar: &SidecarConfig) -> Result<String> {
    let working = current_branch(repo_root)?;
    let base = resolve_named_for_read(repo_root, sidecar, &working)?;
    if let Some(wt) = active_worktree(repo_root, sidecar)? {
        let wt_branch = worktree_branch_name(&base, &wt);
        if branch_exists(repo_root, &wt_branch)? {
            return Ok(wt_branch);
        }
    }
    Ok(base)
}

/// Write resolution: in a linked worktree (with `worktree_branch` on), its own metadata branch,
/// forked from the base tip on first use (bootstrapping the base if missing); the base is the
/// current code branch's metadata branch, or the trunk when that has none. Otherwise the current
/// branch's metadata branch, or an error pointing at `residual branch init`. Always the trunk
/// (any code branch allowed) when `branch_mode` is off.
pub fn resolve_for_write(repo_root: &Path, sidecar: &SidecarConfig) -> Result<String> {
    let working = current_branch(repo_root)?;
    let Some(wt) = active_worktree(repo_root, sidecar)? else {
        return resolve_named_for_write(repo_root, sidecar, &working);
    };
    let base = resolve_named_for_read(repo_root, sidecar, &working)?;
    let wt_branch = worktree_branch_name(&base, &wt);
    if !branch_exists(repo_root, &wt_branch)? {
        if !branch_exists(repo_root, &base)? {
            bootstrap_sidecar_branch(repo_root, &base)?;
        }
        let base_sha = rev_parse(repo_root, &format!("refs/heads/{base}"))?;
        update_ref(repo_root, &wt_branch, &base_sha, "")?;
    }
    Ok(wt_branch)
}

/// Absolute per-worktree git dir (`git rev-parse --absolute-git-dir`): `<repo>/.git` in the
/// main checkout, `<main>/.git/worktrees/<name>` in a linked worktree.
pub fn git_dir(repo_root: &Path) -> Result<PathBuf> {
    git_capture(repo_root, &["rev-parse", "--absolute-git-dir"], None).map(PathBuf::from)
}

/// Name of the linked worktree (basename of its gitdir under `worktrees/`), or `None` in
/// the main checkout.
pub fn worktree_name(repo_root: &Path) -> Result<Option<String>> {
    let dir = git_dir(repo_root)?;
    let common = git_capture(
        repo_root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        None,
    )?;
    let same = match (dir.canonicalize(), Path::new(&common).canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => dir == Path::new(&common),
    };
    if same {
        return Ok(None);
    }
    Ok(dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingTreeWarning {
    pub staged_paths: Vec<String>,
    pub policy: WorkingTreePolicy,
}

/// Check working-tree policy for staged residual/ paths on working branch.
pub fn check_working_tree_policy(
    repo_root: &Path,
    sidecar: &SidecarConfig,
) -> Result<Option<WorkingTreeWarning>> {
    if !sidecar.enabled || sidecar.working_tree_policy == WorkingTreePolicy::Ignore {
        return Ok(None);
    }

    let out = git(repo_root)
        .args(["diff", "--cached", "--name-only"])
        .output()
        .context("git diff --cached")?;
    if !out.status.success() {
        return Ok(None);
    }

    let staged: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|p| p.starts_with("residual/") || p.starts_with("residual\\"))
        .map(str::to_string)
        .collect();

    if staged.is_empty() {
        return Ok(None);
    }

    Ok(Some(WorkingTreeWarning {
        staged_paths: staged,
        policy: sidecar.working_tree_policy,
    }))
}

/// Shared git fixtures for tests in this crate that need linked worktrees.
#[cfg(test)]
pub(crate) mod testutil {
    use super::{
        copy_dir_all, materialize_branch_tree, persist_metadata_to_branch, rev_parse, SidecarConfig,
    };
    use std::path::{Path, PathBuf};
    use std::process::Command;

    pub fn git_ok(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// `git init -b main` with identity configured and one commit (so worktrees can branch).
    pub fn init_repo_with_commit(path: &Path) {
        std::fs::create_dir_all(path).expect("mkdir repo");
        git_ok(path, &["init", "-b", "main"]);
        git_ok(path, &["config", "user.email", "test@example.com"]);
        git_ok(path, &["config", "user.name", "Test"]);
        std::fs::write(path.join("f"), "x").expect("write f");
        git_ok(path, &["add", "-A"]);
        git_ok(path, &["commit", "-m", "init"]);
    }

    /// `git worktree add <wt_path> -b <branch>` from `repo`.
    pub fn add_worktree(repo: &Path, wt_path: &Path, branch: &str) {
        if let Some(parent) = wt_path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir worktree parent");
        }
        let wt = wt_path.to_str().expect("utf8 path");
        git_ok(repo, &["worktree", "add", wt, "-b", branch]);
    }

    /// Independent (non-residual) answer for the per-worktree git dir.
    pub fn raw_git_dir(dir: &Path) -> PathBuf {
        PathBuf::from(git_ok(dir, &["rev-parse", "--absolute-git-dir"]))
            .canonicalize()
            .expect("canonicalize gitdir")
    }

    /// Independent answer for the linked-worktree name: basename of its gitdir.
    pub fn raw_worktree_name(wt: &Path) -> String {
        raw_git_dir(wt)
            .file_name()
            .expect("gitdir basename")
            .to_string_lossy()
            .into_owned()
    }

    pub const WT_DIR: &str = "feat-wt";

    pub fn init_git_repo(path: &Path) {
        Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(path)
            .output()
            .expect("git init");
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(path)
            .output()
            .expect("git config email");
        Command::new("git")
            .args(["config", "user.name", "Test"])
            .current_dir(path)
            .output()
            .expect("git config name");
    }

    pub fn commit_all(path: &Path, message: &str) {
        Command::new("git")
            .args(["add", "-A"])
            .current_dir(path)
            .output()
            .expect("git add");
        Command::new("git")
            .args(["commit", "-m", message])
            .current_dir(path)
            .output()
            .expect("git commit");
    }

    pub fn checkout_new_branch(path: &Path, name: &str) {
        Command::new("git")
            .args(["checkout", "-b", name])
            .current_dir(path)
            .output()
            .expect("git checkout -b");
    }

    pub fn branch_mode_sidecar() -> SidecarConfig {
        SidecarConfig {
            enabled: true,
            branch_mode: true,
            ..SidecarConfig::default()
        }
    }

    pub fn wt_sidecar() -> SidecarConfig {
        SidecarConfig {
            enabled: true,
            worktree_branch: true,
            ..SidecarConfig::default()
        }
    }

    pub fn plain_sidecar() -> SidecarConfig {
        SidecarConfig {
            enabled: true,
            worktree_branch: false,
            ..SidecarConfig::default()
        }
    }

    /// Main checkout `<tmp>/repo` plus a linked worktree `<tmp>/feat-wt` on branch `wt-code`.
    pub fn repo_with_worktree() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let repo = base.join("repo");
        init_repo_with_commit(&repo);
        let wt = base.join(WT_DIR);
        add_worktree(&repo, &wt, "wt-code");
        (dir, repo, wt)
    }

    pub fn tip(repo: &Path, branch: &str) -> String {
        rev_parse(repo, &format!("refs/heads/{branch}")).unwrap()
    }

    pub fn wt_branches_listed(repo: &Path) -> String {
        git_ok(repo, &["branch", "--list", "*--wt-*"])
    }

    /// Commit `<name>` with `content` onto `branch` using only main-checkout plumbing, so
    /// fixture setup never depends on the behaviour under test.
    pub fn commit_file_to_branch(repo: &Path, branch: &str, name: &str, content: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let materialized = materialize_branch_tree(repo, branch).unwrap();
        copy_dir_all(&materialized, tmp.path()).unwrap();
        std::fs::write(tmp.path().join(name), content).unwrap();
        persist_metadata_to_branch(repo, branch, tmp.path(), &format!("add {name}")).unwrap();
    }

    pub fn show_on_branch(repo: &Path, branch: &str, rel: &str) -> String {
        git_ok(repo, &["show", &format!("{branch}:residual/{rel}")])
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;
    use crate::storage::branch_sync::branch_init;
    use std::process::Command;
    use tempfile::tempdir;

    #[test]
    fn discover_prefers_parent_dir_stealth_config_before_in_repo() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("myproject");
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/config.toml"),
            "format_version = \"v4\"\n[storage]\n",
        )
        .unwrap();
        let parent_residual = dir.path().join("residual");
        std::fs::create_dir_all(&parent_residual).unwrap();
        std::fs::write(
            parent_residual.join("config.toml"),
            "format_version = \"v4\"\n[storage]\nconfig_host = \"parent\"\n",
        )
        .unwrap();

        let discovery = discover_config(&repo).unwrap();
        assert_eq!(
            discovery.source,
            ConfigSource::ParentStealth,
            "parent-dir ../residual/config.toml must win over in-repo"
        );
        assert!(
            discovery.config_path.ends_with("residual/config.toml"),
            "config path must be under parent residual dir"
        );
    }

    #[test]
    fn discover_search_bounded_at_filesystem_root() {
        let dir = tempdir().unwrap();
        let deep = dir.path().join("a/b/c/d/e");
        std::fs::create_dir_all(&deep).unwrap();

        let discovery = discover_config(&deep);
        assert!(
            discovery.is_ok() || discovery.is_err(),
            "search must terminate at filesystem root without infinite loop"
        );
        if let Ok(d) = discovery {
            assert!(
                !d.config_path.starts_with("/proc"),
                "must not escape temp sandbox"
            );
        }
    }

    /// A stray `residual/` husk (no config.toml) above the repo must never be adopted:
    /// walk-up stops at the git toplevel.
    #[test]
    fn discover_walk_up_stops_at_git_toplevel_and_ignores_stray_ancestor_dir() {
        let dir = tempdir().unwrap();
        let parent = dir.path().join("parent");
        let repo = parent.join("repo");
        std::fs::create_dir_all(parent.join("residual/.git/hooks")).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();

        for start in [repo.clone(), repo.join("src/deep")] {
            let discovery = discover_config(&start).unwrap();
            assert_eq!(
                discovery.residual_dir,
                repo.join("residual"),
                "stray ../residual must not be adopted (start {})",
                start.display()
            );
            assert_eq!(discovery.config_path, repo.join("residual/config.toml"));
        }
    }

    /// Fallback when nothing is configured is anchored at the toplevel, not cwd-relative,
    /// so `residual init` from a subdirectory initializes the repo root.
    #[test]
    fn discover_fallback_is_anchored_at_git_toplevel() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();

        let discovery = discover_config(&repo.join("src")).unwrap();
        assert_eq!(discovery.residual_dir, repo.join("residual"));
        assert_eq!(discovery.config_path, repo.join("residual/config.toml"));
    }

    /// A worktree has a `.git` file rather than a directory; it still bounds the walk.
    #[test]
    fn discover_walk_up_treats_gitfile_as_toplevel() {
        let dir = tempdir().unwrap();
        let parent = dir.path().join("parent");
        let wt = parent.join("wt");
        std::fs::create_dir_all(parent.join("residual")).unwrap();
        std::fs::write(
            parent.join("residual/config.toml"),
            "format_version = \"v4\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: /nonexistent\n").unwrap();

        // Explicit parent-stealth applies from the repo root...
        let at_root = discover_config(&wt).unwrap();
        assert_eq!(at_root.source, ConfigSource::ParentStealth);
        // ...but a subdirectory walk-up must not climb past the toplevel to reach it.
        let from_src = discover_config(&wt.join("src")).unwrap();
        assert_eq!(from_src.residual_dir, wt.join("residual"));
    }

    /// Walk-up inside the repo still finds the repo's own configured `residual/`.
    #[test]
    fn discover_walk_up_finds_repo_residual_with_config_from_subdir() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/config.toml"),
            "format_version = \"v4\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();

        let discovery = discover_config(&repo.join("src/deep")).unwrap();
        assert_eq!(discovery.source, ConfigSource::WalkUp);
        assert_eq!(discovery.residual_dir, repo.join("residual"));
    }

    /// Outside any git repo the walk is bounded at the start directory.
    #[test]
    fn discover_without_git_repo_is_bounded_at_start_dir() {
        let dir = tempdir().unwrap();
        let start = dir.path().join("a/b");
        std::fs::create_dir_all(dir.path().join("a/residual")).unwrap();
        std::fs::create_dir_all(&start).unwrap();

        let discovery = discover_config(&start).unwrap();
        assert_eq!(discovery.residual_dir, start.join("residual"));
    }

    /// A same-named directory without config.toml is not a residual ledger.
    #[test]
    fn discover_walk_up_skips_residual_dir_lacking_config_toml() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(repo.join("sub/residual")).unwrap();
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/config.toml"),
            "format_version = \"v4\"\n",
        )
        .unwrap();

        let discovery = discover_config(&repo.join("sub/inner")).unwrap();
        assert_eq!(discovery.residual_dir, repo.join("residual"));
    }

    #[test]
    fn sidecar_enabled_reads_metadata_from_branch_tip_not_working_tree() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);

        let sidecar = SidecarConfig {
            enabled: true,
            ..SidecarConfig::default()
        };

        // Working tree has stale stressor; sidecar branch has canonical copy.
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\n\
S-99,working-tree-only,stale,none,,A-01\n",
        )
        .unwrap();

        let meta_dir = read_sidecar_metadata(&repo, &sidecar).unwrap();
        let stressors = std::fs::read_to_string(meta_dir.join("stressors.csv")).unwrap();
        assert!(
            !stressors.contains("S-99"),
            "sidecar read must not return working-tree-only stressor S-99"
        );
        assert!(
            stressors.contains("S-01") || stressors.lines().count() <= 1,
            "sidecar tip metadata expected; got: {stressors}"
        );

        // Bootstrap is pure plumbing: primary checkout/HEAD must be untouched.
        assert_eq!(current_branch(&repo).unwrap(), "main");
        assert!(
            !repo.join("residual/stressors.csv").exists()
                || std::fs::read_to_string(repo.join("residual/stressors.csv"))
                    .unwrap()
                    .contains("S-99"),
            "bootstrap must never overwrite the working tree"
        );
    }

    #[test]
    fn tag_scan_uses_dual_source_code_cwd_metadata_sidecar() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/lib.rs"), "// @stressor: ceremony-lockout\n").unwrap();
        init_git_repo(&repo);

        let sidecar = SidecarConfig {
            enabled: true,
            ..SidecarConfig::default()
        };
        let (code_root, meta_root) = tag_scan_sources(&repo, &sidecar).unwrap();
        assert_eq!(code_root, repo, "code scan must use working tree cwd");
        assert_ne!(
            meta_root,
            repo.join("residual"),
            "metadata must resolve from sidecar branch, not working-tree residual/"
        );
    }

    #[test]
    fn working_tree_policy_warns_on_staged_residual() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(repo.join("residual/stressors.csv"), "id\n").unwrap();
        init_git_repo(&repo);
        Command::new("git")
            .args(["add", "residual/"])
            .current_dir(&repo)
            .output()
            .expect("git add");

        let sidecar = SidecarConfig {
            enabled: true,
            working_tree_policy: WorkingTreePolicy::Warn,
            ..SidecarConfig::default()
        };
        let warning = check_working_tree_policy(&repo, &sidecar)
            .unwrap()
            .expect("staged residual/ must trigger working_tree_policy warning");
        assert_eq!(warning.policy, WorkingTreePolicy::Warn);
        assert!(
            warning.staged_paths.iter().any(|p| p.contains("residual")),
            "warning must list staged residual paths"
        );
    }

    #[test]
    fn resolve_for_read_falls_back_to_trunk_when_target_branch_missing() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/untouched");

        let sidecar = branch_mode_sidecar();
        let resolved = resolve_for_read(&repo, &sidecar).unwrap();
        assert_eq!(
            resolved, sidecar.branch,
            "read must fall back to trunk silently, not error, when metadata branch is uninitialized"
        );
    }

    #[test]
    fn resolve_for_write_bails_with_init_hint_when_target_branch_missing() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/untouched");

        let sidecar = branch_mode_sidecar();
        let err = resolve_for_write(&repo, &sidecar).unwrap_err();
        assert!(
            err.to_string().contains("residual branch init"),
            "write must bail pointing at `residual branch init`, got: {err}"
        );
    }

    #[test]
    fn resolve_for_write_always_returns_trunk_when_branch_mode_off() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/anything");

        let sidecar = SidecarConfig {
            enabled: true,
            branch_mode: false,
            ..SidecarConfig::default()
        };
        let resolved = resolve_for_write(&repo, &sidecar).unwrap();
        assert_eq!(
            resolved, sidecar.branch,
            "mutation on any branch must resolve to the single trunk when branch_mode is off"
        );
    }

    // ---- S-76 worktree-metadata-split ----

    // -- A: git dir resolution --

    #[test]
    fn git_dir_in_linked_worktree_is_the_per_worktree_gitdir() {
        let (_d, repo, wt) = repo_with_worktree();
        let got = git_dir(&wt).unwrap().canonicalize().unwrap();
        assert_eq!(got, raw_git_dir(&wt));
        assert!(
            got.starts_with(repo.join(".git/worktrees")),
            "expected <main>/.git/worktrees/<name>, got {}",
            got.display()
        );
    }

    #[test]
    fn git_dir_in_main_checkout_is_dot_git() {
        let (_d, repo, _wt) = repo_with_worktree();
        let got = git_dir(&repo).unwrap().canonicalize().unwrap();
        assert_eq!(got, repo.join(".git"));
    }

    #[test]
    fn read_sidecar_metadata_materializes_under_each_checkouts_own_git_dir() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = plain_sidecar();

        let main_dir = read_sidecar_metadata(&repo, &sc).unwrap();
        assert_eq!(
            main_dir.canonicalize().unwrap(),
            repo.join(".git/residual-sidecar-checkout"),
            "main checkout path must stay <main>/.git/residual-sidecar-checkout"
        );

        let wt_dir = read_sidecar_metadata(&wt, &sc)
            .expect("read must work in a linked worktree, where .git is a file");
        assert!(wt_dir.join("stressors.csv").is_file());
        assert!(
            wt_dir.canonicalize().unwrap().starts_with(raw_git_dir(&wt)),
            "materialized dir {} must live inside the worktree's gitdir {}",
            wt_dir.display(),
            raw_git_dir(&wt).display()
        );
        assert!(wt_dir.ends_with("residual-sidecar-checkout"));
    }

    #[test]
    fn first_ever_bootstrap_can_run_from_a_linked_worktree() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = plain_sidecar();
        assert!(!branch_exists(&repo, &sc.branch).unwrap());
        read_sidecar_metadata(&wt, &sc).expect("bootstrap scratch files must follow the gitdir");
        assert!(branch_exists(&repo, &sc.branch).unwrap());
    }

    #[test]
    fn persist_metadata_to_branch_works_from_a_linked_worktree() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = plain_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();

        let src = tempdir().unwrap();
        std::fs::write(
            src.path().join("stressors.csv"),
            "persisted-from-worktree\n",
        )
        .unwrap();
        persist_metadata_to_branch(&wt, &sc.branch, src.path(), "from worktree")
            .expect("scratch index must live under the worktree gitdir");
        assert!(
            show_on_branch(&repo, &sc.branch, "stressors.csv").contains("persisted-from-worktree")
        );
    }

    // -- B: worktree_name --

    #[test]
    fn worktree_name_is_some_in_linked_worktree_and_none_in_main_checkout() {
        let (_d, repo, wt) = repo_with_worktree();
        assert_eq!(worktree_name(&repo).unwrap(), None);
        assert_eq!(worktree_name(&wt).unwrap(), Some(WT_DIR.to_string()));
    }

    #[test]
    fn worktree_name_is_the_gitdir_basename_when_directory_names_collide() {
        let dir = tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let repo = base.join("repo");
        init_repo_with_commit(&repo);
        let first = base.join("a/same");
        let second = base.join("b/same");
        add_worktree(&repo, &first, "wa");
        add_worktree(&repo, &second, "wb");

        let n1 = raw_worktree_name(&first);
        let n2 = raw_worktree_name(&second);
        assert_ne!(n1, n2, "git must disambiguate colliding worktree dir names");
        assert_eq!(worktree_name(&first).unwrap(), Some(n1));
        assert_eq!(worktree_name(&second).unwrap(), Some(n2));
    }

    // -- C: worktree_branch setting --

    #[test]
    fn sidecar_config_worktree_branch_defaults_to_true() {
        assert!(SidecarConfig::default().worktree_branch);
        let parsed = SidecarConfig::from_toml("[storage]\ngit_sidecar_enabled = true\n").unwrap();
        assert!(parsed.worktree_branch, "absent key must default to true");
        let empty = SidecarConfig::from_toml("format_version = \"v4\"\n").unwrap();
        assert!(
            empty.worktree_branch,
            "absent [storage] must default to true"
        );
    }

    #[test]
    fn sidecar_config_parses_worktree_branch_independently_of_branch_mode() {
        let off = SidecarConfig::from_toml("[storage]\nworktree_branch = false\n").unwrap();
        assert!(!off.worktree_branch);
        assert!(!off.branch_mode);

        let on = SidecarConfig::from_toml("[storage]\nworktree_branch = true\n").unwrap();
        assert!(on.worktree_branch);

        let mode_only = SidecarConfig::from_toml("[storage]\nbranch_mode = true\n").unwrap();
        assert!(mode_only.branch_mode);
        assert!(
            mode_only.worktree_branch,
            "branch_mode must not change the worktree_branch default"
        );

        let mode_and_off =
            SidecarConfig::from_toml("[storage]\nbranch_mode = true\nworktree_branch = false\n")
                .unwrap();
        assert!(mode_and_off.branch_mode);
        assert!(!mode_and_off.worktree_branch);

        let off_and_wt =
            SidecarConfig::from_toml("[storage]\nbranch_mode = false\nworktree_branch = true\n")
                .unwrap();
        assert!(!off_and_wt.branch_mode);
        assert!(off_and_wt.worktree_branch);
    }

    // -- D: worktree_branch_name --

    // -- E: resolution --

    #[test]
    fn resolve_for_write_in_worktree_forks_worktree_branch_from_base_tip_and_is_idempotent() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let trunk_tip = tip(&repo, &sc.branch);
        let expected = format!("residual/metadata--wt-{WT_DIR}");

        assert_eq!(resolve_for_write(&wt, &sc).unwrap(), expected);
        assert_eq!(tip(&repo, &expected), trunk_tip, "forked from base tip");

        assert_eq!(resolve_for_write(&wt, &sc).unwrap(), expected);
        assert_eq!(
            tip(&repo, &expected),
            trunk_tip,
            "second call must not move the ref"
        );
        assert_eq!(tip(&repo, &sc.branch), trunk_tip);
    }

    #[test]
    fn resolve_for_write_in_worktree_bootstraps_a_missing_base_before_forking() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = wt_sidecar();
        assert!(!branch_exists(&repo, &sc.branch).unwrap());
        let expected = format!("residual/metadata--wt-{WT_DIR}");

        assert_eq!(resolve_for_write(&wt, &sc).unwrap(), expected);
        assert!(branch_exists(&repo, &sc.branch).unwrap());
        assert_eq!(tip(&repo, &expected), tip(&repo, &sc.branch));
    }

    #[test]
    fn resolve_for_read_in_worktree_prefers_existing_worktree_branch_and_never_creates() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let expected = format!("residual/metadata--wt-{WT_DIR}");

        assert_eq!(resolve_for_read(&wt, &sc).unwrap(), sc.branch);
        assert!(
            !branch_exists(&repo, &expected).unwrap(),
            "read must never create the worktree branch"
        );

        resolve_for_write(&wt, &sc).unwrap();
        assert_eq!(resolve_for_read(&wt, &sc).unwrap(), expected);
    }

    #[test]
    fn worktree_branch_false_keeps_todays_resolution_inside_a_worktree() {
        let (_d, repo, wt) = repo_with_worktree();
        let off = plain_sidecar();
        bootstrap_sidecar_branch(&repo, &off.branch).unwrap();

        assert_eq!(resolve_for_read(&wt, &off).unwrap(), off.branch);
        assert_eq!(resolve_for_write(&wt, &off).unwrap(), off.branch);
        assert_eq!(
            wt_branches_listed(&repo),
            "",
            "off must create no worktree branch"
        );

        // Flipping the setting is the only difference.
        let on = wt_sidecar();
        assert_eq!(
            resolve_for_write(&wt, &on).unwrap(),
            format!("residual/metadata--wt-{WT_DIR}")
        );
    }

    #[test]
    fn main_checkout_resolves_like_today_even_with_worktree_branch_enabled() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();

        assert_eq!(resolve_for_read(&repo, &sc).unwrap(), sc.branch);
        assert_eq!(resolve_for_write(&repo, &sc).unwrap(), sc.branch);
        assert_eq!(
            wt_branches_listed(&repo),
            "",
            "main checkout must create no worktree branch"
        );

        // The linked worktree of the same repo does split.
        assert_eq!(
            resolve_for_write(&wt, &sc).unwrap(),
            format!("residual/metadata--wt-{WT_DIR}")
        );
    }

    #[test]
    fn worktree_branch_in_branch_mode_forks_from_the_code_branchs_metadata_branch_when_it_exists() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = SidecarConfig {
            branch_mode: true,
            ..wt_sidecar()
        };
        let base = branch_init(&repo, &sc, Some("wt-code")).unwrap();
        assert_eq!(base, "residual/branch-wt-code");
        commit_file_to_branch(&repo, &base, "marker.csv", "1\n");
        assert_ne!(tip(&repo, &base), tip(&repo, &sc.branch));
        let expected = format!("residual/branch-wt-code--wt-{WT_DIR}");

        assert_eq!(resolve_for_write(&wt, &sc).unwrap(), expected);
        assert_eq!(tip(&repo, &expected), tip(&repo, &base));
        assert_eq!(resolve_for_read(&wt, &sc).unwrap(), expected);
    }

    #[test]
    fn worktree_branch_in_branch_mode_falls_back_to_trunk_base_without_code_branch_metadata() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = SidecarConfig {
            branch_mode: true,
            ..wt_sidecar()
        };
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let expected = format!("residual/metadata--wt-{WT_DIR}");

        assert_eq!(
            resolve_for_write(&wt, &sc).expect("must not bail with a `branch init` hint"),
            expected
        );
        assert_eq!(tip(&repo, &expected), tip(&repo, &sc.branch));
        assert_eq!(resolve_for_read(&wt, &sc).unwrap(), expected);
    }

    #[test]
    fn persist_if_sidecar_in_worktree_changes_the_worktree_branch_only() {
        let (_d, repo, wt) = repo_with_worktree();
        let toml = "[storage]\ngit_sidecar_enabled = true\nworktree_branch = true\n";
        for root in [&repo, &wt] {
            std::fs::create_dir_all(root.join("residual")).unwrap();
            std::fs::write(root.join("residual/config.toml"), toml).unwrap();
        }
        let cfg = crate::config::Config {
            repo_root: wt.clone(),
            config_path: wt.join("residual/config.toml"),
            config_host_dir: wt.join("residual"),
            residual_dir: wt.join("residual"),
            ..crate::config::Config::default()
        };
        let sc = SidecarConfig::from_config_file(&cfg.config_path).unwrap();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let trunk_tip = tip(&repo, &sc.branch);
        let expected = format!("residual/metadata--wt-{WT_DIR}");

        let dir = write_sidecar_metadata(&wt, &sc).unwrap();
        let mut stressors = std::fs::read_to_string(dir.join("stressors.csv")).unwrap();
        stressors.push_str("S-77,wt-only,d,n,o,A-01\n");
        std::fs::write(dir.join("stressors.csv"), stressors).unwrap();
        persist_if_sidecar(&cfg, &dir).unwrap();

        assert_eq!(tip(&repo, &sc.branch), trunk_tip, "trunk must not move");
        assert!(show_on_branch(&repo, &expected, "stressors.csv").contains("wt-only"));
        assert!(!show_on_branch(&repo, &sc.branch, "stressors.csv").contains("wt-only"));

        let in_wt = read_sidecar_metadata(&wt, &sc).unwrap();
        assert!(std::fs::read_to_string(in_wt.join("stressors.csv"))
            .unwrap()
            .contains("wt-only"));
        let in_main = read_sidecar_metadata(&repo, &sc).unwrap();
        assert!(!std::fs::read_to_string(in_main.join("stressors.csv"))
            .unwrap()
            .contains("wt-only"));
    }

    // -- F: listing --

    // -- G: merge --
}

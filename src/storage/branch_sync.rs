// @component: storage-branch-sync
//! Per-branch git-sidecar metadata: the branch naming pattern, `residual branch
//! init/edit/save/merge/merge-worktree`, and post-commit mirroring of working-branch
//! commits into the matching metadata branch. Plumbing and branch resolution live in
//! `git_sidecar`.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

use super::git_sidecar::{
    bootstrap_sidecar_branch, branch_exists, commit_tree, copy_dir_all, current_branch, git,
    git_capture, materialize_branch_tree, metadata_files, persist_metadata_to_branch, push_branch,
    resolve_for_write, resolve_named_for_read, resolve_named_for_write, rev_parse, update_ref,
    SidecarConfig,
};

/// Written by `residual branch edit` in the config-host directory. It records the
/// sidecar branch and every materialized metadata file that `branch save` must see.
/// The marker is deliberately local state, never sidecar metadata.
pub(super) const BRANCH_EDIT_MARKER: &str = ".residual-branch-edit";

fn write_branch_edit_marker(
    dest_residual_dir: &Path,
    branch: &str,
    files: &[PathBuf],
) -> Result<()> {
    let mut marker = format!("branch={branch}\n");
    for file in files {
        marker.push_str(
            file.to_str()
                .with_context(|| format!("non-utf8 metadata path {}", file.display()))?,
        );
        marker.push('\n');
    }
    std::fs::write(dest_residual_dir.join(BRANCH_EDIT_MARKER), marker).with_context(|| {
        format!(
            "write branch-edit marker in {}",
            dest_residual_dir.display()
        )
    })
}

fn validate_branch_edit_marker(dest_residual_dir: &Path, branch: &str) -> Result<()> {
    let marker_path = dest_residual_dir.join(BRANCH_EDIT_MARKER);
    let marker = std::fs::read_to_string(&marker_path).with_context(|| {
        format!(
            "residual branch save requires `residual branch edit` first; missing {}",
            marker_path.display()
        )
    })?;
    let mut lines = marker.lines();
    let recorded_branch = lines
        .next()
        .and_then(|line| line.strip_prefix("branch="))
        .context("invalid residual branch-edit marker; rerun `residual branch edit`")?;
    if recorded_branch != branch {
        bail!(
            "residual branch save is for '{branch}', but the materialized metadata came from '{recorded_branch}'; rerun `residual branch edit`"
        );
    }

    let mut found_file = false;
    for relative in lines.filter(|line| !line.is_empty()) {
        let path = Path::new(relative);
        if path.is_absolute()
            || path
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            bail!("invalid residual branch-edit marker path '{relative}'; rerun `residual branch edit`");
        }
        found_file = true;
        let full_path = dest_residual_dir.join(path);
        if !full_path.is_file() {
            bail!(
                "residual branch save refuses incomplete metadata: '{}' is missing; rerun `residual branch edit`",
                full_path.display()
            );
        }
    }
    if !found_file {
        bail!("invalid residual branch-edit marker has no metadata files; rerun `residual branch edit`");
    }
    Ok(())
}

fn split_branch_name(name: &str) -> (&str, &str) {
    match name.rfind('/') {
        Some(idx) => (&name[..idx], &name[idx..]),
        None => ("", name),
    }
}

/// Resolve a code branch name to its metadata branch name via `pattern`.
pub fn resolve_branch_name(pattern: &str, working_branch: &str) -> String {
    let (prefix, suffix) = split_branch_name(working_branch);
    pattern
        .replace("{prefix}", prefix)
        .replace("{suffix}", suffix)
}

/// Fork a metadata branch for `target_branch` (default: current branch) from the trunk's
/// tip. The only place a per-code-branch metadata branch gets created. Idempotent.
pub fn branch_init(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    target_branch: Option<&str>,
) -> Result<String> {
    if !branch_exists(repo_root, &sidecar.branch)? {
        bootstrap_sidecar_branch(repo_root, &sidecar.branch)?;
    }
    let working = match target_branch {
        Some(b) => b.to_string(),
        None => current_branch(repo_root)?,
    };
    let resolved = resolve_branch_name(&sidecar.branch_pattern, &working);
    if resolved == sidecar.branch || branch_exists(repo_root, &resolved)? {
        return Ok(resolved);
    }
    let trunk_sha = rev_parse(repo_root, &format!("refs/heads/{}", sidecar.branch))?;
    update_ref(repo_root, &resolved, &trunk_sha, "")?;
    Ok(resolved)
}

/// Materialize the current branch's metadata into `dest_residual_dir` for manual repair.
/// Strict: requires a resolved metadata branch (`residual branch init` first).
pub fn branch_edit(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    dest_residual_dir: &Path,
) -> Result<String> {
    let branch = resolve_for_write(repo_root, sidecar)?;
    let materialized = materialize_branch_tree(repo_root, &branch)?;
    std::fs::create_dir_all(dest_residual_dir)?;
    copy_dir_all(&materialized, dest_residual_dir)?;
    write_branch_edit_marker(dest_residual_dir, &branch, &metadata_files(&materialized)?)?;
    Ok(branch)
}

/// Save hand-edited metadata from `src_residual_dir` back to the resolved metadata branch.
pub fn branch_save(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    src_residual_dir: &Path,
    commit_msg: &str,
    push: bool,
) -> Result<String> {
    let branch = resolve_for_write(repo_root, sidecar)?;
    validate_branch_edit_marker(src_residual_dir, &branch)?;
    let message = if commit_msg.is_empty() {
        "general - sidecar: manual branch save"
    } else {
        commit_msg
    };
    persist_metadata_to_branch(repo_root, &branch, src_residual_dir, message)?;
    if push {
        push_branch(repo_root, &sidecar.remote, &branch)?;
    }
    std::fs::remove_file(src_residual_dir.join(BRANCH_EDIT_MARKER)).with_context(|| {
        format!(
            "remove branch-edit marker from {}",
            src_residual_dir.display()
        )
    })?;
    Ok(branch)
}

/// Merge `from`'s metadata branch into `to`'s metadata branch (both resolved from code
/// branch names), entirely via `git merge-tree --write-tree` — no checkout, so the
/// working tree is never at risk regardless of outcome. `from` must resolve to an
/// existing metadata branch (`residual branch init` first); `to` falls back to trunk
/// when unresolved, since merging back into the trunk code branch needs no dedicated
/// metadata branch of its own. On conflict, nothing is touched — resolve by checking
/// out the sidecar branch manually (e.g. in a throwaway worktree) and merging there.
pub fn branch_merge(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    from_working_branch: &str,
    to_working_branch: &str,
    commit_msg: Option<&str>,
    push: bool,
) -> Result<(String, String)> {
    let from_branch = resolve_named_for_write(repo_root, sidecar, from_working_branch)?;
    let to_branch = resolve_named_for_read(repo_root, sidecar, to_working_branch)?;
    merge_metadata_branches(
        repo_root,
        sidecar,
        &from_branch,
        &to_branch,
        commit_msg,
        push,
    )?;
    Ok((from_branch, to_branch))
}

/// Merge metadata branch `from_branch` into `to_branch` via `git merge-tree --write-tree`
/// and a two-parent commit; shared by `branch_merge` and `branch_merge_worktree`. On
/// conflict nothing is touched.
fn merge_metadata_branches(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    from_branch: &str,
    to_branch: &str,
    commit_msg: Option<&str>,
    push: bool,
) -> Result<()> {
    let from_sha = rev_parse(repo_root, &format!("refs/heads/{from_branch}"))?;
    let to_sha = rev_parse(repo_root, &format!("refs/heads/{to_branch}"))?;

    let merge_out = git(repo_root)
        .args(["merge-tree", "--write-tree", &to_sha, &from_sha])
        .output()
        .context("git merge-tree")?;
    let stdout = String::from_utf8_lossy(&merge_out.stdout).to_string();
    if !merge_out.status.success() {
        bail!(
            "merge {from_branch} into {to_branch} produced conflicts — nothing was changed; resolve manually (e.g. in a throwaway worktree on '{to_branch}') and re-run:\n{stdout}"
        );
    }
    let merged_tree = stdout
        .lines()
        .next()
        .context("empty git merge-tree output")?
        .trim()
        .to_string();

    let message = commit_msg
        .map(|m| m.to_string())
        .unwrap_or_else(|| format!("general - sidecar: merge {from_branch} into {to_branch}"));
    let new_commit = commit_tree(repo_root, &merged_tree, &[&to_sha, &from_sha], &message)?;
    update_ref(repo_root, to_branch, &new_commit, &to_sha)?;

    if push {
        push_branch(repo_root, &sidecar.remote, to_branch)?;
    }
    Ok(())
}

/// `<base>--wt-<worktree>`: the per-worktree metadata branch forked from `base`.
pub fn worktree_branch_name(base: &str, worktree: &str) -> String {
    format!("{base}{WORKTREE_BRANCH_INFIX}{worktree}")
}

/// Separator between a base metadata branch and the worktree name.
const WORKTREE_BRANCH_INFIX: &str = "--wt-";

/// One per-worktree metadata branch (`<base>--wt-<worktree>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeBranch {
    pub branch: String,
    pub base: String,
    pub worktree: String,
    /// The branch tip is an ancestor of the base tip (nothing left to merge).
    pub merged: bool,
}

/// All local `*--wt-*` metadata branches, sorted by branch name.
pub fn worktree_branches(
    repo_root: &Path,
    _sidecar: &SidecarConfig,
) -> Result<Vec<WorktreeBranch>> {
    let listing = git_capture(
        repo_root,
        &["for-each-ref", "--format=%(refname)", "refs/heads/"],
        None,
    )?;
    let mut found = Vec::new();
    for refname in listing.lines() {
        let Some(branch) = refname.strip_prefix("refs/heads/") else {
            continue;
        };
        let Some((base, worktree)) = branch.rsplit_once(WORKTREE_BRANCH_INFIX) else {
            continue;
        };
        if base.is_empty() || worktree.is_empty() {
            continue;
        }
        let merged = branch_exists(repo_root, base)? && is_ancestor(repo_root, branch, base)?;
        found.push(WorktreeBranch {
            branch: branch.to_string(),
            base: base.to_string(),
            worktree: worktree.to_string(),
            merged,
        });
    }
    found.sort_by(|a, b| a.branch.cmp(&b.branch));
    Ok(found)
}

/// Whether the tip of `branch` is an ancestor of (or equal to) the tip of `of`.
fn is_ancestor(repo_root: &Path, branch: &str, of: &str) -> Result<bool> {
    let out = git(repo_root)
        .args([
            "merge-base",
            "--is-ancestor",
            &format!("refs/heads/{branch}"),
            &format!("refs/heads/{of}"),
        ])
        .output()
        .context("git merge-base --is-ancestor")?;
    Ok(out.status.success())
}

/// Merge `<base>--wt-<worktree>` into its base via `merge-tree` plumbing. Returns
/// `(from_branch, to_branch)`. Errors when no such worktree branch exists, or when several
/// bases carry one for the same worktree name.
pub fn branch_merge_worktree(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    worktree: &str,
    commit_msg: Option<&str>,
    push: bool,
) -> Result<(String, String)> {
    let mut matches: Vec<WorktreeBranch> = worktree_branches(repo_root, sidecar)?
        .into_iter()
        .filter(|b| b.worktree == worktree)
        .collect();
    let found = match matches.len() {
        0 => bail!("no worktree metadata branch for worktree '{worktree}' (expected `<base>--wt-{worktree}`)"),
        1 => matches.remove(0),
        _ => bail!(
            "worktree '{worktree}' has several metadata branches ({}); merge manually",
            matches
                .iter()
                .map(|b| b.branch.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    if !branch_exists(repo_root, &found.base)? {
        bail!(
            "base metadata branch '{}' for worktree '{worktree}' does not exist",
            found.base
        );
    }
    merge_metadata_branches(
        repo_root,
        sidecar,
        &found.branch,
        &found.base,
        commit_msg,
        push,
    )?;
    Ok((found.branch, found.base))
}

/// Mirror the latest commit into the current branch's resolved metadata branch, used by
/// the post-commit hook. Silent no-op (`Ok(None)`) whenever there's nothing to sync:
/// sidecar disabled, no hand-edit materialized via `branch_edit` in `config_host_dir`, or
/// no metadata branch resolved for the current code branch (never creates one — that's
/// `residual branch init`'s job alone).
pub fn branch_sync_commit(
    repo_root: &Path,
    sidecar: &SidecarConfig,
    config_host_dir: &Path,
) -> Result<Option<String>> {
    if !sidecar.enabled {
        return Ok(None);
    }
    if !config_host_dir.join("stressors.csv").is_file() {
        return Ok(None);
    }
    let branch = match resolve_for_write(repo_root, sidecar) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };

    let subject = git_capture(repo_root, &["log", "-1", "--pretty=%s"], None)?;
    let short = git_capture(repo_root, &["rev-parse", "--short", "HEAD"], None)?;
    let message = format!("{subject} ({short})");

    persist_metadata_to_branch(repo_root, &branch, config_host_dir, &message)?;
    Ok(Some(branch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::git_sidecar::testutil::*;
    use crate::storage::git_sidecar::*;
    use tempfile::tempdir;

    #[test]
    fn resolve_branch_name_splits_on_last_slash_keeping_leading_slash_on_suffix() {
        let resolved =
            resolve_branch_name("residual/branch-{prefix}{suffix}", "super-cool-feature/poc");
        assert_eq!(resolved, "residual/branch-super-cool-feature/poc");
    }

    #[test]
    fn resolve_branch_name_with_no_slash_puts_whole_name_in_suffix() {
        let resolved = resolve_branch_name("meta/{prefix}{suffix}", "main");
        assert_eq!(resolved, "meta/main");
    }

    #[test]
    fn branch_init_forks_from_trunk_tip_and_is_idempotent() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        let first = branch_init(&repo, &sidecar, None).unwrap();
        assert_eq!(first, "residual/branch-feature/x");

        // Forked from trunk tip: the trunk's bootstrap content is already present.
        let trunk_tip = rev_parse(&repo, &format!("refs/heads/{}", sidecar.branch)).unwrap();
        let forked_tip = rev_parse(&repo, &format!("refs/heads/{first}")).unwrap();
        assert_eq!(trunk_tip, forked_tip);

        let second = branch_init(&repo, &sidecar, None).unwrap();
        assert_eq!(second, first, "branch_init must be idempotent");

        // Never touches the primary checkout.
        assert_eq!(current_branch(&repo).unwrap(), "feature/x");
    }

    #[test]
    fn branch_edit_then_save_round_trips_and_never_writes_config_toml_to_sidecar() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        branch_init(&repo, &sidecar, None).unwrap();

        let dest = repo.join("residual");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("config.toml"), "format_version = \"v4\"\n").unwrap();
        branch_edit(&repo, &sidecar, &dest).unwrap();
        assert!(
            dest.join("config.toml").is_file(),
            "branch_edit must not clobber an existing config.toml pointer"
        );

        std::fs::write(
            dest.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\nS-01,x,d,n,o,A-01\n",
        )
        .unwrap();
        branch_save(&repo, &sidecar, &dest, "feature edit", false).unwrap();

        assert!(
            !dest.join(BRANCH_EDIT_MARKER).exists(),
            "a successful save consumes the edit marker so another save requires a fresh edit"
        );

        let materialized = materialize_branch_tree(&repo, "residual/branch-feature/x").unwrap();
        let saved = std::fs::read_to_string(materialized.join("stressors.csv")).unwrap();
        assert!(saved.contains("S-01"));
        assert!(
            !materialized.join("config.toml").exists(),
            "config.toml must never land on the sidecar branch"
        );

        // No checkout ever happened.
        assert_eq!(current_branch(&repo).unwrap(), "feature/x");
        assert!(
            repo.join("f").exists(),
            "primary working tree must be untouched"
        );
    }

    #[test]
    fn branch_save_requires_branch_edit_and_complete_metadata() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        let branch = branch_init(&repo, &sidecar, None).unwrap();
        let before = rev_parse(&repo, &format!("refs/heads/{branch}")).unwrap();
        let dest = repo.join("residual");
        std::fs::create_dir_all(&dest).unwrap();

        let missing_edit = branch_save(&repo, &sidecar, &dest, "save", false).unwrap_err();
        assert!(missing_edit.to_string().contains("branch edit"));
        assert_eq!(
            rev_parse(&repo, &format!("refs/heads/{branch}")).unwrap(),
            before,
            "save without edit must not move the metadata branch"
        );

        branch_edit(&repo, &sidecar, &dest).unwrap();
        std::fs::remove_file(dest.join("stressors.csv")).unwrap();
        let incomplete = branch_save(&repo, &sidecar, &dest, "save", false).unwrap_err();
        assert!(incomplete.to_string().contains("incomplete metadata"));
        assert_eq!(
            rev_parse(&repo, &format!("refs/heads/{branch}")).unwrap(),
            before,
            "save with a missing materialized file must not move the metadata branch"
        );
    }

    #[test]
    fn branch_sync_commit_is_noop_without_a_hand_edit_marker() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");

        let sidecar = SidecarConfig {
            enabled: true,
            ..SidecarConfig::default()
        };
        let result = branch_sync_commit(&repo, &sidecar, &repo.join("residual")).unwrap();
        assert_eq!(
            result, None,
            "sync-commit must no-op without a materialized hand-edit"
        );
    }

    #[test]
    fn branch_sync_commit_tags_message_with_subject_and_short_hash() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        branch_init(&repo, &sidecar, None).unwrap();

        let dest = repo.join("residual");
        std::fs::create_dir_all(&dest).unwrap();
        branch_edit(&repo, &sidecar, &dest).unwrap();
        std::fs::write(
            dest.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\nS-02,y,d,n,o,A-01\n",
        )
        .unwrap();
        std::fs::write(repo.join("g"), "y").unwrap();
        commit_all(&repo, "add stressor by hand");

        let branch = branch_sync_commit(&repo, &sidecar, &dest).unwrap().unwrap();
        assert_eq!(branch, "residual/branch-feature/x");

        let log = git_capture(&repo, &["log", "-1", "--pretty=%s", &branch], None).unwrap();
        assert!(
            log.contains("add stressor by hand"),
            "sync commit message must include the working-branch commit title, got: {log}"
        );
    }

    #[test]
    fn branch_merge_folds_from_branch_into_to_branch_without_touching_working_tree() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        let feature_branch = branch_init(&repo, &sidecar, None).unwrap();

        let dest = repo.join("residual");
        std::fs::create_dir_all(&dest).unwrap();
        branch_edit(&repo, &sidecar, &dest).unwrap();
        std::fs::write(
            dest.join("stressors.csv"),
            "id,shortname,description,naive_change,outcomes,attractor_id\nS-01,x,d,n,o,A-01\n",
        )
        .unwrap();
        branch_save(&repo, &sidecar, &dest, "feature edit", false).unwrap();

        let (from, to) = branch_merge(&repo, &sidecar, "feature/x", "main", None, false).unwrap();
        assert_eq!(from, feature_branch);
        assert_eq!(to, sidecar.branch);

        let current = current_branch(&repo).unwrap();
        assert_eq!(
            current, "feature/x",
            "merge must never touch the primary checkout"
        );
        assert!(
            repo.join("f").exists(),
            "primary working tree must be untouched"
        );

        let merged = std::fs::read_to_string(
            materialize_branch_tree(&repo, &sidecar.branch)
                .unwrap()
                .join("stressors.csv"),
        )
        .unwrap();
        assert!(
            merged.contains("S-01"),
            "merge must fold the feature branch's metadata into trunk"
        );
    }

    #[test]
    fn branch_merge_conflict_leaves_both_branches_untouched() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        std::fs::write(repo.join("f"), "x").unwrap();
        commit_all(&repo, "init");
        checkout_new_branch(&repo, "feature/x");

        let sidecar = branch_mode_sidecar();
        branch_init(&repo, &sidecar, None).unwrap();
        let dest = repo.join("residual");
        std::fs::create_dir_all(&dest).unwrap();
        branch_edit(&repo, &sidecar, &dest).unwrap();
        std::fs::write(dest.join("stressors.csv"), "conflicting content a\n").unwrap();
        branch_save(&repo, &sidecar, &dest, "feature edit", false).unwrap();

        // Diverge trunk itself so the merge actually conflicts.
        let trunk_dest = repo.join("residual-trunk-edit");
        std::fs::create_dir_all(&trunk_dest).unwrap();
        let trunk_materialized = materialize_branch_tree(&repo, &sidecar.branch).unwrap();
        copy_dir_all(&trunk_materialized, &trunk_dest).unwrap();
        std::fs::write(trunk_dest.join("stressors.csv"), "conflicting content b\n").unwrap();
        persist_metadata_to_branch(&repo, &sidecar.branch, &trunk_dest, "trunk edit").unwrap();

        let trunk_before = rev_parse(&repo, &format!("refs/heads/{}", sidecar.branch)).unwrap();
        let feature_before = rev_parse(&repo, "refs/heads/residual/branch-feature/x").unwrap();

        let err = branch_merge(&repo, &sidecar, "feature/x", "main", None, false).unwrap_err();
        assert!(err.to_string().contains("conflict"));

        let trunk_after = rev_parse(&repo, &format!("refs/heads/{}", sidecar.branch)).unwrap();
        let feature_after = rev_parse(&repo, "refs/heads/residual/branch-feature/x").unwrap();
        assert_eq!(
            trunk_before, trunk_after,
            "conflict must not move the trunk ref"
        );
        assert_eq!(
            feature_before, feature_after,
            "conflict must not move the feature ref"
        );
        assert_eq!(current_branch(&repo).unwrap(), "feature/x");
    }

    #[test]
    fn worktree_branch_name_appends_wt_suffix_to_base() {
        assert_eq!(
            worktree_branch_name("residual/metadata", "feature-x"),
            "residual/metadata--wt-feature-x"
        );
        assert_eq!(
            worktree_branch_name("residual/branch-feature/x", "wt1"),
            "residual/branch-feature/x--wt-wt1"
        );
    }

    #[test]
    fn worktree_branches_lists_wt_refs_with_base_worktree_and_merged_sorted_by_branch() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        init_repo_with_commit(&repo);
        let sc = SidecarConfig {
            branch_mode: true,
            ..wt_sidecar()
        };
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let x_base = branch_init(&repo, &sc, Some("x")).unwrap();
        assert_eq!(x_base, "residual/branch-x");
        let trunk_tip = tip(&repo, &sc.branch);

        update_ref(&repo, "residual/metadata--wt-b", &trunk_tip, "").unwrap();
        commit_file_to_branch(&repo, "residual/metadata--wt-b", "b.csv", "1\n");
        update_ref(&repo, "residual/branch-x--wt-a", &tip(&repo, &x_base), "").unwrap();
        update_ref(&repo, "residual/other", &trunk_tip, "").unwrap();

        let got = worktree_branches(&repo, &sc).unwrap();
        assert_eq!(
            got,
            vec![
                WorktreeBranch {
                    branch: "residual/branch-x--wt-a".into(),
                    base: "residual/branch-x".into(),
                    worktree: "a".into(),
                    merged: true,
                },
                WorktreeBranch {
                    branch: "residual/metadata--wt-b".into(),
                    base: "residual/metadata".into(),
                    worktree: "b".into(),
                    merged: false,
                },
            ]
        );
    }

    #[test]
    fn worktree_branches_is_empty_when_no_worktree_branch_exists() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        init_repo_with_commit(&repo);
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        assert_eq!(worktree_branches(&repo, &sc).unwrap(), vec![]);
    }

    #[test]
    fn branch_merge_worktree_folds_worktree_branch_into_base_from_the_main_checkout() {
        let (_d, repo, wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let wb = format!("residual/metadata--wt-{WT_DIR}");
        update_ref(&repo, &wb, &tip(&repo, &sc.branch), "").unwrap();
        commit_file_to_branch(&repo, &wb, "wt-only.csv", "1\n");
        assert!(!worktree_branches(&repo, &sc).unwrap()[0].merged);

        let (from, to) =
            branch_merge_worktree(&repo, &sc, WT_DIR, Some("fold wt in"), false).unwrap();
        assert_eq!(from, wb);
        assert_eq!(to, sc.branch);
        assert_eq!(show_on_branch(&repo, &sc.branch, "wt-only.csv"), "1");
        assert_eq!(
            git_ok(&repo, &["log", "-1", "--pretty=%s", &sc.branch]),
            "fold wt in"
        );

        let listed = worktree_branches(&repo, &sc).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(
            listed[0].merged,
            "after merge the worktree branch is merged"
        );

        assert_eq!(current_branch(&repo).unwrap(), "main");
        assert_eq!(current_branch(&wt).unwrap(), "wt-code");
    }

    #[test]
    fn branch_merge_worktree_merges_into_the_branch_mode_base() {
        let (_d, repo, _wt) = repo_with_worktree();
        let sc = SidecarConfig {
            branch_mode: true,
            ..wt_sidecar()
        };
        let base = branch_init(&repo, &sc, Some("wt-code")).unwrap();
        let trunk_tip = tip(&repo, &sc.branch);
        let wb = format!("{base}--wt-{WT_DIR}");
        update_ref(&repo, &wb, &tip(&repo, &base), "").unwrap();
        commit_file_to_branch(&repo, &wb, "wt-only.csv", "1\n");

        let (from, to) = branch_merge_worktree(&repo, &sc, WT_DIR, None, false).unwrap();
        assert_eq!(from, wb);
        assert_eq!(to, base);
        assert_eq!(show_on_branch(&repo, &base, "wt-only.csv"), "1");
        assert_eq!(tip(&repo, &sc.branch), trunk_tip, "trunk must not move");
    }

    #[test]
    fn branch_merge_worktree_errors_naming_a_missing_worktree_branch() {
        let (_d, repo, _wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let err = branch_merge_worktree(&repo, &sc, "no-such-wt", None, false).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("no-such-wt"),
            "error must name the worktree, got: {msg}"
        );
        assert!(
            !msg.contains("unimplemented"),
            "error must be a real missing-branch error, got: {msg}"
        );
    }

    #[test]
    fn branch_merge_worktree_conflict_leaves_both_branches_untouched() {
        let (_d, repo, _wt) = repo_with_worktree();
        let sc = wt_sidecar();
        bootstrap_sidecar_branch(&repo, &sc.branch).unwrap();
        let wb = format!("residual/metadata--wt-{WT_DIR}");
        update_ref(&repo, &wb, &tip(&repo, &sc.branch), "").unwrap();
        commit_file_to_branch(&repo, &sc.branch, "clash.csv", "trunk\n");
        commit_file_to_branch(&repo, &wb, "clash.csv", "worktree\n");
        let (trunk_before, wb_before) = (tip(&repo, &sc.branch), tip(&repo, &wb));

        let err = branch_merge_worktree(&repo, &sc, WT_DIR, None, false).unwrap_err();
        assert!(err.to_string().contains("conflict"), "got: {err}");
        assert_eq!(tip(&repo, &sc.branch), trunk_before);
        assert_eq!(tip(&repo, &wb), wb_before);
    }
}

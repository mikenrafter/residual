// @component: verification-git-hook
//! Git hook install — pre-commit runs verification; commit-msg validates vocabulary;
//! post-commit mirrors branch-mode metadata edits into the resolved sidecar branch.
//!
//! Hooks are installed as marked blocks so residual can coexist with other tools that
//! also hook the same file (e.g. Entire CLI's post-commit checkpoint condenser):
//! foreign content is preserved and residual's block appended after it; a prior
//! residual-owned block (same marker) is replaced in place on reinstall.

use anyhow::{Context, Result};

pub fn install() -> Result<()> {
    install_with_policy(true)
}
pub fn install_with_policy(block_default: bool) -> Result<()> {
    let git_hooks_dir = find_git_hooks_dir()?;
    crate::storage::probe_git::install_hook(&git_hooks_dir, block_default)?;

    let pre_commit_body = r#"# residual pre-commit hook — validates residual/ data before commit
#
# Hard block: residual metadata must live on the git-sidecar branch, never on the
# working branch — except residual/config.toml, the in-repo pointer file. This check
# has no override flag by design.
WRITE_AUTH=$(git diff --cached --name-only | grep '^residual/\.residual-write-authorized$')
if [ -n "$WRITE_AUTH" ]; then
  echo "residual: refusing commit — the local write-authorization marker must remain unstaged:" >&2
  echo "$WRITE_AUTH" | sed 's/^/  /' >&2
  echo "Unstage it with: git restore --staged residual/.residual-write-authorized" >&2
  exit 1
fi

LEAKED=$(git diff --cached --name-only | grep '^residual/' | grep -v '^residual/config\.toml$')
if [ -n "$LEAKED" ]; then
  echo "residual: refusing commit — residual metadata staged on the working branch (belongs on the git-sidecar branch):" >&2
  echo "$LEAKED" | sed 's/^/  /' >&2
  echo "Unstage with: git restore --staged <path>" >&2
  exit 1
fi

if residual probe branch-check >/dev/null 2>&1; then
  exit 0
fi

STAGED=$(git diff --cached --name-only | grep '^residual/')

if [ -z "$STAGED" ]; then
  STRICT=$(residual config 2>/dev/null | grep 'strict' | awk '{print $3}')
  [ "$STRICT" = "false" ] && exit 0
fi

residual verify all || exit 1
residual verify walk-reminder --staged || exit 1
"#;

    let commit_msg_body = r#"# residual commit-msg hook — lexicon/component vocabulary (warn by default)
if residual probe branch-check >/dev/null 2>&1; then
  exit 0
fi
residual verify commit-msg "$1" --staged || exit 1
"#;

    let post_commit_body = r#"# residual post-commit hook — mirrors hand-edited metadata (via `residual branch edit`)
# into the resolved metadata branch, tagging the commit with this commit's title+hash.
# Silent no-op when there's nothing to sync (most branches never touch residual data).
residual branch sync-commit >/dev/null 2>&1 || true
"#;

    let pre_commit = git_hooks_dir.join("pre-commit");
    let commit_msg = git_hooks_dir.join("commit-msg");
    let post_commit = git_hooks_dir.join("post-commit");

    write_hook(&pre_commit, "pre-commit", pre_commit_body)?;
    write_hook(&commit_msg, "commit-msg", commit_msg_body)?;
    write_hook(&post_commit, "post-commit", post_commit_body)?;

    println!("Installed pre-commit hook to {}", pre_commit.display());
    println!("Installed commit-msg hook to {} (warn by default; set commit_msg_enforce = true in residual/config.toml to block)", commit_msg.display());
    println!("Installed post-commit hook to {}", post_commit.display());
    Ok(())
}

/// Resolve the hooks directory through git itself (`rev-parse --git-path hooks`), which
/// honors `core.hooksPath`, linked worktrees (where `.git` is a file) and the common git
/// dir. Nothing is created outside the repository's git dir: a hooks dir that is missing
/// and not under the git dir (e.g. a stale `core.hooksPath` after a repo rename) is an error.
fn find_git_hooks_dir() -> Result<std::path::PathBuf> {
    let cwd = std::env::current_dir().context("failed to get current directory")?;
    hooks_dir_for(&cwd)
}

/// Hooks directory for the repository containing `start` (shared hooks dir in a linked worktree).
fn hooks_dir_for(start: &std::path::Path) -> Result<std::path::PathBuf> {
    let hooks = git_path(start, &["rev-parse", "--git-path", "hooks"])
        .context("could not resolve .git/hooks directory (not a git repository?)")?;
    if hooks.is_dir() {
        return Ok(hooks);
    }
    let common = git_path(start, &["rev-parse", "--git-common-dir"])?;
    if hooks.starts_with(&common) {
        std::fs::create_dir_all(&hooks)
            .with_context(|| format!("failed to create {}", hooks.display()))?;
        return Ok(hooks);
    }
    anyhow::bail!(
        "hooks directory {} does not exist and is outside the git dir {} — check core.hooksPath \
         (stale after a repo rename?)",
        hooks.display(),
        common.display()
    )
}

/// Run a git path query in `cwd` and return the result as an absolute path.
fn git_path(cwd: &std::path::Path, args: &[&str]) -> Result<std::path::PathBuf> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .context("failed to run git")?;
    if !out.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(cwd.join(raw))
}

fn marker_begin(name: &str) -> String {
    format!("# >>> residual:{name} >>>")
}

fn marker_end(name: &str) -> String {
    format!("# <<< residual:{name} <<<")
}

/// Merge `body` into `existing` hook content under a marked block for `name`: replaces
/// a prior residual block in place (reinstall), or appends after foreign content
/// (first install alongside another tool's hook), or writes a fresh file with shebang.
fn merge_hook_content(existing: Option<String>, name: &str, body: &str) -> String {
    let begin = marker_begin(name);
    let end = marker_end(name);
    let block = format!("{begin}\n{body}{end}\n");

    match existing {
        None => format!("#!/bin/sh\n{block}"),
        Some(mut content) => match (content.find(&begin), content.find(&end)) {
            (Some(b), Some(e)) => {
                let e_end = e + end.len();
                content.replace_range(b..e_end, block.trim_end());
                content
            }
            _ => {
                if !content.ends_with('\n') {
                    content.push('\n');
                }
                content.push_str(&block);
                content
            }
        },
    }
}

fn write_hook(path: &std::path::Path, name: &str, body: &str) -> Result<()> {
    let existing = std::fs::read_to_string(path).ok();
    let mut content = merge_hook_content(existing, name, body);
    // Portable shebang for nix sandboxes (no /usr/bin/env → bash).
    content = match content.find('\n') {
        Some(i) if content[..i].contains("/usr/bin/env") || content[..i].starts_with("#!") => {
            format!("#!/bin/sh\n{}", &content[i + 1..])
        }
        _ if !content.starts_with("#!") => format!("#!/bin/sh\n{content}"),
        _ => content,
    };
    std::fs::write(path, content)
        .with_context(|| format!("failed to write hook to {}", path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms)
            .with_context(|| format!("failed to set permissions on {}", path.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::tempdir;

    fn init_git_repo(path: &std::path::Path) {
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

    fn run_hook(repo: &std::path::Path, name: &str) -> std::process::Output {
        Command::new(repo.join(".git/hooks").join(name))
            .current_dir(repo)
            .output()
            .unwrap_or_else(|e| panic!("run {name} hook: {e}"))
    }

    /// Serialize CWD-mutating installs — other tests also call `set_current_dir`,
    /// and restoring a deleted temp cwd races under `--test-threads > 1`.
    static INSTALL_CWD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn install_in(repo: &std::path::Path) {
        let _guard = INSTALL_CWD_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = std::env::current_dir().unwrap();
        std::env::set_current_dir(repo).unwrap();
        let installed = install();
        let _ = std::env::set_current_dir(&prev);
        installed.unwrap();
    }

    /// Hooks resolve via git itself (`rev-parse --git-path hooks`): a worktree's `.git`
    /// is a file, and the walk-up must never land in an unrelated ancestor's `.git/hooks`.
    #[test]
    fn install_in_worktree_writes_hooks_to_resolved_git_path() {
        let dir = tempdir().unwrap();
        let main = dir.path().join("main");
        std::fs::create_dir_all(&main).unwrap();
        init_git_repo(&main);
        std::fs::write(main.join("f"), "x").unwrap();
        for args in [vec!["add", "f"], vec!["commit", "-q", "-m", "init"]] {
            assert!(Command::new("git")
                .args(&args)
                .current_dir(&main)
                .status()
                .unwrap()
                .success());
        }
        let wt = dir.path().join("wt");
        assert!(Command::new("git")
            .args([
                "worktree",
                "add",
                "-q",
                wt.to_str().unwrap(),
                "-b",
                "wt-branch"
            ])
            .current_dir(&main)
            .status()
            .unwrap()
            .success());

        install_in(&wt);

        assert!(
            main.join(".git/hooks/pre-commit").is_file(),
            "worktrees share the common git dir's hooks"
        );
    }

    /// A stale absolute `core.hooksPath` (e.g. repo renamed) must fail loudly rather than
    /// materialize a directory outside the repo's git dir.
    #[test]
    fn install_refuses_to_create_stale_hooks_path_outside_git_dir() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        init_git_repo(&repo);
        let stale = dir.path().join("old-name/.git/hooks");
        assert!(Command::new("git")
            .args(["config", "core.hooksPath", stale.to_str().unwrap()])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());

        let _guard = INSTALL_CWD_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = std::env::current_dir().unwrap();
        std::env::set_current_dir(&repo).unwrap();
        let installed = install();
        let _ = std::env::set_current_dir(&prev);

        assert!(installed.is_err(), "stale hooksPath must be an error");
        assert!(
            !dir.path().join("old-name").exists(),
            "must not create directories outside the git dir"
        );
    }

    /// Outside a git repo there is no hooks dir to resolve.
    #[test]
    fn install_outside_git_repo_errors_without_creating_anything() {
        let dir = tempdir().unwrap();
        let _guard = INSTALL_CWD_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = std::env::current_dir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        let installed = install();
        let _ = std::env::set_current_dir(&prev);
        assert!(installed.is_err());
        assert!(!dir.path().join(".git").exists());
    }

    /// Contract for nix/sandbox: installed hooks must not rely on `env bash`.
    /// Prefer `#!/bin/sh` (or an explicit interpreter path available in the test env).
    #[test]
    fn installed_pre_commit_shebang_is_portable_sh() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);
        install_in(&repo);

        let script = std::fs::read_to_string(repo.join(".git/hooks/pre-commit")).unwrap();
        let first = script.lines().next().unwrap_or("");
        assert!(
            first == "#!/bin/sh" || first == "#!/bin/bash",
            "pre-commit shebang must be portable (/bin/sh or /bin/bash), not env bash; got: {first:?}\n\
             (nix sandbox often lacks /usr/bin/env → bash, causing No such file or directory)"
        );
        assert!(
            !first.contains("/usr/bin/env"),
            "pre-commit must not use #!/usr/bin/env … (missing in nix sandbox); got: {first}"
        );
    }

    #[test]
    fn pre_commit_blocks_staged_residual_csv_with_no_bypass_flag() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(repo.join("residual/stressors.csv"), "id\nS-01\n").unwrap();

        install_in(&repo);

        Command::new("git")
            .args(["add", "residual/stressors.csv"])
            .current_dir(&repo)
            .output()
            .unwrap();

        let out = run_hook(&repo, "pre-commit");
        assert!(
            !out.status.success(),
            "pre-commit must refuse a staged residual/*.csv file"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("residual/stressors.csv"),
            "refusal must name the leaked path, got: {stderr}"
        );
        let script = std::fs::read_to_string(repo.join(".git/hooks/pre-commit")).unwrap();
        assert!(
            !script.contains("--force"),
            "the leak check must not offer a --force bypass"
        );
    }

    #[test]
    fn pre_commit_blocks_staged_write_authorization_marker_with_unstage_instruction() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/.residual-write-authorized"),
            "expires_at=2099-01-01T00:00:00Z\n",
        )
        .unwrap();
        install_in(&repo);

        Command::new("git")
            .args(["add", "residual/.residual-write-authorized"])
            .current_dir(&repo)
            .output()
            .unwrap();

        let out = run_hook(&repo, "pre-commit");
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("write-authorization marker"));
        assert!(stderr.contains("git restore --staged residual/.residual-write-authorized"));
    }

    #[test]
    fn pre_commit_allows_residual_config_toml_alone() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);
        std::fs::create_dir_all(repo.join("residual")).unwrap();
        std::fs::write(
            repo.join("residual/config.toml"),
            "format_version = \"v4\"\n",
        )
        .unwrap();

        install_in(&repo);

        Command::new("git")
            .args(["add", "residual/config.toml"])
            .current_dir(&repo)
            .output()
            .unwrap();

        let out = run_hook(&repo, "pre-commit");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("refusing commit"),
            "residual/config.toml alone must not trip the leak block, stderr: {stderr}"
        );
    }

    #[test]
    fn install_writes_post_commit_hook() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);

        install_in(&repo);

        let content = std::fs::read_to_string(repo.join(".git/hooks/post-commit")).unwrap();
        assert!(content.contains("residual branch sync-commit"));
    }

    #[test]
    fn install_preserves_foreign_post_commit_hook_content() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);

        let hooks_dir = repo.join(".git/hooks");
        let foreign = "#!/bin/sh\n# Entire CLI hooks\nif command -v entire >/dev/null 2>&1; then entire hooks git post-commit 2>/dev/null || true; else :; fi\n";
        std::fs::write(hooks_dir.join("post-commit"), foreign).unwrap();

        install_in(&repo);

        let content = std::fs::read_to_string(hooks_dir.join("post-commit")).unwrap();
        assert!(
            content.contains("entire hooks git post-commit"),
            "install must preserve a foreign tool's existing post-commit hook, got:\n{content}"
        );
        assert!(
            content.contains("residual branch sync-commit"),
            "install must still append residual's own sync-commit call, got:\n{content}"
        );
    }

    #[test]
    fn reinstall_replaces_residual_block_in_place_without_duplicating() {
        let dir = tempdir().unwrap();
        let repo = dir.path().to_path_buf();
        init_git_repo(&repo);

        let hooks_dir = repo.join(".git/hooks");
        let foreign =
            "#!/bin/sh\n# Entire CLI hooks\nentire hooks git post-commit 2>/dev/null || true\n";
        std::fs::write(hooks_dir.join("post-commit"), foreign).unwrap();

        install_in(&repo);
        install_in(&repo);

        let content = std::fs::read_to_string(hooks_dir.join("post-commit")).unwrap();
        assert_eq!(
            content.matches("residual branch sync-commit").count(),
            1,
            "reinstall must replace residual's block in place, not duplicate it, got:\n{content}"
        );
        assert_eq!(
            content.matches("entire hooks git post-commit").count(),
            1,
            "reinstall must not disturb the foreign tool's content, got:\n{content}"
        );
    }

    // S-76 worktree-metadata-split
    fn repo_with_linked_worktree() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        use crate::storage::git_sidecar::testutil::{add_worktree, init_repo_with_commit};
        let dir = tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let repo = base.join("repo");
        init_repo_with_commit(&repo);
        let wt = base.join("wt");
        add_worktree(&repo, &wt, "wt-code");
        (dir, repo, wt)
    }

    #[test]
    fn hooks_dir_for_linked_worktree_is_the_shared_common_hooks_dir() {
        let (_d, repo, wt) = repo_with_linked_worktree();
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();

        assert_eq!(
            hooks_dir_for(&repo).unwrap().canonicalize().unwrap(),
            repo.join(".git/hooks")
        );
        assert_eq!(
            hooks_dir_for(&wt).unwrap().canonicalize().unwrap(),
            repo.join(".git/hooks"),
            "a linked worktree shares the main repo's hooks dir"
        );
    }

    #[test]
    fn install_from_linked_worktree_writes_hooks_to_the_shared_hooks_dir() {
        let (_d, repo, wt) = repo_with_linked_worktree();
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();

        install_in(&wt);

        for name in ["pre-commit", "commit-msg", "post-commit"] {
            assert!(
                repo.join(".git/hooks").join(name).is_file(),
                "{name} must be installed in <main>/.git/hooks"
            );
        }
    }
}

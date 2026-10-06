#![allow(clippy::unwrap_used)] // helpers outside #[test] fns are not covered by clippy.toml
//! worktree-metadata-split — a linked git worktree gets its own metadata branch
//! (`<base>--wt-<name>`) so concurrent worktrees never write the same sidecar branch,
//! and `residual branch merge-worktree` folds it back into its base.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const TRUNK: &str = "residual/metadata";
const WT_NAME: &str = "feat-wt";
const WT_BRANCH: &str = "residual/metadata--wt-feat-wt";

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_residual"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run residual")
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "residual {args:?} in {} failed: stdout={} stderr={}",
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Sidecar-enabled repo with one committed code file, plus a linked worktree.
/// Returns (tempdir guard, main checkout, linked worktree).
fn setup() -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let main = base.join("repo");
    std::fs::create_dir_all(main.join("residual")).unwrap();
    git(&main, &["init", "-b", "main"]);
    git(&main, &["config", "user.email", "test@example.com"]);
    git(&main, &["config", "user.name", "Test"]);
    std::fs::write(
        main.join("residual/config.toml"),
        "format_version = \"v4\"\n\n[storage]\ngit_sidecar_enabled = true\n",
    )
    .unwrap();
    std::fs::write(main.join("code.txt"), "x\n").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-m", "init"]);

    let wt = base.join(WT_NAME);
    git(
        &main,
        &["worktree", "add", wt.to_str().unwrap(), "-b", "wt-code"],
    );
    (dir, main, wt)
}

fn lexicon_on(main: &Path, branch: &str) -> String {
    git(main, &["show", &format!("{branch}:residual/lexicon.csv")])
}

#[test]
fn verify_all_works_from_a_linked_worktree() {
    let (_d, main, wt) = setup();
    ok(&main, &["verify", "all"]);
    let out = run(&wt, &["verify", "all"]);
    assert!(
        out.status.success(),
        "verify all must work in a linked worktree (.git is a file there): {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn worktree_writes_land_on_the_worktree_branch_and_merge_back_into_trunk() {
    let (_d, main, wt) = setup();

    // Trunk gets a baseline term from the main checkout.
    ok(&main, &["write", "authorize"]);
    ok(
        &main,
        &[
            "add",
            "term",
            "--term",
            "basement",
            "--definition",
            "base term",
        ],
    );
    assert!(lexicon_on(&main, TRUNK).contains("basement"));

    // A write from the linked worktree lands on <trunk>--wt-<name>, not on trunk.
    ok(&wt, &["write", "authorize"]);
    ok(
        &wt,
        &[
            "add",
            "term",
            "--term",
            "wtonly",
            "--definition",
            "added in worktree",
        ],
    );
    let wt_lexicon = lexicon_on(&main, WT_BRANCH);
    assert!(
        wt_lexicon.contains("wtonly"),
        "worktree branch: {wt_lexicon}"
    );
    assert!(
        wt_lexicon.contains("basement"),
        "forked from trunk tip: {wt_lexicon}"
    );
    assert!(
        !lexicon_on(&main, TRUNK).contains("wtonly"),
        "trunk must not receive worktree writes before merge"
    );

    // Reads are isolated per checkout.
    assert!(ok(&wt, &["list", "terminology"]).contains("wtonly"));
    assert!(!ok(&main, &["list", "terminology"]).contains("wtonly"));

    // The integrate skill surfaces the unmerged branch with the merge hint.
    let data = ok(&main, &["skill", "data", "integrate"]);
    assert!(
        data.contains("## Unmerged worktree metadata branches"),
        "integrate data must list unmerged worktree branches:\n{data}"
    );
    assert!(data.contains(WT_BRANCH));
    assert!(data.contains(&format!("residual branch merge-worktree {WT_NAME}")));

    // Merge from the main checkout.
    let merged = ok(&main, &["branch", "merge-worktree", WT_NAME]);
    assert!(
        merged.contains(&format!("Merged '{WT_BRANCH}' into '{TRUNK}'")),
        "unexpected merge output: {merged}"
    );
    assert!(lexicon_on(&main, TRUNK).contains("wtonly"));
    assert!(ok(&main, &["list", "terminology"]).contains("wtonly"));
    assert!(
        !ok(&main, &["skill", "data", "integrate"])
            .contains("## Unmerged worktree metadata branches"),
        "section must disappear once merged"
    );

    // Merging never touches either checkout's HEAD.
    assert_eq!(git(&main, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(git(&wt, &["symbolic-ref", "--short", "HEAD"]), "wt-code");
}

#[test]
fn merge_worktree_for_an_unknown_name_fails_naming_it() {
    let (_d, main, _wt) = setup();
    ok(&main, &["write", "authorize"]);
    ok(
        &main,
        &[
            "add",
            "term",
            "--term",
            "basement",
            "--definition",
            "base term",
        ],
    );
    let out = run(&main, &["branch", "merge-worktree", "nope-wt"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("nope-wt"),
        "stderr must name the worktree: {stderr}"
    );
    assert!(
        !stderr.contains("unimplemented"),
        "must be a real missing-branch error: {stderr}"
    );
}

#![allow(clippy::unwrap_used)] // fixture helpers fail fast, like the other CLI suites
use std::{fs, process::Command};
use tempfile::TempDir;

fn cli_path() -> std::ffi::OsString {
    let mut paths = vec![std::path::Path::new(env!("CARGO_BIN_EXE_residual"))
        .parent()
        .unwrap()
        .to_path_buf()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(paths).unwrap()
}

fn run(dir: &TempDir, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_residual"))
        .env("PATH", cli_path())
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap()
}
fn ok(dir: &TempDir, args: &[&str]) -> String {
    let mut args = args.to_vec();
    if args == ["generate", "hook"] {
        args.extend(["--probe-delete-policy", "warn"]);
    }
    let encounter = args
        .windows(2)
        .any(|pair| pair == ["--kind", "encounter"] || pair == ["--approach", "encounter"]);
    if args.first() == Some(&"add")
        && matches!(args.get(1), Some(&"probe" | &"evidence"))
        && !encounter
    {
        args.extend(["--model", "fixture-model", "--effort", "high"]);
    }
    let out = run(dir, &args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn fixture() -> TempDir {
    let dir = TempDir::new().unwrap();
    ok(&dir, &["init"]);
    ok(
        &dir,
        &[
            "add",
            "attractor",
            "--name",
            "change",
            "--description",
            "change",
            "--positive-state",
            "ok",
            "--negative-state",
            "bad",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "stressor",
            "--shortname",
            "shift",
            "--description",
            "change",
            "--attractor-shortname",
            "change",
            "--naive-change",
            "adapt",
        ],
    );
    for name in ["api", "db", "cache"] {
        ok(
            &dir,
            &[
                "add",
                "component",
                "--name",
                name,
                "--description",
                name,
                "--status",
                "actual",
                "--architecture-set",
                "pilot",
            ],
        );
    }
    for name in ["api", "db"] {
        ok(
            &dir,
            &[
                "add",
                "residue",
                "--shortname",
                "shift",
                "--component-shortname",
                name,
            ],
        );
    }
    dir
}
fn add(dir: &TempDir, name: &str, system: &str) {
    ok(
        dir,
        &[
            "add",
            "probe",
            "--shortname",
            name,
            "--stressor",
            "shift",
            "--system",
            system,
            "--git-ref",
            "throwaway/shift",
            "--break-condition",
            "request fails",
        ],
    );
}
fn rows(dir: &TempDir) -> Vec<serde_json::Value> {
    serde_json::from_str(&ok(dir, &["list", "probes", "--json"])).unwrap()
}

// why: predictions must remain historical even after the matrix learns hidden coupling.
// catches: recompute predicted components from the current matrix on every list.
#[test]
fn snapshot_mapping_and_resolution() {
    let dir = fixture();
    add(&dir, "first", "pilot");
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "first",
            "--touched-component",
            "api",
            "--touched-component",
            "cache",
            "--verdict",
            "breaks",
        ],
    );
    let row = &rows(&dir)[0];
    assert_eq!(row["predicted"], serde_json::json!(["api", "db"]));
    assert_eq!(
        row["mapping"],
        serde_json::json!({"hits":["api"], "misses":["cache"], "over_coupling":["db"]})
    );
    let warnings = ok(&dir, &["verify", "all"]);
    assert!(
        warnings.contains("probe first")
            && warnings.contains("component cache")
            && warnings.contains("stressor shift"),
        "{warnings}"
    );
    ok(
        &dir,
        &[
            "add",
            "residue",
            "--shortname",
            "shift",
            "--component-shortname",
            "cache",
        ],
    );
    assert_eq!(rows(&dir)[0]["mapping"], row["mapping"]);
    let warnings = ok(&dir, &["verify", "all"]);
    assert!(!warnings.contains("unresolved mapping miss"), "{warnings}");
}

// why: a reported survival cannot silently stand in for an unmeasured mapping.
// catches: missing touched components default to an observed empty set; absent costs become zero.
#[test]
fn lifecycle_filters_and_unknown_measurements() {
    let dir = fixture();
    add(&dir, "first", "pilot");
    add(&dir, "second", "design:split");
    assert_eq!(rows(&dir)[0]["mapping"], serde_json::Value::Null);
    assert_eq!(
        rows(&dir)[0]["cost"]["files_changed"],
        serde_json::Value::Null
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "second",
            "--notes",
            "measured",
            "--files-changed",
            "0",
            "--touched-component",
            "db",
            "--verdict",
            "survives",
        ],
    );
    let filtered: Vec<serde_json::Value> = serde_json::from_str(&ok(
        &dir,
        &[
            "list",
            "probes",
            "--stressor",
            "shift",
            "--system",
            "design:split",
            "--json",
        ],
    ))
    .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["cost"]["files_changed"], 0);
    ok(&dir, &["remove", "probe", "--shortname", "first"]);
    assert_eq!(rows(&dir).len(), 1);
    assert_eq!(rows(&dir)[0]["shortname"], "second");
}

// why: a bad report must leave prior measurements intact and preserve explicit zero.
// catches: accept unknown-only reports or write some fields before validating the rest.
#[test]
fn import_costs_atomically() {
    let dir = fixture();
    add(&dir, "first", "pilot");
    let report = dir.path().join("cost.json");
    fs::write(&report, r#"{"files_changed":7,"modules_touched":3,"signatures_changed":2,"owners_crossed":1,"tests_broken":0}"#).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "first",
        ],
    );
    assert_eq!(
        rows(&dir)[0]["cost"],
        serde_json::json!({"files_changed":7,"modules_touched":3,"signatures_changed":2,"owners_crossed":1,"tests_broken":0})
    );

    ok(
        &dir,
        &["probe", "map", "--component", "api", "--glob", "src/api/**"],
    );
    ok(
        &dir,
        &["probe", "map", "--component", "cache", "--glob", "cache"],
    );
    fs::write(&report, r#"{"files_changed":4,"modules_touched":null,"paths":["src/api/entry.rs","unknown.rs"],"modules":["cache"],"signatures":["src/api/entry.rs:run"],"owners":["queue"],"unowned":["unknown.rs"]}"#).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "first",
        ],
    );
    assert_eq!(
        rows(&dir)[0]["cost"],
        serde_json::json!({"files_changed":4,"modules_touched":null,"signatures_changed":null,"owners_crossed":null,"tests_broken":null})
    );
    assert_eq!(
        rows(&dir)[0]["touched"],
        serde_json::json!(["api", "cache"])
    );
    assert_eq!(
        rows(&dir)[0]["signatures"],
        serde_json::json!(["src/api/entry.rs:run"])
    );
    assert_eq!(
        rows(&dir)[0]["unmapped_paths"],
        serde_json::json!(["unknown.rs"])
    );
    let before = fs::read(dir.path().join("residual/probes.csv")).unwrap();
    for invalid in [
        r#"{"files_changed":9,"tests_broken":-1}"#,
        r#"{"filez_changed":8}"#,
        r#"{"files_changed":1.5}"#,
        r#"{"files_changed":"8"}"#,
        r#"{"files_changed":8,"paths":[12]}"#,
        r#"{"files_changed":8,"metadata":{"invented":true}}"#,
        r#"{"files_changed":8,"paths":["../outside.rs"]}"#,
    ] {
        fs::write(&report, invalid).unwrap();
        assert!(!run(
            &dir,
            &[
                "probe",
                "import",
                report.to_str().unwrap(),
                "--shortname",
                "first"
            ]
        )
        .status
        .success());
        assert_eq!(
            fs::read(dir.path().join("residual/probes.csv")).unwrap(),
            before
        );
    }
}

// why: overlapping path mappings represent shared coupling; unmatched paths must be visible.
// catches: first matching component wins or unmatched paths disappear.
#[test]
fn paths_map_to_all_components() {
    let dir = fixture();
    ok(
        &dir,
        &[
            "probe",
            "map",
            "--component",
            "api",
            "--glob",
            "src/**/*.rs",
        ],
    );
    ok(
        &dir,
        &[
            "probe",
            "map",
            "--component",
            "cache",
            "--glob",
            "src/cache/**",
        ],
    );
    add(&dir, "first", "pilot");
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "first",
            "--touched-path",
            "src/cache/entry.rs",
            "--touched-path",
            "new/unknown.rs",
        ],
    );
    assert_eq!(
        rows(&dir)[0]["touched"],
        serde_json::json!(["api", "cache"])
    );
    assert_eq!(
        rows(&dir)[0]["unmapped_paths"],
        serde_json::json!(["new/unknown.rs"])
    );
    assert!(ok(&dir, &["verify", "all"]).contains("new/unknown.rs"));
}

// why: comparison is one row per run/system, with mapping evidence ahead of independent cost.
// catches: compare collapses systems or swaps hits and misses.
#[test]
fn compare_mapping_and_cost_golden() {
    let dir = fixture();
    add(&dir, "first", "pilot");
    add(&dir, "second", "design:split");
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "first",
            "--touched-component",
            "cache",
            "--files-changed",
            "7",
        ],
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "second",
            "--touched-component",
            "api",
            "--files-changed",
            "2",
        ],
    );
    assert_eq!(ok(&dir, &["probe", "compare", "shift"]), "system\tevidence\tapproach\thits\tmisses\tover-coupling\tunmapped-paths\tunmapped-modules\tfiles_changed\tmodules_touched\tsignatures_changed\towners_crossed\ttests_broken\tverdict\tstate\tfreshness-reasons\ndesign:split\tsecond\tblind\tapi\t-\tdb\t-\t-\t2\t?\t?\t?\t?\tpending\tlive\t\npilot\tfirst\tblind\t-\tcache\tapi,db\t-\t-\t7\t?\t?\t?\t?\tpending\tlive\t\n");
}

// why: invalid references or a post-verdict condition rewrite would corrupt the evidence.
// catches: resolve purposes as stressors, accept unknown components, or rewrite a completed experiment.
#[test]
fn rejects_invalid_records_without_writes() {
    let dir = fixture();
    add(&dir, "first", "pilot");
    ok(
        &dir,
        &[
            "add",
            "purpose",
            "--shortname",
            "intent",
            "--description",
            "intent",
            "--attractor-shortname",
            "change",
            "--naive-change",
            "adapt",
        ],
    );
    let before = fs::read(dir.path().join("residual/probes.csv")).unwrap();
    for args in [
        vec![
            "add",
            "probe",
            "--shortname",
            "bad-purpose",
            "--stressor",
            "intent",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
            "--model",
            "fixture-model",
            "--effort",
            "high",
        ],
        vec![
            "update",
            "probe",
            "--shortname",
            "first",
            "--touched-component",
            "unknown",
        ],
        vec![
            "add",
            "probe",
            "--shortname",
            "bad",
            "--stressor",
            "unknown",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
        ],
        vec![
            "update",
            "probe",
            "--shortname",
            "first",
            "--verdict",
            "wrong",
        ],
    ] {
        assert!(!run(&dir, &args).status.success());
        assert_eq!(
            fs::read(dir.path().join("residual/probes.csv")).unwrap(),
            before
        );
    }
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "first",
            "--verdict",
            "inconclusive",
        ],
    );
    assert!(!run(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "first",
            "--break-condition",
            "new rule"
        ]
    )
    .status
    .success());
}

// why: legacy/incomplete evidence warns without turning the independent walk into a probe gate.
// catches: survive-without-probe gate or missing warnings for a condition/ref.
#[test]
fn verify_incomplete_evidence_is_nonfatal() {
    let dir = fixture();
    let before = ok(&dir, &["verify", "all"]);
    assert!(!before.contains("probe"), "{before}");
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "legacy",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--break-condition",
            "",
            "--verdict",
            "survives",
        ],
    );
    let warnings = ok(&dir, &["verify", "all"]);
    assert!(
        warnings.contains("empty break condition") && warnings.contains("no git ref"),
        "{warnings}"
    );
}

// why: designed runs need an upfront note; blind and designed runs stay distinct for one system.
// catches: accept designed evidence without a note, overwrite a paired run, or invent legibility.
#[test]
fn designed_and_blind_runs_keep_separate_evidence() {
    let dir = fixture();
    add(&dir, "blind", "pilot");
    assert!(!run(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "designed",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--approach",
            "designed",
            "--break-condition",
            "fail",
            "--model",
            "fixture-model",
            "--effort",
            "high"
        ]
    )
    .status
    .success());
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "designed",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--approach",
            "designed",
            "--design-note",
            "notes/plan.md",
            "--break-condition",
            "fail",
        ],
    );
    assert_eq!(rows(&dir)[0]["approach"], "blind");
    assert_eq!(rows(&dir)[1]["approach"], "designed");
    assert_eq!(rows(&dir)[1]["legibility"], serde_json::Value::Null);
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "designed",
            "--legibility",
            "clear ownership",
            "--legibility-score",
            "4",
        ],
    );
    assert_eq!(rows(&dir)[1]["legibility_score"], 4);
    assert!(!run(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "designed",
            "--legibility-score",
            "6"
        ]
    )
    .status
    .success());
    assert!(!run(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "blind",
            "--legibility",
            "clear"
        ]
    )
    .status
    .success());
}

// why: real development is stronger evidence than experimental attempts, even in the same system.
// catches: ranking by insertion order or expiring a historical encounter.
#[test]
fn encounters_rank_first_and_signal_cross_stressor_coupling() {
    let dir = fixture();
    add(&dir, "blind", "pilot");
    for (flag, value) in [
        ("--work-ref", "abc..def"),
        ("--development-style", "build-loop"),
    ] {
        assert!(!run(
            &dir,
            &[
                "add",
                "evidence",
                "--shortname",
                "incomplete",
                "--stressor",
                "shift",
                "--system",
                "pilot",
                "--kind",
                "encounter",
                flag,
                value
            ]
        )
        .status
        .success());
    }

    ok(
        &dir,
        &[
            "add",
            "evidence",
            "--shortname",
            "real",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--kind",
            "encounter",
            "--work-ref",
            "abc..def",
            "--development-style",
            "build-loop structural",
            "--touched-component",
            "cache",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "stressor",
            "--shortname",
            "other",
            "--description",
            "other",
            "--attractor-shortname",
            "change",
            "--naive-change",
            "adapt",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "residue",
            "--shortname",
            "other",
            "--component-shortname",
            "cache",
        ],
    );
    assert_eq!(rows(&dir)[1]["model"], serde_json::Value::Null);
    assert_eq!(rows(&dir)[1]["effort"], serde_json::Value::Null);
    let comparison = ok(&dir, &["probe", "compare", "shift"]);
    assert!(
        comparison
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("pilot\treal\tencounter\t"),
        "{comparison}"
    );
    let warnings = ok(&dir, &["verify", "all"]);
    assert!(
        warnings.contains("possible hyperliminal coupling") && warnings.contains("other"),
        "{warnings}"
    );
    ok(
        &dir,
        &[
            "update",
            "evidence",
            "--shortname",
            "real",
            "--superseded",
            "--superseded-reason",
            "new implementation",
        ],
    );
    assert_eq!(rows(&dir)[1]["superseded"], true);
}

// why: force-named commits should be suggested exactly once after recording their range.
// catches: suggestion ignores force subjects or keeps suggesting an already covered commit.
#[test]
fn evidence_suggest_finds_unrecorded_commits() {
    let dir = fixture();
    git(&dir, &["init", "-q"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "shift: adjust recovery",
        ],
    );
    let shortname_oid = git(&dir, &["rev-parse", "HEAD"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "api: S-01: repair state",
        ],
    );
    let oid = git(&dir, &["rev-parse", "HEAD"]);
    let suggestions = ok(&dir, &["evidence", "uncaptured"]);
    assert!(suggestions.contains(shortname_oid.trim()));
    assert!(suggestions.contains(oid.trim()), "{suggestions}");
    ok(
        &dir,
        &[
            "add",
            "evidence",
            "--shortname",
            "real",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--kind",
            "encounter",
            "--work-ref",
            oid.trim(),
            "--development-style",
            "build-loop",
        ],
    );
    let remaining = ok(&dir, &["evidence", "uncaptured"]);
    assert!(!remaining.contains(oid.trim()));
    assert!(remaining.contains(shortname_oid.trim()));
}
fn git(dir: &TempDir, args: &[&str]) -> String {
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn git_fixture() -> TempDir {
    let dir = fixture();
    git(&dir, &["init", "-q"]);
    // Sidecar mutations create commits too; fixture identity must survive a sandbox.
    git(&dir, &["config", "user.name", "Fixture"]);
    git(&dir, &["config", "user.email", "fixture@example.invalid"]);
    fs::write(dir.path().join("app.rs"), "initial\n").unwrap();
    git(&dir, &["add", "app.rs"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "initial",
        ],
    );
    git(&dir, &["branch", "throwaway"]);
    dir
}
fn add_pinned(dir: &TempDir) {
    ok(
        dir,
        &["probe", "map", "--component", "api", "--glob", "app.rs"],
    );
    ok(
        dir,
        &[
            "add",
            "probe",
            "--shortname",
            "branch-trial",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--git-ref",
            "throwaway",
            "--system-ref",
            "HEAD",
            "--break-condition",
            "fail",
        ],
    );
}

// why: deletion must retain throwaway commits; explicit expiry makes prune reviewable.
// catches: branch deletion loses objects, prune applies by default, or expiry retains warnings.
#[test]
fn pins_expiry_and_prune() {
    let dir = git_fixture();
    add_pinned(&dir);
    let pin = git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]);
    assert_eq!(pin, git(&dir, &["rev-parse", "throwaway"]));
    let experiment = git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "experiment",
        ],
    );
    git(
        &dir,
        &["update-ref", "refs/heads/throwaway", experiment.trim()],
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--verdict",
            "survives",
        ],
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        experiment
    );

    ok(
        &dir,
        &[
            "probe",
            "expire",
            "branch-trial",
            "--reason",
            "experiment complete",
        ],
    );
    assert_eq!(rows(&dir)[0]["state"], "expired");
    ok(&dir, &["probe", "prune"]);
    assert_eq!(rows(&dir).len(), 1);
    ok(&dir, &["probe", "prune", "--apply"]);
    assert!(rows(&dir).is_empty());
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args(["rev-parse", "--verify", "refs/residual/probes/branch-trial"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
}

// why: only changes to relevant component paths make an experiment stale.
// catches: any ref movement expires evidence, or relevant code changes stay live.
#[test]
fn component_paths_control_staleness() {
    let dir = git_fixture();
    ok(
        &dir,
        &["probe", "map", "--component", "db", "--glob", "db.rs"],
    );
    add_pinned(&dir);
    fs::write(dir.path().join("unrelated.txt"), "unrelated\n").unwrap();
    git(&dir, &["add", "unrelated.txt"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "unrelated",
        ],
    );
    assert_eq!(rows(&dir)[0]["state"], "live");
    fs::write(dir.path().join("app.rs"), "changed\n").unwrap();
    git(&dir, &["add", "app.rs"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "component changed",
        ],
    );
    assert_eq!(rows(&dir)[0]["state"], "stale");
    assert!(ok(&dir, &["verify", "all"]).contains("stale"));
    git(&dir, &["checkout", "-q", "throwaway"]);
    assert_eq!(rows(&dir)[0]["state"], "stale");
}

// why: Git reference hooks must warn by default, block on request, and preserve foreign stdin.
// catches: hook installed in the wrong git dir, unconditional blocking, or consumed stdin.
#[test]
fn reference_hook_warns_blocks_and_chains() {
    use std::os::unix::fs::PermissionsExt;
    let dir = git_fixture();
    let hook = dir.path().join(".git/hooks/reference-transaction");
    fs::write(&hook, "#!/bin/sh\ncat >> foreign-input\nexit 0\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["worktree", "add", "-q", "-b", "linked", "linked"]);
    let linked_install = Command::new(env!("CARGO_BIN_EXE_residual"))
        .args(["generate", "hook", "--probe-delete-policy", "warn"])
        .current_dir(dir.path().join("linked"))
        .output()
        .unwrap();
    assert!(
        linked_install.status.success(),
        "{}",
        String::from_utf8_lossy(&linked_install.stderr)
    );
    assert!(dir.path().join("linked/.git").is_file());
    assert!(hook.exists());
    let deletion = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(deletion.status.success());
    assert!(
        String::from_utf8_lossy(&deletion.stderr).contains("branch-trial"),
        "{}",
        String::from_utf8_lossy(&deletion.stderr)
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "branch deleted but evidence remains",
        ],
    );
    assert!(fs::read_to_string(dir.path().join("foreign-input"))
        .unwrap()
        .contains("refs/heads/throwaway"));
    git(
        &dir,
        &["branch", "throwaway", "refs/residual/probes/branch-trial"],
    );
    ok(&dir, &["probe", "rename", "branch-trial", "throwaway"]);
    git(&dir, &["config", "residual.probes.blockDelete", "true"]);
    let blocked = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    git(&dir, &["rev-parse", "--verify", "throwaway"]);
    ok(
        &dir,
        &[
            "probe",
            "expire",
            "branch-trial",
            "--reason",
            "experiment complete",
        ],
    );
    let expired = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(expired.status.success());
    assert!(!String::from_utf8_lossy(&expired.stderr).contains("branch-trial"));
}

// why: expiry reasons and model settings must remain inspectable for each experiment.
// catches: absent model/effort accepted, age conflated with code movement, or default age ignored.
#[test]
fn models_and_age_policy_are_explicit() {
    let dir = fixture();
    for (name, flag, value) in [
        ("missing-effort", "--model", "fixture-model"),
        ("missing-model", "--effort", "high"),
    ] {
        assert!(!run(
            &dir,
            &[
                "add",
                "probe",
                "--shortname",
                name,
                "--stressor",
                "shift",
                "--system",
                "pilot",
                "--break-condition",
                "fail",
                flag,
                value
            ]
        )
        .status
        .success());
    }

    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "aged",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
            "--max-age-days",
            "0",
        ],
    );
    let row = &rows(&dir)[0];
    assert_eq!(row["model"], "fixture-model");
    assert_eq!(row["effort"], "high");
    assert_eq!(row["state"], "stale");
    assert_eq!(row["freshness"]["reasons"][0]["kind"], "aged");
    assert!(ok(&dir, &["verify", "all"]).contains("max age 0 days"));
}

// why: walk suggestions must follow visible evidence gaps, not arbitrary record order.
// catches: encountered stressors suggested again or stale evidence ranked ahead of no evidence.
#[test]
fn suggestions_rank_unprobed_expired_stale_and_skip_encounters() {
    let dir = fixture();
    for name in ["unprobed", "expired", "encountered"] {
        ok(
            &dir,
            &[
                "add",
                "stressor",
                "--shortname",
                name,
                "--description",
                name,
                "--attractor-shortname",
                "change",
                "--naive-change",
                "adapt",
            ],
        );
    }
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "old",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
            "--max-age-days",
            "0",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "gone",
            "--stressor",
            "expired",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
        ],
    );
    ok(
        &dir,
        &["probe", "expire", "gone", "--reason", "obsolete design"],
    );
    ok(
        &dir,
        &[
            "add",
            "evidence",
            "--shortname",
            "real",
            "--stressor",
            "encountered",
            "--system",
            "pilot",
            "--kind",
            "encounter",
            "--work-ref",
            "PR#2",
            "--development-style",
            "build-loop",
            "--observed-empty",
            "--verdict",
            "survives",
        ],
    );
    let suggestions = ok(
        &dir,
        &["probe", "suggest", "--system", "pilot", "--max", "3"],
    );
    let lines: Vec<_> = suggestions.lines().collect();
    assert!(lines[0].starts_with("unprobed\tpilot\t"), "{suggestions}");
    assert!(lines[1].starts_with("expired\tpilot\t"), "{suggestions}");
    assert!(lines[2].starts_with("shift\tpilot\t"), "{suggestions}");
    assert!(!suggestions.contains("encountered"));
    assert!(suggestions.contains("obsolete design") && suggestions.contains("aged"));
    let walk = ok(
        &dir,
        &["walk", "record", "--kind", "stressor", "--completed"],
    );
    assert!(
        walk.contains("Recorded stressor-walk completion")
            && walk.contains("Suggested probes:")
            && walk.contains("unprobed"),
        "{walk}"
    );
}

// why: sidecar records must read age policy from the config host and survive rematerialization.
// catches: probe data omitted from sidecar or max age read from the temporary metadata tree.
#[test]
fn sidecar_storage_and_config_host_age_policy() {
    let dir = git_fixture();
    let config = dir.path().join("residual/config.toml");
    fs::write(&config, "format_version = \"v4\"\n[storage]\ngit_sidecar_enabled = true\n[probes]\nmax_age_days = 0\n").unwrap();
    ok(&dir, &["write", "authorize"]);
    ok(
        &dir,
        &[
            "add",
            "attractor",
            "--name",
            "change",
            "--description",
            "change",
            "--positive-state",
            "ok",
            "--negative-state",
            "bad",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "stressor",
            "--shortname",
            "shift",
            "--description",
            "change",
            "--attractor-shortname",
            "change",
            "--naive-change",
            "adapt",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "component",
            "--name",
            "api",
            "--description",
            "api",
            "--status",
            "actual",
            "--architecture-set",
            "pilot",
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "residue",
            "--shortname",
            "shift",
            "--component-shortname",
            "api",
        ],
    );

    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "sidecar",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--break-condition",
            "fail",
            "--git-ref",
            "throwaway",
        ],
    );
    assert_eq!(rows(&dir)[0]["state"], "stale");
    assert_eq!(rows(&dir)[0]["git"]["max_age_days"], 0);
    let tree = git(&dir, &["show", "residual/metadata:residual/probes.csv"]);
    assert!(tree.contains("sidecar"));
}

// why: a module label is redundant when its changed paths already identify every touched component.
// catches: warning on every unmatched module label, or hiding a module with one unmapped path.
#[test]
fn module_warnings_use_complete_path_coverage() {
    let dir = fixture();
    add(&dir, "coverage", "pilot");
    ok(
        &dir,
        &[
            "probe",
            "map",
            "--component",
            "api",
            "--glob",
            "lib/alarm/**",
        ],
    );
    ok(
        &dir,
        &[
            "probe",
            "map",
            "--component",
            "db",
            "--glob",
            "lib/band/mapped.rs",
        ],
    );
    let report = dir.path().join("coverage.json");
    fs::write(&report, r#"{"paths":["lib/alarm/a.rs","lib/alarm/b.rs","lib/band/mapped.rs","lib/band/unknown.rs"],"modules":["alarm","band","unlocated"]}"#).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "coverage",
        ],
    );
    assert_eq!(
        rows(&dir)[0]["unmapped_modules"],
        serde_json::json!(["band", "unlocated"])
    );
    let warnings = ok(&dir, &["verify", "all"]);
    assert!(
        warnings.contains("unmapped touched module band")
            && warnings.contains("unmapped touched module unlocated")
    );
    assert!(
        !warnings.contains("unmapped touched module alarm"),
        "{warnings}"
    );
}

// why: successful mutations must identify the record/effect without needing a second list call.
// catches: silently successful probe add, import, or mapping changes.
#[test]
fn probe_mutations_confirm_their_effect() {
    let dir = fixture();
    assert_eq!(
        ok(
            &dir,
            &[
                "probe",
                "map",
                "--component",
                "api",
                "--glob",
                "lib/alarm/**"
            ]
        ),
        "Mapped lib/alarm/** to api\n"
    );
    assert_eq!(
        ok(
            &dir,
            &[
                "add",
                "probe",
                "--shortname",
                "confirmed",
                "--stressor",
                "shift",
                "--system",
                "pilot",
                "--break-condition",
                "fail"
            ]
        ),
        "Added probe confirmed\n"
    );
    let report = dir.path().join("confirm.json");
    fs::write(&report, r#"{"files_changed":2,"modules_touched":3}"#).unwrap();
    assert_eq!(
        ok(
            &dir,
            &[
                "probe",
                "import",
                report.to_str().unwrap(),
                "--shortname",
                "confirmed"
            ]
        ),
        "Imported cost into confirmed: 2 files, 3 modules\n"
    );
}

fn hooked_commit(dir: &TempDir) -> std::process::Output {
    let bin_dir = dir.path().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let executable = bin_dir.join("residual");
    if !executable.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_residual"), executable).unwrap();
    }
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    Command::new("git")
        .env("PATH", cli_path())
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "unscoped experiment",
        ])
        .env("PATH", std::env::join_paths(paths).unwrap())
        .current_dir(dir.path())
        .output()
        .unwrap()
}

// why: throwaway branches must accept experimental commits while ledger leakage remains blocked.
// catches: forcing --no-verify for probes, ignoring prefix overrides, or bypassing metadata guards.
#[test]
fn probe_branches_skip_vocabulary_but_keep_metadata_guards() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(
        &dir,
        &[
            "update",
            "stressor",
            "--shortname",
            "shift",
            "--outcomes",
            "operator loses data",
        ],
    );
    assert!(!run(&dir, &["verify", "all"]).status.success());
    let config = dir.path().join("residual/config.toml");
    let original = fs::read_to_string(&config)
        .unwrap()
        .replace("commit_msg_enforce = false", "commit_msg_enforce = true");
    fs::write(&config, &original).unwrap();
    ok(&dir, &["generate", "hook"]);
    assert!(!hooked_commit(&dir).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    let recorded = hooked_commit(&dir);
    assert!(
        recorded.status.success(),
        "{}",
        String::from_utf8_lossy(&recorded.stderr)
    );
    git(&dir, &["checkout", "-qb", "probe/default"]);
    assert!(hooked_commit(&dir).status.success());
    fs::write(
        &config,
        format!("{original}\n[probes]\nbranch_prefix = \"trial/\"\n"),
    )
    .unwrap();
    git(&dir, &["checkout", "-qb", "trial/custom"]);
    assert!(hooked_commit(&dir).status.success());
    git(&dir, &["checkout", "-q", "probe/default"]);
    assert!(!hooked_commit(&dir).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    git(&dir, &["add", "residual/probes.csv"]);
    let metadata = hooked_commit(&dir);
    assert!(!metadata.status.success());
    assert!(String::from_utf8_lossy(&metadata.stderr).contains("metadata staged"));
}

// why: Git owns branch movement, so pins must retain its latest tip without a ledger update.
// catches: stale pins lose work after deletion, or unrelated deletions block in strict mode.
#[test]
fn hook_tracks_tip_and_retains_deleted_work() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "probe work",
        ],
    );
    git(&dir, &["update-ref", "refs/heads/throwaway", tip.trim()]);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
    let deletion = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        deletion.status.success(),
        "{}",
        String::from_utf8_lossy(&deletion.stderr)
    );
    let warning = String::from_utf8_lossy(&deletion.stderr);
    assert!(
        warning.contains(tip.trim()) && warning.contains("matches deleted tip"),
        "{warning}"
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "branch deleted",
        ],
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip,
        "editing notes after deletion must not rewind the retained commit"
    );
    assert_eq!(rows(&dir)[0]["git"]["commit"], tip.trim());
    git(&dir, &["branch", "throwaway", tip.trim()]);
    ok(&dir, &["probe", "rename", "branch-trial", "throwaway"]);
    fs::remove_file(dir.path().join(".git/hooks/reference-transaction")).unwrap();
    let later = git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            tip.trim(),
            "-m",
            "work before hook installation",
        ],
    );
    git(&dir, &["update-ref", "refs/heads/throwaway", later.trim()]);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["branch", "-D", "throwaway"]);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        later
    );
    ok(
        &dir,
        &["probe", "expire", "branch-trial", "--reason", "complete"],
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        later,
        "expiry after deletion must not rewind the retained commit"
    );
    git(&dir, &["config", "residual.probes.blockDelete", "true"]);
    git(&dir, &["branch", "unrelated"]);
    git(&dir, &["branch", "-D", "unrelated"]);
}

// why: an upgraded or unavailable residual must not break ordinary Git transactions.
// catches: corrupt indexes, binary failures, or empty indexes invoke a failing hook.
#[test]
fn reference_hook_errors_pass_and_empty_index_skips_binary() {
    use std::os::unix::fs::PermissionsExt;
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let index = dir.path().join(".git/residual-probes-index.json");
    fs::write(&index, "[").unwrap();
    git(&dir, &["branch", "-D", "throwaway"]);
    git(&dir, &["config", "residual.probes.blockDelete", "true"]);
    git(&dir, &["branch", "unrelated"]);
    git(&dir, &["branch", "-D", "unrelated"]);
    let hook = fs::read_to_string(dir.path().join(".git/hooks/reference-transaction")).unwrap();
    assert!(
        !hook.contains(env!("CARGO_BIN_EXE_residual")),
        "hook embeds a disappearing executable: {hook}"
    );
    let fakebin = dir.path().join("fakebin");
    fs::create_dir(&fakebin).unwrap();
    let fake = fakebin.join("residual");
    fs::write(&fake, "#!/bin/sh\necho called >> binary-calls\nexit 127\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let path =
        std::env::join_paths(std::iter::once(fakebin).chain(std::env::split_paths(&cli_path())))
            .unwrap();
    fs::write(&index, "[]").unwrap();
    let out = Command::new("git")
        .env("PATH", &path)
        .args(["branch", "empty-index"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        !dir.path().join("binary-calls").exists(),
        "empty index launched residual"
    );
    fs::write(
        &index,
        "[{\"shortname\":\"broken\",\"branch\":\"refs/heads/empty-index\"}]",
    )
    .unwrap();
    let out = Command::new("git")
        .env("PATH", &path)
        .args(["branch", "-D", "empty-index"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    git(&dir, &["branch", "missing-executable"]);
    fs::write(&index, r#"[{"shortname":"missing-cli","branch":"refs/heads/missing-executable","expires":null,"source":"inline:residual"}]"#).unwrap();
    let tools = dir.path().join("only-git-tools");
    fs::create_dir(&tools).unwrap();
    for name in ["git", "cat", "mktemp", "rm"] {
        std::os::unix::fs::symlink(which::which(name).unwrap(), tools.join(name)).unwrap();
    }
    let out = Command::new(tools.join("git"))
        .env("PATH", &tools)
        .args(["branch", "-D", "missing-executable"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// why: linked checkouts share one inline ledger and must be able to manage its pins.
// catches: checkout-specific identity prevents update/import/expire/remove from another worktree.
#[test]
fn linked_worktree_manages_shared_probe_identity() {
    let dir = git_fixture();
    add_pinned(&dir);
    git(&dir, &["add", "residual"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "track ledger",
        ],
    );
    let linked = TempDir::new().unwrap();
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "linked-ledger",
            linked.path().to_str().unwrap(),
        ],
    );
    ok(
        &linked,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "linked update",
        ],
    );
    fs::write(linked.path().join("cost.json"), "{\"files_changed\":2}").unwrap();
    ok(
        &linked,
        &[
            "probe",
            "import",
            "cost.json",
            "--shortname",
            "branch-trial",
        ],
    );
    ok(
        &linked,
        &["probe", "expire", "branch-trial", "--reason", "done"],
    );
    ok(&linked, &["remove", "probe", "--shortname", "branch-trial"]);
    assert!(rows(&linked).is_empty());
    ok(
        &linked,
        &[
            "add",
            "probe",
            "--shortname",
            "creator-trial",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--git-ref",
            "throwaway",
            "--break-condition",
            "fail",
        ],
    );
    git(&linked, &["add", "residual"]);
    git(
        &linked,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "record from creator worktree",
        ],
    );
    git(&dir, &["merge", "--ff-only", "linked-ledger"]);
    git(
        &dir,
        &[
            "worktree",
            "remove",
            "--force",
            linked.path().to_str().unwrap(),
        ],
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "creator-trial",
            "--notes",
            "creator removed",
        ],
    );
    ok(
        &dir,
        &["probe", "expire", "creator-trial", "--reason", "done"],
    );
    ok(&dir, &["remove", "probe", "--shortname", "creator-trial"]);
    assert!(rows(&dir).is_empty());
    let pin = Command::new("git")
        .args(["rev-parse", "--verify", "refs/residual/probes/branch-trial"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!pin.status.success());
}

// why: recording from the experiment must measure movement of the source system, not itself.
// catches: HEAD resolves to the probe ref, or missing system refs expose raw Git failures.
#[test]
fn default_system_ref_tracks_source_branch() {
    let dir = git_fixture();
    let source = git(&dir, &["symbolic-ref", "HEAD"]);
    ok(
        &dir,
        &["probe", "map", "--component", "api", "--glob", "app.rs"],
    );
    ok(
        &dir,
        &["probe", "map", "--component", "db", "--glob", "db.rs"],
    );
    git(&dir, &["checkout", "-q", "throwaway"]);
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "source-check",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--git-ref",
            "throwaway",
            "--break-condition",
            "fail",
        ],
    );
    assert_eq!(rows(&dir)[0]["git"]["system_ref"], source.trim());
    fs::write(dir.path().join("app.rs"), "probe work\n").unwrap();
    git(&dir, &["add", "app.rs"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "experiment",
        ],
    );
    assert_eq!(rows(&dir)[0]["state"], "live");
    git(&dir, &["checkout", "-q", "--detach", source.trim()]);
    git(&dir, &["branch", "-D", "throwaway"]);
    assert_eq!(rows(&dir)[0]["state"], "live");
    git(&dir, &["update-ref", "-d", source.trim()]);
    let text = ok(&dir, &["list", "probes"]);
    assert!(
        text.contains("system ref") && text.contains("unavailable"),
        "{text}"
    );
    assert!(
        !text.contains("fatal:") && !text.contains("bad revision"),
        "{text}"
    );
}

// why: missing path coverage is unknown evidence, even if a glob is added after a run.
// catches: partial or retroactively expanded snapshots incorrectly report live evidence.
#[test]
fn missing_component_globs_remain_untracked() {
    let dir = git_fixture();
    add_pinned(&dir);
    let text = ok(&dir, &["list", "probes"]);
    assert!(
        text.contains("not tracked") && text.contains("db"),
        "{text}"
    );
    ok(
        &dir,
        &["probe", "map", "--component", "db", "--glob", "db.rs"],
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "new mapping is not a rerun",
        ],
    );
    let text = ok(&dir, &["list", "probes"]);
    assert!(
        text.contains("not tracked") && text.contains("db"),
        "{text}"
    );
    // Legacy snapshots lack per-component coverage: updating notes must not invent it.
    let path = dir.path().join("residual/probes.csv");
    let mut reader = csv::Reader::from_path(&path).unwrap();
    let record = reader.records().next().unwrap().unwrap();
    let mut evidence: serde_json::Value = serde_json::from_str(&record[1]).unwrap();
    evidence["git"]
        .as_object_mut()
        .unwrap()
        .remove("component_tracking");
    let mut writer = csv::Writer::from_path(&path).unwrap();
    writer.write_record(["shortname", "evidence"]).unwrap();
    writer
        .write_record(["branch-trial", &evidence.to_string()])
        .unwrap();
    writer.flush().unwrap();
    ok(
        &dir,
        &[
            "update",
            "--force",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "legacy update",
        ],
    );
    let text = ok(&dir, &["list", "probes"]);
    assert!(
        text.contains("not tracked") && text.contains("db"),
        "{text}"
    );
}

// why: a pending real-work record contains no result capable of satisfying a stressor.
// catches: unmeasured encounters suppress the next experiment forever.
#[test]
fn pending_encounter_does_not_satisfy_suggestions() {
    let dir = fixture();
    let confirmation = ok(
        &dir,
        &[
            "add",
            "evidence",
            "--kind",
            "encounter",
            "--shortname",
            "pending-real",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--work-ref",
            "BASE..HEAD",
            "--development-style",
            "structural",
        ],
    );
    assert_eq!(confirmation, "Added encounter pending-real\n");
    let text = ok(&dir, &["probe", "suggest", "--system", "pilot"]);
    assert!(
        text.contains("shift\tpilot\t") && text.contains("awaiting observation"),
        "{text}"
    );
    ok(
        &dir,
        &[
            "update",
            "evidence",
            "--shortname",
            "pending-real",
            "--observed-empty",
            "--verdict",
            "survives",
        ],
    );
    assert!(ok(&dir, &["probe", "suggest", "--system", "pilot"]).is_empty());
}

// why: pruning must expose and preserve unresolved coupling evidence until explicitly forced.
// catches: dry-run hides misses or apply silently destroys the only record of hidden coupling.
#[test]
fn prune_requires_acknowledging_unresolved_mapping() {
    let dir = fixture();
    add(&dir, "unresolved", "pilot");
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "unresolved",
            "--touched-component",
            "cache",
        ],
    );
    ok(&dir, &["probe", "expire", "unresolved", "--reason", "old"]);
    let text = ok(&dir, &["probe", "prune"]);
    assert!(
        text.contains("unresolved mapping misses: cache") && text.contains("hyperliminal"),
        "{text}"
    );
    let before = fs::read(dir.path().join("residual/probes.csv")).unwrap();
    let refusal = run(&dir, &["probe", "prune", "--apply"]);
    assert!(!refusal.status.success());
    assert!(String::from_utf8_lossy(&refusal.stderr).contains("--force"));
    assert_eq!(
        fs::read(dir.path().join("residual/probes.csv")).unwrap(),
        before
    );
    ok(&dir, &["probe", "prune", "--apply", "--force"]);
    assert!(rows(&dir).is_empty());
}

// why: reports belong to the measured revision and each import is one complete observation.
// catches: foreign report heads are accepted or omitted counters retain unrelated old values.
#[test]
fn import_checks_provenance_and_replaces_observation() {
    let dir = git_fixture();
    add_pinned(&dir);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "measured work",
        ],
    );
    git(&dir, &["update-ref", "refs/heads/throwaway", tip.trim()]);
    let report = dir.path().join("provenance.json");
    let payload = serde_json::json!({"schema":1,"repo":dir.path(),"base":base.trim(),"head":tip.trim(),"diff":"merge-base",
        "files_changed":10,"paths":["app.rs"],"modules":["."],"signatures":["app.rs:main"]});
    fs::write(&report, payload.to_string()).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "branch-trial",
        ],
    );
    assert_eq!(rows(&dir)[0]["report_head"], tip.trim());
    assert_eq!(rows(&dir)[0]["git"]["commit"], tip.trim());
    assert_eq!(rows(&dir)[0]["report_base"], base.trim());
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
    let before = fs::read(dir.path().join("residual/probes.csv")).unwrap();
    let mut wrong = payload.clone();
    wrong["head"] = serde_json::Value::String("f".repeat(40));
    fs::write(&report, wrong.to_string()).unwrap();
    let refusal = run(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "branch-trial",
        ],
    );
    assert!(!refusal.status.success());
    assert!(String::from_utf8_lossy(&refusal.stderr).contains("--force"));
    assert_eq!(
        fs::read(dir.path().join("residual/probes.csv")).unwrap(),
        before
    );
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "branch-trial",
            "--force",
        ],
    );
    fs::write(&report, "{\"paths\":[]}").unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "branch-trial",
        ],
    );
    let row = rows(&dir).remove(0);
    assert!(row["cost"]["files_changed"].is_null());
    assert!(row["signatures"].is_null());
    assert!(row["report_head"].is_null());
    assert_eq!(row["touched_paths"], serde_json::json!([]));
}

// why: recommendations need a configurable system and commit capture must bound default work.
// catches: hard-coded pilot labels, duplicate suggest command semantics, or scanning all history.
#[test]
fn suggestions_use_policy_and_uncaptured_bounds_history() {
    let dir = git_fixture();
    let config = dir.path().join("residual/config.toml");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str("\n[probes]\ndefault_system = \"design:primary\"\n");
    fs::write(&config, text).unwrap();
    let suggestions = ok(&dir, &["probe", "suggest"]);
    assert!(
        suggestions.contains("shift\tdesign:primary\t"),
        "{suggestions}"
    );
    let tree = git(&dir, &["rev-parse", "HEAD^{tree}"]);
    let old = git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit-tree",
            tree.trim(),
            "-p",
            "HEAD",
            "-m",
            "shift - old work",
        ],
    );
    let mut parent = old.trim().to_owned();
    for _ in 0..256 {
        parent = git(
            &dir,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "commit-tree",
                tree.trim(),
                "-p",
                &parent,
                "-m",
                "ordinary work",
            ],
        )
        .trim()
        .to_owned();
    }
    git(&dir, &["update-ref", "HEAD", &parent]);
    let text = ok(&dir, &["evidence", "uncaptured"]);
    assert!(
        !text.contains(old.trim()),
        "default capture scanned beyond 256 commits: {text}"
    );
    let text = ok(&dir, &["evidence", "uncaptured", "--range", "HEAD"]);
    assert!(
        text.contains(old.trim()),
        "explicit range omitted old force subject: {text}"
    );
}

// why: separate ledger repositories may retain experiments in one shared probe repository.
// catches: a relative-only identity lets a second ledger overwrite another ledger's probe pin.
#[test]
fn separate_ledgers_cannot_claim_a_shared_repository_pin() {
    let repository = git_fixture();
    let first = git_fixture();
    let second = git_fixture();
    let args = [
        "add",
        "probe",
        "--shortname",
        "shared-name",
        "--stressor",
        "shift",
        "--system",
        "pilot",
        "--repo",
        repository.path().to_str().unwrap(),
        "--git-ref",
        "throwaway",
        "--break-condition",
        "fail",
    ];
    ok(&first, &args);
    let mut second_args = args.to_vec();
    second_args.extend(["--model", "fixture-model", "--effort", "high"]);
    let out = run(&second, &second_args);
    assert!(
        !out.status.success(),
        "a separate ledger claimed an existing pin"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("another ledger"));
    assert!(rows(&second).is_empty());
}

// why: import must interoperate with the producer, including incomplete syntax measurements.
// catches: hand-written envelopes miss newly documented checkset fields.
#[test]
#[ignore = "live producer integration: set CHECKSET_BIN and run --ignored --nocapture"]
fn real_checkset_report_imports_with_parse_failures() {
    let checkset =
        std::path::PathBuf::from(std::env::var_os("CHECKSET_BIN").expect(
            "set CHECKSET_BIN to the producer executable for this ignored integration test",
        ));
    assert!(
        checkset.is_file(),
        "CHECKSET_BIN does not name an executable file"
    );
    let dir = git_fixture();
    add_pinned(&dir);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    fs::write(dir.path().join("broken.py"), "def broken(:\n").unwrap();
    git(&dir, &["add", "broken.py"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=f@x",
            "commit",
            "-qm",
            "syntax failure",
        ],
    );
    git(&dir, &["branch", "-f", "throwaway", "HEAD"]);
    let output = Command::new(&checkset)
        .args([
            "change-cost",
            "--repo",
            dir.path().to_str().unwrap(),
            "--base",
            base.trim(),
            "--head",
            "throwaway",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!payload["unparsed"].as_array().unwrap().is_empty());
    fs::write(dir.path().join("real.json"), output.stdout).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            "real.json",
            "--shortname",
            "branch-trial",
        ],
    );
    assert!(!rows(&dir)[0]["unparsed"].as_array().unwrap().is_empty());
    assert!(ok(&dir, &["probe", "compare", "shift"]).contains("signatures incomplete"));
    assert!(ok(&dir, &["verify", "all"]).contains("signatures incomplete"));
    ok(
        &dir,
        &[
            "add",
            "evidence",
            "--kind",
            "encounter",
            "--shortname",
            "real-work",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--work-ref",
            "HEAD",
            "--development-style",
            "structural",
        ],
    );
    ok(
        &dir,
        &["probe", "import", "real.json", "--shortname", "real-work"],
    );
    let mut incomplete = payload.clone();
    incomplete.as_object_mut().unwrap().remove("head");
    incomplete["owners_crossed"] = serde_json::json!(1);
    incomplete["unowned"] = serde_json::json!(["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
    fs::write(dir.path().join("real.json"), incomplete.to_string()).unwrap();
    ok(
        &dir,
        &[
            "probe",
            "import",
            "real.json",
            "--shortname",
            "branch-trial",
        ],
    );
    let comparison = ok(&dir, &["probe", "compare", "shift"]);
    assert!(comparison.contains("provenance was not checked"));
    assert!(comparison.contains("owners 1 (9 files unowned)"));
}

// why: generated hooks must survive dev-shell GC, packing and moving their repository.
// catches: transient shebangs, false deletions during maintenance, and absolute hook paths.
#[test]
fn hooks_survive_maintenance_and_repository_move() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let hook = fs::read_to_string(dir.path().join(".git/hooks/reference-transaction")).unwrap();
    assert!(hook.starts_with("#!/bin/sh\n"));
    for block in ["false", "true"] {
        git(&dir, &["config", "residual.probes.blockDelete", block]);
        for args in [vec!["pack-refs", "--all"], vec!["gc", "--quiet"]] {
            let out = Command::new("git")
                .env("PATH", cli_path())
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(!String::from_utf8_lossy(&out.stderr).contains("live probe"));
        }
    }
    let moved = TempDir::new().unwrap();
    let destination = moved.path().join("moved");
    fs::rename(dir.path(), &destination).unwrap();
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(&destination)
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "moved repository lost branch protection"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("live probe"));
}

// why: renames must preserve evidence identity and reconnect through uniquely retained content.
// catches: renamed branches stop advancing pins, or equal-content evidence is guessed silently.
#[test]
fn rename_reattaches_by_content_or_explicitly() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    // Distinct retained work identifies the experiment; the shared source base cannot.
    git(&dir, &["checkout", "-q", "throwaway"]);
    assert!(hooked_commit(&dir).status.success());
    let before = fs::read(dir.path().join("residual/probes.csv")).unwrap();
    git(&dir, &["branch", "-m", "throwaway", "probe/renamed"]);
    git(&dir, &["checkout", "-q", "probe/renamed"]);
    let commit = hooked_commit(&dir);
    assert!(
        commit.status.success(),
        "{}",
        String::from_utf8_lossy(&commit.stderr)
    );
    let tip = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(
        fs::read(dir.path().join("residual/probes.csv")).unwrap(),
        before,
        "hook must defer ledger writes"
    );
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/probe/renamed");
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
    git(&dir, &["branch", "-m", "probe/renamed", "again"]);
    ok(&dir, &["probe", "rename", "branch-trial", "again"]);
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/again");
    git(&dir, &["checkout", "-q", "--detach", "HEAD"]);
    git(&dir, &["branch", "-D", "again"]);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
}

// why: equal pinned content cannot identify which experiment a renamed branch belongs to.
// catches: the hook silently assigns two historical probes to one branch.
#[test]
fn ambiguous_rename_requires_explicit_choice() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "second",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--git-ref",
            "throwaway",
            "--break-condition",
            "fail",
        ],
    );
    ok(&dir, &["generate", "hook"]);
    let old = git(&dir, &["rev-parse", "throwaway"]);
    git(&dir, &["branch", "-m", "throwaway", "probe/renamed"]);
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "work",
        ],
    );
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args([
            "update-ref",
            "refs/heads/probe/renamed",
            tip.trim(),
            old.trim(),
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ambiguous retained probes"));
    assert!(rows(&dir).iter().all(|p| p["git_ref"] == "throwaway"));
    ok(&dir, &["probe", "rename", "branch-trial", "probe/renamed"]);
    assert!(rows(&dir)
        .iter()
        .any(|p| p["git_ref"] == "refs/heads/probe/renamed"));
}

// why: an atomic rename preserves its probe without being treated as a blocked delete.
// catches: explicit delete/create transactions lose their association in block mode.
#[test]
fn atomic_reference_rename_preserves_probe() {
    use std::io::Write;
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["config", "residual.probes.blockDelete", "true"]);
    let oid = git(&dir, &["rev-parse", "throwaway"]);
    let mut child = Command::new("git")
        .env("PATH", cli_path())
        .args(["update-ref", "--stdin"])
        .current_dir(dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    write!(
        child.stdin.take().unwrap(),
        "start\ncreate refs/heads/probe/atomic {}\ndelete refs/heads/throwaway {}\nprepare\ncommit\n",
        oid.trim(),
        oid.trim()
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/probe/atomic");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("deleted or renamed"));
}

// why: a deleted experiment must never turn real work into a verification-exempt branch.
// catches: same-parent main/feature updates and expired probes acquiring probe privileges.
#[test]
fn detached_probes_do_not_adopt_existing_or_protected_branches() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let old = git(&dir, &["rev-parse", "HEAD"]);
    let main = git(&dir, &["symbolic-ref", "HEAD"]);
    git(&dir, &["branch", "feature/real"]);
    git(&dir, &["branch", "probe/preexisting"]);
    git(&dir, &["branch", "-D", "throwaway"]);
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "real work",
        ],
    );
    git(&dir, &["update-ref", main.trim(), tip.trim(), old.trim()]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
    assert_eq!(rows(&dir)[0]["git_ref"], "throwaway");
    git(&dir, &["update-ref", "refs/heads/feature/real", tip.trim()]);
    git(&dir, &["checkout", "-q", "feature/real"]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
    git(
        &dir,
        &[
            "update-ref",
            "refs/heads/probe/preexisting",
            tip.trim(),
            old.trim(),
        ],
    );
    git(&dir, &["checkout", "-q", "probe/preexisting"]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
    git(&dir, &["branch", "feature/new", old.trim()]);
    git(
        &dir,
        &[
            "update-ref",
            "refs/heads/feature/new",
            tip.trim(),
            old.trim(),
        ],
    );
    git(&dir, &["checkout", "-q", "feature/new"]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
    assert_eq!(rows(&dir)[0]["git_ref"], "throwaway");
}

// why: reused branch names and explicit reassignment cannot silently discard retained work.
// catches: name-based pin rewinds and protected/unrelated rename without acknowledgement.
#[test]
fn reused_branch_and_rename_preserve_retained_work() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "probe work",
        ],
    );
    git(&dir, &["update-ref", "refs/heads/throwaway", tip.trim()]);
    git(&dir, &["branch", "-D", "throwaway"]);
    git(&dir, &["branch", "throwaway", "HEAD"]);
    let update = run(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "reused",
        ],
    );
    assert!(update.status.success());
    assert!(String::from_utf8_lossy(&update.stderr).contains("keeping retained commit"));
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        tip
    );
    let main = git(&dir, &["symbolic-ref", "--short", "HEAD"]);
    assert!(
        !run(&dir, &["probe", "rename", "branch-trial", main.trim()])
            .status
            .success()
    );
    let force = ok(
        &dir,
        &["probe", "rename", "branch-trial", main.trim(), "--force"],
    );
    assert!(force.contains("retained commit") && force.contains("may become unreachable"));
    ok(
        &dir,
        &["probe", "expire", "branch-trial", "--reason", "done"],
    );
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
}

// why: generated hooks should block by default while explicit repository policy still wins.
// catches: unset policy permits deletion or a forced block loses its prefixed explanation.
#[test]
fn generated_hook_defaults_to_block_with_explicit_opt_out() {
    let dir = git_fixture();
    add_pinned(&dir);
    let generated = run(&dir, &["generate", "hook"]);
    assert!(generated.status.success());
    let blocked = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("residual: blocked"));
    git(
        &dir,
        &[
            "-c",
            "residual.probes.blockDelete=false",
            "branch",
            "-D",
            "throwaway",
        ],
    );
}

// why: the producer's committed envelope is a portable contract independent of local tools.
// catches: unsupported report fields hidden by a machine-local live-test skip.
#[test]
fn checked_in_checkset_envelope_is_a_portable_contract() {
    let dir = fixture();
    add(&dir, "contract", "pilot");
    let report = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/checkset/syntax-error.json");
    ok(
        &dir,
        &[
            "probe",
            "import",
            report.to_str().unwrap(),
            "--shortname",
            "contract",
            "--force",
        ],
    );
    let p = rows(&dir).remove(0);
    assert_eq!(p["cost"]["files_changed"], 1);
    assert_eq!(p["cost"]["modules_touched"], 1);
    assert!(p["cost"]["signatures_changed"].is_null());
    assert_eq!(p["unowned"], serde_json::json!(["broken.py"]));
    assert!(!p["unparsed"].as_array().unwrap().is_empty());
    assert!(ok(&dir, &["probe", "compare", "shift"]).contains("signatures incomplete"));
}

// why: retired evidence cannot confer hook exemptions or continue following a branch.
// catches: prefix eligibility revives expired/pruned probes and moves expired pins.
#[test]
fn expired_and_pruned_probes_do_not_skip_checks_or_follow_tips() {
    let dir = git_fixture();
    add_pinned(&dir);
    git(&dir, &["branch", "probe/old"]);
    ok(&dir, &["probe", "rename", "branch-trial", "probe/old"]);
    ok(&dir, &["generate", "hook"]);
    let pin = git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]);
    ok(
        &dir,
        &["probe", "expire", "branch-trial", "--reason", "done"],
    );
    git(&dir, &["checkout", "-q", "probe/old"]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
    let tip = git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "later",
        ],
    );
    git(&dir, &["update-ref", "refs/heads/probe/old", tip.trim()]);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        pin
    );
    ok(&dir, &["probe", "prune", "--apply"]);
    assert!(!run(&dir, &["probe", "branch-check"]).status.success());
}

// why: rewriting a known live branch retains its new work just like an ordinary commit.
// catches: ancestry-only adoption freezes the pin after amend or rebase.
#[test]
fn round4_pin_follows_real_amend_and_rebase() {
    let dir = git_fixture();
    let system = git(&dir, &["symbolic-ref", "--short", "HEAD"]);
    add_pinned(&dir);
    assert!(run(&dir, &["generate", "hook"]).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    fs::write(dir.path().join("app.rs"), "probe work\n").unwrap();
    git(&dir, &["add", "app.rs"]);
    assert!(hooked_commit(&dir).status.success());
    git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit",
            "--amend",
            "-qm",
            "amended probe work",
        ],
    );
    let amended = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        amended
    );
    git(&dir, &["checkout", "-q", system.trim()]);
    fs::write(dir.path().join("other.txt"), "system work\n").unwrap();
    git(&dir, &["add", "other.txt"]);
    assert!(hooked_commit(&dir).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "rebase",
            system.trim(),
        ],
    );
    let rebased = git(&dir, &["rev-parse", "HEAD"]);
    assert_ne!(rebased, amended);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        rebased
    );
    git(&dir, &["checkout", "-q", system.trim()]);
    git(
        &dir,
        &[
            "-c",
            "residual.probes.blockDelete=false",
            "branch",
            "-D",
            "throwaway",
        ],
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        rebased
    );
}

// why: portable Git hooks cannot infer a delete-only rename before deciding whether to block.
// catches: misleading deletion messages and a supported rename losing HEAD or pin tracking.
#[test]
fn round4_blocked_git_rename_has_a_working_one_command_alternative() {
    for packed in [false, true] {
        for checked_out in [false, true] {
            let dir = git_fixture();
            add_pinned(&dir);
            assert!(run(&dir, &["generate", "hook"]).status.success());
            if checked_out {
                git(&dir, &["checkout", "-q", "throwaway"]);
            }
            let head = git(&dir, &["symbolic-ref", "HEAD"]);
            if packed {
                git(&dir, &["pack-refs", "--all"]);
            }
            let refused = Command::new("git")
                .env("PATH", cli_path())
                .args(["branch", "-m", "throwaway", "probe/renamed"])
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(!refused.status.success());
            let warning = String::from_utf8_lossy(&refused.stderr);
            assert!(
                warning.contains("residual probe rename branch-trial"),
                "{warning}"
            );
            assert!(!warning.contains("was deleted or renamed"), "{warning}");
            let renamed = ok(&dir, &["probe", "rename", "branch-trial", "probe/renamed"]);
            assert!(!renamed.contains("blocked"));
            assert!(
                Command::new("git")
                    .args(["show-ref", "--verify", "--quiet", "refs/heads/throwaway"])
                    .current_dir(dir.path())
                    .status()
                    .unwrap()
                    .code()
                    == Some(1)
            );
            assert_eq!(
                git(&dir, &["symbolic-ref", "HEAD"]).trim(),
                if checked_out {
                    "refs/heads/probe/renamed"
                } else {
                    head.trim()
                }
            );
            git(&dir, &["checkout", "-q", "probe/renamed"]);
            assert!(hooked_commit(&dir).status.success());
            assert_eq!(
                git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
                git(&dir, &["rev-parse", "HEAD"])
            );
        }
    }
}

// why: a rejected ref transaction must not change eligibility of unrelated probe branches.
// catches: prepared snapshots leaking through abort or a later authorized evidence save.
#[test]
fn round4_blocked_delete_preserves_prefix_exemptions() {
    let dir = git_fixture();
    add_pinned(&dir);
    git(&dir, &["branch", "probe/unrecorded"]);
    assert!(run(&dir, &["generate", "hook"]).status.success());
    let blocked = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "branch-trial",
            "--notes",
            "still live",
        ],
    );
    git(&dir, &["checkout", "-q", "probe/unrecorded"]);
    assert!(run(&dir, &["probe", "branch-check"]).status.success());
}

// why: contention cannot bypass confirmed deletion protection or block unrelated Git operations.
// catches: try_lock fails open in block mode or fails closed for commits and other branches.
#[test]
fn round4_index_contention_blocks_only_live_probe_deletion() {
    let dir = git_fixture();
    add_pinned(&dir);
    assert!(run(&dir, &["generate", "hook"]).status.success());
    git(&dir, &["branch", "unrelated"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let blocked = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("index busy"));
    git(&dir, &["show-ref", "--verify", "refs/heads/throwaway"]);
    git(&dir, &["branch", "-D", "unrelated"]);
    assert!(hooked_commit(&dir).status.success());
    git(&dir, &["pack-refs", "--all"]);
    git(
        &dir,
        &[
            "-c",
            "residual.probes.blockDelete=false",
            "branch",
            "-D",
            "throwaway",
        ],
    );
    lock.unlock().unwrap();
}

// why: equal initial content is not proof that a new experiment is a renamed old experiment.
// catches: a deleted zero-work probe adopting an unrelated probe branch; silent same-name restore.
#[test]
fn round4_detach_identity_requires_content_or_explicit_intent() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let pin = git(&dir, &["rev-parse", "throwaway"]);
    git(&dir, &["branch", "-D", "throwaway"]);
    git(&dir, &["checkout", "-qb", "probe/unrelated", pin.trim()]);
    let commit = hooked_commit(&dir);
    assert!(commit.status.success());
    assert_eq!(rows(&dir)[0]["git_ref"], "throwaway");
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        pin
    );
}

// why: pruning the last evidence should remove residual startup from ordinary Git hooks.
// catches: retained tombstones defeating the generated shell fast path.
#[test]
fn round4_pruned_index_does_not_start_residual() {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    ok(
        &dir,
        &["probe", "expire", "branch-trial", "--reason", "done"],
    );
    ok(&dir, &["probe", "prune", "--apply"]);
    let bin = dir.path().join("fake-bin");
    fs::create_dir(&bin).unwrap();
    let marker = dir.path().join("residual-started");
    fs::write(
        bin.join("residual"),
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(bin.join("residual"), fs::Permissions::from_mode(0o755)).unwrap();
    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let mut child = Command::new(dir.path().join(".git/hooks/reference-transaction"))
        .env("PATH", std::env::join_paths(paths).unwrap())
        .arg("prepared")
        .current_dir(dir.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{} {} refs/heads/unrelated",
        "1".repeat(40),
        "0".repeat(40)
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
    assert!(!marker.exists());
}

// why: a misspelled destination is a correctable user error rather than a Git diagnostic.
// catches: raw ambiguous-revision errors escaping probe rename.
#[test]
fn round4_missing_rename_branch_is_actionable() {
    let dir = git_fixture();
    add_pinned(&dir);
    let out = run(&dir, &["probe", "rename", "branch-trial", "nosuch"]);
    // A missing destination is created when the current branch is still present.
    let moved = out.status.success();
    git(
        &dir,
        &["branch", "-D", if moved { "nosuch" } else { "throwaway" }],
    );
    let out = run(&dir, &["probe", "rename", "branch-trial", "missing-too"]);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        error.contains("missing-too") && error.contains("create the branch"),
        "{error}"
    );
    assert!(!error.contains("fatal:"), "{error}");
}

// why: recreating the known ref at its pin is explicit content-preserving restoration.
// catches: a restored branch silently remaining detached and losing later work.
#[test]
fn round4_same_name_restoration_is_announced() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let pin = git(&dir, &["rev-parse", "throwaway"]);
    git(&dir, &["branch", "-D", "throwaway"]);
    let restored = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "throwaway", pin.trim()])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(restored.status.success());
    assert!(String::from_utf8_lossy(&restored.stderr).contains("reattached probe branch-trial"));
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/throwaway");
}

// why: rebase rewrites ancestry while preserving the identity of the recorded branch.
// catches: ref continuity being rejected because the rebased commit is not a descendant.
#[test]
fn round4_pin_follows_real_rebase_independently() {
    let dir = git_fixture();
    let system = git(&dir, &["symbolic-ref", "--short", "HEAD"]);
    add_pinned(&dir);
    assert!(run(&dir, &["generate", "hook"]).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    fs::write(dir.path().join("app.rs"), "probe work\n").unwrap();
    git(&dir, &["add", "app.rs"]);
    assert!(hooked_commit(&dir).status.success());
    let original = git(&dir, &["rev-parse", "HEAD"]);
    git(&dir, &["checkout", "-q", system.trim()]);
    fs::write(dir.path().join("other.txt"), "system work\n").unwrap();
    git(&dir, &["add", "other.txt"]);
    assert!(hooked_commit(&dir).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    git(
        &dir,
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "rebase",
            system.trim(),
        ],
    );
    let rebased = git(&dir, &["rev-parse", "HEAD"]);
    assert_ne!(rebased, original);
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        rebased
    );
}

// why: a committed rewrite must wait out a short index mutation instead of losing continuity.
// catches: a single skipped amend permanently freezes its retained pin.
#[test]
fn round5_committed_amend_waits_for_index_lock() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["checkout", "-q", "throwaway"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let child = Command::new("git")
        .env("PATH", cli_path())
        .args([
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit",
            "--amend",
            "--allow-empty",
            "-qm",
            "rewritten",
        ])
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(250));
    lock.unlock().unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
        git(&dir, &["rev-parse", "throwaway"])
    );
}

// why: linked worktrees serialize only their small index updates, not their whole Git operation.
// catches: concurrent amend transactions skipping the committed pin follow.
#[test]
fn round5_two_worktrees_amend_25_times_without_freezing_pins() {
    let dir = git_fixture();
    add_pinned(&dir);
    let linked = dir.path().join("linked");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-qb",
            "probe/two",
            linked.to_str().unwrap(),
        ],
    );
    ok(
        &dir,
        &[
            "add",
            "probe",
            "--shortname",
            "second",
            "--stressor",
            "shift",
            "--system",
            "pilot",
            "--git-ref",
            "probe/two",
            "--break-condition",
            "fail",
        ],
    );
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["checkout", "-q", "throwaway"]);
    std::thread::scope(|scope| {
        for path in [dir.path(), linked.as_path()] {
            scope.spawn(move || {
                for i in 0..25 {
                    let out = Command::new("git")
                        .env("PATH", cli_path())
                        .args([
                            "-c",
                            "user.name=F",
                            "-c",
                            "user.email=f@x",
                            "commit",
                            "--amend",
                            "--allow-empty",
                            "-qm",
                            &format!("rewrite {i}"),
                        ])
                        .current_dir(path)
                        .output()
                        .unwrap();
                    assert!(
                        out.status.success(),
                        "{}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
            });
        }
    });
    for (name, branch) in [("branch-trial", "throwaway"), ("second", "probe/two")] {
        assert_eq!(
            git(
                &dir,
                &["rev-parse", &format!("refs/residual/probes/{name}")]
            ),
            git(&dir, &["rev-parse", branch])
        );
    }
}

// why: a rename should finish its index update before announcing success under contention.
// catches: branch and HEAD moving while sync fails and leaves the ledger on the old name.
#[test]
fn round5_rename_waits_for_index_lock() {
    let dir = git_fixture();
    add_pinned(&dir);
    assert!(run(&dir, &["generate", "hook"]).status.success());
    git(&dir, &["checkout", "-q", "throwaway"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_residual"))
        .env("PATH", cli_path())
        .args(["probe", "rename", "branch-trial", "probe/after"])
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(250));
    lock.unlock().unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Reattached probe"));
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/probe/after");
}

// why: forced branch replacement is an intentional update of a recorded ref even with zero OLD.
// catches: branch -f, checkout -B and switch -C leaving a pin at the discarded tip.
#[test]
fn round5_forced_branch_commands_follow_the_recorded_ref() {
    for command in [
        vec!["branch", "-f", "throwaway", "HEAD"],
        vec!["checkout", "-B", "throwaway", "HEAD"],
        vec!["switch", "-C", "throwaway", "HEAD"],
    ] {
        let dir = git_fixture();
        add_pinned(&dir);
        ok(&dir, &["generate", "hook"]);
        git(&dir, &["checkout", "-q", "throwaway"]);
        assert!(hooked_commit(&dir).status.success());
        git(&dir, &["checkout", "-q", "--detach", "HEAD~1"]);
        let target = git(&dir, &["rev-parse", "HEAD"]);
        let forced = Command::new("git")
            .env("PATH", cli_path())
            .args(&command)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(forced.status.success());
        assert!(String::from_utf8_lossy(&forced.stderr).contains("Replacing retained commit"));
        assert_eq!(
            git(&dir, &["rev-parse", "refs/residual/probes/branch-trial"]),
            target,
            "{command:?}"
        );
    }
}

// why: a rename during rebase would strand Git's original branch reference.
// catches: successful CLI rename causing rebase --continue to fail later.
#[test]
fn round5_rename_refuses_a_branch_in_rebase() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let state = dir.path().join(".git/rebase-merge");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("head-name"), "refs/heads/throwaway\n").unwrap();
    let out = run(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("rebase"));
    git(&dir, &["show-ref", "--verify", "refs/heads/throwaway"]);
}

// why: errors from multiple reference callbacks belong to one Git operation.
// catches: corrupt-index diagnostics repeating in prepared and committed phases.
#[test]
fn round5_hook_unavailable_prints_once_per_git_command() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["branch", "other"]);
    fs::write(
        dir.path().join(".git/residual-probes-index.json"),
        "[{\"retired\":false,broken",
    )
    .unwrap();
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "other"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr)
            .matches("probe hook unavailable")
            .count(),
        1
    );
}

// why: stale worktree metadata must not prevent moving a healthy probe branch.
// catches: the rebase preflight propagating rev-parse errors from a missing checkout.
#[test]
fn round6_rename_skips_missing_worktrees() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let gone = dir.path().join("gone");
    git(
        &dir,
        &["worktree", "add", "-qb", "unused", gone.to_str().unwrap()],
    );
    fs::remove_dir_all(&gone).unwrap();
    ok(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert_eq!(rows(&dir)[0]["git_ref"], "refs/heads/probe/after");
}

// why: crossing the lock timeout needs recovery advice for the successful Git amend.
// catches: generic retry advice hiding that the branch advanced without its pin.
#[test]
fn round6_amend_timeout_names_pin_recovery() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    git(&dir, &["checkout", "-q", "throwaway"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args([
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@x",
            "commit",
            "--amend",
            "--allow-empty",
            "-qm",
            "rewrite",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    lock.unlock().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("probe index busy"));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains("pin was not updated")
            && error.contains("residual probe rename branch-trial throwaway --force"),
        "{error}"
    );
}

// why: a partial rename must explain the completed branch movement and how to finish sync.
// catches: a generic busy error after the branch and HEAD were already moved.
#[test]
fn round6_rename_timeout_explains_partial_movement() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let out = run(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    lock.unlock().unwrap();
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("Reattached probe"));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains("branch already moved")
            && error.contains("re-run residual probe rename branch-trial probe/after"),
        "{error}"
    );
}

// why: temporarily unavailable checkouts still own durable symbolic HEAD metadata.
// catches: a moving rename silently stranding the registered checkout on its old branch.
#[test]
fn followup_missing_worktree_head_moves_in_admin_directory() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let linked = dir.path().join("offline");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "throwaway",
        ],
    );
    let admin = git(
        &dir,
        &[
            "-C",
            linked.to_str().unwrap(),
            "rev-parse",
            "--absolute-git-dir",
        ],
    );
    fs::remove_dir_all(&linked).unwrap();
    ok(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert_eq!(
        fs::read_to_string(std::path::Path::new(admin.trim()).join("HEAD"))
            .unwrap()
            .trim(),
        "ref: refs/heads/probe/after"
    );
}

// why: rebase state survives a checkout directory disappearing.
// catches: preflight skipping an offline worktree and breaking rebase continuation later.
#[test]
fn followup_missing_worktree_rebase_blocks_moving_rename() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let linked = dir.path().join("offline");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "throwaway",
        ],
    );
    let admin = git(
        &dir,
        &[
            "-C",
            linked.to_str().unwrap(),
            "rev-parse",
            "--absolute-git-dir",
        ],
    );
    let state = std::path::Path::new(admin.trim()).join("rebase-merge");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("head-name"), "refs/heads/throwaway\n").unwrap();
    fs::remove_dir_all(&linked).unwrap();
    let out = run(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("rebase"));
    git(&dir, &["show-ref", "--verify", "refs/heads/throwaway"]);
}

// why: timeout recovery for a successful deletion must not claim its pin failed to follow work.
// catches: zero-new events producing an irrelevant force-rename recovery command.
#[test]
fn followup_delete_timeout_keeps_cause_without_amend_recovery() {
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".git/residual-probes-index.lock"))
        .unwrap();
    lock.lock().unwrap();
    let out = Command::new("git")
        .env("PATH", cli_path())
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    lock.unlock().unwrap();
    assert!(out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("probe index busy"), "{error}");
    assert!(!error.contains("pin was not updated"), "{error}");
}

fn relative_worktrees_available() -> bool {
    let out = Command::new("git").arg("--version").output().unwrap();
    assert!(out.status.success(), "git --version failed");
    let version = String::from_utf8(out.stdout).unwrap();
    let mut parts = version.split_whitespace().nth(2).unwrap_or("").split('.');
    let major = parts.next().and_then(|v| v.parse::<u32>().ok());
    let minor = parts.next().and_then(|v| v.parse::<u32>().ok());
    if major.zip(minor).is_some_and(|v| v >= (2, 48)) {
        true
    } else {
        eprintln!(
            "SKIP: relative-path worktree test requires Git >= 2.48 (found {})",
            version.trim()
        );
        false
    }
}

// why: Git can store registered worktree backlinks relative to their admin directory.
// catches: an unavailable relative-path checkout retaining HEAD on the renamed branch's old name.
#[test]
fn relative_worktree_backlink_updates_offline_head() {
    if !relative_worktrees_available() {
        return;
    }
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let linked = dir.path().join("relative");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "--relative-paths",
            "-q",
            linked.to_str().unwrap(),
            "throwaway",
        ],
    );
    let admin = git(
        &dir,
        &[
            "-C",
            linked.to_str().unwrap(),
            "rev-parse",
            "--absolute-git-dir",
        ],
    );
    let admin = std::path::Path::new(admin.trim());
    assert!(
        std::path::Path::new(fs::read_to_string(admin.join("gitdir")).unwrap().trim())
            .is_relative()
    );
    fs::remove_dir_all(&linked).unwrap();
    ok(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert_eq!(
        fs::read_to_string(admin.join("HEAD")).unwrap().trim(),
        "ref: refs/heads/probe/after"
    );
}

// why: relative metadata must preserve rebase protection even when the checkout is absent.
// catches: the rebase preflight silently warning and proceeding through a relative backlink.
#[test]
fn relative_worktree_backlink_preserves_offline_rebase_check() {
    if !relative_worktrees_available() {
        return;
    }
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let linked = dir.path().join("relative");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "--relative-paths",
            "-q",
            linked.to_str().unwrap(),
            "throwaway",
        ],
    );
    let admin = git(
        &dir,
        &[
            "-C",
            linked.to_str().unwrap(),
            "rev-parse",
            "--absolute-git-dir",
        ],
    );
    let state = std::path::Path::new(admin.trim()).join("rebase-merge");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("head-name"), "refs/heads/throwaway\n").unwrap();
    fs::remove_dir_all(&linked).unwrap();
    let out = run(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot rename"));
    git(&dir, &["show-ref", "--verify", "refs/heads/throwaway"]);
}

// why: administrative lookup must select the registered checkout, not whichever entry is first.
// catches: an any-admin match moving another relative worktree's HEAD during probe rename.
#[test]
fn relative_worktree_second_head_is_unchanged() {
    if !relative_worktrees_available() {
        return;
    }
    let dir = git_fixture();
    add_pinned(&dir);
    ok(&dir, &["generate", "hook"]);
    let mut admins = Vec::new();
    for (name, branch) in [("relative_a", "throwaway"), ("relative_b", "other")] {
        if branch == "other" {
            git(&dir, &["branch", branch]);
        }
        let linked = dir.path().join(name);
        git(
            &dir,
            &[
                "worktree",
                "add",
                "--relative-paths",
                "-q",
                linked.to_str().unwrap(),
                branch,
            ],
        );
        let admin = git(
            &dir,
            &[
                "-C",
                linked.to_str().unwrap(),
                "rev-parse",
                "--absolute-git-dir",
            ],
        );
        admins.push((std::path::PathBuf::from(admin.trim()), branch, linked));
    }
    // Choose the target opposite the actual first directory entry, so either
    // filesystem order exposes a lookup mutant that accepts that first entry.
    let first = fs::read_dir(dir.path().join(".git/worktrees"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let target = if admins[0].0 == first { 1 } else { 0 };
    if target == 1 {
        ok(&dir, &["probe", "rename", "branch-trial", admins[1].1]);
    }
    let other = 1 - target;
    let unchanged = fs::read(admins[other].0.join("HEAD")).unwrap();
    for (_, _, linked) in &admins {
        fs::remove_dir_all(linked).unwrap();
    }
    ok(&dir, &["probe", "rename", "branch-trial", "probe/after"]);
    assert_eq!(
        fs::read_to_string(admins[target].0.join("HEAD"))
            .unwrap()
            .trim(),
        "ref: refs/heads/probe/after"
    );
    assert_eq!(fs::read(admins[other].0.join("HEAD")).unwrap(), unchanged);
}

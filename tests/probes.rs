#![allow(clippy::unwrap_used)] // fixture helpers fail fast, like the other CLI suites
use std::{fs, process::Command};
use tempfile::TempDir;

fn run(dir: &TempDir, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_residual"))
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap()
}
fn ok(dir: &TempDir, args: &[&str]) -> String {
    let mut args = args.to_vec();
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
        serde_json::json!({"files_changed":4,"modules_touched":3,"signatures_changed":2,"owners_crossed":1,"tests_broken":0})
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
    assert_eq!(ok(&dir, &["probe", "compare", "shift"]), "system\tprobe\tapproach\thits\tmisses\tover-coupling\tunmapped-paths\tunmapped-modules\tfiles_changed\tmodules_touched\tsignatures_changed\towners_crossed\ttests_broken\tverdict\tstate\tfreshness-reasons\ndesign:split\tsecond\tblind\tapi\t-\tdb\t-\t-\t2\t?\t?\t?\t?\tpending\tlive\t\npilot\tfirst\tblind\t-\tcache\tapi,db\t-\t-\t7\t?\t?\t?\t?\tpending\tlive\t\n");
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
    let suggestions = ok(&dir, &["evidence", "suggest"]);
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
    let remaining = ok(&dir, &["evidence", "suggest"]);
    assert!(!remaining.contains(oid.trim()));
    assert!(remaining.contains(shortname_oid.trim()));
}
fn git(dir: &TempDir, args: &[&str]) -> String {
    let out = Command::new("git")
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
            "retained",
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
    let pin = git(&dir, &["rev-parse", "refs/residual/probes/retained"]);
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
            "retained",
            "--verdict",
            "survives",
        ],
    );
    assert_eq!(
        git(&dir, &["rev-parse", "refs/residual/probes/retained"]),
        experiment
    );

    ok(
        &dir,
        &[
            "probe",
            "expire",
            "retained",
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
        .args(["rev-parse", "--verify", "refs/residual/probes/retained"])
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
        .args(["generate", "hook"])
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
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(deletion.status.success());
    assert!(
        String::from_utf8_lossy(&deletion.stderr).contains("retained"),
        "{}",
        String::from_utf8_lossy(&deletion.stderr)
    );
    ok(
        &dir,
        &[
            "update",
            "probe",
            "--shortname",
            "retained",
            "--notes",
            "branch deleted but evidence remains",
        ],
    );
    assert!(fs::read_to_string(dir.path().join("foreign-input"))
        .unwrap()
        .contains("refs/heads/throwaway"));
    git(
        &dir,
        &["branch", "throwaway", "refs/residual/probes/retained"],
    );
    git(&dir, &["config", "residual.probes.blockDelete", "true"]);
    let blocked = Command::new("git")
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
            "retained",
            "--reason",
            "experiment complete",
        ],
    );
    let expired = Command::new("git")
        .args(["branch", "-D", "throwaway"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(expired.status.success());
    assert!(!String::from_utf8_lossy(&expired.stderr).contains("retained"));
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
        walk.contains("Recorded stressor-walk completion") && walk.contains("unprobed"),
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

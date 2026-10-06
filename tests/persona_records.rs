#![allow(clippy::unwrap_used)] // helpers outside #[test] fns are not covered by clippy.toml
//! persona-records (provenance.csv: who proposed / approved each force and
//! which personas spoke for it) and persona-instantiation (model, vendor
//! family, standing, context) through the CLI.

use std::process::{Command, Output};
use tempfile::TempDir;

fn run(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_residual"))
        .args(args)
        .current_dir(dir.path())
        .output()
        .expect("run residual")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// stdout + stderr, for assertions that do not care which stream carries them.
fn combined(out: &Output) -> String {
    format!("{}{}", stdout(out), stderr(out))
}

fn ok(dir: &TempDir, args: &[&str]) -> Output {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "{args:?} failed: stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    out
}

fn fails(dir: &TempDir, args: &[&str]) -> Output {
    let out = run(dir, args);
    assert!(
        !out.status.success(),
        "{args:?} should have failed: stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    out
}

/// Fresh ledger with one attractor, "Stability".
fn setup() -> TempDir {
    let dir = TempDir::new().unwrap();
    ok(&dir, &["init"]);
    ok(
        &dir,
        &[
            "add",
            "attractor",
            "--name",
            "Stability",
            "--description",
            "d",
            "--positive-state",
            "ok",
            "--negative-state",
            "bad",
        ],
    );
    dir
}

fn add_persona(dir: &TempDir, name: &str) {
    ok(
        dir,
        &["add", "persona", "--name", name, "--role", "reviewer"],
    );
}

fn stressor_args<'a>(shortname: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "add",
        "stressor",
        "--description",
        "d",
        "--attractor-shortname",
        "Stability",
        "--naive-change",
        "n",
        "--shortname",
        shortname,
    ];
    args.extend_from_slice(extra);
    args
}

fn purpose_args<'a>(shortname: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "add",
        "purpose",
        "--description",
        "d",
        "--attractor-shortname",
        "Stability",
        "--feature",
        "f",
        "--shortname",
        shortname,
    ];
    args.extend_from_slice(extra);
    args
}

fn read(dir: &TempDir, rel: &str) -> String {
    std::fs::read_to_string(dir.path().join("residual").join(rel)).unwrap_or_default()
}

/// provenance.csv data rows as field vectors; empty when absent.
fn provenance_rows(dir: &TempDir) -> Vec<Vec<String>> {
    let path = dir.path().join("residual/provenance.csv");
    if !path.exists() {
        return vec![];
    }
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_path(path)
        .unwrap();
    rdr.records()
        .map(|r| r.unwrap().iter().map(|f| f.to_string()).collect())
        .collect()
}

fn provenance_row(dir: &TempDir, force_id: &str) -> Option<Vec<String>> {
    provenance_rows(dir)
        .into_iter()
        .find(|r| r.first().map(String::as_str) == Some(force_id))
}

fn row(fields: [&str; 4]) -> Vec<String> {
    fields.iter().map(|f| f.to_string()).collect()
}

fn sorted_personas(field: &str) -> Vec<String> {
    let mut v: Vec<String> = field
        .split('|')
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string())
        .collect();
    v.sort();
    v
}

// ---------------------------------------------------------------- R1 / init

#[test]
fn r1_init_creates_provenance_csv_with_header() {
    let dir = setup();
    assert_eq!(
        read(&dir, "provenance.csv"),
        "force_id,proposed_by,approved_by,personas\n"
    );
}

// ------------------------------------------------------------------- R2 add

#[test]
fn r2_add_stressor_records_provenance_row() {
    let dir = setup();
    add_persona(&dir, "alice");
    let out = ok(
        &dir,
        &stressor_args(
            "s-one",
            &[
                "--persona",
                "alice",
                "--proposed-by",
                "claude",
                "--approved-by",
                "operator",
            ],
        ),
    );
    assert_eq!(
        provenance_row(&dir, "S-01"),
        Some(row(["S-01", "claude", "operator", "alice"])),
        "rows: {:?}",
        provenance_rows(&dir)
    );
    assert!(
        !stderr(&out).contains("--proposed-by"),
        "no provenance note when --proposed-by is given, got {}",
        stderr(&out)
    );
}

#[test]
fn r2_add_stressor_accepts_repeated_persona_flag() {
    let dir = setup();
    add_persona(&dir, "alice");
    add_persona(&dir, "bob");
    ok(
        &dir,
        &stressor_args(
            "s-one",
            &[
                "--persona",
                "alice",
                "--persona",
                "bob",
                "--proposed-by",
                "claude",
            ],
        ),
    );
    let r = provenance_row(&dir, "S-01").expect("provenance row for S-01");
    assert_eq!(r[1], "claude");
    assert_eq!(sorted_personas(&r[3]), vec!["alice", "bob"], "row {r:?}");
}

#[test]
fn r2_add_purpose_records_provenance_row() {
    let dir = setup();
    add_persona(&dir, "alice");
    ok(
        &dir,
        &purpose_args(
            "p-one",
            &[
                "--persona",
                "alice",
                "--proposed-by",
                "codex",
                "--approved-by",
                "operator",
            ],
        ),
    );
    assert_eq!(
        provenance_row(&dir, "P-01"),
        Some(row(["P-01", "codex", "operator", "alice"])),
        "rows: {:?}",
        provenance_rows(&dir)
    );
}

#[test]
fn r2_unknown_persona_on_add_stressor_errors_and_writes_nothing() {
    let dir = setup();
    add_persona(&dir, "alice");
    let stressors_before = read(&dir, "stressors.csv");
    let provenance_before = read(&dir, "provenance.csv");
    let out = fails(
        &dir,
        &stressor_args(
            "s-one",
            &[
                "--persona",
                "alice",
                "--persona",
                "ghost",
                "--proposed-by",
                "claude",
            ],
        ),
    );
    assert!(
        combined(&out).contains("ghost"),
        "error must name the unknown persona, got {}",
        combined(&out)
    );
    assert_eq!(read(&dir, "stressors.csv"), stressors_before);
    assert_eq!(read(&dir, "provenance.csv"), provenance_before);
    assert!(provenance_rows(&dir).is_empty());
}

#[test]
fn r2_unknown_persona_on_add_purpose_errors_and_writes_nothing() {
    let dir = setup();
    let purposes_before = read(&dir, "purposes.csv");
    let provenance_before = read(&dir, "provenance.csv");
    let out = fails(
        &dir,
        &purpose_args("p-one", &["--persona", "ghost", "--proposed-by", "claude"]),
    );
    assert!(
        combined(&out).contains("ghost"),
        "error must name the unknown persona, got {}",
        combined(&out)
    );
    assert_eq!(read(&dir, "purposes.csv"), purposes_before);
    assert_eq!(read(&dir, "provenance.csv"), provenance_before);
}

#[test]
fn r2_missing_proposed_by_succeeds_with_empty_proposer_and_a_note() {
    let dir = setup();
    let out = ok(&dir, &stressor_args("s-one", &[]));
    assert_eq!(
        provenance_row(&dir, "S-01"),
        Some(row(["S-01", "", "", ""])),
        "rows: {:?}",
        provenance_rows(&dir)
    );
    assert!(
        stderr(&out).contains("--proposed-by"),
        "stderr must say provenance was not recorded and name --proposed-by, got {}",
        stderr(&out)
    );
}

#[test]
fn r2_missing_proposed_by_note_also_applies_to_purposes() {
    let dir = setup();
    let out = ok(&dir, &purpose_args("p-one", &["--approved-by", "operator"]));
    assert_eq!(
        provenance_row(&dir, "P-01"),
        Some(row(["P-01", "", "operator", ""]))
    );
    assert!(
        stderr(&out).contains("--proposed-by"),
        "got {}",
        stderr(&out)
    );
}

// ---------------------------------------------------------- R3 update provenance

fn setup_with_one_recorded_force() -> TempDir {
    let dir = setup();
    add_persona(&dir, "alice");
    add_persona(&dir, "bob");
    ok(&dir, &stressor_args("s-one", &[]));
    dir
}

#[test]
fn r3_update_provenance_by_force_id() {
    let dir = setup_with_one_recorded_force();
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "S-01",
            "--proposed-by",
            "claude",
            "--approved-by",
            "operator",
            "--persona",
            "alice",
        ],
    );
    assert_eq!(
        provenance_row(&dir, "S-01"),
        Some(row(["S-01", "claude", "operator", "alice"]))
    );
}

#[test]
fn r3_update_provenance_by_shortname() {
    let dir = setup_with_one_recorded_force();
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "s-one",
            "--proposed-by",
            "codex",
        ],
    );
    let r = provenance_row(&dir, "S-01").expect("row for S-01");
    assert_eq!(r[1], "codex", "row {r:?}");
}

#[test]
fn r3_update_provenance_changes_only_given_fields_and_persona_replaces_list() {
    let dir = setup_with_one_recorded_force();
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "S-01",
            "--proposed-by",
            "claude",
            "--approved-by",
            "operator",
            "--persona",
            "alice",
        ],
    );
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "S-01",
            "--approved-by",
            "reviewer",
        ],
    );
    assert_eq!(
        provenance_row(&dir, "S-01"),
        Some(row(["S-01", "claude", "reviewer", "alice"])),
        "unspecified fields must be unchanged"
    );
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "S-01",
            "--persona",
            "bob",
        ],
    );
    assert_eq!(
        provenance_row(&dir, "S-01"),
        Some(row(["S-01", "claude", "reviewer", "bob"])),
        "--persona replaces the list"
    );
    assert_eq!(
        provenance_rows(&dir).len(),
        1,
        "update must not duplicate the row"
    );
}

#[test]
fn r3_unknown_force_errors_and_writes_nothing() {
    let dir = setup_with_one_recorded_force();
    let before = read(&dir, "provenance.csv");
    let out = fails(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "no-such-force",
            "--proposed-by",
            "claude",
        ],
    );
    assert!(
        combined(&out).contains("no-such-force"),
        "error must name the unknown force, got {}",
        combined(&out)
    );
    assert_eq!(read(&dir, "provenance.csv"), before);
}

#[test]
fn r3_unknown_persona_errors_and_writes_nothing() {
    let dir = setup_with_one_recorded_force();
    let before = read(&dir, "provenance.csv");
    let out = fails(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "S-01",
            "--proposed-by",
            "claude",
            "--persona",
            "ghost",
        ],
    );
    assert!(
        combined(&out).contains("ghost"),
        "error must name the unknown persona, got {}",
        combined(&out)
    );
    assert_eq!(read(&dir, "provenance.csv"), before);
}

// -------------------------------------------------------------- R4 list personas

#[test]
fn r4_list_personas_shows_forces_attributed_in_provenance() {
    let dir = setup();
    add_persona(&dir, "alice");
    add_persona(&dir, "bob");
    ok(
        &dir,
        &stressor_args("s-one", &["--persona", "alice", "--proposed-by", "claude"]),
    );
    ok(
        &dir,
        &stressor_args("s-two", &["--persona", "bob", "--proposed-by", "claude"]),
    );
    ok(
        &dir,
        &stressor_args(
            "s-three",
            &["--persona", "alice", "--proposed-by", "claude"],
        ),
    );
    let listing = stdout(&ok(&dir, &["list", "personas"]));
    let alice = listing
        .lines()
        .find(|l| l.contains("alice"))
        .unwrap_or_else(|| panic!("no alice line in {listing}"));
    assert!(alice.contains("forces: S-01, S-03"), "got {alice}");
    let bob = listing
        .lines()
        .find(|l| l.contains("bob"))
        .unwrap_or_else(|| panic!("no bob line in {listing}"));
    assert!(bob.contains("forces: S-02"), "got {bob}");
}

#[test]
fn r4_list_personas_ignores_legacy_front_matter_stressor_ids() {
    let dir = setup();
    add_persona(&dir, "alice");
    ok(
        &dir,
        &stressor_args("s-one", &["--persona", "alice", "--proposed-by", "claude"]),
    );
    ok(&dir, &stressor_args("s-two", &["--proposed-by", "claude"]));
    // Stale front-matter link to S-02; provenance says alice spoke for S-01 only.
    std::fs::write(
        dir.path().join("residual/personas/alice.md"),
        "---\nrole: \"reviewer\"\nconcerns: \"\"\ndesires: \"\"\nstressor_ids:\n  - \"S-02\"\n---\n",
    )
    .unwrap();
    let listing = stdout(&ok(&dir, &["list", "personas"]));
    let alice = listing
        .lines()
        .find(|l| l.contains("alice"))
        .unwrap_or_else(|| panic!("no alice line in {listing}"));
    assert!(alice.contains("forces: S-01"), "got {alice}");
    assert!(!alice.contains("S-02"), "got {alice}");
}

// ----------------------------------------------------- R5 front matter

#[test]
fn r5_add_and_update_persona_write_no_stressor_ids() {
    let dir = setup();
    add_persona(&dir, "alice");
    let created = read(&dir, "personas/alice.md");
    assert!(
        created.contains("reviewer"),
        "role must be written: {created}"
    );
    assert!(
        !created.contains("stressor_ids"),
        "new persona must not carry stressor_ids, got {created}"
    );
    std::fs::write(
        dir.path().join("residual/personas/alice.md"),
        "---\nrole: \"reviewer\"\nconcerns: \"\"\ndesires: \"\"\nstressor_ids:\n  - \"S-01\"\n---\n",
    )
    .unwrap();
    // `--force` accepts the hand edit above as the new session baseline.
    ok(
        &dir,
        &[
            "update", "--force", "persona", "--name", "alice", "--role", "senior",
        ],
    );
    let updated = read(&dir, "personas/alice.md");
    assert!(
        updated.contains("senior"),
        "role must be updated: {updated}"
    );
    assert!(
        !updated.contains("stressor_ids"),
        "updated persona must drop stressor_ids, got {updated}"
    );
}

// ----------------------------------------------------- R6 migrate provenance

fn legacy_persona(dir: &TempDir, name: &str, ids: &[&str]) {
    let list: String = ids.iter().map(|id| format!("  - \"{id}\"\n")).collect();
    std::fs::create_dir_all(dir.path().join("residual/personas")).unwrap();
    std::fs::write(
        dir.path().join(format!("residual/personas/{name}.md")),
        format!(
            "---\nrole: \"engineer\"\nconcerns: \"c\"\ndesires: \"d\"\nstressor_ids:\n{list}---\n"
        ),
    )
    .unwrap();
}

/// Ledger with forces S-01, S-02, P-01 and legacy personas alice (S-01, S-02)
/// and bob (S-01, S-02), plus an existing provenance row for S-02.
fn legacy_ledger() -> TempDir {
    let dir = setup();
    ok(&dir, &stressor_args("s-one", &["--proposed-by", "claude"]));
    ok(&dir, &stressor_args("s-two", &["--proposed-by", "claude"]));
    ok(&dir, &purpose_args("p-one", &["--proposed-by", "claude"]));
    legacy_persona(&dir, "alice", &["S-01", "S-02"]);
    legacy_persona(&dir, "bob", &["S-01", "S-02"]);
    // Pre-migration state: no rows for S-01 and P-01; S-02 already recorded.
    std::fs::write(
        dir.path().join("residual/provenance.csv"),
        "force_id,proposed_by,approved_by,personas\nS-02,claude,,alice\n",
    )
    .unwrap();
    dir
}

#[test]
fn r6_without_history_scanned_prints_entire_guidance_and_writes_nothing() {
    let dir = legacy_ledger();
    let provenance_before = read(&dir, "provenance.csv");
    let alice_before = read(&dir, "personas/alice.md");
    let out = fails(&dir, &["migrate", "--force", "provenance"]);
    let text = combined(&out).to_lowercase();
    assert!(
        text.contains("entire"),
        "guidance must mention entire, got {text}"
    );
    assert!(
        text.contains("residual update provenance"),
        "guidance must name the recording command, got {text}"
    );
    assert!(
        text.contains("agent"),
        "guidance must address an agent running the migration, got {text}"
    );
    assert!(
        text.contains("--history-scanned"),
        "guidance must say how to proceed once scanned, got {text}"
    );
    assert_eq!(read(&dir, "provenance.csv"), provenance_before);
    assert_eq!(read(&dir, "personas/alice.md"), alice_before);
}

#[test]
fn r6_history_scanned_backfills_missing_rows_from_legacy_persona_links() {
    let dir = legacy_ledger();
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    let s01 = provenance_row(&dir, "S-01").expect("S-01 backfilled");
    assert_eq!(s01[1], "", "proposed_by stays empty, row {s01:?}");
    assert_eq!(s01[2], "operator", "row {s01:?}");
    assert_eq!(
        sorted_personas(&s01[3]),
        vec!["alice", "bob"],
        "row {s01:?}"
    );
    let p01 = provenance_row(&dir, "P-01").expect("P-01 backfilled");
    assert_eq!(p01, row(["P-01", "", "operator", ""]));
}

#[test]
fn r6_history_scanned_leaves_existing_rows_untouched() {
    let dir = legacy_ledger();
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    assert_eq!(
        provenance_row(&dir, "S-02"),
        Some(row(["S-02", "claude", "", "alice"])),
        "bob's legacy link and the operator default must not touch an existing row"
    );
}

#[test]
fn r6_history_scanned_strips_stressor_ids_from_persona_files() {
    let dir = legacy_ledger();
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    for name in ["alice", "bob"] {
        let text = read(&dir, &format!("personas/{name}.md"));
        assert!(!text.contains("stressor_ids"), "{name}: {text}");
        assert!(text.contains("engineer"), "{name} keeps its role: {text}");
    }
}

#[test]
fn r6_migrated_ledger_passes_verify_all() {
    let dir = legacy_ledger();
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    ok(&dir, &["verify", "all"]);
}

#[test]
fn r6_history_scanned_is_idempotent() {
    let dir = legacy_ledger();
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    let csv_once = read(&dir, "provenance.csv");
    let alice_once = read(&dir, "personas/alice.md");
    let bob_once = read(&dir, "personas/bob.md");
    ok(
        &dir,
        &["migrate", "--force", "provenance", "--history-scanned"],
    );
    assert_eq!(read(&dir, "provenance.csv"), csv_once);
    assert_eq!(read(&dir, "personas/alice.md"), alice_once);
    assert_eq!(read(&dir, "personas/bob.md"), bob_once);
    assert!(
        csv_once.contains("S-01"),
        "first run must have written rows"
    );
}

// ----------------------------------------------------------- R7 verify links

#[test]
fn r7_verify_all_fails_on_provenance_row_for_missing_force() {
    let dir = setup();
    ok(&dir, &stressor_args("s-one", &["--proposed-by", "claude"]));
    ok(&dir, &["verify", "all"]);
    std::fs::write(
        dir.path().join("residual/provenance.csv"),
        "force_id,proposed_by,approved_by,personas\nS-01,claude,operator,\nS-99,claude,operator,\n",
    )
    .unwrap();
    let out = fails(&dir, &["verify", "all"]);
    let text = combined(&out);
    assert!(text.contains("S-99"), "got {text}");
    assert!(text.contains("provenance"), "got {text}");
}

#[test]
fn r7_verify_all_fails_on_provenance_row_for_missing_persona() {
    let dir = setup();
    add_persona(&dir, "alice");
    ok(
        &dir,
        &stressor_args("s-one", &["--persona", "alice", "--proposed-by", "claude"]),
    );
    ok(&dir, &["verify", "all"]);
    std::fs::write(
        dir.path().join("residual/provenance.csv"),
        "force_id,proposed_by,approved_by,personas\nS-01,claude,operator,alice|ghost\n",
    )
    .unwrap();
    let out = fails(&dir, &["verify", "all"]);
    let text = combined(&out);
    assert!(text.contains("S-01"), "got {text}");
    assert!(text.contains("ghost"), "got {text}");
    assert!(text.contains("provenance"), "got {text}");
}

// ------------------------------------------------------------- R8 skill data

#[test]
fn r8_skill_data_walks_report_forces_without_a_recorded_proposer() {
    let dir = setup();
    ok(&dir, &stressor_args("s-one", &["--proposed-by", "claude"]));
    ok(&dir, &stressor_args("s-two", &[]));
    ok(&dir, &purpose_args("p-one", &[]));
    for skill in ["stressor-walk", "purpose-walk"] {
        let data = stdout(&ok(&dir, &["skill", "data", skill]));
        assert!(data.contains("## Provenance"), "{skill}: {data}");
        assert!(
            data.contains("2 forces have no recorded proposer"),
            "{skill}: {data}"
        );
    }
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "s-two",
            "--proposed-by",
            "codex",
        ],
    );
    ok(
        &dir,
        &[
            "update",
            "provenance",
            "--force",
            "p-one",
            "--proposed-by",
            "codex",
        ],
    );
    let data = stdout(&ok(&dir, &["skill", "data", "stressor-walk"]));
    assert!(!data.contains("## Provenance"), "got {data}");
}

// ------------------------------------------------- I1 persona instantiation

#[test]
fn i1_add_persona_stores_instantiation_fields() {
    let dir = setup();
    ok(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "carol",
            "--role",
            "reviewer",
            "--model",
            "opus",
            "--vendor-family",
            "anthropic",
            "--standing",
            "devil's-advocate",
            "--context",
            "isolated",
        ],
    );
    let text = read(&dir, "personas/carol.md");
    for needle in ["opus", "anthropic", "devil's-advocate", "isolated"] {
        assert!(
            text.contains(needle),
            "persona file missing {needle}: {text}"
        );
    }
    // The values must be readable back through the skill data table.
    let data = stdout(&ok(&dir, &["skill", "data", "stressor-walk"]));
    assert!(
        data.contains("| carol | opus | anthropic | devil's-advocate | isolated |"),
        "got {data}"
    );
}

#[test]
fn i1_update_persona_changes_only_given_instantiation_fields() {
    let dir = setup();
    ok(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "carol",
            "--role",
            "reviewer",
            "--model",
            "opus",
            "--vendor-family",
            "anthropic",
            "--standing",
            "skeptic",
            "--context",
            "isolated",
        ],
    );
    ok(
        &dir,
        &[
            "update",
            "persona",
            "--name",
            "carol",
            "--model",
            "gpt-5",
            "--context",
            "inline",
        ],
    );
    let data = stdout(&ok(&dir, &["skill", "data", "stressor-walk"]));
    assert!(
        data.contains("| carol | gpt-5 | anthropic | skeptic | inline |"),
        "got {data}"
    );
}

#[test]
fn i1_add_persona_rejects_invalid_context_with_no_write() {
    let dir = setup();
    let out = fails(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "carol",
            "--role",
            "reviewer",
            "--context",
            "sideways",
        ],
    );
    let text = combined(&out);
    assert!(
        text.contains("isolated") && text.contains("inline"),
        "got {text}"
    );
    assert!(
        !dir.path().join("residual/personas/carol.md").exists(),
        "no persona file on rejected context"
    );
}

#[test]
fn i1_update_persona_rejects_invalid_context_with_no_write() {
    let dir = setup();
    ok(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "carol",
            "--role",
            "reviewer",
            "--context",
            "inline",
        ],
    );
    let before = read(&dir, "personas/carol.md");
    let out = fails(
        &dir,
        &[
            "update",
            "persona",
            "--name",
            "carol",
            "--context",
            "sideways",
            "--role",
            "changed",
        ],
    );
    assert!(
        combined(&out).contains("isolated"),
        "got {}",
        combined(&out)
    );
    assert_eq!(read(&dir, "personas/carol.md"), before);
}

// ------------------------------------------------ I2 monoculture warning

#[test]
fn i2_verify_all_warns_on_single_vendor_family_but_still_succeeds() {
    let dir = setup();
    for (name, family) in [("alice", "anthropic"), ("bob", "openai")] {
        ok(
            &dir,
            &[
                "add",
                "persona",
                "--name",
                name,
                "--role",
                "r",
                "--vendor-family",
                family,
            ],
        );
    }
    let mixed = combined(&ok(&dir, &["verify", "all"])).to_lowercase();
    assert!(
        !mixed.contains("ai-model-monoculture") && !mixed.contains("vendor family"),
        "differing families must not warn, got {mixed}"
    );
    ok(
        &dir,
        &[
            "update",
            "persona",
            "--name",
            "bob",
            "--vendor-family",
            "anthropic",
        ],
    );
    let mono = combined(&ok(&dir, &["verify", "all"]));
    assert!(mono.contains("WARNING"), "got {mono}");
    let lower = mono.to_lowercase();
    assert!(
        lower.contains("ai-model-monoculture") || lower.contains("vendor family"),
        "got {mono}"
    );
}

#[test]
fn i2_verify_all_does_not_warn_with_fewer_than_two_families_set() {
    let dir = setup();
    ok(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "alice",
            "--role",
            "r",
            "--vendor-family",
            "anthropic",
        ],
    );
    ok(&dir, &["add", "persona", "--name", "bob", "--role", "r"]);
    let one = combined(&ok(&dir, &["verify", "all"])).to_lowercase();
    assert!(!one.contains("ai-model-monoculture"), "got {one}");
    // Positive control so a build that never warns cannot pass.
    ok(
        &dir,
        &[
            "update",
            "persona",
            "--name",
            "bob",
            "--vendor-family",
            "anthropic",
        ],
    );
    let two = combined(&ok(&dir, &["verify", "all"])).to_lowercase();
    assert!(
        two.contains("ai-model-monoculture") || two.contains("vendor family"),
        "got {two}"
    );
}

// -------------------------------------------- I3 skill data / I4 skill text

#[test]
fn i3_stressor_walk_data_lists_instantiation_table_and_notes() {
    let dir = setup();
    ok(
        &dir,
        &[
            "add",
            "persona",
            "--name",
            "alice",
            "--role",
            "r",
            "--model",
            "opus",
            "--vendor-family",
            "anthropic",
            "--standing",
            "skeptic",
            "--context",
            "inline",
        ],
    );
    ok(&dir, &["add", "persona", "--name", "bob", "--role", "r"]);
    let data = stdout(&ok(&dir, &["skill", "data", "stressor-walk"]));
    assert!(data.contains("## Persona instantiation"), "got {data}");
    assert!(
        data.contains("| name | model | vendor_family | standing | context |"),
        "got {data}"
    );
    assert!(
        data.contains("| alice | opus | anthropic | skeptic | inline |"),
        "got {data}"
    );
    assert!(data.contains("| bob | — | — | — | — |"), "got {data}");
    assert!(
        data.contains("devil's-advocate"),
        "no devil's-advocate note: {data}"
    );
    assert!(
        data.contains("isolated subagent"),
        "no isolation note: {data}"
    );
}

#[test]
fn i4_skill_show_stressor_walk_prescribes_isolated_staged_personas() {
    let dir = setup();
    let text = stdout(&ok(&dir, &["skill", "show", "stressor-walk"]));
    for needle in [
        "isolated subagent",
        "handled/unhandled",
        "devil's-advocate",
        "--persona",
    ] {
        assert!(text.contains(needle), "stressor-walk must mention {needle}");
    }
}

#[test]
fn i4_skill_show_purpose_walk_prescribes_isolated_personas() {
    let dir = setup();
    let text = stdout(&ok(&dir, &["skill", "show", "purpose-walk"]));
    for needle in ["isolated subagent", "devil's-advocate", "--persona"] {
        assert!(text.contains(needle), "purpose-walk must mention {needle}");
    }
}

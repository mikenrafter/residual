#![allow(clippy::unwrap_used)] // helpers outside #[test] fns are not covered by clippy.toml
//! P-35 attractor-pairing — pairings.csv through the CLI: add, list, update,
//! remove, guards, and verify integrity.

use std::process::{Command, Output};
use tempfile::TempDir;

const DIMENSION: &str = "machine capability relative to the operator";

fn run(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_residual"))
        .args(args)
        .current_dir(dir.path())
        .output()
        .expect("run residual")
}

fn ok(dir: &TempDir, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "{args:?} failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn add_attractor(dir: &TempDir, name: &str) {
    ok(
        dir,
        &[
            "add",
            "attractor",
            "--name",
            name,
            "--description",
            "d",
            "--positive-state",
            "ok",
            "--negative-state",
            "bad",
        ],
    );
}

/// Fresh ledger: A-01 Powerful Model Availability, A-02 Decision Ownership,
/// A-03 Context Window.
fn setup() -> TempDir {
    let dir = TempDir::new().unwrap();
    ok(&dir, &["init"]);
    add_attractor(&dir, "Powerful Model Availability");
    add_attractor(&dir, "Decision Ownership");
    add_attractor(&dir, "Context Window");
    dir
}

fn add_first_pairing(dir: &TempDir) {
    ok(
        dir,
        &[
            "add",
            "pairing",
            "--dimension",
            DIMENSION,
            "--north",
            "Decision Ownership",
            "--south",
            "Powerful Model Availability",
        ],
    );
}

fn pairings_csv(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join("residual/pairings.csv")).unwrap_or_default()
}

#[test]
fn add_pairing_accepts_attractor_names_and_ids() {
    let dir = setup();
    let stdout = ok(
        &dir,
        &[
            "add",
            "pairing",
            "--dimension",
            DIMENSION,
            "--north",
            "Decision Ownership",
            "--south",
            "A-01",
        ],
    );
    assert!(stdout.contains("AP-01"), "got {stdout}");
    assert!(
        pairings_csv(&dir).contains(&format!("AP-01,{DIMENSION},A-02,A-01")),
        "got {}",
        pairings_csv(&dir)
    );
}

#[test]
fn list_pairings_shows_pole_with_dimension() {
    let dir = setup();
    add_first_pairing(&dir);
    let stdout = ok(&dir, &["list", "pairings"]);
    assert!(
        stdout.contains(&format!(
            "AP-01  {DIMENSION}  north: A-02 Decision Ownership · south: A-01 Powerful Model Availability"
        )),
        "got {stdout}"
    );
}

#[test]
fn list_pairings_empty_says_so() {
    let dir = setup();
    let stdout = ok(&dir, &["list", "pairings"]);
    assert!(stdout.contains("No pairings."), "got {stdout}");
}

#[test]
fn add_pairing_rejects_already_paired_attractor_naming_existing_pairing() {
    let dir = setup();
    add_first_pairing(&dir);
    let before = pairings_csv(&dir);
    let out = run(
        &dir,
        &[
            "add",
            "pairing",
            "--dimension",
            "other axis",
            "--north",
            "Context Window",
            "--south",
            "Decision Ownership",
        ],
    );
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("AP-01"), "got {stderr}");
    assert_eq!(pairings_csv(&dir), before);
}

#[test]
fn update_pairing_changes_dimension() {
    let dir = setup();
    add_first_pairing(&dir);
    ok(
        &dir,
        &[
            "update",
            "pairing",
            "--id",
            "AP-01",
            "--dimension",
            "operator reach",
        ],
    );
    assert!(
        pairings_csv(&dir).contains("AP-01,operator reach,A-02,A-01"),
        "got {}",
        pairings_csv(&dir)
    );
}

#[test]
fn update_pairing_accepts_attractor_name_for_pole() {
    let dir = setup();
    add_first_pairing(&dir);
    ok(
        &dir,
        &[
            "update",
            "pairing",
            "--id",
            "AP-01",
            "--north",
            "Context Window",
        ],
    );
    assert!(
        pairings_csv(&dir).contains(&format!("AP-01,{DIMENSION},A-03,A-01")),
        "got {}",
        pairings_csv(&dir)
    );
}

#[test]
fn remove_pairing_deletes_it() {
    let dir = setup();
    add_first_pairing(&dir);
    ok(&dir, &["remove", "pairing", "--id", "AP-01"]);
    assert!(
        !pairings_csv(&dir).contains("AP-01"),
        "got {}",
        pairings_csv(&dir)
    );
}

#[test]
fn update_attractor_on_paired_attractor_reports_pairing() {
    let dir = setup();
    add_first_pairing(&dir);
    let stdout = ok(
        &dir,
        &[
            "update",
            "attractor",
            "--id",
            "A-01",
            "--description",
            "new",
        ],
    );
    assert!(stdout.contains("south"), "got {stdout}");
    assert!(stdout.contains("AP-01"), "got {stdout}");
    assert!(stdout.contains(DIMENSION), "got {stdout}");
    assert!(
        stdout.contains("Decision Ownership"),
        "partner named; got {stdout}"
    );
}

#[test]
fn update_attractor_on_unpaired_attractor_reports_nothing_about_pairing() {
    let dir = setup();
    add_first_pairing(&dir);
    let stdout = ok(
        &dir,
        &[
            "update",
            "attractor",
            "--id",
            "A-03",
            "--description",
            "new",
        ],
    );
    assert!(!stdout.contains("AP-"), "got {stdout}");
}

#[test]
fn verify_all_fails_on_hand_edited_orphan_pairing() {
    let dir = setup();
    ok(&dir, &["verify", "all"]);
    std::fs::write(
        dir.path().join("residual/pairings.csv"),
        format!(
            "id,dimension,north_attractor_id,south_attractor_id\nAP-01,{DIMENSION},A-02,A-99\n"
        ),
    )
    .unwrap();
    let out = run(&dir, &["verify", "all"]);
    assert!(!out.status.success(), "orphan pairing must fail verify all");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("AP-01") && all.contains("A-99"), "got {all}");
}

// --- Slice 2: operator prompts and dismissals ---

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn add_force(dir: &TempDir, kind: &str, attractor: &str, shortname: &str) -> Output {
    let out = run(
        dir,
        &[
            "add",
            kind,
            "--description",
            "d",
            "--attractor-shortname",
            attractor,
            "--naive-change",
            "n",
            "--shortname",
            shortname,
        ],
    );
    assert!(
        out.status.success(),
        "add {kind} failed: {}",
        stderr_of(&out)
    );
    out
}

fn dismiss(dir: &TempDir, north: &str, south: &str, reason: &str) -> String {
    ok(
        dir,
        &[
            "dismiss", "pairing", "--north", north, "--south", south, "--reason", reason,
        ],
    )
}

fn dismissals_csv(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join("residual/pairing-dismissals.csv")).unwrap_or_default()
}

#[test]
fn add_attractor_notes_it_is_unpaired() {
    let dir = setup();
    let out = run(
        &dir,
        &[
            "add",
            "attractor",
            "--name",
            "Operator Attention",
            "--description",
            "d",
            "--positive-state",
            "ok",
            "--negative-state",
            "bad",
        ],
    );
    assert!(out.status.success());
    let stderr = stderr_of(&out);
    assert!(stderr.contains("unpaired"), "got {stderr}");
    assert!(stderr.contains("add pairing"), "got {stderr}");
}

#[test]
fn add_stressor_on_paired_attractor_names_opposite_pole_and_dimension() {
    let dir = setup();
    add_first_pairing(&dir);
    let out = add_force(
        &dir,
        "stressor",
        "Powerful Model Availability",
        "model-leap",
    );
    let stderr = stderr_of(&out);
    assert!(stderr.contains("north"), "got {stderr}");
    assert!(stderr.contains("A-02 Decision Ownership"), "got {stderr}");
    assert!(stderr.contains(DIMENSION), "got {stderr}");
}

#[test]
fn add_purpose_on_paired_attractor_names_opposite_pole() {
    let dir = setup();
    add_first_pairing(&dir);
    let out = add_force(&dir, "purpose", "Decision Ownership", "operator-decides");
    let stderr = stderr_of(&out);
    assert!(stderr.contains("south"), "got {stderr}");
    assert!(
        stderr.contains("A-01 Powerful Model Availability"),
        "got {stderr}"
    );
    assert!(stderr.contains(DIMENSION), "got {stderr}");
}

#[test]
fn add_stressor_on_unpaired_attractor_has_no_pole_note() {
    let dir = setup();
    add_first_pairing(&dir);
    let out = add_force(&dir, "stressor", "Context Window", "context-overflow");
    let stderr = stderr_of(&out);
    assert!(!stderr.contains("pole"), "got {stderr}");
}

#[test]
fn dismiss_pairing_records_row() {
    let dir = setup();
    let stdout = dismiss(&dir, "Decision Ownership", "A-03", "weak");
    assert!(stdout.contains("Dismissed"), "got {stdout}");
    assert!(
        dismissals_csv(&dir).contains("A-02,A-03,weak"),
        "got {}",
        dismissals_csv(&dir)
    );
}

#[test]
fn dismiss_pairing_rejects_unknown_reason() {
    let dir = setup();
    let out = run(
        &dir,
        &[
            "dismiss", "pairing", "--north", "A-02", "--south", "A-03", "--reason", "maybe",
        ],
    );
    assert!(!out.status.success());
    assert!(!dismissals_csv(&dir).contains("maybe"));
}

#[test]
fn skill_data_lists_pairing_dismissals() {
    let dir = setup();
    dismiss(&dir, "A-02", "A-03", "weak");
    let stdout = ok(&dir, &["skill", "data", "stressor-walk"]);
    assert!(stdout.contains("## Pairing dismissals"), "got {stdout}");
    assert!(stdout.contains("A-02 Decision Ownership"), "got {stdout}");
    assert!(stdout.contains("weak"), "got {stdout}");
}

#[test]
fn skill_data_revisit_note_after_two_slot_taken() {
    let dir = setup();
    add_attractor(&dir, "Operator Attention");
    dismiss(&dir, "A-02", "A-03", "slot-taken");
    dismiss(&dir, "A-04", "A-02", "slot-taken");
    let stdout = ok(&dir, &["skill", "data", "stressor-walk"]);
    assert!(stdout.contains("Revisit"), "got {stdout}");
    assert!(stdout.contains("A-02 Decision Ownership"), "got {stdout}");
    assert!(stdout.contains("2 slot-taken"), "got {stdout}");
}

#[test]
fn skill_data_no_revisit_note_after_one_slot_taken() {
    let dir = setup();
    dismiss(&dir, "A-02", "A-03", "slot-taken");
    let stdout = ok(&dir, &["skill", "data", "stressor-walk"]);
    assert!(!stdout.contains("Revisit"), "got {stdout}");
}

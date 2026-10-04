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

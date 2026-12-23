// @component: storage-config
//! Storage.Config — THE config TOML (format_version v4; v3 on disk migrated): app + verify policy keys.
//!
//! Owns format_version, change_detection, AND verification policy
//! (super_strict, token_warn). There is no verification-config module.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

fn default_format_version() -> String {
    "v4".to_string()
}
fn default_change_detection() -> bool {
    true
}
fn default_super_strict() -> bool {
    true
}
fn default_token_warn() -> usize {
    1000
}
fn default_commit_msg_enforce() -> bool {
    false
}
fn default_walk_reminder_enabled() -> bool {
    true
}
fn default_walk_reminder_interval_days() -> u32 {
    30
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageConfig {
    #[serde(default = "default_format_version")]
    pub format_version: String,
    #[serde(default = "default_change_detection")]
    pub change_detection: bool,
    #[serde(default = "default_super_strict")]
    pub super_strict: bool,
    #[serde(default = "default_token_warn")]
    pub token_warn: usize,
    /// When false, commit-msg hook prints violations but exits 0 (warn-only).
    #[serde(default = "default_commit_msg_enforce")]
    pub commit_msg_enforce: bool,
    #[serde(default = "default_walk_reminder_enabled")]
    pub walk_reminder_enabled: bool,
    #[serde(default = "default_walk_reminder_interval_days")]
    pub walk_reminder_interval_days: u32,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            format_version: default_format_version(),
            change_detection: default_change_detection(),
            super_strict: default_super_strict(),
            token_warn: default_token_warn(),
            commit_msg_enforce: default_commit_msg_enforce(),
            walk_reminder_enabled: default_walk_reminder_enabled(),
            walk_reminder_interval_days: default_walk_reminder_interval_days(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct V3Document {
    #[serde(default = "default_format_version")]
    format_version: String,
    #[serde(default)]
    storage: StorageSection,
    #[serde(default)]
    verification: VerificationSection,
}

fn default_git_sidecar_branch() -> String {
    "residual/metadata".to_string()
}
fn default_git_sidecar_remote() -> String {
    "origin".to_string()
}
fn default_config_host() -> String {
    "repo".to_string()
}
fn default_working_tree_policy() -> String {
    "warn".to_string()
}
fn default_branch_pattern() -> String {
    "residual/branch-{prefix}{suffix}".to_string()
}
fn default_worktree_branch() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StorageSection {
    #[serde(default = "default_change_detection")]
    change_detection: bool,
    #[serde(default)]
    git_sidecar_enabled: bool,
    #[serde(default = "default_git_sidecar_branch")]
    git_sidecar_branch: String,
    #[serde(default = "default_git_sidecar_remote")]
    git_sidecar_remote: String,
    #[serde(default = "default_config_host")]
    config_host: String,
    #[serde(default)]
    git_sidecar: GitSidecarNested,
    /// Route reads/writes through a per-code-branch metadata branch instead of the trunk alone.
    #[serde(default)]
    branch_mode: bool,
    #[serde(default = "default_branch_pattern")]
    branch_pattern: String,
    /// In a linked git worktree, route reads/writes through a per-worktree metadata branch.
    #[serde(default = "default_worktree_branch")]
    worktree_branch: bool,
}

impl Default for StorageSection {
    fn default() -> Self {
        Self {
            change_detection: default_change_detection(),
            git_sidecar_enabled: false,
            git_sidecar_branch: default_git_sidecar_branch(),
            git_sidecar_remote: default_git_sidecar_remote(),
            config_host: default_config_host(),
            git_sidecar: GitSidecarNested::default(),
            branch_mode: false,
            branch_pattern: default_branch_pattern(),
            worktree_branch: default_worktree_branch(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GitSidecarNested {
    #[serde(default = "default_working_tree_policy")]
    working_tree_policy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerificationSection {
    #[serde(default = "default_super_strict")]
    super_strict: bool,
    #[serde(default = "default_token_warn")]
    token_warn: usize,
    #[serde(default = "default_commit_msg_enforce")]
    commit_msg_enforce: bool,
    #[serde(default = "default_walk_reminder_enabled")]
    walk_reminder_enabled: bool,
    #[serde(default = "default_walk_reminder_interval_days")]
    walk_reminder_interval_days: u32,
}

impl Default for VerificationSection {
    fn default() -> Self {
        Self {
            super_strict: default_super_strict(),
            token_warn: default_token_warn(),
            commit_msg_enforce: default_commit_msg_enforce(),
            walk_reminder_enabled: default_walk_reminder_enabled(),
            walk_reminder_interval_days: default_walk_reminder_interval_days(),
        }
    }
}

/// Parse a v3 TOML document. App keys and verify-policy keys both land here.
pub fn parse_v3(toml_str: &str) -> Result<StorageConfig> {
    let doc: V3Document = toml::from_str(toml_str).with_context(|| "parse storage v3 TOML")?;
    Ok(StorageConfig {
        format_version: doc.format_version,
        change_detection: doc.storage.change_detection,
        super_strict: doc.verification.super_strict,
        token_warn: doc.verification.token_warn,
        commit_msg_enforce: doc.verification.commit_msg_enforce,
        walk_reminder_enabled: doc.verification.walk_reminder_enabled,
        walk_reminder_interval_days: doc.verification.walk_reminder_interval_days,
    })
}

/// Render the full v3 document (storage + verify policy sections).
pub fn render_v3(cfg: &StorageConfig) -> String {
    format!(
        "# residual v4 configuration\nformat_version = \"{}\"\n\n[storage]\nchange_detection = {}\n\n[verification]\nsuper_strict = {}\ntoken_warn = {}\ncommit_msg_enforce = {}\nwalk_reminder_enabled = {}\nwalk_reminder_interval_days = {}\n",
        cfg.format_version,
        cfg.change_detection,
        cfg.super_strict,
        cfg.token_warn,
        cfg.commit_msg_enforce,
        cfg.walk_reminder_enabled,
        cfg.walk_reminder_interval_days
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarStorageConfig {
    pub git_sidecar_enabled: bool,
    pub git_sidecar_branch: String,
    pub git_sidecar_remote: String,
    pub config_host: String,
    pub working_tree_policy: String,
    pub branch_mode: bool,
    pub branch_pattern: String,
    pub worktree_branch: bool,
}

/// Parse [storage] sidecar keys from config TOML.
pub fn parse_sidecar_section(toml_str: &str) -> Result<SidecarStorageConfig> {
    let doc: V3Document = toml::from_str(toml_str).with_context(|| "parse sidecar TOML")?;
    Ok(SidecarStorageConfig {
        git_sidecar_enabled: doc.storage.git_sidecar_enabled,
        git_sidecar_branch: doc.storage.git_sidecar_branch,
        git_sidecar_remote: doc.storage.git_sidecar_remote,
        config_host: doc.storage.config_host,
        working_tree_policy: doc.storage.git_sidecar.working_tree_policy,
        branch_mode: doc.storage.branch_mode,
        branch_pattern: doc.storage.branch_pattern,
        worktree_branch: doc.storage.worktree_branch,
    })
}

/// Probe age policy is stored with each run; later edits choose defaults for new evidence.
pub fn probe_max_age_days(config_path: &std::path::Path) -> Result<u32> {
    if !config_path.exists() {
        return Ok(30);
    }
    let policy: toml::Value = toml::from_str(&std::fs::read_to_string(config_path)?)?;
    let configured = policy
        .get("probes")
        .and_then(|v| v.get("max_age_days"))
        .map(|v| {
            v.as_integer()
                .context("probes.max_age_days must be an integer")
        })
        .transpose()?;
    match configured {
        Some(days) => u32::try_from(days).context("probes.max_age_days must be nonnegative"),
        None => Ok(30),
    }
}

/// Prefix eligibility supplements the common-dir registry of recorded probe branches.
pub fn probe_branch_prefix(config_path: &std::path::Path) -> Result<String> {
    if !config_path.exists() {
        return Ok("probe/".into());
    }
    let policy: toml::Value = toml::from_str(&std::fs::read_to_string(config_path)?)?;
    let prefix = policy.get("probes").and_then(|v| v.get("branch_prefix"));
    match prefix {
        Some(value) => Ok(value
            .as_str()
            .context("probes.branch_prefix must be a string")?
            .to_owned()),
        None => Ok("probe/".into()),
    }
}

pub fn probe_system_ref(config_path: &std::path::Path) -> Result<Option<String>> {
    if !config_path.exists() {
        return Ok(None);
    }
    let policy: toml::Value = toml::from_str(&std::fs::read_to_string(config_path)?)?;
    policy
        .get("probes")
        .and_then(|v| v.get("system_ref"))
        .map(|v| {
            v.as_str()
                .context("probes.system_ref must be a string")
                .map(str::to_owned)
        })
        .transpose()
}

/// Suggested runs in an empty ledger use the project's chosen system label.
pub fn probe_default_system(config_path: &std::path::Path) -> Result<String> {
    if !config_path.exists() {
        return Ok("pilot".into());
    }
    let policy: toml::Value = toml::from_str(&std::fs::read_to_string(config_path)?)?;
    let configured = policy.get("probes").and_then(|v| v.get("default_system"));
    match configured {
        Some(value) => {
            let label = value
                .as_str()
                .context("probes.default_system must be a string")?;
            anyhow::ensure!(
                !label.trim().is_empty(),
                "probes.default_system must not be empty"
            );
            Ok(label.to_owned())
        }
        None => Ok("pilot".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_config_parses_v3_toml() {
        let raw = r#"
format_version = "v3"

[storage]
change_detection = false

[verification]
super_strict = false
token_warn = 42
"#;
        let cfg = parse_v3(raw).unwrap();
        assert_eq!(cfg.format_version, "v3");
        assert!(!cfg.change_detection);
        assert!(!cfg.super_strict);
        assert_eq!(cfg.token_warn, 42);
    }

    #[test]
    fn verification_reads_policy_from_storage_config() {
        let raw = r#"
format_version = "v3"
[storage]
change_detection = true
[verification]
super_strict = true
token_warn = 777
"#;
        let cfg = parse_v3(raw).unwrap();
        // Verification consumes these fields from storage-config — no separate module.
        assert!(cfg.super_strict);
        assert_eq!(cfg.token_warn, 777);
        let rendered = render_v3(&cfg);
        assert!(rendered.contains("super_strict"));
        assert!(rendered.contains("token_warn"));
        assert!(rendered.contains("[storage]"));
    }

    #[test]
    fn parse_sidecar_section_reads_git_sidecar_enabled() {
        let raw = r#"
format_version = "v4"
[storage]
change_detection = true
git_sidecar_enabled = true
git_sidecar_branch = "residual/metadata"
git_sidecar_remote = "origin"
config_host = "parent"

[storage.git_sidecar]
working_tree_policy = "warn"

[verification]
super_strict = true
token_warn = 1000
"#;
        let sidecar = parse_sidecar_section(raw).unwrap();
        assert!(sidecar.git_sidecar_enabled);
        assert_eq!(sidecar.git_sidecar_branch, "residual/metadata");
        assert_eq!(sidecar.config_host, "parent");
        assert_eq!(sidecar.working_tree_policy, "warn");
    }

    #[test]
    fn parse_sidecar_section_defaults_disabled() {
        let raw = r#"
format_version = "v4"
[storage]
change_detection = true
[verification]
super_strict = true
token_warn = 1000
"#;
        let sidecar = parse_sidecar_section(raw).unwrap();
        assert!(!sidecar.git_sidecar_enabled);
    }

    #[test]
    fn parse_sidecar_section_branch_mode_defaults_off_with_default_pattern() {
        let raw = r#"
format_version = "v4"
[storage]
git_sidecar_enabled = true
[verification]
super_strict = true
token_warn = 1000
"#;
        let sidecar = parse_sidecar_section(raw).unwrap();
        assert!(!sidecar.branch_mode, "branch_mode must default to false");
        assert_eq!(sidecar.branch_pattern, "residual/branch-{prefix}{suffix}");
    }

    #[test]
    fn parse_sidecar_section_reads_branch_mode_and_custom_pattern() {
        let raw = r#"
format_version = "v4"
[storage]
git_sidecar_enabled = true
branch_mode = true
branch_pattern = "meta/{suffix}"
[verification]
super_strict = true
token_warn = 1000
"#;
        let sidecar = parse_sidecar_section(raw).unwrap();
        assert!(sidecar.branch_mode);
        assert_eq!(sidecar.branch_pattern, "meta/{suffix}");
    }

    #[test]
    fn parse_v3_reads_walk_reminder_policy() {
        let raw = r#"
format_version = "v4"
[storage]
change_detection = true
[verification]
super_strict = true
token_warn = 1000
walk_reminder_enabled = false
walk_reminder_interval_days = 14
"#;
        let cfg = parse_v3(raw).unwrap();
        assert!(!cfg.walk_reminder_enabled);
        assert_eq!(cfg.walk_reminder_interval_days, 14);
        let rendered = render_v3(&cfg);
        assert!(rendered.contains("walk_reminder_enabled = false"));
        assert!(rendered.contains("walk_reminder_interval_days = 14"));
    }

    // S-76 worktree-metadata-split
    #[test]
    fn parse_sidecar_section_worktree_branch_defaults_to_true() {
        let with_storage = "format_version = \"v4\"\n[storage]\ngit_sidecar_enabled = true\n";
        assert!(
            parse_sidecar_section(with_storage).unwrap().worktree_branch,
            "worktree_branch must default to true when the key is absent"
        );
        let no_storage = "format_version = \"v4\"\n";
        assert!(
            parse_sidecar_section(no_storage).unwrap().worktree_branch,
            "worktree_branch must default to true when [storage] is absent"
        );
    }

    #[test]
    fn parse_sidecar_section_reads_worktree_branch_separately_from_branch_mode() {
        let off = parse_sidecar_section("[storage]\nworktree_branch = false\n").unwrap();
        assert!(!off.worktree_branch);
        assert!(!off.branch_mode);

        let on = parse_sidecar_section("[storage]\nworktree_branch = true\n").unwrap();
        assert!(on.worktree_branch);

        let mode_only = parse_sidecar_section("[storage]\nbranch_mode = true\n").unwrap();
        assert!(mode_only.branch_mode);
        assert!(
            mode_only.worktree_branch,
            "branch_mode must not affect the worktree_branch default"
        );

        let both =
            parse_sidecar_section("[storage]\nbranch_mode = true\nworktree_branch = false\n")
                .unwrap();
        assert!(both.branch_mode);
        assert!(!both.worktree_branch);
    }
}

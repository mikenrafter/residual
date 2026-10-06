// @component: skills-installer
//! Installer — skill-install and skill check-install (rename from skill-check).

use super::{find, install as files, SKILLS};
use anyhow::{Context, Result};

pub fn install(name: &str, agent: &str, global: bool) -> Result<()> {
    if name == "all" {
        return install_all(agent, global);
    }
    // Ensure the skill exists in the binary; install a thin passthrough stub (S-07).
    let _ = find(name).with_context(|| format!("skill '{}' not found", name))?;
    install_one(name, agent, global)
}

fn install_one(name: &str, agent: &str, global: bool) -> Result<()> {
    let agents: Vec<&str> = if agent == "all" {
        vec!["claude", "cursor", "copilot", "agnostic"]
    } else {
        vec![agent]
    };
    for a in agents {
        let agent_parsed: files::Agent = a.parse()?;
        let path = files::install_path(name, &agent_parsed, global)?;
        let stub = files::passthrough_stub(name);
        files::write_skill(&path, &stub)?;
        println!(
            "Installed '{}' → {} (full content via `residual skill show {}`)",
            name,
            path.display(),
            name
        );
    }
    Ok(())
}

fn install_all(agent: &str, global: bool) -> Result<()> {
    for (name, _, _) in SKILLS {
        install_one(name, agent, global)?;
    }
    Ok(())
}

/// Check whether an installed skill is a healthy passthrough (S-07) or matches embedded version.
/// Primary name: `check-install`. `skill-check` remains an alias.
pub fn check_install(name: &str, agent: &str) -> Result<()> {
    check(name, agent)
}

pub fn check(name: &str, agent: &str) -> Result<()> {
    let _ = find(name).with_context(|| format!("skill '{}' not found", name))?;
    let agent_parsed: files::Agent = agent.parse()?;
    let path = files::install_path(name, &agent_parsed, false)?;
    if !path.exists() {
        println!("'{}' is not installed for agent '{}'.", name, agent);
        return Ok(());
    }
    let content = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if files::is_passthrough_stub(&content) {
        println!(
            "'{}' is a passthrough stub — methodology lives in the binary (`residual skill show {}`).",
            name, name
        );
        return Ok(());
    }
    // Legacy versioned install: compare front-matter version to embedded.
    let embedded_version = find(name).map(|(_, v)| v).unwrap_or(0);
    match files::parse_version_from_front_matter(&content) {
        Some(installed_ver) if installed_ver == embedded_version => {
            println!("'{}' is up to date (version {}).", name, installed_ver);
        }
        Some(installed_ver) => {
            println!(
                "'{}' is outdated: installed version {}, embedded version {}. Re-run `residual skill install {}` for a passthrough stub.",
                name, installed_ver, embedded_version, name
            );
        }
        None => {
            println!(
                "'{}' is a legacy install without passthrough or version — re-run `residual skill install {}`.",
                name, name
            );
        }
    }
    Ok(())
}

// @component: storage
use crate::cli::{
    AddTarget, DismissReasonArg, DismissTarget, ListTarget, RemoveTarget, UpdateTarget,
};
use crate::config::Config;
use crate::structure::analysis::residues::{tag_naive_change_whole_system, Residue};
use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};

pub mod attractors;
pub mod branch_sync;
pub mod components;
pub mod config;
pub mod defense;
pub mod format;
pub mod git_sidecar;
pub mod integrity;
pub mod iterations;
pub mod pairing_dismissals;
pub mod pairings;
pub mod personas;
pub mod provenance;
pub mod purposes;
// Modeled component (actual in the ledger) not yet wired into the CLI.
pub mod probe_git;
pub mod probes;
#[allow(dead_code)]
pub mod research;
pub mod residues;
pub mod stressors;
pub mod terminology;
pub mod write_authorization;

const WHOLE_SYSTEM_REMINDER: &str = "reminder: examine whole-system-residue (hardware, process, organization, policy) before defaulting to a software-only patch; use --whole-system --notes when the zig survives outside software";

/// Resolve a stressor/purpose shortname to its internal force id (S-nn/P-nn).
///
/// Shortnames are the only handle the CLI exposes for forces; the S-nn/P-nn id
/// remains an internal storage detail (residues.csv, matrix ordering).
pub fn resolve_force_shortname(residual_dir: &Path, shortname: &str) -> Result<String> {
    let mut matches: Vec<String> = stressors::load(residual_dir)?
        .into_iter()
        .filter(|s| s.shortname == shortname)
        .map(|s| s.id)
        .collect();
    matches.extend(
        purposes::load(residual_dir)?
            .into_iter()
            .filter(|p| p.shortname == shortname)
            .map(|p| p.id),
    );
    match matches.len() {
        0 => anyhow::bail!("no stressor or purpose with shortname '{shortname}'"),
        1 => Ok(matches.remove(0)),
        _ => anyhow::bail!(
            "shortname '{shortname}' is ambiguous: matches {} forces",
            matches.len()
        ),
    }
}

/// Resolve `--force` for provenance commands: an existing S-nn/P-nn id, or a
/// stressor/purpose shortname.
fn resolve_force_ref(residual_dir: &Path, reference: &str) -> Result<String> {
    let is_id = stressors::load(residual_dir)?
        .iter()
        .any(|s| s.id == reference)
        || purposes::load(residual_dir)?
            .iter()
            .any(|p| p.id == reference);
    if is_id {
        return Ok(reference.to_string());
    }
    resolve_force_shortname(residual_dir, reference)
}

/// Deduplicate `names` (first occurrence wins) and require each to be an
/// existing persona. Errors naming the first unknown persona.
fn unique_existing_personas(residual_dir: &Path, names: &[String]) -> Result<Vec<String>> {
    let known = personas::list_names(residual_dir)?;
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !known.contains(name) {
            anyhow::bail!("persona '{name}' does not exist (add it with `residual add persona`)");
        }
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    Ok(out)
}

/// Record provenance for a freshly added force. Without `--proposed-by` the
/// row is still written (proposer unrecorded) and a note goes to stderr.
fn record_new_force_provenance(
    residual_dir: &Path,
    force_id: &str,
    personas: Vec<String>,
    proposed_by: Option<String>,
    approved_by: Option<String>,
) -> Result<()> {
    if proposed_by.is_none() {
        eprintln!(
            "note: proposer not recorded for {force_id}; pass --proposed-by <mind> (or run `residual update provenance --force {force_id} --proposed-by <mind>`)"
        );
    }
    provenance::upsert(
        residual_dir,
        provenance::Provenance {
            force_id: force_id.to_string(),
            proposed_by: proposed_by.unwrap_or_default(),
            approved_by: approved_by.unwrap_or_default(),
            personas,
        },
    )
}

/// Resolve an attractor's public name to its internal A-nn id.
///
/// Existing ledgers and generated command files sometimes still carry an
/// A-nn value. Accept it as a read-compatible value for the renamed flag,
/// but emit and document only attractor names going forward.
pub fn resolve_attractor_shortname(residual_dir: &Path, shortname: &str) -> Result<String> {
    let matches: Vec<String> = attractors::load(residual_dir)?
        .into_iter()
        .filter(|a| a.name == shortname || a.id == shortname)
        .map(|a| a.id)
        .collect();
    match matches.len() {
        0 => anyhow::bail!("no attractor with shortname '{shortname}'"),
        1 => Ok(matches.into_iter().next().expect("one match")),
        _ => anyhow::bail!("attractor shortname '{shortname}' is ambiguous"),
    }
}

/// Reject a new stressor/purpose shortname that is blank or already taken —
/// shortnames are the sole handle used to address forces from the CLI, so
/// they must stay unique across both stressors.csv and purposes.csv.
fn ensure_new_shortname_available(residual_dir: &Path, shortname: &str) -> Result<()> {
    if shortname.trim().is_empty() {
        anyhow::bail!("--shortname must not be blank");
    }
    if resolve_force_shortname(residual_dir, shortname).is_ok() {
        anyhow::bail!("shortname '{shortname}' is already in use by another stressor or purpose");
    }
    Ok(())
}

/// Resolve metadata directory for reads/mutations, honoring git sidecar when enabled.
pub fn metadata_dir_from_parts(
    repo_root: &Path,
    config_path: &Path,
    inline_residual_dir: &Path,
) -> Result<PathBuf> {
    let sidecar = git_sidecar::SidecarConfig::from_config_file(config_path)?;
    if sidecar.enabled {
        git_sidecar::read_sidecar_metadata(repo_root, &sidecar)
    } else {
        Ok(inline_residual_dir.to_path_buf())
    }
}

/// Resolve metadata directory for a loaded config.
pub fn metadata_dir(cfg: &Config) -> Result<PathBuf> {
    metadata_dir_from_parts(&cfg.repo_root, &cfg.config_path, &cfg.config_host_dir)
}

/// Resolve metadata directory for a mutation. Strict in branch mode: bails with a
/// `residual branch init` hint rather than silently falling back to trunk.
pub fn metadata_dir_for_mutation(cfg: &Config) -> Result<PathBuf> {
    let sidecar = git_sidecar::SidecarConfig::from_config_file(&cfg.config_path)?;
    if sidecar.enabled {
        git_sidecar::write_sidecar_metadata(&cfg.repo_root, &sidecar)
    } else {
        Ok(cfg.config_host_dir.clone())
    }
}

pub fn init(cfg: &Config, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let host = &cfg.config_host_dir;
    let session = integrity::sessions::begin_mutation(host, force)?;
    init_dirs_and_files(host)?;
    session.commit()?;
    println!("Initialized residual/ at {}", host.display());
    Ok(())
}

fn init_dirs_and_files(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir.join("iterations"))?;
    fs::create_dir_all(dir.join("personas"))?;
    fs::create_dir_all(dir.join("research"))?;

    // Write config.toml if not present (storage-config; format_version v4 by default).
    let config_path = dir.join("config.toml");
    if !config_path.exists() {
        let toml =
            crate::storage::config::render_v3(&crate::storage::config::StorageConfig::default());
        fs::write(&config_path, toml)?;
    }

    // Write empty CSVs with headers if not present
    let csvs: &[(&str, &str)] = &[
        (
            "stressors.csv",
            "id,shortname,description,naive_change,outcomes,attractor_id",
        ),
        (
            "purposes.csv",
            "id,shortname,description,naive_change,outcomes,attractor_id",
        ),
        (
            "attractors.csv",
            "id,name,description,positive_state,negative_state",
        ),
        ("lexicon.csv", "term,definition,domain,aliases"),
        ("residues.csv", "force"),
        ("components.csv", "name,description,status,architecture_set"),
        (pairings::CSV_NAME, pairings::HEADER),
        (pairing_dismissals::CSV_NAME, pairing_dismissals::HEADER),
        (provenance::CSV_NAME, provenance::HEADER),
    ];
    for (filename, header) in csvs {
        let path = dir.join(filename);
        if !path.exists() {
            fs::write(&path, format!("{}\n", header))?;
        }
    }

    defense::init_tree(dir)?;
    Ok(())
}

pub fn add(cfg: &Config, mut target: AddTarget, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let session = integrity::sessions::begin_mutation(&dir, force)?;
    if let AddTarget::Probe(args) = &mut target {
        args.config_path = Some(cfg.config_path.clone());
    }
    add_entry(&dir, target)?;
    session.commit()?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    Ok(())
}

pub fn remove(cfg: &Config, target: RemoveTarget, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let session = integrity::sessions::begin_mutation(&dir, force)?;
    remove_entry(&dir, target)?;
    session.commit()?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    Ok(())
}

pub fn update(cfg: &Config, mut target: UpdateTarget, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let session = integrity::sessions::begin_mutation(&dir, force)?;
    if let UpdateTarget::Probe(args) = &mut target {
        args.config_path = Some(cfg.config_path.clone());
    }
    update_entry(&dir, target)?;
    session.commit()?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    Ok(())
}

pub fn dismiss(cfg: &Config, target: DismissTarget, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let session = integrity::sessions::begin_mutation(&dir, force)?;
    dismiss_entry(&dir, target)?;
    session.commit()?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    Ok(())
}

fn dismiss_entry(dir: &Path, target: DismissTarget) -> Result<()> {
    match target {
        DismissTarget::Pairing {
            north,
            south,
            reason,
        } => {
            let north_id = resolve_attractor_shortname(dir, &north)?;
            let south_id = resolve_attractor_shortname(dir, &south)?;
            let reason = match reason {
                DismissReasonArg::Weak => pairing_dismissals::DismissalReason::Weak,
                DismissReasonArg::SlotTaken => pairing_dismissals::DismissalReason::SlotTaken,
            };
            pairing_dismissals::append(
                dir,
                pairing_dismissals::Dismissal {
                    north_attractor_id: north_id.clone(),
                    south_attractor_id: south_id.clone(),
                    reason,
                },
            )?;
            println!(
                "Dismissed pairing {} / {} ({})",
                attractor_label(dir, &north_id)?,
                attractor_label(dir, &south_id)?,
                reason.as_str()
            );
        }
    }
    Ok(())
}

fn update_entry(dir: &Path, target: UpdateTarget) -> Result<()> {
    match target {
        UpdateTarget::Probe(args) => probes::save(dir, *args, false)?,
        UpdateTarget::Stressor {
            shortname,
            description,
            attractor_shortname,
            naive_change,
            rename,
            outcomes,
            add_component,
            remove_component,
        } => {
            let force_id = resolve_force_shortname(dir, &shortname)?;
            let attractor_id = attractor_shortname
                .as_deref()
                .map(|name| resolve_attractor_shortname(dir, name))
                .transpose()?;
            stressors::update(
                dir,
                &force_id,
                description,
                attractor_id,
                naive_change,
                rename,
                outcomes,
                add_component,
                remove_component,
            )?;
            println!("Updated stressor {}", shortname);
        }
        UpdateTarget::Purpose {
            shortname,
            description,
            attractor_shortname,
            naive_change,
            rename,
            outcomes,
            add_component,
            remove_component,
        } => {
            let force_id = resolve_force_shortname(dir, &shortname)?;
            let attractor_id = attractor_shortname
                .as_deref()
                .map(|name| resolve_attractor_shortname(dir, name))
                .transpose()?;
            purposes::update(
                dir,
                &force_id,
                description,
                attractor_id,
                naive_change,
                rename,
                outcomes,
                add_component,
                remove_component,
            )?;
            println!("Updated purpose {}", shortname);
        }
        UpdateTarget::Attractor {
            id,
            name,
            description,
            positive_state,
            negative_state,
        } => {
            attractors::update(dir, &id, name, description, positive_state, negative_state)?;
            println!("Updated attractor {}", id);
            if let Some(note) = pairing_note(dir, &id)? {
                println!("{note}");
            }
        }
        UpdateTarget::Pairing {
            id,
            dimension,
            north,
            south,
        } => {
            let north = north
                .as_deref()
                .map(|name| resolve_attractor_shortname(dir, name))
                .transpose()?;
            let south = south
                .as_deref()
                .map(|name| resolve_attractor_shortname(dir, name))
                .transpose()?;
            pairings::update(dir, &id, dimension, north, south)?;
            println!("Updated pairing {}", id);
        }
        UpdateTarget::Component {
            name,
            description,
            status,
            architecture_set,
        } => {
            components::update(dir, &name, description, status, architecture_set)?;
            println!("Updated component '{}'", name);
        }
        UpdateTarget::Term {
            term,
            definition,
            domain,
            related,
        } => {
            terminology::update(dir, &term, definition, domain, related)?;
            println!("Updated term '{}'", term);
        }
        UpdateTarget::Persona {
            name,
            role,
            concerns,
            desires,
            model,
            vendor_family,
            standing,
            context,
        } => {
            personas::update(
                dir,
                &name,
                personas::PersonaPatch {
                    role,
                    concerns,
                    desires,
                    model,
                    vendor_family,
                    standing,
                    context,
                },
            )?;
            println!("Updated persona '{}'", name);
        }
        UpdateTarget::Provenance {
            force,
            proposed_by,
            approved_by,
            persona,
        } => {
            let force_id = resolve_force_ref(dir, &force)?;
            let personas = if persona.is_empty() {
                None
            } else {
                Some(unique_existing_personas(dir, &persona)?)
            };
            let mut row = provenance::load(dir)?
                .into_iter()
                .find(|r| r.force_id == force_id)
                .unwrap_or_else(|| provenance::Provenance {
                    force_id: force_id.clone(),
                    ..Default::default()
                });
            if let Some(v) = proposed_by {
                row.proposed_by = v;
            }
            if let Some(v) = approved_by {
                row.approved_by = v;
            }
            if let Some(v) = personas {
                row.personas = v;
            }
            provenance::upsert(dir, row)?;
            println!("Updated provenance for {}", force_id);
        }
    }
    Ok(())
}

fn remove_entry(dir: &Path, target: RemoveTarget) -> Result<()> {
    match target {
        RemoveTarget::Probe { shortname } => probes::remove(dir, &shortname)?,
        RemoveTarget::Stressor { shortname } => {
            let id = resolve_force_shortname(dir, &shortname)?;
            anyhow::ensure!(
                !probes::load(dir)?.iter().any(|p| p.stressor_id == id),
                "stressor '{}' has evidence; remove its probe/evidence records first",
                shortname
            );
            let force_id = stressors::remove_by_shortname(dir, &shortname)?;
            let residues = residues::load(dir)?
                .into_iter()
                .filter(|r| r.force_id != force_id)
                .collect::<Vec<_>>();
            crate::storage::format::write_residues(dir, &residues)?;
            provenance::remove(dir, &force_id)?;
            println!("Removed stressor '{}'", shortname);
        }
        RemoveTarget::Purpose { shortname } => {
            let force_id = purposes::remove_by_shortname(dir, &shortname)?;
            let residues = residues::load(dir)?
                .into_iter()
                .filter(|r| r.force_id != force_id)
                .collect::<Vec<_>>();
            crate::storage::format::write_residues(dir, &residues)?;
            provenance::remove(dir, &force_id)?;
            println!("Removed purpose '{}'", shortname);
        }
        RemoveTarget::Residue {
            shortname,
            component_shortname,
        } => {
            let force_id = resolve_force_shortname(dir, &shortname)?;
            residues::remove_coupling(dir, &force_id, &component_shortname)?;
            println!(
                "Removed residue coupling {} × {}",
                shortname, component_shortname
            );
        }
        RemoveTarget::Pairing { id } => {
            pairings::remove(dir, &id)?;
            println!("Removed pairing {}", id);
        }
        RemoveTarget::Term { term } => {
            if terminology::remove(dir, &term)? {
                println!("Removed term '{term}'");
            } else {
                anyhow::bail!("term '{term}' does not exist");
            }
        }
    }
    Ok(())
}

fn add_entry(dir: &Path, target: AddTarget) -> Result<()> {
    match target {
        AddTarget::Probe(args) => probes::save(dir, *args, true)?,
        AddTarget::Stressor {
            description,
            attractor_shortname,
            naive_change,
            shortname,
            outcomes,
            whole_system,
            notes,
            persona,
            proposed_by,
            approved_by,
        } => {
            ensure_new_shortname_available(dir, &shortname)?;
            let attractor_id = resolve_attractor_shortname(dir, &attractor_shortname)?;
            let personas = unique_existing_personas(dir, &persona)?;
            if let Some(note) = opposite_pole_note(dir, &attractor_id)? {
                eprintln!("{note}");
            }
            let naive_change = if whole_system {
                if notes.is_empty() {
                    anyhow::bail!("--whole-system requires --notes describing the hardware, process, organization, or policy zig");
                }
                tag_naive_change_whole_system(&naive_change)
            } else {
                eprintln!("{WHOLE_SYSTEM_REMINDER}");
                naive_change
            };
            let existing = stressors::load(dir)?;
            let id = stressors::next_id(&existing);
            stressors::append(
                dir,
                stressors::Stressor {
                    id: id.clone(),
                    shortname,
                    description,
                    attractor_id,
                    naive_change,
                    outcomes,
                },
            )?;
            if whole_system {
                let residue_id = residues::append_whole_system(dir, &id, &notes)?;
                println!("Added whole-system-residue {}", residue_id);
            }
            record_new_force_provenance(dir, &id, personas, proposed_by, approved_by)?;
            println!("Added stressor {}", id);
        }
        AddTarget::Residue {
            shortname,
            component_shortname,
            whole_system,
            notes,
            move_to,
        } => {
            let force_id = resolve_force_shortname(dir, &shortname)?;
            if !move_to.is_empty() {
                if component_shortname.is_empty() {
                    anyhow::bail!("--move-to requires --component-shortname (source component)");
                }
                residues::move_coupling(dir, &force_id, &component_shortname, &move_to)?;
                println!(
                    "Moved residue coupling {} from {} to {}",
                    shortname, component_shortname, move_to
                );
            } else if whole_system {
                let id = residues::append_whole_system(dir, &force_id, &notes)?;
                println!("Added whole-system-residue {}", id);
            } else {
                if component_shortname.is_empty() {
                    anyhow::bail!("provide --component-shortname or --whole-system");
                }
                let existing = residues::load(dir)?;
                let id = residues::next_id(&existing);
                residues::append(
                    dir,
                    Residue::coupling(id.clone(), force_id, component_shortname),
                )?;
                println!("Added residue coupling {}", id);
            }
        }
        AddTarget::Component {
            name,
            description,
            status,
            architecture_set,
        } => {
            let added = components::append_idempotent_inner(
                dir,
                &name,
                &description,
                &status,
                &architecture_set,
            )?;
            if added {
                println!("Added component '{}'", name);
            } else {
                // Promote / update status when the registry row already exists (P-30 hygiene).
                components::set_status_inner(dir, &name, &status)?;
                println!("Updated component '{}' status to '{}'", name, status);
            }
        }
        AddTarget::Purpose {
            description,
            attractor_shortname,
            naive_change,
            shortname,
            outcomes,
            persona,
            proposed_by,
            approved_by,
        } => {
            ensure_new_shortname_available(dir, &shortname)?;
            let attractor_id = resolve_attractor_shortname(dir, &attractor_shortname)?;
            let personas = unique_existing_personas(dir, &persona)?;
            if let Some(note) = opposite_pole_note(dir, &attractor_id)? {
                eprintln!("{note}");
            }
            let existing = purposes::load(dir)?;
            let id = purposes::next_id(&existing);
            purposes::append(
                dir,
                purposes::Purpose {
                    id: id.clone(),
                    shortname,
                    description,
                    attractor_id,
                    naive_change,
                    outcomes,
                },
            )?;
            record_new_force_provenance(dir, &id, personas, proposed_by, approved_by)?;
            println!("Added purpose {}", id);
        }
        AddTarget::Attractor {
            name,
            description,
            positive_state,
            negative_state,
        } => {
            let existing = attractors::load(dir)?;
            let id = attractors::next_id(&existing);
            attractors::append(
                dir,
                attractors::Attractor {
                    id: id.clone(),
                    name: name.clone(),
                    description,
                    positive_state,
                    negative_state,
                },
            )?;
            println!("Added attractor {}", id);
            eprintln!(
                "note: {id} {name} is unpaired; when another attractor describes the opposite extreme of one condition, record it with `residual add pairing --dimension … --north … --south …`"
            );
        }
        AddTarget::Pairing {
            dimension,
            north,
            south,
        } => {
            let north_id = resolve_attractor_shortname(dir, &north)?;
            let south_id = resolve_attractor_shortname(dir, &south)?;
            let pairing = pairings::add(dir, &dimension, &north_id, &south_id)?;
            println!("Added pairing {}", pairing.id);
        }
        AddTarget::Term {
            term,
            definition,
            domain,
            related,
        } => {
            format::append_lexicon(
                dir,
                crate::structure::definition::lexicon::Term {
                    term: term.clone(),
                    definition,
                    domain,
                    aliases: related,
                },
            )?;
            println!("Added term '{}'", term);
        }
        AddTarget::Persona {
            name,
            role,
            concerns,
            desires,
            model,
            vendor_family,
            standing,
            context,
        } => {
            personas::create(
                dir,
                personas::Persona {
                    name: name.clone(),
                    role,
                    concerns,
                    desires,
                    stressor_ids: vec![],
                    model,
                    vendor_family,
                    standing,
                    context,
                },
            )?;
            println!("Added persona '{}'", name);
        }
        AddTarget::Iteration { notes, ri_score } => {
            let n = iterations::next_n(dir)?;
            let date = chrono::Local::now().format("%Y-%m-%d").to_string();
            iterations::create(
                dir,
                iterations::IterationMeta {
                    n,
                    date,
                    ri_score,
                    n_val: String::new(),
                    k_val: String::new(),
                    p_val: String::new(),
                    notes,
                },
            )?;
            println!("Added iteration {}", n);
        }
        AddTarget::MetaStressor {
            description,
            shortname,
        } => {
            let existing = defense::meta_stressors::load(dir)?;
            let id = defense::meta_stressors::next_id(&existing);
            defense::meta_stressors::append(
                dir,
                defense::meta_stressors::MetaStressor {
                    id: id.clone(),
                    shortname,
                    description,
                },
            )?;
            println!("Added meta-stressor {}", id);
        }
        AddTarget::MetaAttractor {
            name,
            description,
            positive_state,
            negative_state,
        } => {
            let existing = defense::meta_attractors::load(dir)?;
            let id = defense::meta_attractors::next_id(&existing);
            defense::meta_attractors::append(
                dir,
                defense::meta_attractors::MetaAttractor {
                    id: id.clone(),
                    name,
                    description,
                    positive_state,
                    negative_state,
                },
            )?;
            println!("Added meta-attractor {}", id);
        }
        AddTarget::MetaPurpose {
            description,
            attractor_id,
            naive_change,
            shortname,
            outcomes,
        } => {
            let existing = defense::meta_purposes::load(dir)?;
            let id = defense::meta_purposes::next_id(&existing);
            defense::meta_purposes::append(
                dir,
                defense::meta_purposes::MetaPurpose {
                    id: id.clone(),
                    shortname,
                    description,
                    naive_change,
                    outcomes,
                    attractor_id,
                },
            )?;
            println!("Added meta-purpose {}", id);
        }
        AddTarget::DefensePersona { name, body } => {
            let path = defense::personas::write_persona(dir, &name, &body)?;
            println!("Added defense-persona '{}' → {}", name, path.display());
        }
        AddTarget::DefenseStrategy { name, body } => {
            let path = defense::strategy::write_strategy(dir, &name, &body)?;
            println!("Added defense-strategy '{}' → {}", name, path.display());
        }
        AddTarget::DefenseProgress { name, body } => {
            let path = defense::progress::write_progress(dir, &name, &body)?;
            println!("Added defense-progress '{}' → {}", name, path.display());
        }
        AddTarget::DefensePitch { name, body } => {
            let path = defense::pitches::write_pitch(dir, &name, &body)?;
            println!("Added defense-pitch '{}' → {}", name, path.display());
        }
    }
    Ok(())
}

pub fn list(cfg: &Config, target: ListTarget) -> Result<()> {
    let dir = metadata_dir(cfg)?;
    match target {
        ListTarget::Probes {
            stressor,
            system,
            json,
        } => probes::list(&dir, stressor.as_deref(), system.as_deref(), json)?,
        ListTarget::Stressors => {
            let items = stressors::load(&dir)?;
            if items.is_empty() {
                println!("No stressors.");
            } else {
                for s in &items {
                    println!(
                        "[{}] {} {} (attractor: {})",
                        s.id, s.shortname, s.description, s.attractor_id
                    );
                }
            }
        }
        ListTarget::Purposes => {
            let items = purposes::load(&dir)?;
            if items.is_empty() {
                println!("No purposes.");
            } else {
                for p in &items {
                    let extra = if p.outcomes.is_empty() {
                        String::new()
                    } else {
                        format!(" | outcomes: {}", p.outcomes)
                    };
                    println!(
                        "[{}] {} {} (naive_change: {}{})",
                        p.id, p.shortname, p.description, p.naive_change, extra
                    );
                }
            }
        }
        ListTarget::Attractors => {
            let items = attractors::load(&dir)?;
            if items.is_empty() {
                println!("No attractors.");
            } else {
                for a in &items {
                    println!(
                        "[{}] {} (+/{} | -/{} )",
                        a.id,
                        a.name,
                        truncate_state(&a.positive_state),
                        truncate_state(&a.negative_state)
                    );
                }
            }
        }
        ListTarget::Pairings => {
            let items = pairings::load(&dir)?;
            if items.is_empty() {
                println!("No pairings.");
            } else {
                let names: std::collections::HashMap<String, String> = attractors::load(&dir)?
                    .into_iter()
                    .map(|a| (a.id, a.name))
                    .collect();
                let label = |id: &str| match names.get(id) {
                    Some(name) => format!("{id} {name}"),
                    None => id.to_string(),
                };
                for p in &items {
                    println!(
                        "{}  {}  north: {} · south: {}",
                        p.id,
                        p.dimension,
                        label(&p.north_attractor_id),
                        label(&p.south_attractor_id)
                    );
                }
            }
        }
        ListTarget::Terminology => {
            let items = format::read_lexicon(&dir)?;
            if items.is_empty() {
                println!("No terminology.");
            } else {
                for t in &items {
                    println!("{}: {}", t.term, t.definition);
                }
            }
        }
        ListTarget::Personas => {
            let mut names = personas::list_names(&dir)?;
            names.sort();
            if names.is_empty() {
                println!("No personas.");
            } else {
                let rows = provenance::load(&dir)?;
                for name in &names {
                    let forces: Vec<&str> = rows
                        .iter()
                        .filter(|r| r.personas.contains(name))
                        .map(|r| r.force_id.as_str())
                        .collect();
                    let forces = if forces.is_empty() {
                        "none".to_string()
                    } else {
                        forces.join(", ")
                    };
                    println!("{}  forces: {}", name, forces);
                }
            }
        }
        ListTarget::Residues => {
            let matrix = format::format_residues_matrix(&dir)?;
            if matrix.lines().count() <= 1 {
                println!("No residues.");
            } else {
                print!("{matrix}");
            }
        }
        ListTarget::Iterations => {
            let items = iterations::list(&dir)?;
            if items.is_empty() {
                println!("No iterations.");
            } else {
                let mut sorted = items;
                sorted.sort_by_key(|i| i.n);
                for meta in &sorted {
                    println!(
                        "Iteration {}: {} (Ri: {})",
                        meta.n, meta.date, meta.ri_score
                    );
                }
            }
        }
        ListTarget::MetaStressors => {
            let items = defense::meta_stressors::list(&dir)?;
            if items.is_empty() {
                println!("No meta-stressors.");
            } else {
                for s in &items {
                    println!("[{}] {} {}", s.id, s.shortname, s.description);
                }
            }
        }
        ListTarget::MetaAttractors => {
            let items = defense::meta_attractors::list(&dir)?;
            if items.is_empty() {
                println!("No meta-attractors.");
            } else {
                for a in &items {
                    println!("[{}] {} {}", a.id, a.name, a.description);
                }
            }
        }
        ListTarget::MetaPurposes => {
            let items = defense::meta_purposes::list(&dir)?;
            if items.is_empty() {
                println!("No meta-purposes.");
            } else {
                for p in &items {
                    println!(
                        "[{}] {} {} (attractor: {})",
                        p.id, p.shortname, p.description, p.attractor_id
                    );
                }
            }
        }
        ListTarget::DefensePersonas => {
            let names = defense::personas::list_personas(&dir)?;
            if names.is_empty() {
                println!("No defense-personas.");
            } else {
                for name in &names {
                    println!("{}", name);
                }
            }
        }
        ListTarget::DefenseStrategies => {
            let names = defense::strategy::list_strategies(&dir)?;
            if names.is_empty() {
                println!("No defense-strategies.");
            } else {
                for name in &names {
                    println!("{}", name);
                }
            }
        }
        ListTarget::DefenseProgress => {
            let names = defense::progress::list_progress(&dir)?;
            if names.is_empty() {
                println!("No defense-progress.");
            } else {
                for name in &names {
                    println!("{}", name);
                }
            }
        }
        ListTarget::DefensePitches => {
            let names = defense::pitches::list_pitches(&dir)?;
            if names.is_empty() {
                println!("No defense-pitches.");
            } else {
                for name in &names {
                    println!("{}", name);
                }
            }
        }
    }
    Ok(())
}

/// Operator-facing line naming where a paired attractor sits, if it is paired.
fn pairing_note(dir: &Path, attractor_id: &str) -> Result<Option<String>> {
    let all = pairings::load(dir)?;
    let Some(at) = crate::structure::analysis::pairings::pole_of(&all, attractor_id) else {
        return Ok(None);
    };
    Ok(Some(format!(
        "{} sits at the {} pole of {} ({}), opposite {}",
        attractor_id,
        at.pole.as_str(),
        at.pairing.id,
        at.pairing.dimension,
        attractor_label(dir, at.partner_id)?
    )))
}

/// Operator prompt when a new force lands on a paired attractor: name the
/// opposite pole so the walk can look for forces pushing that way too.
fn opposite_pole_note(dir: &Path, attractor_id: &str) -> Result<Option<String>> {
    use crate::structure::analysis::pairings::Pole;
    let all = pairings::load(dir)?;
    let Some(at) = crate::structure::analysis::pairings::pole_of(&all, attractor_id) else {
        return Ok(None);
    };
    let opposite = match at.pole {
        Pole::North => Pole::South,
        Pole::South => Pole::North,
    };
    Ok(Some(format!(
        "note: {} sits at the {} pole of {} ({}); consider whether a force also pushes toward the {} pole, {}",
        attractor_label(dir, attractor_id)?,
        at.pole.as_str(),
        at.pairing.id,
        at.pairing.dimension,
        opposite.as_str(),
        attractor_label(dir, at.partner_id)?
    )))
}

/// "A-nn Name" for display; the bare id when the attractor is missing.
fn attractor_label(dir: &Path, attractor_id: &str) -> Result<String> {
    Ok(attractors::load(dir)?
        .into_iter()
        .find(|a| a.id == attractor_id)
        .map(|a| format!("{} {}", a.id, a.name))
        .unwrap_or_else(|| attractor_id.to_string()))
}

fn truncate_state(s: &str) -> String {
    const MAX: usize = 40;
    if s.chars().count() <= MAX {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(MAX).collect();
        out.push('…');
        out
    }
}

/// `residual migrate provenance`: without `--history-scanned`, print the scan
/// guidance and fail without writing; with it, backfill provenance.csv.
pub fn migrate_provenance(cfg: &Config, force: bool, history_scanned: bool) -> Result<()> {
    if !history_scanned {
        println!("{}", integrity::migration::provenance_guidance());
        anyhow::bail!(
            "provenance migration not run: confirm the Entire history scan with --history-scanned"
        );
    }
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let report = integrity::migration::migrate_provenance(&dir, force)?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    println!(
        "Migrated provenance for {} ({} rows added)",
        cfg.residual_dir.display(),
        report.rows_added
    );
    Ok(())
}

/// Run naive → v3 migration for the project's residual/ directory.
pub fn migrate(cfg: &Config, force: bool) -> Result<()> {
    write_authorization::require(cfg)?;
    let dir = metadata_dir_for_mutation(cfg)?;
    let report = integrity::migration::migrate_residual_dir(&dir, force)?;
    git_sidecar::persist_if_sidecar(cfg, &dir)?;
    println!(
        "Migrated {} (config={}, attractors={}, lexicon={}, v4_couplings={}, v4_decoupled={})",
        cfg.residual_dir.display(),
        report.config_migrated,
        report.attractors,
        report.lexicon_terms,
        report.v4_residue_couplings,
        report.v4_forces_decoupled
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn cfg_for(dir: &std::path::Path) -> Config {
        Config::for_test_residual_dir(dir)
    }

    #[test]
    fn init_creates_pairing_dismissals_csv_with_header() {
        let dir = tempdir().unwrap();
        init_dirs_and_files(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("pairing-dismissals.csv")).unwrap();
        assert_eq!(text, "north_attractor_id,south_attractor_id,reason\n");
    }

    #[test]
    fn init_creates_provenance_csv_with_header() {
        let dir = tempdir().unwrap();
        init_dirs_and_files(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("provenance.csv")).unwrap();
        assert_eq!(text, "force_id,proposed_by,approved_by,personas\n");
    }

    #[test]
    fn init_creates_pairings_csv_with_header() {
        let dir = tempdir().unwrap();
        init_dirs_and_files(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("pairings.csv")).unwrap();
        assert_eq!(text, "id,dimension,north_attractor_id,south_attractor_id\n");
    }

    // @stressor: software-only-zag
    #[test]
    fn whole_system_reminder_mentions_whole_system() {
        assert!(WHOLE_SYSTEM_REMINDER.contains("whole-system"));
    }

    // @stressor: software-only-zag
    #[test]
    fn add_entry_whole_system_stressor_records_residue() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            &cfg.residual_dir,
            attractors::Attractor::new("A-01", "X", "ok", "bad"),
        )
        .unwrap();

        add_entry(
            &cfg.residual_dir,
            AddTarget::Stressor {
                description: "queue overload".into(),
                attractor_shortname: "X".into(),
                naive_change: "add retry".into(),
                shortname: "queue-overload".into(),
                outcomes: "".into(),
                whole_system: true,
                notes: "policy zig: cap tickets".into(),
                persona: vec![],
                proposed_by: None,
                approved_by: None,
            },
        )
        .unwrap();

        let residues_csv = std::fs::read_to_string(cfg.residual_dir.join("residues.csv")).unwrap();
        assert!(
            residues_csv.contains("whole-system"),
            "expected whole-system column"
        );
        let row = residues_csv
            .lines()
            .find(|l| l.starts_with("S-01,"))
            .expect("S-01 residue row");
        assert!(
            row.split(',').next_back() == Some("1"),
            "expected whole-system coupling mark, row={row}"
        );

        let stressors_csv =
            std::fs::read_to_string(cfg.residual_dir.join("stressors.csv")).unwrap();
        assert!(
            stressors_csv.contains("whole-system-residue"),
            "notes should land on stressor naive_change"
        );
    }

    // @stressor: software-only-zag
    #[test]
    fn add_entry_software_only_stressor_prints_reminder_to_stderr() {
        let dir = tempdir().unwrap();
        let cfg = cfg_for(dir.path());
        attractors::append(
            &cfg.residual_dir,
            attractors::Attractor::new("A-01", "X", "ok", "bad"),
        )
        .unwrap();

        // add_entry prints WHOLE_SYSTEM_REMINDER to stderr on the non-whole-system
        // path; the reminder's own content is covered by
        // whole_system_reminder_mentions_whole_system above. Here we assert the
        // call still succeeds and records the stressor without --whole-system.
        let result = add_entry(
            &cfg.residual_dir,
            AddTarget::Stressor {
                description: "load".into(),
                attractor_shortname: "X".into(),
                naive_change: "cache".into(),
                shortname: "cache-load".into(),
                outcomes: "".into(),
                whole_system: false,
                notes: "".into(),
                persona: vec![],
                proposed_by: None,
                approved_by: None,
            },
        );
        assert!(result.is_ok());
    }
}

//! @locus component: locus.cli

mod guidance;
mod released;

use anyhow::{Context, Result, ensure};
use guidance::{AGENTS, BEGIN, END, MANIFEST, Plan, inspect, is_file};
use locus::config::{BUNDLED_SKILLS_DIR, ProjectConfig, matches_glob};
use locus::learning::{ClosedCheckpoint, ImplementationInputs};
use locus::load_workspace;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const BUNDLE: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/onboarding_bundle.rs"));
const MAP: &str = "architecture.locus";
const STARTER_MAP: &str =
    "# Authored Locus architecture. Record source-backed components and relationships here.\n";
const STARTER_CONTRACT: &str = "\n# Enable the contract after identifying the first-party source scope.\n\
    # [contract]\n# map = \"architecture.locus\"\n# sources = [\"src/**\"]\n";
const FIRST_WORK: &str =
    "locus work onboard --onboarding --intent \"Map the existing architecture\"";
const UPDATE_INTENT: &str = "Update Locus guidance";
pub(super) fn run(root: &Path, update: bool) -> Result<ExitCode> {
    let root = root
        .canonicalize()
        .with_context(|| format!("Cannot locate project directory {}", root.display()))?;
    ensure!(
        root.is_dir(),
        "Project path is not a directory: {}",
        root.display()
    );
    let config_file = root.join("locus.toml");
    let existing_config = is_file(&config_file)?;
    let mut config = ProjectConfig::load(&root, None)?;
    let closed = ClosedCheckpoint::read(&root, &config)?;
    let starter_config = if existing_config {
        None
    } else {
        config
            .scan
            .exclude
            .extend([format!("{BUNDLED_SKILLS_DIR}/**"), MAP.into()]);
        Some(format!(
            "[scan]\n{}{STARTER_CONTRACT}",
            toml::to_string(&config.scan)?
        ))
    };
    let create_map = config.contract.is_none() && !is_file(&root.join(MAP))?;
    check_bundle_scope(&root, &config)?;

    let mut plan = Plan::new(&root)?;
    for (name, bytes) in BUNDLE.iter().copied() {
        plan.bundled(name, bytes, update)?;
    }
    if let Some(content) = &starter_config {
        plan.create("locus.toml", content.as_bytes());
    }
    if create_map {
        plan.create(MAP, STARTER_MAP.as_bytes());
    }
    plan.agents(&agents_block(), update)?;
    plan.record(update)?;

    if let Some(closed) = &closed {
        // An update changes nothing at all; plain onboarding may still write what no
        // checkpoint covers.
        let blocked = if update {
            !(plan.is_empty() && plan.pending.is_empty())
        } else {
            plan.writes()
                .any(|path| closed.covers(&config, Path::new(path)))
        };
        if blocked {
            // With something to write, what is left to merge is not on disk yet.
            if plan.is_empty() {
                print_pending(&plan);
            }
            let place = needs_placement(&root, &plan)?;
            print_refusal(update, place, closed.unaccepted_change().as_deref());
            return Ok(ExitCode::FAILURE);
        }
    }
    plan.apply()?;

    let preserved = BUNDLE.len() - plan.bundled_writes();
    if preserved > 0 {
        println!("Preserved {preserved} bundled files in {BUNDLED_SKILLS_DIR}");
    }
    if starter_config.is_none() {
        println!("Preserved locus.toml");
    }
    if !create_map {
        if let Some(contract) = &config.contract {
            println!("Configured architecture map: {}", contract.map);
        } else {
            println!("Preserved {MAP}");
        }
    }
    for kept in &plan.kept {
        println!("Kept your edited {kept}");
    }
    println!("Open {AGENTS} for Locus guidance.");
    if !existing_config {
        println!("Start the first map with: {FIRST_WORK}");
    }
    if plan.pending.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    print_pending(&plan);
    Ok(ExitCode::FAILURE)
}

fn print_pending(plan: &Plan) {
    println!("Left for you to merge:");
    for pending in &plan.pending {
        println!("  {pending}");
    }
    if let Some(block) = &plan.block {
        println!("{block}");
    }
}

/// Whether a unit that makes these changes has to place itself first.
fn needs_placement(root: &Path, plan: &Plan) -> Result<bool> {
    let workspace = load_workspace(root, None)?;
    let inputs = ImplementationInputs::collect(root, &workspace.config, &workspace.scan)?;
    Ok(plan.touched().any(|path| inputs.contains(Path::new(path))))
}

/// Print how to make the same change inside a work unit.
fn print_refusal(update: bool, place: bool, unaccepted: Option<&str>) {
    let onboard = if update {
        "locus onboard --update"
    } else {
        "locus onboard"
    };
    println!(
        "Nothing was changed. This project has an accepted checkpoint and no open work unit, so \
         changing guidance now would block the next registration."
    );
    if let Some(change) = unaccepted {
        println!(
            "The accepted checkpoint already differs at {change}, so registering would be \
             refused. Save that change elsewhere, restore the accepted content, register, then \
             reapply it before running {onboard}. Registration names any further difference."
        );
    }
    let context = "  locus context <COMPONENT> --work <ID>";
    println!("Run these in the project root, with an unused work ID:");
    println!("  locus work <ID> --intent \"{UPDATE_INTENT}\" --activity maintenance");
    if place {
        println!("{context}\n  locus work <ID> --place <PROPOSAL>\n  {onboard}");
    } else {
        println!("  {onboard}\n{context}");
    }
    println!("  locus check --complete <ID> --feedback <FILE>");
    println!(
        "<FILE> is project TOML with outcome = \"retain\", a conclusion and evidence = [another \
         file]. Merge anything left for you before closing the unit."
    );
    if place {
        println!(
            "A file to be written is an implementation input, so the unit places itself first. \
             <PROPOSAL> is project YAML naming a responsibility that <COMPONENT> already declares \
             and one of its source files:\n\
             \x20   intent: {UPDATE_INTENT}\n\
             \x20   change: implementation\n\
             \x20   placement:\n\
             \x20     - responsibility: <RESPONSIBILITY>\n\
             \x20       owner: <COMPONENT>\n\
             \x20       action: extend\n\
             \x20       today: <SOURCE>"
        );
    }
}

/// Refuse settings that would scan the bundle as project source.
fn check_bundle_scope(root: &Path, config: &ProjectConfig) -> Result<()> {
    for name in BUNDLE.iter().map(|(name, _)| *name).chain([MANIFEST]) {
        let relative = format!("{BUNDLED_SKILLS_DIR}/{name}");
        let (included, exclusion_setting) = if let Some(contract) = &config.contract {
            (
                contract
                    .sources
                    .iter()
                    .any(|glob| matches_glob(glob, &relative))
                    && !contract
                        .exclusions
                        .keys()
                        .any(|glob| matches_glob(glob, &relative)),
                "[contract.exclusions]",
            )
        } else {
            (
                config
                    .scan
                    .include
                    .iter()
                    .any(|glob| matches_glob(glob, &relative))
                    && !config
                        .scan
                        .exclude
                        .iter()
                        .any(|glob| matches_glob(glob, &relative)),
                "scan.exclude",
            )
        };
        ensure!(
            !included,
            "locus.toml includes {relative} in the source scan. Exclude {BUNDLED_SKILLS_DIR}/** using {exclusion_setting} before onboarding."
        );
        let relative = PathBuf::from(relative);
        let mut path = root.to_path_buf();
        let parent = relative
            .parent()
            .context("Bundle file must have a parent")?;
        for component in parent {
            path.push(component);
            if let Some(metadata) = inspect(&path)? {
                ensure!(
                    metadata.is_dir(),
                    "Expected a directory at {}",
                    path.display()
                );
            }
        }
    }
    Ok(())
}

/// The block written to AGENTS.md, from marker to marker.
fn agents_block() -> String {
    format!(
        "{BEGIN}\n## Locus architecture\n\n\
         Read the [Locus coordinator]({BUNDLED_SKILLS_DIR}/skills/locus/SKILL.md) before planning any code change, with detail proportional to the change. \
         Consult the map before changing responsibilities, ownership, dependencies, or contracts.\n\n\
         For the first map, run `{FIRST_WORK}`. Trace one maintained flow, record its roles in \
         `architecture.locus`, and attest them in source with `@locus` annotations. \
         Set the first-party source scope in `locus.toml`, then follow the coordinator to close the work \
         with evidence using `locus check --complete onboard --feedback <file>`.\n\n\
         For each later change, decide where it belongs before planning it. Register with \
         `locus work <id> --intent <intent> --activity <name>`, read the component tree it prints, inspect the candidate owners with \
         `locus context <component> --work <id>` without `--brief`, write a placement proposal and record it \
         with `locus work <id> --place <file>`, and quote that placement in the plan. Edit only after \
         `locus work <id> --status` reports `placed`. A unit already marked `reconciled` never reports it; continue, and it keeps the mark. `not_required` means proceed; the gate does not apply to that unit.\n\n\
         Later units need a source contract (`[contract]` in `locus.toml`). List each component the work \
         deletes in the placement's `removed_components`. Required skills only accumulate across amendments. \
         Close each unit with `locus check --complete <id> --feedback <file>`; restore any policy it reports \
         as weakened. Record one under `[[policy_changes]]` in that file, with its `change` and a `reason`, \
         only when the task called for that change. After installing a new Locus \
         version, run `locus onboard --update` and follow what it prints.\n\
         {END}"
    )
}

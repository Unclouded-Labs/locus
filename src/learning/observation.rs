//! @locus component: locus.learning
//! @locus responsibility: Decide what a work baseline observes and which observed dependencies are new at completion.
//! @locus depends: locus.config
//! @locus depends: locus.graph
//! @locus depends: locus.observe
//! @locus depends: locus.scanner
//! @locus depends: locus.workspace
//! @locus depends: locus.workspace_bundle
//! The observed dependencies of a work baseline, and what has joined them since.

use super::{ObservedBaseline, PlacementState, WorkBaseline, placement_state};
use crate::config::ProjectConfig;
use crate::graph::RelationshipKind;
use crate::observe::{ObservationReport, observe_rust, observe_rust_defined_items};
use crate::scanner::collect_source_files;
use crate::{LoadedWorkspace, load_workspace_with};
use anyhow::Result;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// A dependency as subject and target components.
type Edge = (String, String);

/// The dependencies observed now that a placed unit's baseline neither observed nor declared.
#[derive(Debug, Default)]
pub struct NewDependencies {
    /// New dependencies as subject and target components.
    pub edges: BTreeSet<Edge>,
    /// Those of [`Self::edges`] that the source scope and observation settings at registration
    /// do not show.
    pub revealed: BTreeSet<Edge>,
    /// What leaves dependencies unverified: no crate root could be observed, or a module of
    /// the crate is outside the source scope. Each says how to recover.
    pub unverified: Vec<String>,
    /// What to tell the user about how the observations were compared.
    pub note: Option<&'static str>,
}

const NOT_OBSERVED: &str =
    "Observed dependencies not compared: none were observed when the work was registered";
const BOTH_VIEWS: &str = "Observed dependencies compared under both the registered and the \
                          current source scope and observation settings";

/// Observe the dependencies of the configured Rust crate, if one is configured.
///
/// The result carries the entry and the settings that decide what can be seen, so that
/// completion can observe under them again.
///
/// # Errors
/// Returns an error when the crate cannot be observed.
pub fn observed_dependencies(
    root: &Path,
    workspace: &LoadedWorkspace,
) -> Result<Option<ObservedBaseline>> {
    let observation = &workspace.config.observation;
    let Some(entry) = &observation.rust_entry else {
        return Ok(None);
    };
    let report = observe_rust(root, entry, workspace)?;
    let entry = report.scope.entry.clone();
    let seen = Seen::from(report);
    Ok(Some(ObservedBaseline {
        entry,
        settings: settings(&workspace.config)?,
        ambiguous_items: Some(observation.ambiguous_items.clone()),
        skipped: seen.outside,
        edges: seen.edges,
    }))
}

/// The settings that decide what an observation can see, as a baseline records them.
fn settings(config: &ProjectConfig) -> Result<String> {
    // The contract selects the sources when present, so its scope decides what is seen too.
    let scope = config.contract.as_ref().map(|contract| {
        (
            &contract.sources,
            contract.exclusions.keys().collect::<Vec<_>>(),
        )
    });
    Ok(serde_json::to_string(&(
        &config.scan,
        &config.observation.ambiguous_items,
        scope,
    ))?)
}

/// What one observation of a crate root found.
#[derive(Debug, Clone, Default)]
struct Seen {
    /// Observed dependencies.
    edges: BTreeSet<Edge>,
    /// Module files that exist and that the source scope left out.
    outside: BTreeSet<String>,
}

impl From<ObservationReport> for Seen {
    fn from(report: ObservationReport) -> Self {
        Self {
            outside: report
                .scope
                .coverage
                .skipped_modules
                .iter()
                .filter_map(|skipped| skipped.outside_scan.clone())
                .collect(),
            edges: report
                .dependencies
                .into_iter()
                .filter(|edge| !edge.observations.is_empty())
                .map(|edge| (edge.subject, edge.target))
                .collect(),
        }
    }
}

/// Compare the dependencies observed now with those of a work unit's baseline.
///
/// The current tree is observed under the source scope and settings of the registration and
/// under the current ones, from the registered crate root and the configured one, and every
/// dependency either view finds counts. The registered reviewed ambiguous items apply to both,
/// so adding one hides nothing; one without a unique definition there is left out, which only
/// releases what it held. A module of the crate that the current view leaves out, or the
/// registered one when the current view cannot observe that root, leaves the dependencies
/// unverified unless it was left out at registration too.
///
/// Empty, without observing, for a unit that completion does not review: one without a
/// placement, or a completed one.
///
/// # Errors
/// Returns an error when a work record cannot be read or the crate cannot be observed.
pub fn new_dependencies(
    root: &Path,
    id: &str,
    workspace: &LoadedWorkspace,
) -> Result<NewDependencies> {
    let status = placement_state(root, id)?;
    if status.state == PlacementState::Closed || status.revision.is_none() {
        return Ok(NewDependencies::default());
    }
    let baseline = WorkBaseline::load(root, id)?;
    let Some(before) = &baseline.observed else {
        return Ok(NewDependencies {
            note: Some(NOT_OBSERVED),
            ..NewDependencies::default()
        });
    };
    // Completion then reports `contract_required` alone, and nothing is comparable.
    if workspace.config.contract.is_none() && baseline.contract.is_some() {
        return Ok(NewDependencies::default());
    }
    let ambiguous = before
        .ambiguous_items
        .clone()
        .unwrap_or_else(|| recorded_items(&before.settings));
    let current = if workspace.config.observation.ambiguous_items == ambiguous {
        Cow::Borrowed(workspace)
    } else {
        let mut view = workspace.clone();
        view.config
            .observation
            .ambiguous_items
            .clone_from(&ambiguous);
        Cow::Owned(view)
    };
    let registered = registered_view(root, &baseline, &current)?;
    let configured = workspace
        .config
        .observation
        .rust_entry
        .as_deref()
        .map(without_current_dir);
    let entries: BTreeSet<PathBuf> = std::iter::once(PathBuf::from(&before.entry))
        .chain(configured.clone())
        .collect();

    let by_registered = observe_entries(root, &entries, registered.as_ref().unwrap_or(&current))?;
    let by_current = if registered.is_some() {
        observe_entries(root, &entries, &current)?
    } else {
        by_registered.clone()
    };
    if by_registered.is_empty() && by_current.is_empty() {
        return Ok(NewDependencies {
            unverified: vec![unobservable(&entries)],
            ..NewDependencies::default()
        });
    }
    let union = |seen: &BTreeMap<PathBuf, Seen>| -> BTreeSet<Edge> {
        seen.values().flat_map(|seen| seen.edges.clone()).collect()
    };
    let (seen_before, seen_now) = (union(&by_registered), union(&by_current));
    // The current view decides for a root it observes.
    let outside: BTreeSet<_> = entries
        .iter()
        .filter_map(|entry| by_current.get(entry).or_else(|| by_registered.get(entry)))
        .flat_map(|seen| seen.outside.iter())
        .filter(|file| !before.skipped.contains(*file))
        .collect();
    let mut edges: BTreeSet<_> = seen_before
        .union(&seen_now)
        .filter(|edge| !before.edges.contains(*edge))
        .cloned()
        .collect();
    // A dependency the baseline declares is not new, and a placement cannot add it.
    for declared in &baseline.graph.relationships {
        if declared.kind == RelationshipKind::DependsOn {
            edges.remove(&(declared.from.clone(), declared.to.clone()));
        }
    }
    let revealed = edges.difference(&seen_before).cloned().collect();
    let changed = before.settings != settings(&workspace.config)?
        || configured.as_deref() != Some(Path::new(&before.entry));
    Ok(NewDependencies {
        edges,
        revealed,
        unverified: outside
            .into_iter()
            .map(|file| {
                format!(
                    "{file} is a module of the crate outside the source scope, so its \
                     dependencies cannot be observed; include it in the contract sources, \
                     remove any matching exclusion, and attribute it, or remove the `mod`"
                )
            })
            .collect(),
        note: changed.then_some(BOTH_VIEWS),
    })
}

/// The reviewed ambiguous items in a baseline's settings, for one saved before they were
/// recorded on their own.
fn recorded_items(settings: &str) -> BTreeMap<String, String> {
    serde_json::from_str::<serde_json::Value>(settings)
        .ok()
        .and_then(|value| serde_json::from_value(value.get(1)?.clone()).ok())
        .unwrap_or_default()
}

/// The current tree under the source scope recorded at registration, unless that is the
/// current scope.
///
/// The current map supplies the declarations.
fn registered_view(
    root: &Path,
    baseline: &WorkBaseline,
    current: &LoadedWorkspace,
) -> Result<Option<LoadedWorkspace>> {
    // Without either, the scope at registration is unknown.
    if baseline.contract.is_none() && baseline.scan.is_none() {
        return Ok(None);
    }
    let mut config = current.config.clone();
    config.contract = baseline.contract.clone().map(|mut contract| {
        if let Some(now) = &current.config.contract {
            contract.map.clone_from(&now.map);
        }
        contract
    });
    if let Some(scan) = &baseline.scan {
        config.scan.clone_from(scan);
    }
    if config.contract == current.config.contract && config.scan == current.config.scan {
        return Ok(None);
    }
    load_workspace_with(root, config, current.config_source.clone()).map(Some)
}

/// What each entry that `view` scans shows.
fn observe_entries(
    root: &Path,
    entries: &BTreeSet<PathBuf>,
    view: &LoadedWorkspace,
) -> Result<BTreeMap<PathBuf, Seen>> {
    let files: BTreeSet<_> = collect_source_files(root, &view.config)?
        .files
        .into_iter()
        .map(|(file, _)| PathBuf::from(file))
        .collect();
    entries
        .iter()
        .filter(|entry| files.contains(*entry))
        .map(|entry| {
            let report = observe_rust_defined_items(root, entry, view)?;
            Ok((entry.clone(), Seen::from(report)))
        })
        .collect()
}

/// Why none of `entries` can be observed, and how to recover.
fn unobservable(entries: &BTreeSet<PathBuf>) -> String {
    let names: Vec<_> = entries
        .iter()
        .map(|entry| entry.display().to_string())
        .collect();
    let (verb, pronoun) = if names.len() == 1 {
        ("is", "it")
    } else {
        ("are", "one")
    };
    format!(
        "no crate root can be observed: {} {verb} missing from the source scope; restore \
         {pronoun}, or set observation.rust_entry to where it moved",
        names.join(" and ")
    )
}

/// The path without its `.` components, as an observed entry is written.
fn without_current_dir(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| *part != Component::CurDir)
        .collect()
}

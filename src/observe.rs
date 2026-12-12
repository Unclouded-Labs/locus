//! @locus component: locus.observe
//! @locus description: Compares bounded Rust structural observations with declared dependencies.
//! @locus responsibility: Resolve selected Rust references between annotated source scopes.
//! @locus responsibility: Report declared and structural witnesses separately without changing the declared graph.
//! @locus responsibility: Build an effective dependency graph from explicitly accepted Rust witnesses and declarations.
//! @locus responsibility: Keep unresolved attribution and contract interpretation outside effective dependency support.
//! @locus owns: locus.structural_observation
//! @locus depends: locus.config
//! @locus depends: locus.workspace_bundle
//! @locus depends: locus.facts
//! @locus depends: locus.graph
//! @locus depends: locus.scanner
//! @locus boundary: analysis

mod rust;

use crate::LoadedWorkspace;
use crate::facts::{
    AttributionCandidate, ObservationScope, Provenance, UnresolvedEvidence, UnresolvedReason,
};
pub use crate::facts::{EvidenceKind, RustCoverage, SkippedModule, SourcePoint, SymbolEvidence};
use crate::graph::{ArchitecturalGraph, RelationshipKind, StructuralDependencies};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Interpretation of the available declaration and observation evidence for a dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyStatus {
    /// A declaration and at least one supported structural witness are present.
    Corroborated,
    /// A structural witness exists without a matching declaration.
    PotentialUndeclaredDependency,
    /// A declaration exists without a witness in this run's observation scope.
    DeclaredButUncorroborated,
}

impl DependencyStatus {
    /// Label used in a human-readable observation report.
    pub fn label(self) -> &'static str {
        match self {
            Self::Corroborated => "corroborated",
            Self::PotentialUndeclaredDependency => "potential undeclared dependency",
            Self::DeclaredButUncorroborated => "declared but uncorroborated",
        }
    }
}

/// Evidence for one directed dependency, with declaration and observation kept distinct.
#[derive(Debug, Serialize)]
pub struct DependencyObservation {
    /// Referencing or declaring component ID.
    pub subject: String,
    /// Referenced or declared target component ID.
    pub target: String,
    /// Relationship category shared with the declared graph.
    pub relationship: RelationshipKind,
    /// Interpretation of the evidence collected by this observer.
    pub status: DependencyStatus,
    /// Source annotations that declare the edge.
    pub declarations: Vec<Provenance>,
    /// Independently resolved Rust reference witnesses.
    pub observations: Vec<SymbolEvidence>,
}

/// Independent structural observations and their comparison with declared dependencies.
#[derive(Debug, Serialize)]
pub struct ObservationReport {
    /// Evidence mode used in this report.
    pub observation_mode: &'static str,
    /// Scope of any implementation conformance claim.
    pub implementation_conformance: &'static str,
    /// Dependency coverage of the selected observer.
    pub dependency_coverage: crate::config::DependencyCoverage,
    /// Scope of structural evidence in this report.
    #[serde(flatten)]
    pub scope: ObservationScope,
    /// Dependencies supported by at least one declaration or observation.
    pub dependencies: Vec<DependencyObservation>,
}

const LIMITS: &[&str] = &[
    "One selected Rust crate, through inline and conventional mod declarations and literal relative path attributes within the configured scan.",
    "Paths through visible module declarations, crate-relative qualifiers, and supported imports or aliases. An associated-member path establishes the base item reference.",
    "Scope follows annotations attached to modules or module-level items as documentation. The nearest supported explicit scope wins.",
    "Import declarations alone are not usage evidence. Glob resolution, re-export chains, macros, generated source, and runtime dispatch are outside this observer.",
    "Conditional modules and module-level items are skipped. Conditional syntax inside an item does not establish active build behavior.",
    "Conflicting or reviewed ambiguous anchors and unresolved contract interpretation remain separate from accepted dependencies.",
    "Uncorroborated means no supported witness was found. Pairs with neither evidence kind are unknown and are omitted.",
];

type EdgeEvidence = (Vec<Provenance>, Vec<SymbolEvidence>);

/// Observe Rust dependencies under an explicit crate entry and compare with the declared graph.
///
/// # Errors
/// Returns an error if the selected crate root is outside the scan, unreadable, or unparsable.
pub fn observe_rust(
    root: &Path,
    entry: &Path,
    workspace: &LoadedWorkspace,
) -> Result<ObservationReport> {
    observe(root, entry, workspace, true)
}

/// [`observe_rust`], leaving out the reviewed ambiguous items that have no unique definition
/// in the crate.
///
/// Leaving one out only releases the references it would hold, so this hides no dependency.
///
/// # Errors
/// Returns an error if the selected crate root is outside the scan, unreadable, or unparsable.
pub fn observe_rust_defined_items(
    root: &Path,
    entry: &Path,
    workspace: &LoadedWorkspace,
) -> Result<ObservationReport> {
    observe(root, entry, workspace, false)
}

fn observe(
    root: &Path,
    entry: &Path,
    workspace: &LoadedWorkspace,
    strict: bool,
) -> Result<ObservationReport> {
    let rust::Collected {
        entry,
        coverage,
        witnesses,
        mut unresolved,
        ambiguous_references,
        unresolved_paths,
        unanchored_files,
    } = rust::collect(root, entry, workspace, strict)?;
    let dependencies = classify_dependencies(&workspace.graph, witnesses, &mut unresolved);
    Ok(ObservationReport {
        observation_mode: "rust_structural",
        implementation_conformance: "not_independently_verified",
        dependency_coverage: crate::config::DependencyCoverage {
            status: crate::config::DependencyCoverageStatus::Partial,
            scope: Some(format!(
                "Supported Rust references in the crate rooted at {entry}"
            )),
            evidence: None,
        },
        scope: ObservationScope {
            entry,
            limits: LIMITS.iter().map(|limit| (*limit).to_string()).collect(),
            coverage,
            ambiguous_references,
            unresolved_paths,
            unanchored_files,
            unresolved_evidence: unresolved,
        },
        dependencies,
    })
}

fn classify_dependencies(
    graph: &ArchitecturalGraph,
    witnesses: impl IntoIterator<Item = (String, String, SymbolEvidence)>,
    unresolved: &mut Vec<UnresolvedEvidence>,
) -> Vec<DependencyObservation> {
    let mut edges: BTreeMap<_, EdgeEvidence> = BTreeMap::new();
    let mut contracts = BTreeSet::new();
    for relationship in &graph.relationships {
        if relationship.kind == RelationshipKind::DependsOn {
            edges
                .entry((relationship.from.clone(), relationship.to.clone()))
                .or_default()
                .0
                .push(relationship.provenance.clone());
        } else if relationship.kind == RelationshipKind::Implements && relationship.resolved {
            contracts.insert((relationship.from.as_str(), relationship.to.as_str()));
        }
    }
    for (subject, target, evidence) in witnesses {
        let has_contract = contracts.contains(&(subject.as_str(), target.as_str()));
        let pair = (subject, target);
        if has_contract
            && edges
                .get(&pair)
                .is_none_or(|(declared, _)| declared.is_empty())
        {
            let candidate = |component: String, location: Option<&SourcePoint>| {
                location
                    .into_iter()
                    .map(|anchor| AttributionCandidate {
                        component: component.clone(),
                        anchor: anchor.clone(),
                    })
                    .collect()
            };
            unresolved.push(UnresolvedEvidence {
                subject_candidates: candidate(pair.0, evidence.subject_anchor.as_ref()),
                target_candidates: candidate(pair.1, evidence.target_anchor.as_ref()),
                witness: evidence,
                reason: UnresolvedReason::ContractInterpretation,
                detail: "This pair already has an implements relationship. The reference alone does not establish a separate architectural dependency.".to_string(),
            });
        } else {
            edges.entry(pair).or_default().1.push(evidence);
        }
    }
    unresolved.sort_by(|a, b| {
        let a = &a.witness;
        let b = &b.witness;
        (&a.reference.file, a.reference.line, a.column).cmp(&(
            &b.reference.file,
            b.reference.line,
            b.column,
        ))
    });
    edges
        .into_iter()
        .map(|((subject, target), (declarations, mut observations))| {
            observations.sort_by(|a, b| {
                (&a.reference.file, a.reference.line, a.column).cmp(&(
                    &b.reference.file,
                    b.reference.line,
                    b.column,
                ))
            });
            let status = if observations.is_empty() {
                DependencyStatus::DeclaredButUncorroborated
            } else if declarations.is_empty() {
                DependencyStatus::PotentialUndeclaredDependency
            } else {
                DependencyStatus::Corroborated
            };
            DependencyObservation {
                subject,
                target,
                relationship: RelationshipKind::DependsOn,
                status,
                declarations,
                observations,
            }
        })
        .collect()
}

fn accepted(dependencies: Vec<DependencyObservation>) -> StructuralDependencies {
    dependencies
        .into_iter()
        .filter(|edge| !edge.observations.is_empty())
        .map(|edge| ((edge.subject, edge.target), edge.observations))
        .collect()
}

pub(crate) fn project_observations(
    baseline: &ArchitecturalGraph,
    scope: &ObservationScope,
    declared: &ArchitecturalGraph,
    expected_absent: &BTreeSet<(String, String)>,
) -> StructuralDependencies {
    let accepted_witnesses = baseline.structural_dependencies().into_iter().flat_map(
        |((subject, target), witnesses)| {
            witnesses
                .into_iter()
                .map(move |witness| (subject.clone(), target.clone(), witness))
        },
    );
    let pending_contracts = scope.unresolved_evidence.iter().filter_map(|entry| {
        if entry.reason != UnresolvedReason::ContractInterpretation {
            return None;
        }
        Some((
            entry.subject_candidates.first()?.component.clone(),
            entry.target_candidates.first()?.component.clone(),
            entry.witness.clone(),
        ))
    });
    let witnesses = accepted_witnesses
        .chain(pending_contracts)
        .filter(|(subject, target, _)| {
            !expected_absent.contains(&(subject.clone(), target.clone()))
        });
    accepted(classify_dependencies(declared, witnesses, &mut Vec::new()))
}

/// Derive a graph from declarations and accepted direct Rust symbol references.
///
/// # Errors
/// Returns an error if the selected Rust observation cannot be run or the workspace uses an authored contract.
pub fn effective_rust_graph(
    root: &Path,
    entry: &Path,
    workspace: &LoadedWorkspace,
) -> Result<ArchitecturalGraph> {
    ensure!(
        workspace.config.contract.is_none(),
        "The authored architecture contract supplies the graph; use Rust observations to challenge it"
    );
    let report = observe_rust(root, entry, workspace)?;
    let mut graph = ArchitecturalGraph::build_with_observations(
        workspace.facts.clone(),
        accepted(report.dependencies),
    );
    graph.observation_mode = "effective_rust".to_string();
    graph.observation_scope = Some(report.scope);
    graph.dependency_coverage = report.dependency_coverage;
    graph.record_dependency_knowledge(&workspace.config.dependency_records);
    Ok(graph)
}

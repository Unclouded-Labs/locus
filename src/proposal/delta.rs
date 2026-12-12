//! @locus component: locus.proposal
//! Semantic, declaration, and structural evidence comparisons.

use crate::facts::{ArchitecturalFact, FactKind, ObservationScope, SymbolEvidence};
use crate::graph::{ArchitecturalGraph, ComponentNode, RelationshipKind};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Declaration {
    pub(super) component: String,
    #[serde(flatten)]
    pub(super) kind: FactKind,
}

impl Declaration {
    pub(super) fn new(component: &str, kind: FactKind) -> Self {
        Self {
            component: component.to_string(),
            kind,
        }
    }

    pub(super) fn from_fact(fact: &ArchitecturalFact) -> Option<Self> {
        match (&fact.component, &fact.kind) {
            (Some(component), kind) if !matches!(kind, FactKind::InvalidAnnotation { .. }) => {
                Some(Self::new(component, kind.clone()))
            }
            _ => None,
        }
    }

    pub(super) fn label(&self) -> String {
        match &self.kind {
            FactKind::InvalidAnnotation { .. } | FactKind::ComponentDeclaration => {
                format!("component '{}'", self.component)
            }
            FactKind::Description(value) => format!("{} description {value}", self.component),
            FactKind::Kind(value) => format!("{} kind {value}", self.component),
            FactKind::Boundary(value) => format!("{} belongs to {value}", self.component),
            FactKind::Responsibility(value) => {
                format!("{} has responsibility {value}", self.component)
            }
            FactKind::Owns(value) => format!("{} owns {value}", self.component),
            FactKind::Depends(value) => format!("{} depends on {value}", self.component),
            FactKind::Implements(value) => format!("{} implements {value}", self.component),
            FactKind::Constraint(value) => format!("{} is subject to {value}", self.component),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Action {
    Add,
    Remove,
}

/// An addition or removal of an architectural claim.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GraphChange {
    action: Action,
    #[serde(flatten)]
    declaration: Declaration,
}

impl GraphChange {
    pub(super) fn parts(&self) -> (Action, &Declaration) {
        (self.action, &self.declaration)
    }

    pub(super) fn touches_component(&self, id: &str) -> bool {
        self.declaration.component == id
            || matches!(&self.declaration.kind, FactKind::Depends(to) | FactKind::Implements(to) if to == id)
    }

    /// Format this change with its action and the relevant architectural IDs.
    pub fn label(&self) -> String {
        let sign = match self.action {
            Action::Add => "+",
            Action::Remove => "-",
        };
        format!("{sign} {}", self.declaration.label())
    }
}

/// Planned and actual changes compared against the same baseline.
#[derive(Debug, Serialize)]
pub struct ChangeComparison {
    /// Changes in the projection relative to the baseline.
    pub intended: Vec<GraphChange>,
    /// Changes in the later graph relative to the baseline.
    pub actual: Vec<GraphChange>,
    /// Intended changes present in the later graph.
    pub realized: Vec<GraphChange>,
    /// Intended changes absent from the later graph.
    pub missing: Vec<GraphChange>,
    /// Actual changes outside the projection.
    pub unexpected: Vec<GraphChange>,
}

impl ChangeComparison {
    fn new(intended: Vec<GraphChange>, actual: Vec<GraphChange>) -> Self {
        let missing = difference(&intended, &actual);
        Self {
            realized: difference(&intended, &missing),
            unexpected: difference(&actual, &intended),
            intended,
            actual,
            missing,
        }
    }
}

/// Change to an accepted structural witness between actual source scans.
#[derive(Debug, Serialize)]
pub struct EvidenceChange {
    action: Action,
    /// Added or removed structural witness with its original source location.
    pub witness: SymbolEvidence,
}

impl EvidenceChange {
    /// Format this evidence change with its source path and line.
    pub fn label(&self) -> String {
        let witness = &self.witness;
        let sign = if self.action == Action::Add { "+" } else { "-" };
        format!(
            "{sign} {} at {}:{} resolves to {}",
            witness.reference_path,
            witness.reference.file,
            witness.reference.line,
            witness.resolved_path
        )
    }
}

/// Architectural differences between a projection and the later source graph.
#[derive(Debug, Serialize)]
pub struct Comparison {
    /// Proposed semantic changes relative to the baseline.
    pub intended: Vec<GraphChange>,
    /// Semantic source changes relative to the baseline.
    pub actual: Vec<GraphChange>,
    /// Proposed changes realized by the later graph.
    pub realized: Vec<GraphChange>,
    /// Proposed changes absent in the later graph.
    pub missing: Vec<GraphChange>,
    /// Semantic changes outside the proposal.
    pub unexpected: Vec<GraphChange>,
    /// Differences in graph resolution or primary values for shared declarations.
    pub effective_mismatches: Vec<EffectiveMismatch>,
    /// Whether malformed annotations prevent a complete comparison.
    pub incomplete: bool,
    /// Evidence basis of the actual graph.
    pub observation_mode: String,
    /// Implementation status of the actual graph.
    pub implementation_conformance: String,
    /// Intended and actual changes to explicit claims in observation-backed mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration_delta: Option<ChangeComparison>,
    /// Actual changes to accepted Rust witnesses in observation-backed mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_delta: Option<Vec<EvidenceChange>>,
    /// Observer scope and coverage recorded before the change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_observation_scope: Option<ObservationScope>,
    /// Observer scope and coverage recorded after the change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_observation_scope: Option<ObservationScope>,
}

impl Comparison {
    /// Return whether the complete later graph realizes the projected architecture and declarations.
    pub fn matches(&self) -> bool {
        !self.incomplete
            && self.missing.is_empty()
            && self.unexpected.is_empty()
            && self.effective_mismatches.is_empty()
            && self
                .declaration_delta
                .as_ref()
                .is_none_or(|delta| delta.missing.is_empty() && delta.unexpected.is_empty())
    }
}

/// An effective graph property that differs between projection and actual declarations.
#[derive(Debug, Serialize)]
pub struct EffectiveMismatch {
    /// Component and property or directed relationship being compared.
    pub subject: String,
    /// Effective value in the baseline graph, when present.
    pub baseline: Option<String>,
    /// Effective value in the projected graph.
    pub projected: Option<String>,
    /// Effective value in the actual declared graph.
    pub actual: Option<String>,
}

/// Compare baseline, projected, and later graphs independently of line positions.
pub fn compare(
    baseline: &ArchitecturalGraph,
    projected: &ArchitecturalGraph,
    actual: &ArchitecturalGraph,
) -> Comparison {
    let ChangeComparison {
        intended,
        actual: actual_changes,
        realized,
        missing,
        unexpected,
    } = ChangeComparison::new(
        semantic_delta(baseline, projected),
        semantic_delta(baseline, actual),
    );
    let observed = baseline.observation_scope.is_some();
    Comparison {
        realized,
        missing,
        unexpected,
        effective_mismatches: effective_mismatches(baseline, projected, actual),
        incomplete: !baseline.invalid_annotations.is_empty()
            || !actual.invalid_annotations.is_empty(),
        intended,
        actual: actual_changes,
        observation_mode: actual.observation_mode.clone(),
        implementation_conformance: actual.implementation_conformance.clone(),
        declaration_delta: observed.then(|| {
            ChangeComparison::new(
                declaration_delta(baseline, projected),
                declaration_delta(baseline, actual),
            )
        }),
        evidence_delta: observed.then(|| evidence_delta(baseline, actual)),
        baseline_observation_scope: baseline.observation_scope.clone(),
        actual_observation_scope: actual.observation_scope.clone(),
    }
}

fn effective_mismatches(
    baseline: &ArchitecturalGraph,
    projected: &ArchitecturalGraph,
    actual: &ArchitecturalGraph,
) -> Vec<EffectiveMismatch> {
    let mut mismatches = Vec::new();
    for (id, expected) in &projected.components {
        if let Some(observed) = actual.components.get(id) {
            let original = baseline.components.get(id);
            for (property, baseline_value, expected_value, actual_value) in [
                (
                    "kind",
                    original.and_then(ComponentNode::primary_kind),
                    expected.primary_kind(),
                    observed.primary_kind(),
                ),
                (
                    "boundary",
                    original.and_then(ComponentNode::primary_boundary),
                    expected.primary_boundary(),
                    observed.primary_boundary(),
                ),
                (
                    "description",
                    original.and_then(ComponentNode::primary_description),
                    expected.primary_description(),
                    observed.primary_description(),
                ),
            ] {
                if expected_value != actual_value {
                    mismatches.push(EffectiveMismatch {
                        subject: format!("{id} primary {property}"),
                        baseline: baseline_value.map(str::to_string),
                        projected: expected_value.map(str::to_string),
                        actual: actual_value.map(str::to_string),
                    });
                }
            }
        }
    }
    let relationship_resolution = |graph: &ArchitecturalGraph| -> BTreeMap<_, _> {
        graph
            .relationships
            .iter()
            .filter(|edge| {
                matches!(
                    edge.kind,
                    RelationshipKind::DependsOn | RelationshipKind::Implements
                )
            })
            .map(|edge| {
                (
                    (edge.from.clone(), edge.kind, edge.to.clone()),
                    edge.resolved,
                )
            })
            .collect()
    };
    let baseline_resolution = relationship_resolution(baseline);
    let actual_resolution = relationship_resolution(actual);
    for ((from, kind, to), expected) in relationship_resolution(projected) {
        if let Some(observed) = actual_resolution.get(&(from.clone(), kind, to.clone()))
            && *observed != expected
        {
            mismatches.push(EffectiveMismatch {
                subject: format!("{from} {} {to} resolution", kind.label()),
                baseline: baseline_resolution
                    .get(&(from, kind, to))
                    .map(bool::to_string),
                projected: Some(expected.to_string()),
                actual: Some(observed.to_string()),
            });
        }
    }
    mismatches
}

pub(super) fn declaration_delta(
    before: &ArchitecturalGraph,
    after: &ArchitecturalGraph,
) -> Vec<GraphChange> {
    changes(&declarations(before), &declarations(after))
}

pub(super) fn semantic_delta(
    before: &ArchitecturalGraph,
    after: &ArchitecturalGraph,
) -> Vec<GraphChange> {
    if before.observation_scope.is_none() {
        return declaration_delta(before, after);
    }
    let semantic_facts = |graph: &ArchitecturalGraph| {
        declarations(graph)
            .into_iter()
            .filter(|fact| !matches!(fact.kind, FactKind::Depends(_)))
            .chain(
                graph
                    .relationships
                    .iter()
                    .filter(|edge| edge.kind == RelationshipKind::DependsOn)
                    .map(|edge| Declaration::new(&edge.from, FactKind::Depends(edge.to.clone()))),
            )
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    };
    changes(&semantic_facts(before), &semantic_facts(after))
}

fn declarations(graph: &ArchitecturalGraph) -> Vec<Declaration> {
    graph
        .declaration_facts()
        .iter()
        .filter_map(Declaration::from_fact)
        .collect()
}

fn changes(before: &[Declaration], after: &[Declaration]) -> Vec<GraphChange> {
    difference(after, before)
        .into_iter()
        .map(|declaration| GraphChange {
            action: Action::Add,
            declaration,
        })
        .chain(
            difference(before, after)
                .into_iter()
                .map(|declaration| GraphChange {
                    action: Action::Remove,
                    declaration,
                }),
        )
        .collect()
}

type WitnessKey<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a str, &'a str);

fn witnesses(graph: &ArchitecturalGraph) -> BTreeMap<WitnessKey<'_>, Vec<&SymbolEvidence>> {
    let mut result: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for edge in &graph.relationships {
        if let Some(evidence) = &edge.evidence {
            for witness in &evidence.observed {
                let key = (
                    edge.from.as_str(),
                    edge.to.as_str(),
                    witness.reference.file.as_str(),
                    witness.reference_item.as_deref(),
                    witness.resolved_path.as_str(),
                    witness.reference_path.as_str(),
                );
                result.entry(key).or_default().push(witness);
            }
        }
    }
    result
}

fn evidence_delta(before: &ArchitecturalGraph, after: &ArchitecturalGraph) -> Vec<EvidenceChange> {
    let before = witnesses(before);
    let after = witnesses(after);
    let mut changes = Vec::new();
    for (action, left, right) in [
        (Action::Add, &after, &before),
        (Action::Remove, &before, &after),
    ] {
        for (key, witnesses) in left {
            let shared = right.get(key).map_or(0, Vec::len);
            changes.extend(witnesses.iter().skip(shared).map(|witness| EvidenceChange {
                action,
                witness: (*witness).clone(),
            }));
        }
    }
    changes
}

fn difference<T: Ord + Clone>(left: &[T], right: &[T]) -> Vec<T> {
    let mut counts = BTreeMap::new();
    for item in right {
        *counts.entry(item).or_insert(0usize) += 1;
    }
    let mut result = Vec::new();
    for item in left {
        match counts.get_mut(item) {
            Some(count) if *count > 0 => *count -= 1,
            _ => result.push(item.clone()),
        }
    }
    result.sort_unstable();
    result
}

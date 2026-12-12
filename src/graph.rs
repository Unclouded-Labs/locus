//! @locus component: locus.graph
//! @locus description: Constructs the in-memory architectural graph of entities and relationships from normalized facts.
//! @locus responsibility: Build component, concept, boundary, responsibility, and constraint entities.
//! @locus responsibility: Resolve cross-component relationships while retaining unresolved and conflicting declarations for analysis.
//! @locus responsibility: Recover declaration facts and their provenance from saved graph maps.
//! @locus responsibility: Associate recorded dependency knowledge and coverage with graph evidence.
//! @locus owns: locus.architectural_graph
//! @locus depends: locus.config
//! @locus depends: locus.facts
//! @locus boundary: model

use crate::config::{DependencyCoverage, DependencyKnowledge, DependencyOrigin, DependencyRecord};
use crate::facts::{ArchitecturalFact, FactKind, ObservationScope, Provenance, SymbolEvidence};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const CONTRACT_KINDS: &[&str] = &["contract", "interface", "protocol", "trait"];

/// A value paired with the provenance of its declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedValue<T> {
    pub value: T,
    pub provenance: Provenance,
}

/// Component entity in the architectural graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentNode {
    pub id: String,
    pub declarations: Vec<Provenance>,
    pub descriptions: Vec<TrackedValue<String>>,
    pub kinds: Vec<TrackedValue<String>>,
    pub boundaries: Vec<TrackedValue<String>>,
    pub responsibilities: Vec<TrackedValue<String>>,
    pub owns: Vec<TrackedValue<String>>,
    pub depends: Vec<TrackedValue<String>>,
    pub implements: Vec<TrackedValue<String>>,
    pub constraints: Vec<TrackedValue<String>>,
}

impl ComponentNode {
    fn new(id: String) -> Self {
        Self {
            id,
            declarations: Vec::new(),
            descriptions: Vec::new(),
            kinds: Vec::new(),
            boundaries: Vec::new(),
            responsibilities: Vec::new(),
            owns: Vec::new(),
            depends: Vec::new(),
            implements: Vec::new(),
            constraints: Vec::new(),
        }
    }

    pub fn primary_boundary(&self) -> Option<&str> {
        self.boundaries.first().map(|v| v.value.as_str())
    }

    pub fn primary_kind(&self) -> Option<&str> {
        self.kinds.first().map(|v| v.value.as_str())
    }

    pub fn primary_description(&self) -> Option<&str> {
        self.descriptions.first().map(|v| v.value.as_str())
    }

    /// Returns true if the component explicitly declares a contract-like kind
    /// or omits `kind` altogether (when referenced by `implements`).
    pub fn is_contract_compatible(&self) -> bool {
        match self.primary_kind() {
            None => true,
            Some(kind) => CONTRACT_KINDS.contains(&kind),
        }
    }

    /// Returns true if the component explicitly declares itself as a contract.
    pub fn is_declared_contract(&self) -> bool {
        self.primary_kind()
            .is_some_and(|kind| CONTRACT_KINDS.contains(&kind))
    }
}

/// Concept entity representing architectural ownership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptNode {
    pub id: String,
    pub owners: Vec<TrackedValue<String>>,
}

/// Boundary entity grouping components logically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundaryNode {
    pub id: String,
    pub components: Vec<TrackedValue<String>>,
}

/// Architectural relationship categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipKind {
    DependsOn,
    Owns,
    HasResponsibility,
    BelongsToBoundary,
    Implements,
    SubjectToConstraint,
}

impl RelationshipKind {
    pub fn label(self) -> &'static str {
        match self {
            RelationshipKind::DependsOn => "depends on",
            RelationshipKind::Owns => "owns",
            RelationshipKind::HasResponsibility => "has responsibility",
            RelationshipKind::BelongsToBoundary => "belongs to boundary",
            RelationshipKind::Implements => "implements",
            RelationshipKind::SubjectToConstraint => "is subject to constraint",
        }
    }
}

/// Directed architectural relationship preserving resolution state and provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relationship {
    pub from: String,
    pub to: String,
    pub kind: RelationshipKind,
    pub resolved: bool,
    pub provenance: Provenance,
    /// All evidence for this dependency in an observation-backed graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<DependencyEvidence>,
    /// Epistemic assessment of a dependency, separate from its witnesses and rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<DependencyKnowledge>,
}

/// Declared and accepted structural evidence for one effective dependency.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DependencyEvidence {
    /// Declaration witnesses, including repeated declarations when present.
    pub declared: Vec<Provenance>,
    /// Accepted structural witnesses associated with this dependency.
    pub observed: Vec<SymbolEvidence>,
}

pub(crate) type StructuralDependencies = BTreeMap<(String, String), Vec<SymbolEvidence>>;

impl DependencyEvidence {
    /// Label the dependency by the evidence origins present.
    pub fn status(&self) -> &'static str {
        match (self.declared.is_empty(), self.observed.is_empty()) {
            (false, false) => "corroborated",
            (false, true) => "declared_only",
            (true, false) => "observed_only",
            (true, true) => "unsupported",
        }
    }
}

impl Serialize for DependencyEvidence {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_struct("DependencyEvidence", 3)?;
        fields.serialize_field("status", self.status())?;
        fields.serialize_field("declared", &self.declared)?;
        fields.serialize_field("observed", &self.observed)?;
        fields.end()
    }
}

/// Preserved invalid annotation fact for architectural analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvalidAnnotationFact {
    pub component: Option<String>,
    pub message: String,
    pub provenance: Provenance,
}

/// Canonical language-independent architectural graph built from facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchitecturalGraph {
    pub observation_mode: String,
    pub implementation_conformance: String,
    /// Selected structural observation scope for an effective graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_scope: Option<ObservationScope>,
    /// Completeness within the stated dependency scope.
    #[serde(default)]
    pub dependency_coverage: DependencyCoverage,
    pub components: BTreeMap<String, ComponentNode>,
    pub concepts: BTreeMap<String, ConceptNode>,
    pub boundaries: BTreeMap<String, BoundaryNode>,
    pub relationships: Vec<Relationship>,
    pub invalid_annotations: Vec<InvalidAnnotationFact>,
}

impl ArchitecturalGraph {
    /// Get the contributing evidence for a dependency in the effective graph.
    pub fn dependency_evidence(&self, subject: &str, target: &str) -> Option<&DependencyEvidence> {
        self.dependency_edge(subject, target)?.evidence.as_ref()
    }

    /// Get the recorded knowledge and endorsement of a dependency.
    pub fn dependency_knowledge(
        &self,
        subject: &str,
        target: &str,
    ) -> Option<&DependencyKnowledge> {
        self.dependency_edge(subject, target)?.knowledge.as_ref()
    }

    fn dependency_edge(&self, subject: &str, target: &str) -> Option<&Relationship> {
        self.relationships.iter().find(|edge| {
            edge.kind == RelationshipKind::DependsOn && edge.from == subject && edge.to == target
        })
    }

    pub(crate) fn record_dependency_knowledge(&mut self, records: &[DependencyRecord]) {
        let knowledge: BTreeMap<_, _> = records
            .iter()
            .map(|record| ((record.from.as_str(), record.to.as_str()), record))
            .collect();
        for edge in &mut self.relationships {
            if let Some(assessment) = knowledge.get(&(edge.from.as_str(), edge.to.as_str()))
                && edge.kind == RelationshipKind::DependsOn
            {
                let mut assessment = assessment.knowledge();
                if assessment.origin == DependencyOrigin::Unspecified
                    && let Some(previous) = &edge.knowledge
                {
                    assessment.origin = previous.origin;
                }
                edge.knowledge = Some(assessment);
            }
        }
    }

    /// Recover declaration facts from a graph snapshot, excluding effective structural witnesses.
    pub fn declaration_facts(&self) -> Vec<ArchitecturalFact> {
        let mut facts = Vec::new();
        let grouped_dependencies = self
            .relationships
            .iter()
            .any(|edge| edge.evidence.is_some());
        for node in self.components.values() {
            facts.extend(
                node.declarations
                    .iter()
                    .map(|provenance| ArchitecturalFact {
                        component: Some(node.id.clone()),
                        kind: FactKind::ComponentDeclaration,
                        provenance: provenance.clone(),
                    }),
            );
            let depends = if grouped_dependencies {
                &[]
            } else {
                node.depends.as_slice()
            };
            let fields = [
                (
                    node.descriptions.as_slice(),
                    FactKind::Description as fn(String) -> FactKind,
                ),
                (node.kinds.as_slice(), FactKind::Kind),
                (node.boundaries.as_slice(), FactKind::Boundary),
                (node.responsibilities.as_slice(), FactKind::Responsibility),
                (node.owns.as_slice(), FactKind::Owns),
                (depends, FactKind::Depends),
                (node.implements.as_slice(), FactKind::Implements),
                (node.constraints.as_slice(), FactKind::Constraint),
            ];
            for (values, kind) in fields {
                facts.extend(values.iter().map(|value| ArchitecturalFact {
                    component: Some(node.id.clone()),
                    kind: kind(value.value.clone()),
                    provenance: value.provenance.clone(),
                }));
            }
        }
        if grouped_dependencies {
            for relationship in &self.relationships {
                if let Some(evidence) = &relationship.evidence {
                    facts.extend(
                        evidence
                            .declared
                            .iter()
                            .map(|provenance| ArchitecturalFact {
                                component: Some(relationship.from.clone()),
                                kind: FactKind::Depends(relationship.to.clone()),
                                provenance: provenance.clone(),
                            }),
                    );
                }
            }
        }
        facts.extend(
            self.invalid_annotations
                .iter()
                .map(|invalid| ArchitecturalFact {
                    component: invalid.component.clone(),
                    kind: FactKind::InvalidAnnotation {
                        message: invalid.message.clone(),
                    },
                    provenance: invalid.provenance.clone(),
                }),
        );
        facts
    }

    /// Re-derive saved graph topology from declarations and accepted dependency witnesses.
    pub fn rebuild_snapshot(&self) -> Self {
        let facts = self.declaration_facts();
        let mut graph = if let Some(scope) = &self.observation_scope {
            let mut graph = Self::build_with_observations(facts, self.structural_dependencies());
            graph.observation_mode = self.observation_mode.clone();
            graph.observation_scope = Some(scope.clone());
            graph
        } else {
            Self::build(&facts)
        };
        graph.dependency_coverage = self.dependency_coverage.clone();
        for edge in &mut graph.relationships {
            if edge.kind == RelationshipKind::DependsOn
                && let Some(knowledge) = self.dependency_knowledge(&edge.from, &edge.to)
            {
                edge.knowledge = Some(knowledge.clone());
            }
        }
        graph
    }

    pub(crate) fn structural_dependencies(&self) -> StructuralDependencies {
        self.relationships
            .iter()
            .filter_map(|edge| {
                let evidence = edge.evidence.as_ref()?;
                (!evidence.observed.is_empty()).then(|| {
                    (
                        (edge.from.clone(), edge.to.clone()),
                        evidence.observed.clone(),
                    )
                })
            })
            .collect()
    }

    pub(crate) fn build_with_observations(
        mut facts: Vec<ArchitecturalFact>,
        observed: StructuralDependencies,
    ) -> Self {
        let mut dependencies: BTreeMap<_, _> = observed
            .into_iter()
            .map(|(pair, observed)| {
                (
                    pair,
                    DependencyEvidence {
                        declared: Vec::new(),
                        observed,
                    },
                )
            })
            .collect();
        facts.retain(|fact| {
            if let (Some(subject), FactKind::Depends(target)) = (&fact.component, &fact.kind) {
                dependencies
                    .entry((subject.clone(), target.clone()))
                    .or_insert_with(|| DependencyEvidence {
                        declared: Vec::new(),
                        observed: Vec::new(),
                    })
                    .declared
                    .push(fact.provenance.clone());
                false
            } else {
                true
            }
        });
        for ((subject, target), evidence) in &dependencies {
            if let Some(provenance) = evidence
                .declared
                .first()
                .or_else(|| evidence.observed.first().map(|witness| &witness.reference))
            {
                facts.push(ArchitecturalFact {
                    component: Some(subject.clone()),
                    kind: FactKind::Depends(target.clone()),
                    provenance: provenance.clone(),
                });
            }
        }
        let mut graph = Self::build(&facts);
        for edge in &mut graph.relationships {
            if edge.kind == RelationshipKind::DependsOn {
                edge.evidence = dependencies.remove(&(edge.from.clone(), edge.to.clone()));
                if edge
                    .evidence
                    .as_ref()
                    .is_some_and(|evidence| !evidence.observed.is_empty())
                {
                    edge.knowledge = Some(DependencyKnowledge {
                        origin: DependencyOrigin::Observed,
                        ..DependencyKnowledge::default()
                    });
                }
            }
        }
        graph
    }

    /// Construct the in-memory architectural graph from normalized facts.
    pub fn build(facts: &[ArchitecturalFact]) -> Self {
        let mut graph = Self {
            observation_mode: "annotations".to_string(),
            implementation_conformance: "not_independently_verified".to_string(),
            observation_scope: None,
            dependency_coverage: DependencyCoverage::default(),
            components: BTreeMap::new(),
            concepts: BTreeMap::new(),
            boundaries: BTreeMap::new(),
            relationships: Vec::new(),
            invalid_annotations: Vec::new(),
        };

        for fact in facts {
            match &fact.kind {
                FactKind::ComponentDeclaration => {
                    if let Some(id) = &fact.component {
                        let node = graph
                            .components
                            .entry(id.clone())
                            .or_insert_with(|| ComponentNode::new(id.clone()));
                        node.declarations.push(fact.provenance.clone());
                    }
                }
                FactKind::Description(text) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.descriptions.push(TrackedValue {
                            value: text.clone(),
                            provenance: fact.provenance.clone(),
                        });
                    }
                }
                FactKind::Responsibility(text) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.responsibilities.push(TrackedValue {
                            value: text.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: text.clone(),
                            kind: RelationshipKind::HasResponsibility,
                            resolved: true,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: None,
                        });
                    }
                }
                FactKind::Owns(concept_id) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.owns.push(TrackedValue {
                            value: concept_id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        let concept =
                            graph.concepts.entry(concept_id.clone()).or_insert_with(|| {
                                ConceptNode {
                                    id: concept_id.clone(),
                                    owners: Vec::new(),
                                }
                            });
                        concept.owners.push(TrackedValue {
                            value: id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: concept_id.clone(),
                            kind: RelationshipKind::Owns,
                            resolved: true,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: None,
                        });
                    }
                }
                FactKind::Depends(target_id) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.depends.push(TrackedValue {
                            value: target_id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: target_id.clone(),
                            kind: RelationshipKind::DependsOn,
                            resolved: false,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: Some(DependencyKnowledge::default()),
                        });
                    }
                }
                FactKind::Boundary(boundary_id) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.boundaries.push(TrackedValue {
                            value: boundary_id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        let boundary =
                            graph
                                .boundaries
                                .entry(boundary_id.clone())
                                .or_insert_with(|| BoundaryNode {
                                    id: boundary_id.clone(),
                                    components: Vec::new(),
                                });
                        boundary.components.push(TrackedValue {
                            value: id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: boundary_id.clone(),
                            kind: RelationshipKind::BelongsToBoundary,
                            resolved: true,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: None,
                        });
                    }
                }
                FactKind::Kind(kind_val) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.kinds.push(TrackedValue {
                            value: kind_val.clone(),
                            provenance: fact.provenance.clone(),
                        });
                    }
                }
                FactKind::Implements(contract_id) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.implements.push(TrackedValue {
                            value: contract_id.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: contract_id.clone(),
                            kind: RelationshipKind::Implements,
                            resolved: false,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: None,
                        });
                    }
                }
                FactKind::Constraint(text) => {
                    if let Some(id) = &fact.component
                        && let Some(node) = graph.components.get_mut(id)
                    {
                        node.constraints.push(TrackedValue {
                            value: text.clone(),
                            provenance: fact.provenance.clone(),
                        });
                        graph.relationships.push(Relationship {
                            from: id.clone(),
                            to: text.clone(),
                            kind: RelationshipKind::SubjectToConstraint,
                            resolved: true,
                            provenance: fact.provenance.clone(),
                            evidence: None,
                            knowledge: None,
                        });
                    }
                }
                FactKind::InvalidAnnotation { message } => {
                    graph.invalid_annotations.push(InvalidAnnotationFact {
                        component: fact.component.clone(),
                        message: message.clone(),
                        provenance: fact.provenance.clone(),
                    });
                }
            }
        }

        // Second pass: resolve cross-component relationships now that all components are registered.
        for rel in &mut graph.relationships {
            match rel.kind {
                RelationshipKind::DependsOn => {
                    rel.resolved = graph.components.contains_key(&rel.to);
                }
                RelationshipKind::Implements => {
                    rel.resolved = graph
                        .components
                        .get(&rel.to)
                        .is_some_and(ComponentNode::is_contract_compatible);
                }
                _ => {}
            }
        }

        graph
    }
}

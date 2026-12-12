//! @locus component: locus.query
//! @locus description: Retrieves focused architectural context relevant to a component, concept, boundary, or development task.
//! @locus responsibility: Match queries against identifiers, responsibilities, concepts, boundaries, contracts, and constraints using exact identifiers and ranked lexical matching.
//! @locus responsibility: Identify the entity namespaces matched by an exact architectural ID.
//! @locus responsibility: Traverse incoming and outgoing graph relationships to assemble relevant architectural neighborhood and findings.
//! @locus owns: locus.context_query
//! @locus depends: locus.graph
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.facts
//! @locus boundary: retrieval

use crate::analysis::{AnalysisReport, BoundSkill, Finding, FindingRule};
use crate::config::{DependencyCoverage, DependencyKnowledge, ProjectConfig};
use crate::facts::ObservationScope;
use crate::graph::{ArchitecturalGraph, ComponentNode, DependencyEvidence, RelationshipKind};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "that", "this", "where", "what", "which", "should",
    "into", "onto", "about", "how", "can", "does", "new", "add",
];

/// Component summary included in a `locus context` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextComponent {
    pub id: String,
    pub match_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boundary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub file: String,
    pub line_start: usize,
    pub line_end: usize,
}

/// Canonical ownership mapping for a relevant concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextOwnership {
    pub concept: String,
    pub owners: Vec<String>,
    pub provenance: Vec<String>,
}

/// Declared responsibility for a relevant component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextResponsibility {
    pub component: String,
    pub responsibility: String,
    pub file: String,
    pub line: usize,
}

/// Relevant contract and its known implementers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextContract {
    pub contract: String,
    pub implemented_by: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub file: String,
    pub line: usize,
}

/// Incoming or outgoing relationship between relevant components or contracts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextRelationship {
    pub from: String,
    pub to: String,
    pub kind: String,
    pub resolved: bool,
    /// The evidence groups contributing to an effective dependency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<DependencyEvidence>,
    /// Epistemic assessment of a dependency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<DependencyKnowledge>,
}

/// Applicable architectural constraint with explicit verification status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextConstraint {
    pub scope: String,
    pub constraint: String,
    pub mechanically_verified: bool,
    pub source: String,
}

/// Source location for a relevant component declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSourceLocation {
    pub component: String,
    pub file: String,
    pub line_start: usize,
    pub line_end: usize,
}

/// Result returned by `locus context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextResult {
    pub query: String,
    pub matched: bool,
    /// The namespaces in which the complete query resolved as an ID.
    pub exact_matches: Vec<ExactIdentity>,
    /// Number of candidate components omitted by the context limit.
    pub omitted_components: usize,
    pub observation_mode: String,
    pub implementation_conformance: String,
    /// Structural scope for an effective-graph query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_scope: Option<ObservationScope>,
    /// Dependency coverage within the stated scope.
    #[serde(default)]
    pub dependency_coverage: DependencyCoverage,
    pub relevant_components: Vec<ContextComponent>,
    pub canonical_ownership: Vec<ContextOwnership>,
    pub existing_responsibilities: Vec<ContextResponsibility>,
    pub existing_contracts: Vec<ContextContract>,
    pub relationships: Vec<ContextRelationship>,
    pub relevant_constraints: Vec<ContextConstraint>,
    /// Procedures applicable to the returned components and selected activity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<BoundSkill>,
    pub known_findings: Vec<Finding>,
    pub source_locations: Vec<ContextSourceLocation>,
    pub available_boundaries: Vec<String>,
    pub available_components: Vec<String>,
}

impl ContextResult {
    /// Select procedures that apply to the named activity.
    pub fn retain_skills_for(&mut self, activity: &str) {
        self.skills.retain(|skill| skill.applies_to(activity));
    }
}

/// The kind of declared entity matched by the complete query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExactIdentity {
    Component,
    Concept,
    Boundary,
}

impl ExactIdentity {
    /// Return the declared namespace displayed for an exact match.
    pub fn label(self) -> &'static str {
        match self {
            Self::Component => "component",
            Self::Concept => "concept",
            Self::Boundary => "boundary",
        }
    }
}

/// Options for the scope of architectural context.
#[derive(Debug, Clone, Copy)]
pub struct ContextOptions {
    /// Require an exact ID and skip neighbor expansion.
    pub exact: bool,
    /// Maximum number of returned components or unmatched-query suggestions.
    pub limit: NonZeroUsize,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            exact: false,
            limit: NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN),
        }
    }
}

/// Retrieve ranked context using the default component limit.
pub fn retrieve_context(
    query: &str,
    graph: &ArchitecturalGraph,
    report: &AnalysisReport,
    config: &ProjectConfig,
) -> ContextResult {
    retrieve_context_with_options(query, graph, report, config, ContextOptions::default())
}

/// Resolve exact IDs first, or rank lexical matches and then expand their declared neighbors.
pub fn retrieve_context_with_options(
    query: &str,
    graph: &ArchitecturalGraph,
    report: &AnalysisReport,
    config: &ProjectConfig,
    options: ContextOptions,
) -> ContextResult {
    let id = query.trim();
    let exact = graph.components.contains_key(id)
        || graph.concepts.contains_key(id)
        || graph.boundaries.contains_key(id);
    let limit = options.limit.get();
    let lower_query = query.to_lowercase();
    let mut direct_components = Vec::new();
    let mut matched_concepts = BTreeSet::new();
    let mut matched_boundaries = BTreeSet::new();
    let mut matched_config_constraints = BTreeSet::new();
    let mut exact_matches = Vec::new();

    if exact {
        let mut exact_ids = BTreeSet::new();
        if graph.components.contains_key(id) {
            exact_matches.push(ExactIdentity::Component);
            exact_ids.insert(id.to_string());
        }
        if let Some(concept) = graph.concepts.get(id) {
            exact_matches.push(ExactIdentity::Concept);
            matched_concepts.insert(id.to_string());
            exact_ids.extend(concept.owners.iter().map(|owner| owner.value.clone()));
        }
        if let Some(boundary) = graph.boundaries.get(id) {
            exact_matches.push(ExactIdentity::Boundary);
            matched_boundaries.insert(id.to_string());
            exact_ids.extend(
                boundary
                    .components
                    .iter()
                    .map(|member| member.value.clone()),
            );
        }
        direct_components.extend(exact_ids);
    } else if !options.exact {
        let id_tokens: BTreeSet<_> = query
            .split(|character: char| {
                !character.is_ascii_alphanumeric() && !"._-".contains(character)
            })
            .map(|token| token.trim_end_matches('.'))
            .collect();
        let terms: BTreeSet<_> = words(&lower_query)
            .filter(|word| !STOPWORDS.contains(word))
            .collect();
        let mut ranked: Vec<_> = graph
            .components
            .values()
            .filter_map(|component| {
                let score = component_score(component, &terms);
                let mentioned = id_tokens.contains(component.id.as_str());
                (mentioned || score.0 > 0)
                    .then_some((Reverse((mentioned, score)), component.id.clone()))
            })
            .collect();
        ranked.sort_unstable();
        direct_components.extend(ranked.into_iter().map(|(_, id)| id));

        for (index, constraint) in config.constraints.iter().enumerate() {
            if words(&constraint.description.to_lowercase()).any(|word| terms.contains(word)) {
                matched_config_constraints.insert(index);
            }
        }
    }
    let matched = !direct_components.is_empty()
        || !matched_concepts.is_empty()
        || !matched_boundaries.is_empty()
        || !matched_config_constraints.is_empty();

    if !matched {
        return ContextResult {
            query: query.to_string(),
            matched: false,
            exact_matches,
            omitted_components: 0,
            observation_mode: graph.observation_mode.clone(),
            implementation_conformance: graph.implementation_conformance.clone(),
            observation_scope: graph.observation_scope.clone(),
            dependency_coverage: graph.dependency_coverage.clone(),
            relevant_components: Vec::new(),
            canonical_ownership: Vec::new(),
            existing_responsibilities: Vec::new(),
            existing_contracts: Vec::new(),
            relationships: Vec::new(),
            relevant_constraints: Vec::new(),
            skills: Vec::new(),
            known_findings: Vec::new(),
            source_locations: Vec::new(),
            available_boundaries: graph.boundaries.keys().take(limit).cloned().collect(),
            available_components: graph.components.keys().take(limit).cloned().collect(),
        };
    }

    // For free-text use the stronger half of the budget for anchors and leave room
    // for their declared context. Exact component matches never admit lexical anchors.
    let mut candidate_ids: BTreeSet<_> = direct_components.iter().cloned().collect();
    let anchor_limit = if exact { limit } else { limit.div_ceil(2) };
    if let Some(index) = direct_components
        .iter()
        .position(|component| exact && component == id)
    {
        direct_components.swap(0, index);
    }
    direct_components.truncate(anchor_limit);
    let anchors: BTreeSet<_> = direct_components.iter().cloned().collect();
    let mut neighbors = if options.exact {
        Vec::new()
    } else {
        neighboring_components(graph, &direct_components)
    };
    candidate_ids.extend(neighbors.iter().cloned());
    let candidate_count = candidate_ids.len();
    neighbors.truncate(limit - direct_components.len());
    let selected: Vec<_> = direct_components.iter().chain(&neighbors).collect();
    let all_relevant_ids: BTreeSet<_> = selected.iter().map(|id| (*id).clone()).collect();
    let skills = report
        .skills
        .iter()
        .filter(|skill| all_relevant_ids.contains(&skill.binding.component))
        .cloned()
        .collect();

    let mut relevant_components = Vec::new();
    let mut source_locations = Vec::new();
    for comp_id in &selected {
        if let Some(comp) = graph.components.get(*comp_id) {
            let reason = if anchors.contains(*comp_id) {
                if exact { "exact" } else { "direct" }
            } else {
                "neighbor"
            };
            let (file, line_start, line_end) = comp
                .declarations
                .first()
                .map(|d| (d.file.clone(), d.line, d.line_end.unwrap_or(d.line)))
                .unwrap_or_else(|| (String::new(), 0, 0));
            relevant_components.push(ContextComponent {
                id: comp.id.clone(),
                match_reason: reason.to_string(),
                boundary: comp.primary_boundary().map(str::to_string),
                kind: comp.primary_kind().map(str::to_string),
                description: comp.primary_description().map(str::to_string),
                file,
                line_start,
                line_end,
            });
            source_locations.extend(comp.declarations.iter().map(|decl| ContextSourceLocation {
                component: comp.id.clone(),
                file: decl.file.clone(),
                line_start: decl.line,
                line_end: decl.line_end.unwrap_or(decl.line),
            }));
        }
    }

    // Canonical ownership for concepts owned by relevant components or directly matched.
    let mut ownership_concepts: BTreeSet<String> = matched_concepts.clone();
    for comp_id in &all_relevant_ids {
        if let Some(comp) = graph.components.get(comp_id) {
            for owned in &comp.owns {
                ownership_concepts.insert(owned.value.clone());
            }
        }
    }

    let mut canonical_ownership = Vec::new();
    for concept_id in &ownership_concepts {
        if let Some(concept) = graph.concepts.get(concept_id) {
            let owners: BTreeSet<String> = concept.owners.iter().map(|o| o.value.clone()).collect();
            let provenance: Vec<String> = concept
                .owners
                .iter()
                .map(|o| format!("{}:{}", o.provenance.file, o.provenance.line))
                .collect();
            canonical_ownership.push(ContextOwnership {
                concept: concept.id.clone(),
                owners: owners.into_iter().collect(),
                provenance,
            });
        }
    }

    // Existing responsibilities (prioritize direct components first, then neighbors).
    let mut existing_responsibilities = Vec::new();
    for comp_id in selected {
        if let Some(comp) = graph.components.get(comp_id) {
            for resp in &comp.responsibilities {
                existing_responsibilities.push(ContextResponsibility {
                    component: comp.id.clone(),
                    responsibility: resp.value.clone(),
                    file: resp.provenance.file.clone(),
                    line: resp.provenance.line,
                });
            }
        }
    }

    // Existing contracts relevant to matched components.
    let mut contract_implementers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for comp in graph.components.values() {
        for imp in &comp.implements {
            if all_relevant_ids.contains(&comp.id) && all_relevant_ids.contains(&imp.value) {
                contract_implementers
                    .entry(imp.value.clone())
                    .or_default()
                    .insert(comp.id.clone());
            }
        }
        if comp.is_declared_contract() && all_relevant_ids.contains(&comp.id) {
            contract_implementers.entry(comp.id.clone()).or_default();
        }
    }

    let mut existing_contracts = Vec::new();
    for (contract_id, impls) in contract_implementers {
        if let Some(contract_node) = graph.components.get(&contract_id) {
            let (file, line) = contract_node
                .declarations
                .first()
                .map(|d| (d.file.clone(), d.line))
                .unwrap_or_else(|| (String::new(), 0));
            existing_contracts.push(ContextContract {
                contract: contract_id,
                implemented_by: impls.into_iter().collect(),
                description: contract_node.primary_description().map(str::to_string),
                file,
                line,
            });
        }
    }

    // Incoming and outgoing depends / implements relationships touching relevant components.
    let mut relationships = Vec::new();
    let mut seen_rels = BTreeSet::new();
    for comp in graph.components.values() {
        for dep in &comp.depends {
            if all_relevant_ids.contains(&comp.id)
                && (all_relevant_ids.contains(&dep.value)
                    || !graph.components.contains_key(&dep.value))
            {
                let resolved = graph.components.contains_key(&dep.value);
                if seen_rels.insert((comp.id.clone(), dep.value.clone(), "depends_on")) {
                    relationships.push(ContextRelationship {
                        from: comp.id.clone(),
                        to: dep.value.clone(),
                        kind: "depends_on".to_string(),
                        resolved,
                        evidence: graph.dependency_evidence(&comp.id, &dep.value).cloned(),
                        knowledge: graph.dependency_knowledge(&comp.id, &dep.value).cloned(),
                    });
                }
            }
        }
        for imp in &comp.implements {
            if all_relevant_ids.contains(&comp.id)
                && (all_relevant_ids.contains(&imp.value)
                    || !graph.components.contains_key(&imp.value))
            {
                let resolved = graph
                    .components
                    .get(&imp.value)
                    .is_some_and(ComponentNode::is_contract_compatible);
                if seen_rels.insert((comp.id.clone(), imp.value.clone(), "implements")) {
                    relationships.push(ContextRelationship {
                        from: comp.id.clone(),
                        to: imp.value.clone(),
                        kind: "implements".to_string(),
                        resolved,
                        evidence: None,
                        knowledge: None,
                    });
                }
            }
        }
    }

    // Relevant boundaries across relevant components.
    let mut relevant_boundaries = matched_boundaries;
    for comp_id in &all_relevant_ids {
        if let Some(comp) = graph.components.get(comp_id) {
            for b in &comp.boundaries {
                relevant_boundaries.insert(b.value.clone());
            }
        }
    }

    // Applicable constraints from annotations and locus.toml.
    let mut relevant_constraints = Vec::new();
    let mut seen_constraints = BTreeSet::new();
    for comp_id in &all_relevant_ids {
        if let Some(comp) = graph.components.get(comp_id) {
            for c in &comp.constraints {
                let key = (comp.id.clone(), c.value.clone());
                if seen_constraints.insert(key) {
                    relevant_constraints.push(ContextConstraint {
                        scope: comp.id.clone(),
                        constraint: c.value.clone(),
                        mechanically_verified: false,
                        source: format!("{}:{}", c.provenance.file, c.provenance.line),
                    });
                }
            }
        }
    }

    for (idx, c) in config.constraints.iter().enumerate() {
        let applies_to_component = c
            .component
            .as_deref()
            .is_some_and(|cid| all_relevant_ids.contains(cid));
        let applies_to_boundary = c
            .boundary
            .as_deref()
            .is_some_and(|bid| relevant_boundaries.contains(bid));
        if matched_config_constraints.contains(&idx) || applies_to_component || applies_to_boundary
        {
            let scope = match (&c.component, &c.boundary) {
                (Some(comp), _) => comp.clone(),
                (None, Some(bound)) => format!("boundary:{bound}"),
                (None, None) => "project".to_string(),
            };
            if seen_constraints.insert((scope.clone(), c.description.clone())) {
                relevant_constraints.push(ContextConstraint {
                    scope,
                    constraint: c.description.clone(),
                    mechanically_verified: false,
                    source: "locus.toml".to_string(),
                });
            }
        }
    }

    // Include enforceable boundary policy rules touching relevant boundaries.
    for rule in &config.rules {
        match rule {
            crate::config::PolicyRule::ForbidDependency {
                from_boundary,
                to_boundary,
                reason,
            } if relevant_boundaries.contains(from_boundary)
                || relevant_boundaries.contains(to_boundary) =>
            {
                let desc = reason.clone().unwrap_or_else(|| {
                    format!("Forbid dependencies from '{from_boundary}' to '{to_boundary}'.")
                });
                relevant_constraints.push(ContextConstraint {
                    scope: format!("rule:{from_boundary}->{to_boundary}"),
                    constraint: desc,
                    mechanically_verified: true,
                    source: "locus.toml".to_string(),
                });
            }
            crate::config::PolicyRule::AllowOnlyDependencies {
                from_boundary,
                allowed_boundaries,
                reason,
            } if relevant_boundaries.contains(from_boundary)
                || allowed_boundaries
                    .iter()
                    .any(|b| relevant_boundaries.contains(b)) =>
            {
                let desc = reason.clone().unwrap_or_else(|| {
                    format!(
                        "For modeled edges from '{from_boundary}', enforce cross-boundary destinations [{}].",
                        allowed_boundaries.join(", ")
                    )
                });
                relevant_constraints.push(ContextConstraint {
                    scope: format!("rule:{from_boundary}"),
                    constraint: desc,
                    mechanically_verified: true,
                    source: "locus.toml".to_string(),
                });
            }
            crate::config::PolicyRule::DependencyRatchet {
                from_boundary,
                to_boundary,
                baseline,
                reason,
            } if relevant_boundaries.contains(from_boundary)
                || relevant_boundaries.contains(to_boundary) =>
            {
                let pairs = baseline
                    .iter()
                    .map(|pair| format!("{} -> {}", pair.from, pair.to))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut constraint = format!("Freeze modeled dependencies at [{}].", pairs);
                if let Some(reason) = reason {
                    constraint.push(' ');
                    constraint.push_str(reason);
                }
                relevant_constraints.push(ContextConstraint {
                    scope: format!("ratchet:{from_boundary}->{to_boundary}"),
                    constraint,
                    mechanically_verified: true,
                    source: "locus.toml".to_string(),
                });
            }
            _ => {}
        }
    }

    // Known findings touching any relevant component, concept, or boundary.
    let known_findings: Vec<Finding> = report
        .findings
        .iter()
        .filter(|f| {
            (f.rule == FindingRule::MissingSkill && f.components.is_empty())
                || f.components.iter().any(|c| all_relevant_ids.contains(c))
                || f.concept
                    .as_ref()
                    .is_some_and(|c| ownership_concepts.contains(c))
                || all_relevant_ids.contains(&f.subject)
                || relevant_boundaries.iter().any(|b| f.subject.contains(b))
        })
        .cloned()
        .collect();

    ContextResult {
        query: query.to_string(),
        matched: true,
        exact_matches,
        omitted_components: candidate_count.saturating_sub(relevant_components.len()),
        observation_mode: graph.observation_mode.clone(),
        implementation_conformance: graph.implementation_conformance.clone(),
        observation_scope: graph.observation_scope.clone(),
        dependency_coverage: graph.dependency_coverage.clone(),
        relevant_components,
        canonical_ownership,
        existing_responsibilities,
        existing_contracts,
        relationships,
        relevant_constraints,
        skills,
        known_findings,
        source_locations,
        available_boundaries: Vec::new(),
        available_components: Vec::new(),
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn component_score(component: &ComponentNode, terms: &BTreeSet<&str>) -> (usize, usize) {
    let mut weights = BTreeMap::new();
    let mut score_field = |text: &str, weight| {
        for word in words(&text.to_lowercase()) {
            if let Some(&term) = terms.get(word) {
                let best = weights.entry(term).or_insert(0);
                *best = (*best).max(weight);
            }
        }
    };
    score_field(&component.id, 5);
    for (weight, values) in [
        (4, &component.owns),
        (3, &component.responsibilities),
        (2, &component.descriptions),
        (1, &component.boundaries),
        (1, &component.kinds),
        (1, &component.constraints),
    ] {
        for value in values {
            score_field(&value.value, weight);
        }
    }
    (weights.len(), weights.values().sum())
}

fn neighboring_components(graph: &ArchitecturalGraph, anchors: &[String]) -> Vec<String> {
    let mut ranks = BTreeMap::new();
    for (index, anchor) in anchors.iter().enumerate() {
        let mut add = |component: &str, priority| {
            if !anchors.iter().any(|id| id == component) && graph.components.contains_key(component)
            {
                let rank = ranks
                    .entry(component.to_string())
                    .or_insert((index, priority));
                *rank = (*rank).min((index, priority));
            }
        };
        for edge in &graph.relationships {
            match (edge.kind, edge.from == *anchor, edge.to == *anchor) {
                (RelationshipKind::DependsOn | RelationshipKind::Implements, true, _) => {
                    add(&edge.to, 0);
                    if graph
                        .components
                        .get(&edge.to)
                        .is_some_and(ComponentNode::is_declared_contract)
                    {
                        for implementation in &graph.relationships {
                            if implementation.kind == RelationshipKind::Implements
                                && implementation.to == edge.to
                            {
                                add(&implementation.from, 1);
                            }
                        }
                    }
                }
                (RelationshipKind::DependsOn | RelationshipKind::Implements, _, true) => {
                    add(&edge.from, 2);
                }
                _ => {}
            }
        }
        if let Some(component) = graph.components.get(anchor) {
            for owned in &component.owns {
                if let Some(concept) = graph.concepts.get(&owned.value) {
                    for owner in &concept.owners {
                        add(&owner.value, 1);
                    }
                }
            }
        }
    }
    let mut ranked: Vec<_> = ranks.into_iter().map(|(id, rank)| (rank, id)).collect();
    ranked.sort_unstable();
    ranked.into_iter().map(|(_, id)| id).collect()
}

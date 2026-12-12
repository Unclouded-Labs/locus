//! @locus component: locus.analysis
//! @locus description: Evaluates the architectural graph and configured policies to produce deterministic, evidence-backed findings.
//! @locus responsibility: Detect duplicate identities, duplicate ownership, unresolved dependencies, unresolved contracts, dependency cycles, boundary violations, and invalid annotations.
//! @locus responsibility: Attach traceable source evidence to every architectural finding.
//! @locus responsibility: Diagnose boundary policy rules that refer to undeclared boundaries.
//! @locus owns: locus.architectural_findings
//! @locus depends: locus.graph
//! @locus depends: locus.facts
//! @locus depends: locus.config
//! @locus depends: locus.scanner
//! @locus boundary: analysis

use crate::config::{DependencyCoverage, PolicyRule, ProjectConfig};
use crate::facts::{EvidenceKind, ObservationScope, Provenance, SymbolEvidence};
use crate::graph::{ArchitecturalGraph, ComponentNode};
use crate::scanner::SourceExclusion;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Deterministic architectural finding rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingRule {
    DuplicateIdentity,
    DuplicateOwnership,
    UnresolvedDependency,
    UnresolvedContract,
    BoundaryViolation,
    DependencyCycle,
    InvalidAnnotation,
    ContractViolation,
    InvalidPolicy,
    MissingSkill,
    UnboundSkill,
    StaleSkill,
    UnsupportedSkill,
    MissingFeedback,
    UnresolvedFeedback,
    ContradictedSkill,
    MissingSkillContext,
    UnregisteredWork,
    UnplacedWork,
    PlacementScope,
    SplitResponsibility,
    UnplannedChange,
    UnrealizedPlacement,
    ContractRequired,
    UnverifiedDependencies,
    PolicyChange,
}

impl FindingRule {
    pub fn as_str(self) -> &'static str {
        match self {
            FindingRule::DuplicateIdentity => "duplicate_identity",
            FindingRule::DuplicateOwnership => "duplicate_ownership",
            FindingRule::UnresolvedDependency => "unresolved_dependency",
            FindingRule::UnresolvedContract => "unresolved_contract",
            FindingRule::BoundaryViolation => "boundary_violation",
            FindingRule::DependencyCycle => "dependency_cycle",
            FindingRule::InvalidAnnotation => "invalid_annotation",
            FindingRule::ContractViolation => "contract_violation",
            FindingRule::InvalidPolicy => "invalid_policy",
            FindingRule::MissingSkill => "missing_skill",
            FindingRule::UnboundSkill => "unbound_skill",
            FindingRule::StaleSkill => "stale_skill",
            FindingRule::UnsupportedSkill => "unsupported_skill",
            FindingRule::MissingFeedback => "missing_feedback",
            FindingRule::UnresolvedFeedback => "unresolved_feedback",
            FindingRule::ContradictedSkill => "contradicted_skill",
            FindingRule::MissingSkillContext => "missing_skill_context",
            FindingRule::UnregisteredWork => "unregistered_work",
            FindingRule::UnplacedWork => "unplaced_work",
            FindingRule::PlacementScope => "placement_scope",
            FindingRule::SplitResponsibility => "split_responsibility",
            FindingRule::UnplannedChange => "unplanned_change",
            FindingRule::UnrealizedPlacement => "unrealized_placement",
            FindingRule::ContractRequired => "contract_required",
            FindingRule::UnverifiedDependencies => "unverified_dependencies",
            FindingRule::PolicyChange => "policy_change",
        }
    }
}

/// Finding severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// Traceable source evidence attached to a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceLocation {
    pub file: String,
    pub line: usize,
    pub origin: String,
    pub declaration: String,
    /// The supporting structural reference category, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<EvidenceKind>,
    /// The resolved Rust item associated with this finding witness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
}

impl From<&Provenance> for EvidenceLocation {
    fn from(prov: &Provenance) -> Self {
        Self {
            file: prov.file.clone(),
            line: prov.line,
            origin: prov.origin.as_str().to_string(),
            declaration: prov.declaration.clone(),
            kind: None,
            symbol: None,
        }
    }
}

impl From<&SymbolEvidence> for EvidenceLocation {
    fn from(witness: &SymbolEvidence) -> Self {
        Self {
            kind: Some(witness.kind.clone()),
            symbol: Some(witness.resolved_path.clone()),
            ..Self::from(&witness.reference)
        }
    }
}

/// Single architectural finding with supporting provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: FindingRule,
    pub severity: Severity,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concept: Option<String>,
    pub components: Vec<String>,
    pub message: String,
    pub evidence: Vec<EvidenceLocation>,
}

/// Aggregate counts of declared architectural elements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchitectureSummary {
    pub components: usize,
    pub contracts: usize,
    pub responsibilities: usize,
    pub ownership_declarations: usize,
    pub dependencies: usize,
    /// Dependency pairs grouped by evidence in an observation-backed graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency_evidence: Option<DependencySupportCounts>,
    pub boundaries: usize,
    pub constraints: usize,
}

/// Counts of dependency pairs by evidence, independent of source observation coverage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencySupportCounts {
    /// Pairs with a declaration and no accepted structural witness.
    pub declared_only: usize,
    /// Declared pairs with accepted structural evidence.
    pub corroborated: usize,
    /// Pairs supported by structural evidence alone.
    pub observed_only: usize,
}

/// Aggregate counts of findings per deterministic rule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingCounts {
    pub duplicate_identity: usize,
    pub duplicate_ownership: usize,
    pub unresolved_dependency: usize,
    pub unresolved_contract: usize,
    pub boundary_violation: usize,
    pub dependency_cycle: usize,
    pub invalid_annotation: usize,
    /// Errors from comparing source annotations and evidence to the authored contract.
    #[serde(default, skip_serializing_if = "usize_is_zero")]
    pub contract_violation: usize,
    /// Rules that name an undeclared boundary.
    #[serde(default, skip_serializing_if = "usize_is_zero")]
    pub invalid_policy: usize,
    /// Procedural knowledge findings by rule name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_findings: BTreeMap<FindingRule, usize>,
}

fn usize_is_zero(value: &usize) -> bool {
    *value == 0
}

impl FindingCounts {
    pub fn total(&self) -> usize {
        self.duplicate_identity
            + self.duplicate_ownership
            + self.unresolved_dependency
            + self.unresolved_contract
            + self.boundary_violation
            + self.dependency_cycle
            + self.invalid_annotation
            + self.contract_violation
            + self.invalid_policy
            + self.skill_findings.values().sum::<usize>()
    }

    pub fn total_errors(&self) -> usize {
        self.duplicate_identity
            + self.duplicate_ownership
            + self.unresolved_dependency
            + self.unresolved_contract
            + self.boundary_violation
            + self.invalid_annotation
            + self.contract_violation
            + self.invalid_policy
            + self.skill_findings.values().sum::<usize>()
    }
}

/// Natural-language constraint surfaced for agent context without claiming mechanical verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnverifiedConstraint {
    pub scope: String,
    pub description: String,
    pub source: String,
    pub verification_status: String,
}

/// File accounting within an authored contract's source scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCoverage {
    /// All paths discovered within scope, including justified exclusions.
    pub discovered_files: usize,
    /// Files attributed to at least one known first-party component.
    pub attributed_files: usize,
    /// In-scope files skipped by explicitly justified rules.
    pub excluded_files: Vec<SourceExclusion>,
    /// Files without a valid attribution, listed individually in the findings.
    pub unmapped_files: usize,
}

/// Validated binding with the procedure and evidence locations available to context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundSkill {
    /// Declared applicability and assumptions.
    #[serde(flatten)]
    pub binding: crate::config::SkillBinding,
    /// Project-relative location of `SKILL.md`.
    pub file: std::path::PathBuf,
    /// Configuration file that declared the binding.
    pub declared_in: std::path::PathBuf,
    /// Project-relative evidence artifacts for empirical guidance.
    pub evidence: Vec<std::path::PathBuf>,
}

impl BoundSkill {
    /// Whether the declared binding applies to the selected activity.
    pub fn applies_to(&self, activity: &str) -> bool {
        self.binding.applies_to.iter().any(|name| name == activity)
    }
}

/// Complete analysis report emitted by `locus check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub observation_mode: String,
    pub implementation_conformance: String,
    /// Observation scope used to derive the analyzed graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_scope: Option<ObservationScope>,
    /// Dependency coverage, independent of file attribution and conformance.
    #[serde(default)]
    pub dependency_coverage: DependencyCoverage,
    /// Authored map used for this contract check, if one was performed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_map: Option<String>,
    /// Explicit file accounting when an authored source contract is configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_coverage: Option<SourceCoverage>,
    /// Procedures whose declarations and evidence references passed validation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<BoundSkill>,
    /// Justification shown when the project explicitly opted out of learning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_exception: Option<String>,
    pub summary: ArchitectureSummary,
    pub finding_counts: FindingCounts,
    pub findings: Vec<Finding>,
    pub unverified_constraints: Vec<UnverifiedConstraint>,
}

impl AnalysisReport {
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.severity == Severity::Error)
    }

    pub fn has_any_findings(&self) -> bool {
        !self.findings.is_empty()
    }
}

/// Evaluate the architectural graph and policy configuration to produce deterministic findings.
pub fn analyze(graph: &ArchitecturalGraph, config: &ProjectConfig) -> AnalysisReport {
    let mut findings = Vec::new();

    detect_duplicate_identities(graph, &mut findings);
    detect_duplicate_ownership(graph, &mut findings);
    detect_unresolved_dependencies(graph, &mut findings);
    detect_unresolved_contracts(graph, &mut findings);
    let rules = valid_boundary_rules(graph, &config.rules, &mut findings);
    detect_boundary_violations(graph, &rules, &mut findings);
    detect_dependency_cycles(graph, &mut findings);
    detect_invalid_annotations(graph, &mut findings);

    findings.sort_by(|a, b| {
        a.rule
            .cmp(&b.rule)
            .then_with(|| a.subject.cmp(&b.subject))
            .then_with(|| a.components.cmp(&b.components))
            .then_with(|| a.message.cmp(&b.message))
    });

    let mut finding_counts = FindingCounts::default();
    for f in &findings {
        match f.rule {
            FindingRule::DuplicateIdentity => finding_counts.duplicate_identity += 1,
            FindingRule::DuplicateOwnership => finding_counts.duplicate_ownership += 1,
            FindingRule::UnresolvedDependency => finding_counts.unresolved_dependency += 1,
            FindingRule::UnresolvedContract => finding_counts.unresolved_contract += 1,
            FindingRule::BoundaryViolation => finding_counts.boundary_violation += 1,
            FindingRule::DependencyCycle => finding_counts.dependency_cycle += 1,
            FindingRule::InvalidAnnotation => finding_counts.invalid_annotation += 1,
            FindingRule::ContractViolation => finding_counts.contract_violation += 1,
            FindingRule::InvalidPolicy => finding_counts.invalid_policy += 1,
            FindingRule::MissingSkill
            | FindingRule::UnboundSkill
            | FindingRule::StaleSkill
            | FindingRule::UnsupportedSkill
            | FindingRule::MissingFeedback
            | FindingRule::UnresolvedFeedback
            | FindingRule::ContradictedSkill
            | FindingRule::MissingSkillContext
            | FindingRule::UnregisteredWork
            | FindingRule::UnplacedWork
            | FindingRule::PlacementScope
            | FindingRule::SplitResponsibility
            | FindingRule::UnplannedChange
            | FindingRule::UnrealizedPlacement
            | FindingRule::ContractRequired
            | FindingRule::UnverifiedDependencies
            | FindingRule::PolicyChange => {
                *finding_counts.skill_findings.entry(f.rule).or_default() += 1;
            }
        }
    }

    let summary = build_summary(graph, config);
    let unverified_constraints = collect_unverified_constraints(graph, config);

    AnalysisReport {
        observation_mode: graph.observation_mode.clone(),
        implementation_conformance: graph.implementation_conformance.clone(),
        observation_scope: graph.observation_scope.clone(),
        dependency_coverage: graph.dependency_coverage.clone(),
        contract_map: None,
        source_coverage: None,
        skills: Vec::new(),
        learning_exception: config
            .learning
            .as_ref()
            .filter(|learning| !learning.enabled)
            .map(|learning| learning.reason.clone()),
        summary,
        finding_counts,
        findings,
        unverified_constraints,
    }
}

fn build_summary(graph: &ArchitecturalGraph, config: &ProjectConfig) -> ArchitectureSummary {
    let mut responsibilities = 0usize;
    let mut ownership_declarations = 0usize;
    let mut dependencies = 0usize;
    let mut contracts = 0usize;
    let mut component_constraints = 0usize;

    for comp in graph.components.values() {
        responsibilities += comp.responsibilities.len();
        ownership_declarations += comp.owns.len();
        dependencies += comp.depends.len();
        if comp.is_declared_contract() {
            contracts += 1;
        }
        component_constraints += comp.constraints.len();
    }

    let dependency_evidence = graph.observation_scope.as_ref().map(|_| {
        let mut counts = DependencySupportCounts::default();
        for evidence in graph
            .relationships
            .iter()
            .filter_map(|edge| edge.evidence.as_ref())
        {
            if evidence.observed.is_empty() {
                counts.declared_only += 1;
            } else if evidence.declared.is_empty() {
                counts.observed_only += 1;
            } else {
                counts.corroborated += 1;
            }
        }
        counts
    });
    ArchitectureSummary {
        components: graph.components.len(),
        contracts,
        responsibilities,
        ownership_declarations,
        dependencies,
        dependency_evidence,
        boundaries: graph.boundaries.len(),
        constraints: component_constraints + config.constraints.len(),
    }
}

fn collect_unverified_constraints(
    graph: &ArchitecturalGraph,
    config: &ProjectConfig,
) -> Vec<UnverifiedConstraint> {
    let mut out = Vec::new();
    for comp in graph.components.values() {
        for c in &comp.constraints {
            out.push(UnverifiedConstraint {
                scope: comp.id.clone(),
                description: c.value.clone(),
                source: format!("{}:{}", c.provenance.file, c.provenance.line),
                verification_status: "not_mechanically_verified".to_string(),
            });
        }
    }
    for c in &config.constraints {
        let scope = match (&c.component, &c.boundary) {
            (Some(comp), _) => comp.clone(),
            (None, Some(bound)) => format!("boundary:{bound}"),
            (None, None) => "project".to_string(),
        };
        out.push(UnverifiedConstraint {
            scope,
            description: c.description.clone(),
            source: "locus.toml".to_string(),
            verification_status: "not_mechanically_verified".to_string(),
        });
    }
    out
}

fn detect_duplicate_identities(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    for comp in graph.components.values() {
        if comp.declarations.len() > 1 {
            findings.push(Finding {
                rule: FindingRule::DuplicateIdentity,
                severity: Severity::Error,
                subject: comp.id.clone(),
                concept: None,
                components: vec![comp.id.clone()],
                message: format!(
                    "Multiple declarations use the same component identifier '{}'.",
                    comp.id
                ),
                evidence: comp
                    .declarations
                    .iter()
                    .map(EvidenceLocation::from)
                    .collect(),
            });
        }
    }
}

fn detect_duplicate_ownership(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    for concept in graph.concepts.values() {
        let distinct_owners: BTreeSet<&str> =
            concept.owners.iter().map(|o| o.value.as_str()).collect();
        if distinct_owners.len() > 1 {
            findings.push(Finding {
                rule: FindingRule::DuplicateOwnership,
                severity: Severity::Error,
                subject: concept.id.clone(),
                concept: Some(concept.id.clone()),
                components: distinct_owners.into_iter().map(str::to_string).collect(),
                message: format!(
                    "Multiple components claim canonical ownership of concept '{}'.",
                    concept.id
                ),
                evidence: concept
                    .owners
                    .iter()
                    .map(|o| EvidenceLocation::from(&o.provenance))
                    .collect(),
            });
        }
    }
}

fn detect_unresolved_dependencies(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    for comp in graph.components.values() {
        for dep in &comp.depends {
            if !graph.components.contains_key(&dep.value) {
                findings.push(Finding {
                    rule: FindingRule::UnresolvedDependency,
                    severity: Severity::Error,
                    subject: dep.value.clone(),
                    concept: None,
                    components: vec![comp.id.clone()],
                    message: format!(
                        "Component '{}' declares a dependency on unknown component '{}'.",
                        comp.id, dep.value
                    ),
                    evidence: vec![EvidenceLocation::from(&dep.provenance)],
                });
            }
        }
    }
}

fn detect_unresolved_contracts(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    for comp in graph.components.values() {
        for imp in &comp.implements {
            match graph.components.get(&imp.value) {
                None => {
                    findings.push(Finding {
                        rule: FindingRule::UnresolvedContract,
                        severity: Severity::Error,
                        subject: imp.value.clone(),
                        concept: None,
                        components: vec![comp.id.clone()],
                        message: format!(
                            "Component '{}' declares implementation of unknown contract '{}'.",
                            comp.id, imp.value
                        ),
                        evidence: vec![EvidenceLocation::from(&imp.provenance)],
                    });
                }
                Some(target) if !target.is_contract_compatible() => {
                    let mut evidence = vec![EvidenceLocation::from(&imp.provenance)];
                    if let Some(kind_val) = target.kinds.first() {
                        evidence.push(EvidenceLocation::from(&kind_val.provenance));
                    }
                    findings.push(Finding {
                        rule: FindingRule::UnresolvedContract,
                        severity: Severity::Error,
                        subject: imp.value.clone(),
                        concept: None,
                        components: vec![comp.id.clone(), target.id.clone()],
                        message: format!(
                            "Component '{}' declares implementation of '{}', whose kind '{}' is not a contract.",
                            comp.id,
                            imp.value,
                            target.primary_kind().unwrap_or("unknown")
                        ),
                        evidence,
                    });
                }
                Some(_) => {}
            }
        }
    }
}

fn dependency_witnesses(
    graph: &ArchitecturalGraph,
    subject: &str,
    target: &str,
    representative: &Provenance,
) -> Vec<EvidenceLocation> {
    graph.dependency_evidence(subject, target).map_or_else(
        || vec![EvidenceLocation::from(representative)],
        |evidence| {
            evidence
                .declared
                .iter()
                .map(EvidenceLocation::from)
                .chain(evidence.observed.iter().map(EvidenceLocation::from))
                .collect()
        },
    )
}

fn valid_boundary_rules<'a>(
    graph: &ArchitecturalGraph,
    rules: &'a [PolicyRule],
    findings: &mut Vec<Finding>,
) -> Vec<&'a PolicyRule> {
    let mut valid = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        let findings_before = findings.len();
        let mut check = |field: &str, boundary: &str| {
            if !graph.boundaries.contains_key(boundary) {
                findings.push(Finding {
                    rule: FindingRule::InvalidPolicy,
                    severity: Severity::Error,
                    subject: format!("rules[{index}].{field}"),
                    concept: None,
                    components: Vec::new(),
                    message: format!("Unknown boundary '{boundary}' in boundary policy"),
                    evidence: Vec::new(),
                });
            }
        };
        match rule {
            PolicyRule::ForbidDependency {
                from_boundary,
                to_boundary,
                ..
            }
            | PolicyRule::DependencyRatchet {
                from_boundary,
                to_boundary,
                ..
            } => {
                check("from_boundary", from_boundary);
                check("to_boundary", to_boundary);
            }
            PolicyRule::AllowOnlyDependencies {
                from_boundary,
                allowed_boundaries,
                ..
            } => {
                check("from_boundary", from_boundary);
                for boundary in allowed_boundaries {
                    check("allowed_boundaries", boundary);
                }
            }
        }
        if findings.len() == findings_before {
            valid.push(rule);
        }
    }
    valid
}

fn detect_boundary_violations(
    graph: &ArchitecturalGraph,
    rules: &[&PolicyRule],
    findings: &mut Vec<Finding>,
) {
    if rules.is_empty() {
        return;
    }

    for comp in graph.components.values() {
        let edges = comp
            .depends
            .iter()
            .map(|d| ("depends", d))
            .chain(comp.implements.iter().map(|i| ("implements", i)));

        for (edge_kind, target_ref) in edges {
            let Some(target) = graph.components.get(&target_ref.value) else {
                continue;
            };
            if edge_kind == "implements" && !target.is_contract_compatible() {
                continue;
            }

            let src_boundaries: BTreeSet<&str> =
                comp.boundaries.iter().map(|b| b.value.as_str()).collect();
            let dst_boundaries: BTreeSet<&str> =
                target.boundaries.iter().map(|b| b.value.as_str()).collect();

            for &from_b in &src_boundaries {
                for &to_b in &dst_boundaries {
                    for rule in rules {
                        if let Some(reason_msg) = evaluate_boundary_rule(
                            rule, from_b, to_b, &comp.id, &target.id, edge_kind,
                        ) {
                            let mut evidence = if edge_kind == "depends" {
                                dependency_witnesses(
                                    graph,
                                    &comp.id,
                                    &target.id,
                                    &target_ref.provenance,
                                )
                            } else {
                                vec![EvidenceLocation::from(&target_ref.provenance)]
                            };
                            if let Some(b) = comp.boundaries.iter().find(|b| b.value == from_b) {
                                evidence.push(EvidenceLocation::from(&b.provenance));
                            }
                            if let Some(b) = target.boundaries.iter().find(|b| b.value == to_b) {
                                evidence.push(EvidenceLocation::from(&b.provenance));
                            }
                            findings.push(Finding {
                                rule: FindingRule::BoundaryViolation,
                                severity: Severity::Error,
                                subject: format!("{from_b} -> {to_b}"),
                                concept: None,
                                components: vec![comp.id.clone(), target.id.clone()],
                                message: format!(
                                    "Component '{}' (boundary '{}') {} '{}' (boundary '{}'): {}",
                                    comp.id, from_b, edge_kind, target.id, to_b, reason_msg
                                ),
                                evidence,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn evaluate_boundary_rule(
    rule: &PolicyRule,
    from_b: &str,
    to_b: &str,
    from: &str,
    to: &str,
    edge_kind: &str,
) -> Option<String> {
    match rule {
        PolicyRule::ForbidDependency {
            from_boundary,
            to_boundary,
            reason,
        } => {
            if from_b == from_boundary && to_b == to_boundary {
                Some(reason.clone().unwrap_or_else(|| {
                    format!(
                        "Policy forbids dependencies from '{from_boundary}' to '{to_boundary}'."
                    )
                }))
            } else {
                None
            }
        }
        PolicyRule::AllowOnlyDependencies {
            from_boundary,
            allowed_boundaries,
            reason,
        } => {
            // Intra-boundary dependencies remain permitted unless cross-boundary.
            if from_b == from_boundary
                && to_b != from_b
                && !allowed_boundaries.iter().any(|b| b == to_b)
            {
                Some(reason.clone().unwrap_or_else(|| {
                    format!(
                        "Policy permits boundary '{from_boundary}' to depend only on [{}], not '{to_b}'.",
                        allowed_boundaries.join(", ")
                    )
                }))
            } else {
                None
            }
        }
        PolicyRule::DependencyRatchet {
            from_boundary,
            to_boundary,
            baseline,
            reason,
        } => {
            if edge_kind == "depends"
                && from_b == from_boundary
                && to_b == to_boundary
                && !baseline
                    .iter()
                    .any(|pair| pair.from == from && pair.to == to)
            {
                let mut message =
                    format!("Dependency ratchet has no baseline pair '{from}' -> '{to}'.");
                if let Some(reason) = reason {
                    message.push(' ');
                    message.push_str(reason);
                }
                Some(message)
            } else {
                None
            }
        }
    }
}

fn detect_dependency_cycles(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    let names: Vec<&str> = graph.components.keys().map(String::as_str).collect();
    let n = names.len();
    if n == 0 {
        return;
    }

    let index_of: BTreeMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(idx, &name)| (name, idx))
        .collect();

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut edge_evidence: BTreeMap<(usize, usize), Vec<EvidenceLocation>> = BTreeMap::new();

    for (src_idx, &src_name) in names.iter().enumerate() {
        let comp: &ComponentNode = &graph.components[src_name];
        let mut neighbors = BTreeSet::new();
        for dep in &comp.depends {
            if let Some(&dst_idx) = index_of.get(dep.value.as_str()) {
                neighbors.insert(dst_idx);
                edge_evidence
                    .entry((src_idx, dst_idx))
                    .or_default()
                    .extend(dependency_witnesses(
                        graph,
                        src_name,
                        &dep.value,
                        &dep.provenance,
                    ));
            }
        }
        adj[src_idx] = neighbors.into_iter().collect();
    }

    // Johnson's elementary cycle enumeration ordered lexicographically by start vertex `s`.
    let mut raw_cycles: Vec<Vec<usize>> = Vec::new();
    let mut blocked = vec![false; n];
    let mut b_map: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut stack = Vec::new();

    for s in 0..n {
        for u in s..n {
            blocked[u] = false;
            b_map[u].clear();
        }
        johnson_circuit(
            s,
            s,
            &adj,
            &mut blocked,
            &mut b_map,
            &mut stack,
            &mut raw_cycles,
        );
    }

    for cycle in raw_cycles {
        let mut cycle_names: Vec<String> =
            cycle.iter().map(|&idx| names[idx].to_string()).collect();
        let mut display_chain = cycle_names.clone();
        display_chain.push(names[cycle[0]].to_string());
        let cycle_display = display_chain.join(" -> ");

        let mut evidence = Vec::new();
        for pos in 0..cycle.len() {
            let u = cycle[pos];
            let v = cycle[(pos + 1) % cycle.len()];
            if let Some(locs) = edge_evidence.get(&(u, v)) {
                evidence.extend(locs.iter().cloned());
            }
        }

        // Preserve cycle order in subject, and keep distinct components list.
        cycle_names.dedup();
        findings.push(Finding {
            rule: FindingRule::DependencyCycle,
            severity: Severity::Warning,
            subject: cycle_display.clone(),
            concept: None,
            components: cycle_names,
            message: format!("Dependency cycle detected: {cycle_display}."),
            evidence,
        });
    }
}

fn johnson_circuit(
    v: usize,
    s: usize,
    adj: &[Vec<usize>],
    blocked: &mut [bool],
    b_map: &mut [BTreeSet<usize>],
    stack: &mut Vec<usize>,
    cycles: &mut Vec<Vec<usize>>,
) -> bool {
    let mut found_cycle = false;
    stack.push(v);
    blocked[v] = true;

    for &w in &adj[v] {
        if w < s {
            continue;
        }
        if w == s {
            cycles.push(stack.clone());
            found_cycle = true;
        } else if !blocked[w] && johnson_circuit(w, s, adj, blocked, b_map, stack, cycles) {
            found_cycle = true;
        }
    }

    if found_cycle {
        johnson_unblock(v, blocked, b_map);
    } else {
        for &w in &adj[v] {
            if w >= s {
                b_map[w].insert(v);
            }
        }
    }

    stack.pop();
    found_cycle
}

fn johnson_unblock(u: usize, blocked: &mut [bool], b_map: &mut [BTreeSet<usize>]) {
    blocked[u] = false;
    let dependents: Vec<usize> = std::mem::take(&mut b_map[u]).into_iter().collect();
    for w in dependents {
        if blocked[w] {
            johnson_unblock(w, blocked, b_map);
        }
    }
}

fn detect_invalid_annotations(graph: &ArchitecturalGraph, findings: &mut Vec<Finding>) {
    for inv in &graph.invalid_annotations {
        findings.push(Finding {
            rule: FindingRule::InvalidAnnotation,
            severity: Severity::Error,
            subject: inv
                .component
                .clone()
                .unwrap_or_else(|| format!("{}:{}", inv.provenance.file, inv.provenance.line)),
            concept: None,
            components: inv.component.clone().into_iter().collect(),
            message: inv.message.clone(),
            evidence: vec![EvidenceLocation::from(&inv.provenance)],
        });
    }

    for comp in graph.components.values() {
        let distinct_boundaries: BTreeSet<&str> =
            comp.boundaries.iter().map(|b| b.value.as_str()).collect();
        if distinct_boundaries.len() > 1 {
            findings.push(Finding {
                rule: FindingRule::InvalidAnnotation,
                severity: Severity::Error,
                subject: comp.id.clone(),
                concept: None,
                components: vec![comp.id.clone()],
                message: format!(
                    "Component '{}' declares conflicting boundaries: {}.",
                    comp.id,
                    distinct_boundaries
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                evidence: comp
                    .boundaries
                    .iter()
                    .map(|b| EvidenceLocation::from(&b.provenance))
                    .collect(),
            });
        }

        let distinct_kinds: BTreeSet<&str> = comp.kinds.iter().map(|k| k.value.as_str()).collect();
        if distinct_kinds.len() > 1 {
            findings.push(Finding {
                rule: FindingRule::InvalidAnnotation,
                severity: Severity::Error,
                subject: comp.id.clone(),
                concept: None,
                components: vec![comp.id.clone()],
                message: format!(
                    "Component '{}' declares conflicting kinds: {}.",
                    comp.id,
                    distinct_kinds.into_iter().collect::<Vec<_>>().join(", ")
                ),
                evidence: comp
                    .kinds
                    .iter()
                    .map(|k| EvidenceLocation::from(&k.provenance))
                    .collect(),
            });
        }
    }
}

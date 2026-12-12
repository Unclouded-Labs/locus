//! @locus component: locus.proposal
//! @locus description: Validates architectural proposals, projects intended facts, and compares graph changes.
//! @locus responsibility: Validate and apply proposed operations to a hypothetical graph.
//! @locus responsibility: Evaluate projected architecture and distinguish semantic, declaration, and evidence changes.
//! @locus owns: locus.architectural_change_proposal
//! @locus depends: locus.facts
//! @locus depends: locus.graph
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.scanner
//! @locus depends: locus.observe
//! @locus boundary: analysis

use crate::analysis::{AnalysisReport, analyze};
use crate::config::ProjectConfig;
use crate::facts::{ArchitecturalFact, FactKind, OriginType, Provenance};
use crate::graph::ArchitecturalGraph;
use crate::observe::project_observations;
use crate::scanner::is_valid_identifier;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod delta;
mod placement;
mod removal;

use delta::{Action, Declaration, declaration_delta, semantic_delta};
pub use delta::{
    ChangeComparison, Comparison, EffectiveMismatch, EvidenceChange, GraphChange, compare,
};
pub use placement::*;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ChangeClass {
    Implementation,
    Extension,
    ArchitecturalMutation,
    ArchitecturalIntroduction,
}

/// An authored YAML proposal in the Locus change format.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    intent: String,
    change: ChangeClass,
    #[serde(default)]
    rationale: String,
    #[serde(default)]
    affected_components: Vec<String>,
    #[serde(default)]
    new_components: Vec<NewComponent>,
    #[serde(default)]
    removed_components: Vec<String>,
    #[serde(default)]
    source_exclusions: BTreeMap<String, String>,
    #[serde(default)]
    new_responsibilities: Vec<Responsibility>,
    #[serde(default)]
    removed_responsibilities: Vec<Responsibility>,
    #[serde(default)]
    new_dependencies: Vec<Dependency>,
    #[serde(default)]
    removed_dependencies: Vec<Dependency>,
    #[serde(default)]
    ownership_changes: Vec<OwnershipChange>,
    #[serde(default)]
    boundary_changes: Vec<BoundaryChange>,
    #[serde(default)]
    placement: Vec<PlacementEntry>,
    #[serde(default)]
    supporting: Vec<Supporting>,
    #[serde(default)]
    alternatives: Vec<Alternative>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NewComponent {
    id: String,
    description: Option<String>,
    kind: Option<String>,
    boundary: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Responsibility {
    owner: String,
    responsibility: String,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DependencyKind {
    #[default]
    Depends,
    Implements,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DependencyScope {
    #[default]
    Relationship,
    Declaration,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dependency {
    from: String,
    to: String,
    #[serde(default)]
    kind: DependencyKind,
    #[serde(default)]
    scope: DependencyScope,
    // The design exercise used this field to explain the proposed edge.
    contract: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnershipChange {
    concept: String,
    from: Option<String>,
    to: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundaryChange {
    component: String,
    from: Option<String>,
    to: Option<String>,
}

impl Proposal {
    /// The authored intent identifying the proposed change.
    pub fn intent(&self) -> &str {
        &self.intent
    }

    /// Exact contract exclusions and their justifications, checked against the work's source scope.
    pub(crate) fn source_exclusions(&self) -> &BTreeMap<String, String> {
        &self.source_exclusions
    }

    /// Read a proposal file and deserialize its YAML fields.
    ///
    /// # Errors
    /// Returns an error if the file cannot be read or its syntax or fields are invalid.
    pub fn read(path: &Path) -> Result<Self> {
        let source = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read proposal {}", path.display()))?;
        Self::parse(&source, path)
    }

    /// Deserialize the YAML text of a proposal read from `path`.
    ///
    /// # Errors
    /// Returns an error if the syntax or fields are invalid.
    pub fn parse(source: &str, path: &Path) -> Result<Self> {
        serde_yaml_ng::from_str(source)
            .with_context(|| format!("cannot parse proposal {}", path.display()))
    }

    /// Validate all operations and build a hypothetical graph without modifying the baseline.
    ///
    /// # Errors
    /// Returns an issue if an operation is invalid against the baseline or contradicts another operation.
    pub fn project(
        &self,
        baseline: &ArchitecturalGraph,
        path: &Path,
    ) -> Validation<ArchitecturalGraph> {
        let projected = self.plan(baseline)?.apply(baseline, path)?;
        self.check_dependents(&projected)?;
        Ok(projected)
    }
}

/// A failed validation of a particular operation in a proposal.
#[derive(Debug, Serialize)]
pub struct ProposalIssue {
    /// Machine-readable reason for rejection.
    pub code: &'static str,
    /// Field or operation in the proposal document.
    pub operation: String,
    /// Explanation of the conflicting or unavailable facts.
    pub message: String,
    /// Existing declarations or structural reference locations relevant to the rejected operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Provenance>,
}

impl std::fmt::Display for ProposalIssue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "[{}] {}: {}",
            self.code, self.operation, self.message
        )
    }
}

impl std::error::Error for ProposalIssue {}

impl ProposalIssue {
    fn new(code: &'static str, operation: &str, message: impl Into<String>) -> Self {
        Self {
            code,
            operation: operation.to_string(),
            message: message.into(),
            evidence: Vec::new(),
        }
    }
}

impl Declaration {
    fn proposed_fact(&self, file: &Path, operation: &str) -> ArchitecturalFact {
        let target = match &self.kind {
            FactKind::Depends(target)
            | FactKind::Owns(target)
            | FactKind::Boundary(target)
            | FactKind::Implements(target) => Some(target.clone()),
            _ => None,
        };
        ArchitecturalFact {
            component: Some(self.component.clone()),
            kind: self.kind.clone(),
            provenance: Provenance {
                file: file.display().to_string(),
                // The YAML document and operation are known without a source annotation line.
                line: 0,
                line_end: None,
                origin: OriginType::Proposal,
                declaration: operation.to_string(),
                subject: Some(self.component.clone()),
                target,
            },
        }
    }
}

type Validation<T> = std::result::Result<T, ProposalIssue>;

#[derive(Default)]
struct Plan {
    edits: BTreeMap<Declaration, Edit>,
    /// Components that leave with every claim of their own.
    removed: BTreeSet<String>,
}

struct Edit {
    action: Action,
    operation: String,
    scope: DependencyScope,
}

impl Plan {
    fn edit(
        &mut self,
        operation: &str,
        action: Action,
        component: &str,
        kind: FactKind,
    ) -> Validation<()> {
        self.edit_scoped(
            operation,
            action,
            Declaration::new(component, kind),
            DependencyScope::Relationship,
        )
    }

    fn edit_scoped(
        &mut self,
        operation: &str,
        action: Action,
        declaration: Declaration,
        scope: DependencyScope,
    ) -> Validation<()> {
        if let Some(previous) = self.edits.get(&declaration) {
            let code = match (previous.action == action, action) {
                (false, _) => "contradictory_operation",
                (true, Action::Add) => "redundant_addition",
                (true, Action::Remove) => "redundant_removal",
            };
            return Err(ProposalIssue::new(
                code,
                operation,
                format!(
                    "{} was already specified by {}",
                    declaration.label(),
                    previous.operation
                ),
            ));
        }
        self.edits.insert(
            declaration,
            Edit {
                action,
                operation: operation.to_string(),
                scope,
            },
        );
        Ok(())
    }

    fn apply(self, baseline: &ArchitecturalGraph, file: &Path) -> Validation<ArchitecturalGraph> {
        let mut facts = baseline.declaration_facts();
        let mut declarations: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for fact in &facts {
            if let Some(identity) = Declaration::from_fact(fact) {
                declarations
                    .entry(identity)
                    .or_default()
                    .push(&fact.provenance);
            }
        }
        let mut expected_absent = BTreeSet::new();
        for (declaration, edit) in &self.edits {
            let operation = &edit.operation;
            let observed = match (&declaration.kind, edit.scope) {
                (FactKind::Depends(target), DependencyScope::Relationship) => baseline
                    .dependency_evidence(&declaration.component, target)
                    .map_or(&[][..], |evidence| evidence.observed.as_slice()),
                _ => &[],
            };
            match (edit.action, declarations.get(declaration)) {
                (Action::Add, Some(evidence)) => {
                    let mut issue = ProposalIssue::new(
                        "redundant_addition",
                        operation,
                        format!("{} is already declared", declaration.label()),
                    );
                    issue.evidence = evidence
                        .iter()
                        .map(|provenance| (*provenance).clone())
                        .collect();
                    return Err(issue);
                }
                (Action::Add, None) if !observed.is_empty() => {
                    let mut issue = ProposalIssue::new(
                        "redundant_addition",
                        operation,
                        format!(
                            "{} already exists as an observed dependency. Use scope: declaration to add an explicit annotation.",
                            declaration.label()
                        ),
                    );
                    issue
                        .evidence
                        .extend(observed.iter().map(|item| item.reference.clone()));
                    return Err(issue);
                }
                (Action::Remove, None) if observed.is_empty() => {
                    return Err(ProposalIssue::new(
                        "missing_removal",
                        operation,
                        format!("{} is not declared", declaration.label()),
                    ));
                }
                _ => {}
            }
            if edit.action == Action::Remove
                && edit.scope == DependencyScope::Relationship
                && let FactKind::Depends(target) = &declaration.kind
            {
                expected_absent.insert((declaration.component.clone(), target.clone()));
            }
        }
        facts.retain(|fact| {
            Declaration::from_fact(fact).is_none_or(|identity| {
                !self.removed.contains(&identity.component)
                    && self
                        .edits
                        .get(&identity)
                        .is_none_or(|edit| edit.action != Action::Remove)
            })
        });
        facts.extend(
            self.edits
                .iter()
                .filter(|(_, edit)| edit.action == Action::Add)
                .map(|(declaration, edit)| declaration.proposed_fact(file, &edit.operation)),
        );
        let mut graph = ArchitecturalGraph::build(&facts);
        if let Some(scope) = &baseline.observation_scope {
            let retained = project_observations(baseline, scope, &graph, &expected_absent);
            graph = ArchitecturalGraph::build_with_observations(facts, retained);
        }
        graph.observation_mode = "proposal_projection".to_string();
        Ok(graph)
    }
}

fn check_identifier(id: &str, operation: &str) -> Validation<()> {
    if is_valid_identifier(id) {
        Ok(())
    } else {
        Err(ProposalIssue::new(
            "invalid_identifier",
            operation,
            format!("invalid ID '{id}'"),
        ))
    }
}

fn require_component(components: &BTreeSet<&str>, id: &str, operation: &str) -> Validation<()> {
    check_identifier(id, operation)?;
    if components.contains(id) {
        Ok(())
    } else {
        Err(ProposalIssue::new(
            "unknown_id",
            operation,
            format!("unknown component '{id}'"),
        ))
    }
}

fn check_transition(from: Option<&str>, to: Option<&str>, operation: &str) -> Validation<()> {
    if from == to {
        return Err(ProposalIssue::new(
            "contradictory_operation",
            operation,
            "transition requires different source and destination values",
        ));
    }
    Ok(())
}

fn declaration_text(text: &str, operation: &str) -> Validation<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) {
        return Err(ProposalIssue::new(
            "invalid_value",
            operation,
            "annotation text must be a nonempty single line",
        ));
    }
    Ok(text.to_string())
}

impl Proposal {
    fn plan(&self, baseline: &ArchitecturalGraph) -> Validation<Plan> {
        let mut plan = Plan::default();
        if self.intent.trim().is_empty() {
            return Err(ProposalIssue::new(
                "empty_value",
                "intent",
                "intent cannot be empty",
            ));
        }
        self.check_removal_class()?;

        let mut components: BTreeSet<_> = baseline.components.keys().map(String::as_str).collect();
        for (index, component) in self.new_components.iter().enumerate() {
            let operation = format!("new_components[{}]", index + 1);
            check_identifier(&component.id, &operation)?;
            if !components.insert(component.id.as_str()) {
                return Err(ProposalIssue::new(
                    "redundant_addition",
                    &operation,
                    format!("component '{}' already exists or was added", component.id),
                ));
            }
            plan.edit(
                &operation,
                Action::Add,
                &component.id,
                FactKind::ComponentDeclaration,
            )?;
            if let Some(description) = &component.description {
                plan.edit(
                    &operation,
                    Action::Add,
                    &component.id,
                    FactKind::Description(declaration_text(description, &operation)?),
                )?;
            }
            for (value, field) in [
                (&component.kind, FactKind::Kind as fn(String) -> FactKind),
                (&component.boundary, FactKind::Boundary),
            ] {
                if let Some(value) = value {
                    check_identifier(value, &operation)?;
                    plan.edit(&operation, Action::Add, &component.id, field(value.clone()))?;
                }
            }
        }
        for (index, id) in self.affected_components.iter().enumerate() {
            require_component(
                &components,
                id,
                &format!("affected_components[{}]", index + 1),
            )?;
        }

        for (field, action, entries) in [
            (
                "new_responsibilities",
                Action::Add,
                &self.new_responsibilities,
            ),
            (
                "removed_responsibilities",
                Action::Remove,
                &self.removed_responsibilities,
            ),
        ] {
            for (index, entry) in entries.iter().enumerate() {
                let operation = format!("{field}[{}]", index + 1);
                require_component(&components, &entry.owner, &operation)?;
                plan.edit(
                    &operation,
                    action,
                    &entry.owner,
                    FactKind::Responsibility(declaration_text(&entry.responsibility, &operation)?),
                )?;
            }
        }
        for (field, action, entries) in [
            ("new_dependencies", Action::Add, &self.new_dependencies),
            (
                "removed_dependencies",
                Action::Remove,
                &self.removed_dependencies,
            ),
        ] {
            for (index, entry) in entries.iter().enumerate() {
                let operation = format!("{field}[{}]", index + 1);
                require_component(&components, &entry.from, &operation)?;
                if action == Action::Add {
                    require_component(&components, &entry.to, &operation)?;
                } else {
                    // Removing a declared but unresolved edge is also a useful change.
                    check_identifier(&entry.to, &operation)?;
                }
                let kind = match entry.kind {
                    DependencyKind::Depends => FactKind::Depends(entry.to.clone()),
                    DependencyKind::Implements => FactKind::Implements(entry.to.clone()),
                };
                let source = entry
                    .contract
                    .as_ref()
                    .map_or_else(|| operation.clone(), |note| format!("{operation} ({note})"));
                plan.edit_scoped(
                    &source,
                    action,
                    Declaration::new(&entry.from, kind),
                    entry.scope,
                )?;
            }
        }
        self.plan_ownership(baseline, &components, &mut plan)?;
        self.plan_boundaries(&components, &mut plan)?;
        self.plan_removals(baseline, &mut plan)?;
        Ok(plan)
    }

    fn plan_ownership(
        &self,
        baseline: &ArchitecturalGraph,
        components: &BTreeSet<&str>,
        plan: &mut Plan,
    ) -> Validation<()> {
        let mut concepts = BTreeSet::new();
        for (index, entry) in self.ownership_changes.iter().enumerate() {
            let operation = format!("ownership_changes[{}]", index + 1);
            check_identifier(&entry.concept, &operation)?;
            check_transition(entry.from.as_deref(), entry.to.as_deref(), &operation)?;
            if !concepts.insert(&entry.concept) {
                return Err(ProposalIssue::new(
                    "contradictory_operation",
                    &operation,
                    format!("more than one transition for '{}'", entry.concept),
                ));
            }
            let owners: BTreeSet<_> = baseline
                .concepts
                .get(&entry.concept)
                .into_iter()
                .flat_map(|concept| &concept.owners)
                .map(|owner| owner.value.as_str())
                .collect();
            let expected: BTreeSet<_> = entry.from.as_deref().into_iter().collect();
            if let Some(owner) = &entry.from {
                require_component(components, owner, &operation)?;
            }
            if let Some(owner) = &entry.to {
                require_component(components, owner, &operation)?;
            }
            if expected != owners {
                return Err(ProposalIssue::new(
                    "owner_mismatch",
                    &operation,
                    format!(
                        "concept '{}' has declared owners {:?}, expected {:?}",
                        entry.concept, owners, expected
                    ),
                ));
            }
            for (action, owner) in [(Action::Remove, &entry.from), (Action::Add, &entry.to)] {
                if let Some(owner) = owner {
                    plan.edit(
                        &operation,
                        action,
                        owner,
                        FactKind::Owns(entry.concept.clone()),
                    )?;
                }
            }
        }
        Ok(())
    }

    fn plan_boundaries(&self, components: &BTreeSet<&str>, plan: &mut Plan) -> Validation<()> {
        for (index, entry) in self.boundary_changes.iter().enumerate() {
            let operation = format!("boundary_changes[{}]", index + 1);
            require_component(components, &entry.component, &operation)?;
            check_transition(entry.from.as_deref(), entry.to.as_deref(), &operation)?;
            for (action, boundary) in [(Action::Remove, &entry.from), (Action::Add, &entry.to)] {
                if let Some(boundary) = boundary {
                    check_identifier(boundary, &operation)?;
                    plan.edit(
                        &operation,
                        action,
                        &entry.component,
                        FactKind::Boundary(boundary.clone()),
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// A valid proposal projected on a baseline, with the analyzer's findings.
#[derive(Debug, Serialize)]
pub struct Evaluation {
    /// Authored purpose of the proposal.
    pub intent: String,
    change: ChangeClass,
    /// Authored explanation, retained for human assessment.
    pub rationale: String,
    /// Original graph and its declaration and observation evidence.
    pub baseline: ArchitecturalGraph,
    /// Hypothetical graph after applying the proposal.
    pub projected: ArchitecturalGraph,
    /// Intended semantic changes.
    pub intended: Vec<GraphChange>,
    /// Intended declaration changes when the baseline supports structural observation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration_delta: Option<Vec<GraphChange>>,
    /// Findings already present before projection under the same project rules.
    pub baseline_analysis: AnalysisReport,
    /// Findings from the existing rules evaluated on the projected graph.
    pub analysis: AnalysisReport,
    /// Applicable project procedures for the evaluation activity.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<crate::analysis::BoundSkill>,
}

impl Evaluation {
    /// Select validated evaluation skills for the components named or changed by the proposal.
    pub fn select_skills(&mut self, proposal: &Proposal, skills: Vec<crate::analysis::BoundSkill>) {
        self.skills = skills
            .into_iter()
            .filter(|skill| {
                let component = &skill.binding.component;
                skill.applies_to("evaluation")
                    && (proposal.affected_components.contains(component)
                        || self
                            .intended
                            .iter()
                            .any(|change| change.touches_component(component))
                        || self
                            .declaration_delta
                            .iter()
                            .flatten()
                            .any(|change| change.touches_component(component)))
            })
            .collect();
    }
}

/// Apply a validated proposal and run the existing architectural analyzer.
///
/// # Errors
/// Returns a proposal issue if an operation is invalid against the baseline or contradicts another operation.
pub fn evaluate(
    baseline: ArchitecturalGraph,
    config: &ProjectConfig,
    proposal: &Proposal,
    path: &Path,
) -> Validation<Evaluation> {
    let mut projected = proposal.project(&baseline, path)?;
    projected.record_dependency_knowledge(&config.dependency_records);
    let intended = semantic_delta(&baseline, &projected);
    let declaration_delta = baseline
        .observation_scope
        .as_ref()
        .map(|_| declaration_delta(&baseline, &projected));
    let analysis = analyze(&projected, config);
    let baseline_analysis = analyze(&baseline, config);
    Ok(Evaluation {
        intent: proposal.intent.clone(),
        change: proposal.change,
        rationale: proposal.rationale.clone(),
        baseline,
        projected,
        intended,
        declaration_delta,
        baseline_analysis,
        analysis,
        skills: Vec::new(),
    })
}

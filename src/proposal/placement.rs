//! @locus component: locus.proposal
//! @locus responsibility: Validate responsibility placements against a baseline and the inspection evidence.
//! @locus responsibility: Compare finished work with its accepted placement.
//! @locus responsibility: Raise advisory questions about heavily loaded or widely referenced owners.
//! Responsibility placement: who owns each changed responsibility and how others take part.

use super::{
    Action, ChangeClass, Comparison, GraphChange, Proposal, ProposalIssue, Responsibility,
    Validation,
};
use crate::analysis::FindingRule;
use crate::facts::FactKind;
use crate::graph::{ArchitecturalGraph, ComponentNode, RelationshipKind};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// The owner of one changed responsibility.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementEntry {
    /// Responsibility text, matched exactly after trimming.
    pub responsibility: String,
    /// Component that decides this responsibility.
    pub owner: String,
    /// How the responsibility relates to the baseline.
    pub action: PlacementAction,
    /// Current implementation as `path[:line]`.
    pub today: Option<String>,
}

/// How a placed responsibility relates to the baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementAction {
    /// The owner already declares the responsibility.
    Extend,
    /// Another component hands the responsibility to the owner.
    Move,
    /// The owner gains a responsibility.
    Introduce,
}

/// A component that takes part without deciding a changed responsibility.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Supporting {
    /// Participating component.
    pub component: String,
    /// What it does for the owners.
    pub role: String,
}

/// An owner that was considered and rejected.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alternative {
    /// Component that was considered.
    pub owner: String,
    /// Why it cannot absorb the responsibility.
    pub rejected_because: String,
}

/// The components a proposal involves, by the part each one plays.
#[derive(Debug, Clone, Default)]
pub struct Participants {
    /// Owners of placed responsibilities.
    pub owners: BTreeSet<String>,
    /// Components that support the owners.
    pub supporting: BTreeSet<String>,
    /// Components that give up a responsibility or concept.
    pub previous: BTreeSet<String>,
    /// Components that are removed.
    pub removed: BTreeSet<String>,
}

impl Participants {
    /// Every involved component, whatever its part.
    pub fn all(&self) -> BTreeSet<&str> {
        self.owners
            .iter()
            .chain(&self.supporting)
            .chain(&self.previous)
            .chain(&self.removed)
            .map(String::as_str)
            .collect()
    }
}

/// A source file that changed while the work was done.
#[derive(Debug, Clone)]
pub struct SourceChange {
    /// Project-relative path.
    pub file: String,
    /// Components that attributed the file at the baseline or attribute it now.
    pub components: BTreeSet<String>,
    /// Why some of its content is attributed to no component, if any is.
    pub gap: Option<AttributionGap>,
}

/// Where a changed file lacks a component attribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributionGap {
    /// It is a source file now and names no component.
    Now,
    /// It named no component when the work was registered.
    AtRegistration,
    /// The current source scope leaves it out, so its attribution cannot be read.
    OutOfScope,
}

/// A contradiction between a placement and what was built.
#[derive(Debug, Clone)]
pub struct PlacementViolation {
    /// The kind of contradiction.
    pub rule: FindingRule,
    /// The file, component or property that contradicts the placement.
    pub subject: String,
    /// What differs and how to resolve it in the project.
    pub message: String,
    /// Components involved.
    pub components: Vec<String>,
    /// Amending the placement would also resolve it.
    pub amendable: bool,
}

/// Find where the changes made contradict the placement.
///
/// `comparison` compares the baseline, the placement projected on it and the finished
/// architecture. `new_edges` holds the dependencies observed now and not at the baseline, and
/// `revealed` those of them that the source scope and observation settings at registration do
/// not show.
/// Description, kind and constraint claims are free text about a component and are not
/// compared.
pub fn review_placement(
    proposal: &Proposal,
    comparison: &Comparison,
    changes: &[SourceChange],
    new_edges: &BTreeSet<(String, String)>,
    revealed: &BTreeSet<(String, String)>,
) -> Vec<PlacementViolation> {
    let participants = proposal.participants();
    let mut violations = scope_violations(&participants.all(), changes);
    for change in &comparison.actual {
        if let Some(reason) = proposal.second_owner(change, &participants.supporting) {
            violations.push(change_violation(
                FindingRule::SplitResponsibility,
                change,
                &format!("{reason}; remove it"),
            ));
        }
    }
    for change in &comparison.unexpected {
        if is_compared(change)
            && proposal
                .second_owner(change, &participants.supporting)
                .is_none()
        {
            let reason = if removes_component(change) {
                "it is not listed in removed_components; restore it"
            } else {
                "it is not in the placement; revert it"
            };
            violations.push(change_violation(
                FindingRule::UnplannedChange,
                change,
                reason,
            ));
        }
    }
    let compared = comparison.effective_mismatches.iter().filter(|mismatch| {
        !mismatch.subject.ends_with(" primary description")
            && !mismatch.subject.ends_with(" primary kind")
    });
    for mismatch in compared {
        let value = |value: &Option<String>| value.as_deref().unwrap_or("none").to_string();
        // Both forms of subject begin with the component.
        let component = mismatch.subject.split(' ').next().unwrap_or_default();
        violations.push(PlacementViolation {
            rule: FindingRule::UnplannedChange,
            subject: mismatch.subject.clone(),
            message: format!(
                "{} is {} where the placement gives {}; revert it",
                mismatch.subject,
                value(&mismatch.actual),
                value(&mismatch.projected),
            ),
            components: vec![component.to_string()],
            amendable: true,
        });
    }
    for (from, to) in new_edges {
        let placed = proposal
            .new_dependencies
            .iter()
            .any(|edge| edge.from == *from && edge.to == *to);
        // A newly declared dependency is already reported as a change to the map.
        let declared = comparison
            .unexpected
            .iter()
            .any(|change| adds_dependency(change, from, to));
        if !placed && !declared {
            violations.push(PlacementViolation {
                rule: FindingRule::UnplannedChange,
                subject: from.clone(),
                message: if revealed.contains(&(from.clone(), to.clone())) {
                    format!(
                        "{from} is observed depending on {to}, which was added or became visible \
                         with the change of source scope or observation settings; declare it and \
                         add it to new_dependencies, or remove the use"
                    )
                } else {
                    format!(
                        "{from} is now observed depending on {to}, which the placement does not \
                         add; remove the use"
                    )
                },
                components: vec![from.clone(), to.clone()],
                amendable: true,
            });
        }
    }
    for change in comparison
        .missing
        .iter()
        .filter(|change| is_compared(change))
    {
        violations.push(change_violation(
            FindingRule::UnrealizedPlacement,
            change,
            "it was placed and is not in the result; make the change",
        ));
    }
    violations
}

/// Changed files must be attributed, and only to components the placement involves.
fn scope_violations(placed: &BTreeSet<&str>, changes: &[SourceChange]) -> Vec<PlacementViolation> {
    changes
        .iter()
        .filter_map(|change| {
            let outside: Vec<_> = change
                .components
                .iter()
                .filter(|component| !placed.contains(component.as_str()))
                .cloned()
                .collect();
            let file = &change.file;
            // No amendment or attribution changes what the file was at registration.
            let registered = change.gap == Some(AttributionGap::AtRegistration);
            let amendable = !registered && !outside.is_empty();
            let message = if registered {
                format!(
                    "{file} changed and had no component attribution at registration, which no \
                     placement covers; restore it"
                )
            } else if amendable {
                format!(
                    "{file} changed and involves {}, which the placement does not name; restore it",
                    outside.join(", ")
                )
            } else {
                match change.gap? {
                    AttributionGap::OutOfScope => format!(
                        "{file} is left out of the source scope it was registered under and is \
                         attributed to no component; lift the exclusion or restore the earlier \
                         source patterns"
                    ),
                    _ => format!(
                        "{file} changed and is attributed to no component; attribute it in the \
                         source contract to a placed one"
                    ),
                }
            };
            Some(PlacementViolation {
                rule: FindingRule::PlacementScope,
                subject: file.clone(),
                message,
                components: outside,
                amendable,
            })
        })
        .collect()
}

/// Whether the change declares that `from` depends on `to`.
fn adds_dependency(change: &GraphChange, from: &str, to: &str) -> bool {
    let (action, declaration) = change.parts();
    action == Action::Add
        && declaration.component == from
        && matches!(&declaration.kind, FactKind::Depends(target) if target == to)
}

/// Whether completion holds this claim to the placement.
fn is_compared(change: &GraphChange) -> bool {
    !matches!(
        change.parts().1.kind,
        FactKind::Description(_) | FactKind::Kind(_) | FactKind::Constraint(_)
    )
}

/// Whether the change removes a component's declaration.
fn removes_component(change: &GraphChange) -> bool {
    let (action, declaration) = change.parts();
    action == Action::Remove && declaration.kind == FactKind::ComponentDeclaration
}

/// A violation about one added or removed architectural claim.
fn change_violation(rule: FindingRule, change: &GraphChange, reason: &str) -> PlacementViolation {
    let (_, declaration) = change.parts();
    let mut components = vec![declaration.component.clone()];
    if let FactKind::Depends(target) | FactKind::Implements(target) = &declaration.kind {
        components.push(target.clone());
    }
    PlacementViolation {
        rule,
        subject: declaration.component.clone(),
        message: format!("{}: {reason}", change.label()),
        components,
        amendable: true,
    }
}

/// Responsibilities from which a component's load is questioned.
const MANY_RESPONSIBILITIES: usize = 5;
/// Dependencies from which a component's load is questioned.
const MANY_DEPENDENCIES: usize = 8;

/// Questions to reflect on before adding work to heavily loaded or widely referenced owners.
///
/// `graph` is the declared map and `observed` holds the dependencies observed in source, or is
/// absent when nothing was observed. The questions rest on counts and names, so they are prompts
/// and never findings. Components the graph does not declare are passed over.
pub fn placement_notes(
    graph: &ArchitecturalGraph,
    components: &BTreeSet<&str>,
    observed: Option<&BTreeSet<(String, String)>>,
) -> Vec<String> {
    let mut notes = Vec::new();
    for component in components.iter().filter_map(|id| graph.components.get(*id)) {
        let id = &component.id;
        let responsibilities: BTreeSet<_> = component
            .responsibilities
            .iter()
            .map(|responsibility| responsibility.value.trim())
            .collect();
        if responsibilities.len() >= MANY_RESPONSIBILITIES {
            notes.push(format!(
                "{id} has {} responsibilities: does the new work belong with them?",
                responsibilities.len()
            ));
        }
        notes.extend(dependency_note(graph, id, observed));
        notes.extend(concept_notes(graph, component));
    }
    notes
}

/// Ask about a component declaring many dependencies, saying how many of them were observed.
fn dependency_note(
    graph: &ArchitecturalGraph,
    id: &str,
    observed: Option<&BTreeSet<(String, String)>>,
) -> Option<String> {
    let declared: BTreeSet<_> = graph
        .relationships
        .iter()
        .filter(|edge| edge.kind == RelationshipKind::DependsOn && edge.from == id)
        .map(|edge| &edge.to)
        .collect();
    let total = declared.len();
    if total < MANY_DEPENDENCIES {
        return None;
    }
    let evidence = match observed {
        None => "all declared, unverified".to_string(),
        Some(observed) => {
            let seen = declared
                .iter()
                .filter(|to| observed.contains(&(id.to_string(), to.to_string())))
                .count();
            format!("all declared; {seen} observed, {} unverified", total - seen)
        }
    };
    Some(format!(
        "{id} has {total} dependencies ({evidence}): does it decide anything beyond \
         coordinating them?"
    ))
}

/// Ask about each owned concept that another component's responsibility names.
fn concept_notes(graph: &ArchitecturalGraph, component: &ComponentNode) -> Vec<String> {
    let id = &component.id;
    let concepts: BTreeSet<_> = component.owns.iter().map(|owned| &owned.value).collect();
    concepts
        .into_iter()
        .filter_map(|concept| {
            let naming: Vec<_> = graph
                .components
                .values()
                .filter(|other| {
                    other.id != *id
                        && other
                            .responsibilities
                            .iter()
                            .any(|responsibility| mentions(&responsibility.value, concept))
                })
                .map(|other| other.id.as_str())
                .collect();
            (!naming.is_empty()).then(|| {
                format!(
                    "{id} owns {concept}, which responsibilities of {} name: who decides it?",
                    naming.join(", ")
                )
            })
        })
        .collect()
}

/// Whether the text names the identifier itself, not a longer one containing it.
fn mentions(text: &str, id: &str) -> bool {
    let part = |next: char| next.is_ascii_alphanumeric() || matches!(next, '.' | '_' | '-');
    text.match_indices(id).any(|(start, _)| {
        let after = &text[start + id.len()..];
        // A full stop may end the sentence instead of continuing the identifier.
        let after = after.strip_prefix('.').unwrap_or(after);
        !text[..start].ends_with(part) && !after.starts_with(part)
    })
}

impl Proposal {
    /// Why an actual change gives a responsibility or concept a second decider.
    fn second_owner(&self, change: &GraphChange, supporting: &BTreeSet<String>) -> Option<String> {
        let (Action::Add, declaration) = change.parts() else {
            return None;
        };
        let component = &declaration.component;
        match &declaration.kind {
            FactKind::Responsibility(text) => {
                let elsewhere = self.placement.iter().find(|entry| {
                    entry.responsibility.trim() == text.trim() && entry.owner != *component
                });
                if let Some(entry) = elsewhere {
                    Some(format!(
                        "the responsibility is placed on '{}' alone",
                        entry.owner
                    ))
                } else {
                    supporting
                        .contains(component)
                        .then(|| "a supporting component gains a responsibility".to_string())
                }
            }
            FactKind::Owns(_) if supporting.contains(component) => {
                Some("a supporting component gains concept ownership".to_string())
            }
            _ => None,
        }
    }

    /// Collect the components named by the placement and removal operations.
    pub fn participants(&self) -> Participants {
        Participants {
            owners: self
                .placement
                .iter()
                .map(|entry| entry.owner.clone())
                .collect(),
            supporting: self
                .supporting
                .iter()
                .map(|entry| entry.component.clone())
                .collect(),
            previous: self
                .removed_responsibilities
                .iter()
                .map(|entry| entry.owner.clone())
                .chain(
                    self.ownership_changes
                        .iter()
                        .filter_map(|change| change.from.clone()),
                )
                .collect(),
            removed: self.removed_components.iter().cloned().collect(),
        }
    }

    /// Check the placement against the baseline and the evidence the author inspected.
    ///
    /// `current` is the map as it stands, `inspected` holds component IDs, and `sources` maps each
    /// project-relative source path to the components it is attributed to.
    /// Operation validity is checked separately by projecting the proposal.
    ///
    /// # Errors
    /// Returns the first issue found: a missing placement, missing detail for the change class,
    /// a split responsibility, a disagreement with the baseline or operations, an uninspected
    /// component, or an unjustified new owner.
    pub fn check_placement(
        &self,
        baseline: &ArchitecturalGraph,
        current: &ArchitecturalGraph,
        inspected: &BTreeSet<String>,
        sources: &BTreeMap<String, BTreeSet<String>>,
    ) -> Result<(), ProposalIssue> {
        if self.placement.is_empty() {
            let removal = if self.removed_components.is_empty() {
                ""
            } else {
                "; a removal needs a placement entry for a surviving owner, even when it changes \
                 no responsibility"
            };
            return Err(ProposalIssue::new(
                "missing_placement",
                "placement",
                format!("name the owner of each changed responsibility{removal}"),
            ));
        }
        self.check_class_requirements()?;
        self.check_single_ownership()?;
        self.check_entries(baseline, sources)?;
        self.check_agreement()?;
        self.check_known_components(baseline)?;
        self.check_inspected(baseline, current, inspected)?;
        self.check_new_owners(baseline, inspected)
    }

    fn check_class_requirements(&self) -> Validation<()> {
        self.check_removal_class()?;
        let refuse = |operation: &str, message: &str| {
            Err(ProposalIssue::new("class_requirement", operation, message))
        };
        for (index, entry) in self.placement.iter().enumerate() {
            let operation = format!("placement[{}]", index + 1);
            let located = entry
                .today
                .as_deref()
                .is_some_and(|today| !today.trim().is_empty());
            if entry.action != PlacementAction::Introduce && !located {
                return refuse(&operation, "extend and move require 'today'");
            }
            if matches!(self.change, ChangeClass::Implementation)
                && entry.action != PlacementAction::Extend
            {
                return refuse(&operation, "an implementation change can only extend");
            }
        }
        for (index, entry) in self.supporting.iter().enumerate() {
            if entry.role.trim().is_empty() {
                let operation = format!("supporting[{}]", index + 1);
                return refuse(&operation, "a supporting component needs a role");
            }
        }
        match self.change {
            ChangeClass::Implementation if self.has_operations() => refuse(
                "change",
                "an implementation change cannot carry architectural operations",
            ),
            ChangeClass::ArchitecturalMutation if self.rationale.trim().is_empty() => refuse(
                "rationale",
                "an architectural mutation must say why the current owner is wrong",
            ),
            ChangeClass::ArchitecturalIntroduction if self.alternatives.is_empty() => refuse(
                "alternatives",
                "an architectural introduction must name the alternatives it rejects",
            ),
            _ => Ok(()),
        }
    }

    fn has_operations(&self) -> bool {
        !(self.new_components.is_empty()
            && self.removed_components.is_empty()
            && self.new_responsibilities.is_empty()
            && self.removed_responsibilities.is_empty()
            && self.new_dependencies.is_empty()
            && self.removed_dependencies.is_empty()
            && self.ownership_changes.is_empty()
            && self.boundary_changes.is_empty())
    }

    /// Each responsibility has one owner, and supporting components gain no ownership.
    fn check_single_ownership(&self) -> Validation<()> {
        let mut owners = BTreeMap::new();
        for (index, entry) in self.placement.iter().enumerate() {
            let text = entry.responsibility.trim();
            if let Some(first) = owners.insert(text, &entry.owner)
                && first != &entry.owner
            {
                return Err(ProposalIssue::new(
                    "split_responsibility",
                    &format!("placement[{}]", index + 1),
                    format!("'{text}' is placed on both '{first}' and '{}'", entry.owner),
                ));
            }
        }
        let supporting = self.participants().supporting;
        let responsibilities = self
            .new_responsibilities
            .iter()
            .enumerate()
            .map(|(index, entry)| ("new_responsibilities", index, Some(&entry.owner)));
        let concepts = self
            .ownership_changes
            .iter()
            .enumerate()
            .map(|(index, change)| ("ownership_changes", index, change.to.as_ref()));
        for (field, index, gains) in responsibilities.chain(concepts) {
            if let Some(component) = gains.filter(|component| supporting.contains(*component)) {
                return Err(ProposalIssue::new(
                    "split_responsibility",
                    &format!("{field}[{}]", index + 1),
                    format!(
                        "supporting component '{component}' gains ownership; \
                         place that as its own responsibility or leave it with an owner"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Each entry must be borne out by the baseline, the operations and the source files.
    fn check_entries(
        &self,
        baseline: &ArchitecturalGraph,
        sources: &BTreeMap<String, BTreeSet<String>>,
    ) -> Validation<()> {
        for (index, entry) in self.placement.iter().enumerate() {
            let operation = format!("placement[{}]", index + 1);
            let refuse = |message| {
                Err(ProposalIssue::new(
                    "placement_mismatch",
                    &operation,
                    message,
                ))
            };
            let (owner, text) = (&entry.owner, entry.responsibility.trim());
            let added = names(&self.new_responsibilities, owner, text);
            match entry.action {
                PlacementAction::Extend => {
                    let declared = baseline.components.get(owner).is_some_and(|component| {
                        component
                            .responsibilities
                            .iter()
                            .any(|responsibility| responsibility.value.trim() == text)
                    });
                    if !declared {
                        return refuse(format!("'{owner}' does not declare '{text}'"));
                    }
                    if names(&self.removed_responsibilities, owner, text) {
                        return refuse(format!("'{text}' is both extended and removed"));
                    }
                }
                PlacementAction::Introduce if !added => {
                    return refuse(format!(
                        "introducing '{text}' needs a new_responsibilities entry for '{owner}'"
                    ));
                }
                PlacementAction::Move => {
                    let removed = self.removed_responsibilities.iter().any(|removal| {
                        removal.owner != *owner && removal.responsibility.trim() == text
                    });
                    if !(added && removed) {
                        return refuse(format!(
                            "moving '{text}' needs it removed from another owner and added to '{owner}'"
                        ));
                    }
                }
                PlacementAction::Introduce => {}
            }
            // Introducing or moving must not leave another component deciding the same thing.
            let kept = baseline.components.iter().find(|(id, component)| {
                *id != owner
                    && component
                        .responsibilities
                        .iter()
                        .any(|responsibility| responsibility.value.trim() == text)
                    && !names(&self.removed_responsibilities, id, text)
            });
            if entry.action != PlacementAction::Extend
                && let Some((other, _)) = kept
            {
                return Err(ProposalIssue::new(
                    "split_responsibility",
                    &operation,
                    format!(
                        "'{other}' already declares '{text}'; extend it there, or move it \
                         with removed_responsibilities"
                    ),
                ));
            }
            if let Some(today) = &entry.today {
                let Some(attributed) = sources.get(source_path(today)) else {
                    return refuse(format!("'{today}' does not name a source file"));
                };
                let deciding = self.deciding_today(entry);
                if !deciding.is_empty() && !deciding.iter().any(|id| attributed.contains(*id)) {
                    return refuse(format!(
                        "'{today}' is not attributed to '{}', which decides this now",
                        deciding.join("' or '")
                    ));
                }
            }
        }
        Ok(())
    }

    /// The components that decide an entry's responsibility in the baseline; none for a new one.
    fn deciding_today<'a>(&'a self, entry: &'a PlacementEntry) -> Vec<&'a str> {
        match entry.action {
            PlacementAction::Extend => vec![&entry.owner],
            PlacementAction::Move => self
                .removed_responsibilities
                .iter()
                .filter(|removal| {
                    removal.owner != entry.owner
                        && removal.responsibility.trim() == entry.responsibility.trim()
                })
                .map(|removal| removal.owner.as_str())
                .collect(),
            PlacementAction::Introduce => Vec::new(),
        }
    }

    /// The operation and component lists must not say more or less than the placement.
    fn check_agreement(&self) -> Validation<()> {
        let refuse = |operation: &str, message: String| {
            Err(ProposalIssue::new("placement_mismatch", operation, message))
        };
        for (index, added) in self.new_responsibilities.iter().enumerate() {
            let placed = self.placement.iter().any(|entry| {
                entry.owner == added.owner
                    && entry.responsibility.trim() == added.responsibility.trim()
            });
            if !placed {
                return refuse(
                    &format!("new_responsibilities[{}]", index + 1),
                    format!("'{}' has no placement entry", added.responsibility.trim()),
                );
            }
        }
        let participants = self.participants();
        if let Some(both) = participants
            .owners
            .intersection(&participants.supporting)
            .next()
        {
            return refuse(
                "supporting",
                format!("'{both}' is listed as both owner and supporting"),
            );
        }
        for (index, change) in self.ownership_changes.iter().enumerate() {
            if let Some(to) = &change.to
                && !participants.owners.contains(to)
                && !participants.supporting.contains(to)
            {
                return refuse(
                    &format!("ownership_changes[{}]", index + 1),
                    format!(
                        "'{to}' gains '{}' but owns no placed responsibility",
                        change.concept
                    ),
                );
            }
        }
        // A removed component may be listed as affected, or left to removed_components.
        let kept = |id: &&String| !participants.removed.contains(*id);
        let affected: BTreeSet<_> = self.affected_components.iter().filter(kept).collect();
        let involved: BTreeSet<_> = participants
            .owners
            .union(&participants.supporting)
            .filter(kept)
            .collect();
        if !self.affected_components.is_empty() && affected != involved {
            return refuse(
                "affected_components",
                format!("expected the owners and supporting components {involved:?}"),
            );
        }
        Ok(())
    }

    /// Supporting components must be declared or proposed, and alternatives declared.
    fn check_known_components(&self, baseline: &ArchitecturalGraph) -> Validation<()> {
        let supporting = self
            .supporting
            .iter()
            .enumerate()
            .map(|(index, entry)| ("supporting", index, &entry.component));
        let alternatives = self
            .alternatives
            .iter()
            .enumerate()
            .map(|(index, entry)| ("alternatives", index, &entry.owner));
        for (field, index, component) in supporting.chain(alternatives) {
            if baseline.components.contains_key(component) {
                continue;
            }
            let proposed = self.new_components.iter().any(|new| new.id == *component);
            let message = match (proposed, field) {
                (true, "supporting") => continue,
                (true, _) => {
                    format!("'{component}' is proposed; alternatives must be existing components")
                }
                (false, _) => format!("unknown component '{component}'"),
            };
            return Err(ProposalIssue::new(
                "placement_mismatch",
                &format!("{field}[{}]", index + 1),
                message,
            ));
        }
        Ok(())
    }

    fn check_inspected(
        &self,
        baseline: &ArchitecturalGraph,
        current: &ArchitecturalGraph,
        inspected: &BTreeSet<String>,
    ) -> Validation<()> {
        let owners = self
            .placement
            .iter()
            .enumerate()
            .filter(|(_, entry)| baseline.components.contains_key(&entry.owner))
            .map(|(index, entry)| ("placement", index, &entry.owner));
        let alternatives = self
            .alternatives
            .iter()
            .enumerate()
            .map(|(index, entry)| ("alternatives", index, &entry.owner));
        let removed = self
            .removed_components
            .iter()
            .enumerate()
            .filter(|(_, id)| baseline.components.contains_key(*id))
            .map(|(index, id)| ("removed_components", index, id));
        for (field, index, component) in owners.chain(alternatives).chain(removed) {
            if !inspected.contains(component) {
                let command = format!("`locus context {component} --work <unit>` without --brief");
                // Context records nothing about a component that is gone.
                let recovery = if current.components.contains_key(component) {
                    format!("was not inspected; run {command}")
                } else {
                    format!(
                        "was not inspected and no longer exists; restore it, run {command}, then \
                         delete it again"
                    )
                };
                return Err(ProposalIssue::new(
                    "not_inspected",
                    &format!("{field}[{}]", index + 1),
                    format!("'{component}' {recovery}"),
                ));
            }
        }
        Ok(())
    }

    /// A new owner needs an inspected existing component that could not absorb the work.
    fn check_new_owners(
        &self,
        baseline: &ArchitecturalGraph,
        inspected: &BTreeSet<String>,
    ) -> Validation<()> {
        let justified = self.alternatives.iter().any(|alternative| {
            baseline.components.contains_key(&alternative.owner)
                && inspected.contains(&alternative.owner)
                && !alternative.rejected_because.trim().is_empty()
        });
        for (index, entry) in self.placement.iter().enumerate() {
            if !justified && !baseline.components.contains_key(&entry.owner) {
                return Err(ProposalIssue::new(
                    "unjustified_owner",
                    &format!("placement[{}]", index + 1),
                    format!(
                        "new owner '{}' needs an inspected existing component in alternatives \
                         with the reason it cannot absorb the responsibility",
                        entry.owner
                    ),
                ));
            }
        }
        Ok(())
    }
}

fn names(entries: &[Responsibility], owner: &str, text: &str) -> bool {
    entries
        .iter()
        .any(|entry| entry.owner == owner && entry.responsibility.trim() == text)
}

/// Reduce `today` (`path[:line]`) to the project-relative path.
fn source_path(today: &str) -> &str {
    let path = today.strip_prefix("./").unwrap_or(today);
    match path.rsplit_once(':') {
        Some((file, line))
            if !line.is_empty() && line.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            file
        }
        _ => path,
    }
}

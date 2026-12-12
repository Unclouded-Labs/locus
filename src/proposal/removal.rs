//! @locus component: locus.proposal
//! The declared removal of components: what it requires and what it leaves behind.

use super::{Action, ChangeClass, Declaration, Plan, Proposal, ProposalIssue, Validation};
use crate::facts::FactKind;
use crate::graph::{ArchitecturalGraph, RelationshipKind};
use std::collections::BTreeSet;

impl Proposal {
    /// The components the proposal removes.
    pub fn removed_components(&self) -> &[String] {
        &self.removed_components
    }

    /// Only a change to the architecture removes a component.
    pub(super) fn check_removal_class(&self) -> Validation<()> {
        if self.removed_components.is_empty()
            || matches!(
                self.change,
                ChangeClass::ArchitecturalMutation | ChangeClass::ArchitecturalIntroduction
            )
        {
            return Ok(());
        }
        Err(ProposalIssue::new(
            "class_requirement",
            "removed_components",
            "only an architectural_mutation or an architectural_introduction removes a component",
        ))
    }

    /// Record the removed components, once the other operations are planned.
    ///
    /// Each must be an existing component that nothing is added to and that the same proposal
    /// leaves with no responsibility or concept.
    pub(super) fn plan_removals(
        &self,
        baseline: &ArchitecturalGraph,
        plan: &mut Plan,
    ) -> Validation<()> {
        for (index, id) in self.removed_components.iter().enumerate() {
            let operation = format!("removed_components[{}]", index + 1);
            let refuse = |code, message| Err(ProposalIssue::new(code, &operation, message));
            if self.new_components.iter().any(|new| new.id == *id) {
                return refuse(
                    "contradictory_operation",
                    format!("'{id}' is also in new_components"),
                );
            }
            super::require_component(
                &baseline.components.keys().map(String::as_str).collect(),
                id,
                &operation,
            )?;
            if !plan.removed.insert(id.clone()) {
                return refuse("redundant_removal", format!("'{id}' is listed twice"));
            }
            let component = &baseline.components[id];
            let responsibilities = component.responsibilities.iter().map(|declared| {
                (
                    "responsibility",
                    FactKind::Responsibility(declared.value.clone()),
                    &declared.value,
                )
            });
            let concepts = component
                .owns
                .iter()
                .map(|owned| ("concept", FactKind::Owns(owned.value.clone()), &owned.value));
            let kept: BTreeSet<_> = responsibilities
                .chain(concepts)
                .filter(|(_, kind, _)| {
                    plan.edits
                        .get(&Declaration::new(id, kind.clone()))
                        .is_none_or(|edit| edit.action != Action::Remove)
                })
                .map(|(what, _, value)| format!("{what} '{value}'"))
                .collect();
            if !kept.is_empty() {
                return refuse(
                    "component_not_empty",
                    format!(
                        "'{id}' still declares {}; remove or move each with \
                         removed_responsibilities and ownership_changes in this proposal",
                        kept.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                );
            }
        }
        for (declaration, edit) in &plan.edits {
            let target = match &declaration.kind {
                FactKind::Depends(target) | FactKind::Implements(target) => Some(target),
                _ => None,
            };
            let removed = [Some(&declaration.component), target]
                .into_iter()
                .flatten()
                .find(|id| plan.removed.contains(*id));
            if edit.action == Action::Add
                && let Some(id) = removed
            {
                return Err(ProposalIssue::new(
                    "contradictory_operation",
                    &edit.operation,
                    format!(
                        "{id} is removed, so '{}' cannot be added",
                        declaration.label()
                    ),
                ));
            }
        }
        Ok(())
    }

    /// No surviving component may still depend on or implement a removed one.
    pub(super) fn check_dependents(&self, projected: &ArchitecturalGraph) -> Validation<()> {
        for (index, id) in self.removed_components.iter().enumerate() {
            let uses: BTreeSet<_> = projected
                .relationships
                .iter()
                .filter(|edge| edge.to == *id)
                .filter_map(|edge| match edge.kind {
                    RelationshipKind::DependsOn => {
                        Some(format!("'{}' depends on '{id}'", edge.from))
                    }
                    RelationshipKind::Implements => {
                        Some(format!("'{}' implements '{id}'", edge.from))
                    }
                    _ => None,
                })
                .collect();
            if !uses.is_empty() {
                return Err(ProposalIssue::new(
                    "component_in_use",
                    &format!("removed_components[{}]", index + 1),
                    format!(
                        "{}; remove each with removed_dependencies, without scope: declaration",
                        uses.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                ));
            }
        }
        Ok(())
    }
}

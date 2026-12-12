//! @locus component: locus.learning
//! @locus responsibility: Detect work policy weakened after registration and require each change to be accounted for.
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.graph
//! The policy a work unit was registered under, and what has been weakened since.

use super::placement::{latest_placement, without_current_dir};
use super::{WorkBaseline, WorkUnit, checkpoint::fingerprint};
use crate::analysis::{AnalysisReport, FindingRule};
use crate::config::{PolicyConstraint, PolicyRule, ProjectConfig, SkillBinding};
use crate::graph::ArchitecturalGraph;
use crate::procedural::finding;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The policy in force when a work unit was registered.
///
/// Constraints declared in the map are in the baseline graph instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkPolicy {
    /// Boundary rules.
    #[serde(default)]
    pub rules: Vec<PolicyRule>,
    /// Constraints from `locus.toml`.
    #[serde(default)]
    pub constraints: Vec<PolicyConstraint>,
    /// Required skill bindings.
    #[serde(default)]
    pub bindings: Vec<RequiredBinding>,
    /// Tracked paths.
    #[serde(default)]
    pub track: Vec<PathBuf>,
    /// Whether learning was enabled.
    #[serde(default)]
    pub learning: bool,
}

/// A skill binding that requires its skill for some activities on a component.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RequiredBinding {
    /// Bound component.
    pub component: String,
    /// Required skill.
    pub skill: String,
    /// Activities the skill is required for.
    pub applies_to: BTreeSet<String>,
}

impl RequiredBinding {
    /// The binding as a requirement, when it is required.
    pub fn of(binding: &SkillBinding) -> Option<Self> {
        binding.required.then(|| Self {
            component: binding.component.clone(),
            skill: binding.skill.clone(),
            applies_to: binding.applies_to.iter().cloned().collect(),
        })
    }

    /// Whether the binding requires its skill on one of `components` for `activity`.
    pub(super) fn requires(&self, components: &BTreeSet<&str>, activity: &str) -> bool {
        components.contains(self.component.as_str()) && self.applies_to.contains(activity)
    }
}

impl WorkPolicy {
    /// The policy that `config` puts in force.
    pub fn of(config: &ProjectConfig) -> Self {
        Self {
            rules: config.rules.clone(),
            constraints: config.constraints.clone(),
            bindings: required_bindings(config),
            track: config
                .learning
                .as_ref()
                .map(|learning| learning.track.clone())
                .unwrap_or_default(),
            learning: config.learning_enabled(),
        }
    }
}

fn required_bindings(config: &ProjectConfig) -> Vec<RequiredBinding> {
    config
        .skills
        .iter()
        .flat_map(|skills| &skills.bindings)
        .filter_map(RequiredBinding::of)
        .collect()
}

/// A weakening recorded in completion feedback, with why it was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyChange {
    /// Identifier of the weakening, as completion reports it.
    pub change: String,
    /// Why the policy was weakened.
    pub reason: String,
}

/// One way the policy is weaker than at registration.
struct Weakening {
    id: String,
    description: String,
}

/// Report each weakening since registration that `recorded` does not account for, and each
/// recorded change that is not one of them or gives no reason.
///
/// Returns the required skills that are no longer owed: a recorded binding weakening released
/// them and no current binding requires them of the unit.
///
/// # Errors
/// Returns an error when the baseline cannot be read.
pub(super) fn review(
    root: &Path,
    id: &str,
    unit: &WorkUnit,
    config: &ProjectConfig,
    actual: &ArchitecturalGraph,
    recorded: Option<&[PolicyChange]>,
    report: &mut AnalysisReport,
) -> Result<BTreeSet<String>> {
    let baseline = WorkBaseline::load(root, id)?;
    let recorded = recorded.unwrap_or_default();
    let Some(policy) = &baseline.policy else {
        // Saved by an older build, so there is nothing to compare.
        refuse_unchecked(report, id, unit, recorded);
        return Ok(BTreeSet::new());
    };
    // A removal that was declared and made takes the component's constraints with it.
    let removed: BTreeSet<String> = latest_placement(root, id)?
        .iter()
        .flat_map(|proposal| proposal.removed_components())
        .filter(|component| !actual.components.contains_key(*component))
        .cloned()
        .collect();
    let weakenings = weakenings(
        policy,
        &unit.obligations,
        &baseline.graph,
        config,
        actual,
        &removed,
    );
    for change in recorded {
        let message = if change.reason.trim().is_empty() {
            format!(
                "Policy change {} needs a reason in the feedback file",
                change.change
            )
        } else if !weakenings.iter().any(|weak| weak.id == change.change) {
            format!(
                "Policy change {} matches no policy weakened since work {id} was registered; \
                 remove it from the feedback file",
                change.change
            )
        } else {
            continue;
        };
        finding(
            report,
            FindingRule::UnresolvedFeedback,
            id,
            unit.component(),
            message,
        );
    }
    let accounted = |weak: &Weakening| {
        recorded
            .iter()
            .any(|change| change.change == weak.id && !change.reason.trim().is_empty())
    };
    let mut weakened = BTreeSet::new();
    for weak in &weakenings {
        if accounted(weak) {
            weakened.insert(weak.id.as_str());
            continue;
        }
        finding(
            report,
            FindingRule::PolicyChange,
            &weak.id,
            std::iter::empty(),
            format!(
                "{} since work {id} was registered; restore it, or record it in the feedback \
                 file as [[policy_changes]] with change = {} and a reason; a placement \
                 proposal cannot express policy changes",
                weak.description,
                toml::Value::String(weak.id.clone())
            ),
        );
    }
    Ok(released(
        unit,
        policy,
        &weakened,
        &required_bindings(config),
    ))
}

/// The required skills whose every imposing binding has a recorded weakening that removed
/// the unit's activity, and which no current binding requires of the unit.
///
/// A skill is imposed by the bindings its placements recorded and by the registered bindings
/// on the registered component. One with no known imposing binding is never released.
fn released(
    unit: &WorkUnit,
    registered: &WorkPolicy,
    weakened: &BTreeSet<&str>,
    current: &[RequiredBinding],
) -> BTreeSet<String> {
    let scope = unit.scope();
    let component: BTreeSet<&str> = unit.component().into_iter().collect();
    let imposed: Vec<&RequiredBinding> = unit
        .obligations
        .iter()
        .chain(
            registered
                .bindings
                .iter()
                .filter(|binding| binding.requires(&component, &unit.activity)),
        )
        .collect();
    unit.required
        .iter()
        .filter(|skill| {
            let mut sources = imposed
                .iter()
                .filter(|binding| binding.skill == **skill)
                .peekable();
            sources.peek().is_some()
                && sources.all(|source| {
                    let id = format!("skill_binding:{}:{}", source.component, source.skill);
                    // The identifier names the pair, so a recorded narrowing releases nothing
                    // while the pair still requires the skill for this activity.
                    weakened.contains(id.as_str())
                        && !current.iter().any(|binding| {
                            binding.component == source.component
                                && binding.skill == source.skill
                                && binding.applies_to.contains(&unit.activity)
                        })
                })
                && !current.iter().any(|binding| {
                    binding.skill == **skill && binding.requires(&scope, &unit.activity)
                })
        })
        .cloned()
        .collect()
}

/// Report every recorded change of a unit whose policy is not compared.
pub(super) fn refuse_unchecked(
    report: &mut AnalysisReport,
    id: &str,
    unit: &WorkUnit,
    recorded: &[PolicyChange],
) {
    for change in recorded {
        finding(
            report,
            FindingRule::UnresolvedFeedback,
            id,
            unit.component(),
            format!(
                "Policy change {} cannot be confirmed: work {id} compares no policy; remove it \
                 from the feedback file",
                change.change
            ),
        );
    }
}

/// Every way the current policy is weaker than the registered one.
///
/// `obligations` are bindings that made a skill required during the unit, compared like the
/// registered ones. Constraints on the `removed` components went with them.
fn weakenings(
    registered: &WorkPolicy,
    obligations: &BTreeSet<RequiredBinding>,
    graph: &ArchitecturalGraph,
    config: &ProjectConfig,
    actual: &ArchitecturalGraph,
    removed: &BTreeSet<String>,
) -> Vec<Weakening> {
    let mut found = Vec::new();
    for rule in &registered.rules {
        if !config.rules.iter().any(|now| at_least_as_strict(rule, now)) {
            let (id, description) = describe_rule(rule);
            found.push(Weakening {
                id,
                description: format!("Rule {description} was removed or loosened"),
            });
        }
    }

    let current = constraints(&config.constraints, actual);
    for key in constraints(&registered.constraints, graph) {
        let gone = key.1.as_ref().is_some_and(|id| removed.contains(id));
        if gone || current.contains(&key) {
            continue;
        }
        let (boundary, component, text) = key;
        let scope = match (&boundary, &component) {
            (None, None) => "project".to_string(),
            (Some(boundary), None) => format!("boundary={boundary}"),
            (None, Some(component)) => format!("component={component}"),
            (Some(boundary), Some(component)) => {
                format!("boundary={boundary},component={component}")
            }
        };
        let hash = fingerprint(text.as_bytes()).unwrap_or_default();
        found.push(Weakening {
            id: format!("constraint:{scope}:{}", &hash[..8.min(hash.len())]),
            description: format!("Constraint \"{text}\" on {scope} was removed or reworded"),
        });
    }

    let current = activities(required_bindings(config).iter());
    let names = |component: &str, skill: &str| {
        config
            .skills
            .iter()
            .flat_map(|skills| &skills.bindings)
            .any(|binding| binding.component == component && binding.skill == skill)
    };
    for ((component, skill), before) in activities(registered.bindings.iter().chain(obligations)) {
        let now = current
            .get(&(component.clone(), skill.clone()))
            .cloned()
            .unwrap_or_default();
        let lost: Vec<_> = before.difference(&now).map(String::as_str).collect();
        if lost.is_empty() {
            continue;
        }
        let change = if now.is_empty() && names(&component, &skill) {
            "is no longer required".to_string()
        } else if now.is_empty() {
            "was removed".to_string()
        } else {
            format!("no longer applies to {}", lost.join(", "))
        };
        found.push(Weakening {
            id: format!("skill_binding:{component}:{skill}"),
            description: format!("Required skill binding of {skill} to {component} {change}"),
        });
    }

    let track: Vec<_> = config
        .learning
        .iter()
        .flat_map(|learning| &learning.track)
        .map(|path| without_current_dir(path))
        .collect();
    let mut untracked = BTreeSet::new();
    for path in &registered.track {
        let path = without_current_dir(path);
        if !track.iter().any(|now| path.starts_with(now)) {
            untracked.insert(path);
        }
    }
    found.extend(untracked.into_iter().map(|path| Weakening {
        id: format!("track:{}", path.display()),
        description: format!("Tracked path {} was removed", path.display()),
    }));

    if registered.learning && !config.learning_enabled() {
        found.push(Weakening {
            id: "learning:disabled".into(),
            description: "Learning was disabled".into(),
        });
    }
    found
}

/// Whether `now` enforces at least what `before` did.
fn at_least_as_strict(before: &PolicyRule, now: &PolicyRule) -> bool {
    let set = |values: &[String]| values.iter().cloned().collect::<BTreeSet<_>>();
    match (before, now) {
        (
            PolicyRule::ForbidDependency {
                from_boundary,
                to_boundary,
                ..
            },
            PolicyRule::ForbidDependency {
                from_boundary: from,
                to_boundary: to,
                ..
            },
        ) => from_boundary == from && to_boundary == to,
        (
            PolicyRule::AllowOnlyDependencies {
                from_boundary,
                allowed_boundaries,
                ..
            },
            PolicyRule::AllowOnlyDependencies {
                from_boundary: from,
                allowed_boundaries: allowed,
                ..
            },
        ) => from_boundary == from && set(allowed).is_subset(&set(allowed_boundaries)),
        (
            PolicyRule::DependencyRatchet {
                from_boundary,
                to_boundary,
                baseline,
                ..
            },
            PolicyRule::DependencyRatchet {
                from_boundary: from,
                to_boundary: to,
                baseline: frozen,
                ..
            },
        ) => {
            from_boundary == from
                && to_boundary == to
                && frozen.iter().all(|pair| baseline.contains(pair))
        }
        _ => false,
    }
}

/// The identifier and a description of a rule.
fn describe_rule(rule: &PolicyRule) -> (String, String) {
    match rule {
        PolicyRule::ForbidDependency {
            from_boundary,
            to_boundary,
            ..
        } => (
            format!("rule:forbid_dependency:{from_boundary}->{to_boundary}"),
            format!("forbid_dependency from {from_boundary} to {to_boundary}"),
        ),
        PolicyRule::AllowOnlyDependencies {
            from_boundary,
            allowed_boundaries,
            ..
        } => (
            format!("rule:allow_only_dependencies:{from_boundary}"),
            format!(
                "allow_only_dependencies from {from_boundary} to {}",
                allowed_boundaries.join(", ")
            ),
        ),
        PolicyRule::DependencyRatchet {
            from_boundary,
            to_boundary,
            ..
        } => (
            format!("rule:dependency_ratchet:{from_boundary}->{to_boundary}"),
            format!("dependency_ratchet from {from_boundary} to {to_boundary}"),
        ),
    }
}

type ConstraintKey = (Option<String>, Option<String>, String);

/// Constraints from the settings and the map, by what they constrain and their text.
fn constraints(
    configured: &[PolicyConstraint],
    graph: &ArchitecturalGraph,
) -> BTreeSet<ConstraintKey> {
    let configured = configured.iter().map(|constraint| {
        (
            constraint.boundary.clone(),
            constraint.component.clone(),
            constraint.description.clone(),
        )
    });
    let declared = graph.components.values().flat_map(|node| {
        node.constraints
            .iter()
            .map(|constraint| (None, Some(node.id.clone()), constraint.value.clone()))
    });
    configured.chain(declared).collect()
}

/// The activities each component and skill pair is required for.
fn activities<'a>(
    bindings: impl Iterator<Item = &'a RequiredBinding>,
) -> BTreeMap<(String, String), BTreeSet<String>> {
    let mut merged = BTreeMap::<_, BTreeSet<String>>::new();
    for binding in bindings {
        merged
            .entry((binding.component.clone(), binding.skill.clone()))
            .or_default()
            .extend(binding.applies_to.iter().cloned());
    }
    merged
}

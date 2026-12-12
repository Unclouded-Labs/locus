//! @locus component: locus.learning
//! @locus boundary: analysis
//! @locus responsibility: Record work scope, skill context requests, and evidence-backed reconciliation outcomes.
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.graph
//! @locus depends: locus.procedural
//! @locus depends: locus.scanner
//! @locus depends: locus.workspace

use crate::analysis::{AnalysisReport, BoundSkill, FindingRule};
use crate::config::ProjectConfig;
use crate::graph::ArchitecturalGraph;
use crate::load_configured_skills;
use crate::procedural::{finding, project_artifact};
use crate::scanner::is_valid_identifier;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

mod checkpoint;
mod observation;
mod placement;
mod policy;
pub use checkpoint::{WorkspaceState, fingerprint};
pub use observation::{NewDependencies, new_dependencies, observed_dependencies};
pub use placement::{
    AcceptedPlacement, Amendment, BuiltArchitecture, ImplementationInputs, ObservedBaseline,
    PlaceRequest, PlacementState, PlacementStatus, WorkBaseline, latest_placement, place,
    placement_state, source_attribution,
};
pub use policy::{PolicyChange, RequiredBinding, WorkPolicy};

/// The component, activity, and initial skills for an explicitly registered work unit.
#[derive(Debug, Serialize, Deserialize)]
pub struct WorkUnit {
    /// Intent of the work, matching the proposal intent when applicable.
    pub intent: String,
    /// Component owning the work; empty when registration named none.
    pub component: String,
    /// Activity used for skill applicability.
    pub activity: String,
    /// An initial unit that can start before a graph exists.
    #[serde(default)]
    pub onboarding: bool,
    /// Whether this unit must record a responsibility placement.
    #[serde(default)]
    pub placement_required: bool,
    /// Owners and supporting components of the latest placement; empty before one.
    #[serde(default)]
    placed: BTreeSet<String>,
    #[serde(default)]
    generation: u64,
    before: BTreeMap<String, SkillState>,
    required: BTreeSet<String>,
    /// Required bindings that placements imposed, which completion holds to as registered ones.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    obligations: BTreeSet<RequiredBinding>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SkillState {
    revision: String,
    scope: BTreeSet<(String, String)>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    outcome: Outcome,
    conclusion: String,
    evidence: Vec<PathBuf>,
    skill: Option<String>,
    #[serde(default)]
    contradicts_skill: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    policy_changes: Vec<PolicyChange>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Create,
    Refine,
    Invalidate,
    Generalize,
    Retain,
}

#[derive(Serialize, Deserialize)]
struct Approval {
    feedback: Feedback,
    generation: u64,
    state: WorkspaceState,
    /// The placement was declared after implementation had started.
    #[serde(default)]
    reconciled: bool,
    /// The placement was amended after implementation had started.
    #[serde(default)]
    after_implementation: bool,
    /// Required skills no longer owed, because a recorded policy change retired their binding.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    released: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Completion {
    Tracked(Approval),
    Legacy(Feedback),
}

impl Completion {
    fn feedback(&self) -> &Feedback {
        match self {
            Self::Tracked(approval) => &approval.feedback,
            Self::Legacy(feedback) => feedback,
        }
    }

    fn released(&self) -> BTreeSet<String> {
        match self {
            Self::Tracked(approval) => approval.released.clone(),
            Self::Legacy(_) => BTreeSet::new(),
        }
    }
}

#[derive(Default)]
struct History {
    completed: BTreeMap<String, Completion>,
    open: BTreeSet<String>,
}

impl History {
    fn read(root: &Path) -> Result<Self> {
        let mut history = Self::default();
        let base = root.join(".locus/work");
        let entries = match fs::read_dir(&base) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(history),
            Err(error) => {
                return Err(error).with_context(|| format!("Cannot list {}", base.display()));
            }
        };
        let mut generations = BTreeSet::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let id = name.to_str().context("Work ID must be UTF-8")?;
            let done = work_dir(root, id)?.join("completion.json");
            if done.exists() {
                let completion = read_record(&done)?;
                if let Completion::Tracked(approval) = &completion {
                    ensure!(
                        generations.insert(approval.generation),
                        "Two work units claim checkpoint {}",
                        approval.generation
                    );
                }
                history.completed.insert(id.into(), completion);
            } else {
                history.open.insert(id.into());
            }
        }
        Ok(history)
    }

    fn latest(&self) -> Option<&Approval> {
        self.completed
            .values()
            .filter_map(|completion| match completion {
                Completion::Tracked(approval) => Some(approval),
                Completion::Legacy(_) => None,
            })
            .max_by_key(|approval| approval.generation)
    }

    fn next_generation(&self) -> u64 {
        self.latest().map_or(1, |approval| approval.generation + 1)
    }
}

impl WorkUnit {
    /// Register a new work unit and snapshot its available skills.
    ///
    /// Work after onboarding saves its `baseline` and requires a placement.
    /// Its scope is an optional component and an activity.
    ///
    /// # Errors
    /// Returns an error for invalid input, invalid skills, or inaccessible records.
    pub fn begin(
        root: &Path,
        id: &str,
        intent: String,
        scope: Option<(Option<String>, String)>,
        report: Option<&AnalysisReport>,
        current: Option<&WorkspaceState>,
        baseline: Option<&WorkBaseline>,
    ) -> Result<()> {
        let history = History::read(root)?;
        ensure!(
            history.open.is_empty(),
            "Close registered work before starting another unit: {}",
            history.open.iter().cloned().collect::<Vec<_>>().join(", ")
        );
        let onboarding = scope.is_none();
        let baseline = if onboarding {
            ensure!(
                history.latest().is_none(),
                "This project already has an accepted checkpoint"
            );
            None
        } else {
            let approved = history
                .latest()
                .context("Register the initial checkpoint with locus work --onboarding")?;
            let current = current.context("Normal work requires project inputs")?;
            if let Some(path) = approved.state.difference(current) {
                anyhow::bail!(
                    "unregistered_work: {path} changed since the last closeout; restore the accepted inputs before registering work"
                );
            }
            Some(baseline.context("Normal work requires a baseline")?)
        };
        let (component, activity) = scope.unwrap_or_else(|| (None, "onboarding".into()));
        let component = component.unwrap_or_default();
        let dir = work_dir(root, id)?;
        ensure!(
            !intent.trim().is_empty() && !activity.trim().is_empty(),
            "Work requires a nonempty intent and activity"
        );
        ensure!(
            report.is_none_or(|report| report.finding_counts.skill_findings.is_empty()),
            "Resolve skill findings before registering work"
        );
        let skills = report.map_or(&[][..], |report| report.skills.as_slice());
        let before = skill_states(root, skills)?;
        let required = skills
            .iter()
            .filter(|skill| {
                skill.binding.required
                    && skill.binding.component == component
                    && skill.binding.applies_to.contains(&activity)
            })
            .map(|skill| skill.binding.skill.clone())
            .collect();
        fs::create_dir_all(root.join(".locus/work"))?;
        fs::create_dir(&dir).with_context(|| format!("Cannot register work '{id}'"))?;
        let unit = Self {
            intent,
            component,
            activity,
            onboarding,
            placement_required: baseline.is_some(),
            placed: BTreeSet::new(),
            generation: history.next_generation(),
            before,
            required,
            obligations: BTreeSet::new(),
        };
        let saved = baseline
            .map_or(Ok(()), |baseline| {
                write_record(&dir.join("baseline.json"), baseline)
            })
            .and_then(|()| write_record(&dir.join("unit.json"), &unit));
        if let Err(error) = saved {
            fs::remove_dir_all(&dir).context("Cannot remove incomplete registration")?;
            return Err(error);
        }
        Ok(())
    }

    fn component(&self) -> Option<&str> {
        (!self.component.is_empty()).then_some(self.component.as_str())
    }

    /// The placed components, or the registered one before a placement.
    fn scope(&self) -> BTreeSet<&str> {
        if self.placed.is_empty() {
            self.component().into_iter().collect()
        } else {
            self.placed.iter().map(String::as_str).collect()
        }
    }

    /// Read the work scope used by context retrieval.
    ///
    /// # Errors
    /// Returns an error when the ID or saved record is invalid.
    pub fn read(root: &Path, id: &str) -> Result<Self> {
        read_record(&work_dir(root, id)?.join("unit.json"))
    }

    /// Add the applicable skills returned for this work unit to those already recorded.
    ///
    /// Required skills may arrive over several requests; closeout checks the accumulated set.
    /// A completed unit's records are left unchanged.
    ///
    /// # Errors
    /// Returns an error when the ID is invalid or the record cannot be read or written.
    pub fn record_context(&self, root: &Path, id: &str, skills: &[BoundSkill]) -> Result<()> {
        extend_receipt(
            root,
            id,
            "context.json",
            skills.iter().map(|skill| skill.binding.skill.clone()),
        )
    }
}

/// Require the settings under which a gated work unit can be registered.
///
/// # Errors
/// Returns an error when learning is turned off or there is no source contract.
pub fn require_gated_settings(config: &ProjectConfig) -> Result<()> {
    let opted_out = config
        .learning
        .as_ref()
        .is_some_and(|learning| !learning.enabled);
    // Such a project may skip the work commands, so it is told whichever refusal it gets.
    let also = if opted_out {
        "; learning is also disabled for this project"
    } else {
        ""
    };
    ensure!(
        config.contract.is_some(),
        "Gated work needs a source contract; add or restore [contract] in locus.toml. Before \
         the first checkpoint, register with --onboarding and add it during that unit{also}"
    );
    ensure!(!opted_out, "Learning is disabled for this project");
    Ok(())
}

/// Whether the project's work is checked.
///
/// Learning turns checking on. An open gated unit keeps it on whatever the settings now say.
///
/// # Errors
/// Returns an error when a work record cannot be read.
pub fn work_is_checked(root: &Path, config: &ProjectConfig) -> Result<bool> {
    if config.learning_enabled() {
        return Ok(true);
    }
    for id in History::read(root)?.open {
        if WorkUnit::read(root, &id)?.placement_required {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Load the skills that checked work is held to, and say whether the work is checked.
///
/// A workspace loads none while learning is off, so they are loaded here for a unit that stays
/// checked. Without them its obligations would lapse and every skill would look retired.
///
/// # Errors
/// Returns an error when a work record or a skill cannot be read.
pub fn load_work_skills(
    root: &Path,
    config_source: Option<&Path>,
    config: &ProjectConfig,
    graph: &ArchitecturalGraph,
    report: &mut AnalysisReport,
) -> Result<bool> {
    let checked = work_is_checked(root, config)?;
    if checked && !config.learning_enabled() {
        load_configured_skills(root, config_source, config, graph, report)?;
    }
    Ok(checked)
}

/// A checked project's accepted checkpoint while no work unit is open to carry a change.
pub struct ClosedCheckpoint {
    accepted: WorkspaceState,
    current: WorkspaceState,
}

impl ClosedCheckpoint {
    /// Read it, or `None` when work is unchecked, a unit is open or nothing was accepted yet.
    ///
    /// # Errors
    /// Returns an error when a work record or a checkpointed file cannot be read.
    pub fn read(root: &Path, config: &ProjectConfig) -> Result<Option<Self>> {
        if !config.learning_enabled() {
            return Ok(None);
        }
        let history = History::read(root)?;
        if !history.open.is_empty() {
            return Ok(None);
        }
        let latest = history
            .completed
            .into_values()
            .filter_map(|completion| match completion {
                Completion::Tracked(approval) => Some(approval),
                Completion::Legacy(_) => None,
            })
            .max_by_key(|approval| approval.generation);
        latest
            .map(|approval| {
                Ok(Self {
                    accepted: approval.state,
                    current: WorkspaceState::capture(root, config)?,
                })
            })
            .transpose()
    }

    /// Whether writing the project-relative `file` would change what the checkpoint covers.
    pub fn covers(&self, config: &ProjectConfig, file: &Path) -> bool {
        self.current.covers(config, file)
    }

    /// What already differs from the checkpoint, so that registration would be refused.
    pub fn unaccepted_change(&self) -> Option<String> {
        self.accepted.difference(&self.current)
    }
}

/// What a completion says about how its unit was placed, for people to read.
#[derive(Debug, Default)]
pub struct PlacementHistory {
    /// The completion on record carries a reconciled placement.
    pub reconciled: bool,
    /// Every placement revision after the first, closed or not.
    pub amendments: Vec<Amendment>,
    /// Policy weakened during the unit, as its completion recorded it.
    pub policy_changes: Vec<PolicyChange>,
}

/// Check the learning records for a project, or reconcile and close one work unit.
///
/// An open unit that changed an implementation input before any placement is reported.
/// Completion also compares what was built with the unit's placement.
///
/// Returns the placement history of `complete`, and an empty one without it.
///
/// # Errors
/// Returns an error if work records cannot be read or written.
pub fn check_work(
    root: &Path,
    report: &mut AnalysisReport,
    complete: Option<&str>,
    feedback: Option<&Path>,
    current: WorkspaceState,
    inputs: &ImplementationInputs,
    built: BuiltArchitecture,
) -> Result<PlacementHistory> {
    let root = root.canonicalize()?;
    let history = History::read(&root)?;
    if let Some(id) = complete {
        let dir = work_dir(&root, id)?;
        // Held until the completion is written, so no record changes underneath it.
        let _lock = lock_work(&root, id)?;
        let unit = WorkUnit::read(&root, id)?;
        let mut placed = PlacementHistory {
            reconciled: false,
            amendments: placement::amendments(&dir)?,
            policy_changes: Vec::new(),
        };
        let done = dir.join("completion.json");
        if let Some(completion) = history.completed.get(id) {
            check_context(
                report,
                built.actual,
                id,
                &unit,
                &dir,
                &completion.released(),
            )?;
            let saved = completion.feedback();
            if let Some(file) = feedback {
                match read_feedback(&root, file) {
                    Ok(value) if &value == saved => {}
                    Ok(_) => issue(
                        report,
                        FindingRule::UnresolvedFeedback,
                        id,
                        &unit,
                        "Work already has a different completion record".into(),
                    ),
                    Err(error) => issue(
                        report,
                        FindingRule::UnresolvedFeedback,
                        id,
                        &unit,
                        format!("{error:#}"),
                    ),
                }
            }
            check_evidence(&root, report, id, &unit, saved);
            report_unregistered(report, &history, &current);
            placed.reconciled = matches!(
                completion,
                Completion::Tracked(approval) if approval.reconciled
            );
            placed.policy_changes.clone_from(&saved.policy_changes);
            return Ok(placed);
        }
        let value = feedback.map(|file| read_feedback(&root, file));
        let recorded = match &value {
            Some(Ok(value)) => Some(value.policy_changes.as_slice()),
            _ => None,
        };
        // Reported first, so that they keep the completion from being written.
        let removed = placement::removed_contract(&root, id, &unit, built.config, report)?;
        let mut released = BTreeSet::new();
        if !removed {
            check_placed(&root, report, id, &unit, &history, inputs, &current)?;
            placement::review(&root, id, report, built, &current)?;
            if unit.placement_required {
                released = policy::review(
                    &root,
                    id,
                    &unit,
                    built.config,
                    built.actual,
                    recorded,
                    report,
                )?;
            } else {
                policy::refuse_unchecked(report, id, &unit, recorded.unwrap_or_default());
            }
        }
        // After the policy review, which may release a retired skill.
        let context = check_context(report, built.actual, id, &unit, &dir, &released)?;
        if let Some(value) = value {
            ensure!(
                history.open.len() == 1 && unit.generation == history.next_generation(),
                "Closeout must extend the last accepted checkpoint with one registered work unit"
            );
            match value {
                Ok(value) => {
                    check_evidence(&root, report, id, &unit, &value);
                    if let Some(names) = context {
                        let current = skill_states(&root, &report.skills)?;
                        check_outcome(report, id, &unit, &names, &current, &value);
                    }
                    if !report.has_any_findings() {
                        placed.reconciled = placement::reconciled(&dir)?;
                        placed.policy_changes.clone_from(&value.policy_changes);
                        write_record(
                            &done,
                            &Completion::Tracked(Approval {
                                feedback: value,
                                generation: unit.generation,
                                state: current,
                                reconciled: placed.reconciled,
                                after_implementation: placed
                                    .amendments
                                    .iter()
                                    .any(|amendment| amendment.after_implementation),
                                released,
                            }),
                        )?;
                        return Ok(placed);
                    }
                }
                Err(error) => issue(
                    report,
                    FindingRule::UnresolvedFeedback,
                    id,
                    &unit,
                    format!("{error:#}"),
                ),
            }
        } else {
            issue(
                report,
                FindingRule::MissingFeedback,
                id,
                &unit,
                "Supply an evidence-backed reconciliation with --feedback FILE".into(),
            );
        }
        return Ok(placed);
    }

    for id in history.open.iter().chain(history.completed.keys()) {
        let unit = WorkUnit::read(&root, id)?;
        let dir = work_dir(&root, id)?;
        let released = history
            .completed
            .get(id)
            .map(Completion::released)
            .unwrap_or_default();
        check_context(report, built.actual, id, &unit, &dir, &released)?;
        if let Some(completion) = history.completed.get(id) {
            check_evidence(&root, report, id, &unit, completion.feedback());
        } else {
            issue(
                report,
                FindingRule::MissingFeedback,
                id,
                &unit,
                "Work has no validated completion record".into(),
            );
            if !placement::removed_contract(&root, id, &unit, built.config, report)? {
                check_placed(&root, report, id, &unit, &history, inputs, &current)?;
            }
        }
    }
    if history.open.is_empty() {
        report_unregistered(report, &history, &current);
    }
    Ok(PlacementHistory::default())
}

fn check_placed(
    root: &Path,
    report: &mut AnalysisReport,
    id: &str,
    unit: &WorkUnit,
    history: &History,
    inputs: &ImplementationInputs,
    current: &WorkspaceState,
) -> Result<()> {
    if let Some(path) = placement::unplaced_change(root, id, unit, history, inputs, current)? {
        issue(
            report,
            FindingRule::UnplacedWork,
            id,
            unit,
            format!(
                "{path} changed before any placement; restore it and run locus work {id} \
                 --place <proposal.yaml>, or add --reconcile --reason to record it late"
            ),
        );
    }
    Ok(())
}

fn report_unregistered(report: &mut AnalysisReport, history: &History, current: &WorkspaceState) {
    let message = match history.latest() {
        Some(approval) => approval
            .state
            .difference(current)
            .map(|path| format!("{path} changed outside a registered work unit")),
        None => Some(
            "No accepted project checkpoint. Register and close locus work --onboarding".into(),
        ),
    };
    if let Some(message) = message {
        finding(
            report,
            FindingRule::UnregisteredWork,
            "project",
            None,
            message,
        );
    }
}

/// Require a valid recorded closeout for the proposal's authored intent.
///
/// # Errors
/// Returns an error for a wrong work identity or an absent or invalid completion.
pub fn require_completion(
    root: &Path,
    id: &str,
    intent: &str,
    current: &WorkspaceState,
) -> Result<()> {
    let unit = WorkUnit::read(root, id)?;
    ensure!(
        unit.intent == intent,
        "Work intent must match the proposal's intent"
    );
    let dir = work_dir(root, id)?;
    let completion: Completion = read_record(&dir.join("completion.json")).with_context(|| {
        format!("Close work '{id}' with locus check --complete {id} --feedback FILE")
    })?;
    ensure!(
        matches!(completion, Completion::Tracked(_)),
        "Work '{id}' predates checkpoint enforcement"
    );
    let history = History::read(root)?;
    let latest = history.latest().context("No accepted project checkpoint")?;
    ensure!(
        latest.state.difference(current).is_none(),
        "Current project inputs have no accepted checkpoint"
    );
    let context: BTreeSet<String> = read_record(&dir.join("context.json"))?;
    let released = completion.released();
    ensure!(
        unit.required
            .difference(&released)
            .all(|skill| context.contains(skill)),
        "Recorded skill context is incomplete"
    );
    validate_evidence(&root.canonicalize()?, completion.feedback())
}

/// Report a unit whose context request is absent or lacks a required skill not `released`.
fn check_context(
    report: &mut AnalysisReport,
    actual: &ArchitecturalGraph,
    id: &str,
    unit: &WorkUnit,
    dir: &Path,
    released: &BTreeSet<String>,
) -> Result<Option<BTreeSet<String>>> {
    let received = read_names(&dir.join("context.json"))?;
    let required: BTreeSet<&str> = unit
        .required
        .difference(released)
        .map(String::as_str)
        .collect();
    if let Some(names) = &received
        && required.iter().all(|skill| names.contains(*skill))
    {
        return Ok(received);
    }
    let received = received.unwrap_or_default();
    let mut commands: Vec<_> = context_targets(unit, actual, &required, &report.skills, &received)
        .into_iter()
        .map(|component| format!("locus context {component} --work {id}"))
        .collect();
    if commands.is_empty() {
        commands.push(format!("locus context <COMPONENT> --work {id}"));
    }
    issue(
        report,
        FindingRule::MissingSkillContext,
        id,
        unit,
        format!(
            "Request {} context with {}",
            unit.activity,
            commands.join(" and ")
        ),
    );
    Ok(None)
}

/// The components that return the required skills still missing, or those of the unit's
/// components that still exist.
///
/// A missing skill is requested from the unit's components where it is bound to one, and from
/// any component it is bound to otherwise, since an earlier placement may have required it.
fn context_targets<'a>(
    unit: &'a WorkUnit,
    actual: &ArchitecturalGraph,
    required: &BTreeSet<&str>,
    skills: &'a [BoundSkill],
    received: &BTreeSet<String>,
) -> BTreeSet<&'a str> {
    let mut scope = unit.scope();
    scope.retain(|component| actual.components.contains_key(*component));
    let mut targets = BTreeSet::new();
    for name in required.iter().filter(|name| !received.contains(**name)) {
        let bound: BTreeSet<&str> = skills
            .iter()
            .filter(|skill| {
                skill.binding.skill == *name && skill.binding.applies_to.contains(&unit.activity)
            })
            .map(|skill| skill.binding.component.as_str())
            .collect();
        let near: BTreeSet<&str> = bound.intersection(&scope).copied().collect();
        targets.extend(if near.is_empty() { bound } else { near });
    }
    if targets.is_empty() { scope } else { targets }
}

fn read_feedback(root: &Path, file: &Path) -> Result<Feedback> {
    let path = project_artifact(root, file).with_context(|| {
        format!(
            "Feedback must be a nonempty project file: {}",
            file.display()
        )
    })?;
    let value: Feedback =
        toml::from_str(&fs::read_to_string(&path)?).context("Invalid feedback TOML")?;
    ensure!(
        !value
            .evidence
            .iter()
            .any(|evidence| project_artifact(root, evidence).as_ref() == Some(&path)),
        "Feedback must cite separate evidence"
    );
    Ok(value)
}

fn validate_evidence(root: &Path, feedback: &Feedback) -> Result<()> {
    ensure!(
        !feedback.conclusion.trim().is_empty(),
        "Record an explicit reconciliation conclusion"
    );
    ensure!(
        !feedback.evidence.is_empty(),
        "Reconciliation requires at least one evidence artifact"
    );
    for file in &feedback.evidence {
        ensure!(
            project_artifact(root, file).is_some(),
            "Unavailable feedback evidence: {}",
            file.display()
        );
    }
    Ok(())
}

fn check_evidence(
    root: &Path,
    report: &mut AnalysisReport,
    id: &str,
    unit: &WorkUnit,
    feedback: &Feedback,
) {
    if let Err(error) = validate_evidence(root, feedback) {
        issue(
            report,
            FindingRule::UnresolvedFeedback,
            id,
            unit,
            error.to_string(),
        );
    }
}

fn check_outcome(
    report: &mut AnalysisReport,
    id: &str,
    unit: &WorkUnit,
    context: &BTreeSet<String>,
    current: &BTreeMap<String, SkillState>,
    feedback: &Feedback,
) {
    let skill = feedback.skill.as_deref();
    let old = skill.and_then(|name| unit.before.get(name));
    let new = skill.and_then(|name| current.get(name));
    let incorporated = match feedback.outcome {
        Outcome::Create => {
            old.is_none()
                && new.is_some_and(|state| {
                    unit.onboarding
                        || state.scope.iter().any(|(component, activity)| {
                            *activity == unit.activity
                                && (*component == unit.component || unit.placed.contains(component))
                        })
                })
        }
        Outcome::Refine => old
            .zip(new)
            .is_some_and(|(old, new)| old.revision != new.revision),
        Outcome::Invalidate => old.is_some() && new.is_none(),
        Outcome::Generalize => old.zip(new).is_some_and(|(old, new)| {
            old.scope.is_subset(&new.scope) && old.scope.len() < new.scope.len()
        }),
        Outcome::Retain => skill.is_none_or(|name| context.contains(name)),
    };
    if feedback.contradicts_skill
        && !(old.is_some()
            && incorporated
            && matches!(feedback.outcome, Outcome::Refine | Outcome::Invalidate))
    {
        issue(
            report,
            FindingRule::ContradictedSkill,
            id,
            unit,
            "Contradicting evidence requires refining or retiring the named existing skill".into(),
        );
    } else if !incorporated {
        issue(
            report,
            FindingRule::UnresolvedFeedback,
            id,
            unit,
            format!(
                "Outcome {:?} has no matching skill change or context record",
                feedback.outcome
            ),
        );
    }
}

fn skill_states(root: &Path, skills: &[BoundSkill]) -> Result<BTreeMap<String, SkillState>> {
    let mut states = BTreeMap::<String, SkillState>::new();
    for skill in skills {
        let state = states.entry(skill.binding.skill.clone()).or_default();
        if state.revision.is_empty() {
            state.revision = checkpoint::fingerprint(fs::File::open(root.join(&skill.file))?)?;
        }
        for name in &skill.binding.applies_to {
            state
                .scope
                .insert((skill.binding.component.clone(), name.clone()));
        }
    }
    Ok(states)
}

fn work_dir(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(is_valid_identifier(id), "Invalid work ID '{id}'");
    Ok(root.join(".locus/work").join(id))
}

fn read_record<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes =
        fs::read(path).with_context(|| format!("Cannot read work record {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("Invalid work record {}", path.display()))
}

fn write_record(path: &Path, value: &impl Serialize) -> Result<()> {
    let body = serde_json::to_vec_pretty(value)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("Cannot create work record {}", path.display()))?;
    if let Err(error) = file.write_all(&body).and_then(|()| file.sync_all()) {
        fs::remove_file(path)
            .with_context(|| format!("Cannot remove incomplete work record {}", path.display()))?;
        return Err(error).with_context(|| format!("Cannot write work record {}", path.display()));
    }
    Ok(())
}

/// Take the exclusive lock over one work unit's changing records.
///
/// Dropping the returned file releases it. The lock is not reentrant: taking it again while
/// holding it blocks.
fn lock_work(root: &Path, id: &str) -> Result<fs::File> {
    ensure!(is_valid_identifier(id), "Invalid work ID '{id}'");
    let locks = root.join(".locus/locks");
    let path = locks.join(format!("{id}.lock"));
    let lock = || -> std::io::Result<fs::File> {
        fs::create_dir_all(&locks)?;
        let ignore = locks.join(".gitignore");
        if !ignore.try_exists()? {
            fs::write(ignore, "*\n")?;
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        file.lock()?;
        Ok(file)
    };
    lock().with_context(|| format!("Cannot lock work records with {}", path.display()))
}

/// A saved set of names, or `None` before the first write.
fn read_names(path: &Path) -> Result<Option<BTreeSet<String>>> {
    let written = path
        .try_exists()
        .with_context(|| format!("Cannot inspect work record {}", path.display()))?;
    written.then(|| read_record(path)).transpose()
}

/// Union names into one of an open work unit's receipts; a closed unit's records stay as they are.
fn extend_receipt(
    root: &Path,
    id: &str,
    file: &str,
    names: impl IntoIterator<Item = String>,
) -> Result<()> {
    let dir = work_dir(root, id)?;
    let _lock = lock_work(root, id)?;
    if dir.join("completion.json").try_exists()? {
        return Ok(());
    }
    let path = dir.join(file);
    let saved = read_names(&path)?;
    let mut union = saved.clone().unwrap_or_default();
    union.extend(names);
    if saved.as_ref() == Some(&union) {
        return Ok(());
    }
    replace_record(&path, &union)
}

/// Replace a record that changes over the life of a work unit, never leaving it half written.
///
/// The caller holds the unit's lock, so one temporary name serves and a leftover is overwritten.
fn replace_record(path: &Path, value: &impl Serialize) -> Result<()> {
    replace_file(path, &serde_json::to_vec_pretty(value)?)
}

/// [`replace_record`] for a body that is already serialized.
fn replace_file(path: &Path, body: &[u8]) -> Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(body)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path))
        .with_context(|| format!("Cannot replace work record {}", path.display()))
}

fn issue(
    report: &mut AnalysisReport,
    rule: FindingRule,
    id: &str,
    unit: &WorkUnit,
    message: String,
) {
    finding(report, rule, id, unit.component(), message);
}

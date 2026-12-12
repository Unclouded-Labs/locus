//! @locus component: locus.learning
//! @locus responsibility: Store work baselines, inspection evidence, and placement revisions.
//! @locus responsibility: Gate implementation on an accepted placement and have completion review it.
//! @locus depends: locus.config
//! @locus depends: locus.graph
//! @locus depends: locus.proposal
//! @locus depends: locus.scanner
//! The baseline, inspection evidence and placement revisions of a work unit.

use super::{
    History, NewDependencies, RequiredBinding, WorkPolicy, WorkUnit, WorkspaceState,
    extend_receipt, lock_work, read_names, read_record, replace_file, replace_record, work_dir,
};
use crate::analysis::{AnalysisReport, Finding, FindingRule, Severity};
use crate::config::{ContractConfig, ProjectConfig, ScanConfig};
use crate::graph::ArchitecturalGraph;
use crate::procedural::finding;
use crate::proposal::{
    AttributionGap, Proposal, ProposalIssue, SourceChange, compare, evaluate, review_placement,
};
use crate::scanner::{ScanOutput, collect_source_files};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

const INSPECTED: &str = "inspected.json";
const BASELINE: &str = "baseline.json";
const REVISIONS: &str = "placement";

/// The architecture as it stood when a work unit was registered.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkBaseline {
    /// Declared architectural map.
    #[serde(default = "empty_graph")]
    pub graph: ArchitecturalGraph,
    /// Every in-scope source file with the components it attributes itself to.
    #[serde(default)]
    pub attribution: BTreeMap<String, BTreeSet<String>>,
    /// Observed dependencies, when they were captured.
    #[serde(default)]
    pub observed: Option<ObservedBaseline>,
    /// The source contract in force, so that narrowing it later hides no file.
    #[serde(default)]
    pub contract: Option<ContractConfig>,
    /// The scan settings, which are the source scope without a contract.
    ///
    /// Absent from a baseline saved before it was recorded, so without a contract either, the
    /// scope is unknown.
    #[serde(default)]
    pub scan: Option<ScanConfig>,
    /// The policy in force, which completion holds the unit to.
    ///
    /// Absent from a baseline saved before it was recorded, which compares no policy.
    #[serde(default)]
    pub policy: Option<WorkPolicy>,
}

/// Dependencies observed in source, with the scope and settings that produced them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedBaseline {
    /// Crate root that was observed.
    #[serde(default)]
    pub entry: String,
    /// Settings that affect what the observation can see.
    #[serde(default)]
    pub settings: String,
    /// Reviewed ambiguous items, which completion keeps applying so that adding one hides
    /// nothing.
    ///
    /// Absent from a baseline saved before it was recorded; [`Self::settings`] holds them too.
    #[serde(default)]
    pub ambiguous_items: Option<BTreeMap<String, String>>,
    /// Module files of the crate that exist and that the source scope left out.
    #[serde(default)]
    pub skipped: BTreeSet<String>,
    /// Observed dependencies as subject and target components.
    #[serde(default)]
    pub edges: BTreeSet<(String, String)>,
}

impl WorkBaseline {
    /// Load the baseline saved when a work unit was registered.
    ///
    /// # Errors
    /// Returns an error when the record is missing, invalid or attributes no source file.
    pub fn load(root: &Path, id: &str) -> Result<Self> {
        let path = work_dir(root, id)?.join(BASELINE);
        let mut baseline: Self = read_record(&path)?;
        ensure!(
            !baseline.attribution.is_empty(),
            "Work baseline {} has no source attribution",
            path.display()
        );
        baseline.graph = baseline.graph.rebuild_snapshot();
        Ok(baseline)
    }
}

fn empty_graph() -> ArchitecturalGraph {
    ArchitecturalGraph::build(&[])
}

/// List every in-scope source file with the components attributed to it, possibly none.
///
/// The scope is the contract's selected sources, or the scanned files without a contract.
///
/// # Errors
/// Returns an error when the source files cannot be listed.
pub fn source_attribution(
    root: &Path,
    config: &ProjectConfig,
    scan: &ScanOutput,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    // A scan lists its files only under a contract.
    let files = if config.contract.is_some() {
        scan.source_files.clone()
    } else {
        collect_source_files(root, config)?
            .files
            .into_iter()
            .map(|(file, _)| file)
            .collect()
    };
    let mut attribution: BTreeMap<_, _> = files
        .into_iter()
        .map(|file| (file, BTreeSet::new()))
        .collect();
    for block in &scan.blocks {
        if let Some(components) = attribution.get_mut(&block.file) {
            components.insert(block.component_id.clone());
        }
    }
    Ok(attribution)
}

impl WorkUnit {
    /// Add components whose responsibilities and owned concepts were supplied to this work unit.
    ///
    /// A completed unit's records are left unchanged.
    ///
    /// # Errors
    /// Returns an error when the ID is invalid or the record cannot be read or written.
    pub fn record_inspection(root: &Path, id: &str, components: &[String]) -> Result<()> {
        extend_receipt(root, id, INSPECTED, components.iter().cloned())
    }

    /// Read the components inspected for this work unit; empty before the first inspection.
    ///
    /// # Errors
    /// Returns an error when the ID or saved record is invalid.
    pub fn inspected(root: &Path, id: &str) -> Result<BTreeSet<String>> {
        Ok(read_names(&work_dir(root, id)?.join(INSPECTED))?.unwrap_or_default())
    }
}

/// The project inputs that count as implementation, as project-relative paths.
///
/// Skills, `results/`, `evidence/` and other project files may change before a placement.
#[derive(Debug, Clone, Default)]
pub struct ImplementationInputs {
    /// Source files.
    pub sources: BTreeSet<String>,
    /// Authored architecture contract.
    pub map: Option<String>,
    /// Additional tracked files and directories.
    pub track: Vec<PathBuf>,
}

impl ImplementationInputs {
    /// Collect the implementation inputs of the project as it stands.
    ///
    /// # Errors
    /// Returns an error when the source files cannot be listed.
    pub fn collect(root: &Path, config: &ProjectConfig, scan: &ScanOutput) -> Result<Self> {
        Ok(Self {
            sources: source_attribution(root, config, scan)?
                .into_keys()
                .collect(),
            map: config
                .contract
                .as_ref()
                .map(|contract| contract.map.clone()),
            track: config
                .learning
                .as_ref()
                .map(|learning| learning.track.clone())
                .unwrap_or_default(),
        })
    }

    /// Whether a change to the project-relative `path` needs a placement.
    pub fn contains(&self, path: &Path) -> bool {
        path.to_str()
            .is_some_and(|path| self.sources.contains(path))
            || self
                .map
                .iter()
                .map(Path::new)
                .chain(self.track.iter().map(PathBuf::as_path))
                .any(|input| path.starts_with(without_current_dir(input)))
    }
}

/// The path without its `.` components, as project-relative source paths are written.
pub(super) fn without_current_dir(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| *part != Component::CurDir)
        .collect()
}

/// The architecture as built, which completion compares with the placement.
#[derive(Debug, Clone, Copy)]
pub struct BuiltArchitecture<'a> {
    /// Effective project settings.
    pub config: &'a ProjectConfig,
    /// Current declared map.
    pub actual: &'a ArchitecturalGraph,
    /// Every in-scope source file with the components it attributes itself to now.
    pub attribution: &'a BTreeMap<String, BTreeSet<String>>,
    /// Dependencies observed now and not at the baseline.
    pub observed: &'a NewDependencies,
}

/// Report an open gated unit whose source contract has been removed.
///
/// Nothing is then comparable with its baseline, so no other placement check applies.
///
/// # Errors
/// Returns an error when the baseline cannot be read.
pub(super) fn removed_contract(
    root: &Path,
    id: &str,
    unit: &WorkUnit,
    config: &ProjectConfig,
    report: &mut AnalysisReport,
) -> Result<bool> {
    let removed = unit.placement_required
        && config.contract.is_none()
        && WorkBaseline::load(root, id)?.contract.is_some();
    if removed {
        finding(
            report,
            FindingRule::ContractRequired,
            id,
            unit.component(),
            format!(
                "work {id} was registered under a source contract and locus.toml has none; \
                 restore [contract] in locus.toml"
            ),
        );
    }
    Ok(removed)
}

/// Report where the finished work contradicts the unit's latest placement.
///
/// Does nothing before a placement, or for a completed unit: completion records one point in
/// time. The caller holds the unit's lock.
///
/// # Errors
/// Returns an error when a work record cannot be read.
pub fn review(
    root: &Path,
    id: &str,
    report: &mut AnalysisReport,
    built: BuiltArchitecture,
    current: &WorkspaceState,
) -> Result<()> {
    let dir = work_dir(root, id)?;
    if dir.join("completion.json").try_exists()? {
        return Ok(());
    }
    let Some(proposal) = latest_placement(root, id)? else {
        return Ok(());
    };
    let baseline = WorkBaseline::load(root, id)?;
    let projected = proposal.project(&baseline.graph, &dir.join(REVISIONS))?;
    let comparison = compare(&baseline.graph, &projected, built.actual);
    let history = History::read(root)?;
    let accepted = &history
        .latest()
        .context("No accepted project checkpoint")?
        .state;
    let files: BTreeSet<_> = baseline
        .attribution
        .keys()
        .chain(built.attribution.keys())
        .collect();
    let mut changes: Vec<_> = files
        .into_iter()
        .filter(|file| accepted.changed(current, Path::new(file)))
        .map(|file| source_change(root, file, &baseline, built))
        .collect::<Result<_>>()?;
    let mut hidden = hidden_files(root, &baseline, built)?;
    if !proposal.source_exclusions().is_empty() {
        let mut realized = BTreeSet::new();
        for (file, reason) in proposal.source_exclusions() {
            let excluded = report.source_coverage.as_ref().is_some_and(|coverage| {
                coverage.excluded_files.iter().any(|entry| {
                    entry.file == *file && entry.pattern == *file && entry.reason == *reason
                })
            });
            if excluded && hidden.iter().any(|change| change.file == *file) {
                realized.insert(file);
            } else {
                finding(
                    report,
                    FindingRule::UnrealizedPlacement,
                    file,
                    std::iter::empty(),
                    format!(
                        "{file} must exist, match the registered source scope, and have a matching \
                         exact [contract.exclusions] entry and reason; apply the exclusion or \
                         amend the placement"
                    ),
                );
            }
        }
        hidden.retain(|change| !realized.contains(&change.file));
    }
    changes.extend(hidden);
    for message in &built.observed.unverified {
        finding(
            report,
            FindingRule::UnverifiedDependencies,
            id,
            std::iter::empty(),
            message.clone(),
        );
    }
    for violation in review_placement(
        &proposal,
        &comparison,
        &changes,
        &built.observed.edges,
        &built.observed.revealed,
    ) {
        let mut message = violation.message;
        if violation.amendable {
            message = format!(
                "{message}, or amend the placement with locus work {id} \
                 --place <proposal.yaml> --reason \"...\""
            );
        }
        finding(
            report,
            violation.rule,
            &violation.subject,
            violation.components.iter().map(String::as_str),
            message,
        );
    }
    Ok(())
}

/// Who a changed file involves, and what its attribution lacks.
fn source_change(
    root: &Path,
    file: &str,
    baseline: &WorkBaseline,
    built: BuiltArchitecture,
) -> Result<SourceChange> {
    let before = baseline.attribution.get(file);
    let now = built.attribution.get(file);
    let lacking = before.is_some_and(BTreeSet::is_empty);
    let gap = match now {
        // It is still there, so the current source scope leaves it out.
        None if (lacking || before.is_none()) && root.join(file).try_exists()? => {
            Some(AttributionGap::OutOfScope)
        }
        _ if lacking => Some(AttributionGap::AtRegistration),
        Some(now) if now.is_empty() => Some(AttributionGap::Now),
        _ => None,
    };
    Ok(SourceChange {
        file: file.to_string(),
        components: [before, now]
            .into_iter()
            .flatten()
            .flatten()
            .cloned()
            .collect(),
        gap,
    })
}

/// New files that the source scope at registration covers and the current one does not.
///
/// They are in the current checkpoint and attribution under no name, so they are found by
/// applying the earlier scope to the tree as it stands.
fn hidden_files(
    root: &Path,
    baseline: &WorkBaseline,
    built: BuiltArchitecture,
) -> Result<Vec<SourceChange>> {
    if baseline.contract.is_none() && baseline.scan.is_none() {
        return Ok(Vec::new());
    }
    let mut original = built.config.clone();
    original.contract.clone_from(&baseline.contract);
    if let Some(scan) = &baseline.scan {
        original.scan.clone_from(scan);
    }
    // A contract adopted during the work does not list its own map as a source.
    let map = built
        .config
        .contract
        .as_ref()
        .map(|contract| without_current_dir(Path::new(&contract.map)));
    collect_source_files(root, &original)?
        .files
        .into_iter()
        .map(|(file, _)| file)
        .filter(|file| {
            let path = Path::new(file);
            // Work records and Git metadata are never implementation.
            !path.starts_with(".locus")
                && !path.starts_with(".git")
                && map.as_deref() != Some(path)
                && !baseline.attribution.contains_key(file)
                && !built.attribution.contains_key(file)
        })
        .map(|file| source_change(root, &file, baseline, built))
        .collect()
}

/// Where a work unit stands with respect to its placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementState {
    /// The unit takes no placement.
    NotRequired,
    /// No placement has been accepted.
    Unplaced,
    /// Every revision was accepted before implementation or amends one that was.
    Placed,
    /// A revision was declared late, which stays with the unit.
    Reconciled,
    /// The unit is complete, so it passes no gate.
    Closed,
}

impl PlacementState {
    /// The serialized name of the state.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRequired => "not_required",
            Self::Unplaced => "unplaced",
            Self::Placed => "placed",
            Self::Reconciled => "reconciled",
            Self::Closed => "closed",
        }
    }
}

/// A placement proposal offered for a work unit.
#[derive(Debug, Clone, Copy)]
pub struct PlaceRequest<'a> {
    /// Proposal YAML file.
    pub proposal: &'a Path,
    /// Why the placement is late or amended.
    pub reason: Option<&'a str>,
    /// Accept a placement although implementation has started, and mark the unit for it.
    pub reconcile: bool,
    /// The declared map as it stands.
    pub current: &'a ArchitecturalGraph,
}

#[derive(Serialize, Deserialize)]
struct Revision {
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    reconciled: bool,
    /// This amendment was made while implementation inputs differed from the checkpoint.
    #[serde(default)]
    after_implementation: bool,
}

/// A placement revision after the first.
#[derive(Debug, Clone)]
pub struct Amendment {
    /// Number of the revision.
    pub revision: u32,
    /// Why the placement was amended.
    pub reason: String,
    /// Implementation inputs differed from the checkpoint when it was made.
    pub after_implementation: bool,
}

/// A placement recorded as a unit's next revision.
#[derive(Debug, Clone)]
pub struct AcceptedPlacement {
    /// Number of the revision.
    pub revision: u32,
    /// Warnings in the projected architecture, which closeout would report if they are built.
    pub warnings: Vec<String>,
}

/// Validate a placement and record it as the unit's next revision.
///
/// The unit keeps its required skills and gains those that registered or current required
/// bindings put on the placed owners and supporting components, so `analysis` must hold the
/// skills [`super::load_work_skills`] loads.
/// Nothing is written when the placement is refused.
///
/// # Errors
/// Returns a [`ProposalIssue`] when the placement is refused, and another error when the
/// proposal or a work record cannot be read or written.
pub fn place(
    root: &Path,
    id: &str,
    request: PlaceRequest,
    config: &ProjectConfig,
    current: &WorkspaceState,
    inputs: &ImplementationInputs,
    analysis: &AnalysisReport,
) -> Result<AcceptedPlacement> {
    let dir = work_dir(root, id)?;
    // Held until the revision is written, so closeout and other placements wait.
    let _lock = lock_work(root, id)?;
    let mut unit = WorkUnit::read(root, id)?;
    if !unit.placement_required {
        return Err(refusal(
            "placement_not_required",
            "work",
            format!("work '{id}' takes no placement"),
        ));
    }
    if dir.join("completion.json").try_exists()? {
        return Err(refusal(
            "work_closed",
            "work",
            format!("work '{id}' is already complete"),
        ));
    }
    if config.contract.is_none() {
        return Err(refusal(
            "contract_required",
            "work",
            "gated work needs a source contract; restore [contract] in locus.toml",
        ));
    }
    // An invalid binding is left out of the skills, so its requirement would be lost.
    ensure!(
        analysis.finding_counts.skill_findings.is_empty(),
        "Resolve skill findings before placing work"
    );
    let revision = latest_revision(&dir)? + 1;
    if revision > 1 && request.reconcile {
        return Err(refusal(
            "amendment_not_reconciled",
            "reconcile",
            format!("work '{id}' is already placed; an amendment needs only --reason"),
        ));
    }
    let source = fs::read_to_string(request.proposal)
        .with_context(|| format!("cannot read proposal {}", request.proposal.display()))?;
    let proposal = Proposal::parse(&source, request.proposal)?;
    let baseline = WorkBaseline::load(root, id)?;
    let warnings = validate(root, id, &unit, &proposal, &baseline, config, &request)?;

    // A reconciliation is declared late, so there is nothing to ask. An amendment may follow
    // implementation, which it records.
    let started = if request.reconcile {
        None
    } else {
        implementation_change(&History::read(root)?, &baseline, inputs, current)?
    };
    if revision == 1
        && let Some(path) = &started
    {
        return Err(refusal(
            "implementation_started",
            "work",
            format!(
                "{path} changed before any placement; restore it, or record the late \
                 placement with --reconcile --reason"
            ),
        ));
    }
    let reason = request
        .reason
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    if reason.is_none() && (revision > 1 || request.reconcile) {
        return Err(refusal(
            "reason_required",
            "reason",
            "say why with --reason; a reconciliation and every amendment need one",
        ));
    }

    let participants = proposal.participants();
    unit.placed = participants.owners;
    unit.placed.extend(participants.supporting);
    unit.placed.extend(participants.removed);
    // Obligations only accumulate: a binding removed since registration still counts, and so
    // does every skill an earlier placement required.
    let placed = unit.placed.iter().map(String::as_str).collect();
    let imposed: Vec<RequiredBinding> = baseline
        .policy
        .iter()
        .flat_map(|policy| policy.bindings.iter().cloned())
        .chain(
            analysis
                .skills
                .iter()
                .filter_map(|skill| RequiredBinding::of(&skill.binding)),
        )
        .filter(|binding| binding.requires(&placed, &unit.activity))
        .collect();
    unit.required
        .extend(imposed.iter().map(|binding| binding.skill.clone()));
    unit.obligations.extend(imposed);
    let revisions = dir.join(REVISIONS);
    fs::create_dir_all(&revisions)
        .with_context(|| format!("Cannot create {}", revisions.display()))?;
    replace_file(
        &revisions.join(format!("{revision}.yaml")),
        source.as_bytes(),
    )?;
    replace_record(&dir.join("unit.json"), &unit)?;
    // Written last: the revision exists once this record does.
    replace_record(
        &revisions.join(format!("{revision}.json")),
        &Revision {
            reason: reason.map(str::to_string),
            reconciled: request.reconcile,
            after_implementation: started.is_some(),
        },
    )?;
    Ok(AcceptedPlacement { revision, warnings })
}

/// The first implementation input that differs from the accepted checkpoint.
///
/// The baseline's source files are inputs too, so a deleted one is a change.
fn implementation_change(
    history: &History,
    baseline: &WorkBaseline,
    inputs: &ImplementationInputs,
    current: &WorkspaceState,
) -> Result<Option<String>> {
    let mut inputs = inputs.clone();
    inputs.sources.extend(baseline.attribution.keys().cloned());
    let accepted = history.latest().context("No accepted project checkpoint")?;
    Ok(accepted
        .state
        .implementation_difference(current, |path| inputs.contains(path)))
}

/// The implementation input an open unit changed while owing its first placement.
pub(super) fn unplaced_change(
    root: &Path,
    id: &str,
    unit: &WorkUnit,
    history: &History,
    inputs: &ImplementationInputs,
    current: &WorkspaceState,
) -> Result<Option<String>> {
    if !unit.placement_required || latest_revision(&work_dir(root, id)?)? > 0 {
        return Ok(None);
    }
    implementation_change(history, &WorkBaseline::load(root, id)?, inputs, current)
}

/// The checks a proposal must pass against the unit and its baseline.
///
/// Returns the projected warnings, which do not refuse it.
fn validate(
    root: &Path,
    id: &str,
    unit: &WorkUnit,
    proposal: &Proposal,
    baseline: &WorkBaseline,
    config: &ProjectConfig,
    request: &PlaceRequest,
) -> Result<Vec<String>> {
    for (file, reason) in proposal.source_exclusions() {
        if reason.trim().is_empty()
            || file.contains(['*', '?', '[', '\\'])
            || file.split('/').any(|part| matches!(part, "" | "." | ".."))
            || baseline.attribution.contains_key(file)
        {
            return Err(refusal(
                "placement_mismatch",
                "source_exclusions",
                format!(
                    "{file} needs an exact project-relative file path, a reason, and no source \
                     attribution entry at registration"
                ),
            ));
        }
    }
    proposal.check_placement(
        &baseline.graph,
        request.current,
        &WorkUnit::inspected(root, id)?,
        &baseline.attribution,
    )?;
    let evaluation = evaluate(baseline.graph.clone(), config, proposal, request.proposal)?;
    // A rule may name a boundary the placement itself empties. Changing the rules is
    // implementation, so it waits for the placement and must not refuse it.
    let emptied = |finding: &Finding| {
        finding.rule == FindingRule::InvalidPolicy
            && !evaluation.baseline_analysis.findings.iter().any(|before| {
                before.subject == finding.subject && before.message == finding.message
            })
    };
    let errors: Vec<_> = evaluation
        .analysis
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error && !emptied(finding))
        .map(|finding| finding.message.as_str())
        .collect();
    if !errors.is_empty() {
        return Err(refusal("projected_errors", "analysis", errors.join("; ")));
    }
    if proposal.intent() != unit.intent {
        return Err(refusal(
            "intent_mismatch",
            "intent",
            format!("the work unit's intent is '{}'", unit.intent),
        ));
    }
    Ok(evaluation
        .analysis
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Warning || emptied(finding))
        .map(|finding| {
            let recovery = if emptied(finding) {
                "; this placement empties it, so change the rule once placed and record any \
                 policy_change completion reports"
            } else {
                ""
            };
            format!(
                "Projected {} would block closeout: {}{recovery}",
                finding.rule.as_str(),
                finding.message
            )
        })
        .collect())
}

fn refusal(code: &'static str, operation: &str, message: impl Into<String>) -> anyhow::Error {
    ProposalIssue {
        code,
        operation: operation.into(),
        message: message.into(),
        evidence: Vec::new(),
    }
    .into()
}

/// The number of the last recorded revision, or zero.
fn latest_revision(dir: &Path) -> Result<u32> {
    let mut latest = 0;
    while dir
        .join(REVISIONS)
        .join(format!("{}.json", latest + 1))
        .try_exists()
        .with_context(|| format!("Cannot inspect placements in {}", dir.display()))?
    {
        latest += 1;
    }
    Ok(latest)
}

/// A work unit's placement as a harness asks about it.
#[derive(Debug, Clone, Copy)]
pub struct PlacementStatus {
    /// Where the unit stands.
    pub state: PlacementState,
    /// Number of the latest revision, if there is one.
    pub revision: Option<u32>,
    /// An amendment was made after implementation had started.
    pub after_implementation: bool,
}

/// Report a work unit's placement state, latest revision number and late amendments.
///
/// # Errors
/// Returns an error when the unit is unknown or a record cannot be read.
pub fn placement_state(root: &Path, id: &str) -> Result<PlacementStatus> {
    let required = WorkUnit::read(root, id)?.placement_required;
    let dir = work_dir(root, id)?;
    let records = revision_records(&dir)?;
    let latest = u32::try_from(records.len())?;
    let closed = dir.join("completion.json").try_exists()?;
    let state = if closed {
        PlacementState::Closed
    } else if !required {
        PlacementState::NotRequired
    } else if records.is_empty() {
        PlacementState::Unplaced
    } else if records.iter().any(|record| record.reconciled) {
        PlacementState::Reconciled
    } else {
        PlacementState::Placed
    };
    Ok(PlacementStatus {
        state,
        revision: (latest > 0 && state != PlacementState::NotRequired).then_some(latest),
        after_implementation: records.iter().any(|record| record.after_implementation),
    })
}

/// Every revision record of a unit, the first one first.
fn revision_records(dir: &Path) -> Result<Vec<Revision>> {
    (1..=latest_revision(dir)?)
        .map(|revision| read_record(&dir.join(REVISIONS).join(format!("{revision}.json"))))
        .collect()
}

/// Whether any recorded revision was declared late.
pub(super) fn reconciled(dir: &Path) -> Result<bool> {
    Ok(revision_records(dir)?
        .iter()
        .any(|record| record.reconciled))
}

/// Every revision after the first, in order.
pub(super) fn amendments(dir: &Path) -> Result<Vec<Amendment>> {
    Ok((1..)
        .zip(revision_records(dir)?)
        .skip(1)
        .map(|(revision, record)| Amendment {
            revision,
            reason: record.reason.unwrap_or_default(),
            after_implementation: record.after_implementation,
        })
        .collect())
}

/// Read the proposal of a work unit's latest placement revision.
///
/// # Errors
/// Returns an error when the ID is invalid or the revision cannot be read.
pub fn latest_placement(root: &Path, id: &str) -> Result<Option<Proposal>> {
    let dir = work_dir(root, id)?;
    let latest = latest_revision(&dir)?;
    (latest > 0)
        .then(|| Proposal::read(&dir.join(REVISIONS).join(format!("{latest}.yaml"))))
        .transpose()
}

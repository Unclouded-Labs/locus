//! @locus component: locus.cli
//! @locus description: Exposes Locus commands for mapping, checking, and querying architectural context.
//! @locus responsibility: Parse CLI arguments and dispatch map, check, and context commands.
//! @locus responsibility: Return deterministic exit codes reflecting architectural findings.
//! @locus responsibility: Dispatch proposal evaluation and compare saved and later graphs.
//! @locus responsibility: Run the opt-in Rust structural observer on a selected crate.
//! @locus responsibility: Use one graph loading path for architecture and proposal commands.
//! @locus responsibility: Install the project-local onboarding guide and starter architecture files.
//! @locus depends: locus.config
//! @locus depends: locus.workspace
//! @locus depends: locus.workspace_bundle
//! @locus depends: locus.scanner
//! @locus depends: locus.facts
//! @locus depends: locus.graph
//! @locus depends: locus.analysis
//! @locus depends: locus.query
//! @locus depends: locus.export
//! @locus depends: locus.proposal
//! @locus depends: locus.learning
//! @locus depends: locus.observe
//! @locus boundary: presentation

mod onboard;
mod work_command;

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use locus::analysis::AnalysisReport;
use locus::config::ProjectConfig;
use locus::export::{
    render_amendment_text, render_check_json, render_check_text, render_comparison_text,
    render_context_brief, render_context_json, render_context_text, render_evaluation_text,
    render_map_d2, render_map_json, render_map_overview, render_map_text, render_observation_text,
    render_policy_change_text, render_proposal_issue_text,
};
use locus::facts::OriginType;
use locus::graph::{ArchitecturalGraph, RelationshipKind};
use locus::learning::{
    BuiltArchitecture, ImplementationInputs, PlacementHistory, WorkUnit, WorkspaceState,
    check_work, load_work_skills, new_dependencies, require_completion, source_attribution,
};
use locus::observe::{effective_rust_graph, observe_rust};
use locus::proposal::{Proposal, ProposalIssue, compare, evaluate};
use locus::query::{ContextOptions, retrieve_context_with_options};
use locus::{LoadedWorkspace, load_project_skills, load_workspace};
use serde::{Deserialize, Serialize};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use work_command::WorkArgs;

#[derive(Debug, Parser)]
#[command(
    name = "locus",
    version,
    args_conflicts_with_subcommands = true,
    about = "Language-agnostic architectural intelligence for agentic software development"
)]
struct Cli {
    #[command(flatten)]
    map: MapArgs,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Install Locus skills and starter architecture files in a project.
    Onboard(OnboardArgs),
    /// Register a work unit for the project learning loop.
    Work(WorkArgs),
    /// Construct and present the architectural graph.
    Map(MapArgs),
    /// Enforce source attribution and architectural rules.
    Check(CheckArgs),
    /// Retrieve architectural context relevant to a component, concept, or task.
    Context(ContextArgs),
    /// Validate a YAML proposal and evaluate its projected graph.
    Evaluate(EvaluateArgs),
    /// Compare a proposal to later architecture using the same baseline.
    Diff(DiffArgs),
    /// Compare resolved Rust symbol references with declared dependencies.
    Observe(ObserveArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum MapFormat {
    Text,
    Overview,
    Json,
    D2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Args)]
struct OnboardArgs {
    /// Project root directory, as an alternative to --path.
    #[arg(value_name = "PATH", conflicts_with = "path")]
    project: Option<PathBuf>,
    /// Project root directory (defaults to current working directory).
    #[arg(long, default_value = ".")]
    path: PathBuf,
    /// Refresh installed guidance, keeping your own edits.
    #[arg(long)]
    update: bool,
}

#[derive(Debug, Args)]
struct CommonTargetArgs {
    /// Project root directory to inspect (defaults to current working directory).
    #[arg(long, default_value = ".")]
    path: PathBuf,
    /// Optional explicit path to locus.toml configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
}

impl CommonTargetArgs {
    fn load(&self) -> Result<LoadedWorkspace> {
        load_workspace(&self.path, self.config.as_deref())
    }
}

#[derive(Debug, Args)]
struct GraphTargetArgs {
    #[command(flatten)]
    target: CommonTargetArgs,
    /// Observe this project-relative Rust crate root for dependency evidence.
    #[arg(long, value_name = "RS_FILE")]
    observe_rust: Option<PathBuf>,
    /// Inspect declarations only.
    #[arg(long, conflicts_with = "observe_rust")]
    declared: bool,
}

struct GraphView {
    config: ProjectConfig,
    config_source: Option<PathBuf>,
    graph: ArchitecturalGraph,
    report: AnalysisReport,
}

impl GraphTargetArgs {
    fn load(&self) -> Result<GraphView> {
        self.load_for(None)
    }

    fn load_for(&self, baseline: Option<&Baseline>) -> Result<GraphView> {
        let root = &self.target.path;
        let workspace = self.target.load()?;
        let entry = if let Some(baseline) = baseline {
            baseline.check_observation_settings(&workspace.config)?;
            baseline.entry(self)?
        } else {
            self.observe_rust.as_deref()
        };
        let graph = if let Some(entry) = entry {
            effective_rust_graph(root, entry, &workspace)?
        } else {
            workspace.graph
        };
        Ok(GraphView {
            config: workspace.config,
            config_source: workspace.config_source,
            graph,
            report: workspace.report,
        })
    }
}

#[derive(Debug, Args)]
struct MapArgs {
    #[command(flatten)]
    target: CommonTargetArgs,
    /// Output format for the architectural graph.
    #[arg(long, value_enum, default_value_t = MapFormat::Overview)]
    format: MapFormat,
    /// Shorthand for --format json.
    #[arg(long, default_value_t = false)]
    json: bool,
}

#[derive(Debug, Args)]
struct CheckArgs {
    #[command(flatten)]
    target: CommonTargetArgs,
    /// Output format for the analysis report.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Shorthand for --format json.
    #[arg(long, default_value_t = false)]
    json: bool,
    /// Reconcile and close this work unit.
    #[arg(long)]
    complete: Option<String>,
    /// Project-relative TOML with the reconciliation and evidence.
    #[arg(long, requires = "complete")]
    feedback: Option<PathBuf>,
    #[arg(long = "strict", hide = true)]
    _strict: bool,
}

#[derive(Debug, Args)]
struct ContextArgs {
    /// Query term (component, concept, boundary, or task keywords).
    query: String,
    /// Resolve an exact architectural ID without lexical matches or expanded neighbors.
    #[arg(long)]
    exact: bool,
    /// Limit the number of components returned.
    #[arg(long)]
    limit: Option<NonZeroUsize>,
    /// Include only skills applicable to this activity.
    #[arg(long)]
    activity: Option<String>,
    /// Record the returned context for this registered work unit.
    #[arg(long)]
    work: Option<String>,
    /// Print a compact view for source navigation.
    #[arg(long, conflicts_with_all = ["format", "json"])]
    brief: bool,
    #[command(flatten)]
    target: CommonTargetArgs,
    /// Output format for retrieved context.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Shorthand for --format json.
    #[arg(long, default_value_t = false)]
    json: bool,
}

#[derive(Debug, Args)]
struct ObserveArgs {
    /// Rust crate root relative to the project, such as src/lib.rs or src/main.rs.
    #[arg(long)]
    entry: Option<PathBuf>,
    #[command(flatten)]
    target: CommonTargetArgs,
    /// Output format for structural evidence and comparison.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Shorthand for --format json.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ProposalOutput {
    /// Output format for the proposal result.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    format: OutputFormat,
    /// Shorthand for --format json.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct ProposalInputs<'a> {
    proposal: &'a Path,
    baseline_map: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work: Option<&'a str>,
    project_root: &'a Path,
    config_file: Option<&'a Path>,
    effective_config: Option<&'a ProjectConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline_config: Option<&'a ProjectConfig>,
}

#[derive(Serialize)]
struct ProposalReport<'a, T> {
    inputs: &'a ProposalInputs<'a>,
    #[serde(flatten)]
    payload: &'a T,
}

impl ProposalOutput {
    fn print<T: Serialize>(
        &self,
        inputs: &ProposalInputs<'_>,
        value: &T,
        text: impl FnOnce(&T) -> String,
    ) -> Result<()> {
        if self.json || matches!(self.format, OutputFormat::Json) {
            println!(
                "{}",
                serde_json::to_string_pretty(&ProposalReport {
                    inputs,
                    payload: value
                })?
            );
        } else {
            println!(
                "Proposal file: {}\nProject root: {}",
                inputs.proposal.display(),
                inputs.project_root.display()
            );
            if let Some(path) = inputs.baseline_map {
                println!("Baseline map: {}", path.display());
            }
            if let Some(id) = inputs.work {
                println!("Work unit: {id}");
            }
            match (inputs.config_file, inputs.effective_config) {
                (Some(path), _) => println!("Configuration: {}", path.display()),
                (None, Some(_)) if inputs.baseline_config == inputs.effective_config => {
                    println!("Configuration: baseline snapshot");
                }
                (None, Some(_)) => println!("Configuration: defaults"),
                (None, None) => {}
            }
            print!("{}", text(value));
        }
        Ok(())
    }
}

#[derive(Debug, Args)]
struct EvaluateArgs {
    /// YAML change proposal.
    proposal: PathBuf,
    /// Use a saved `locus map --json` instead of scanning baseline source.
    #[arg(long)]
    baseline: Option<PathBuf>,
    #[command(flatten)]
    target: GraphTargetArgs,
    #[command(flatten)]
    output: ProposalOutput,
    /// Fail on projected warnings as well as errors.
    #[arg(long)]
    strict: bool,
}

#[derive(Debug, Args)]
struct DiffArgs {
    /// Original YAML proposal used for evaluation.
    proposal: PathBuf,
    /// Saved `locus map --json` from before the change.
    #[arg(long)]
    baseline: PathBuf,
    /// Completed work unit with the proposal's intent.
    #[arg(long)]
    work: Option<String>,
    #[command(flatten)]
    target: GraphTargetArgs,
    #[command(flatten)]
    output: ProposalOutput,
}

#[derive(Serialize, Deserialize)]
struct MapSnapshot<G, C> {
    #[serde(flatten)]
    graph: G,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_config: Option<C>,
}

type Baseline = MapSnapshot<ArchitecturalGraph, ProjectConfig>;

impl Baseline {
    fn entry(&self, target: &GraphTargetArgs) -> Result<Option<&Path>> {
        let entry = self
            .graph
            .observation_scope
            .as_ref()
            .map(|scope| Path::new(&scope.entry));
        ensure!(
            !target.declared || entry.is_none(),
            "--declared conflicts with the effective baseline"
        );
        if let Some(requested) = target.observe_rust.as_deref() {
            ensure!(
                Some(requested.strip_prefix(".").unwrap_or(requested)) == entry,
                "requested Rust entry differs from the saved baseline; capture a matching map",
            );
        }
        Ok(entry)
    }

    fn check_observation_settings(&self, config: &ProjectConfig) -> Result<()> {
        if let Some(saved) = &self.effective_config {
            ensure!(
                saved.scan == config.scan
                    && saved.observation.ambiguous_items == config.observation.ambiguous_items,
                "scan or observer settings differ from the saved baseline; use matching configuration",
            );
        }
        Ok(())
    }
}

fn read_baseline(path: &Path) -> Result<Baseline> {
    let source = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read baseline map {}", path.display()))?;
    let mut baseline: Baseline = serde_json::from_str(&source)
        .with_context(|| format!("cannot parse baseline map {}", path.display()))?;
    let graph = &baseline.graph;
    let effective = graph.observation_mode == "effective_rust";
    if effective {
        ensure!(
            graph.observation_scope.is_some() && baseline.effective_config.is_some(),
            "effective baseline requires its saved observation scope and configuration; capture an annotation baseline with `locus map --json`",
        );
    } else {
        ensure!(
            graph.observation_mode == "annotations"
                && graph.observation_scope.is_none()
                && baseline.effective_config.is_none(),
            "baseline must be a saved `locus map --json` result",
        );
    }
    let facts = graph.declaration_facts();
    ensure!(
        facts
            .iter()
            .all(|fact| fact.provenance.origin == OriginType::Annotation),
        "baseline declaration facts must come from annotations",
    );
    ensure!(
        graph.relationships.iter().all(|edge| match &edge.evidence {
            Some(evidence) =>
                effective
                    && edge.kind == RelationshipKind::DependsOn
                    && evidence.status() != "unsupported"
                    && evidence.observed.iter().all(|witness| {
                        witness.reference.origin == OriginType::Structural
                            && witness.reference.subject.as_deref() == Some(edge.from.as_str())
                            && witness.reference.target.as_deref() == Some(edge.to.as_str())
                    }),
            None => !effective || edge.kind != RelationshipKind::DependsOn,
        }),
        "baseline contains inconsistent structural dependency evidence",
    );
    ensure!(
        graph
            .components
            .iter()
            .all(|(id, node)| id == &node.id && !node.declarations.is_empty()),
        "baseline contains a component without a matching declaration"
    );
    baseline.graph = graph.rebuild_snapshot();
    Ok(baseline)
}

fn evaluate_command(args: EvaluateArgs) -> Result<ExitCode> {
    let proposal = Proposal::read(&args.proposal)?;
    let project = &args.target.target;
    let config_override = project.config.as_deref();
    let (baseline, config, config_source, baseline_config, skills) =
        if let Some(path) = &args.baseline {
            let snapshot = read_baseline(path)?;
            snapshot.entry(&args.target)?;
            let (config, source) = match (&snapshot.effective_config, config_override) {
                (Some(saved), None) => (saved.clone(), None),
                _ => ProjectConfig::load_with_source(&project.path, config_override)?,
            };
            snapshot.check_observation_settings(&config)?;
            (
                snapshot.graph,
                config,
                source,
                snapshot.effective_config,
                None,
            )
        } else {
            let view = args.target.load()?;
            (
                view.graph,
                view.config,
                view.config_source,
                None,
                Some(view.report.skills),
            )
        };
    let inputs = ProposalInputs {
        proposal: &args.proposal,
        baseline_map: args.baseline.as_deref(),
        work: None,
        project_root: &project.path,
        config_file: config_source.as_deref(),
        effective_config: Some(&config),
        baseline_config: baseline_config.as_ref(),
    };
    let failed = match evaluate(baseline, &config, &proposal, &args.proposal) {
        Ok(mut result) => {
            let skills = if let Some(skills) = skills {
                skills
            } else {
                load_project_skills(
                    &project.path,
                    config_source.as_deref(),
                    &config,
                    &result.baseline,
                    &mut result.baseline_analysis,
                )?;
                std::mem::take(&mut result.baseline_analysis.skills)
            };
            result.select_skills(&proposal, skills);
            args.output
                .print(&inputs, &result, render_evaluation_text)?;
            result.analysis.has_errors() || (args.strict && result.analysis.has_any_findings())
        }
        Err(issue) => {
            args.output
                .print(&inputs, &issue, render_proposal_issue_text)?;
            true
        }
    };
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn diff_command(args: DiffArgs) -> Result<ExitCode> {
    let proposal = Proposal::read(&args.proposal)?;
    let snapshot = read_baseline(&args.baseline)?;
    snapshot.entry(&args.target)?;
    let baseline = &snapshot.graph;
    let mut inputs = ProposalInputs {
        proposal: &args.proposal,
        baseline_map: Some(&args.baseline),
        work: args.work.as_deref(),
        project_root: &args.target.target.path,
        config_file: None,
        effective_config: None,
        baseline_config: snapshot.effective_config.as_ref(),
    };
    let projected = match proposal.project(baseline, &args.proposal) {
        Ok(graph) => graph,
        Err(issue) => {
            args.output
                .print(&inputs, &issue, render_proposal_issue_text)?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let mut actual = args.target.load_for(Some(&snapshot))?;
    inputs.config_file = actual.config_source.as_deref();
    inputs.effective_config = Some(&actual.config);
    let result = compare(baseline, &projected, &actual.graph);
    let checked = load_work_skills(
        inputs.project_root,
        actual.config_source.as_deref(),
        &actual.config,
        &actual.graph,
        &mut actual.report,
    )?;
    if result.matches() && checked {
        let work = args
            .work
            .as_deref()
            .context("Identify the completed work unit with --work ID");
        if let Err(error) = work.and_then(|id| {
            ensure!(
                actual.report.finding_counts.skill_findings.is_empty(),
                "Resolve skill findings with locus check"
            );
            let state = WorkspaceState::capture(inputs.project_root, &actual.config)?;
            require_completion(inputs.project_root, id, proposal.intent(), &state)
        }) {
            let issue = ProposalIssue {
                code: if args.work.is_some() {
                    "unresolved_feedback"
                } else {
                    "missing_feedback"
                },
                operation: "feedback".into(),
                message: format!("{error:#}"),
                evidence: Vec::new(),
            };
            args.output
                .print(&inputs, &issue, render_proposal_issue_text)?;
            return Ok(ExitCode::FAILURE);
        }
    }
    args.output
        .print(&inputs, &result, render_comparison_text)?;
    Ok(if result.matches() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::Map(cli.map)) {
        Command::Onboard(args) => {
            onboard::run(args.project.as_deref().unwrap_or(&args.path), args.update)
        }
        Command::Work(args) => work_command::run(args),
        Command::Map(args) => {
            let view = args.target.load()?;
            let format = if args.json {
                MapFormat::Json
            } else {
                args.format
            };
            let output = match format {
                MapFormat::Text => render_map_text(&view.graph),
                MapFormat::Overview => render_map_overview(&view.graph, &view.report),
                MapFormat::Json => render_map_json(&view.graph)?,
                MapFormat::D2 => render_map_d2(&view.graph, &view.report),
            };
            print!("{output}");
            if !output.ends_with('\n') {
                println!();
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Check(args) => {
            let mut view = args.target.load()?;
            let mut placed = PlacementHistory::default();
            let checked = load_work_skills(
                &args.target.path,
                view.config_source.as_deref(),
                &view.config,
                &view.graph,
                &mut view.report,
            )?;
            if checked {
                if let Some(id) = args.complete.as_deref() {
                    let unit = WorkUnit::read(&args.target.path, id)?;
                    ensure!(
                        !unit.onboarding || view.config.contract.is_some(),
                        "Close onboarding after the authored source contract is configured"
                    );
                }
                let state = WorkspaceState::capture(&args.target.path, &view.config)?;
                let inputs =
                    ImplementationInputs::collect(&args.target.path, &view.config, &view.scan)?;
                let attribution = source_attribution(&args.target.path, &view.config, &view.scan)?;
                let observed = args
                    .complete
                    .as_deref()
                    .map(|id| new_dependencies(&args.target.path, id, &view))
                    .transpose()?
                    .unwrap_or_default();
                if let Some(note) = observed.note {
                    eprintln!("{note}");
                }
                placed = check_work(
                    &args.target.path,
                    &mut view.report,
                    args.complete.as_deref(),
                    args.feedback.as_deref(),
                    state,
                    &inputs,
                    BuiltArchitecture {
                        config: &view.config,
                        actual: &view.graph,
                        attribution: &attribution,
                        observed: &observed,
                    },
                )?;
            } else {
                ensure!(
                    args.complete.is_none(),
                    "Learning is disabled for this project"
                );
            }
            let format = if args.json {
                OutputFormat::Json
            } else {
                args.format
            };
            let output = match format {
                OutputFormat::Text => render_check_text(&view.report),
                OutputFormat::Json => render_check_json(&view.report)?,
            };
            print!("{output}");
            if !output.ends_with('\n') {
                println!();
            }
            let mark = placed
                .reconciled
                .then(|| "Placement: reconciled after implementation had started".to_string());
            let amendments = placed.amendments.iter().map(|amendment| {
                render_amendment_text(
                    amendment.revision,
                    &amendment.reason,
                    amendment.after_implementation,
                )
            });
            let changes = placed
                .policy_changes
                .iter()
                .map(|change| render_policy_change_text(&change.change, &change.reason));
            for note in mark.into_iter().chain(amendments).chain(changes) {
                // JSON output stays a single document.
                if format == OutputFormat::Json {
                    eprintln!("{note}");
                } else {
                    println!("{note}");
                }
            }
            Ok(if view.report.has_any_findings() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Context(args) => {
            let mut view = args.target.load()?;
            let work = if let Some(id) = &args.work {
                let checked = load_work_skills(
                    &args.target.path,
                    view.config_source.as_deref(),
                    &view.config,
                    &view.graph,
                    &mut view.report,
                )?;
                ensure!(checked, "Learning is disabled for this project");
                let unit = WorkUnit::read(&args.target.path, id)?;
                ensure!(
                    args.activity
                        .as_ref()
                        .is_none_or(|activity| *activity == unit.activity),
                    "Request the registered activity '{}' for work '{id}'",
                    unit.activity
                );
                Some(unit)
            } else {
                None
            };
            let default_limit = if args.brief {
                NonZeroUsize::MIN.saturating_add(2)
            } else {
                ContextOptions::default().limit
            };
            let mut ctx = retrieve_context_with_options(
                &args.query,
                &view.graph,
                &view.report,
                &view.config,
                ContextOptions {
                    exact: args.exact,
                    limit: args.limit.unwrap_or(default_limit),
                },
            );
            if let Some(activity) = work
                .as_ref()
                .map(|unit| unit.activity.as_str())
                .or(args.activity.as_deref())
            {
                ctx.retain_skills_for(activity);
            }
            if let (Some(id), Some(unit)) = (&args.work, &work) {
                ensure!(
                    ctx.matched,
                    "Work context requires a query that matches the architecture: {}",
                    args.query
                );
                unit.record_context(&args.target.path, id, &ctx.skills)?;
                // Brief output omits responsibilities, so it is not evidence of inspection.
                if !args.brief {
                    let components: Vec<String> = ctx
                        .relevant_components
                        .iter()
                        .map(|component| component.id.clone())
                        .collect();
                    WorkUnit::record_inspection(&args.target.path, id, &components)?;
                }
            }
            let format = if args.json {
                OutputFormat::Json
            } else {
                args.format
            };
            let output = match format {
                OutputFormat::Text if args.brief => render_context_brief(&ctx),
                OutputFormat::Text => render_context_text(&ctx),
                OutputFormat::Json => render_context_json(&ctx)?,
            };
            print!("{output}");
            if !output.ends_with('\n') {
                println!();
            }
            Ok(if args.exact && !ctx.matched {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Evaluate(args) => evaluate_command(args),
        Command::Diff(args) => diff_command(args),
        Command::Observe(args) => {
            let workspace = args.target.load()?;
            let entry = args
                .entry
                .as_deref()
                .or(workspace.config.observation.rust_entry.as_deref())
                .context("Set observation.rust_entry in locus.toml or pass --entry RS_FILE")?;
            let report = observe_rust(&args.target.path, entry, &workspace)?;
            if args.json || matches!(args.format, OutputFormat::Json) {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", render_observation_text(&report));
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

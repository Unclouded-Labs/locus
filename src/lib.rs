//! @locus component: locus.workspace
//! @locus boundary: assembly
//! @locus responsibility: Load configuration and assemble source, facts, graph, and findings for one project.
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.contract
//! @locus depends: locus.facts
//! @locus depends: locus.graph
//! @locus depends: locus.procedural
//! @locus depends: locus.scanner
//! @locus depends: locus.workspace_bundle

pub mod analysis;
pub mod config;
pub mod contract;
pub mod export;
pub mod facts;
pub mod graph;
pub mod learning;
pub mod observe;
pub mod procedural;
pub mod proposal;
pub mod query;
pub mod scanner;

use analysis::{AnalysisReport, analyze};
use anyhow::Result;
use config::{ProjectConfig, SkillConfig};
use facts::{ArchitecturalFact, extract_facts};
use graph::ArchitecturalGraph;
use scanner::{ScanOutput, scan_workspace};
use std::path::{Path, PathBuf};

/// @locus component: locus.workspace_bundle
/// @locus boundary: assembly
/// @locus responsibility: Carry the loaded workspace data consumed by graph commands and the observer.
/// @locus depends: locus.analysis
/// @locus depends: locus.config
/// @locus depends: locus.facts
/// @locus depends: locus.graph
/// @locus depends: locus.scanner
///
/// Loaded architectural workspace bundle returned by scanning, normalizing, graphing, and checking a project.
#[derive(Debug, Clone)]
pub struct LoadedWorkspace {
    pub config: ProjectConfig,
    /// File supplying the effective configuration, or `None` for defaults.
    pub config_source: Option<PathBuf>,
    pub scan: ScanOutput,
    pub facts: Vec<ArchitecturalFact>,
    pub graph: ArchitecturalGraph,
    pub report: AnalysisReport,
}

/// Load configuration, scan source files, build the architectural graph, and run deterministic analysis.
pub fn load_workspace(root: &Path, config_override: Option<&Path>) -> Result<LoadedWorkspace> {
    let (config, config_source) = ProjectConfig::load_with_source(root, config_override)?;
    load_workspace_with(root, config, config_source)
}

/// [`load_workspace`] under supplied settings, read from `config_source` or defaults.
///
/// # Errors
/// Returns an error when the source cannot be scanned or the contract map cannot be read.
pub fn load_workspace_with(
    root: &Path,
    config: ProjectConfig,
    config_source: Option<PathBuf>,
) -> Result<LoadedWorkspace> {
    let scan = scan_workspace(root, &config)?;
    let map = config
        .contract
        .as_ref()
        .map(|contract| contract::read_map(root, contract, &scan))
        .transpose()?;
    let facts = extract_facts(map.as_ref().unwrap_or(&scan));
    let mut graph = ArchitecturalGraph::build(&facts);
    graph.record_dependency_knowledge(&config.dependency_records);
    graph.dependency_coverage = config.dependency_coverage.clone().unwrap_or_default();
    let mut report = analyze(&graph, &config);
    if let (Some(contract), Some(map)) = (&config.contract, &map) {
        contract::check_annotations(&mut report, contract, map, &scan, &graph);
    }
    load_project_skills(root, config_source.as_deref(), &config, &graph, &mut report)?;

    Ok(LoadedWorkspace {
        config,
        config_source,
        scan,
        facts,
        graph,
        report,
    })
}

/// Discover and validate scoped skills using the selected project settings and graph.
///
/// # Errors
/// Returns an error when a configured skill root or document cannot be read.
pub fn load_project_skills(
    root: &Path,
    config_source: Option<&Path>,
    config: &ProjectConfig,
    graph: &ArchitecturalGraph,
    report: &mut AnalysisReport,
) -> Result<()> {
    if config.learning_enabled() {
        load_configured_skills(root, config_source, config, graph, report)?;
    }
    Ok(())
}

/// [`load_project_skills`] whether or not learning is on, for work that stays checked.
///
/// # Errors
/// Returns an error when a configured skill root or document cannot be read.
pub fn load_configured_skills(
    root: &Path,
    config_source: Option<&Path>,
    config: &ProjectConfig,
    graph: &ArchitecturalGraph,
    report: &mut AnalysisReport,
) -> Result<()> {
    procedural::check_skills(
        root,
        config_source.unwrap_or_else(|| Path::new("locus.toml")),
        config.skills.as_ref().unwrap_or(&SkillConfig::default()),
        graph,
        report,
    )
}

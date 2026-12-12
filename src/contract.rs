//! @locus component: locus.contract
//! @locus responsibility: Check source attribution and relationship annotations against the authored architecture.
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.graph
//! @locus depends: locus.scanner
//! @locus boundary: analysis

use crate::analysis::{AnalysisReport, Finding, FindingRule, Severity, SourceCoverage};
use crate::config::{ContractConfig, matches_glob, normalize_rel_path};
use crate::graph::ArchitecturalGraph;
use crate::scanner::{ScanOutput, scan_map_content};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(crate) fn read_map(
    root: &Path,
    config: &ContractConfig,
    sources: &ScanOutput,
) -> Result<ScanOutput> {
    let path = root.join(&config.map);
    let resolved = path
        .canonicalize()
        .with_context(|| format!("cannot locate architecture contract {}", path.display()))?;
    let root = root.canonicalize().context("cannot resolve project root")?;
    let relative = resolved.strip_prefix(&root).with_context(|| {
        format!(
            "L008 Contract map '{}' must be within the project",
            config.map
        )
    })?;
    ensure!(
        !sources
            .source_files
            .contains(&normalize_rel_path(&relative.to_string_lossy())),
        "L008 The contract map '{}' is in the first-party source scope. Adjust the source patterns or justify its exclusion.",
        config.map,
    );
    let source = fs::read_to_string(&path)
        .with_context(|| format!("cannot read architecture contract {}", path.display()))?;
    let mut scan = ScanOutput::default();
    scan_map_content(&config.map, &source, &mut scan);
    Ok(scan)
}

pub(crate) fn check_annotations(
    report: &mut AnalysisReport,
    config: &ContractConfig,
    map: &ScanOutput,
    sources: &ScanOutput,
    graph: &ArchitecturalGraph,
) {
    report.contract_map = Some(config.map.clone());
    for finding in &mut report.findings {
        if finding.rule == FindingRule::BoundaryViolation {
            finding.message.insert_str(0, "L005 ");
        }
    }
    let allowed: BTreeSet<_> = map
        .blocks
        .iter()
        .flat_map(|block| {
            block.entries.iter().map(|entry| {
                (
                    block.component_id.as_str(),
                    entry.key.as_str(),
                    entry.value.as_str(),
                )
            })
        })
        .collect();
    let mut attested = BTreeSet::new();
    let mut implemented = BTreeSet::new();
    let mut attributed_files = BTreeSet::new();
    for diagnostic in &sources.diagnostics {
        reject(
            report,
            "L009",
            diagnostic.message.clone(),
            &location(&diagnostic.file, diagnostic.line),
            Vec::new(),
        );
    }
    for block in &sources.blocks {
        let from = block.component_id.as_str();
        let site = location(&block.file, block.line_start);
        let Some(component) = graph.components.get(from) else {
            reject(
                report,
                "L003",
                format!("Unknown component {from}"),
                &site,
                vec![from.into()],
            );
            continue;
        };
        if component.primary_kind() == Some("external") {
            reject(
                report,
                "L003",
                format!("External component {from} cannot own first-party source"),
                &site,
                vec![from.into()],
            );
            continue;
        }
        implemented.insert(from);
        attributed_files.insert(block.file.as_str());
        for entry in &block.entries {
            let (key, value) = (entry.key.as_str(), entry.value.as_str());
            let site = location(&entry.file, entry.line);
            let relation = is_relationship(key);
            let components = if relation {
                vec![from.into(), value.into()]
            } else {
                vec![from.into()]
            };
            if relation && !graph.components.contains_key(value) {
                reject(
                    report,
                    "L003",
                    format!("Unknown component {value} referenced by {from}"),
                    &site,
                    components,
                );
            } else if !allowed.contains(&(from, key, value)) {
                let code = if relation { "L002" } else { "L009" };
                reject(
                    report,
                    code,
                    format!("{from} annotation '{key}: {value}' is absent from the contract"),
                    &site,
                    components,
                );
            } else {
                attested.insert((from, key, value));
            }
        }
    }
    check_source_coverage(report, config, sources, &attributed_files);
    if graph
        .components
        .values()
        .all(|component| component.primary_kind() == Some("external"))
    {
        reject(
            report,
            "L006",
            "Contract declares no first-party components".into(),
            &config.map,
            Vec::new(),
        );
    }
    for block in &map.blocks {
        let from = block.component_id.as_str();
        if graph
            .components
            .get(from)
            .is_some_and(|component| component.primary_kind() != Some("external"))
            && !implemented.contains(from)
        {
            reject(
                report,
                "L006",
                format!("Component {from} has no attributed implementation"),
                &location(&block.file, block.line_start),
                vec![from.into()],
            );
        }
        for entry in block
            .entries
            .iter()
            .filter(|entry| is_relationship(&entry.key))
        {
            let to = entry.value.as_str();
            let Some(target) = graph.components.get(to) else {
                continue;
            };
            let site = location(&entry.file, entry.line);
            let components = vec![from.into(), to.into()];
            if (entry.key == "external") != (target.primary_kind() == Some("external")) {
                reject(
                    report,
                    "L009",
                    format!("{from} → {to} requires 'external' only for a target of kind external"),
                    &site,
                    components,
                );
            } else if !attested.contains(&(from, entry.key.as_str(), to)) {
                reject(
                    report,
                    "L007",
                    format!("Declared relationship {from} → {to} lacks a source annotation"),
                    &site,
                    components,
                );
            }
        }
    }
}

fn check_source_coverage(
    report: &mut AnalysisReport,
    config: &ContractConfig,
    sources: &ScanOutput,
    attributed_files: &BTreeSet<&str>,
) {
    let mut unmapped_files = 0;
    for file in &sources.source_files {
        if !attributed_files.contains(file.as_str()) {
            unmapped_files += 1;
            reject(
                report,
                "L001",
                format!("Unmapped source file {file}"),
                file,
                Vec::new(),
            );
        }
    }
    let discovered = sources.source_files.iter().map(String::as_str).chain(
        sources
            .excluded_files
            .iter()
            .map(|entry| entry.file.as_str()),
    );
    for path in config
        .sources
        .iter()
        .filter(|source| !source.contains(['*', '?']))
    {
        if !discovered.clone().any(|file| matches_glob(path, file)) {
            reject(
                report,
                "L010",
                format!("Source file {path} listed in the contract was not found"),
                path,
                Vec::new(),
            );
        }
    }
    report.source_coverage = Some(SourceCoverage {
        discovered_files: sources.source_files.len() + sources.excluded_files.len(),
        attributed_files: attributed_files.len(),
        excluded_files: sources.excluded_files.clone(),
        unmapped_files,
    });
}

fn is_relationship(key: &str) -> bool {
    matches!(key, "depends" | "external" | "implements")
}

fn location(file: &str, line: usize) -> String {
    format!("{file}:{line}")
}

fn reject(
    report: &mut AnalysisReport,
    code: &str,
    message: String,
    subject: &str,
    components: Vec<String>,
) {
    report.finding_counts.contract_violation += 1;
    report.findings.push(Finding {
        rule: FindingRule::ContractViolation,
        severity: Severity::Error,
        subject: subject.into(),
        concept: None,
        components,
        message: format!("{code} {message}"),
        evidence: Vec::new(),
    });
}

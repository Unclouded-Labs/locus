//! @locus component: locus.export
//! @locus description: Formats the architectural graph, analysis report, and retrieved context for agents and humans.
//! @locus responsibility: Render hierarchical maps, boundary overviews with findings, deterministic JSON, and D2 diagrams.
//! @locus responsibility: Render locus check and locus context in human-readable text and structured JSON.
//! @locus responsibility: Render proposal diagnostics, projected findings, and graph differences.
//! @locus responsibility: Render Rust structural witnesses and their observation limits.
//! @locus responsibility: Show evidence support and observation scope for effective dependencies.
//! @locus owns: locus.output_formats
//! @locus depends: locus.graph
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.query
//! @locus depends: locus.proposal
//! @locus depends: locus.observe
//! @locus depends: locus.facts
//! @locus boundary: presentation

use crate::analysis::{AnalysisReport, BoundSkill, Finding, FindingRule};
use crate::config::{DependencyCoverage, DependencyKnowledge};
use crate::facts::{ObservationScope, UnanchoredFile};
use crate::graph::{
    ArchitecturalGraph, ComponentNode, DependencyEvidence, Relationship, RelationshipKind,
};
use crate::observe::{DependencyStatus, ObservationReport};
use crate::proposal::{Comparison, Evaluation, GraphChange, ProposalIssue};
use crate::query::ContextResult;
use anyhow::Result;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Render structural coverage, comparison states, and representative Rust witnesses.
pub fn render_observation_text(report: &ObservationReport) -> String {
    let mut out = format!("Rust structural observation of {}\n", report.scope.entry);
    let _ = writeln!(out, "Observation mode: {}", report.observation_mode);
    write_dependency_coverage(&mut out, &report.dependency_coverage, "");
    let _ = writeln!(
        out,
        "Overall implementation conformance: {}\n",
        human_conformance(report.implementation_conformance)
    );
    let coverage = &report.scope.coverage;
    let _ = writeln!(
        out,
        "Coverage: {} parsed files, {} skipped modules, {} skipped conditional items, {} unresolved local paths, {} same-component references",
        coverage.parsed_files,
        coverage.skipped_modules.len(),
        coverage.skipped_conditional_items,
        coverage.unresolved_references,
        coverage.same_component_references
    );
    let _ = writeln!(
        out,
        "Qualified paths outside supported resolution: {}",
        coverage.unsupported_qualified_paths
    );
    let _ = writeln!(
        out,
        "Ambiguous Rust paths: {}",
        report.scope.ambiguous_references.len()
    );
    for path in &report.scope.ambiguous_references {
        let _ = writeln!(
            out,
            "  {}:{}:{} {} · {}",
            path.reference.file, path.reference.line, path.column, path.path, path.reason
        );
    }
    for limit in &report.scope.limits {
        let _ = writeln!(out, "  {limit}");
    }
    for skip in &coverage.skipped_modules {
        let _ = writeln!(
            out,
            "  Skipped {} ({}:{}): {}",
            skip.module, skip.location.file, skip.location.line, skip.reason
        );
    }
    write_attribution_review(
        &mut out,
        &report.scope.unanchored_files,
        report.scope.unanchored_files.len(),
    );
    for status in [
        DependencyStatus::PotentialUndeclaredDependency,
        DependencyStatus::Corroborated,
        DependencyStatus::DeclaredButUncorroborated,
    ] {
        let edges = report
            .dependencies
            .iter()
            .filter(|edge| edge.status == status);
        let _ = writeln!(out, "\n{} ({})", status.label(), edges.clone().count());
        for edge in edges {
            let _ = writeln!(out, "  {} -> {}", edge.subject, edge.target);
            if let Some(declaration) = edge.declarations.first() {
                let _ = writeln!(
                    out,
                    "    annotation {}:{}",
                    declaration.file, declaration.line
                );
            }
            if let Some(witness) = edge.observations.first() {
                let _ = writeln!(
                    out,
                    "    structural {}:{}:{} {} (definition {}:{})",
                    witness.reference.file,
                    witness.reference.line,
                    witness.column,
                    witness.reference_path,
                    witness.definition.file,
                    witness.definition.line
                );
            }
        }
    }
    if !report.scope.unresolved_evidence.is_empty() {
        let _ = writeln!(
            out,
            "\nUnresolved architectural evidence ({})",
            report.scope.unresolved_evidence.len()
        );
        for evidence in &report.scope.unresolved_evidence {
            let witness = &evidence.witness;
            let _ = writeln!(
                out,
                "  {}:{} {} → {} [{}] {}",
                witness.reference.file,
                witness.reference.line,
                witness.reference_path,
                witness.resolved_path,
                evidence.reason.label(),
                evidence.detail
            );
        }
    }
    out
}

fn write_effective_scope(out: &mut String, scope: Option<&ObservationScope>, prefix: &str) {
    if let Some(scope) = scope {
        let _ = writeln!(
            out,
            "{prefix}Rust evidence scope: {} ({} parsed files, {} skipped modules)",
            scope.entry,
            scope.coverage.parsed_files,
            scope.coverage.skipped_modules.len()
        );
        for limit in &scope.limits {
            let _ = writeln!(out, "{prefix}  {limit}");
        }
        if !scope.unresolved_evidence.is_empty() {
            let _ = writeln!(
                out,
                "{prefix}Unresolved architectural witnesses: {} (details in JSON)",
                scope.unresolved_evidence.len()
            );
        }
    }
}

/// Render findings, roles by boundary, and relationships with their evidence origins.
pub fn render_map_overview(graph: &ArchitecturalGraph, report: &AnalysisReport) -> String {
    let mut out = format!(
        "Architecture overview · {} components · {} dependencies · {} findings\n",
        report.summary.components,
        report.summary.dependencies,
        report.findings.len()
    );
    if let Some(reason) = &report.learning_exception {
        let _ = writeln!(out, "Learning exception: {reason}");
    }
    write_brief_scope(
        &mut out,
        &graph.observation_mode,
        graph.observation_scope.as_ref(),
    );
    write_dependency_coverage(&mut out, &graph.dependency_coverage, "");
    if graph.components.is_empty() {
        out.push_str("No mapped components. Use the locus skill to trace a working path and annotate its roles. If annotations exist, check [scan] in locus.toml.\n");
    }
    if !report.findings.is_empty() {
        out.push_str("\nFindings (see locus check for full evidence)\n");
        for finding in report.findings.iter().take(5) {
            write_finding_summary(&mut out, finding);
        }
    }
    let mut outgoing: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for edge in map_relationships(graph) {
        outgoing.entry(edge.from.as_str()).or_default().push(edge);
    }
    let mut boundaries: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for component in graph.components.values() {
        boundaries
            .entry(component.primary_boundary())
            .or_default()
            .push(component);
    }
    for (boundary, components) in boundaries {
        let _ = writeln!(out, "\n{}", boundary.unwrap_or("Unassigned boundary"));
        for component in components {
            let marker = if component_has_finding(report, &component.id) {
                "!"
            } else {
                " "
            };
            let role = component
                .responsibilities
                .first()
                .map(|r| r.value.as_str())
                .or_else(|| component.primary_description());
            let _ = write!(out, "  {marker} {}", component.id);
            if let Some(role) = role {
                let _ = write!(out, " — {role}");
            }
            if let Some(anchor) = component.declarations.first() {
                let _ = write!(out, " ({}:{})", anchor.file, anchor.line);
            }
            out.push('\n');
            for edge in outgoing.get(component.id.as_str()).into_iter().flatten() {
                let marker = if relationship_has_finding(report, edge) {
                    "!"
                } else {
                    " "
                };
                let _ = writeln!(
                    out,
                    "    {marker} {} {} [{}]{}{}",
                    edge.kind.label(),
                    edge.to,
                    map_evidence_origin(edge),
                    unresolved_label(edge),
                    dependency_knowledge(edge.knowledge.as_ref())
                );
            }
        }
    }
    out
}

fn map_relationships(graph: &ArchitecturalGraph) -> impl Iterator<Item = &Relationship> {
    graph.relationships.iter().filter(|edge| {
        matches!(
            edge.kind,
            RelationshipKind::DependsOn | RelationshipKind::Implements | RelationshipKind::Owns
        )
    })
}

fn map_evidence_origin(edge: &Relationship) -> &'static str {
    edge.evidence.as_ref().map_or_else(
        || edge.provenance.origin.as_str(),
        DependencyEvidence::status,
    )
}

fn unresolved_label(edge: &Relationship) -> &'static str {
    if edge.resolved { "" } else { " [unresolved]" }
}

fn component_has_finding(report: &AnalysisReport, id: &str) -> bool {
    report
        .findings
        .iter()
        .any(|finding| finding.components.iter().any(|component| component == id))
}

fn relationship_has_finding(report: &AnalysisReport, edge: &Relationship) -> bool {
    !edge.resolved
        || (edge.kind == RelationshipKind::DependsOn
            && report.findings.iter().any(|finding| {
                finding.rule == FindingRule::BoundaryViolation
                    && finding.components.as_slice() == [edge.from.as_str(), edge.to.as_str()]
            }))
}

/// Render bounded component, relationship, policy, and source context for navigation.
pub fn render_context_brief(ctx: &ContextResult) -> String {
    let mut out = format!("Context for {}\n", ctx.query);
    write_brief_scope(
        &mut out,
        &ctx.observation_mode,
        ctx.observation_scope.as_ref(),
    );
    write_dependency_coverage(&mut out, &ctx.dependency_coverage, "");
    if !ctx.matched {
        out.push_str(
            "No architectural match. Browse component IDs with locus map --format overview.\n",
        );
        return out;
    }
    for component in &ctx.relevant_components {
        let _ = writeln!(
            out,
            "  {} ({}) · {}:{}",
            component.id,
            component.boundary.as_deref().unwrap_or("unassigned"),
            component.file,
            component.line_start
        );
        if let Some(role) = ctx
            .existing_responsibilities
            .iter()
            .find(|role| role.component == component.id)
        {
            let _ = writeln!(out, "    {}", role.responsibility);
        }
    }
    write_skills(&mut out, &ctx.skills, false);
    for ownership in ctx.canonical_ownership.iter().take(3) {
        let _ = writeln!(
            out,
            "  {} owns {}",
            ownership.owners.join(", "),
            ownership.concept
        );
    }
    for relationship in ctx.relationships.iter().take(6) {
        let _ = writeln!(
            out,
            "  {} {} {}{}{}{}",
            relationship.from,
            relationship.kind,
            relationship.to,
            dependency_support(relationship.evidence.as_ref()),
            dependency_knowledge(relationship.knowledge.as_ref()),
            if relationship.resolved {
                ""
            } else {
                " [unresolved]"
            }
        );
    }
    for constraint in ctx.relevant_constraints.iter().take(3) {
        let _ = writeln!(
            out,
            "  Constraint [{}] {}",
            constraint.scope, constraint.constraint
        );
    }
    for finding in ctx.known_findings.iter().take(3) {
        write_finding_summary(&mut out, finding);
    }
    out.push_str("Full details with locus context without --brief.\n");
    out
}

fn write_skills(out: &mut String, skills: &[BoundSkill], details: bool) {
    if skills.is_empty() {
        return;
    }
    let _ = writeln!(out, "Skills");
    for skill in skills {
        let binding = &skill.binding;
        let requirement = if binding.required {
            "required"
        } else {
            "recommended"
        };
        let _ = writeln!(
            out,
            "  {} for {} · {requirement} for {} · {}",
            binding.skill,
            binding.component,
            binding.applies_to.join(", "),
            skill.file.display()
        );
        if details {
            let _ = writeln!(out, "    Declared in {}", skill.declared_in.display());
            for file in &skill.evidence {
                let _ = writeln!(out, "    Evidence {}", file.display());
            }
        }
    }
}

fn write_brief_scope(out: &mut String, mode: &str, scope: Option<&ObservationScope>) {
    let _ = write!(out, "Mode {mode}");
    if let Some(scope) = scope {
        let _ = write!(
            out,
            " · {} · {} skipped modules · {} unresolved architectural witnesses",
            scope.entry,
            scope.coverage.skipped_modules.len(),
            scope.unresolved_evidence.len()
        );
    }
    out.push_str(" · overall implementation conformance unverified\n");
}

fn write_dependency_coverage(out: &mut String, coverage: &DependencyCoverage, prefix: &str) {
    let _ = write!(
        out,
        "{prefix}Dependency coverage · {}",
        coverage.status.label()
    );
    if let Some(scope) = &coverage.scope {
        let _ = write!(out, " · {}", scope.replace(['\n', '\r'], " "));
    }
    if let Some(evidence) = &coverage.evidence {
        let _ = write!(out, " · evidence {}", evidence.replace(['\n', '\r'], " "));
    }
    let _ = writeln!(out, "\n{prefix}Unmodeled dependency pairs are unknown.");
}

fn dependency_knowledge(knowledge: Option<&DependencyKnowledge>) -> String {
    knowledge.map_or_else(String::new, |knowledge| {
        let origin = knowledge.origin.label();
        let endorsement = knowledge.endorsement.label();
        if let Some(decision) = &knowledge.decision {
            format!(" [{origin}, {endorsement} via {decision}]")
        } else {
            format!(" [{origin}, {endorsement}]")
        }
    })
}

fn write_finding_summary(out: &mut String, finding: &Finding) {
    let _ = write!(
        out,
        "  [{}] {} · {}",
        finding.severity.as_str(),
        finding.rule.as_str(),
        finding.message
    );
    if let Some(evidence) = finding.evidence.first() {
        let _ = write!(
            out,
            " ({}:{} [{}])",
            evidence.file, evidence.line, evidence.origin
        );
    }
    out.push('\n');
}

fn dependency_support(evidence: Option<&DependencyEvidence>) -> String {
    let Some(evidence) = evidence else {
        return String::new();
    };
    let mut label = format!(
        " [{}, {} declared, {} observed]",
        evidence.status(),
        evidence.declared.len(),
        evidence.observed.len()
    );
    if let Some(witness) = evidence.observed.first() {
        let _ = write!(
            label,
            " {}:{} {}",
            witness.reference.file, witness.reference.line, witness.resolved_path
        );
    }
    label
}

/// Render the architectural graph as a hierarchical tree for terminal display.
pub fn render_map_text(graph: &ArchitecturalGraph) -> String {
    let mut out = String::new();
    write_dependency_coverage(&mut out, &graph.dependency_coverage, "");

    if graph.components.is_empty() {
        let _ = writeln!(out, "No architectural components declared.");
        let _ = writeln!(out);
        let _ = writeln!(out, "Observation mode: {}", graph.observation_mode);
        write_effective_scope(&mut out, graph.observation_scope.as_ref(), "");
        let _ = writeln!(
            out,
            "Overall implementation conformance: {}",
            human_conformance(&graph.implementation_conformance)
        );
        return out;
    }

    let mut groups: BTreeMap<String, Vec<(&str, &ComponentNode)>> = BTreeMap::new();
    for (id, comp) in &graph.components {
        match id.split_once('.') {
            Some((ns, leaf)) => {
                groups.entry(ns.to_string()).or_default().push((leaf, comp));
            }
            None => {
                groups
                    .entry("(root)".to_string())
                    .or_default()
                    .push((id.as_str(), comp));
            }
        }
    }

    for (idx, (group, members)) in groups.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        let _ = writeln!(out, "{group}");
        for (m_idx, (leaf, comp)) in members.iter().enumerate() {
            let is_last_member = m_idx + 1 == members.len();
            let branch = if is_last_member {
                "└──"
            } else {
                "├──"
            };
            let child_indent = if is_last_member { "    " } else { "│   " };

            let _ = writeln!(out, "{branch} {leaf}");

            let mut props: Vec<String> = Vec::new();
            if let Some(kind) = comp.primary_kind() {
                props.push(format!("kind: {kind}"));
            }
            if let Some(boundary) = comp.primary_boundary() {
                props.push(format!("boundary: {boundary}"));
            }
            for o in &comp.owns {
                props.push(format!("owns: {}", o.value));
            }
            for i in &comp.implements {
                let resolved = graph
                    .components
                    .get(&i.value)
                    .is_some_and(ComponentNode::is_contract_compatible);
                let suffix = if resolved { "" } else { " [unresolved]" };
                props.push(format!("implements: {}{suffix}", i.value));
            }
            for d in &comp.depends {
                let resolved = graph.components.contains_key(&d.value);
                let suffix = if resolved { "" } else { " [unresolved]" };
                let support = dependency_support(graph.dependency_evidence(&comp.id, &d.value));
                let knowledge =
                    dependency_knowledge(graph.dependency_knowledge(&comp.id, &d.value));
                props.push(format!("depends: {}{suffix}{support}{knowledge}", d.value));
            }
            for r in &comp.responsibilities {
                props.push(format!("responsibility: {}", r.value));
            }
            for c in &comp.constraints {
                props.push(format!("constraint: {}", c.value));
            }

            for (p_idx, prop) in props.iter().enumerate() {
                let p_branch = if p_idx + 1 == props.len() {
                    "└──"
                } else {
                    "├──"
                };
                let _ = writeln!(out, "{child_indent}{p_branch} {prop}");
            }
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "Observation mode: {}", graph.observation_mode);
    write_effective_scope(&mut out, graph.observation_scope.as_ref(), "");
    let _ = writeln!(
        out,
        "Overall implementation conformance: {}",
        human_conformance(&graph.implementation_conformance)
    );

    out
}

/// Render the architectural graph as deterministic pretty JSON.
pub fn render_map_json(graph: &ArchitecturalGraph) -> Result<String> {
    Ok(serde_json::to_string_pretty(graph)?)
}

/// Render components, supported relationships, and findings in D2 graph syntax.
pub fn render_map_d2(graph: &ArchitecturalGraph, report: &AnalysisReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Observation mode: {}", graph.observation_mode);
    write_dependency_coverage(&mut out, &graph.dependency_coverage, "# ");
    write_effective_scope(&mut out, graph.observation_scope.as_ref(), "# ");
    let _ = writeln!(
        out,
        "# Overall implementation conformance: {}",
        human_conformance(&graph.implementation_conformance)
    );
    let _ = writeln!(out, "direction: down");
    let _ = writeln!(out);

    let mut by_boundary: BTreeMap<Option<String>, Vec<&ComponentNode>> = BTreeMap::new();
    for comp in graph.components.values() {
        by_boundary
            .entry(comp.primary_boundary().map(str::to_string))
            .or_default()
            .push(comp);
    }

    let mut node_d2_path: BTreeMap<String, String> = BTreeMap::new();

    for (boundary_opt, comps) in &by_boundary {
        match boundary_opt {
            Some(boundary) => {
                let b_id = format!("boundary_{}", sanitize_d2_id(boundary));
                let _ = writeln!(out, "{b_id}: \"{boundary}\" {{");
                for comp in comps {
                    let c_id = sanitize_d2_id(&comp.id);
                    write_d2_component(&mut out, report, comp, &c_id, "  ");
                    node_d2_path.insert(comp.id.clone(), format!("{b_id}.{c_id}"));
                }
                let _ = writeln!(out, "}}");
                let _ = writeln!(out);
            }
            None => {
                for comp in comps {
                    let c_id = sanitize_d2_id(&comp.id);
                    write_d2_component(&mut out, report, comp, &c_id, "");
                    node_d2_path.insert(comp.id.clone(), c_id);
                }
                let _ = writeln!(out);
            }
        }
    }

    if !graph.concepts.is_empty() {
        for concept_id in graph.concepts.keys() {
            let cid = format!("concept_{}", sanitize_d2_id(concept_id));
            let _ = writeln!(out, "{cid}: \"{concept_id}\" {{shape: diamond}}");
        }
        let _ = writeln!(out);
    }

    for edge in map_relationships(graph) {
        let src = node_d2_path
            .get(&edge.from)
            .cloned()
            .unwrap_or_else(|| sanitize_d2_id(&edge.from));
        let dst = if edge.kind == RelationshipKind::Owns {
            format!("concept_{}", sanitize_d2_id(&edge.to))
        } else if let Some(path) = node_d2_path.get(&edge.to) {
            path.clone()
        } else {
            let dst = format!("unresolved_{}", sanitize_d2_id(&edge.to));
            let label = format!("{} [unresolved]", edge.to);
            let _ = writeln!(out, "{dst}: {label:?} {{style.stroke-dash: 3}}");
            dst
        };
        let label = format!(
            "{} [{}]{}{}",
            edge.kind.label(),
            map_evidence_origin(edge),
            unresolved_label(edge),
            dependency_knowledge(edge.knowledge.as_ref())
        );
        let style = if relationship_has_finding(report, edge) {
            " {style.stroke: \"#b42318\"}"
        } else {
            ""
        };
        let _ = writeln!(out, "{src} -> {dst}: {label:?}{style}");
    }
    if !report.findings.is_empty() {
        let _ = writeln!(
            out,
            "\nlocus_findings: \"Architectural findings ({})\" {{",
            report.findings.len()
        );
        for (index, finding) in report.findings.iter().take(5).enumerate() {
            let mut label = format!(
                "[{}] {}\n{}",
                finding.severity.as_str(),
                finding.rule.as_str(),
                finding.message
            );
            if let Some(evidence) = finding.evidence.first() {
                let _ = write!(
                    label,
                    "\n{}:{} [{}]",
                    evidence.file, evidence.line, evidence.origin
                );
            }
            let _ = writeln!(out, "  finding_{index}: {label:?}");
        }
        if report.findings.len() > 5 {
            out.push_str("  more: \"See locus check for remaining findings\"\n");
        }
        out.push_str("}\n");
    }

    out
}

fn write_d2_component(
    out: &mut String,
    report: &AnalysisReport,
    component: &ComponentNode,
    id: &str,
    indent: &str,
) {
    let marked = component_has_finding(report, &component.id);
    let mut label = if marked {
        format!("! {}", component.id)
    } else {
        component.id.clone()
    };
    if let Some(kind) = component.primary_kind() {
        let _ = write!(label, " [{kind}]");
    }
    let _ = writeln!(out, "{indent}{id}: {label:?}");
}

/// Render `locus check` analysis output in human-readable form.
pub fn render_check_text(report: &AnalysisReport) -> String {
    let mut out = String::new();
    if let (Some(map), Some(coverage)) = (&report.contract_map, &report.source_coverage) {
        let status = if report.has_any_findings() {
            "rejected"
        } else {
            "accepted"
        };
        let _ = writeln!(out, "Architecture contract {status} ({map})\n");
        let _ = writeln!(out, "Source coverage");
        let _ = writeln!(
            out,
            "  Source files discovered: {}",
            coverage.discovered_files
        );
        let _ = writeln!(
            out,
            "  Explicitly attributed:   {}",
            coverage.attributed_files
        );
        let _ = writeln!(
            out,
            "  Justified exclusions:    {}",
            coverage.excluded_files.len()
        );
        let _ = writeln!(
            out,
            "  Unmapped source files:   {}",
            coverage.unmapped_files
        );
        if !coverage.excluded_files.is_empty() {
            let _ = writeln!(out, "\nExcluded source files");
            for exclusion in &coverage.excluded_files {
                let _ = writeln!(out, "  {} — {}", exclusion.file, exclusion.reason);
            }
        }
        out.push('\n');
    }
    write_dependency_coverage(&mut out, &report.dependency_coverage, "");
    let _ = writeln!(out, "Architectural findings: {}", report.findings.len());

    if !report.findings.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Finding Details");
        for finding in &report.findings {
            let _ = writeln!(
                out,
                "  [{}] {} ({}): {}",
                finding.severity.as_str(),
                finding.rule.as_str(),
                finding.subject,
                finding.message
            );
            for ev in &finding.evidence {
                let location = if ev.line == 0 {
                    ev.file.clone()
                } else {
                    format!("{}:{}", ev.file, ev.line)
                };
                let _ = writeln!(out, "    - {location} [{}] {}", ev.origin, ev.declaration);
            }
        }
    }

    if !report.unverified_constraints.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Declared constraints for review");
        for c in &report.unverified_constraints {
            let _ = writeln!(
                out,
                "  - [{}] {} ({}) [{}]",
                c.scope, c.description, c.source, c.verification_status
            );
        }
    }

    let _ = writeln!(
        out,
        "\nOverall implementation conformance: {}",
        human_conformance(&report.implementation_conformance)
    );
    out
}

fn write_attribution_review(out: &mut String, files: &[UnanchoredFile], limit: usize) {
    if files.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "\nAttribution review · {} unanchored files with cross-file references",
        files.len()
    );
    out.push_str("Each candidate connects a mapped component and an unanchored source scope. Review the example before declaring a role.\n");
    for file in files.iter().take(limit) {
        let example = &file.example;
        let component = example
            .reference
            .subject
            .as_deref()
            .or(example.reference.target.as_deref())
            .unwrap_or("unattributed");
        let _ = writeln!(
            out,
            "  {} · {} references involving mapped components\n    {}:{} → {}:{} ({}, {})",
            file.file,
            file.references,
            example.reference.file,
            example.reference.line,
            example.definition.file,
            example.definition.line,
            component,
            example.resolved_path,
        );
    }
    if files.len() > limit {
        let _ = writeln!(out, "  {} more files in locus observe", files.len() - limit);
    }
}

/// Render `locus check` analysis output as deterministic pretty JSON.
pub fn render_check_json(report: &AnalysisReport) -> Result<String> {
    Ok(serde_json::to_string_pretty(report)?)
}

/// Render a work unit's placement state and latest revision.
pub fn render_work_status_text(id: &str, state: &str, revision: Option<u32>) -> String {
    let revision = revision.map_or_else(String::new, |number| format!(" (revision {number})"));
    format!("Work {id}: {state}{revision}\n")
}

/// Render a work unit's placement state for harnesses.
pub fn render_work_status_json(
    id: &str,
    state: &str,
    revision: Option<u32>,
    after_implementation: bool,
) -> Result<String> {
    #[derive(serde::Serialize)]
    struct Status<'a> {
        work: &'a str,
        state: &'a str,
        revision: Option<u32>,
        after_implementation: bool,
    }
    Ok(serde_json::to_string_pretty(&Status {
        work: id,
        state,
        revision,
        after_implementation,
    })?)
}

/// Render one placement revision after the first, as completion lists it.
pub fn render_amendment_text(revision: u32, reason: &str, after_implementation: bool) -> String {
    let when = if after_implementation {
        "after implementation had started"
    } else {
        "before implementation"
    };
    format!("Placement revision {revision} amended {when}: {reason}")
}

/// Render one policy change that a completion recorded.
pub fn render_policy_change_text(change: &str, reason: &str) -> String {
    format!("Policy change: {change} ({reason})")
}

/// Render an invalid proposal operation with any conflicting baseline declarations.
pub fn render_proposal_issue_text(issue: &ProposalIssue) -> String {
    let mut out = format!(
        "Proposal rejected [{}] {}: {}\n",
        issue.code, issue.operation, issue.message
    );
    for evidence in &issue.evidence {
        let _ = writeln!(
            out,
            "  {}:{} {}",
            evidence.file, evidence.line, evidence.declaration
        );
    }
    out
}

/// Render the intended changes and projected rule findings.
pub fn render_evaluation_text(evaluation: &Evaluation) -> String {
    let mut out = format!("Proposal: {}\n", evaluation.intent);
    if !evaluation.rationale.is_empty() {
        let _ = writeln!(out, "Rationale: {}", evaluation.rationale.trim());
    }
    write_skills(&mut out, &evaluation.skills, true);
    if let Some(declarations) = &evaluation.declaration_delta {
        write_changes(&mut out, "Intended semantic", &evaluation.intended);
        write_changes(&mut out, "Intended declaration", declarations);
        out.push_str(
            "Projected changes are unverified. Structural witnesses come from the baseline.\n",
        );
        write_effective_scope(
            &mut out,
            evaluation.baseline.observation_scope.as_ref(),
            "Baseline ",
        );
    } else {
        write_changes(&mut out, "Intended", &evaluation.intended);
    }
    let _ = writeln!(
        out,
        "\nBaseline findings: {}\nProjected analysis",
        evaluation.baseline_analysis.findings.len()
    );
    out.push_str(&render_check_text(&evaluation.analysis));
    out
}

/// Render the changes planned and observed in the architecture.
pub fn render_comparison_text(comparison: &Comparison) -> String {
    let mut out = String::new();
    let semantic = if comparison.declaration_delta.is_some() {
        " semantic"
    } else {
        ""
    };
    for (label, changes) in [
        ("Intended", &comparison.intended),
        ("Actual", &comparison.actual),
        ("Realized", &comparison.realized),
        ("Missing", &comparison.missing),
        ("Unexpected", &comparison.unexpected),
    ] {
        write_changes(&mut out, &format!("{label}{semantic}"), changes);
    }
    if let Some(delta) = &comparison.declaration_delta {
        for (label, changes) in [
            ("Intended declaration", &delta.intended),
            ("Actual declaration", &delta.actual),
            ("Realized declaration", &delta.realized),
            ("Missing declaration", &delta.missing),
            ("Unexpected declaration", &delta.unexpected),
        ] {
            write_changes(&mut out, label, changes);
        }
    }
    if let Some(delta) = &comparison.evidence_delta {
        let _ = writeln!(out, "Actual evidence changes ({})", delta.len());
        for change in delta {
            let _ = writeln!(out, "  {}", change.label());
        }
        write_effective_scope(
            &mut out,
            comparison.baseline_observation_scope.as_ref(),
            "Baseline ",
        );
        write_effective_scope(
            &mut out,
            comparison.actual_observation_scope.as_ref(),
            "Actual ",
        );
    }
    let _ = writeln!(
        out,
        "Effective mismatches ({})",
        comparison.effective_mismatches.len()
    );
    for mismatch in &comparison.effective_mismatches {
        let _ = writeln!(
            out,
            "  {}: projected {:?}, actual {:?}",
            mismatch.subject, mismatch.projected, mismatch.actual
        );
    }
    if comparison.incomplete {
        let _ = writeln!(
            out,
            "Comparison incomplete because a source graph has invalid annotations."
        );
    }
    let _ = writeln!(out, "Observation mode: {}", comparison.observation_mode);
    let _ = writeln!(
        out,
        "Overall implementation conformance: {}",
        human_conformance(&comparison.implementation_conformance)
    );
    out
}

fn write_changes(out: &mut String, title: &str, changes: &[GraphChange]) {
    let _ = writeln!(out, "{title} changes ({})", changes.len());
    for change in changes {
        let _ = writeln!(out, "  {}", change.label());
    }
}

/// Render `locus context` retrieval output in human-readable form.
pub fn render_context_text(ctx: &ContextResult) -> String {
    let mut out = String::new();
    write_dependency_coverage(&mut out, &ctx.dependency_coverage, "");

    if !ctx.matched {
        let _ = writeln!(
            out,
            "No architectural match found for query: \"{}\"",
            ctx.query
        );
        let _ = writeln!(out);
        if !ctx.available_boundaries.is_empty() {
            let _ = writeln!(
                out,
                "Available boundaries: {}",
                ctx.available_boundaries.join(", ")
            );
        }
        if !ctx.available_components.is_empty() {
            let _ = writeln!(out, "Available components:");
            for comp in &ctx.available_components {
                let _ = writeln!(out, "  {comp}");
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "Observation mode: {}", ctx.observation_mode);
        write_effective_scope(&mut out, ctx.observation_scope.as_ref(), "");
        let _ = writeln!(
            out,
            "Overall implementation conformance: {}",
            human_conformance(&ctx.implementation_conformance)
        );
        return out;
    }

    if !ctx.exact_matches.is_empty() {
        let namespaces: Vec<_> = ctx.exact_matches.iter().map(|kind| kind.label()).collect();
        let _ = writeln!(
            out,
            "Exact ID '{}' ({})",
            ctx.query.trim(),
            namespaces.join(", ")
        );
    }
    let _ = writeln!(out, "Relevant components:");
    for comp in &ctx.relevant_components {
        let boundary = comp.boundary.as_deref().unwrap_or("unassigned");
        let kind_part = comp
            .kind
            .as_deref()
            .map(|k| format!(", kind={k}"))
            .unwrap_or_default();
        let desc_part = comp
            .description
            .as_deref()
            .map(|d| format!(" — {d}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {} [{} | boundary={}{}]{desc_part}",
            comp.id, comp.match_reason, boundary, kind_part
        );
    }
    if ctx.omitted_components > 0 {
        let _ = writeln!(
            out,
            "  {} additional candidate components omitted",
            ctx.omitted_components
        );
    }

    if !ctx.canonical_ownership.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Canonical ownership:");
        for own in &ctx.canonical_ownership {
            let _ = writeln!(out, "  {} -> {}", own.concept, own.owners.join(", "));
        }
    }

    if !ctx.existing_responsibilities.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Existing responsibilities:");
        for resp in &ctx.existing_responsibilities {
            let _ = writeln!(out, "  [{}] {}", resp.component, resp.responsibility);
        }
    }

    if !ctx.existing_contracts.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Existing contracts:");
        for contract in &ctx.existing_contracts {
            let impls = if contract.implemented_by.is_empty() {
                "none".to_string()
            } else {
                contract.implemented_by.join(", ")
            };
            let _ = writeln!(out, "  {} (implemented by: {})", contract.contract, impls);
        }
    }

    if !ctx.relationships.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Relationships:");
        for rel in &ctx.relationships {
            let status = if rel.resolved { "" } else { " [unresolved]" };
            let support = dependency_support(rel.evidence.as_ref());
            let knowledge = dependency_knowledge(rel.knowledge.as_ref());
            let _ = writeln!(
                out,
                "  {} --({})--> {}{}{support}{knowledge}",
                rel.from, rel.kind, rel.to, status
            );
        }
    }

    if !ctx.relevant_constraints.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Relevant constraints:");
        for c in &ctx.relevant_constraints {
            let status = if c.mechanically_verified {
                "checked against the modeled graph"
            } else {
                "not mechanically verified"
            };
            let _ = writeln!(
                out,
                "  [{}] {} ({}, {})",
                c.scope, c.constraint, c.source, status
            );
        }
    }

    write_skills(&mut out, &ctx.skills, true);
    if !ctx.known_findings.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Known architectural findings:");
        for f in &ctx.known_findings {
            let _ = writeln!(
                out,
                "  [{}] {} ({}): {}",
                f.severity.as_str(),
                f.rule.as_str(),
                f.subject,
                f.message
            );
        }
    }

    if !ctx.source_locations.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Relevant source locations:");
        for loc in &ctx.source_locations {
            let _ = writeln!(
                out,
                "  {}: {}:{}-{}",
                loc.component, loc.file, loc.line_start, loc.line_end
            );
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "Observation mode: {}", ctx.observation_mode);
    write_effective_scope(&mut out, ctx.observation_scope.as_ref(), "");
    let _ = writeln!(
        out,
        "Overall implementation conformance: {}",
        human_conformance(&ctx.implementation_conformance)
    );

    out
}

/// Render `locus context` output as deterministic pretty JSON.
pub fn render_context_json(ctx: &ContextResult) -> Result<String> {
    Ok(serde_json::to_string_pretty(ctx)?)
}

fn sanitize_d2_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn human_conformance(raw: &str) -> String {
    if raw == "not_independently_verified" {
        "unverified".to_string()
    } else {
        raw.replace('_', " ")
    }
}

//! @locus component: locus.procedural
//! @locus boundary: analysis
//! @locus responsibility: Discover project skills and validate their applicability, assumptions, and evidence references.
//! @locus depends: locus.analysis
//! @locus depends: locus.config
//! @locus depends: locus.graph

use crate::analysis::{AnalysisReport, BoundSkill, Finding, FindingRule, Severity};
use crate::config::{BUNDLED_SKILLS_DIR, SkillConfig};
use crate::graph::ArchitecturalGraph;
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub(crate) fn check_skills(
    root: &Path,
    config_source: &Path,
    config: &SkillConfig,
    graph: &ArchitecturalGraph,
    report: &mut AnalysisReport,
) -> Result<()> {
    let root = root.canonicalize().context("Cannot resolve project root")?;
    let mut discovered = BTreeMap::new();
    for directory in &config.roots {
        let path = root.join(directory);
        match path.canonicalize() {
            Ok(path) => {
                ensure!(
                    path.starts_with(&root),
                    "Skill root is outside the project: {}",
                    directory.display()
                );
                discover(&root, &path, &mut discovered)?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Cannot resolve skill root {}", directory.display()));
            }
        }
    }

    let mut unsupported = BTreeSet::new();
    if (!discovered.is_empty() || !config.bindings.is_empty())
        && !config.bindings.iter().any(|binding| binding.required)
    {
        finding(
            report,
            FindingRule::MissingSkill,
            "project",
            None,
            "Bind at least one discovered skill as required in [[skills.bindings]]".into(),
        );
    }
    for (skill, evidence) in &config.evidence {
        if discovered.contains_key(skill) {
            let missing: Vec<_> = evidence
                .iter()
                .filter(|file| project_artifact(&root, file).is_none())
                .collect();
            if evidence.is_empty() || !missing.is_empty() {
                unsupported.insert(skill);
                let message = if evidence.is_empty() {
                    "Empirical skill has no evidence references".into()
                } else {
                    format!(
                        "Evidence files missing, empty, or outside the project: {}",
                        missing
                            .iter()
                            .map(|file| file.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                finding(
                    report,
                    FindingRule::UnsupportedSkill,
                    skill,
                    config
                        .bindings
                        .iter()
                        .filter(|binding| binding.skill == *skill)
                        .map(|binding| binding.component.as_str()),
                    message,
                );
            }
        } else if !config
            .bindings
            .iter()
            .any(|binding| binding.skill == *skill)
        {
            finding(
                report,
                FindingRule::MissingSkill,
                skill,
                None,
                "Evidence names a skill that was not discovered".into(),
            );
        }
    }

    for binding in &config.bindings {
        let skill = &binding.skill;
        let component = binding.component.as_str();
        let location = Some(component);
        let Some(file) = discovered.get(skill) else {
            finding(
                report,
                FindingRule::MissingSkill,
                skill,
                location,
                format!("No available SKILL.md for {component}"),
            );
            continue;
        };
        let Some(node) = graph.components.get(component) else {
            finding(
                report,
                FindingRule::StaleSkill,
                skill,
                location,
                format!("Bound component {component} is absent"),
            );
            continue;
        };
        let missing: Vec<_> = binding
            .requires_dependencies
            .iter()
            .filter(|target| {
                !graph.components.contains_key(*target)
                    || !node.depends.iter().any(|edge| edge.value == **target)
            })
            .cloned()
            .collect();
        if !missing.is_empty() {
            finding(
                report,
                FindingRule::StaleSkill,
                skill,
                location,
                format!(
                    "{component} no longer declares dependencies on {}",
                    missing.join(", ")
                ),
            );
        } else if !unsupported.contains(skill) {
            report.skills.push(BoundSkill {
                binding: binding.clone(),
                file: file.clone(),
                declared_in: config_source.to_path_buf(),
                evidence: config.evidence.get(skill).cloned().unwrap_or_default(),
            });
        }
    }

    for (skill, file) in discovered {
        if !config.bindings.iter().any(|binding| binding.skill == skill) {
            finding(
                report,
                FindingRule::UnboundSkill,
                &skill,
                None,
                format!("{} has no component binding", file.display()),
            );
        }
    }
    Ok(())
}

fn discover(root: &Path, directory: &Path, skills: &mut BTreeMap<String, PathBuf>) -> Result<()> {
    let bundled_suite = root.join(BUNDLED_SKILLS_DIR);
    let mut entries = fs::read_dir(directory)
        .with_context(|| format!("Cannot read skill directory {}", directory.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if path != bundled_suite {
                discover(root, &path, skills)?;
            }
        } else if kind.is_file() && entry.file_name() == "SKILL.md" {
            let id = directory
                .file_name()
                .and_then(|name| name.to_str())
                .context("Skill directory needs a UTF-8 name")?;
            let file = path.strip_prefix(root)?.to_path_buf();
            if fs::read_to_string(&path)
                .with_context(|| format!("Cannot read skill {}", file.display()))?
                .trim()
                .is_empty()
            {
                continue;
            }
            if let Some(previous) = skills.insert(id.into(), file.clone()) {
                ensure!(
                    previous == file,
                    "Skill ID '{id}' is ambiguous: {} and {}",
                    previous.display(),
                    file.display()
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn project_artifact(root: &Path, file: &Path) -> Option<PathBuf> {
    if file.is_absolute() {
        return None;
    }
    let path = root.join(file).canonicalize().ok()?;
    (path.starts_with(root)
        && fs::metadata(&path).is_ok_and(|metadata| metadata.is_file() && metadata.len() != 0))
    .then_some(path)
}

pub(crate) fn finding<'a>(
    report: &mut AnalysisReport,
    rule: FindingRule,
    skill: &str,
    components: impl IntoIterator<Item = &'a str>,
    message: String,
) {
    *report
        .finding_counts
        .skill_findings
        .entry(rule)
        .or_default() += 1;
    report.findings.push(Finding {
        rule,
        severity: Severity::Error,
        subject: skill.into(),
        concept: None,
        components: components.into_iter().map(str::to_owned).collect(),
        message,
        evidence: Vec::new(),
    });
}

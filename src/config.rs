//! @locus component: locus.config
//! @locus description: Parses and validates project scan settings and explicit architectural policy configurations.
//! @locus responsibility: Load project configuration from locus.toml or provide minimal defaults.
//! @locus responsibility: Represent explicit boundary rules and natural-language architectural constraints.
//! @locus owns: locus.policy_configuration
//! @locus boundary: policy

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// File discovery settings for scanning source annotations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanConfig {
    #[serde(default = "default_include")]
    pub include: Vec<String>,
    #[serde(default = "default_exclude")]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub comment_prefixes: Option<Vec<String>>,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            include: default_include(),
            exclude: default_exclude(),
            comment_prefixes: None,
        }
    }
}

fn default_include() -> Vec<String> {
    vec!["**".to_string()]
}

fn default_exclude() -> Vec<String> {
    vec![
        "target/**".to_string(),
        ".git/**".to_string(),
        "node_modules/**".to_string(),
        "vendor/**".to_string(),
        ".venv/**".to_string(),
        "dist/**".to_string(),
        "build/**".to_string(),
    ]
}

/// Deterministic architectural boundary rules enforced by `locus check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PolicyRule {
    ForbidDependency {
        from_boundary: String,
        to_boundary: String,
        #[serde(default)]
        reason: Option<String>,
    },
    AllowOnlyDependencies {
        from_boundary: String,
        allowed_boundaries: Vec<String>,
        #[serde(default)]
        reason: Option<String>,
    },
    /// Freeze the exact directed component pairs across the selected boundaries.
    DependencyRatchet {
        from_boundary: String,
        to_boundary: String,
        baseline: Vec<DependencyPair>,
        #[serde(default)]
        reason: Option<String>,
    },
}

/// Identity of a directed component dependency.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyPair {
    pub from: String,
    pub to: String,
}

/// How a dependency claim was established, independent of evidence format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyOrigin {
    #[default]
    Unspecified,
    Observed,
    Inferred,
}

impl DependencyOrigin {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::Observed => "observed",
            Self::Inferred => "inferred",
        }
    }
}

/// Whether a decision explicitly endorses the relationship.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Endorsement {
    #[default]
    Unreviewed,
    Endorsed,
}

impl Endorsement {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unreviewed => "unreviewed",
            Self::Endorsed => "endorsed",
        }
    }
}

/// Assessment of a dependency without granting or removing permission.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyKnowledge {
    #[serde(default)]
    pub origin: DependencyOrigin,
    #[serde(default)]
    pub endorsement: Endorsement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
}

/// Authored assessment of an existing or observed dependency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyRecord {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub origin: DependencyOrigin,
    #[serde(default)]
    pub endorsement: Endorsement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
}

impl DependencyRecord {
    pub(crate) fn knowledge(&self) -> DependencyKnowledge {
        DependencyKnowledge {
            origin: self.origin,
            endorsement: self.endorsement,
            decision: self.decision.clone(),
        }
    }
}

/// Completeness of dependency knowledge within a named scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyCoverageStatus {
    Complete,
    Partial,
    #[default]
    Unverified,
}

impl DependencyCoverageStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Unverified => "unverified",
        }
    }
}

/// Bounded dependency coverage claim and its recorded basis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DependencyCoverage {
    pub status: DependencyCoverageStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

/// Natural-language architectural constraints stored as context for agents.
///
/// These are surfaced for review alongside the graph findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyConstraint {
    #[serde(default)]
    pub boundary: Option<String>,
    #[serde(default)]
    pub component: Option<String>,
    pub description: String,
}

/// Project defaults and attribution notes for the Rust observer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationConfig {
    /// Project-relative Rust crate root used by graph commands by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rust_entry: Option<PathBuf>,
    /// Canonical Rust item paths mapped to the reason their component attribution is unresolved.
    #[serde(default)]
    pub ambiguous_items: BTreeMap<String, String>,
}

impl ObservationConfig {
    fn is_empty(&self) -> bool {
        self.rust_entry.is_none() && self.ambiguous_items.is_empty()
    }
}

/// Complete project configuration loaded from `locus.toml` or defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default)]
    pub scan: ScanConfig,
    #[serde(default)]
    pub rules: Vec<PolicyRule>,
    #[serde(default)]
    pub constraints: Vec<PolicyConstraint>,
    /// Dependency provenance and decisions that do not alter the graph or its enforcement.
    #[serde(default, rename = "dependency", skip_serializing_if = "Vec::is_empty")]
    pub dependency_records: Vec<DependencyRecord>,
    /// Authored dependency coverage claim, separate from file attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency_coverage: Option<DependencyCoverage>,
    /// Review notes used when interpreting structural witnesses.
    #[serde(default, skip_serializing_if = "ObservationConfig::is_empty")]
    pub observation: ObservationConfig,
    /// An authored architecture and its explicit first-party source scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<ContractConfig>,
    /// Project-local procedural knowledge and its architectural applicability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<SkillConfig>,
    /// Explicit exception to the default learning requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning: Option<LearningConfig>,
}

/// Configuration for the work-unit learning obligation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LearningConfig {
    /// Use false to disable the learning loop for this project.
    pub enabled: bool,
    /// Justification required when learning is disabled.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// Additional project-relative files or directories whose changes require reconciliation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<PathBuf>,
}

impl Default for LearningConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            reason: String::new(),
            track: Vec::new(),
        }
    }
}

/// Explicit discovery scope, applicability, and empirical evidence for skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkillConfig {
    /// Project-relative directories containing skill packages.
    pub roots: Vec<PathBuf>,
    /// Component and activity assignments for discovered skills.
    #[serde(default)]
    pub bindings: Vec<SkillBinding>,
    /// Empirical skill IDs and the project-relative artifacts supporting them.
    #[serde(default)]
    pub evidence: BTreeMap<String, Vec<PathBuf>>,
}

impl Default for SkillConfig {
    fn default() -> Self {
        Self {
            roots: vec![".agents/skills".into(), "skills".into()],
            bindings: Vec::new(),
            evidence: BTreeMap::new(),
        }
    }
}

/// Project-relative installation path of the portable Locus skill suite.
pub const BUNDLED_SKILLS_DIR: &str = ".agents/skills/locus-suite";

/// Applicability and assumptions declared for one skill on one component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillBinding {
    /// Declared architectural component ID.
    pub component: String,
    /// Skill package directory name.
    pub skill: String,
    /// Activities for which the procedure applies.
    pub applies_to: Vec<String>,
    /// Whether the procedure is mandatory for the named activities.
    #[serde(default)]
    pub required: bool,
    /// Direct dependencies that must exist on the bound component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_dependencies: Vec<String>,
}

/// Inputs to annotation-first contract checking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractConfig {
    /// Project-relative file containing architecture annotations.
    pub map: String,
    /// Project-relative globs for first-party source files.
    pub sources: Vec<String>,
    /// Explicit exclusions with a reason for each pattern.
    #[serde(default)]
    pub exclusions: BTreeMap<String, String>,
}

impl ProjectConfig {
    /// Whether checks and proposal closeout enforce the procedural contract.
    pub fn learning_enabled(&self) -> bool {
        self.learning.as_ref().map_or(
            self.contract.is_some() || self.skills.is_some(),
            |learning| learning.enabled,
        )
    }

    /// Load configuration from an explicit override file, `<root>/locus.toml`, or defaults.
    pub fn load(root: &Path, config_override: Option<&Path>) -> Result<Self> {
        Self::load_with_source(root, config_override).map(|(config, _)| config)
    }

    /// Load the effective settings and their configuration file, or `None` for defaults.
    ///
    /// # Errors
    /// Returns an error if a selected configuration cannot be read, parsed, or validated.
    pub fn load_with_source(
        root: &Path,
        config_override: Option<&Path>,
    ) -> Result<(Self, Option<PathBuf>)> {
        let config_path: Option<PathBuf> = match config_override {
            Some(path) => {
                if path.exists() {
                    Some(path.to_path_buf())
                } else {
                    let joined = root.join(path);
                    if joined.exists() {
                        Some(joined)
                    } else {
                        bail!("Configuration file not found: {}", path.display());
                    }
                }
            }
            None => {
                let candidate = root.join("locus.toml");
                if candidate.exists() {
                    Some(candidate)
                } else {
                    None
                }
            }
        };

        let config = match &config_path {
            Some(path) => {
                let raw = fs::read_to_string(path).with_context(|| {
                    format!("Failed to read configuration file {}", path.display())
                })?;
                toml::from_str::<ProjectConfig>(&raw).with_context(|| {
                    format!("Failed to parse TOML configuration {}", path.display())
                })?
            }
            None => ProjectConfig::default(),
        };

        config.validate()?;
        Ok((config, config_path))
    }

    fn validate(&self) -> Result<()> {
        let mut dependencies = BTreeSet::new();
        for record in &self.dependency_records {
            ensure!(
                !record.from.trim().is_empty() && !record.to.trim().is_empty(),
                "A dependency assessment requires nonempty from and to component IDs"
            );
            ensure!(
                dependencies.insert((&record.from, &record.to)),
                "Duplicate dependency assessment for {} -> {}",
                record.from,
                record.to
            );
            let has_decision = record
                .decision
                .as_deref()
                .is_some_and(|decision| !decision.trim().is_empty());
            ensure!(
                match record.endorsement {
                    Endorsement::Endorsed => has_decision,
                    Endorsement::Unreviewed => record.decision.is_none(),
                },
                "Dependency {} -> {} requires an explicit decision reference for endorsement",
                record.from,
                record.to
            );
        }
        if let Some(coverage) = &self.dependency_coverage {
            ensure!(
                coverage.status == DependencyCoverageStatus::Unverified
                    || coverage
                        .scope
                        .as_deref()
                        .is_some_and(|scope| !scope.trim().is_empty()),
                "Partial and complete dependency coverage require a named scope"
            );
            ensure!(
                coverage.status != DependencyCoverageStatus::Complete
                    || coverage
                        .evidence
                        .as_deref()
                        .is_some_and(|evidence| !evidence.trim().is_empty()),
                "Complete dependency coverage requires an evidence reference"
            );
        }
        if let Some(learning) = &self.learning {
            ensure!(
                learning.enabled || !learning.reason.trim().is_empty(),
                "Disabling [learning] requires a nonempty reason"
            );
            ensure!(
                learning
                    .track
                    .iter()
                    .all(|path| relative_pattern(&path.to_string_lossy())),
                "Learning track entries must be project-relative paths"
            );
        }
        if let Some(skills) = &self.skills
            && self.learning_enabled()
        {
            ensure!(
                !skills.roots.is_empty()
                    && skills
                        .roots
                        .iter()
                        .chain(skills.evidence.values().flatten())
                        .all(|path| relative_pattern(&path.to_string_lossy())),
                "Skill roots and evidence must be project-relative paths"
            );
            for binding in &skills.bindings {
                ensure!(
                    !binding.skill.trim().is_empty()
                        && !binding.component.trim().is_empty()
                        && !binding.applies_to.is_empty()
                        && binding
                            .applies_to
                            .iter()
                            .all(|name| !name.trim().is_empty()),
                    "Skill binding '{}' requires a component, a skill ID, and named activities",
                    binding.skill
                );
            }
        }
        if let Some(contract) = &self.contract {
            ensure!(
                relative_pattern(&contract.map),
                "L008 Contract map must be a project-relative file"
            );
            ensure!(
                !contract.sources.is_empty()
                    && contract
                        .sources
                        .iter()
                        .all(|source| relative_pattern(source)),
                "L008 Contract requires explicit project-relative source patterns"
            );
            for (pattern, reason) in &contract.exclusions {
                ensure!(
                    relative_pattern(pattern) && !reason.trim().is_empty(),
                    "L008 Source exclusion '{pattern}' requires a project-relative pattern and a justification"
                );
            }
        }
        for (item, reason) in &self.observation.ambiguous_items {
            if !item.starts_with("crate::") || reason.trim().is_empty() {
                bail!(
                    "Ambiguous observation item '{item}' requires a crate-qualified item and a reason"
                );
            }
        }
        for (idx, rule) in self.rules.iter().enumerate() {
            match rule {
                PolicyRule::ForbidDependency {
                    from_boundary,
                    to_boundary,
                    ..
                } => {
                    if from_boundary.trim().is_empty() || to_boundary.trim().is_empty() {
                        bail!(
                            "Rule #{idx} (forbid_dependency) requires non-empty from_boundary and to_boundary"
                        );
                    }
                }
                PolicyRule::AllowOnlyDependencies { from_boundary, .. } => {
                    if from_boundary.trim().is_empty() {
                        bail!(
                            "Rule #{idx} (allow_only_dependencies) requires non-empty from_boundary"
                        );
                    }
                }
                PolicyRule::DependencyRatchet {
                    from_boundary,
                    to_boundary,
                    baseline,
                    ..
                } => {
                    ensure!(
                        !from_boundary.trim().is_empty() && !to_boundary.trim().is_empty(),
                        "Rule #{idx} (dependency_ratchet) requires nonempty boundary IDs"
                    );
                    let mut pairs = BTreeSet::new();
                    for pair in baseline {
                        ensure!(
                            !pair.from.trim().is_empty()
                                && !pair.to.trim().is_empty()
                                && pairs.insert(pair),
                            "Rule #{idx} (dependency_ratchet) requires distinct, nonempty component pairs"
                        );
                    }
                }
            }
        }
        for (idx, constraint) in self.constraints.iter().enumerate() {
            if constraint.description.trim().is_empty() {
                bail!("Constraint #{idx} requires a non-empty description");
            }
        }
        Ok(())
    }
}

fn relative_pattern(path: &str) -> bool {
    !path.trim().is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// Normalize relative path separators to forward slashes without leading `./`.
pub fn normalize_rel_path(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    replaced
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_string()
}

/// Match a normalized relative path against a deterministic glob pattern (`**`, `*`, `?`).
pub fn matches_glob(pattern: &str, rel_path: &str) -> bool {
    let norm_pattern = normalize_rel_path(pattern);
    let norm_path = normalize_rel_path(rel_path);

    if norm_pattern.is_empty() {
        return norm_path.is_empty();
    }

    let pat_segs: Vec<&str> = norm_pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = norm_path.split('/').filter(|s| !s.is_empty()).collect();

    match_segments(&pat_segs, &path_segs)
}

/// Determine whether a directory can be safely pruned during traversal based on exclude globs.
pub fn is_dir_excluded(exclude_patterns: &[String], dir_rel_path: &str) -> bool {
    let norm_dir = normalize_rel_path(dir_rel_path);
    if norm_dir.is_empty() {
        return false;
    }
    let probe = format!("{norm_dir}/__locus_dir_probe__");
    exclude_patterns.iter().any(|pattern| {
        let norm_pat = normalize_rel_path(pattern);
        (norm_pat == "**" || norm_pat.ends_with("/**")) && matches_glob(&norm_pat, &probe)
    })
}

fn match_segments(pat_segs: &[&str], path_segs: &[&str]) -> bool {
    if pat_segs.is_empty() {
        return path_segs.is_empty();
    }

    if pat_segs[0] == "**" {
        let mut next_pi = 1;
        while next_pi < pat_segs.len() && pat_segs[next_pi] == "**" {
            next_pi += 1;
        }
        if next_pi == pat_segs.len() {
            return !path_segs.is_empty();
        }
        for split in 0..=path_segs.len() {
            if match_segments(&pat_segs[next_pi..], &path_segs[split..]) {
                return true;
            }
        }
        return false;
    }

    if path_segs.is_empty() {
        return false;
    }

    match_segment_chars(pat_segs[0], path_segs[0])
        && match_segments(&pat_segs[1..], &path_segs[1..])
}

fn match_segment_chars(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }

    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matching_covers_recursive_and_single_segments() {
        assert!(matches_glob("**", "main.rs"));
        assert!(matches_glob("**", "src/a/b.rs"));
        assert!(matches_glob("src/**", "src/main.rs"));
        assert!(matches_glob("src/**", "src/nested/mod.rs"));
        assert!(!matches_glob("src/**", "src_other/main.rs"));
        assert!(matches_glob("**/*.rs", "main.rs"));
        assert!(matches_glob("**/*.rs", "src/nested/mod.rs"));
        assert!(!matches_glob("**/*.rs", "src/nested/mod.py"));
        assert!(matches_glob("src/*", "src/main.rs"));
        assert!(!matches_glob("src/*", "src/nested/mod.rs"));
        assert!(matches_glob("a?c.ts", "abc.ts"));
        assert!(!matches_glob("a?c.ts", "abbc.ts"));
    }

    #[test]
    fn directory_pruning_respects_trailing_recursive_excludes() {
        let excludes = vec!["target/**".to_string(), "src/*".to_string()];
        assert!(is_dir_excluded(&excludes, "target"));
        assert!(is_dir_excluded(&excludes, "target/debug"));
        assert!(!is_dir_excluded(&excludes, "src"));
        assert!(!is_dir_excluded(&excludes, "src/nested"));
    }
}

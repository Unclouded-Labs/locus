//! @locus component: locus.facts
//! Shared provenance for structural witnesses and the source scope that produced them.

use super::Provenance;
use serde::{Deserialize, Serialize};

/// A source point identifying a definition or an annotation anchor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePoint {
    /// Path relative to the project root.
    pub file: String,
    /// One-based source line.
    pub line: usize,
}

/// The bounded structural capability that produced an observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// A Rust syntax path naming an indexed item in the selected crate.
    SymbolReference,
}

/// Source witness for a resolved Rust reference and its available architectural anchors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolEvidence {
    /// The structural capability used to obtain this evidence.
    pub kind: EvidenceKind,
    /// Identifier of the resolved base item.
    pub symbol: String,
    /// Syntactic reference path, which can also name an associated member.
    pub reference_path: String,
    /// Canonical Rust item containing the reference when it is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_item: Option<String>,
    /// Resolved item path, excluding any associated member.
    pub resolved_path: String,
    /// One-based column of the start of the reference path.
    pub column: usize,
    /// Provenance of the reference in the observing component.
    #[serde(flatten)]
    pub reference: Provenance,
    /// Where the named item is defined.
    pub definition: SourcePoint,
    /// Annotation anchoring the referencing source scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_anchor: Option<SourcePoint>,
    /// Annotation anchoring the defining source scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anchor: Option<SourcePoint>,
}

/// Candidate component identity and the annotation that supplies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributionCandidate {
    /// Component ID supplied by the annotation.
    pub component: String,
    /// Location of that annotation.
    pub anchor: SourcePoint,
}

/// Why a resolved structural witness remains outside effective dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedReason {
    /// The containing or defining scope has conflicting component anchors.
    AmbiguousAnchors,
    /// A reviewed item has unresolved architectural attribution.
    ReviewedAttribution,
    /// The pair has a declared contract relationship and needs separate interpretation.
    ContractInterpretation,
}

impl UnresolvedReason {
    /// Human-readable reason for retaining the witness separately.
    pub fn label(self) -> &'static str {
        match self {
            Self::AmbiguousAnchors => "ambiguous component anchors",
            Self::ReviewedAttribution => "reviewed attribution ambiguity",
            Self::ContractInterpretation => "contract interpretation pending",
        }
    }
}

/// Resolved structural evidence whose architectural dependency is not established.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedEvidence {
    /// Resolved structural witness at the actual usage site.
    pub witness: SymbolEvidence,
    /// Candidate source component anchors.
    pub subject_candidates: Vec<AttributionCandidate>,
    /// Candidate target component anchors.
    pub target_candidates: Vec<AttributionCandidate>,
    /// Reason the witness is held outside effective-edge construction.
    pub reason: UnresolvedReason,
    /// Explanation of the conflict or interpretation question.
    pub detail: String,
}

/// One module the observer could not enter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedModule {
    /// Crate-relative module identity.
    pub module: String,
    /// Location of the module declaration or attempted parse.
    pub location: SourcePoint,
    /// Explanation of why the module was not followed.
    pub reason: String,
    /// The module's file, when it exists and the configured scan leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_scan: Option<String>,
}

/// A source usage whose Rust path could not be resolved uniquely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RustPathDiagnostic {
    /// Source location of the usage.
    pub reference: SourcePoint,
    /// One-based column where the path begins.
    pub column: usize,
    /// Path as written in source.
    pub path: String,
    /// Reason the observer held the reference outside the dependency graph.
    pub reason: String,
}

/// Coverage indicators for a single crate traversal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RustCoverage {
    /// Number of successfully examined Rust files.
    pub parsed_files: usize,
    /// Modules omitted for unsupported declarations, scope, or parse failures.
    pub skipped_modules: Vec<SkippedModule>,
    /// Top-level items omitted due to conditional attributes.
    pub skipped_conditional_items: usize,
    /// Paths with a supported binding whose definition was not found.
    pub unresolved_references: usize,
    /// Qualified paths seen by the observer without a supported lexical binding.
    #[serde(default)]
    pub unsupported_qualified_paths: usize,
    /// Resolved paths without explicit architectural anchors at both ends.
    pub unattributed_references: usize,
    /// References resolved between two anchors for the same component.
    #[serde(default)]
    pub same_component_references: usize,
}

/// Resolved cross-file references between a mapped component and an unanchored file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnanchoredFile {
    /// File that lacks an anchor for its end of the example.
    pub file: String,
    /// Number of qualifying references involving this file.
    pub references: usize,
    /// One source-level reference that can be inspected during attribution review.
    pub example: SymbolEvidence,
}

/// Rust source scope and supported observation limits for one run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationScope {
    /// Rust crate root relative to the project.
    pub entry: String,
    /// Limits of the observation capability.
    pub limits: Vec<String>,
    /// Coverage of the selected crate's source traversal.
    pub coverage: RustCoverage,
    /// Usages held back because their Rust name resolution is ambiguous.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ambiguous_references: Vec<RustPathDiagnostic>,
    /// Usages whose candidate path has no supported definition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_paths: Vec<RustPathDiagnostic>,
    /// Files worth reviewing for missing architectural anchors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unanchored_files: Vec<UnanchoredFile>,
    /// Resolved witnesses that did not establish an accepted dependency.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_evidence: Vec<UnresolvedEvidence>,
}

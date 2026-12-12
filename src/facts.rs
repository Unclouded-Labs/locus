//! @locus component: locus.facts
//! @locus description: Normalises extracted annotations into language-independent architectural facts with full source provenance.
//! @locus responsibility: Represent architectural facts independently of source language and comment format.
//! @locus responsibility: Preserve file, line range, origin type, raw declaration, subject, and target provenance for every fact.
//! @locus responsibility: Distinguish annotation and proposal evidence origins.
//! @locus responsibility: Define structural witness provenance and its observation scope.
//! @locus owns: locus.provenance
//! @locus owns: locus.architectural_facts
//! @locus depends: locus.scanner
//! @locus boundary: model

use crate::scanner::ScanOutput;
use serde::{Deserialize, Serialize};

mod structural;
pub use structural::{
    AttributionCandidate, EvidenceKind, ObservationScope, RustCoverage, RustPathDiagnostic,
    SkippedModule, SourcePoint, SymbolEvidence, UnanchoredFile, UnresolvedEvidence,
    UnresolvedReason,
};

/// Origin source for an architectural fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginType {
    Annotation,
    Proposal,
    Structural,
}

impl OriginType {
    pub fn as_str(self) -> &'static str {
        match self {
            OriginType::Annotation => "annotation",
            OriginType::Proposal => "proposal",
            OriginType::Structural => "structural",
        }
    }
}

/// Traceable origin and source location of architectural evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub file: String,
    pub line: usize,
    pub line_end: Option<usize>,
    pub origin: OriginType,
    pub declaration: String,
    pub subject: Option<String>,
    pub target: Option<String>,
}

/// Language-independent architectural fact kind.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FactKind {
    ComponentDeclaration,
    Description(String),
    Responsibility(String),
    Owns(String),
    Depends(String),
    Boundary(String),
    Kind(String),
    Implements(String),
    Constraint(String),
    InvalidAnnotation { message: String },
}

/// Normalized architectural fact with associated provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchitecturalFact {
    pub component: Option<String>,
    pub kind: FactKind,
    pub provenance: Provenance,
}

/// Convert raw scanner output into normalized architectural facts.
pub fn extract_facts(scan: &ScanOutput) -> Vec<ArchitecturalFact> {
    let mut facts = Vec::new();

    for block in &scan.blocks {
        facts.push(ArchitecturalFact {
            component: Some(block.component_id.clone()),
            kind: FactKind::ComponentDeclaration,
            provenance: Provenance {
                file: block.file.clone(),
                line: block.line_start,
                line_end: Some(block.line_end),
                origin: OriginType::Annotation,
                declaration: block.raw_declaration.clone(),
                subject: Some(block.component_id.clone()),
                target: None,
            },
        });

        for entry in &block.entries {
            let (kind, target) = match entry.key.as_str() {
                "description" => (FactKind::Description(entry.value.clone()), None),
                "responsibility" => (FactKind::Responsibility(entry.value.clone()), None),
                "owns" => (
                    FactKind::Owns(entry.value.clone()),
                    Some(entry.value.clone()),
                ),
                "depends" | "external" => (
                    FactKind::Depends(entry.value.clone()),
                    Some(entry.value.clone()),
                ),
                "boundary" => (
                    FactKind::Boundary(entry.value.clone()),
                    Some(entry.value.clone()),
                ),
                "kind" => (
                    FactKind::Kind(entry.value.clone()),
                    Some(entry.value.clone()),
                ),
                "implements" => (
                    FactKind::Implements(entry.value.clone()),
                    Some(entry.value.clone()),
                ),
                "constraint" => (FactKind::Constraint(entry.value.clone()), None),
                other => (
                    FactKind::InvalidAnnotation {
                        message: format!("Unknown @locus annotation key '{other}'."),
                    },
                    None,
                ),
            };

            facts.push(ArchitecturalFact {
                component: Some(block.component_id.clone()),
                kind,
                provenance: Provenance {
                    file: entry.file.clone(),
                    line: entry.line,
                    line_end: Some(entry.line),
                    origin: OriginType::Annotation,
                    declaration: entry.raw_line.clone(),
                    subject: Some(block.component_id.clone()),
                    target,
                },
            });
        }
    }

    for diag in &scan.diagnostics {
        facts.push(ArchitecturalFact {
            component: diag.component.clone(),
            kind: FactKind::InvalidAnnotation {
                message: diag.message.clone(),
            },
            provenance: Provenance {
                file: diag.file.clone(),
                line: diag.line,
                line_end: Some(diag.line),
                origin: OriginType::Annotation,
                declaration: diag.raw_line.clone(),
                subject: diag.component.clone(),
                target: None,
            },
        });
    }

    facts
}

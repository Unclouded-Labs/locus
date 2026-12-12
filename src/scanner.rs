//! @locus component: locus.scanner
//! @locus description: Discovers source files and extracts line-oriented architectural annotations without language-specific AST parsing.
//! @locus responsibility: Traverse project source tree deterministically according to scan include and exclude globs.
//! @locus responsibility: Extract contiguous @locus annotation blocks from line comments across programming languages.
//! @locus responsibility: Emit explicit diagnostics for malformed, unknown, or orphaned annotations.
//! @locus owns: locus.annotation_syntax
//! @locus depends: locus.config
//! @locus boundary: ingestion

use crate::config::{ProjectConfig, is_dir_excluded, matches_glob, normalize_rel_path};
use anyhow::{Context, Result};
use proc_macro2::{TokenStream, TokenTree};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_COMMENT_PREFIXES: &[&str] = &["///", "//!", "//", "#", "--", ";", "<!--", "/*", "*"];

const KNOWN_KEYS: &[&str] = &[
    "component",
    "description",
    "responsibility",
    "owns",
    "depends",
    "external",
    "boundary",
    "kind",
    "implements",
    "constraint",
];

const IDENTIFIER_KEYS: &[&str] = &[
    "component",
    "owns",
    "depends",
    "external",
    "boundary",
    "kind",
    "implements",
];

/// A single parsed `@locus <key>: <value>` line within a component block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAnnotationLine {
    pub file: String,
    pub line: usize,
    pub raw_line: String,
    pub key: String,
    pub value: String,
}

/// Diagnostic emitted when an annotation is malformed, unknown, or orphaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanDiagnostic {
    pub file: String,
    pub line: usize,
    pub raw_line: String,
    pub component: Option<String>,
    pub message: String,
}

/// Contiguous block of `@locus` annotations opened by `@locus component: <id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawComponentBlock {
    pub component_id: String,
    pub file: String,
    pub line_start: usize,
    pub line_end: usize,
    pub raw_declaration: String,
    pub entries: Vec<RawAnnotationLine>,
}

/// Result of scanning an entire project tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanOutput {
    pub blocks: Vec<RawComponentBlock>,
    pub diagnostics: Vec<ScanDiagnostic>,
    pub scanned_files: usize,
    /// Selected implementation paths used by contract coverage checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_files: Vec<String>,
    /// Files within the contract scope that were skipped with an explicit reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_files: Vec<SourceExclusion>,
}

/// An in-scope source file and the contract rule that excludes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceExclusion {
    /// Project-relative file path.
    pub file: String,
    /// The matching exclusion pattern in `locus.toml`.
    pub pattern: String,
    /// The configured justification for the exclusion.
    pub reason: String,
}

/// Discover matching files under `root` and extract `@locus` annotation blocks.
pub fn scan_workspace(root: &Path, config: &ProjectConfig) -> Result<ScanOutput> {
    let selection = collect_source_files(root, config)?;
    let prefixes = build_comment_prefixes(config);

    let mut output = ScanOutput {
        scanned_files: selection.files.len(),
        excluded_files: selection.excluded,
        ..ScanOutput::default()
    };

    for (rel_path, abs_path) in selection.files {
        if config.contract.is_some() {
            output.source_files.push(rel_path.clone());
        }
        let bytes = fs::read(&abs_path)
            .with_context(|| format!("Failed to read source file {}", abs_path.display()))?;
        if bytes.contains(&0) {
            continue;
        }
        let Ok(content) = String::from_utf8(bytes) else {
            continue;
        };

        scan_file_content(&rel_path, &content, &prefixes, &mut output);
    }

    Ok(output)
}

/// Scan the text of a single source file (used by both workspace scan and unit tests).
pub fn scan_file_content(
    rel_path: &str,
    content: &str,
    prefixes: &[String],
    output: &mut ScanOutput,
) {
    let mut literal_lines = BTreeSet::new();
    if rel_path.ends_with(".rs") && content.contains("@locus") {
        match content.parse::<TokenStream>() {
            Ok(tokens) => collect_rust_literal_lines(tokens, &mut literal_lines),
            Err(error) => {
                let line = error.span().start().line;
                output.diagnostics.push(ScanDiagnostic {
                    file: rel_path.to_string(),
                    line,
                    raw_line: content
                        .lines()
                        .nth(line.saturating_sub(1))
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                    component: None,
                    message: format!("Cannot verify Rust annotation locations: {error}"),
                });
                return;
            }
        }
    }
    let lines = content.lines().enumerate().map(|(index, line)| {
        if literal_lines.contains(&(index + 1)) {
            ""
        } else {
            line
        }
    });
    scan_annotation_lines(rel_path, lines, prefixes, output);
}

pub(crate) fn scan_map_content(path: &str, content: &str, output: &mut ScanOutput) {
    scan_annotation_lines(path, content.lines(), &["#".into()], output);
}

fn collect_rust_literal_lines(tokens: TokenStream, lines: &mut BTreeSet<usize>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => collect_rust_literal_lines(group.stream(), lines),
            TokenTree::Literal(literal) => {
                let span = literal.span();
                let start = span.start().line;
                let end = span.end().line;
                // The tokenizer represents block doc comments as synthetic doc string attributes.
                if start < end
                    && !span
                        .source_text()
                        .is_some_and(|source| source.starts_with("/*"))
                {
                    lines.extend(start + 1..=end);
                }
            }
            _ => {}
        }
    }
}

fn scan_annotation_lines<'a>(
    rel_path: &str,
    lines: impl Iterator<Item = &'a str>,
    prefixes: &[String],
    output: &mut ScanOutput,
) {
    let mut current_block: Option<RawComponentBlock> = None;

    for (idx, line) in lines.enumerate() {
        let line_no = idx + 1;
        let trimmed_raw = line.trim_end_matches('\r');

        let Some(body) = extract_comment_body(trimmed_raw, prefixes) else {
            if let Some(block) = current_block.take() {
                output.blocks.push(block);
            }
            continue;
        };

        if !is_locus_directive(body) {
            if let Some(block) = current_block.take() {
                output.blocks.push(block);
            }
            continue;
        }

        let after_marker = body["@locus".len()..].trim();
        let Some((raw_key, raw_value)) = after_marker.split_once(':') else {
            let component_ctx = current_block.as_ref().map(|b| b.component_id.clone());
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: component_ctx,
                message: "Malformed @locus annotation: expected '@locus <key>: <value>'."
                    .to_string(),
            });
            if let Some(block) = current_block.as_mut() {
                block.line_end = line_no;
            }
            continue;
        };

        let key = raw_key.trim().to_string();
        let value = raw_value.trim().to_string();

        if key.is_empty() {
            let component_ctx = current_block.as_ref().map(|b| b.component_id.clone());
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: component_ctx,
                message: "Malformed @locus annotation: empty key before ':'.".to_string(),
            });
            if let Some(block) = current_block.as_mut() {
                block.line_end = line_no;
            }
            continue;
        }

        if !KNOWN_KEYS.contains(&key.as_str()) {
            let component_ctx = current_block.as_ref().map(|b| b.component_id.clone());
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: component_ctx,
                message: format!("Unknown @locus annotation key '{key}'."),
            });
            if let Some(block) = current_block.as_mut() {
                block.line_end = line_no;
            }
            continue;
        }

        if value.is_empty() {
            if key == "component"
                && let Some(block) = current_block.take()
            {
                output.blocks.push(block);
            }
            let component_ctx = current_block.as_ref().map(|b| b.component_id.clone());
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: component_ctx,
                message: format!("Empty value for @locus annotation '{key}'."),
            });
            if let Some(block) = current_block.as_mut() {
                block.line_end = line_no;
            }
            continue;
        }

        if IDENTIFIER_KEYS.contains(&key.as_str()) && !is_valid_identifier(&value) {
            if key == "component"
                && let Some(block) = current_block.take()
            {
                output.blocks.push(block);
            }
            let component_ctx = current_block.as_ref().map(|b| b.component_id.clone());
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: component_ctx,
                message: format!("Invalid identifier '{value}' for @locus annotation '{key}'."),
            });
            if let Some(block) = current_block.as_mut() {
                block.line_end = line_no;
            }
            continue;
        }

        if key == "component" {
            if let Some(block) = current_block.take() {
                output.blocks.push(block);
            }
            current_block = Some(RawComponentBlock {
                component_id: value,
                file: rel_path.to_string(),
                line_start: line_no,
                line_end: line_no,
                raw_declaration: trimmed_raw.trim().to_string(),
                entries: Vec::new(),
            });
        } else if let Some(block) = current_block.as_mut() {
            block.line_end = line_no;
            block.entries.push(RawAnnotationLine {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                key,
                value,
            });
        } else {
            output.diagnostics.push(ScanDiagnostic {
                file: rel_path.to_string(),
                line: line_no,
                raw_line: trimmed_raw.trim().to_string(),
                component: None,
                message: format!(
                    "Orphan @locus annotation '{key}' outside of a '@locus component:' block."
                ),
            });
        }
    }

    if let Some(block) = current_block.take() {
        output.blocks.push(block);
    }
}

fn build_comment_prefixes(config: &ProjectConfig) -> Vec<String> {
    let mut prefixes: Vec<String> = match &config.scan.comment_prefixes {
        Some(custom) if !custom.is_empty() => custom.clone(),
        _ => DEFAULT_COMMENT_PREFIXES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    };
    prefixes.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    prefixes
}

fn extract_comment_body<'a>(line: &'a str, prefixes: &[String]) -> Option<&'a str> {
    let trimmed = line.trim_start();
    for prefix in prefixes {
        if let Some(rest) = trimmed.strip_prefix(prefix.as_str()) {
            let mut body = rest.trim();
            if matches!(prefix.as_str(), "/*" | "*")
                && let Some(stripped) = body.strip_suffix("*/")
            {
                body = stripped.trim();
            } else if prefix == "<!--"
                && let Some(stripped) = body.strip_suffix("-->")
            {
                body = stripped.trim();
            }
            return Some(body);
        }
    }
    None
}

fn is_locus_directive(body: &str) -> bool {
    let Some(rest) = body.strip_prefix("@locus") else {
        return false;
    };
    rest.is_empty()
        || rest.starts_with(char::is_whitespace)
        || rest.starts_with(':')
        || rest.starts_with('_')
        || rest.starts_with('-')
}

pub(crate) fn is_valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('.')
        && !value.ends_with('.')
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[derive(Default)]
pub(crate) struct SourceSelection {
    pub(crate) files: Vec<(String, PathBuf)>,
    excluded: Vec<SourceExclusion>,
}

pub(crate) fn collect_source_files(root: &Path, config: &ProjectConfig) -> Result<SourceSelection> {
    let mut collected = SourceSelection::default();
    let (include, exclude) = if let Some(contract) = &config.contract {
        (
            &contract.sources,
            contract.exclusions.keys().cloned().collect::<Vec<_>>(),
        )
    } else {
        (&config.scan.include, config.scan.exclude.clone())
    };
    walk_dir(root, root, include, &exclude, config, &mut collected)?;
    collected.files.sort_by(|a, b| a.0.cmp(&b.0));
    collected.excluded.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(collected)
}

fn walk_dir(
    root: &Path,
    dir: &Path,
    include: &[String],
    exclude: &[String],
    config: &ProjectConfig,
    collected: &mut SourceSelection,
) -> Result<()> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .with_context(|| format!("Failed to read directory {}", dir.display()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .with_context(|| format!("Failed to iterate directory {}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let file_type = entry
            .file_type()
            .with_context(|| format!("Failed to read file type for {}", path.display()))?;
        let rel = path
            .strip_prefix(root)
            .with_context(|| format!("Failed to strip root prefix from {}", path.display()))?;
        let rel_str = normalize_rel_path(&rel.to_string_lossy());

        if file_type.is_dir() {
            let skip = if config.contract.is_some() {
                !include
                    .iter()
                    .any(|pattern| may_include_descendant(pattern, &rel_str))
            } else {
                is_dir_excluded(exclude, &rel_str)
            };
            if skip {
                continue;
            }
            walk_dir(root, &path, include, exclude, config, collected)?;
        } else if include
            .iter()
            .any(|pattern| matches_glob(pattern, &rel_str))
        {
            if let Some(pattern) = exclude
                .iter()
                .find(|pattern| matches_glob(pattern, &rel_str))
            {
                if let Some(reason) = config
                    .contract
                    .as_ref()
                    .and_then(|contract| contract.exclusions.get(pattern))
                {
                    collected.excluded.push(SourceExclusion {
                        file: rel_str,
                        pattern: pattern.clone(),
                        reason: reason.clone(),
                    });
                }
            } else if file_type.is_file() {
                collected.files.push((rel_str, path));
            } else if config.contract.is_some() {
                anyhow::bail!(
                    "L008 Non-regular source path {rel_str} requires a justified exclusion"
                );
            }
        }
    }

    Ok(())
}

fn may_include_descendant(pattern: &str, directory: &str) -> bool {
    let pattern = normalize_rel_path(pattern);
    // Only prune directories proven disjoint from the literal prefix of the pattern.
    if pattern.contains("//") {
        return true;
    }
    let prefix_end = pattern.find(['*', '?']).unwrap_or(pattern.len());
    let prefix = &pattern[..prefix_end];
    let directory = format!("{directory}/");
    prefix.starts_with(&directory) || directory.starts_with(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_polyglot_contiguous_blocks_and_ignores_string_literals() {
        let prefixes: Vec<String> = DEFAULT_COMMENT_PREFIXES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let mut output = ScanOutput::default();

        let rust_src = [
            "/// @locus component: execution.scheduler",
            "/// @locus description: Coordinates work.",
            "/// @locus owns: execution.scheduling_policy",
            "pub struct Scheduler;",
            "",
            "const EXAMPLE: &str = \"/// @locus component: fake.literal\";",
            "const RAW_EXAMPLE: &[u8] = br##\"",
            "//! @locus component: fake.raw_literal",
            "// @locus depends: fake.target",
            "\"##;",
            "const COOKED_EXAMPLE: &str = \"",
            "/// @locus component: fake.cooked_literal",
            "\";",
            "/**",
            " * @locus component: execution.documented",
            " */",
            "pub struct Documented;",
        ]
        .join("\n");
        scan_file_content("src/scheduler.rs", &rust_src, &prefixes, &mut output);

        let py_src = [
            "# @locus component: execution.resource_registry",
            "# @locus boundary: resource_management",
            "class ResourceRegistry:",
            "    pass",
        ]
        .join("\n");
        scan_file_content("services/registry.py", &py_src, &prefixes, &mut output);

        assert_eq!(output.blocks.len(), 3);
        assert!(output.diagnostics.is_empty());
        assert_eq!(output.blocks[0].component_id, "execution.scheduler");
        assert_eq!(output.blocks[0].entries.len(), 2);
        assert_eq!(output.blocks[1].component_id, "execution.documented");
        assert_eq!(output.blocks[1].line_start, 15);
        assert_eq!(output.blocks[2].component_id, "execution.resource_registry");
        assert_eq!(output.blocks[2].entries.len(), 1);
    }

    #[test]
    fn emits_diagnostics_for_unknown_invalid_and_orphan_annotations() {
        let prefixes: Vec<String> = DEFAULT_COMMENT_PREFIXES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let mut output = ScanOutput::default();

        let src = [
            "// @locus responsibility: Orphan responsibility",
            "// @locus component: valid.comp",
            "// @locus mystery: unknown key",
            "// @locus depends: invalid identifier with spaces",
            "// @locus malformed without colon",
            "// @locus boundary: core",
        ]
        .join("\n");
        scan_file_content("src/bad.ts", &src, &prefixes, &mut output);

        assert_eq!(output.blocks.len(), 1);
        assert_eq!(output.blocks[0].entries.len(), 1);
        assert_eq!(output.diagnostics.len(), 4);
        assert!(output.diagnostics[0].component.is_none());
        assert_eq!(
            output.diagnostics[1].component.as_deref(),
            Some("valid.comp")
        );
    }
}

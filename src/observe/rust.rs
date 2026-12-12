//! @locus component: locus.observe
//! Resolve explicit Rust usage paths and preserve evidence for architectural attribution.

use super::{EvidenceKind, RustCoverage, SkippedModule, SourcePoint, SymbolEvidence};
use crate::LoadedWorkspace;
use crate::facts::{
    AttributionCandidate, Provenance, RustPathDiagnostic, UnanchoredFile, UnresolvedEvidence,
    UnresolvedReason,
};
use crate::scanner::{RawComponentBlock, collect_source_files};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::visit;
use syn::{AttrStyle, Attribute, Expr, Ident, Item, Lit, Meta};

mod bindings;
mod references;

use bindings::{Namespace, Scope};
use references::{ReferenceVisitor, item_generic_scope};

type Anchor<'a> = Vec<&'a RawComponentBlock>;
type Witness = (String, String, SymbolEvidence);

pub(super) struct Collected {
    pub(super) entry: String,
    pub(super) coverage: RustCoverage,
    pub(super) witnesses: Vec<Witness>,
    pub(super) unresolved: Vec<UnresolvedEvidence>,
    pub(super) ambiguous_references: Vec<RustPathDiagnostic>,
    pub(super) unresolved_paths: Vec<RustPathDiagnostic>,
    pub(super) unanchored_files: Vec<UnanchoredFile>,
}

struct Definition<'a> {
    name: String,
    file: String,
    line: usize,
    anchor: Anchor<'a>,
    allows_member: bool,
    namespaces: &'static [Namespace],
}

struct PendingReference<'a> {
    path: std::result::Result<Vec<String>, &'static str>,
    namespace: Namespace,
    reference_path: String,
    item: Option<String>,
    location: Provenance,
    column: usize,
    anchor: Anchor<'a>,
}

impl PendingReference<'_> {
    fn diagnostic(self, reason: &str) -> RustPathDiagnostic {
        RustPathDiagnostic {
            reference: SourcePoint {
                file: self.location.file,
                line: self.location.line,
            },
            column: self.column,
            path: self.location.declaration,
            reason: reason.to_string(),
        }
    }
}

struct ModuleScope<'a> {
    file: PathBuf,
    directory: PathBuf,
    path_base: PathBuf,
    path: Vec<String>,
    anchor: Anchor<'a>,
}

struct SourceTree<'a> {
    root: PathBuf,
    files: BTreeMap<PathBuf, PathBuf>,
    active_files: BTreeSet<PathBuf>,
    anchors: BTreeMap<(&'a str, usize), &'a RawComponentBlock>,
    definitions: BTreeMap<Vec<String>, Option<Definition<'a>>>,
    competing_modules: BTreeMap<Vec<String>, bool>,
    references: Vec<PendingReference<'a>>,
    coverage: RustCoverage,
}

/// A module file that exists although the configured scan leaves it out.
#[derive(Debug)]
struct OutsideScan {
    file: PathBuf,
    reason: String,
}

impl std::fmt::Display for OutsideScan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for OutsideScan {}

/// Collect the crate's witnesses.
///
/// Each reviewed ambiguous item must have a unique definition when `strict`; otherwise the
/// items without one are left out, which only releases the references they would hold.
pub(super) fn collect(
    root: &Path,
    entry: &Path,
    workspace: &LoadedWorkspace,
    strict: bool,
) -> Result<Collected> {
    ensure!(
        entry
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir)),
        "Rust entry must be a path relative to the project root"
    );
    let entry: PathBuf = entry
        .components()
        .filter(|component| *component != Component::CurDir)
        .collect();
    let files: BTreeMap<_, _> = collect_source_files(root, &workspace.config)?
        .files
        .into_iter()
        .map(|(relative, absolute)| (PathBuf::from(relative), absolute))
        .filter(|(relative, _)| relative.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    ensure!(
        files.contains_key(&entry),
        "Rust entry {} is outside the configured source scan",
        entry.display()
    );
    let mut tree = SourceTree {
        root: root.to_path_buf(),
        files,
        active_files: BTreeSet::new(),
        anchors: workspace
            .scan
            .blocks
            .iter()
            .map(|block| ((block.file.as_str(), block.line_start), block))
            .collect(),
        definitions: BTreeMap::new(),
        competing_modules: BTreeMap::new(),
        references: Vec::new(),
        coverage: RustCoverage::default(),
    };
    let directory = entry
        .parent()
        .context("Rust entry requires a parent directory")?
        .to_path_buf();
    let mut scope = ModuleScope {
        path_base: directory.clone(),
        directory,
        file: entry.clone(),
        path: vec!["crate".to_string()],
        anchor: Vec::new(),
    };
    tree.read_module_file(&mut scope)?;
    let mut reviewed = workspace.config.observation.ambiguous_items.clone();
    for item in workspace.config.observation.ambiguous_items.keys() {
        let path: Vec<_> = item.split("::").map(str::to_string).collect();
        if !tree.definitions.get(&path).is_some_and(Option::is_some) {
            ensure!(
                !strict,
                "reviewed ambiguous Rust item '{item}' has no unique supported definition in the selected crate"
            );
            reviewed.remove(item);
        }
    }
    Ok(tree.resolve(entry.display().to_string(), &reviewed))
}

impl<'a> SourceTree<'a> {
    fn read_module_file(&mut self, scope: &mut ModuleScope<'a>) -> Result<()> {
        let file = scope.file.display().to_string();
        ensure!(
            !self.active_files.contains(&scope.file),
            "recursive Rust module inclusion of {file}"
        );
        let Some(absolute) = self.files.get(&scope.file) else {
            return Err(self.outside_scan(
                &scope.file,
                format!("Rust module file {file} is outside the configured scan"),
            ));
        };
        let source = fs::read_to_string(absolute)
            .with_context(|| format!("cannot read Rust module {file}"))?;
        let ast =
            syn::parse_file(&source).with_context(|| format!("cannot parse Rust module {file}"))?;
        ensure!(
            !conditional(&ast.attrs),
            "Rust module {file} is conditionally selected"
        );
        scope.path_base = scope
            .file
            .parent()
            .context("Rust module requires a parent directory")?
            .to_path_buf();
        self.coverage.parsed_files += 1;
        scope.anchor = self.anchor(&file, &ast.attrs, true, &scope.anchor);
        self.active_files.insert(scope.file.clone());
        self.visit_items(scope, &ast.items);
        self.active_files.remove(&scope.file);
        Ok(())
    }

    fn anchor(
        &self,
        file: &str,
        attrs: &[Attribute],
        inner: bool,
        inherited: &Anchor<'a>,
    ) -> Anchor<'a> {
        let mut anchored = BTreeMap::new();
        for block in attrs
            .iter()
            .filter(|attr| {
                attr.path().is_ident("doc") && matches!(attr.style, AttrStyle::Inner(_)) == inner
            })
            .filter_map(|attr| self.anchors.get(&(file, attr.span().start().line)).copied())
        {
            anchored.entry(block.component_id.as_str()).or_insert(block);
        }
        if anchored.is_empty() {
            inherited.clone()
        } else {
            anchored.into_values().collect()
        }
    }

    fn visit_items(&mut self, scope: &ModuleScope<'a>, items: &[Item]) {
        let file = scope.file.display().to_string();
        let module_scope = Scope::from_items(items, &scope.path, true);
        for item in items {
            let attrs = item_attrs(item);
            let anchor = self.anchor(&file, attrs, false, &scope.anchor);
            if let Item::Mod(module) = item {
                self.visit_module(scope, module, anchor);
                continue;
            }
            if conditional(attrs) {
                self.coverage.skipped_conditional_items += 1;
                continue;
            }
            let named = named_item(item).map(|(id, allows_member, namespaces)| {
                let name = id.unraw().to_string();
                let mut path = scope.path.clone();
                path.push(name.clone());
                let definition = Definition {
                    name,
                    file: file.clone(),
                    line: id.span().start().line,
                    anchor: anchor.clone(),
                    allows_member,
                    namespaces,
                };
                // Several Rust namespaces may supply the same spelling. Skip ambiguity.
                let canonical = path.join("::");
                self.definitions
                    .entry(path)
                    .and_modify(|existing| *existing = None)
                    .or_insert(Some(definition));
                canonical
            });
            let mut visitor = ReferenceVisitor {
                file: &file,
                anchor,
                item: named,
                module: &scope.path,
                module_scope: &module_scope,
                scopes: item_generic_scope(item),
                references: &mut self.references,
                unsupported_qualified_paths: &mut self.coverage.unsupported_qualified_paths,
            };
            visit::visit_item(&mut visitor, item);
        }
    }

    fn visit_module(&mut self, scope: &ModuleScope<'a>, module: &syn::ItemMod, anchor: Anchor<'a>) {
        let name = module.ident.unraw().to_string();
        let mut path = scope.path.clone();
        path.push(name.clone());
        self.competing_modules
            .entry(path.clone())
            .and_modify(|competing| *competing = true)
            .or_insert(false);
        let directory = scope.directory.join(&name);
        let mut child = ModuleScope {
            file: scope.file.clone(),
            path_base: directory.clone(),
            directory,
            path,
            anchor,
        };
        if let Err(error) = self.load_child(scope, &mut child, module, &name) {
            self.coverage.skipped_modules.push(SkippedModule {
                module: child.path.join("::"),
                location: SourcePoint {
                    file: scope.file.display().to_string(),
                    line: module.ident.span().start().line,
                },
                reason: format!("{error:#}"),
                outside_scan: error
                    .downcast_ref::<OutsideScan>()
                    .map(|outside| outside.file.display().to_string()),
            });
        }
    }

    fn load_child(
        &mut self,
        parent: &ModuleScope<'a>,
        child: &mut ModuleScope<'a>,
        module: &syn::ItemMod,
        name: &str,
    ) -> Result<()> {
        ensure!(
            !conditional(&module.attrs),
            "conditional modules are outside the observer"
        );
        let explicit = explicit_module_path(&module.attrs, &parent.path_base)?;
        if let Some((_, items)) = &module.content {
            if let Some(directory) = explicit {
                child.path_base = directory.clone();
                child.directory = directory;
            }
            child.anchor = self.anchor(
                &child.file.display().to_string(),
                &module.attrs,
                true,
                &child.anchor,
            );
            self.visit_items(child, items);
            Ok(())
        } else if let Some(file) = explicit {
            child.directory = file
                .parent()
                .context("Rust module path requires a parent directory")?
                .to_path_buf();
            child.file = file;
            self.read_module_file(child)
        } else {
            self.read_conventional_child(child, parent, name)
        }
    }

    /// The error for a module file the scan does not hold, which records the file when it
    /// exists.
    fn outside_scan(&self, file: &Path, reason: String) -> anyhow::Error {
        if self.root.join(file).is_file() {
            OutsideScan {
                file: file.to_path_buf(),
                reason,
            }
            .into()
        } else {
            anyhow::Error::msg(reason)
        }
    }

    fn read_conventional_child(
        &mut self,
        child: &mut ModuleScope<'a>,
        parent: &ModuleScope<'a>,
        name: &str,
    ) -> Result<()> {
        let flat = parent.directory.join(format!("{name}.rs"));
        let directory_entry = child.directory.join("mod.rs");
        child.file = match (
            self.files.contains_key(&flat),
            self.files.contains_key(&directory_entry),
        ) {
            (true, false) => flat,
            (false, true) => directory_entry,
            (false, false) => {
                let reason = "no unique conventional module file in the configured scan";
                let file = if self.root.join(&flat).is_file() {
                    flat
                } else {
                    directory_entry
                };
                return Err(self.outside_scan(&file, reason.to_string()));
            }
            _ => bail!("no unique conventional module file in the configured scan"),
        };
        self.read_module_file(child)
    }

    fn resolve(mut self, entry: String, reviewed: &BTreeMap<String, String>) -> Collected {
        let mut witnesses = Vec::new();
        let mut unresolved = Vec::new();
        let mut ambiguous_references = Vec::new();
        let mut unresolved_paths = Vec::new();
        let mut unanchored_files: BTreeMap<String, UnanchoredFile> = BTreeMap::new();
        for reference in self.references {
            let resolution = match &reference.path {
                Ok(path)
                    if (2..path.len())
                        .any(|end| self.competing_modules.get(&path[..end]) == Some(&true)) =>
                {
                    Err("competing module declarations along the path")
                }
                Ok(path) => resolve_definition(&self.definitions, path, reference.namespace),
                Err(reason) => Err(*reason),
            };
            let (resolved_path, definition) = match resolution {
                Ok(Some((path, definition))) => (path.join("::"), definition),
                Ok(None) => {
                    self.coverage.unresolved_references += 1;
                    unresolved_paths.push(reference.diagnostic("no supported definition"));
                    continue;
                }
                Err(reason) => {
                    ambiguous_references.push(reference.diagnostic(reason));
                    continue;
                }
            };
            let subject = unique_anchor(&reference.anchor);
            let target = unique_anchor(&definition.anchor);
            if subject.is_none() || target.is_none() {
                self.coverage.unattributed_references += 1;
            }
            let mut location = reference.location;
            location.subject = subject.map(|anchor| anchor.component_id.clone());
            location.target = target.map(|anchor| anchor.component_id.clone());
            let review = reference
                .item
                .as_ref()
                .and_then(|item| reviewed.get_key_value(item))
                .or_else(|| reviewed.get_key_value(&resolved_path));
            let hold = if reference.anchor.len() > 1 || definition.anchor.len() > 1 {
                Some((
                    UnresolvedReason::AmbiguousAnchors,
                    "More than one component anchors this source or definition scope.".to_string(),
                ))
            } else {
                review.map(|(item, reason)| {
                    (
                        UnresolvedReason::ReviewedAttribution,
                        format!("{item}: {reason}"),
                    )
                })
            };
            let witness = SymbolEvidence {
                kind: EvidenceKind::SymbolReference,
                symbol: definition.name.clone(),
                reference_path: reference.reference_path,
                reference_item: reference.item,
                resolved_path,
                column: reference.column,
                reference: location,
                definition: SourcePoint {
                    file: definition.file.clone(),
                    line: definition.line,
                },
                subject_anchor: subject.map(anchor_point),
                target_anchor: target.map(anchor_point),
            };
            if let Some((reason, detail)) = hold {
                unresolved.push(UnresolvedEvidence {
                    witness,
                    subject_candidates: candidates(&reference.anchor),
                    target_candidates: candidates(&definition.anchor),
                    reason,
                    detail,
                });
            } else if let (Some(subject), Some(target)) = (subject, target) {
                if subject.component_id == target.component_id {
                    self.coverage.same_component_references += 1;
                } else {
                    witnesses.push((
                        subject.component_id.clone(),
                        target.component_id.clone(),
                        witness,
                    ));
                }
            } else if subject.is_some() != target.is_some()
                && witness.reference.file != witness.definition.file
            {
                let file = if subject.is_none() {
                    witness.reference.file.clone()
                } else {
                    witness.definition.file.clone()
                };
                unanchored_files
                    .entry(file.clone())
                    .and_modify(|entry| entry.references += 1)
                    .or_insert_with(|| UnanchoredFile {
                        file,
                        references: 1,
                        example: witness,
                    });
            }
        }
        let mut unanchored_files: Vec<_> = unanchored_files.into_values().collect();
        unanchored_files.sort_by_key(|entry| std::cmp::Reverse(entry.references));
        Collected {
            entry,
            coverage: self.coverage,
            witnesses,
            unresolved,
            ambiguous_references,
            unresolved_paths,
            unanchored_files,
        }
    }
}

fn unique_anchor<'a>(anchors: &Anchor<'a>) -> Option<&'a RawComponentBlock> {
    match anchors.as_slice() {
        [anchor] => Some(anchor),
        _ => None,
    }
}

fn anchor_point(anchor: &RawComponentBlock) -> SourcePoint {
    SourcePoint {
        file: anchor.file.clone(),
        line: anchor.line_start,
    }
}

fn candidates(anchors: &Anchor<'_>) -> Vec<AttributionCandidate> {
    anchors
        .iter()
        .map(|anchor| AttributionCandidate {
            component: anchor.component_id.clone(),
            anchor: anchor_point(anchor),
        })
        .collect()
}

fn resolve_definition<'a, 'source, 'path>(
    definitions: &'a BTreeMap<Vec<String>, Option<Definition<'source>>>,
    path: &'path [String],
    namespace: Namespace,
) -> std::result::Result<Option<(&'path [String], &'a Definition<'source>)>, &'static str> {
    if let Some(entry) = definitions.get(path) {
        let definition = entry
            .as_ref()
            .ok_or("competing definitions for the canonical path")?;
        return Ok(definition
            .namespaces
            .contains(&namespace)
            .then_some((path, definition)));
    }
    let Some((_, prefix)) = path.split_last() else {
        return Ok(None);
    };
    match definitions.get(prefix) {
        Some(Some(definition)) if definition.allows_member => Ok(Some((prefix, definition))),
        Some(None) => Err("competing definitions for the associated-item qualifier"),
        _ => Ok(None),
    }
}

fn explicit_module_path(attrs: &[Attribute], base: &Path) -> Result<Option<PathBuf>> {
    let mut paths = attrs.iter().filter(|attr| attr.path().is_ident("path"));
    let Some(attr) = paths.next() else {
        return Ok(None);
    };
    ensure!(
        paths.next().is_none(),
        "multiple Rust module path attributes"
    );
    let Meta::NameValue(meta) = &attr.meta else {
        bail!("Rust module path must be a string literal");
    };
    let Expr::Lit(expr) = &meta.value else {
        bail!("Rust module path must be a string literal");
    };
    let Lit::Str(literal) = &expr.lit else {
        bail!("Rust module path must be a string literal");
    };
    let value = literal.value();
    ensure!(!value.is_empty(), "Rust module path must be nonempty");
    let mut path = base.to_path_buf();
    for component in Path::new(&value).components() {
        match component {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => ensure!(path.pop(), "Rust module path leaves the project"),
            _ => bail!("Rust module path must be relative to the source directory"),
        }
    }
    Ok(Some(path))
}

fn conditional(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .any(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"))
}

fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        _ => &[],
    }
}

fn named_item(item: &Item) -> Option<(&Ident, bool, &'static [Namespace])> {
    const TYPE: &[Namespace] = &[Namespace::Type];
    const VALUE: &[Namespace] = &[Namespace::Value];
    const BOTH: &[Namespace] = &[Namespace::Type, Namespace::Value];
    Some(match item {
        Item::Const(item) => (&item.ident, false, VALUE),
        Item::Enum(item) => (&item.ident, true, TYPE),
        Item::Fn(item) => (&item.sig.ident, false, VALUE),
        Item::Static(item) => (&item.ident, false, VALUE),
        Item::Struct(item) => {
            let namespaces = if matches!(item.fields, syn::Fields::Named(_)) {
                TYPE
            } else {
                BOTH
            };
            (&item.ident, true, namespaces)
        }
        Item::Trait(item) => (&item.ident, true, TYPE),
        Item::TraitAlias(item) => (&item.ident, true, TYPE),
        Item::Type(item) => (&item.ident, true, TYPE),
        Item::Union(item) => (&item.ident, true, TYPE),
        _ => return None,
    })
}

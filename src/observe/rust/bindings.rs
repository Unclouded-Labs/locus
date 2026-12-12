//! @locus component: locus.observe
//! Lexical bindings for supported Rust imports and module declarations.

use super::{conditional, named_item};
use std::collections::{BTreeMap, BTreeSet};
use syn::ext::IdentExt;
use syn::visit::{self, Visit};
use syn::{GenericParam, Generics, Item, Pat, UseTree};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Namespace {
    Type,
    Value,
}

enum Binding {
    Import(Vec<String>),
    Module(Vec<String>),
    Ambiguous,
    Opaque,
}

pub(super) enum Prefix<'a> {
    Known(&'a [String]),
    Ambiguous,
    Unsupported,
}

#[derive(Default)]
pub(super) struct Scope {
    type_items: BTreeMap<String, Binding>,
    value_items: BTreeMap<String, Binding>,
    local_types: BTreeSet<String>,
    local_values: BTreeSet<String>,
    glob: bool,
}

impl Scope {
    pub(super) fn from_items<'ast>(
        items: impl IntoIterator<Item = &'ast Item>,
        module: &[String],
        index_modules: bool,
    ) -> Self {
        let mut scope = Self::default();
        for item in items {
            if let Item::Use(import) = item {
                let supported = import.leading_colon.is_none() && !conditional(&import.attrs);
                scope.import(&import.tree, &mut Vec::new(), module, supported);
            } else if let Item::Mod(item) = item {
                let name = item.ident.unraw().to_string();
                let binding = if index_modules {
                    Binding::Module(module.iter().cloned().chain([name.clone()]).collect())
                } else {
                    Binding::Opaque
                };
                scope.bind(Namespace::Type, name, binding);
            } else if let Item::ExternCrate(item) = item {
                let name = item.rename.as_ref().map_or(&item.ident, |(_, ident)| ident);
                scope.bind(Namespace::Type, name.unraw().to_string(), Binding::Opaque);
            } else if let Some((name, _, namespaces)) = named_item(item) {
                for &namespace in namespaces {
                    scope.bind(namespace, name.unraw().to_string(), Binding::Opaque);
                }
            }
        }
        scope
    }

    pub(super) fn generics(generics: &Generics) -> Self {
        let mut scope = Self::default();
        for parameter in &generics.params {
            match parameter {
                GenericParam::Type(parameter) => {
                    scope
                        .local_types
                        .insert(parameter.ident.unraw().to_string());
                }
                GenericParam::Const(parameter) => {
                    scope
                        .local_values
                        .insert(parameter.ident.unraw().to_string());
                }
                GenericParam::Lifetime(_) => {}
            }
        }
        scope
    }

    pub(super) fn bind_pattern(&mut self, pattern: &Pat) {
        PatternBindings(&mut self.local_values).visit_pat(pattern);
    }

    fn bind(&mut self, namespace: Namespace, name: String, binding: Binding) {
        let items = match namespace {
            Namespace::Type => &mut self.type_items,
            Namespace::Value => &mut self.value_items,
        };
        items
            .entry(name)
            .and_modify(|slot| *slot = Binding::Ambiguous)
            .or_insert(binding);
    }

    fn import(
        &mut self,
        tree: &UseTree,
        prefix: &mut Vec<String>,
        module: &[String],
        supported: bool,
    ) {
        match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.unraw().to_string());
                self.import(&path.tree, prefix, module, supported);
                prefix.pop();
            }
            UseTree::Group(group) => {
                for item in &group.items {
                    self.import(item, prefix, module, supported);
                }
            }
            UseTree::Glob(_) => self.glob = true,
            UseTree::Name(name) => {
                let name = name.ident.unraw().to_string();
                if name == "self" {
                    if let Some(alias) = prefix.last().cloned() {
                        self.bind_import(alias, prefix, module, supported);
                    }
                } else {
                    prefix.push(name.clone());
                    self.bind_import(name, prefix, module, supported);
                    prefix.pop();
                }
            }
            UseTree::Rename(rename) => {
                let alias = rename.rename.unraw().to_string();
                if alias == "_" {
                    return;
                }
                let name = rename.ident.unraw().to_string();
                if name == "self" {
                    self.bind_import(alias, prefix, module, supported);
                } else {
                    prefix.push(name);
                    self.bind_import(alias, prefix, module, supported);
                    prefix.pop();
                }
            }
        }
    }

    fn bind_import(&mut self, name: String, path: &[String], module: &[String], supported: bool) {
        let canonical = if supported {
            local_path(path, module)
        } else {
            None
        };
        // A use declaration can introduce names in multiple namespaces.
        self.bind(
            Namespace::Type,
            name.clone(),
            canonical.clone().map_or(Binding::Opaque, Binding::Import),
        );
        self.bind(
            Namespace::Value,
            name,
            canonical.map_or(Binding::Opaque, Binding::Import),
        );
    }
}

pub(super) fn local_path(path: &[String], module: &[String]) -> Option<Vec<String>> {
    let (first, segments) = path.split_first()?;
    match first.as_str() {
        "crate" => Some(path.to_vec()),
        "self" | "super" => {
            let relative = if first == "self" { segments } else { path };
            let parents = relative
                .iter()
                .take_while(|segment| segment.as_str() == "super")
                .count();
            let depth = module.len().checked_sub(parents)?;
            (depth > 0).then(|| {
                module[..depth]
                    .iter()
                    .chain(&relative[parents..])
                    .cloned()
                    .collect()
            })
        }
        _ => None,
    }
}

pub(super) fn reference_prefix<'a>(
    scopes: impl IntoIterator<Item = &'a Scope>,
    name: &str,
    namespace: Namespace,
    qualified: bool,
) -> Prefix<'a> {
    for scope in scopes {
        let (shadows, items) = match namespace {
            Namespace::Type => (&scope.local_types, &scope.type_items),
            Namespace::Value => (&scope.local_values, &scope.value_items),
        };
        if shadows.contains(name) {
            return Prefix::Unsupported;
        }
        match items.get(name) {
            Some(Binding::Import(path)) => return Prefix::Known(path),
            Some(Binding::Module(path)) if qualified => return Prefix::Known(path),
            Some(Binding::Ambiguous) => return Prefix::Ambiguous,
            Some(_) => return Prefix::Unsupported,
            None if scope.glob => return Prefix::Unsupported,
            None => {}
        }
    }
    Prefix::Unsupported
}

struct PatternBindings<'a>(&'a mut BTreeSet<String>);

impl<'ast> Visit<'ast> for PatternBindings<'_> {
    fn visit_pat_ident(&mut self, pattern: &'ast syn::PatIdent) {
        self.0.insert(pattern.ident.unraw().to_string());
        visit::visit_pat_ident(self, pattern);
    }

    fn visit_expr(&mut self, _: &'ast syn::Expr) {}
}

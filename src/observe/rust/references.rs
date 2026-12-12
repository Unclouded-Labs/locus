//! @locus component: locus.observe
//! Collect usage paths within the Rust lexical scopes supported by the observer.

use super::bindings::{Namespace, Prefix, Scope, local_path, reference_prefix};
use super::{Anchor, PendingReference, conditional};
use crate::facts::{OriginType, Provenance};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{BinOp, Expr, FnArg, Generics, Item, Signature, Stmt};

pub(super) struct ReferenceVisitor<'a, 'source> {
    pub(super) file: &'a str,
    pub(super) anchor: Anchor<'source>,
    pub(super) item: Option<String>,
    pub(super) module: &'a [String],
    pub(super) module_scope: &'a Scope,
    pub(super) scopes: Vec<Scope>,
    pub(super) references: &'a mut Vec<PendingReference<'source>>,
    pub(super) unsupported_qualified_paths: &'a mut usize,
}

impl ReferenceVisitor<'_, '_> {
    fn within(&mut self, scope: Scope, visit: impl FnOnce(&mut Self)) {
        self.scopes.push(scope);
        visit(self);
        self.scopes.pop();
    }

    fn visit_reference(&mut self, path: &syn::Path, namespace: Namespace) {
        if path.leading_colon.is_some() {
            *self.unsupported_qualified_paths += 1;
            return;
        }
        let spelled: Vec<_> = path
            .segments
            .iter()
            .map(|segment| segment.ident.unraw().to_string())
            .collect();
        let Some((first, rest)) = spelled.split_first() else {
            return;
        };
        let qualified = !rest.is_empty();
        let prefix_namespace = if qualified {
            Namespace::Type
        } else {
            namespace
        };
        let canonical = if qualified && let Some(path) = local_path(&spelled, self.module) {
            Ok(path)
        } else {
            match reference_prefix(
                self.scopes.iter().rev().chain([self.module_scope]),
                first,
                prefix_namespace,
                qualified,
            ) {
                Prefix::Known(prefix) => Ok(prefix.iter().chain(rest).cloned().collect()),
                Prefix::Ambiguous => Err("competing bindings for the first path segment"),
                Prefix::Unsupported => {
                    if qualified {
                        *self.unsupported_qualified_paths += 1;
                    }
                    return;
                }
            }
        };
        let span = path.span();
        let start = span.start();
        let reference_path = spelled.join("::");
        self.references.push(PendingReference {
            location: Provenance {
                file: self.file.to_string(),
                line: start.line,
                line_end: Some(span.end().line),
                origin: OriginType::Structural,
                declaration: span.source_text().unwrap_or_else(|| reference_path.clone()),
                subject: None,
                target: None,
            },
            path: canonical,
            namespace,
            reference_path,
            item: self.item.clone(),
            column: start.column + 1,
            anchor: self.anchor.clone(),
        });
    }

    fn visit_function(&mut self, signature: &Signature, block: Option<&syn::Block>) {
        self.within(Scope::generics(&signature.generics), |visitor| {
            visitor.visit_signature(signature);
            if let Some(block) = block {
                let mut params = Scope::default();
                for parameter in &signature.inputs {
                    if let FnArg::Typed(parameter) = parameter {
                        params.bind_pattern(&parameter.pat);
                    }
                }
                visitor.within(params, |visitor| visitor.visit_block(block));
            }
        });
    }

    fn condition(&mut self, expression: &Expr) {
        match expression {
            Expr::Let(binding) => {
                self.visit_expr(&binding.expr);
                self.visit_pat(&binding.pat);
                if let Some(scope) = self.scopes.last_mut() {
                    scope.bind_pattern(&binding.pat);
                }
            }
            Expr::Binary(binary) if matches!(binary.op, BinOp::And(_)) => {
                self.condition(&binary.left);
                self.condition(&binary.right);
            }
            other => self.visit_expr(other),
        }
    }
}

impl<'ast> Visit<'ast> for ReferenceVisitor<'_, '_> {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.visit_reference(path, Namespace::Type);
        visit::visit_path(self, path);
    }

    fn visit_expr_path(&mut self, syntax: &'ast syn::ExprPath) {
        if let Some(qualified) = &syntax.qself {
            self.visit_qself(qualified);
            if qualified.position > 0 {
                self.visit_reference(&syntax.path, Namespace::Value);
            }
        } else {
            self.visit_reference(&syntax.path, Namespace::Value);
        }
        visit::visit_path(self, &syntax.path);
    }

    fn visit_type_path(&mut self, syntax: &'ast syn::TypePath) {
        if let Some(qualified) = &syntax.qself {
            self.visit_qself(qualified);
            if qualified.position == 0 {
                visit::visit_path(self, &syntax.path);
                return;
            }
        }
        self.visit_path(&syntax.path);
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.visit_function(&item.sig, Some(&item.block));
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        if !conditional(&item.attrs) {
            self.visit_function(&item.sig, Some(&item.block));
        }
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        if !conditional(&item.attrs) {
            self.visit_function(&item.sig, item.default.as_ref());
        }
    }

    fn visit_foreign_item_fn(&mut self, item: &'ast syn::ForeignItemFn) {
        if !conditional(&item.attrs) {
            self.visit_function(&item.sig, None);
        }
    }

    fn visit_impl_item_type(&mut self, item: &'ast syn::ImplItemType) {
        self.within(Scope::generics(&item.generics), |visitor| {
            visit::visit_impl_item_type(visitor, item)
        });
    }

    fn visit_trait_item_type(&mut self, item: &'ast syn::TraitItemType) {
        self.within(Scope::generics(&item.generics), |visitor| {
            visit::visit_trait_item_type(visitor, item)
        });
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        let items = block.stmts.iter().filter_map(|stmt| match stmt {
            Stmt::Item(item) => Some(item),
            _ => None,
        });
        self.within(Scope::from_items(items, self.module, false), |visitor| {
            visit::visit_block(visitor, block)
        });
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        visit::visit_local(self, local);
        if let Some(scope) = self.scopes.last_mut() {
            scope.bind_pattern(&local.pat);
        }
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        let mut scope = Scope::default();
        for pattern in &closure.inputs {
            self.visit_pat(pattern);
            scope.bind_pattern(pattern);
        }
        self.visit_return_type(&closure.output);
        self.within(scope, |visitor| visitor.visit_expr(&closure.body));
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        let (pattern, guard) = match &arm.pat {
            syn::Pat::Guard(guard) => (guard.pat.as_ref(), Some(guard.guard.as_ref())),
            pattern => (pattern, None),
        };
        self.visit_pat(pattern);
        let mut scope = Scope::default();
        scope.bind_pattern(pattern);
        self.within(scope, |visitor| {
            if let Some(guard) = guard {
                visitor.condition(guard);
            }
            visitor.visit_expr(&arm.body);
        });
    }

    fn visit_expr_for_loop(&mut self, loop_expr: &'ast syn::ExprForLoop) {
        self.visit_expr(&loop_expr.expr);
        self.visit_pat(&loop_expr.pat);
        let mut scope = Scope::default();
        scope.bind_pattern(&loop_expr.pat);
        self.within(scope, |visitor| visitor.visit_block(&loop_expr.body));
    }

    fn visit_expr_if(&mut self, branch: &'ast syn::ExprIf) {
        self.within(Scope::default(), |visitor| {
            visitor.condition(&branch.cond);
            visitor.visit_block(&branch.then_branch);
        });
        if let Some((_, other)) = &branch.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_while(&mut self, loop_expr: &'ast syn::ExprWhile) {
        self.within(Scope::default(), |visitor| {
            visitor.condition(&loop_expr.cond);
            visitor.visit_block(&loop_expr.body);
        });
    }

    // Import declarations, subordinate items, attributes, and macro tokens are not usage sites.
    fn visit_item(&mut self, _: &'ast Item) {}
    fn visit_item_use(&mut self, _: &'ast syn::ItemUse) {}
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}
}

pub(super) fn item_generic_scope(item: &Item) -> Vec<Scope> {
    let generics: Option<&Generics> = match item {
        Item::Enum(item) => Some(&item.generics),
        Item::Impl(item) => Some(&item.generics),
        Item::Struct(item) => Some(&item.generics),
        Item::Trait(item) => Some(&item.generics),
        Item::TraitAlias(item) => Some(&item.generics),
        Item::Type(item) => Some(&item.generics),
        Item::Union(item) => Some(&item.generics),
        _ => None,
    };
    generics.into_iter().map(Scope::generics).collect()
}

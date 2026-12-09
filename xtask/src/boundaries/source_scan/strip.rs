//! Test code out of a parsed file: whatever only a test build compiles.
//!
//! Removed: items, impl and trait items, statements, match arms, fields,
//! variants and struct-literal fields under a `#[cfg(..)]` that implies
//! `test` (`test`, `all(test, ..)`, `any(test, test)`), and `#[test]`
//! functions. An inner `#![cfg(test)]` on a module counts like an outer
//! one; on the file it makes the whole file test code. Anything else stays,
//! so a predicate this does not understand is scanned (fails closed).

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Arm, Attribute, Block, Expr, ExprMatch, ExprStruct, FieldsNamed, FieldsUnnamed, File, ImplItem,
    Item, ItemEnum, ItemImpl, ItemMod, ItemTrait, Meta, Stmt, Token, TraitItem,
};

/// Strips `file`'s test code; `false` when the whole file is test code.
pub fn strip(file: &mut File) -> bool {
    if test_only(&file.attrs) {
        return false;
    }
    Strip.visit_file_mut(file);
    true
}

/// Whether `attrs` make their item test-only.
#[must_use]
pub fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || (a.path().is_ident("cfg") && a.parse_args::<Meta>().is_ok_and(|m| implies_test(&m)))
    })
}

/// Whether a `cfg` predicate holds only in test builds.
fn implies_test(predicate: &Meta) -> bool {
    match predicate {
        Meta::Path(p) => p.is_ident("test"),
        Meta::List(list) => {
            let Ok(args) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            else {
                return false;
            };
            if list.path.is_ident("all") {
                args.iter().any(implies_test)
            } else if list.path.is_ident("any") {
                !args.is_empty() && args.iter().all(implies_test)
            } else {
                false
            }
        }
        Meta::NameValue(_) => false,
    }
}

fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::TraitAlias(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

fn impl_item_attrs(item: &ImplItem) -> &[Attribute] {
    match item {
        ImplItem::Const(i) => &i.attrs,
        ImplItem::Fn(i) => &i.attrs,
        ImplItem::Type(i) => &i.attrs,
        ImplItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

fn trait_item_attrs(item: &TraitItem) -> &[Attribute] {
    match item {
        TraitItem::Const(i) => &i.attrs,
        TraitItem::Fn(i) => &i.attrs,
        TraitItem::Type(i) => &i.attrs,
        TraitItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

/// An expression's outer attributes, read back from its tokens (syn has
/// no accessor across `Expr`'s variants).
fn expr_attrs(expr: &Expr) -> Vec<Attribute> {
    let leading = |input: ParseStream| {
        let attrs = input.call(Attribute::parse_outer)?;
        input.parse::<TokenStream>()?;
        Ok(attrs)
    };
    leading.parse2(expr.to_token_stream()).unwrap_or_default()
}

fn stmt_test_only(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Local(l) => test_only(&l.attrs),
        Stmt::Item(i) => test_only(item_attrs(i)),
        Stmt::Macro(m) => test_only(&m.attrs),
        Stmt::Expr(e, _) => test_only(&expr_attrs(e)),
    }
}

struct Strip;

impl VisitMut for Strip {
    fn visit_file_mut(&mut self, node: &mut File) {
        node.items.retain(|i| !test_only(item_attrs(i)));
        visit_mut::visit_file_mut(self, node);
    }

    fn visit_item_mod_mut(&mut self, node: &mut ItemMod) {
        if let Some((_, items)) = &mut node.content {
            items.retain(|i| !test_only(item_attrs(i)));
        }
        visit_mut::visit_item_mod_mut(self, node);
    }

    fn visit_item_impl_mut(&mut self, node: &mut ItemImpl) {
        node.items.retain(|i| !test_only(impl_item_attrs(i)));
        visit_mut::visit_item_impl_mut(self, node);
    }

    fn visit_item_trait_mut(&mut self, node: &mut ItemTrait) {
        node.items.retain(|i| !test_only(trait_item_attrs(i)));
        visit_mut::visit_item_trait_mut(self, node);
    }

    fn visit_block_mut(&mut self, node: &mut Block) {
        node.stmts.retain(|s| !stmt_test_only(s));
        visit_mut::visit_block_mut(self, node);
    }

    fn visit_expr_match_mut(&mut self, node: &mut ExprMatch) {
        node.arms.retain(|a: &Arm| !test_only(&a.attrs));
        visit_mut::visit_expr_match_mut(self, node);
    }

    fn visit_fields_named_mut(&mut self, node: &mut FieldsNamed) {
        node.named = std::mem::take(&mut node.named)
            .into_pairs()
            .filter(|p| !test_only(&p.value().attrs))
            .collect();
        visit_mut::visit_fields_named_mut(self, node);
    }

    fn visit_fields_unnamed_mut(&mut self, node: &mut FieldsUnnamed) {
        node.unnamed = std::mem::take(&mut node.unnamed)
            .into_pairs()
            .filter(|p| !test_only(&p.value().attrs))
            .collect();
        visit_mut::visit_fields_unnamed_mut(self, node);
    }

    fn visit_item_enum_mut(&mut self, node: &mut ItemEnum) {
        node.variants = std::mem::take(&mut node.variants)
            .into_pairs()
            .filter(|p| !test_only(&p.value().attrs))
            .collect();
        visit_mut::visit_item_enum_mut(self, node);
    }

    fn visit_expr_struct_mut(&mut self, node: &mut ExprStruct) {
        node.fields = std::mem::take(&mut node.fields)
            .into_pairs()
            .filter(|p| !test_only(&p.value().attrs))
            .collect();
        visit_mut::visit_expr_struct_mut(self, node);
    }
}

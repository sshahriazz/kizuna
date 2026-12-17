//! Clock reads, `Instant` and threads in (test-stripped) syntax, found in
//! its tokens.
//!
//! Tokens, not text: comments and strings are not code, and macro bodies
//! (`format!`, `select!`, a `macro_rules!`) are scanned like any other
//! code. Every path (`a::b::c`) is read with its leading segment expanded
//! through the crate's `use` imports and `type` aliases ([`Aliases`]), so
//! `use std::{thread, ..}; thread::spawn(..)`, `use std::time::Instant as
//! Clock; Clock::now()` and `type Now = Instant; Now::now()` are found.
//! Refused:
//!
//! - **a thread**: any path into `std::thread`;
//! - **a clock read**: `Instant::now`, `SystemTime::now`, `Instant::elapsed`,
//!   `SystemTime::elapsed` (whatever crate `Instant` comes from), and any
//!   `.elapsed()` method call: it reads the clock on `Instant` and
//!   `SystemTime`, and `Duration` has none;
//! - **an `Instant`** (C6), even as a type: any path naming `Instant`
//!   (std's, Tokio's, web-time's). Portable time is
//!   `kizuna_client_core::time::Moment`; hosts convert at the edge. A path
//!   that reads the clock is reported once, as the clock read.
//!
//! `SystemTime` and `Duration` as types stay legal. Known limits:
//! `<Instant>::now()` (a qualified path) and a re-export of `std::thread`
//! by another crate are not followed.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Delimiter, Spacing, Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::ext::IdentExt;
use syn::visit::{self, Visit};
use syn::{File, ItemType, ItemUse, Type, UseTree};

pub const CLOCK: &str = "a clock read";
pub const THREAD: &str = "a thread";
pub const INSTANT: &str = "an `Instant` (portable time is `kizuna_client_core::time::Moment`)";

/// One refused path or call: its line, as written, and what it is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub line: usize,
    pub written: String,
    pub what: &'static str,
}

/// Name → the full paths it stands for, from every `use` and `type` alias
/// in a crate. Crate-wide and by name only (scopes are ignored), so one
/// file's import also expands another file's `crate::x::Clock`: a
/// superset, which can only add findings. Glob imports (`use gpui::*`)
/// are kept apart: only [`Aliases::resolved`] (the v2 UI bans) reads them.
#[derive(Debug, Default)]
pub struct Aliases {
    names: BTreeMap<String, BTreeSet<Vec<String>>>,
    globs: BTreeSet<Vec<String>>,
}

impl Aliases {
    #[must_use]
    pub fn collect<'a>(files: impl IntoIterator<Item = &'a File>) -> Self {
        let mut aliases = Self::default();
        for file in files {
            aliases.visit_file(file);
        }
        aliases
    }

    fn insert(&mut self, name: String, target: Vec<String>) {
        if name != "_" && !target.is_empty() {
            self.names.entry(name).or_default().insert(target);
        }
    }

    fn tree(&mut self, prefix: &[String], tree: &UseTree) {
        let with = |ident: &syn::Ident| {
            let mut p = prefix.to_vec();
            if ident != "self" {
                p.push(ident.unraw().to_string());
            }
            p
        };
        match tree {
            UseTree::Path(p) => self.tree(&with(&p.ident), &p.tree),
            UseTree::Name(n) => {
                let target = with(&n.ident);
                if let Some(last) = target.last() {
                    self.insert(last.clone(), target.clone());
                }
            }
            UseTree::Rename(r) => self.insert(r.rename.unraw().to_string(), with(&r.ident)),
            UseTree::Glob(_) => {
                if !prefix.is_empty() {
                    self.globs.insert(prefix.to_vec());
                }
            }
            UseTree::Group(g) => g.items.iter().for_each(|t| self.tree(prefix, t)),
        }
    }

    /// Every full path `path` may stand for: itself, and (transitively)
    /// with its first segment replaced by what that names.
    fn expansions(&self, path: &[String]) -> Vec<Vec<String>> {
        let mut out = vec![path.to_vec()];
        let mut i = 0;
        while i < out.len() && out.len() < 64 {
            let at = out[i].clone();
            for target in at
                .first()
                .and_then(|f| self.names.get(f))
                .into_iter()
                .flatten()
            {
                let mut expanded = target.clone();
                expanded.extend_from_slice(&at[1..]);
                if !out.contains(&expanded) {
                    out.push(expanded);
                }
            }
            i += 1;
        }
        out
    }

    /// The paths `path` may finally stand for: its [expansions](Self::expansions) whose
    /// first segment is not itself an import or alias, each also under every glob import's
    /// prefix when it does not start at a crate root (`use gpui::*; px(..)` → `gpui::px`).
    /// A crate root is `crate`, `self`, `super` or another crate's name (`std`, `gpui`, a
    /// `kizuna_` crate): `use kizuna_session::Intent;` beside `use kizuna_ui_kit::prelude::*;`
    /// makes `Intent::Identity` the session's, never the kit's.
    /// A path no import explains stays as written (a local item, or a glob's).
    #[must_use]
    pub fn resolved(&self, path: &[String]) -> Vec<Vec<String>> {
        const ROOTS: [&str; 6] = ["crate", "self", "super", "std", "core", "gpui"];
        let mut out = Vec::new();
        for e in self.expansions(path) {
            let Some(head) = e.first() else { continue };
            let imported = self
                .names
                .get(head)
                .is_some_and(|targets| targets.iter().any(|t| t.len() != 1 || &t[0] != head));
            if imported {
                continue;
            }
            if !ROOTS.contains(&head.as_str()) && !head.starts_with("kizuna_") {
                for glob in &self.globs {
                    let mut globbed = glob.clone();
                    globbed.extend_from_slice(&e);
                    if !out.contains(&globbed) {
                        out.push(globbed);
                    }
                }
            }
            if !out.contains(&e) {
                out.push(e);
            }
        }
        out
    }
}

impl<'ast> Visit<'ast> for Aliases {
    fn visit_item_use(&mut self, node: &'ast ItemUse) {
        self.tree(&[], &node.tree);
    }

    fn visit_item_type(&mut self, node: &'ast ItemType) {
        if let Type::Path(t) = &*node.ty
            && t.qself.is_none()
        {
            let target = t
                .path
                .segments
                .iter()
                .map(|s| s.ident.unraw().to_string())
                .collect();
            self.insert(node.ident.unraw().to_string(), target);
        }
        visit::visit_item_type(self, node);
    }
}

/// The clock reads, `Instant`s and threads in `file`, by line.
#[must_use]
pub fn findings(file: &File, aliases: &Aliases) -> Vec<Finding> {
    let mut out = Vec::new();
    scan(file.to_token_stream(), aliases, &mut out);
    out.sort();
    out.dedup();
    out
}

fn is_path_sep(a: &TokenTree, b: &TokenTree) -> bool {
    matches!((a, b), (TokenTree::Punct(a), TokenTree::Punct(b))
        if a.as_char() == ':' && a.spacing() == Spacing::Joint && b.as_char() == ':')
}

fn scan(tokens: TokenStream, aliases: &Aliases, out: &mut Vec<Finding>) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut chain: Vec<(String, Span)> = Vec::new();
    let mut i = 0;
    while i < trees.len() {
        match &trees[i] {
            TokenTree::Ident(ident) => {
                let continues =
                    !chain.is_empty() && i >= 2 && is_path_sep(&trees[i - 2], &trees[i - 1]);
                if !continues {
                    judge(&mut chain, aliases, out);
                }
                chain.push((ident.unraw().to_string(), ident.span()));
            }
            TokenTree::Punct(_) if trees.get(i + 1).is_some_and(|n| is_path_sep(&trees[i], n)) => {
                i += 1; // `::`: the chain goes on if an identifier follows
            }
            TokenTree::Punct(p) => {
                judge(&mut chain, aliases, out);
                if p.as_char() == '.'
                    && let (Some(TokenTree::Ident(m)), Some(TokenTree::Group(g))) =
                        (trees.get(i + 1), trees.get(i + 2))
                    && m == "elapsed"
                    && g.delimiter() == Delimiter::Parenthesis
                {
                    out.push(Finding {
                        line: m.span().start().line,
                        written: ".elapsed()".to_owned(),
                        what: CLOCK,
                    });
                }
            }
            TokenTree::Group(g) => {
                judge(&mut chain, aliases, out);
                scan(g.stream(), aliases, out);
            }
            TokenTree::Literal(_) => judge(&mut chain, aliases, out),
        }
        i += 1;
    }
    judge(&mut chain, aliases, out);
}

/// Judges a finished path (then clears it): every suffix, expanded.
fn judge(chain: &mut Vec<(String, Span)>, aliases: &Aliases, out: &mut Vec<Finding>) {
    let Some((_, first)) = chain.first() else {
        return;
    };
    let line = first.start().line;
    let segments: Vec<String> = chain.drain(..).map(|(s, _)| s).collect();
    let (mut clock, mut instant, mut thread) = (false, false, false);
    for k in 0..segments.len() {
        for path in aliases.expansions(&segments[k..]) {
            thread |= path.len() >= 2 && path[0] == "std" && path[1] == "thread";
            clock |= path.windows(2).any(|w| {
                matches!(w[0].as_str(), "Instant" | "SystemTime")
                    && matches!(w[1].as_str(), "now" | "elapsed")
            });
            instant |= path.iter().any(|s| s == "Instant");
        }
    }
    let written = segments.join("::");
    let instant = instant && !clock;
    for (hit, what) in [(clock, CLOCK), (instant, INSTANT), (thread, THREAD)] {
        if hit {
            out.push(Finding {
                line,
                written: written.clone(),
                what,
            });
        }
    }
}

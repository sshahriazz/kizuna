//! What a shipped file names, read from its tokens (`syn`), so comments are
//! not code and a doc comment is read as one.
//!
//! - **Identifiers:** every identifier in its code, and every `{name}` a
//!   string literal captures (`format!("{base}{ME_PATH}")` names
//!   `ME_PATH`). Doc comments are not code: their words are not
//!   identifiers.
//! - **Catalog tags:** a doc comment saying ``the catalog's `X` `` or
//!   ``catalog entity `X` `` (also `derived`, `local`) claims the item it
//!   documents is the client's `X`. One doc line holds the whole tag.
//! - **Contract functions:** each free function of a contract crate, with
//!   the identifiers its body names, so a client calling
//!   `invites::preview_url(..)` reaches the `PREVIEW_PATH` it builds on.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use syn::ext::IdentExt;
use syn::{File, Item, LitStr};

/// What one file's code names.
#[derive(Debug, Default)]
pub struct Mentions {
    /// Identifiers in its code and in string literals' `{captures}`.
    pub idents: BTreeSet<String>,
    /// Catalog names its doc comments claim, in order.
    pub tags: Vec<String>,
}

/// A contract crate's free function (in its module tree, inline modules
/// included): its name and the identifiers its body names.
#[derive(Debug)]
pub struct ContractFn {
    /// The crate, as Rust spells it.
    pub krate: String,
    pub name: String,
    pub names: BTreeSet<String>,
}

/// The doc-comment phrases that tag an item as a catalog entry.
const TAGS: [&str; 4] = [
    "catalog's `",
    "catalog entity `",
    "catalog derived `",
    "catalog local `",
];

/// What `file` names.
#[must_use]
pub fn mentions(file: &File) -> Mentions {
    let mut m = Mentions::default();
    walk(file.to_token_stream(), &mut m);
    m
}

/// The free functions of `file`, a file of contract crate `krate`.
#[must_use]
pub fn functions(krate: &str, file: &File) -> Vec<ContractFn> {
    let mut out = Vec::new();
    items(krate, &file.items, &mut out);
    out
}

fn items(krate: &str, list: &[Item], out: &mut Vec<ContractFn>) {
    for item in list {
        match item {
            Item::Fn(f) => {
                let mut m = Mentions::default();
                walk(f.block.to_token_stream(), &mut m);
                out.push(ContractFn {
                    krate: krate.to_owned(),
                    name: f.sig.ident.unraw().to_string(),
                    names: m.idents,
                });
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    items(krate, inner, out);
                }
            }
            _ => {}
        }
    }
}

fn walk(tokens: TokenStream, m: &mut Mentions) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (i, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Ident(ident) => {
                m.idents.insert(ident.unraw().to_string());
            }
            TokenTree::Literal(lit) => captures(&lit.to_string(), &mut m.idents),
            TokenTree::Group(g) => {
                if g.delimiter() == Delimiter::Bracket
                    && is_attribute(&trees, i)
                    && let Some(doc) = doc_text(g.stream())
                {
                    tags(&doc, &mut m.tags);
                } else {
                    walk(g.stream(), m);
                }
            }
            TokenTree::Punct(_) => {}
        }
    }
}

/// Whether the bracket group at `i` is an attribute's: `#[..]` or `#![..]`.
fn is_attribute(trees: &[TokenTree], i: usize) -> bool {
    let punct = |at: usize, c: char| {
        at < i && matches!(trees.get(at), Some(TokenTree::Punct(p)) if p.as_char() == c)
    };
    i >= 1 && (punct(i - 1, '#') || (i >= 2 && punct(i - 1, '!') && punct(i - 2, '#')))
}

/// The text of a `doc = "…"` attribute body; `None` for any other.
fn doc_text(body: TokenStream) -> Option<String> {
    let trees: Vec<TokenTree> = body.into_iter().collect();
    match trees.as_slice() {
        [
            TokenTree::Ident(name),
            TokenTree::Punct(eq),
            TokenTree::Literal(lit),
        ] if name == "doc" && eq.as_char() == '=' => syn::parse2::<LitStr>(lit.to_token_stream())
            .ok()
            .map(|s| s.value()),
        _ => None,
    }
}

/// The `{name}` and `{name:…}` captures in a literal's source text
/// (`{{` is an escaped brace).
fn captures(literal: &str, out: &mut BTreeSet<String>) {
    let chars: Vec<char> = literal.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '{' {
            i += 1;
            continue;
        }
        if chars.get(i + 1) == Some(&'{') {
            i += 2;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while chars
            .get(end)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            end += 1;
        }
        let name: String = chars[start..end].iter().collect();
        let starts_ok = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        if starts_ok && matches!(chars.get(end), Some('}' | ':')) {
            out.insert(name);
        }
        i = end.max(i + 1);
    }
}

/// The catalog names `doc` tags.
fn tags(doc: &str, out: &mut Vec<String>) {
    for marker in TAGS {
        let mut rest = doc;
        while let Some(at) = rest.find(marker) {
            rest = &rest[at + marker.len()..];
            let Some((name, _)) = rest.split_once('`') else {
                break;
            };
            let named = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
            if named {
                out.push(name.to_owned());
            }
        }
    }
}

//! `just ledger`'s report: counts, then the gaps, grouped so a context's
//! work reads as one line.

use std::collections::BTreeMap;

use super::coverage::{Entry, Kind};
use super::inventory;
use crate::catalog::model::Roadmap;

/// Where the report's lines wrap.
pub(super) const WIDTH: usize = 100;

/// The whole report, as lines.
#[must_use]
pub fn lines(
    entries: &[Entry<'_>],
    roadmap: &Roadmap,
    inv: &inventory::Report,
    crates: usize,
    files: usize,
) -> Vec<String> {
    let mut out = vec![format!(
        "the catalog in the client ({crates} client crates, {files} shipped files):"
    )];
    for kind in Kind::ALL {
        let of: Vec<&Entry<'_>> = entries.iter().filter(|e| e.kind == kind).collect();
        let with = of.iter().filter(|e| e.client.is_some()).count();
        out.push(format!(
            "  {:<9}{with:>3} of {:>3} have a client path",
            kind.as_str(),
            of.len()
        ));
    }
    out.push(
        "no client path yet (planned: C3.9, C19–C25), by kind and context; ✅ = its slice is done:"
            .to_owned(),
    );
    let mut groups: BTreeMap<(Kind, &str), Vec<String>> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.client.is_none() && !e.no_path) {
        let context = match e.kind {
            Kind::Command | Kind::Event | Kind::Query | Kind::Endpoint => {
                e.name.split_once('.').map_or("", |(ctx, _)| ctx)
            }
            Kind::Entity | Kind::Derived | Kind::Local => "",
        };
        let done = roadmap.done.get(e.slice).copied().unwrap_or(false);
        let shown = if done {
            format!("{} ✅", e.name)
        } else {
            e.name.to_owned()
        };
        groups.entry((e.kind, context)).or_default().push(shown);
    }
    for ((kind, context), names) in &groups {
        let head = if context.is_empty() {
            format!("  {} ({}): ", kind.as_str(), names.len())
        } else {
            format!("  {} {context} ({}): ", kind.as_str(), names.len())
        };
        out.extend(wrap(&head, names));
    }
    let no_path: Vec<String> = entries
        .iter()
        .filter(|e| e.no_path)
        .map(|e| e.name.to_owned())
        .collect();
    if !no_path.is_empty() {
        out.extend(wrap("  endpoints with no http path to follow: ", &no_path));
    }
    out.push("read by nothing yet (no client path, and no catalog entry reads it):".to_owned());
    for kind in [Kind::Derived, Kind::Local] {
        let unread: Vec<String> = entries
            .iter()
            .filter(|e| e.kind == kind && !e.read())
            .map(|e| e.name.to_owned())
            .collect();
        let head = format!("  {} ({}): ", kind.as_str(), unread.len());
        out.extend(wrap(&head, &unread));
    }
    out.push(format!(
        "the screen inventory in v2: {} items on {} v1 screens; {} have a v2 phase \
         (docs/design/inventory-v2.toml)",
        inv.items, inv.screens, inv.phased
    ));
    if !inv.unphased.is_empty() {
        let screens: Vec<String> = inv
            .unphased
            .iter()
            .map(|(screen, first, count)| {
                let items = if *count == 1 { "item" } else { "items" };
                format!("{screen} ({first}; {count} {items})")
            })
            .collect();
        out.extend(wrap("  no v2 phase yet (planned: V0.3): ", &screens));
    }
    out
}

/// `head` then `items` joined by ", ", wrapped at [`WIDTH`] under `head`'s
/// indent plus two.
pub(super) fn wrap(head: &str, items: &[String]) -> Vec<String> {
    let indent = " ".repeat(head.len() - head.trim_start().len() + 2);
    let mut out = Vec::new();
    let mut line = head.to_owned();
    for (i, item) in items.iter().enumerate() {
        let piece = if i + 1 < items.len() {
            format!("{item},")
        } else {
            item.clone()
        };
        let fresh = line.trim().is_empty() || line.ends_with(": ");
        if !fresh && line.chars().count() + 1 + piece.chars().count() > WIDTH {
            out.push(line);
            line = indent.clone();
        } else if !line.ends_with(' ') {
            line.push(' ');
        }
        line.push_str(&piece);
    }
    if items.is_empty() {
        line.push_str("none");
    }
    out.push(line.trim_end().to_owned());
    out
}

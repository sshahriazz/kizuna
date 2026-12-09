//! The pairs the tokens promise: `docs/design/contrast-report.txt`, which `palette.py` writes
//! and the kit's `tests/contrast.rs` measures again. A component may draw a text or UI colour
//! on a surface only where this report checks that pair.

use std::collections::HashSet;
use std::path::PathBuf;

use kizuna_ui_kit::tokens::{Identity, Variant};

/// Every `(identity, theme, foreground, background)` the report checks.
pub struct Report {
    pairs: HashSet<(Identity, Variant, String, String)>,
}

impl Report {
    /// Reads the report from `docs/design`.
    pub fn read() -> Self {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/contrast-report.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("the contrast report, {}: {e}", path.display()));
        Self::parse(&text)
    }

    /// Reads the report's text: `######## <identity>` and `== <theme> (…)` headers, then a
    /// line per pair (`PASS fg bg #fg #bg ratio minimum`).
    pub fn parse(text: &str) -> Self {
        let mut pairs = HashSet::new();
        let (mut identity, mut variant) = (None, None);
        for line in text.lines() {
            if let Some(id) = line.strip_prefix("######## ") {
                identity = Identity::from_id(id.trim());
                continue;
            }
            if let Some(header) = line.strip_prefix("== ") {
                variant = theme(header.split(" (").next().unwrap_or_default());
                continue;
            }
            let cols: Vec<&str> = line.split_whitespace().collect();
            if let ([result, fg, bg, ..], Some(identity), Some(variant)) =
                (cols.as_slice(), identity, variant)
                && matches!(*result, "PASS" | "FAIL")
            {
                pairs.insert((identity, variant, (*fg).to_owned(), (*bg).to_owned()));
            }
        }
        assert!(!pairs.is_empty(), "the contrast report lists no pairs");
        Self { pairs }
    }

    /// Whether the report checks `fg` on `bg` in `identity`'s `variant`.
    pub fn has(&self, identity: Identity, variant: Variant, fg: &str, bg: &str) -> bool {
        self.pairs
            .contains(&(identity, variant, fg.to_owned(), bg.to_owned()))
    }
}

/// A theme by the report's header name (`High contrast dark`).
fn theme(name: &str) -> Option<Variant> {
    match name {
        "Light" => Some(Variant::Light),
        "Dark" => Some(Variant::Dark),
        "High contrast light" => Some(Variant::HighContrastLight),
        "High contrast dark" => Some(Variant::HighContrastDark),
        _ => None,
    }
}

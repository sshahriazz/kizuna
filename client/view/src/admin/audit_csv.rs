//! The audit log as a CSV file, made on the viewer's device (G119; the catalog's audit log has
//! no export command: the export is the viewer screen's own). The [`header`], then each page
//! of the log for the filters chosen ([`CsvPage`]), newest first, one row an entry: when (UTC,
//! ISO 8601), who, the action, its target, the fields it changed ("Name: Mods → Moderators",
//! joined by "; ") and the reason. A page's names are looked up with the engine; its rows are
//! made anywhere (off the main thread), so the file is written as the pages come.
//!
//! RFC 4180: a header row, fields quoted when they hold a comma, a quote or a line break
//! (quotes doubled), rows ended by CRLF; a UTF-8 byte order mark first, so spreadsheet apps
//! read names in every script. A field that a spreadsheet would run as a formula (it starts
//! with `=`, `+`, `-`, `@`, their full-width forms, a tab, a carriage return or a line feed)
//! is written after a `'`, so a name or reason someone typed is never run.

use std::collections::BTreeMap;

use kizuna_client_core::backend::PersonId;
use kizuna_client_core::backend::audit::AuditEntry;
use kizuna_client_engine::Engine;

use super::audit::{action_words, field_words};
use super::name_of;
use super::words as w;
use crate::channel::dates::Date;

/// The file's first bytes: a UTF-8 byte order mark.
const BOM: &str = "\u{feff}";
/// A day, in milliseconds.
const DAY_MS: i64 = 86_400_000;

/// The file's start: the byte order mark and the header row.
#[must_use]
pub fn header() -> String {
    let mut out = String::from(BOM);
    push_row(&mut out, w::CSV_COLUMNS.iter().map(|c| (*c).to_owned()));
    out
}

/// One page of the log to write, with the names of who did each entry: looked up where the
/// engine is (the main thread), written anywhere ([`CsvPage::rows`] reads nothing else).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CsvPage {
    entries: Vec<AuditEntry>,
    names: BTreeMap<PersonId, String>,
}

impl CsvPage {
    /// `entries` (a workspace's log; anything else is left out) and their actors' names.
    #[must_use]
    pub fn of(engine: &Engine, entries: Vec<AuditEntry>) -> Self {
        let entries: Vec<AuditEntry> = entries
            .into_iter()
            .filter(AuditEntry::is_workspace_entry)
            .collect();
        let names = entries
            .iter()
            .filter_map(|e| e.actor)
            .map(|p| (p, name_of(engine, p)))
            .collect();
        Self { entries, names }
    }

    /// How many entries it writes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Its rows, newest first, each ended by CRLF.
    #[must_use]
    pub fn rows(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            let who = e.actor.map_or_else(
                || w::SYSTEM.to_owned(),
                |p| self.names.get(&p).cloned().unwrap_or_default(),
            );
            let changes = e
                .changes
                .iter()
                .map(|c| format!("{}: {} → {}", field_words(&c.field), c.before, c.after))
                .collect::<Vec<_>>()
                .join("; ");
            push_row(
                &mut out,
                [
                    utc(e.occurred_at_ms),
                    who,
                    action_words(&e.action),
                    e.target_label.clone(),
                    changes,
                    e.reason.clone(),
                ],
            );
        }
        out
    }
}

/// The file's suggested name: "acme-audit-log-2026-12-21.csv" (the workspace's name in
/// letters, digits and dashes; the day in UTC).
#[must_use]
pub fn file_name(workspace: &str, now_ms: i64) -> String {
    let mut slug = String::new();
    for c in workspace.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let day = Date::of_day(now_ms.div_euclid(DAY_MS));
    let date = format!("{:04}-{:02}-{:02}", day.year, day.month, day.day);
    if slug.is_empty() {
        format!("audit-log-{date}.csv")
    } else {
        format!("{slug}-audit-log-{date}.csv")
    }
}

/// `ms` as "2026-12-21T10:58:03Z".
fn utc(ms: i64) -> String {
    let day = Date::of_day(ms.div_euclid(DAY_MS));
    let secs = ms.rem_euclid(DAY_MS) / 1_000;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        day.year,
        day.month,
        day.day,
        secs / 3_600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Adds one row of `fields`, ended by CRLF.
fn push_row(out: &mut String, fields: impl IntoIterator<Item = String>) {
    let mut first = true;
    for field in fields {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&cell(&field));
    }
    out.push_str("\r\n");
}

/// One field, made safe for a spreadsheet and quoted when it must be.
fn cell(raw: &str) -> String {
    let runs = raw.starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠']);
    let text = if runs {
        format!("'{raw}")
    } else {
        raw.to_owned()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_quoted_and_formulas_never_run() {
        assert_eq!(cell("Moderator"), "Moderator");
        assert_eq!(cell("spam, links"), "\"spam, links\"");
        assert_eq!(cell("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(cell("two\nlines"), "\"two\nlines\"");
        assert_eq!(cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(cell("+1"), "'+1");
        assert_eq!(cell("-5"), "'-5");
        assert_eq!(cell("@ada"), "'@ada");
        assert_eq!(cell("\nx"), "\"'\nx\"");
        assert_eq!(cell("＝SUM(A1)"), "'＝SUM(A1)");
        assert_eq!(cell("＠ada"), "'＠ada");
    }

    #[test]
    fn rows_end_with_crlf() {
        let mut out = String::new();
        push_row(&mut out, ["a".to_owned(), "b, c".to_owned()]);
        assert_eq!(out, "a,\"b, c\"\r\n");
    }

    #[test]
    fn times_are_utc_iso_8601() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        // 2026-12-21 10:58:03 UTC.
        assert_eq!(utc(1_797_850_683_000), "2026-12-21T10:58:03Z");
        assert_eq!(utc(-1_000), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn the_file_is_named_for_the_workspace_and_the_day() {
        let day = 1_797_850_683_000;
        assert_eq!(
            file_name("Kizuna Core!", day),
            "kizuna-core-audit-log-2026-12-21.csv"
        );
        assert_eq!(file_name("  ", day), "audit-log-2026-12-21.csv");
        assert_eq!(
            file_name("祭り Club", day),
            "祭り-club-audit-log-2026-12-21.csv"
        );
    }
}

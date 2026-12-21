//! The audit log as a CSV file, made on the viewer's device (G119; the catalog's audit log has
//! no export command: the export is the viewer screen's own). Every entry the log holds for
//! the filters chosen, newest first, one row each: when (UTC, ISO 8601), who, the action, its
//! target, the fields it changed ("Name: Mods → Moderators", joined by "; ") and the reason.
//!
//! RFC 4180: a header row, fields quoted when they hold a comma, a quote or a line break
//! (quotes doubled), rows ended by CRLF; a UTF-8 byte order mark first, so spreadsheet apps
//! read names in every script. A field that a spreadsheet would run as a formula (it starts
//! with `=`, `+`, `-`, `@`, a tab or a carriage return) is written after a `'`, so a name or
//! reason someone typed is never run.

use kizuna_client_core::backend::WorkspaceId;
use kizuna_client_core::backend::audit::{AuditEntry, AuditScope};
use kizuna_client_engine::Engine;

use super::audit::{action_words, field_words};
use super::name_of;
use super::words as w;
use crate::channel::dates::Date;

/// The file's first bytes: a UTF-8 byte order mark.
const BOM: &str = "\u{feff}";
/// A day, in milliseconds.
const DAY_MS: i64 = 86_400_000;

/// The CSV of `workspace`'s log as the engine holds it, and how many entries it has. Empty
/// (the header only) while the log shown is another's.
#[must_use]
pub fn audit_csv(engine: &Engine, workspace: WorkspaceId) -> (String, usize) {
    let log = engine.audit_log();
    let ours = log.query().is_some_and(|q| match &q.scope {
        AuditScope::Workspace(f) => f.workspace == workspace,
        AuditScope::Mine { .. } => false,
    });
    let entries: Vec<&AuditEntry> = if ours {
        log.entries()
            .iter()
            .filter(|e| e.is_workspace_entry())
            .collect()
    } else {
        Vec::new()
    };
    let mut out = String::from(BOM);
    push_row(&mut out, w::CSV_COLUMNS.iter().map(|c| (*c).to_owned()));
    for e in &entries {
        let who = e
            .actor
            .map_or_else(|| w::SYSTEM.to_owned(), |p| name_of(engine, p));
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
    (out, entries.len())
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
    let runs = raw.starts_with(['=', '+', '-', '@', '\t', '\r']);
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

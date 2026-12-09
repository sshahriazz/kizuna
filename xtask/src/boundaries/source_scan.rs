//! Portable crates' code reads no clock and starts no thread (ADR 038):
//! `now` comes from the caller and threads belong to the host. `Instant` as
//! a type stays legal; reading it is what is refused.
//!
//! Scanned: each portable crate's `src/`, minus its tests: files under a
//! `tests` directory, `tests.rs` and `*_tests.rs`, and code behind
//! `#[cfg(test)]`. Not scanned: the crate's own `tests/`, `benches/`,
//! `examples/` (they do not ship) and `build.rs` (it runs on the build host).
//! The scan is by line, with `//` comments (doc comments too) cut; a
//! pattern inside a string or a block comment is reported all the same.

use std::path::Path;

use anyhow::Result;

use super::rust_files;
use super::workspace::Workspace;

/// What a portable crate's code may not do, and what it is.
const CLOCK_AND_THREADS: [(&str, &str); 3] = [
    ("Instant::now", "a clock read"),
    ("SystemTime::now", "a clock read"),
    ("std::thread", "a thread"),
];

/// Test code by its path (relative to the crate's `src/`): anything in a
/// `tests` directory, `tests.rs` and `*_tests.rs`.
#[must_use]
pub fn is_test_path(rel: &Path) -> bool {
    let stem = rel.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    stem == "tests"
        || stem.ends_with("_tests")
        || rel
            .parent()
            .is_some_and(|dir| dir.components().any(|c| c.as_os_str() == "tests"))
}

/// The line with its `//` comment cut; a `//` inside a string is kept.
fn code(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// `{` minus `}` in a line of code, outside strings and the char literals
/// `'{'` and `'}'`.
fn depth_change(code: &str) -> i64 {
    let bytes = code.as_bytes();
    let mut in_string = false;
    let mut depth = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'\''
                if !in_string
                    && matches!(bytes.get(i + 1), Some(b'{' | b'}'))
                    && bytes.get(i + 2) == Some(&b'\'') =>
            {
                i += 2;
            }
            b'{' if !in_string => depth += 1,
            b'}' if !in_string => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    depth
}

/// The module an item line declares: `Some(true)` for `mod x;` (its body is
/// another file), `Some(false)` for an inline `mod x {`, `None` otherwise.
fn module_item(item: &str) -> Option<bool> {
    let mut rest = item.trim();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if rest.starts_with('(') {
            rest = rest.split_once(')').map_or("", |(_, r)| r).trim_start();
        }
    }
    let rest = rest.strip_prefix("mod ")?;
    Some(rest.trim_end().ends_with(';'))
}

/// The 1-based lines of `source` that are not test code, comments cut.
/// After `#[cfg(test)]` (and any further attributes or comments) comes
/// the item it gates: `mod x;` is skipped alone (its file is a test file),
/// an inline `mod x {` ends the scan (by convention the tests close the
/// file), and any other item is skipped to its closing brace or `;`.
/// `#![cfg(test)]` makes the whole file test code.
#[must_use]
pub fn non_test_lines(source: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut kept = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("#![cfg(test)]") {
            break;
        }
        let Some(after) = trimmed.strip_prefix("#[cfg(test)]") else {
            kept.push((i + 1, code(lines[i])));
            i += 1;
            continue;
        };
        // The gated item: on the attribute's line, or the next line that
        // is not blank, a comment or another attribute.
        let mut j = i;
        if after.trim().is_empty() {
            j += 1;
            while j < lines.len() {
                let t = lines[j].trim();
                if !(t.is_empty() || t.starts_with("//") || t.starts_with("#[")) {
                    break;
                }
                j += 1;
            }
        }
        let Some(&item_line) = lines.get(j) else {
            break;
        };
        let item = if j == i { after } else { code(item_line) };
        match module_item(item) {
            Some(true) => i = j + 1,
            Some(false) => break,
            None => match item_end(&lines, j, item) {
                Some(end) => i = end + 1,
                None => break,
            },
        }
    }
    kept
}

/// The last line of the item starting at line `start` (whose code there is
/// `first`): where its braces close, or the line ending in `;` (or `,`, for
/// a field or a match arm). A brace closing the enclosing block ends it too.
fn item_end(lines: &[&str], start: usize, first: &str) -> Option<usize> {
    let ends = |c: &str| c.trim_end().ends_with([';', ',']);
    let mut depth = depth_change(first);
    let mut opened = first.contains('{');
    if depth == 0 && (opened || ends(first)) {
        return Some(start);
    }
    for (k, line) in lines.iter().enumerate().skip(start + 1) {
        let c = code(line);
        depth += depth_change(c);
        opened |= c.contains('{');
        if depth < 0 {
            return Some(k - 1);
        }
        if depth == 0 && (opened || ends(c)) {
            return Some(k);
        }
    }
    None
}

/// Whether `code` names `pattern` as a whole path (not `MyInstant::now`
/// or `std::thread_local`).
fn names(code: &str, pattern: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(pattern).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + pattern.len()..].chars().next();
        !before.is_some_and(ident) && !after.is_some_and(ident)
    })
}

/// Clock reads and threads in the non-test code of `source`: (line,
/// pattern, what).
#[must_use]
pub fn violations(source: &str) -> Vec<(usize, &'static str, &'static str)> {
    non_test_lines(source)
        .into_iter()
        .flat_map(|(line, code)| {
            CLOCK_AND_THREADS
                .iter()
                .filter(move |(pattern, _)| names(code, pattern))
                .map(move |&(pattern, what)| (line, pattern, what))
        })
        .collect()
}

/// Scans every portable crate's shipped source; returns the problems and
/// the number of files scanned.
pub fn check(ws: &Workspace) -> Result<(Vec<String>, usize)> {
    let mut problems = Vec::new();
    let mut scanned = 0;
    for m in ws.members.values().filter(|m| m.marker == Ok(true)) {
        let src = m.dir.join("src");
        for file in rust_files(&src)? {
            if is_test_path(file.strip_prefix(&src).unwrap_or(&file)) {
                continue;
            }
            scanned += 1;
            let text = std::fs::read_to_string(&file)?;
            let shown = file.strip_prefix(&ws.root).unwrap_or(&file).display();
            for (line, pattern, what) in violations(&text) {
                problems.push(format!(
                    "{shown}:{line}: {pattern} in a portable crate: {what}; take `now` from \
                     the caller / leave threads to the host (ADR 038)"
                ));
            }
        }
    }
    Ok((problems, scanned))
}

#[cfg(test)]
mod tests;

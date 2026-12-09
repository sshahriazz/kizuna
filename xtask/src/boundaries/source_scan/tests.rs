//! What the scan refuses in one file, and what test code it cuts. The
//! module-tree walk over real files is in `tree_tests`.

use super::find::{CLOCK, INSTANT, THREAD};
use super::findings_in;

/// (line, what) of each clock read and thread in `src` (its `Instant`s
/// are [`instants`]').
fn found(src: &str) -> Vec<(usize, &'static str)> {
    findings_in(src)
        .unwrap()
        .into_iter()
        .filter(|f| f.what != INSTANT)
        .map(|f| (f.line, f.what))
        .collect()
}

/// The lines naming an `Instant` in `src`.
fn instants(src: &str) -> Vec<usize> {
    let mut lines: Vec<usize> = findings_in(src)
        .unwrap()
        .into_iter()
        .filter(|f| f.what == INSTANT)
        .map(|f| f.line)
        .collect();
    lines.dedup();
    lines
}

fn lines(src: &str) -> Vec<usize> {
    found(src).into_iter().map(|(line, _)| line).collect()
}

#[test]
fn a_clock_read_in_code_is_found_on_its_line() {
    let src = "fn f() {\n    let t = Instant::now();\n}\n";
    let f = findings_in(src).unwrap();
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(
        (f[0].line, f[0].written.as_str(), f[0].what),
        (2, "Instant::now", CLOCK)
    );
}

#[test]
fn comments_and_strings_are_fine() {
    let src = r##"
use std::time::{Duration, SystemTime};
/// Call with `Instant::now()` from the host.
fn poll(now: Moment, d: Duration, t: SystemTime) {} // not Instant::now()
// SystemTime::now() would be wrong here
/* Instant::now() in a block comment */
struct MyInstant;
fn g() { MyInstant::now(); let s = "Instant::now()"; let r = r#"std::thread"#; }
fn h() { println!("Instant::now() {}", 1); }
"##;
    assert!(found(src).is_empty(), "{:?}", found(src));
}

#[test]
fn instant_is_refused_even_as_a_type() {
    let src = "\
use std::time::Instant;
fn poll(now: tokio::time::Instant) {}
struct S { at: Option<Instant> }
type Clock = web_time::Instant;
fn later(c: Clock) {}
fn fine(now: Moment, d: MyInstant, t: SystemTime) {}
";
    assert_eq!(instants(src), vec![1, 2, 3, 4, 5]);
    assert!(found(src).is_empty(), "{:?}", found(src));
    let f = findings_in("fn f(t: std::time::Instant) {}\n").unwrap();
    assert_eq!(
        (f[0].written.as_str(), f[0].what),
        ("std::time::Instant", INSTANT)
    );
}

#[test]
fn a_clock_read_is_reported_once_not_also_as_an_instant() {
    let f = findings_in("fn f() { let t = std::time::Instant::now(); }\n").unwrap();
    let what: Vec<&str> = f.iter().map(|f| f.what).collect();
    assert_eq!(what, vec![CLOCK]);
}

#[test]
fn system_time_reads_are_found() {
    let src = "fn a() { SystemTime::now(); }\nfn b() { ::std::time::SystemTime::now(); }\n";
    assert_eq!(found(src), vec![(1, CLOCK), (2, CLOCK)]);
}

#[test]
fn threads_are_found() {
    let src = "use std::thread;\nfn f() { std::thread::spawn(|| ()); }\nstd::thread_local! {}\n";
    assert_eq!(found(src), vec![(1, THREAD), (2, THREAD)]);
}

#[test]
fn grouped_and_renamed_imports_are_followed() {
    let src = "use std::{sync::Arc, thread};\nfn f() { thread::spawn(|| ()); }\n";
    assert_eq!(found(src), vec![(1, THREAD), (2, THREAD)]);
    let src = "use std::thread::spawn;\nfn f() { spawn(|| ()); }\n";
    assert_eq!(found(src), vec![(1, THREAD), (2, THREAD)]);
    let src = "use std::time::Instant as Clock;\nfn f() { Clock::now(); }\n";
    assert_eq!(found(src), vec![(2, CLOCK)]);
    let src = "use std::time::{self as t};\nfn f() { t::Instant::now(); }\n";
    assert_eq!(found(src), vec![(2, CLOCK)]);
    let src = "type Now = std::time::Instant;\nfn f() { Now::now(); }\n";
    assert_eq!(found(src), vec![(2, CLOCK)]);
    let src = "use std as s;\nfn f() { s::thread::sleep(d); }\n";
    assert_eq!(found(src), vec![(2, THREAD)]);
    let src = "pub use std::time::Instant as Clock;\nfn f() { crate::x::Clock::now(); }\n";
    assert_eq!(found(src), vec![(2, CLOCK)]);
}

#[test]
fn elapsed_reads_the_clock() {
    let src = "\
fn a(t: Instant) -> Duration { t.elapsed() }
fn b() { UNIX_EPOCH.elapsed(); }
fn c(t: Instant) { Instant::elapsed(&t); }
fn d(t: Instant, u: Instant) { t.duration_since(u); }
";
    assert_eq!(lines(src), vec![1, 2, 3]);
}

#[test]
fn macro_bodies_are_scanned() {
    let src = "fn f() { println!(\"{:?}\", Instant::now()); }\nmacro_rules! m { () => { std::thread::yield_now() } }\n";
    assert_eq!(found(src), vec![(1, CLOCK), (2, THREAD)]);
}

#[test]
fn a_trailing_test_module_is_skipped() {
    let src = "fn f() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() { Instant::now(); }\n}\n";
    assert!(found(src).is_empty());
}

#[test]
fn code_after_a_test_module_is_scanned() {
    // client/core/src/mock_backend/mod.rs declares its tests mid-file.
    let src = "#[cfg(test)]\nmod tests;\n\nfn f() { Instant::now(); }\n";
    assert_eq!(lines(src), vec![4]);
    let src = "#[cfg(test)] pub(crate) mod tests;\nfn f() { Instant::now(); }\n";
    assert_eq!(lines(src), vec![2]);
    // An inline test module mid-file does not end the scan either.
    let src = "#[cfg(test)]\nmod support { fn t() { Instant::now(); } }\npub fn f() { Instant::now(); }\n";
    assert_eq!(lines(src), vec![3]);
}

#[test]
fn a_mid_file_test_helper_is_skipped_but_not_what_follows() {
    let src = "\
#[cfg(test)]
fn helper(
    at: u32,
) -> Instant {
    Instant::now()
}

fn real() {
    let t = Instant::now();
}
";
    assert_eq!(lines(src), vec![9]);
}

#[test]
fn quotes_and_braces_in_literals_hide_nothing() {
    // A '"' char literal, a multi-line string with a `{`: the next item is
    // still scanned.
    let src = r#"#[cfg(test)]
fn quote() -> char { '"' }
pub fn stamp() -> u128 { std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() }
#[cfg(test)]
const MD: &str = "
- item {
";
fn real() { Instant::now(); }
"#;
    assert_eq!(lines(src), vec![3, 8]);
}

#[test]
fn attributes_over_several_lines_are_skipped_with_their_item() {
    let src = "#[cfg(test)]\n#[allow(\n    clippy::unwrap_used,\n)]\n// tests\nmod tests {\n    fn t() { Instant::now(); }\n}\nfn f() { Instant::now(); }\n";
    assert_eq!(lines(src), vec![9]);
}

#[test]
fn test_only_fields_statements_arms_and_tests_are_skipped() {
    let src = "\
struct S {
    #[cfg(test)]
    at: Instant,
}
fn f(x: u8) {
    #[cfg(test)]
    let t = Instant::now();
    let s = S { #[cfg(test)] at: Instant::now() };
    match x {
        #[cfg(test)]
        0 => Instant::now(),
        _ => Instant::now(),
    };
}
#[test]
fn stray_test() { Instant::now(); }
";
    assert_eq!(lines(src), vec![12]);
}

#[test]
fn cfg_predicates_count_only_when_they_imply_test() {
    let skipped = [
        "test",
        "all(test, feature = \"x\")",
        "any(test, all(test, unix))",
    ];
    for predicate in skipped {
        let src = format!("#[cfg({predicate})]\nfn t() {{ Instant::now(); }}\n");
        assert!(found(&src).is_empty(), "{predicate}");
    }
    let scanned = [
        "not(test)",
        "any(test, feature = \"x\")",
        "feature = \"testing\"",
    ];
    for predicate in scanned {
        let src = format!("#[cfg({predicate})]\nfn t() {{ Instant::now(); }}\n");
        assert_eq!(lines(&src), vec![2], "{predicate}");
    }
}

#[test]
fn test_only_files_and_modules_are_skipped() {
    assert!(found("#![cfg(test)]\nfn t() { Instant::now(); }\n").is_empty());
    let src = "mod helpers {\n    #![cfg(test)]\n    fn t() { Instant::now(); }\n}\n";
    assert!(found(src).is_empty());
}

#[test]
fn a_file_that_does_not_parse_is_an_error() {
    assert!(findings_in("fn broken( {").is_err());
}

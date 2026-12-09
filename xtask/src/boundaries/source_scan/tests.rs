use std::path::Path;

use super::*;

fn lines(found: &[(usize, &str, &str)]) -> Vec<usize> {
    found.iter().map(|(line, _, _)| *line).collect()
}

#[test]
fn a_clock_read_in_code_is_found_on_its_line() {
    let src = "use std::time::Instant;\n\nfn f() {\n    let t = Instant::now();\n}\n";
    assert_eq!(violations(src), vec![(4, "Instant::now", "a clock read")]);
}

#[test]
fn instant_as_a_type_and_in_comments_is_fine() {
    let src = "\
use std::time::Instant;
/// Call with `Instant::now()` from the host.
fn poll(&mut self, now: Instant) {} // not Instant::now()
// SystemTime::now() would be wrong here
struct MyInstant;
fn g() { MyInstant::now(); }
";
    assert!(violations(src).is_empty(), "{:?}", violations(src));
}

#[test]
fn system_time_reads_are_found() {
    let src = "fn a() { SystemTime::now(); }\nfn b() { std::time::SystemTime::now(); }\n";
    assert_eq!(lines(&violations(src)), vec![1, 2]);
    assert!(
        violations(src)
            .iter()
            .all(|(_, p, _)| *p == "SystemTime::now")
    );
}

#[test]
fn threads_are_found() {
    let src = "use std::thread;\nfn f() { std::thread::spawn(|| ()); }\nstd::thread_local! {}\n";
    assert_eq!(
        violations(src),
        vec![
            (1, "std::thread", "a thread"),
            (2, "std::thread", "a thread"),
        ]
    );
}

#[test]
fn a_trailing_test_module_is_skipped() {
    let src = "fn f() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() { Instant::now(); }\n}\n";
    assert!(violations(src).is_empty());
}

#[test]
fn code_after_an_out_of_line_test_module_is_scanned() {
    // client/core/src/mock_backend/mod.rs declares its tests mid-file.
    let src = "#[cfg(test)]\nmod tests;\n\nfn f() { Instant::now(); }\n";
    assert_eq!(lines(&violations(src)), vec![4]);
    let src = "#[cfg(test)] pub(crate) mod tests;\nfn f() { Instant::now(); }\n";
    assert_eq!(lines(&violations(src)), vec![2]);
}

#[test]
fn a_mid_file_test_helper_is_skipped_but_not_what_follows() {
    let src = "\
#[cfg(test)]
fn helper() {
    let t = Instant::now();
}

fn real() {
    let t = Instant::now();
}
";
    assert_eq!(lines(&violations(src)), vec![7]);
}

#[test]
fn braces_in_strings_do_not_end_a_skipped_item_early() {
    let src = "\
#[cfg(test)]
fn helper() {
    let s = \"{\";
    let c = '}';
    let t = Instant::now();
}
fn real() { Instant::now(); }
";
    assert_eq!(lines(&violations(src)), vec![7]);
}

#[test]
fn further_attributes_before_the_test_module_are_skipped() {
    let src = "#[cfg(test)]\n#[allow(clippy::unwrap_used)]\n// tests\nmod tests {\n    fn t() { Instant::now(); }\n}\n";
    assert!(violations(src).is_empty());
}

#[test]
fn test_only_fields_and_statements_are_skipped() {
    let src = "\
struct S {
    #[cfg(test)]
    at: Instant,
}
fn f() {
    #[cfg(test)]
    let t = Instant::now();
    Instant::now();
}
";
    assert_eq!(lines(&violations(src)), vec![8]);
}

#[test]
fn a_test_only_file_is_skipped() {
    assert!(violations("#![cfg(test)]\nfn t() { Instant::now(); }\n").is_empty());
}

#[test]
fn a_double_slash_in_a_string_is_not_a_comment() {
    let src = "fn f() { let u = \"https://x\"; Instant::now(); }\n";
    assert_eq!(lines(&violations(src)), vec![1]);
}

#[test]
fn test_paths_are_recognised() {
    for test in [
        "a/tests/clock.rs",
        "tests.rs",
        "x_tests.rs",
        "a/tests/mod.rs",
    ] {
        assert!(is_test_path(Path::new(test)), "{test}");
    }
    for shipped in ["testsuite.rs", "contest.rs", "a/latest.rs", "mod.rs"] {
        assert!(!is_test_path(Path::new(shipped)), "{shipped}");
    }
}

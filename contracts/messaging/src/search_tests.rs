use super::*;

#[test]
fn a_query_is_words_phrases_and_filters() {
    let q = parse(r#"Deploy "release notes" from:@Ada in:#dev-ops has:file after:2026-12-01 before:2026-12-07 12:30"#)
        .unwrap();
    assert_eq!(q.words, ["deploy", "12", "30"]);
    assert_eq!(q.phrases, [vec!["release".to_owned(), "notes".to_owned()]]);
    assert_eq!(
        (q.from.as_slice(), q.channels.as_slice()),
        (&["ada".to_owned()][..], &["dev-ops".to_owned()][..])
    );
    assert_eq!(q.has, [Has::File]);
    // after: excludes the day named; before: too.
    assert_eq!(q.after_ms, Some(day_ms("2026-12-02").unwrap()));
    assert_eq!(q.before_ms, Some(day_ms("2026-12-07").unwrap()));
    assert!(q.has_text());

    // Filters alone are a query; a one-word phrase is a word.
    let only = parse("from:me has:pin").unwrap();
    assert!(!only.has_text());
    assert_eq!(parse("\"hello\"").unwrap().words, ["hello"]);
    // An unknown key is words; an unclosed quote runs to the end.
    assert_eq!(parse("http://x.io").unwrap().words, ["http", "x", "io"]);
    assert_eq!(parse("say \"hi there").unwrap().phrases.len(), 1);
    assert_eq!(parse("a a A").unwrap().words, ["a"]);
    // `in:@name`: the DM with that person (the `@` kept to say so).
    assert_eq!(parse("in:@Bo").unwrap().channels, ["@bo"]);
    assert_eq!(parse("in:@"), Err(NOTHING_TO_FIND));

    assert_eq!(parse("  "), Err(NOTHING_TO_FIND));
    assert_eq!(parse("from:"), Err(NOTHING_TO_FIND));
    assert_eq!(parse("has:gif"), Err(BAD_HAS));
    assert_eq!(parse("before:2026-02-30"), Err(BAD_DATE));
    assert_eq!(parse("after:yesterday"), Err(BAD_DATE));
    assert_eq!(parse(&"x".repeat(QUERY_MAX + 1)), Err(QUERY_TOO_LONG));
    let many: Vec<String> = (0..17).map(|i| format!("w{i}")).collect();
    assert_eq!(parse(&many.join(" ")), Err(TOO_MANY_TERMS));
}

#[test]
fn days_are_utc_midnights() {
    assert_eq!(day_ms("1970-01-01"), Some(0));
    assert_eq!(day_ms("2000-03-01"), Some(951_868_800_000));
    assert_eq!(day_ms("2024-02-29"), Some(1_709_164_800_000));
    assert_eq!(day_ms("2023-02-29"), None);
    assert_eq!(day_ms("2026-1-01"), None);
}

#[test]
fn words_match_with_a_few_typos_first_letter_right() {
    assert!(matches("deploy", "deploy"));
    assert!(matches("deploy", "dpeloy")); // a swap is one edit
    assert!(matches("deployed", "deploy")); // 2 more letters, 6-letter word
    assert!(matches("cat", "cot"));
    assert!(!matches("bat", "cat")); // the first letter must be right
    assert!(!matches("ok", "on")); // short words: exact only
    assert!(matches("deployment", "deploy")); // it begins it
    assert!(matches("planning", "plan"));
    assert!(!matches("planning", "pl")); // too short to be a prefix
    assert!(!matches("replan", "plan")); // a prefix, not any part
    assert!(!matches("deploy", "deployment"));
    assert_eq!(typos_allowed(2), 0);
    assert_eq!(typos_allowed(5), 1);
    assert_eq!(typos_allowed(6), 2);
}

#[test]
fn a_snippet_shows_the_matches_around_the_first() {
    let q = parse(r#"deploy "release notes""#).unwrap();
    let (text, marks) = snippet("Before the deploy, read the Release notes!", &q);
    assert_eq!(text, "Before the deploy, read the Release notes!");
    let marked: Vec<String> = marks
        .iter()
        .map(|h| {
            text.chars()
                .skip(h.start as usize)
                .take((h.end - h.start) as usize)
                .collect()
        })
        .collect();
    assert_eq!(marked, ["deploy", "Release notes"]);

    // A long text is cut around the first match, on one line.
    let long = format!("{}\nwe deplyo today {}", "x ".repeat(200), "y ".repeat(200));
    let (cut, marks) = snippet(&long, &q);
    assert!(cut.starts_with('…') && cut.ends_with('…'));
    assert!(!cut.contains('\n'));
    assert!(cut.chars().count() <= SNIPPET_CHARS + 2);
    let h = &marks[0];
    let got: String = cut
        .chars()
        .skip(h.start as usize)
        .take((h.end - h.start) as usize)
        .collect();
    assert_eq!(got, "deplyo");
    // Words with apostrophes and other scripts.
    // Han and hiragana one at a time, as the index's tokenizer splits
    // them; katakana and hangul stay runs.
    assert_eq!(
        words("Don't stop: 東京 café"),
        ["don't", "stop", "東", "京", "café"]
    );
    assert_eq!(words("会議は明日"), ["会", "議", "は", "明", "日"]);
    assert_eq!(words("カタカナ 한국어"), ["カタカナ", "한국어"]);
    assert_eq!(words("abc東京"), ["abc", "東", "京"]);
    // A run of ideographs is highlighted where it matches, not as one word.
    let q = parse("会議").unwrap();
    assert_eq!(q.words, ["会", "議"]);
    assert_eq!(matched("明日の会議", &q), [(3, 5)]);
}

//! Contrast: every pair in `docs/design/contrast-report.txt` (each identity, each theme),
//! measured again from the kit's own colours. Each must give the report's colours and ratio,
//! and reach its minimum: 4.5:1 for text and 3:1 for UI parts, 7:1 and 4.5:1 in high contrast.

mod support;

use kizuna_ui_kit::contrast::{Kind, composite, layered, ratio};
use kizuna_ui_kit::tokens::{Identity, Variant};

use support::{arr, design, design_path, str_of};

struct Pair<'a> {
    passes: bool,
    fg: &'a str,
    bg: &'a str,
    fg_hex: u32,
    bg_hex: u32,
    ratio: f64,
    minimum: f64,
}

fn parse(line: &str) -> Option<Pair<'_>> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    let [result, fg, bg, fg_hex, bg_hex, ratio, minimum] = cols.as_slice() else {
        return None;
    };
    if !matches!(*result, "PASS" | "FAIL") {
        return None;
    }
    let hex = |text: &str| {
        let text = text.trim_start_matches('#');
        u32::from_str_radix(&format!("{text}ff"), 16).expect("a #rrggbb colour")
    };
    Some(Pair {
        passes: *result == "PASS",
        fg,
        bg,
        fg_hex: hex(fg_hex),
        bg_hex: hex(bg_hex),
        ratio: ratio.parse().expect("a ratio"),
        minimum: minimum.parse().expect("a minimum"),
    })
}

#[test]
fn every_reported_pair_measures_the_same_and_passes() {
    let json = design();
    let theme_names: Vec<&str> = arr(&json["themes"])
        .iter()
        .map(|t| str_of(&t["name"]))
        .collect();
    let path = design_path("contrast-report.txt");
    let report = std::fs::read_to_string(&path).expect("the contrast report");
    let mut identity: Option<Identity> = None;
    let mut variant: Option<Variant> = None;
    let mut counts = [[0_usize; 4]; 3];
    let mut failures = Vec::new();
    let mut totals = 0;
    for line in report.lines() {
        if let Some(id) = line.strip_prefix("######## ") {
            identity = Identity::ALL.into_iter().find(|i| i.id() == id.trim());
            assert!(
                identity.is_some(),
                "the report names an unknown identity {id}"
            );
            continue;
        }
        if let Some(header) = line.strip_prefix("== ") {
            let name = header.split(" (").next().unwrap_or_default();
            let index = theme_names
                .iter()
                .position(|n| *n == name)
                .expect("a theme name");
            variant = Some(Variant::ALL[index]);
            continue;
        }
        if let Some(total) = summary(line, &theme_names) {
            let (Some(identity), Some(variant)) = (identity, variant) else {
                continue;
            };
            let read = counts[identity as usize][variant.index()];
            assert_eq!(
                read,
                total,
                "{identity:?} {}: pairs read vs the report's total",
                variant.id()
            );
            assert_eq!(
                json["shared"]["color"]["contrast"]["pairs_per_theme"],
                total
            );
            totals += 1;
            continue;
        }
        let Some(pair) = parse(line) else { continue };
        let (Some(identity), Some(variant)) = (identity, variant) else {
            panic!("a pair before its identity and theme: {line}");
        };
        let colors = &identity.tokens_for_tests().colors;
        let at = format!("{identity:?} {}: {} on {}", variant.id(), pair.fg, pair.bg);
        let bg = layered(pair.bg, colors, variant).unwrap_or_else(|| panic!("{at}: unknown token"));
        // A foreground is one token, laid over the background as it is drawn.
        let fg = colors
            .get(pair.fg)
            .unwrap_or_else(|| panic!("{at}: unknown token"));
        let fg = composite(fg[variant.index()], bg);
        assert_eq!(bg, pair.bg_hex, "{at}: background");
        assert_eq!(fg, pair.fg_hex, "{at}: foreground");
        let measured = ratio(fg, bg);
        assert!(
            (measured - pair.ratio).abs() < 0.006,
            "{at}: {measured:.3} vs {:.2}",
            pair.ratio
        );
        let kinds = [Kind::Text.minimum(variant), Kind::Ui.minimum(variant)];
        assert!(
            kinds.contains(&pair.minimum),
            "{at}: minimum {} is neither text nor UI",
            pair.minimum
        );
        if !pair.passes || measured < pair.minimum {
            failures.push(format!("{at}: {measured:.2}:1, needs {}", pair.minimum));
        }
        counts[identity as usize][variant.index()] += 1;
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(
        totals,
        Identity::ALL.len() * Variant::ALL.len(),
        "every theme's total was checked"
    );
    assert!(counts.iter().flatten().all(|count| *count > 0));
}

#[test]
fn the_minimums_are_the_designs() {
    let json = design();
    let minimums = &json["shared"]["color"]["contrast"]["minimums"];
    for variant in Variant::ALL {
        let (text, ui) = if variant.is_high_contrast() {
            ("high_contrast_text", "high_contrast_ui")
        } else {
            ("text", "ui")
        };
        assert_eq!(
            minimums[text],
            Kind::Text.minimum(variant),
            "{}",
            variant.id()
        );
        assert_eq!(minimums[ui], Kind::Ui.minimum(variant), "{}", variant.id());
    }
}

/// A theme's total line (`Light   283 of 283 pass`): the number of pairs.
fn summary(line: &str, theme_names: &[&str]) -> Option<usize> {
    let name = theme_names.iter().find(|name| line.starts_with(**name))?;
    let rest: Vec<&str> = line[name.len()..].split_whitespace().collect();
    match rest.as_slice() {
        [passed, "of", total, "pass"] => {
            assert_eq!(passed, total, "{line}");
            total.parse().ok()
        }
        _ => None,
    }
}

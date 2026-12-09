//! Design tokens and kit components (docs/04-DESIGN-LANGUAGE.md §9.4, §13):
//! only the UI kit spells colours; features and apps compose kit components
//! instead of hand-building pointer states, elevation and clickable divs;
//! their hand-set text styles only go down (the ratchet).

use std::collections::BTreeMap;

use anyhow::Result;

use super::layers::Layer;
use super::rust_files;
use super::workspace::Workspace;

/// The one crate allowed to define colours.
const UI_KIT: &str = "kizuna-ui-kit";
/// The Gallery shows the raw palette (swatches, contrast pairs), so it may
/// spell colours too.
const UI_GALLERY: &str = "kizuna-ui-gallery";

/// 1-based line numbers that construct a colour from a literal.
#[must_use]
pub fn colour_literals(source: &str) -> Vec<usize> {
    const PATTERNS: [&str; 4] = ["rgb(0x", "rgba(0x", "hsla(", "Rgba {"];
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or_default();
            PATTERNS.iter().any(|p| code.contains(p))
        })
        .map(|(i, _)| i + 1)
        .collect()
}

/// What features and apps may not spell by hand (docs/04-DESIGN-LANGUAGE.md
/// §9.4): pointer states and elevation belong to kit components.
const HAND_STYLED: [(&str, &str); 8] = [
    (".hover(|", "a hover state"),
    (".hover(move |", "a hover state"),
    (".active(|", "a pressed state"),
    (".active(move |", "a pressed state"),
    (".cursor_pointer()", "a pointer cursor"),
    (".pressable", "a pressable mixin"),
    (".group_hover(", "a group hover state"),
    (".shadow(", "an elevation"),
];

/// 1-based lines where a feature or app builds UI the kit owns: a clickable
/// raw `div()`, or a pointer state or elevation spelled by hand. A line (or
/// the chain it is in, for clicks) marked `// raw-ok: <why>` is let through.
#[must_use]
pub fn hand_built(source: &str) -> Vec<(usize, &'static str)> {
    fn indent(line: &str) -> usize {
        line.len() - line.trim_start().len()
    }
    fn calls_div(line: &str) -> bool {
        line.match_indices("div()").any(|(at, _)| {
            line[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        })
    }
    let lines: Vec<&str> = source.lines().collect();
    let excused = |i: usize| {
        lines[i].contains("raw-ok:")
            || (i > 0 && lines[i - 1].trim_start().starts_with("// raw-ok:"))
    };
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("//").next().unwrap_or_default();
        if excused(i) {
            continue;
        }
        if let Some((_, what)) = HAND_STYLED.iter().find(|(p, _)| code.contains(p)) {
            found.push((i + 1, *what));
            continue;
        }
        if !code.contains(".on_click(") {
            continue;
        }
        let at = indent(line);
        // The chain's head: the nearest line above at this indent or less
        // that is not itself a link of the chain (`.x(…)`) or a closing bracket.
        let head = if line.trim_start().starts_with('.') {
            let mut j = i;
            loop {
                if j == 0 {
                    break None;
                }
                j -= 1;
                let t = lines[j].trim_start();
                if t.is_empty() || t.starts_with("//") || indent(lines[j]) > at {
                    continue;
                }
                if indent(lines[j]) == at && (t.starts_with('.') || t.starts_with([')', ']', '}']))
                {
                    continue;
                }
                break Some(j);
            }
        } else {
            Some(i)
        };
        if head.is_some_and(|h| calls_div(lines[h])) {
            found.push((i + 1, "a clickable div"));
        }
    }
    found
}

/// Text styles set by hand (`.type_style(`, `.text_color(`) in `source`,
/// before its tests: in features and apps the kit's text components
/// (`kizuna_ui_kit::text`: `caption`, `strong`, `toned`…) carry them. Each
/// crate's count lives in [`RATCHET`] and may only go down.
#[must_use]
pub fn hand_styled_text(source: &str) -> usize {
    source
        .lines()
        .take_while(|line| !line.trim_start().starts_with("#[cfg(test)]"))
        .map(|line| {
            let code = line.split("//").next().unwrap_or_default();
            code.matches(".type_style(").count() + code.matches(".text_color(").count()
        })
        .sum()
}

/// Each feature's and app's hand-set text styles (see [`hand_styled_text`]).
const RATCHET: &str = "xtask/text-style-ratchet.txt";

/// `crate count` lines; `#` starts a comment.
fn read_ratchet(text: &str) -> BTreeMap<String, usize> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let count = words.next()?.parse().ok()?;
            Some((name.to_owned(), count))
        })
        .collect()
}

/// What the token, kit and ratchet checks looked at.
pub struct KitCounts {
    /// Client, feature and app source files scanned for raw colours.
    pub scanned: usize,
    /// `raw-ok:` exceptions in features and apps.
    pub excused: usize,
    /// Hand-set text styles in features and apps.
    pub hand_styled: usize,
}

/// The token, kit and ratchet checks over client, feature and app crates.
pub fn check(ws: &Workspace) -> Result<(Vec<String>, KitCounts)> {
    let root = &ws.root;
    let mut problems = Vec::new();
    let mut scanned = 0;
    let mut excused = 0;
    let mut text_styles: BTreeMap<String, usize> = BTreeMap::new();
    for m in ws.members.values() {
        let Some(layer) = m.layer else { continue };
        if !matches!(layer, Layer::Client | Layer::Feature | Layer::App)
            || m.name == UI_KIT
            || m.name == UI_GALLERY
        {
            continue;
        }
        for file in rust_files(&m.dir.join("src"))? {
            scanned += 1;
            let text = std::fs::read_to_string(&file)?;
            let shown = file.strip_prefix(root).unwrap_or(&file).display();
            for line in colour_literals(&text) {
                problems.push(format!(
                    "{shown}:{line}: raw colour; use a kizuna-ui-kit theme token (cx.theme().colors)"
                ));
            }
            if matches!(layer, Layer::Feature | Layer::App) {
                let test_file = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == "tests.rs" || n.ends_with("_tests.rs"));
                if !test_file {
                    *text_styles.entry(m.name.clone()).or_default() += hand_styled_text(&text);
                }
                excused += text.matches("raw-ok:").count();
                for (line, what) in hand_built(&text) {
                    problems.push(format!(
                        "{shown}:{line}: {what} built by hand; compose a kizuna-ui-kit component \
                         (button, list_item, card, chip, link, segment…) or mark it `// raw-ok: <why>`"
                    ));
                }
            }
        }
    }

    // The text-style ratchet: hand-set styles in features and apps only go down.
    let allowed = read_ratchet(&std::fs::read_to_string(root.join(RATCHET)).unwrap_or_default());
    for (name, &count) in &text_styles {
        let limit = allowed.get(name).copied().unwrap_or(0);
        if count > limit {
            problems.push(format!(
                "{name}: {count} text styles set by hand (`.type_style(` / `.text_color(`), \
                 {RATCHET} allows {limit}; use kizuna_ui_kit::text (caption, strong, toned…)"
            ));
        } else if count < limit {
            problems.push(format!(
                "{name}: down to {count} hand-set text styles from {limit}; \
                 lower it to {count} in {RATCHET}"
            ));
        }
    }
    let counts = KitCounts {
        scanned,
        excused,
        hand_styled: text_styles.values().sum(),
    };
    Ok((problems, counts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_set_text_styles_count_in_code_but_not_comments_or_tests() {
        let source = "\
            div().type_style(&BODY).text_color(c.text_muted)\n\
            // .text_color(c.danger) in a comment\n\
            text::caption(\"x\", theme)\n\
            #[cfg(test)]\n\
            mod tests { fn t() { div().text_color(red); } }\n";
        assert_eq!(hand_styled_text(source), 2);
    }

    #[test]
    fn the_ratchet_reads_crate_counts_and_skips_comments() {
        let text = "# per crate\nkizuna-feature-a 3\n\nkizuna-app 12 # the shell\nbroken\n";
        let read = read_ratchet(text);
        assert_eq!(read.len(), 2);
        assert_eq!(read["kizuna-feature-a"], 3);
        assert_eq!(read["kizuna-app"], 12);
    }

    #[test]
    fn hand_built_states_and_clicks_are_found() {
        let bare = "        div()\n            .id(\"a\")\n            .on_click(go)\n";
        assert_eq!(hand_built(bare), vec![(3, "a clickable div")]);
        let styled =
            "        x\n            .hover(|s| s.bg(c.bg_hover))\n            .shadow(s)\n";
        assert_eq!(
            hand_built(styled),
            vec![(2, "a hover state"), (3, "an elevation")]
        );
        let excused = "        div()\n            // raw-ok: a scrim\n            .on_click(go)\n";
        assert!(hand_built(excused).is_empty());
    }

    #[test]
    fn kit_components_are_not_hand_built() {
        let src = "            .child(\n                button(\n                    \"save\",\n                    &theme,\n                )\n                .on_click(go),\n            )\n";
        assert!(hand_built(src).is_empty());
        let item = "        list_item(id, Role::Tab, \"x\")\n            .on_click(go)\n";
        assert!(hand_built(item).is_empty());
    }

    #[test]
    fn raw_colours_are_found_but_comments_are_not() {
        let src = "let a = c.bg_app;\nlet b = rgb(0x0f_11_15);\n// rgb(0x123456) in a comment\nlet d = gpui::hsla(0.5, 0.1, 0.2, 1.0);";
        assert_eq!(colour_literals(src), vec![2, 4]);
    }
}

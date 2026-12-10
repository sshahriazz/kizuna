//! What the shortcut sheet lists, as plain data (docs/04 §9.9): the one registry's shortcuts in
//! its categories and registration order, each with its keys as this OS writes and speaks them
//! (rebound keys as rebound), and the filter over them. No window.

use gpui::{OperatingSystem, SharedString};

use crate::shortcuts::ShortcutRegistry;
use crate::text::grouped;

/// One keystroke of a shortcut: as its key cap shows it ("⌘K") and as it is spoken
/// ("Command K").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stroke {
    pub shown: SharedString,
    pub spoken: SharedString,
}

/// One row of the sheet: what a shortcut does and its keys (a sequence is one stroke per key
/// press, "⌘K then ⌘S").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The shortcut's id in the registry.
    pub id: &'static str,
    pub label: SharedString,
    pub keys: Vec<Stroke>,
    /// What screen readers hear for the row: "Show keyboard shortcuts, Command Slash".
    pub spoken: SharedString,
    /// What the filter looks in, lowercased: the action, its category and its keys.
    haystack: String,
}

/// A category of the sheet and its rows, in registration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub category: &'static str,
    pub rows: Vec<Row>,
}

/// Every bound shortcut of `registry`, grouped by category in registration order, with its
/// keys as `os` writes them. An unbound shortcut (no default keys, or keys this OS can't
/// press) isn't listed: it has nothing to show.
#[must_use]
pub fn groups(registry: &ShortcutRegistry, os: OperatingSystem) -> Vec<Group> {
    registry
        .by_category()
        .into_iter()
        .filter_map(|(category, shortcuts)| {
            let rows: Vec<Row> = shortcuts
                .into_iter()
                .filter_map(|s| {
                    let caps = registry.caps(s.id, os).filter(|c| !c.is_empty())?;
                    Some(row(s.id, s.label, category, caps))
                })
                .collect();
            (!rows.is_empty()).then_some(Group { category, rows })
        })
        .collect()
}

fn row(id: &'static str, label: &'static str, category: &str, caps: Vec<(String, String)>) -> Row {
    let keys: Vec<Stroke> = caps
        .into_iter()
        .map(|(shown, spoken)| Stroke {
            shown: shown.into(),
            spoken: spoken.into(),
        })
        .collect();
    let said: Vec<&str> = keys.iter().map(|k| k.spoken.as_ref()).collect();
    let spoken = format!("{label}, {}", said.join(" then "));
    let mut haystack = format!("{label} {category}");
    for key in &keys {
        haystack.push(' ');
        haystack.push_str(&key.shown);
        haystack.push(' ');
        haystack.push_str(&key.spoken);
    }
    Row {
        id,
        label: SharedString::new_static(label),
        keys,
        spoken: spoken.into(),
        haystack: haystack.to_lowercase(),
    }
}

impl Row {
    /// Whether every word of `query` (lowercased already) is in the row's action, category or
    /// keys.
    fn matches(&self, words: &[String]) -> bool {
        words.iter().all(|w| self.haystack.contains(w.as_str()))
    }
}

/// The rows of `groups` that match `query`: every word of it, in any case, somewhere in the
/// action, its category or its keys ("text", "lists", "⌘", "ctrl", "escape"). A group with no
/// match left goes; an empty query keeps everything.
#[must_use]
pub fn filter(groups: &[Group], query: &str) -> Vec<Group> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return groups.to_vec();
    }
    groups
        .iter()
        .filter_map(|g| {
            let rows: Vec<Row> = g
                .rows
                .iter()
                .filter(|r| r.matches(&words))
                .cloned()
                .collect();
            (!rows.is_empty()).then_some(Group {
                category: g.category,
                rows,
            })
        })
        .collect()
}

/// How many rows `groups` hold.
#[must_use]
pub fn count(groups: &[Group]) -> usize {
    groups.iter().map(|g| g.rows.len()).sum()
}

/// What a filter found, for screen readers: "1 shortcut", "12 shortcuts".
#[must_use]
pub fn found(n: usize) -> SharedString {
    let noun = if n == 1 { "shortcut" } else { "shortcuts" };
    format!("{} {noun}", grouped(n)).into()
}

/// The line under a filter that found nothing.
#[must_use]
pub fn no_match(query: &str) -> SharedString {
    format!(
        "No shortcuts match \u{201c}{}\u{201d}. Try another word.",
        query.trim()
    )
    .into()
}

/// The line on a sheet with no shortcuts at all (an app that registered none).
pub const NONE_YET: &str = "No keyboard shortcuts yet.";

#[cfg(test)]
mod tests {
    use gpui::OperatingSystem::{Linux, Mac};

    use super::*;
    use crate::shortcuts::Shortcut;
    use crate::shortcuts::actions::{FocusNext, ShowShortcuts, TextBigger};

    fn registry() -> ShortcutRegistry {
        let mut r = ShortcutRegistry::default();
        for s in [
            Shortcut::new::<ShowShortcuts>(
                "t.sheet",
                "Show shortcuts",
                "General",
                "secondary-/",
                None,
            ),
            Shortcut::new::<FocusNext>("t.next", "Next control", "Moving around", "tab", None),
            Shortcut::new::<TextBigger>("t.bigger", "Bigger text", "General", "secondary-=", None),
            Shortcut::new::<FocusNext>("t.none", "Not bound", "General", "", None),
            Shortcut::new::<FocusNext>(
                "t.keys",
                "Save the layout",
                "Panes",
                "secondary-k secondary-s",
                None,
            ),
        ] {
            r.register(s);
        }
        r
    }

    fn labels(groups: &[Group]) -> Vec<(&str, Vec<&str>)> {
        groups
            .iter()
            .map(|g| {
                (
                    g.category,
                    g.rows.iter().map(|r| r.label.as_ref()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn groups_follow_the_registry_and_leave_out_what_has_no_keys() {
        let groups = groups(&registry(), Mac);
        assert_eq!(
            labels(&groups),
            vec![
                ("General", vec!["Show shortcuts", "Bigger text"]),
                ("Moving around", vec!["Next control"]),
                ("Panes", vec!["Save the layout"]),
            ]
        );
        assert_eq!(count(&groups), 4);
    }

    #[test]
    fn keys_are_written_and_spoken_the_way_each_os_does() {
        let mac = groups(&registry(), Mac);
        let sheet = &mac[0].rows[0];
        assert_eq!(sheet.keys[0].shown.as_ref(), "⌘/");
        assert_eq!(sheet.spoken.as_ref(), "Show shortcuts, Command Slash");
        let linux = groups(&registry(), Linux);
        assert_eq!(linux[0].rows[0].keys[0].shown.as_ref(), "Ctrl+/");
        assert_eq!(
            linux[0].rows[0].spoken.as_ref(),
            "Show shortcuts, Control Slash"
        );
    }

    #[test]
    fn a_sequence_is_one_cap_per_key_press_said_with_then() {
        let groups = groups(&registry(), Mac);
        let row = &groups[2].rows[0];
        let shown: Vec<&str> = row.keys.iter().map(|k| k.shown.as_ref()).collect();
        assert_eq!(shown, ["⌘K", "⌘S"]);
        assert_eq!(
            row.spoken.as_ref(),
            "Save the layout, Command K then Command S"
        );
    }

    #[test]
    fn rebound_keys_show_as_rebound() {
        let mut r = registry();
        r.rebind("t.bigger", "secondary-shift-b", Mac).unwrap();
        let groups = groups(&r, Mac);
        let row = &groups[0].rows[1];
        assert_eq!(row.keys[0].shown.as_ref(), "⇧⌘B");
        assert_eq!(row.spoken.as_ref(), "Bigger text, Shift Command B");
    }

    #[test]
    fn the_filter_matches_every_word_in_action_category_or_keys_in_any_case() {
        let all = groups(&registry(), Mac);
        assert_eq!(filter(&all, ""), all);
        assert_eq!(filter(&all, "   "), all);
        assert_eq!(
            labels(&filter(&all, "BIGGER")),
            vec![("General", vec!["Bigger text"])]
        );
        // A category name keeps its whole group.
        assert_eq!(
            labels(&filter(&all, "moving")),
            vec![("Moving around", vec!["Next control"])]
        );
        // Keys as shown and as spoken.
        assert_eq!(
            labels(&filter(&all, "⌘/")),
            vec![("General", vec!["Show shortcuts"])]
        );
        assert_eq!(labels(&filter(&all, "command s")).len(), 2);
        // Every word must match somewhere.
        assert_eq!(
            labels(&filter(&all, "show tab")),
            Vec::<(&str, Vec<&str>)>::new()
        );
        assert!(filter(&all, "xylophone").is_empty());
    }

    #[test]
    fn counts_and_the_empty_result_read_plainly() {
        assert_eq!(found(1).as_ref(), "1 shortcut");
        assert_eq!(found(12).as_ref(), "12 shortcuts");
        assert_eq!(found(1284).as_ref(), "1,284 shortcuts");
        assert_eq!(
            no_match("  zebra ").as_ref(),
            "No shortcuts match \u{201c}zebra\u{201d}. Try another word."
        );
    }
}

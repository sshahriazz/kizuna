//! Every screen of the inventory (software design §6.3), gathered from the
//! features that draw them, and the inventory itself, read from the design
//! doc, so a test can check that every item is shown somewhere
//! (`tests/inventory.rs`, which also writes `docs/design/screen-inventory.md`).

use kizuna_ui_kit::screen::ScreenInfo;

/// Every registered screen.
#[must_use]
pub fn all() -> Vec<&'static ScreenInfo> {
    let mut all: Vec<&'static ScreenInfo> = Vec::new();
    all.extend(crate::launch::SCREENS.iter());
    all.extend(crate::update::SCREENS.iter());
    all.extend(kizuna_feature_onboarding::SCREENS.iter());
    all.extend(crate::shell::SCREENS.iter());
    all.extend(kizuna_feature_messaging::SCREENS.iter());
    all.extend(kizuna_feature_conversations::SCREENS.iter());
    all.extend(kizuna_feature_people::SCREENS.iter());
    all.extend(kizuna_feature_notifications::SCREENS.iter());
    all.extend(kizuna_feature_settings::SCREENS.iter());
    all.extend(kizuna_feature_overlays::SCREENS.iter());
    all.extend(kizuna_feature_admin::SCREENS.iter());
    all.extend(kizuna_feature_agents::SCREENS.iter());
    all
}

/// The screen with `id`.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static ScreenInfo> {
    all().into_iter().find(|s| s.id == id)
}

/// An item of the inventory: its area, its name and its parts (what the
/// parentheses list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub area: String,
    pub name: String,
    pub parts: Vec<String>,
}

impl Item {
    /// How a screen names this item in `covers`.
    #[must_use]
    pub fn key(&self) -> String {
        self.name.clone()
    }

    /// How a screen names one of its parts in `covers`: `"Item › part"`.
    #[must_use]
    pub fn part_key(&self, part: &str) -> String {
        format!("{} › {part}", self.name)
    }
}

/// The items of the §6.3 table in `doc` (the software design's text).
#[must_use]
pub fn inventory(doc: &str) -> Vec<Item> {
    let Some(start) = doc.find("### 6.3 Screen inventory") else {
        return Vec::new();
    };
    let section = &doc[start..];
    let end = section[4..].find("\n### ").map_or(section.len(), |i| i + 4);
    let mut items = Vec::new();
    for line in section[..end].lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').splitn(2, '|').collect();
        let [area, list] = cells[..] else { continue };
        let area = area.trim().replace("**", "");
        if area == "Area" || area.starts_with("---") {
            continue;
        }
        for entry in split_top(list.trim(), '·') {
            let (name, parts) = match entry.find('(') {
                Some(open) if entry.ends_with(')') => (
                    entry[..open].trim().to_owned(),
                    split_top(&entry[open + 1..entry.len() - 1], ',')
                        .into_iter()
                        .map(|p| p.trim().to_owned())
                        .filter(|p| !p.is_empty())
                        .collect(),
                ),
                _ => (entry.trim().to_owned(), Vec::new()),
            };
            items.push(Item {
                area: area.clone(),
                name,
                parts,
            });
        }
    }
    items
}

/// Splits `s` on `sep` outside parentheses and quotes.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut current = String::new();
    for ch in s.chars() {
        match ch {
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            '"' => quoted = !quoted,
            _ => {}
        }
        if ch == sep && depth == 0 && !quoted {
            out.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_parts_are_read_from_the_table() {
        let doc = "### 6.3 Screen inventory\n\n| Area | Screens |\n|---|---|\n\
            | **People** | Member list (grouped by role, lazy) · Profile popover |\n\
            | **Message pane** | Channel header (name, call (later), details) · Message list (thread summary \"12 replies · last 3m ago\", code blocks) |\n\n### 6.4 Next\n| X | not read |\n";
        let items = inventory(doc);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].area, "People");
        assert_eq!(items[0].name, "Member list");
        assert_eq!(items[0].parts, ["grouped by role", "lazy"]);
        assert!(items[1].parts.is_empty());
        assert_eq!(items[2].parts, ["name", "call (later)", "details"]);
        assert_eq!(
            items[3].parts,
            ["thread summary \"12 replies · last 3m ago\"", "code blocks"],
            "a · inside quotes doesn't split"
        );
        assert_eq!(items[2].part_key("name"), "Channel header › name");
    }

    #[test]
    fn screen_ids_are_unique() {
        let mut ids: Vec<_> = all().iter().map(|s| s.id).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}

/// Every screen, reached from the app by its id (`show_screen`), is drawn.
#[cfg(test)]
mod navigation {
    use gpui::{TestAppContext, size};

    use crate::app_view::AppView;

    /// What shows that screen `id` is drawn: its frame's (or marker's)
    /// selector; your menu is a plain menu.
    fn selector(id: &str) -> String {
        match id {
            "people.presence" => "context-menu".to_owned(),
            _ => format!("{id}:populated"),
        }
    }

    #[gpui::test]
    fn every_screen_is_reachable_by_its_id(cx: &mut TestAppContext) {
        // Panes snap open and shut: these tests check where they end up.
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (app, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
        cx.simulate_resize(size(gpui::px(1440.0), gpui::px(900.0)));
        cx.run_until_parked();
        let mut missing = Vec::new();
        for screen in super::all() {
            let shown = app.update_in(cx, |a, window, cx| a.show_screen(screen.id, window, cx));
            cx.run_until_parked();
            // Screens that ask the backend (Sessions): the mock server
            // connects and answers.
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            let selector = selector(screen.id);
            let drawn = cx
                .debug_bounds(Box::leak(selector.clone().into_boxed_str()))
                .is_some();
            if !shown || !drawn {
                missing.push(format!(
                    "{} (shown: {shown}, {selector} drawn: {drawn})",
                    screen.id
                ));
            }
        }
        assert!(missing.is_empty(), "not reachable:\n{}", missing.join("\n"));
    }

    /// Every Tab stop on every screen has a name (headless: the names the
    /// kit records as controls draw, `focus::name`; `just a11y` checks the
    /// real accessibility tree in windows).
    #[gpui::test]
    fn every_tab_stop_on_every_screen_has_a_name(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (app, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
        cx.simulate_resize(size(gpui::px(1440.0), gpui::px(900.0)));
        cx.run_until_parked();
        let mut nameless = Vec::new();
        let mut trail: Vec<String> = Vec::new();
        for screen in super::all() {
            trail.clear();
            app.update_in(cx, |a, window, cx| a.show_screen(screen.id, window, cx));
            cx.run_until_parked();
            let mut first = None;
            for stop in 0..400 {
                cx.update(|window, cx| window.focus_next(cx));
                cx.run_until_parked();
                let (focused, name) = cx.update(|window, cx| {
                    (
                        window.focused(cx),
                        kizuna_ui_kit::focus::focused_name(window, cx),
                    )
                });
                let Some(focused) = focused else { break };
                if first.as_ref() == Some(&focused) {
                    break;
                }
                first.get_or_insert(focused);
                let named = name.as_ref().is_some_and(|n| {
                    n.split_once(':')
                        .is_none_or(|(_, label)| !label.trim().is_empty())
                });
                if !named {
                    nameless.push(format!(
                        "{}: Tab stop {stop} ({}) after {:?}",
                        screen.id,
                        name.clone().map_or("no name".into(), |n| format!("{n:?}")),
                        trail.last()
                    ));
                }
                trail.push(name.map_or("?".into(), |n| n.to_string()));
            }
        }
        assert!(
            nameless.is_empty(),
            "Tab stops without a name:\n{}",
            nameless.join("\n")
        );
    }

    /// Developer → Screen state: every screen shows each of the seven.
    #[gpui::test]
    fn every_screen_shows_every_state(cx: &mut TestAppContext) {
        // Panes snap open and shut: these tests check where they end up.
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (app, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
        cx.simulate_resize(size(gpui::px(1440.0), gpui::px(900.0)));
        let mut missing = Vec::new();
        for state in kizuna_ui_kit::screen::ScreenState::ALL {
            cx.update(|_, cx| kizuna_ui_kit::screen::set_state(state, cx));
            for screen in super::all() {
                if screen.id == "people.presence" {
                    continue;
                }
                app.update_in(cx, |a, window, cx| a.show_screen(screen.id, window, cx));
                cx.run_until_parked();
                let selector = format!("{}:{}", screen.id, state.id());
                if cx
                    .debug_bounds(Box::leak(selector.clone().into_boxed_str()))
                    .is_none()
                {
                    missing.push(selector);
                }
            }
        }
        assert!(missing.is_empty(), "not drawn:\n{}", missing.join("\n"));
    }

    /// ⌘⌥O: type, Enter, and you're there.
    #[gpui::test]
    fn go_to_a_screen_by_keyboard(cx: &mut TestAppContext) {
        // Panes snap open and shut: these tests check where they end up.
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (app, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
        cx.simulate_resize(size(gpui::px(1440.0), gpui::px(900.0)));
        cx.run_until_parked();
        let shell = app.read_with(cx, |a, _| a.shell_view()).unwrap();
        cx.update(|window, cx| {
            let root = shell.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.simulate_keystrokes("secondary-alt-o");
        cx.run_until_parked();
        assert!(app.read_with(cx, |a, _| a.screen_picker_open()));
        cx.simulate_input("forum");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!app.read_with(cx, |a, _| a.screen_picker_open()));
        assert!(cx.debug_bounds("conversations.forum:populated").is_some());
    }

    /// The wheel over the picker's list scrolls the list (a scroll area
    /// inside a dialog), and nothing behind the dialog.
    #[cfg(feature = "dev-tools")]
    #[gpui::test]
    fn the_wheel_scrolls_a_list_inside_a_dialog(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (app, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
        cx.simulate_resize(size(gpui::px(1440.0), gpui::px(900.0)));
        cx.run_until_parked();
        app.update_in(cx, |a, window, cx| a.open_screen_picker(window, cx));
        cx.run_until_parked();
        let first = cx.debug_bounds("screen-option-0").expect("drawn");
        let at = first.center();
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-200.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        let moved = cx.debug_bounds("screen-option-0").expect("still drawn");
        assert!(
            moved.origin.y < first.origin.y - gpui::px(100.0),
            "the list scrolled: {first:?} -> {moved:?}"
        );
        // ↓ keeps the highlighted screen in view.
        for _ in 0..12 {
            cx.simulate_keystrokes("down");
        }
        cx.run_until_parked();
        let list = cx.debug_bounds("screens").expect("list drawn");
        let row = cx.debug_bounds("screen-option-12").expect("row drawn");
        assert!(
            row.top() >= list.top() - gpui::px(1.0)
                && row.bottom() <= list.bottom() + gpui::px(1.0),
            "highlighted row {row:?} out of the list {list:?}"
        );
    }
}

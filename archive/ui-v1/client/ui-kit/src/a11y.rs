//! Accessibility (§11.3–11.4): the OS settings the UI follows, the text size,
//! and the accessibility tree as screen readers get it.
//!
//! - [`Prefs`]: reduce motion, increase contrast, reduce transparency (from the
//!   OS, pushed by the app with [`set_os_prefs`]) and the text size (90–130 %,
//!   from the OS or the person, ⌘+ / ⌘− / ⌘0).
//! - [`follow`]: per window, applies the text size as the window's rem size;
//!   the type ramp is in rems, so all text scales and spacing does not.
//! - [`live_region`]: tells screen readers what just changed (the
//!   connection went offline, a message couldn't be sent) without moving
//!   focus.
//! - [`Snapshot`]: GPUI's AccessKit tree (`Window::debug_a11y_tree_json`) as
//!   plain data, for the Gallery inspector and the CI snapshot tests, with
//!   [`Snapshot::problems`] listing what a screen reader would trip over.
//!
//! GPUI builds the tree only while assistive technology is active. The app can
//! register an [`Activator`] (macOS: ask the window for its accessibility
//! children, as VoiceOver would) so the inspector and tests can turn it on.

use gpui::{App, Context, ElementId, Global, SharedString, Subscription, Window, px};
use serde_json::Value;

/// Smallest and largest text size, as a factor of the design sizes.
pub const TEXT_SCALE_MIN: f32 = 0.9;
pub const TEXT_SCALE_MAX: f32 = 1.3;
/// One ⌘+ / ⌘− step.
pub const TEXT_SCALE_STEP: f32 = 0.1;
/// The design's rem: type sizes are written in px at 16 px per rem.
pub const BASE_REM: f32 = 16.0;

/// Accessibility settings read from the OS.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OsPrefs {
    pub reduce_motion: bool,
    pub increase_contrast: bool,
    pub reduce_transparency: bool,
    /// The OS text size factor (1.0 where the OS has none for apps).
    pub text_scale: f32,
}

/// What the UI currently follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prefs {
    pub os: OsPrefs,
    /// The person's own text size; `None` follows the OS.
    pub text_scale_override: Option<f32>,
    /// The person asked for reduced motion in the app (on top of the OS).
    pub reduce_motion: bool,
    /// The person asked for more contrast in the app (on top of the OS).
    pub increase_contrast: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            os: OsPrefs {
                text_scale: 1.0,
                ..OsPrefs::default()
            },
            text_scale_override: None,
            reduce_motion: false,
            increase_contrast: false,
        }
    }
}

impl Prefs {
    /// The text size in effect, clamped to 90–130 %.
    #[must_use]
    pub fn text_scale(&self) -> f32 {
        clamp_scale(self.text_scale_override.unwrap_or(self.os.text_scale))
    }
}

impl Global for Prefs {}

fn clamp_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX)
    } else {
        1.0
    }
}

/// The current settings (defaults before [`init`]).
#[must_use]
pub fn prefs(cx: &App) -> Prefs {
    cx.try_global::<Prefs>().copied().unwrap_or_default()
}

pub(crate) fn init(cx: &mut App) {
    let os = OsPrefs {
        text_scale: cx.text_scale_factor(),
        ..OsPrefs::default()
    };
    cx.set_global(Prefs {
        os,
        ..Prefs::default()
    });
}

/// Records the OS settings (the app reads them at start and when it is
/// reactivated) and applies them: GPUI renders end states when motion is
/// reduced; "Follow system" switches to High contrast.
pub fn set_os_prefs(os: OsPrefs, cx: &mut App) {
    let before = prefs(cx);
    if before.os == os {
        return;
    }
    cx.set_global(Prefs { os, ..before });
    apply_motion_and_contrast(cx);
}

/// The person's own "Reduce motion" (Settings → Accessibility): on if
/// either it or the OS setting is.
pub fn set_reduce_motion(on: bool, cx: &mut App) {
    let p = prefs(cx);
    cx.set_global(Prefs {
        reduce_motion: on,
        ..p
    });
    apply_motion_and_contrast(cx);
}

/// The person's own "Increase contrast": on if either it or the OS is.
pub fn set_increase_contrast(on: bool, cx: &mut App) {
    let p = prefs(cx);
    cx.set_global(Prefs {
        increase_contrast: on,
        ..p
    });
    apply_motion_and_contrast(cx);
}

/// Applies the OS settings, or the person's, whichever asks for more.
fn apply_motion_and_contrast(cx: &mut App) {
    let p = prefs(cx);
    cx.set_reduce_motion(p.os.reduce_motion || p.reduce_motion);
    crate::theme::set_increase_contrast(p.os.increase_contrast || p.increase_contrast, cx);
    cx.refresh_windows();
}

/// Sets the person's text size (clamped); `None` goes back to the OS size.
pub fn set_text_scale(scale: Option<f32>, cx: &mut App) {
    let mut p = prefs(cx);
    // Round to whole percent so repeated steps land on 100 % exactly.
    p.text_scale_override = scale.map(|s| (clamp_scale(s) * 100.0).round() / 100.0);
    cx.set_global(p);
    cx.refresh_windows();
}

/// One step bigger or smaller (`steps` = +1 / −1).
pub fn step_text_scale(steps: i32, cx: &mut App) {
    let current = prefs(cx).text_scale();
    #[allow(clippy::cast_precision_loss)]
    set_text_scale(Some(current + steps as f32 * TEXT_SCALE_STEP), cx);
}

/// The window's rem size for the current text size.
#[must_use]
pub fn rem_size(cx: &App) -> f32 {
    BASE_REM * prefs(cx).text_scale()
}

/// Reads the OS accessibility settings (registered by the app per platform).
pub type PrefsSource = fn(&App) -> OsPrefs;

struct SourceSlot(PrefsSource);
impl Global for SourceSlot {}

/// Registers how this platform reads its settings, and reads them now.
pub fn set_prefs_source(source: PrefsSource, cx: &mut App) {
    cx.set_global(SourceSlot(source));
    refresh_os_prefs(cx);
}

/// Reads the OS settings again (when a window becomes active: the person may
/// have changed them in System Settings meanwhile).
pub fn refresh_os_prefs(cx: &mut App) {
    if let Some(source) = cx.try_global::<SourceSlot>().map(|s| s.0) {
        set_os_prefs(source(cx), cx);
    }
}

/// Call from a window's root view: keeps the window's text size in step and
/// re-reads the OS settings whenever the window becomes active.
pub fn follow<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Subscription {
    window.set_rem_size(px(rem_size(cx)));
    let size = cx.observe_global_in::<Prefs>(window, |_, window, cx| {
        window.set_rem_size(px(rem_size(cx)));
        cx.notify();
    });
    let activation = cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            refresh_os_prefs(cx);
        }
    });
    Subscription::join(size, activation)
}

/// Text a screen reader can read on its own (an AccessKit `Label`).
///
/// Plain strings are not in the accessibility tree; use this for text that is
/// not already the name of its container. `id` must be unique among the ids
/// under the nearest ancestor that has one.
#[must_use]
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> gpui::Text {
    gpui::Text::new(id.into(), text.into())
}

/// Says `message` to screen readers when it appears or changes, without
/// moving focus: a live region that takes no space and shows nothing.
/// `urgent` interrupts (errors); otherwise it waits for a pause. Keep it
/// drawn while the message stands; change the text to announce again.
#[must_use]
pub fn live_region(
    id: impl Into<ElementId>,
    message: impl Into<SharedString>,
    urgent: bool,
) -> gpui::Stateful<gpui::Div> {
    use gpui::accesskit;
    use gpui::prelude::*;
    let (role, live) = if urgent {
        (gpui::Role::Alert, accesskit::Live::Assertive)
    } else {
        (gpui::Role::Status, accesskit::Live::Polite)
    };
    gpui::div()
        .id(id)
        .role(role)
        .aria_label(message.into())
        .a11y_synthetic_children(move |b| b.parent_node().set_live(live))
        .absolute()
        .top_0()
        .left_0()
        .size_0()
        .overflow_hidden()
}

/// Turns on the accessibility tree of a window, as assistive technology would.
/// Returns `false` where the platform cannot.
pub type Activator = fn(&Window) -> bool;

struct ActivatorSlot(Activator);
impl Global for ActivatorSlot {}

/// Registers how this platform activates a window's accessibility tree.
pub fn set_activator(activator: Activator, cx: &mut App) {
    cx.set_global(ActivatorSlot(activator));
}

/// Activates the window's tree; `false` if this platform cannot (tests, or no
/// activator registered). The tree appears from the next frame on.
pub fn activate(window: &Window, cx: &App) -> bool {
    cx.try_global::<ActivatorSlot>()
        .is_some_and(|slot| (slot.0)(window))
}

/// One node of the tree, as a screen reader sees it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub role: String,
    pub label: Option<String>,
    /// Selected, toggled, expanded, level, position in set, shortcut.
    pub states: Vec<String>,
    /// Can take keyboard focus.
    pub focusable: bool,
    /// Has a click action (buttons, links, options).
    pub clickable: bool,
    /// The GPUI element id (debug builds), for finding it in code.
    pub element_id: Option<String>,
    /// Holds keyboard focus.
    pub focused: bool,
    pub children: Vec<Node>,
}

impl Node {
    /// This node and all below it, depth first, with their depth.
    #[must_use]
    pub fn walk(&self) -> Vec<(usize, &Node)> {
        let mut out = Vec::new();
        let mut stack = vec![(0, self)];
        while let Some((depth, node)) = stack.pop() {
            out.push((depth, node));
            for child in node.children.iter().rev() {
                stack.push((depth + 1, child));
            }
        }
        out
    }

    /// One line per node: `Button "Copy" [focusable]`, indented by depth.
    #[must_use]
    pub fn outline(&self) -> String {
        self.walk()
            .into_iter()
            .map(|(depth, n)| format!("{}{}", "  ".repeat(depth), n.describe()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `Button "Copy" · selected · focusable`. Long text shows its first
    /// line and how many lines follow.
    #[must_use]
    pub fn describe(&self) -> String {
        const MAX: usize = 120;
        let mut s = self.role.clone();
        if let Some(label) = &self.label {
            let mut lines = label.lines();
            let first = lines.next().unwrap_or_default();
            let mut shown: String = first.chars().take(MAX).collect();
            if shown.len() < first.len() {
                shown.push('…');
            }
            let more = lines.count();
            s.push_str(&format!(" \"{shown}\""));
            if more > 0 {
                s.push_str(&format!(" (+{more} lines)"));
            }
        }
        for state in &self.states {
            s.push_str(&format!(" · {state}"));
        }
        if self.focusable {
            s.push_str(" · focusable");
        }
        s
    }
}

/// The tree of one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub root: Node,
    /// Label path of the node holding keyboard focus.
    pub focused: Option<String>,
    /// Tab stops GPUI counted in the frame.
    pub tab_stops: usize,
}

/// Roles a person interacts with: they must have a name.
const INTERACTIVE: [&str; 12] = [
    "Button",
    "Link",
    "CheckBox",
    "RadioButton",
    "Switch",
    "ListBoxOption",
    "MenuItem",
    "Tab",
    "TextInput",
    "MultilineTextInput",
    "ComboBox",
    "Slider",
];

/// Containers that need a name to be told apart.
const NAMED_CONTAINERS: [&str; 11] = [
    "Window",
    "Document",
    "Dialog",
    "RadioGroup",
    "ListBox",
    "List",
    "Navigation",
    "Main",
    "Complementary",
    "Toolbar",
    "TabList",
];

impl Snapshot {
    /// Parses `Window::debug_a11y_tree_json`.
    ///
    /// # Errors
    /// If the JSON is not the shape GPUI writes.
    pub fn parse(json: &str) -> anyhow::Result<Self> {
        let value: Value = serde_json::from_str(json)?;
        let nodes = value
            .get("nodes")
            .and_then(Value::as_object)
            .ok_or_else(|| anyhow::anyhow!("no nodes in the accessibility dump"))?;
        let root_key = value
            .get("root")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("no root in the accessibility dump"))?;
        let focus_key = value.get("gpui_focus").and_then(Value::as_str);
        let tab_stops = value
            .pointer("/frame/tab_stop_count")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);

        let mut focused = None;
        let root = build(nodes, root_key, focus_key, &mut Vec::new(), &mut focused, 0)?;
        Ok(Self {
            root,
            focused,
            tab_stops,
        })
    }

    /// The tree without the subtrees `skip` matches (the inspector leaves
    /// itself out); their tab stops are not counted either.
    #[must_use]
    pub fn without(&self, skip: impl Fn(&Node) -> bool + Copy) -> Self {
        fn prune(node: &Node, skip: impl Fn(&Node) -> bool + Copy, removed: &mut usize) -> Node {
            let mut out = Node {
                role: node.role.clone(),
                label: node.label.clone(),
                states: node.states.clone(),
                focusable: node.focusable,
                clickable: node.clickable,
                element_id: node.element_id.clone(),
                focused: node.focused,
                children: Vec::with_capacity(node.children.len()),
            };
            for child in &node.children {
                if skip(child) {
                    *removed += child.walk().iter().filter(|(_, n)| n.focusable).count();
                } else {
                    out.children.push(prune(child, skip, removed));
                }
            }
            out
        }
        let mut removed = 0;
        let root = prune(&self.root, skip, &mut removed);
        let focus_kept = root.walk().iter().any(|(_, n)| n.focused);
        Self {
            focused: self.focused.clone().filter(|_| focus_kept),
            tab_stops: self.tab_stops.saturating_sub(removed),
            root,
        }
    }

    /// Everything a screen-reader user would trip over, as readable lines:
    /// controls and named containers without a name, and focusable elements
    /// missing from the tree (a tab stop with no role).
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut focusable = 0;
        for (_, node) in self.root.walk() {
            focusable += usize::from(node.focusable);
            let unnamed = node.label.as_deref().is_none_or(|l| l.trim().is_empty());
            let needs_name = INTERACTIVE.contains(&node.role.as_str())
                || NAMED_CONTAINERS.contains(&node.role.as_str())
                || node.focusable
                || node.clickable;
            if unnamed && needs_name {
                problems.push(format!(
                    "{} has no accessible name{}",
                    node.role,
                    node.element_id
                        .as_deref()
                        .map(|id| format!(" (element \"{id}\")"))
                        .unwrap_or_default()
                ));
            }
            if node.role == "GenericContainer" && (node.focusable || node.clickable) {
                problems.push(format!(
                    "a focusable or clickable element has no role{}",
                    node.element_id
                        .as_deref()
                        .map(|id| format!(" (element \"{id}\")"))
                        .unwrap_or_default()
                ));
            }
        }
        if focusable < self.tab_stops {
            problems.push(format!(
                "{} tab stop(s) have no accessibility node: give them an id and a role",
                self.tab_stops - focusable
            ));
        }
        problems
    }
}

/// GPUI writes ids as Rust debug output (`Name("copy")`); keep the name.
fn readable_id(id: &str) -> String {
    id.strip_prefix("Name(\"")
        .and_then(|rest| rest.strip_suffix("\")"))
        .unwrap_or(id)
        .to_owned()
}

fn build(
    nodes: &serde_json::Map<String, Value>,
    key: &str,
    focus_key: Option<&str>,
    path: &mut Vec<String>,
    focused: &mut Option<String>,
    depth: usize,
) -> anyhow::Result<Node> {
    anyhow::ensure!(depth < 256, "accessibility tree too deep");
    let raw = nodes
        .get(key)
        .ok_or_else(|| anyhow::anyhow!("node {key} missing from the dump"))?;
    let aria = raw.get("aria").cloned().unwrap_or(Value::Null);
    let text = |k: &str| aria.get(k).and_then(Value::as_str).map(str::to_owned);
    let actions: Vec<&str> = aria
        .get("on_action")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut states = Vec::new();
    if aria.get("selected").and_then(Value::as_bool) == Some(true) {
        states.push("selected".to_owned());
    }
    if let Some(toggled) = text("toggled") {
        states.push(format!("toggled {}", toggled.to_lowercase()));
    }
    if let Some(expanded) = aria.get("expanded").and_then(Value::as_bool) {
        states.push(if expanded { "expanded" } else { "collapsed" }.to_owned());
    }
    if let Some(level) = aria.get("level").and_then(Value::as_u64) {
        states.push(format!("level {level}"));
    }
    if let (Some(pos), Some(size)) = (
        aria.get("position_in_set").and_then(Value::as_u64),
        aria.get("size_of_set").and_then(Value::as_u64),
    ) {
        states.push(format!("{pos} of {size}"));
    }
    if let Some(keys) = text("keyboard_shortcut") {
        states.push(format!("keys {keys}"));
    }

    let mut node = Node {
        role: text("role").unwrap_or_else(|| "Unknown".to_owned()),
        label: text("label").or_else(|| text("value")),
        states,
        focusable: actions.contains(&"Focus"),
        clickable: actions.contains(&"Click"),
        element_id: raw
            .get("element_id")
            .and_then(Value::as_str)
            .map(readable_id),
        focused: Some(key) == focus_key,
        children: Vec::new(),
    };
    path.push(node.label.clone().unwrap_or_else(|| node.role.clone()));
    if Some(key) == focus_key {
        *focused = Some(path.join(" › "));
    }
    if let Some(children) = raw.get("children").and_then(Value::as_array) {
        for child in children.iter().filter_map(Value::as_str) {
            node.children
                .push(build(nodes, child, focus_key, path, focused, depth + 1)?);
        }
    }
    path.pop();
    Ok(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings' "Reduce motion" survives the OS settings being read again
    /// (each time a window becomes active).
    #[gpui::test]
    fn your_choices_outlast_os_changes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            set_reduce_motion(true, cx);
            set_os_prefs(
                OsPrefs {
                    text_scale: 1.0,
                    increase_contrast: true,
                    ..OsPrefs::default()
                },
                cx,
            );
            assert!(cx.reduce_motion(), "yours, though the OS has it off");
            set_reduce_motion(false, cx);
            assert!(!cx.reduce_motion());
        });
    }

    const DUMP: &str = r#"{
      "root": "a", "gpui_focus": "c",
      "frame": {"tab_stop_count": 3},
      "nodes": {
        "a": {"children": ["b", "d", "e"], "aria": {"role": "Window", "label": "Gallery"}},
        "b": {"children": ["c"], "aria": {"role": "RadioGroup", "label": "Theme"}},
        "c": {"aria": {"role": "RadioButton", "label": "Dark", "toggled": "True",
                       "position_in_set": 3, "size_of_set": 4, "on_action": ["Click", "Focus"]}},
        "d": {"element_id": "Name(\"copy\")", "aria": {"role": "Button", "on_action": ["Click", "Focus"]}},
        "e": {"element_id": "mystery", "aria": {"role": "GenericContainer", "on_action": ["Click"]}}
      }
    }"#;

    #[test]
    fn parses_the_gpui_dump_into_a_tree() {
        let snap = Snapshot::parse(DUMP).unwrap();
        assert_eq!(snap.root.role, "Window");
        assert_eq!(snap.root.children.len(), 3);
        assert_eq!(snap.focused.as_deref(), Some("Gallery › Theme › Dark"));
        let long = Node {
            role: "Label".into(),
            label: Some("first line\nsecond\nthird".into()),
            ..Node::default()
        };
        assert_eq!(long.describe(), "Label \"first line\" (+2 lines)");
        assert_eq!(
            snap.root.outline().lines().nth(2),
            Some("    RadioButton \"Dark\" · toggled true · 3 of 4 · focusable")
        );
    }

    #[test]
    fn problems_name_unlabelled_controls_and_missing_roles() {
        let problems = Snapshot::parse(DUMP).unwrap().problems();
        assert_eq!(
            problems,
            [
                "Button has no accessible name (element \"copy\")",
                "GenericContainer has no accessible name (element \"mystery\")",
                "a focusable or clickable element has no role (element \"mystery\")",
                "1 tab stop(s) have no accessibility node: give them an id and a role",
            ]
        );
    }

    #[test]
    fn without_drops_a_subtree_and_its_tab_stops() {
        let snap = Snapshot::parse(DUMP).unwrap();
        let pruned = snap.without(|n| n.role == "RadioGroup");
        assert_eq!(pruned.root.children.len(), 2);
        assert_eq!(pruned.tab_stops, 2);
        assert_eq!(pruned.focused, None, "focus was inside the dropped subtree");
        assert!(snap.root.walk().iter().any(|(_, n)| n.focused));
    }

    #[test]
    fn text_scale_is_clamped_and_overrides_the_os() {
        let mut p = Prefs::default();
        assert!((p.text_scale() - 1.0).abs() < f32::EPSILON);
        p.os.text_scale = 2.0;
        assert!((p.text_scale() - TEXT_SCALE_MAX).abs() < f32::EPSILON);
        p.text_scale_override = Some(0.5);
        assert!((p.text_scale() - TEXT_SCALE_MIN).abs() < f32::EPSILON);
        p.text_scale_override = Some(f32::NAN);
        assert!((p.text_scale() - 1.0).abs() < f32::EPSILON);
    }
}

//! Reading GPUI's accessibility dump (`Window::debug_a11y_tree_json`) into a [`Snapshot`].
//!
//! The dump is JSON, so this reads it with `serde_json` (MIT or Apache-2.0, already in the
//! workspace and in the build through GPUI); its errors are the kit's own small type, so the
//! kit takes no error crate for one function.

use serde_json::{Map, Value};

use super::snapshot::{Node, Snapshot};

/// The dump wasn't the shape GPUI writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumpError(String);

impl std::fmt::Display for DumpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the accessibility dump can't be read: {}", self.0)
    }
}

impl std::error::Error for DumpError {}

fn fail(why: impl Into<String>) -> DumpError {
    DumpError(why.into())
}

/// What a node without an `aria` object reads as.
static NULL: Value = Value::Null;

/// The deepest tree read; deeper is a broken dump, not a screen.
const MAX_DEPTH: usize = 256;

impl Snapshot {
    /// Parses `Window::debug_a11y_tree_json`.
    ///
    /// # Errors
    /// If the JSON is not the shape GPUI writes.
    pub fn parse(json: &str) -> Result<Self, DumpError> {
        let value: Value = serde_json::from_str(json).map_err(|e| fail(e.to_string()))?;
        let nodes = value
            .get("nodes")
            .and_then(Value::as_object)
            .ok_or_else(|| fail("no nodes"))?;
        let root_key = value
            .get("root")
            .and_then(Value::as_str)
            .ok_or_else(|| fail("no root"))?;
        let focus_key = value.get("gpui_focus").and_then(Value::as_str);
        let current_key = value.get("active_descendant_focus").and_then(Value::as_str);
        let tab_stops = value
            .pointer("/frame/tab_stop_count")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        let mut reader = Reader {
            nodes,
            focus_key,
            current_key,
            path: Vec::new(),
            focused: None,
        };
        let root = reader.build(root_key, 0)?;
        Ok(Self {
            root,
            focused: reader.focused,
            tab_stops,
        })
    }
}

struct Reader<'a> {
    nodes: &'a Map<String, Value>,
    focus_key: Option<&'a str>,
    /// The node a composite widget names as its active descendant (a grid's cursor cell).
    current_key: Option<&'a str>,
    /// Labels (or roles) from the root to the node being read.
    path: Vec<String>,
    focused: Option<String>,
}

impl Reader<'_> {
    fn build(&mut self, key: &str, depth: usize) -> Result<Node, DumpError> {
        if depth >= MAX_DEPTH {
            return Err(fail("the tree is too deep"));
        }
        let nodes = self.nodes;
        let raw = nodes
            .get(key)
            .ok_or_else(|| fail(format!("node {key} is missing")))?;
        let aria = raw.get("aria").unwrap_or(&NULL);
        let actions: Vec<&str> = aria
            .get("on_action")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let text = |k: &str| aria.get(k).and_then(Value::as_str).map(str::to_owned);
        let is_focus = Some(key) == self.focus_key;
        let mut states = states(aria);
        if Some(key) == self.current_key {
            states.push("current".to_owned());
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
            focused: is_focus,
            children: Vec::new(),
        };
        self.path
            .push(node.label.clone().unwrap_or_else(|| node.role.clone()));
        if is_focus {
            self.focused = Some(self.path.join(" › "));
        }
        if let Some(children) = raw.get("children").and_then(Value::as_array) {
            for child in children.iter().filter_map(Value::as_str) {
                node.children.push(self.build(child, depth + 1)?);
            }
        }
        self.path.pop();
        Ok(node)
    }
}

/// Selected, toggled, expanded, level, position in set, shortcut, and a grid's places (from 1)
/// and counts: as a screen reader says them.
fn states(aria: &Value) -> Vec<String> {
    let text = |k: &str| aria.get(k).and_then(Value::as_str);
    let number = |k: &str| aria.get(k).and_then(Value::as_u64);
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
    if let Some(level) = number("level") {
        states.push(format!("level {level}"));
    }
    if let (Some(pos), Some(size)) = (number("position_in_set"), number("size_of_set")) {
        states.push(format!("{pos} of {size}"));
    }
    if let Some(keys) = text("keyboard_shortcut") {
        states.push(format!("keys {keys}"));
    }
    if let Some(row) = number("row_index") {
        states.push(format!("row {}", row + 1));
    }
    if let Some(column) = number("column_index") {
        states.push(format!("column {}", column + 1));
    }
    if let Some(rows) = number("row_count") {
        states.push(format!("{rows} rows"));
    }
    if let Some(columns) = number("column_count") {
        states.push(format!("{columns} columns"));
    }
    states
}

/// GPUI writes ids as Rust debug output (`Name("copy")`); keep the name.
fn readable_id(id: &str) -> String {
    id.strip_prefix("Name(\"")
        .and_then(|rest| rest.strip_suffix("\")"))
        .unwrap_or(id)
        .to_owned()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const DUMP: &str = r#"{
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
    fn a_grid_says_its_counts_each_cell_its_place_and_the_cursor_is_current() {
        let grid = r#"{
          "root": "a", "gpui_focus": "a", "active_descendant_focus": "c",
          "nodes": {
            "a": {"children": ["b"], "aria": {"role": "Grid", "label": "Members",
                  "row_count": 3, "column_count": 2, "on_action": ["Focus"]}},
            "b": {"children": ["c"], "aria": {"role": "Row", "row_index": 1}},
            "c": {"aria": {"role": "GridCell", "label": "Ana Lima", "column_index": 0}}
          }
        }"#;
        let outline = Snapshot::parse(grid).unwrap().root.outline();
        assert_eq!(
            outline,
            "Grid \"Members\" · 3 rows · 2 columns · focusable\n  Row · row 2\n    \
             GridCell \"Ana Lima\" · column 1 · current"
        );
    }

    #[test]
    fn a_dump_of_the_wrong_shape_is_an_error_not_a_panic() {
        assert!(Snapshot::parse("not json").is_err());
        assert!(Snapshot::parse(r#"{"root": "a"}"#).is_err(), "no nodes");
        let missing = r#"{"root": "a", "nodes": {"a": {"children": ["z"]}}}"#;
        let error = Snapshot::parse(missing).unwrap_err();
        assert!(error.to_string().contains("node z is missing"), "{error}");
        let looped = r#"{"root": "a", "nodes": {"a": {"children": ["a"]}}}"#;
        assert!(
            Snapshot::parse(looped).is_err(),
            "a cycle stops at the depth limit"
        );
    }
}

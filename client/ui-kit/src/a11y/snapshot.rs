//! The accessibility tree as a screen reader gets it: GPUI's AccessKit dump
//! (`Window::debug_a11y_tree_json`) as plain data, for the Gallery's inspector and the
//! snapshot tests (docs/04 §11.4), with [`Snapshot::problems`] listing what a screen-reader
//! user would trip over.

use std::fmt::Write as _;

/// One node of the tree, as a screen reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Node {
    pub role: String,
    pub label: Option<String>,
    /// Selected, toggled, expanded, level, position in set, shortcut, a grid's places and
    /// counts, and "current" for a composite widget's active descendant (a grid's cursor).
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

/// The most characters of a label [`Node::describe`] shows.
const DESCRIBE_MAX: usize = 120;

impl Node {
    /// This node and all below it, depth first, with their depth.
    #[must_use]
    pub fn walk(&self) -> Vec<(usize, &Self)> {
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

    /// One line per node (`Button "Copy" · focusable`), indented by depth.
    #[must_use]
    pub fn outline(&self) -> String {
        self.walk()
            .into_iter()
            .map(|(depth, n)| format!("{}{}", "  ".repeat(depth), n.describe()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `Button "Copy" · selected · focusable`. Long text shows its first line and how many
    /// lines follow.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut s = self.role.clone();
        if let Some(label) = &self.label {
            let mut lines = label.lines();
            let first = lines.next().unwrap_or_default();
            let mut shown: String = first.chars().take(DESCRIBE_MAX).collect();
            if shown.len() < first.len() {
                shown.push('…');
            }
            let more = lines.count();
            let _ = write!(s, " \"{shown}\"");
            if more > 0 {
                let _ = write!(s, " (+{more} lines)");
            }
        }
        for state in &self.states {
            let _ = write!(s, " · {state}");
        }
        if self.focusable {
            s.push_str(" · focusable");
        }
        s
    }
}

/// The tree of one frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub root: Node,
    /// The label path of the node holding keyboard focus (`Gallery › Theme › Dark`).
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
    /// The tree without the subtrees `skip` matches (the inspector leaves itself out); their
    /// Tab stops are not counted either.
    #[must_use]
    pub fn without(&self, skip: impl Fn(&Node) -> bool + Copy) -> Self {
        fn prune(node: &Node, skip: impl Fn(&Node) -> bool + Copy, removed: &mut usize) -> Node {
            let mut out = Node {
                children: Vec::with_capacity(node.children.len()),
                ..node.clone_shallow()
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

    /// Everything a screen-reader user would trip over, as readable lines: controls and named
    /// containers without a name, focusable or clickable elements without a role, and Tab
    /// stops missing from the tree.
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
                    node.located()
                ));
            }
            if node.role == "GenericContainer" && (node.focusable || node.clickable) {
                problems.push(format!(
                    "a focusable or clickable element has no role{}",
                    node.located()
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

impl Node {
    /// The node without its children.
    fn clone_shallow(&self) -> Self {
        Self {
            role: self.role.clone(),
            label: self.label.clone(),
            states: self.states.clone(),
            focusable: self.focusable,
            clickable: self.clickable,
            element_id: self.element_id.clone(),
            focused: self.focused,
            children: Vec::new(),
        }
    }

    /// ` (element "copy")`, or nothing without an element id.
    fn located(&self) -> String {
        self.element_id
            .as_deref()
            .map(|id| format!(" (element \"{id}\")"))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::tests::DUMP;
    use super::*;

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
}

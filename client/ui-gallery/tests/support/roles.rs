//! Roles a preview may show (docs/04 §11.3): every node has a real role, and whatever takes
//! keyboard focus is something a person operates. The kit's [`Snapshot::problems`] already
//! names unnamed controls and focusable nodes without a role; this adds what a Tab stop may be.
//!
//! [`Snapshot::problems`]: kizuna_ui_kit::a11y::Snapshot::problems

use kizuna_ui_kit::a11y::Node;

/// AccessKit roles a Tab stop may have: controls, fields, the items of a set, and composite
/// widgets that take focus as a whole and move it among their items with the arrow keys (a
/// virtual list, a grid; WAI-ARIA's composite pattern).
pub const OPERABLE: [&str; 35] = [
    "Button",
    "DefaultButton",
    "Link",
    "CheckBox",
    "RadioButton",
    "Switch",
    "ToggleButton",
    "ListBoxOption",
    "MenuItem",
    "MenuItemCheckBox",
    "MenuItemRadio",
    "Tab",
    "TreeItem",
    "Row",
    "Cell",
    "TextInput",
    "MultilineTextInput",
    "PasswordInput",
    // A time of day in segments (the time field): one Tab stop, the arrows inside it.
    "TimeInput",
    "SearchInput",
    "EmailInput",
    "NumberInput",
    "PhoneNumberInput",
    "UrlInput",
    "ComboBox",
    "EditableComboBox",
    "Slider",
    "SpinButton",
    // A focusable separator that resizes the panes beside it (arrow keys).
    "Splitter",
    "List",
    "ListBox",
    "Grid",
    "TreeGrid",
    "Tree",
    "Table",
];

/// What is wrong with the roles under `root`, as readable lines.
pub fn check(root: &Node) -> Vec<String> {
    let mut problems = Vec::new();
    for (_, node) in root.walk() {
        let line = node.describe();
        if node.role == "Unknown" {
            problems.push(format!("{line}: a node without a role"));
        }
        if node.focusable && !OPERABLE.contains(&node.role.as_str()) {
            problems.push(format!(
                "{line}: takes keyboard focus, but a {} is not something a person operates",
                node.role
            ));
        }
    }
    problems
}

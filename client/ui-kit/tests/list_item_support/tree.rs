//! The window's accessibility tree, read as a screen reader hears it.

use gpui::VisualTestContext;
use kizuna_ui_kit::a11y::{Node, Snapshot};

/// The window's accessibility dump, as GPUI writes it.
pub fn dump(cx: &mut VisualTestContext) -> serde_json::Value {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    serde_json::from_str(&json).expect("the dump is JSON")
}

/// The window's accessibility tree, as a screen reader hears it now.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The node with `role` and `label`.
pub fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}

/// The node with `role` and `label`, which must be there.
pub fn node<'a>(tree: &'a Snapshot, role: &str, label: &str) -> &'a Node {
    find(tree, role, label)
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
}

/// The labels of every node with `role`.
pub fn labels(tree: &Snapshot, role: &str) -> Vec<String> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .filter(|node| node.role == role)
        .filter_map(|node| node.label.clone())
        .collect()
}

/// The label of the row screen readers follow while focus stays on its container (the active
/// descendant), if one is reported.
pub fn active_descendant(cx: &mut VisualTestContext) -> Option<String> {
    let dump = dump(cx);
    let key = dump.get("active_descendant_focus")?.as_str()?;
    dump.get("nodes")?
        .get(key)?
        .get("aria")?
        .get("label")?
        .as_str()
        .map(str::to_owned)
}

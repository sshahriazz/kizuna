//! Headless accessibility checks of the Gallery (T2, docs/04 §11.4 item 1), in a headless GPUI
//! window with a screen reader connected (`simulate_accessibility_activation`; no real window
//! opens). Each loops over the registry, so a new component is covered as soon as it is
//! registered:
//!
//! - every registered component's preview, in every identity and theme: nothing a
//!   screen-reader user would trip over ([`Snapshot::problems`]: a control or named container
//!   without a name, a focusable or clickable element without a role, a Tab stop missing from
//!   the tree), roles that are real and Tab stops that are controls (`support/roles.rs`), the
//!   same tree in all four themes of an identity, and that tree as its checked-in snapshot
//!   (`tests/a11y/<component>.txt`, the default identity's; `<component>.<identity>.txt` for an
//!   identity whose sizes change what is shown, as a virtual list's visible rows; `just
//!   a11y-accept` rewrites them);
//! - a focus walk: Tab reaches every focusable control of every preview, and every Tab stop it
//!   lands on is in the tree with a name. A composite widget (toolbar, tab list, menu, radio
//!   group, list box, grid, tree) is one Tab stop with roving focus inside (docs/04 §11.2), so
//!   Tab reaching one of its items counts for all; its arrows are its kit tests' to drive;
//! - every Gallery page, without problems;
//! - overlays a preview opens (`tests/a11y/open/<component>.txt`): the open emoji picker's
//!   tree, its own snapshot, without problems.
//!
//! The focus walk is T2's part of docs/04 §11.4.1's "focus-order walks and keyboard-only drives
//! of every component in the Gallery". The keyboard-only drives are each kit component's own
//! behaviour tests (`client/ui-kit/tests/`), which drive it by keyboard; this file doesn't
//! repeat them generically.
//!
//! [`Snapshot::problems`]: kizuna_ui_kit::a11y::Snapshot::problems

mod support;

use gpui::TestAppContext;
use kizuna_ui_gallery::Page;
use kizuna_ui_kit::registry::COMPONENTS;
use kizuna_ui_kit::tokens::Identity;
use support::{baseline, roles};

#[gpui::test]
fn every_preview_is_named_has_real_roles_and_matches_its_snapshot(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let mut failures = Vec::new();
    let mut names = Vec::new();
    for (index, entry) in COMPONENTS.iter().enumerate() {
        support::show(&gallery, vcx, Page::Component(index));
        let slug = support::slug(entry);
        // Per identity: its tree in its first theme.
        let mut trees: Vec<(Identity, String)> = Vec::new();
        for (identity, variant) in support::appearances() {
            support::set(vcx, identity, variant);
            let at = format!("{} in {} {}", entry.name, identity.name(), variant.id());
            let tree = support::snapshot(vcx);
            failures.extend(tree.problems().into_iter().map(|p| format!("{at}: {p}")));
            let Some(preview) = support::preview(&tree, entry) else {
                failures.push(format!("{at}: no group named after it in the tree"));
                continue;
            };
            failures.extend(
                roles::check(preview)
                    .into_iter()
                    .map(|p| format!("{at}: {p}")),
            );
            let outline = preview.outline();
            match trees.iter().find(|(i, _)| *i == identity) {
                None => trees.push((identity, outline)),
                Some((_, seen)) if *seen != outline => failures.push(format!(
                    "{at}: the tree changes with the theme\n{}",
                    baseline::diff(seen, &outline)
                )),
                Some(_) => {}
            }
        }
        // The default identity's tree is the snapshot; another identity has its own only where
        // its tree differs.
        let default = trees.first().map(|(_, tree)| tree.clone());
        for (i, (identity, tree)) in trees.iter().enumerate() {
            let name = if i == 0 {
                slug.clone()
            } else if Some(tree) != default.as_ref() {
                format!("{slug}.{}", identity.id())
            } else {
                continue;
            };
            if let Err(failure) = baseline::check(&name, tree) {
                failures.push(failure);
            }
            names.push(name);
        }
    }
    failures.extend(baseline::orphans(&names));
    support::assert_none("accessibility of the previews", &failures);
}

#[gpui::test]
fn tab_reaches_every_control_of_every_preview_and_each_stop_is_named(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let mut failures = Vec::new();
    for (index, entry) in COMPONENTS.iter().enumerate() {
        support::show(&gallery, vcx, Page::Component(index));
        let tree = support::snapshot(vcx);
        let Some(preview) = support::preview(&tree, entry) else {
            failures.push(format!(
                "{}: no group named after it in the tree",
                entry.name
            ));
            continue;
        };
        let controls = controls(preview);
        // Once round the window: every Tab stop it has.
        let mut reached = Vec::new();
        for step in 1..=tree.tab_stops {
            vcx.simulate_keystrokes("tab");
            let now = support::snapshot(vcx);
            let Some(node) = support::focused(&now) else {
                failures.push(format!(
                    "{}: Tab stop {step} is not in the accessibility tree (focus: {})",
                    entry.name,
                    now.focused.as_deref().unwrap_or("none")
                ));
                continue;
            };
            if node.label.as_deref().is_none_or(|l| l.trim().is_empty()) {
                failures.push(format!(
                    "{}: Tab stop {step} has no name: {}",
                    entry.name,
                    node.describe()
                ));
            }
            let inside = support::preview(&now, entry)
                .is_some_and(|p| p.walk().iter().any(|(_, n)| n.focused));
            if inside {
                reached.push(key(node));
            }
        }
        let missed = controls.iter().filter(|(control, composite)| {
            !reached.contains(control)
                && composite.is_none_or(|group| {
                    !controls
                        .iter()
                        .any(|(other, g)| *g == Some(group) && reached.contains(other))
                })
        });
        for (control, _) in missed {
            failures.push(format!(
                "{}: Tab never reaches {control} ({} of {} controls reached)",
                entry.name,
                reached.len(),
                controls.len()
            ));
        }
    }
    support::assert_none("the focus walk", &failures);
}

/// Roles of composite widgets: one Tab stop, arrows inside (docs/04 §11.2).
const COMPOSITES: [&str; 8] = [
    "Toolbar",
    "TabList",
    "Menu",
    "MenuBar",
    "RadioGroup",
    "ListBox",
    "Grid",
    "Tree",
];

/// Every focusable control under `root`, with the composite widget it sits in (numbered in
/// tree order), if any.
fn controls(root: &kizuna_ui_kit::a11y::Node) -> Vec<(String, Option<usize>)> {
    fn visit(
        node: &kizuna_ui_kit::a11y::Node,
        composite: Option<usize>,
        next: &mut usize,
        out: &mut Vec<(String, Option<usize>)>,
    ) {
        let composite = if COMPOSITES.contains(&node.role.as_str()) {
            *next += 1;
            Some(*next)
        } else {
            composite
        };
        if node.focusable {
            out.push((key(node), composite));
        }
        for child in &node.children {
            visit(child, composite, next, out);
        }
    }
    let mut out = Vec::new();
    visit(root, None, &mut 0, &mut out);
    out
}

/// A control, by its element id (debug builds record it) and what a screen reader says.
fn key(node: &kizuna_ui_kit::a11y::Node) -> String {
    match &node.element_id {
        Some(id) => format!("{} (element \"{id}\")", node.describe()),
        None => node.describe(),
    }
}

#[gpui::test]
fn every_gallery_page_has_no_accessibility_problems(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let mut failures = Vec::new();
    for page in Page::all() {
        support::show(&gallery, vcx, page);
        let tree = support::snapshot(vcx);
        failures.extend(
            tree.problems()
                .into_iter()
                .map(|p| format!("{}: {p}", page.name())),
        );
    }
    support::assert_none("the Gallery's pages", &failures);
}

#[gpui::test]
fn the_open_emoji_picker_matches_its_snapshot(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let index = COMPONENTS
        .iter()
        .position(|entry| entry.name == "Emoji picker")
        .expect("registered");
    support::show(&gallery, vcx, Page::Component(index));
    let chip = vcx.debug_bounds("picker-add").expect("the add chip");
    vcx.simulate_click(chip.center(), gpui::Modifiers::none());
    vcx.run_until_parked();
    let tree = support::snapshot(vcx);
    let picker = tree
        .root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == "Dialog" && node.label.as_deref() == Some("Add a reaction"))
        .expect("the picker is open");
    let mut failures: Vec<String> = tree.problems();
    // The dialog itself holds focus between its controls (the overlay's container, which
    // focus::leave_keys tracks): never a Tab stop, as WAI-ARIA's dialog pattern allows, so the
    // Tab-stop roles are checked from its children down.
    assert!(picker.focusable, "the picker's container holds focus");
    failures.extend(picker.children.iter().flat_map(roles::check));
    if let Err(failure) = baseline::check("open/emoji-picker", &picker.outline()) {
        failures.push(failure);
    }
    support::assert_none("the open emoji picker", &failures);
}

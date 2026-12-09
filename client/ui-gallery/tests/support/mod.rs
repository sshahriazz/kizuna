//! Shared by the Gallery's accessibility and contrast tests (T2): the Gallery in a headless
//! window (no real window opens) with a screen reader connected, on a component's page, in one
//! identity and theme; its accessibility tree as the kit's [`Snapshot`].

#![allow(dead_code)]

pub mod baseline;
pub mod pairs;
pub mod report;
pub mod roles;
pub mod scene;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_ui_gallery::{Gallery, Page};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::registry::Entry;
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

/// The Gallery in a headless window tall enough that no preview is cut off by the page's
/// scroll, with the accessibility tree on (as a screen reader turns it on).
pub fn open(cx: &mut TestAppContext) -> (Entity<Gallery>, &mut VisualTestContext) {
    cx.update(kizuna_ui_gallery::init);
    let (gallery, vcx) = cx.add_window_view(Gallery::new);
    // The title the Gallery's window has (`kizuna_ui_gallery::open`): the window's name.
    vcx.update(|window, _| window.set_window_title("Kizuna Gallery"));
    vcx.simulate_resize(size(px(1600.), px(4000.)));
    vcx.simulate_accessibility_activation();
    vcx.run_until_parked();
    (gallery, vcx)
}

/// Shows `page`.
pub fn show(gallery: &Entity<Gallery>, vcx: &mut VisualTestContext, page: Page) {
    vcx.update(|_, cx| gallery.update(cx, |gallery, cx| gallery.show(page, cx)));
    vcx.run_until_parked();
}

/// Every identity in every theme (the comfortable density: density changes sizes, not roles,
/// names or colours).
pub fn appearances() -> impl Iterator<Item = (Identity, Variant)> {
    Identity::ALL
        .into_iter()
        .flat_map(|identity| Variant::ALL.into_iter().map(move |v| (identity, v)))
}

/// Shows `identity` in `variant`.
pub fn set(vcx: &mut VisualTestContext, identity: Identity, variant: Variant) {
    let preferences = Preferences {
        identity: Some(identity),
        mode: if variant.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        },
        contrast: if variant.is_high_contrast() {
            Contrast::High
        } else {
            Contrast::Standard
        },
        density: Density::Comfortable,
    };
    vcx.update(|_, cx| theme::set_preferences(preferences, cx));
    vcx.run_until_parked();
}

/// The window's tree as of a fresh frame.
pub fn snapshot(vcx: &mut VisualTestContext) -> Snapshot {
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    let json = vcx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree (the screen reader is connected)");
    Snapshot::parse(&json).unwrap_or_else(|e| panic!("{e}"))
}

/// The preview of `entry` in `tree`: the Gallery's group named after the component.
pub fn preview<'a>(tree: &'a Snapshot, entry: &Entry) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == "Group" && node.label.as_deref() == Some(entry.name))
}

/// The node holding keyboard focus.
pub fn focused(tree: &Snapshot) -> Option<&Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.focused)
}

/// `entry`'s file name in the snapshots (`press-specimen`).
pub fn slug(entry: &Entry) -> String {
    entry
        .name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// The debug selector of `entry`'s preview (GPUI's test lookups take `&'static str`).
pub fn preview_selector(entry: &Entry) -> &'static str {
    Box::leak(format!("preview-{}", entry.name).into_boxed_str())
}

/// Fails with every problem at once, one per line.
pub fn assert_none(what: &str, failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{what}: {} problem(s)\n{}",
        failures.len(),
        failures.join("\n")
    );
}

//! The registry's rules, without a window (ported from v1).

use gpui::{Keystroke, OperatingSystem};

use super::actions::{FocusNext, ShowShortcuts, kit_shortcuts};
use super::{RebindError, Shortcut, ShortcutRegistry, portable};

fn registry() -> ShortcutRegistry {
    let mut r = ShortcutRegistry::default();
    r.register(Shortcut::new::<ShowShortcuts>(
        "a.sheet",
        "Show shortcuts",
        "General",
        "secondary-/",
        None,
    ));
    r.register(Shortcut::new::<FocusNext>(
        "a.next",
        "Next control",
        "Navigation",
        "tab",
        None,
    ));
    r.register(Shortcut::new::<FocusNext>(
        "a.down",
        "Down in a list",
        "Lists",
        "down",
        Some("Roving"),
    ));
    r
}

#[test]
fn displays_keys_the_way_each_os_writes_them() {
    let mut r = registry();
    r.register(Shortcut::new::<FocusNext>(
        "a.f6",
        "Back a pane",
        "Navigation",
        "shift-f6",
        None,
    ));
    r.register(Shortcut::new::<FocusNext>(
        "a.esc", "Close", "General", "escape", None,
    ));
    let (mac, linux) = (OperatingSystem::Mac, OperatingSystem::Linux);
    let show = |id, os| r.display(id, os);
    assert_eq!(show("a.sheet", mac).as_deref(), Some("⌘/"));
    assert_eq!(show("a.sheet", linux).as_deref(), Some("Ctrl+/"));
    assert_eq!(show("a.down", mac).as_deref(), Some("↓"));
    assert_eq!(show("a.f6", mac).as_deref(), Some("⇧F6"));
    assert_eq!(show("a.f6", linux).as_deref(), Some("Shift+F6"));
    assert_eq!(show("a.next", mac).as_deref(), Some("⇥"));
    assert_eq!(show("a.next", linux).as_deref(), Some("Tab"));
    assert_eq!(show("a.esc", mac).as_deref(), Some("Esc"));
    // Screen readers get aria-keyshortcuts syntax.
    assert_eq!(r.aria_keys("a.sheet", mac).as_deref(), Some("Meta+/"));
    assert_eq!(r.aria_keys("a.sheet", linux).as_deref(), Some("Control+/"));
    assert_eq!(r.aria_keys("a.down", mac).as_deref(), Some("ArrowDown"));
    assert_eq!(r.aria_keys("a.f6", mac).as_deref(), Some("Shift+F6"));
}

#[test]
fn rebinding_checks_keys_and_conflicts_in_the_same_context() {
    let mut r = registry();
    let mac = OperatingSystem::Mac;
    assert_eq!(
        r.rebind("a.sheet", "tab", mac),
        Err(RebindError::Conflict {
            keys: "tab".into(),
            with: "Next control"
        })
    );
    // `cmd-/` is the same key as `secondary-/` on macOS.
    assert!(matches!(
        r.rebind("a.next", "cmd-/", mac),
        Err(RebindError::Conflict { .. })
    ));
    // Same keys in another context are fine (a list's ↓ is not a global ↓).
    assert_eq!(r.rebind("a.next", "down", mac), Ok(()));
    assert_eq!(r.keys("a.next"), Some("down"));
    for bad in ["cmd-nonsense", "cmd-a-b", "cmd-"] {
        assert!(
            matches!(
                r.rebind("a.next", bad, mac),
                Err(RebindError::InvalidKeys(_))
            ),
            "{bad}"
        );
    }
    for typing in ["x", "shift-x", "space"] {
        assert!(
            matches!(
                r.rebind("a.next", typing, mac),
                Err(RebindError::NeedsModifier(_))
            ),
            "{typing}"
        );
    }
    assert_eq!(r.rebind("a.next", "alt-x", mac), Ok(()));
    assert_eq!(r.rebind("a.next", "f13", mac), Ok(()));
    assert_eq!(r.rebind("a.next", "cmd-k cmd-s", mac), Ok(()), "sequences");
    assert!(matches!(
        r.rebind("nope", "f1", mac),
        Err(RebindError::UnknownShortcut(_))
    ));
    r.reset("a.next");
    assert_eq!(r.keys("a.next"), Some("tab"));
    r.rebind("a.next", "", mac).unwrap();
    assert_eq!(r.keys("a.next"), None, "unbound");
}

#[test]
fn conflicts_are_reported() {
    let mut r = registry();
    r.register(Shortcut::new::<FocusNext>(
        "a.dup",
        "Duplicate",
        "General",
        "cmd-/",
        None,
    ));
    let conflicts = r.conflicts(OperatingSystem::Mac);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].ids, vec!["a.sheet", "a.dup"]);
}

#[test]
fn groups_keep_registration_order() {
    let r = registry();
    let groups: Vec<_> = r
        .by_category()
        .into_iter()
        .map(|(c, l)| (c, l.len()))
        .collect();
    assert_eq!(groups, [("General", 1), ("Navigation", 1), ("Lists", 1)]);
}

#[test]
fn the_kit_shortcuts_have_no_conflicts_on_any_os() {
    let mut r = ShortcutRegistry::default();
    for s in kit_shortcuts() {
        r.register(s);
    }
    for os in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Linux,
    ] {
        let conflicts = r.conflicts(os);
        assert!(conflicts.is_empty(), "{os:?}: {conflicts:?}");
        for s in r.all() {
            if r.keys(s.id).is_some() {
                assert!(r.display(s.id, os).is_some(), "{} shows on {os:?}", s.id);
            }
        }
    }
}

#[test]
#[should_panic(expected = "registered twice")]
#[cfg(debug_assertions)]
fn an_id_registered_twice_is_a_programming_error() {
    let mut r = registry();
    r.register(Shortcut::new::<FocusNext>(
        "a.next", "Again", "General", "f2", None,
    ));
}

#[test]
fn another_devices_rebindings_replace_these_whole() {
    let os = OperatingSystem::Mac;
    let mut r = registry();
    r.register(Shortcut::new::<FocusNext>(
        "a.up",
        "Up in a list",
        "Lists",
        "up",
        Some("Roving"),
    ));
    r.rebind("a.sheet", "secondary-k", os).unwrap();
    // A swap: each takes the other's keys.
    let refused = r.replace([("a.down", "up"), ("a.up", "down")], os);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(
        (r.keys("a.down"), r.keys("a.up")),
        (Some("up"), Some("down"))
    );
    // Not named: back to its default.
    assert_eq!(r.keys("a.sheet"), Some("secondary-/"));
    // Nothing named: every default.
    let refused = r.replace([], os);
    assert!(refused.is_empty());
    assert_eq!(
        (r.keys("a.down"), r.keys("a.up")),
        (Some("down"), Some("up"))
    );
    // Refused here: the default stays, and it says why.
    let refused = r.replace([("a.sheet", "q"), ("a.gone", "secondary-j")], os);
    assert_eq!(refused.len(), 2);
    assert_eq!(r.keys("a.sheet"), Some("secondary-/"));
}

#[test]
fn recorded_keys_read_the_same_on_every_os() {
    let mac = Keystroke::parse_with_os("cmd-shift-y", OperatingSystem::Mac).unwrap();
    let written = portable(&mac, OperatingSystem::Mac);
    assert_eq!(written, "secondary-shift-y");
    let linux = Keystroke::parse_with_os("ctrl-shift-y", OperatingSystem::Linux).unwrap();
    assert_eq!(portable(&linux, OperatingSystem::Linux), written);
    // Read back on each OS: ⌘ on macOS, Ctrl elsewhere.
    let on_mac = Keystroke::parse_with_os(&written, OperatingSystem::Mac).unwrap();
    assert!(on_mac.modifiers.platform && on_mac.modifiers.shift && !on_mac.modifiers.control);
    let on_linux = Keystroke::parse_with_os(&written, OperatingSystem::Linux).unwrap();
    assert!(on_linux.modifiers.control && !on_linux.modifiers.platform);
    // No ⌘ (Ctrl elsewhere): as it was.
    let alt = Keystroke::parse_with_os("alt-k", OperatingSystem::Mac).unwrap();
    assert_eq!(portable(&alt, OperatingSystem::Mac), "alt-k");
}

#[test]
fn a_sequence_clashes_with_keys_it_starts_with() {
    let mut r = registry();
    let mac = OperatingSystem::Mac;
    // ⌘/ is the sheet's: a sequence starting with it would make GPUI wait after ⌘/.
    assert!(matches!(
        r.rebind("a.next", "cmd-/ cmd-s", mac),
        Err(RebindError::Conflict {
            with: "Show shortcuts",
            ..
        })
    ));
    r.rebind("a.next", "cmd-k cmd-s", mac).unwrap();
    // And the other way: ⌘K alone would cut that sequence short.
    assert!(matches!(
        r.rebind("a.sheet", "cmd-k", mac),
        Err(RebindError::Conflict {
            with: "Next control",
            ..
        })
    ));
    assert_eq!(
        r.check("a.sheet", "cmd-k cmd-j", mac),
        Ok("cmd-k cmd-j".into())
    );
    assert_eq!(
        r.keys("a.sheet"),
        Some("secondary-/"),
        "check changes nothing"
    );
    // Only the very same keys are taken outright (what a recorder refuses at once).
    assert_eq!(r.taken_by("a.next", "cmd-/", mac), Some("Show shortcuts"));
    assert_eq!(r.taken_by("a.sheet", "cmd-k", mac), None);
    // Another context never clashes.
    assert_eq!(r.check("a.down", "cmd-k", mac), Ok("cmd-k".into()));
}

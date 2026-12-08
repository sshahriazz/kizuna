//! The shortcut registry (§11.2): one place that knows every shortcut.
//!
//! Each shortcut has a stable id, a label, a category and default keys. People
//! can rebind any of them; a rebinding that would collide with another shortcut
//! in the same context is refused. The registry produces GPUI's key bindings,
//! the ⌘/ sheet, menu key equivalents and `keyshortcuts` labels for screen readers.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, Keystroke, OperatingSystem,
};

/// One shortcut: what it does and which keys trigger it.
#[derive(Clone)]
pub struct Shortcut {
    /// Stable id used for rebinding and settings, e.g. `"app.shortcuts"`.
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    /// GPUI keystrokes; `secondary-` is ⌘ on macOS and Ctrl elsewhere.
    pub default_keys: &'static str,
    /// Key context where it applies (`None` = everywhere).
    pub context: Option<&'static str>,
    action: fn() -> Box<dyn Action>,
}

impl Shortcut {
    #[must_use]
    pub fn new<A: Action + Default>(
        id: &'static str,
        label: &'static str,
        category: &'static str,
        default_keys: &'static str,
        context: Option<&'static str>,
    ) -> Self {
        Self {
            id,
            label,
            category,
            default_keys,
            context,
            action: || Box::new(A::default()),
        }
    }

    #[must_use]
    pub fn action(&self) -> Box<dyn Action> {
        (self.action)()
    }
}

impl std::fmt::Debug for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shortcut")
            .field("id", &self.id)
            .field("default_keys", &self.default_keys)
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

/// Why a rebinding was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebindError {
    UnknownShortcut(String),
    InvalidKeys(String),
    /// A plain character (no ⌘ / Ctrl / ⌥) would swallow typing.
    NeedsModifier(String),
    /// The keys already trigger another shortcut in the same context.
    Conflict {
        keys: String,
        with: &'static str,
    },
}

impl std::fmt::Display for RebindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownShortcut(id) => write!(f, "no shortcut named {id}"),
            Self::InvalidKeys(keys) => write!(f, "{keys} is not a valid key combination"),
            Self::NeedsModifier(keys) => {
                write!(f, "{keys} would get in the way of typing; add ⌘, Ctrl or ⌥")
            }
            Self::Conflict { keys, with } => write!(f, "{keys} is already used by {with}"),
        }
    }
}

/// Two or more shortcuts sharing keys in the same context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub keys: String,
    pub context: Option<&'static str>,
    pub ids: Vec<&'static str>,
}

#[derive(Default)]
pub struct ShortcutRegistry {
    shortcuts: Vec<Shortcut>,
    overrides: BTreeMap<&'static str, String>,
}

impl Global for ShortcutRegistry {}

/// Keys a shortcut may use besides single characters.
const NAMED_KEYS: [&str; 15] = [
    "tab",
    "enter",
    "escape",
    "space",
    "backspace",
    "delete",
    "insert",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
];

fn is_known_key(key: &str) -> bool {
    key.chars().count() == 1
        || NAMED_KEYS.contains(&key)
        || key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n))
}

/// Checks keys typed by a person and returns their canonical form.
fn validate(keys: &str, os: OperatingSystem) -> Result<String, RebindError> {
    let invalid = || RebindError::InvalidKeys(keys.to_owned());
    for part in keys.split_whitespace() {
        let stroke = Keystroke::parse_with_os(part, os).map_err(|_| invalid())?;
        if !is_known_key(&stroke.key) {
            return Err(invalid());
        }
        let m = &stroke.modifiers;
        let printable = stroke.key.chars().count() == 1 || stroke.key == "space";
        if printable && !(m.control || m.alt || m.platform || m.function) {
            return Err(RebindError::NeedsModifier(keys.to_owned()));
        }
    }
    normalize(keys, os).ok_or_else(invalid)
}

/// `keys` in a canonical form for `os` (resolves `secondary-`, orders modifiers).
fn normalize(keys: &str, os: OperatingSystem) -> Option<String> {
    let strokes: Option<Vec<String>> = keys
        .split_whitespace()
        .map(|k| Keystroke::parse_with_os(k, os).ok().map(|s| s.unparse(os)))
        .collect();
    strokes.filter(|s| !s.is_empty()).map(|s| s.join(" "))
}

impl ShortcutRegistry {
    /// Adds a shortcut.
    ///
    /// # Panics
    /// If the id is already registered (ids are compile-time constants).
    pub fn register(&mut self, shortcut: Shortcut) {
        assert!(
            self.get(shortcut.id).is_none(),
            "shortcut {} registered twice",
            shortcut.id
        );
        self.shortcuts.push(shortcut);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Shortcut> {
        self.shortcuts.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn all(&self) -> &[Shortcut] {
        &self.shortcuts
    }

    /// The keys currently bound to `id` (rebinding or default), if any.
    #[must_use]
    pub fn keys(&self, id: &str) -> Option<&str> {
        let shortcut = self.get(id)?;
        let keys = self
            .overrides
            .get(shortcut.id)
            .map_or(shortcut.default_keys, String::as_str);
        (!keys.is_empty()).then_some(keys)
    }

    /// Rebinds `id` to `keys` (`""` unbinds it), refusing invalid keys and conflicts.
    ///
    /// # Errors
    /// See [`RebindError`].
    pub fn rebind(&mut self, id: &str, keys: &str, os: OperatingSystem) -> Result<(), RebindError> {
        let shortcut = self
            .get(id)
            .ok_or_else(|| RebindError::UnknownShortcut(id.to_owned()))?
            .clone();
        if !keys.is_empty() {
            let wanted = validate(keys, os)?;
            for other in &self.shortcuts {
                if other.id == shortcut.id || other.context != shortcut.context {
                    continue;
                }
                if self.keys(other.id).and_then(|k| normalize(k, os)) == Some(wanted.clone()) {
                    return Err(RebindError::Conflict {
                        keys: keys.to_owned(),
                        with: other.label,
                    });
                }
            }
        }
        self.overrides.insert(shortcut.id, keys.to_owned());
        Ok(())
    }

    /// Back to the default keys.
    pub fn reset(&mut self, id: &str) {
        self.overrides.retain(|k, _| *k != id);
    }

    /// Every set of shortcuts that share keys in the same context.
    #[must_use]
    pub fn conflicts(&self, os: OperatingSystem) -> Vec<Conflict> {
        let mut by_keys: BTreeMap<(String, Option<&'static str>), Vec<&'static str>> =
            BTreeMap::new();
        for s in &self.shortcuts {
            if let Some(keys) = self.keys(s.id).and_then(|k| normalize(k, os)) {
                by_keys.entry((keys, s.context)).or_default().push(s.id);
            }
        }
        by_keys
            .into_iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|((keys, context), ids)| Conflict { keys, context, ids })
            .collect()
    }

    /// `"⌘/"` on macOS, `"Ctrl+/"` elsewhere: for key caps and tooltips.
    /// A sequence is space-separated (`"⌘K ⌘S"`).
    #[must_use]
    pub fn display(&self, id: &str, os: OperatingSystem) -> Option<String> {
        self.format(id, os, |s| key_label(s, os))
    }

    /// The keys in ARIA `aria-keyshortcuts` form (`"Meta+/"`, `"Shift+F6"`).
    #[must_use]
    pub fn aria_keys(&self, id: &str, os: OperatingSystem) -> Option<String> {
        self.format(id, os, aria_label)
    }

    fn format(
        &self,
        id: &str,
        os: OperatingSystem,
        label: impl Fn(&Keystroke) -> String,
    ) -> Option<String> {
        let shown: Option<Vec<String>> = self
            .keys(id)?
            .split_whitespace()
            .map(|k| Keystroke::parse_with_os(k, os).ok().map(|s| label(&s)))
            .collect();
        shown.map(|s| s.join(" "))
    }

    /// Shortcuts grouped by category, in registration order.
    #[must_use]
    pub fn by_category(&self) -> Vec<(&'static str, Vec<&Shortcut>)> {
        let mut groups: Vec<(&'static str, Vec<&Shortcut>)> = Vec::new();
        for s in &self.shortcuts {
            match groups.iter_mut().find(|(c, _)| *c == s.category) {
                Some((_, list)) => list.push(s),
                None => groups.push((s.category, vec![s])),
            }
        }
        groups
    }

    /// GPUI key bindings for every bound shortcut.
    #[must_use]
    pub fn key_bindings(&self, cx: &App) -> Vec<KeyBinding> {
        self.shortcuts
            .iter()
            .filter_map(|s| {
                let keys = self.keys(s.id)?;
                let predicate = s
                    .context
                    .and_then(|c| KeyBindingContextPredicate::parse(c).ok())
                    .map(Rc::new);
                match KeyBinding::load(keys, s.action(), predicate, false, None, cx) {
                    Ok(binding) => Some(binding),
                    Err(err) => {
                        log::warn!("shortcut {}: {err}", s.id);
                        None
                    }
                }
            })
            .collect()
    }
}

/// How one keystroke is written on a key cap: `⌘/`, `⇧F6`, `Esc` on macOS
/// (symbols, Apple's modifier order ⌃⌥⇧⌘); `Ctrl+/`, `Shift+F6` elsewhere.
#[must_use]
pub fn key_label(stroke: &Keystroke, os: OperatingSystem) -> String {
    let mac = os == OperatingSystem::Mac;
    let key = match stroke.key.as_str() {
        "tab" if mac => "⇥".to_owned(),
        "enter" if mac => "↩".to_owned(),
        "backspace" if mac => "⌫".to_owned(),
        "delete" if mac => "⌦".to_owned(),
        "escape" => "Esc".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        "pageup" => "Page Up".to_owned(),
        "pagedown" => "Page Down".to_owned(),
        other => capitalise(other),
    };
    let m = &stroke.modifiers;
    if mac {
        let mut out = String::new();
        for (on, symbol) in [
            (m.function, "fn "),
            (m.control, "⌃"),
            (m.alt, "⌥"),
            (m.shift, "⇧"),
            (m.platform, "⌘"),
        ] {
            if on {
                out.push_str(symbol);
            }
        }
        out + &key
    } else {
        let mut parts: Vec<&str> = [
            (m.control, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, "Shift"),
            (m.platform, "Super"),
            (m.function, "Fn"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        parts.push(&key);
        parts.join("+")
    }
}

/// `f6` → `F6`, `home` → `Home`, `/` → `/`, `q` → `Q`.
fn capitalise(key: &str) -> String {
    let mut chars = key.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// One keystroke in `aria-keyshortcuts` syntax (modifiers, then a UI Events key).
fn aria_label(stroke: &Keystroke) -> String {
    let m = &stroke.modifiers;
    let key = match stroke.key.as_str() {
        "up" => "ArrowUp".to_owned(),
        "down" => "ArrowDown".to_owned(),
        "left" => "ArrowLeft".to_owned(),
        "right" => "ArrowRight".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "space" => "Space".to_owned(),
        other => capitalise(other),
    };
    let mut parts: Vec<&str> = [
        (m.control, "Control"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (m.platform, "Meta"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    parts.push(&key);
    parts.join("+")
}

/// Adds shortcuts to the app's registry (call [`apply`] afterwards).
pub fn register(cx: &mut App, shortcuts: impl IntoIterator<Item = Shortcut>) {
    let registry = cx.default_global::<ShortcutRegistry>();
    for s in shortcuts {
        registry.register(s);
    }
}

/// Replaces the app's key bindings with the registry's.
pub fn apply(cx: &mut App) {
    let bindings = cx.global::<ShortcutRegistry>().key_bindings(cx);
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

/// Rebinds a shortcut and applies the result immediately.
///
/// # Errors
/// See [`RebindError`].
pub fn rebind(cx: &mut App, id: &str, keys: &str) -> Result<(), RebindError> {
    let os = cx.platform_info().os;
    cx.default_global::<ShortcutRegistry>()
        .rebind(id, keys, os)?;
    apply(cx);
    Ok(())
}

/// The keys of `id` as shown to people (`⌘/`), if bound.
#[must_use]
pub fn display(cx: &App, id: &str) -> Option<String> {
    cx.try_global::<ShortcutRegistry>()?
        .display(id, cx.platform_info().os)
}

/// The keys of `id` for `aria-keyshortcuts` (`Meta+/`), if bound.
#[must_use]
pub fn aria_keys(cx: &App, id: &str) -> Option<String> {
    cx.try_global::<ShortcutRegistry>()?
        .aria_keys(id, cx.platform_info().os)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FocusNext, ShowShortcuts};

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
}

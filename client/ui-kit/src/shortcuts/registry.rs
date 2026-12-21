//! The registry itself: every shortcut, its keys (default or rebound), rebinding with its
//! checks, conflicts, and GPUI key bindings. Plain data over GPUI's key parsing; no window.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, Keystroke, OperatingSystem,
};

use super::label::{aria_label, key_label, spoken_label};

/// One shortcut: what it does and which keys trigger it.
#[derive(Clone)]
pub struct Shortcut {
    /// Stable id used for rebinding and settings, e.g. `"kit.shortcuts"`.
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    /// GPUI keystrokes; `secondary-` is ⌘ on macOS and Ctrl elsewhere. `""`: unbound.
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

    /// A fresh copy of the action it dispatches.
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

/// Why a rebinding was refused (docs/04 §11.2, *Rebinding rules*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebindError {
    UnknownShortcut(String),
    InvalidKeys(String),
    /// A plain character (no ⌘, Ctrl or ⌥) would swallow typing.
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

impl std::error::Error for RebindError {}

/// Two or more shortcuts sharing keys in the same context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub keys: String,
    pub context: Option<&'static str>,
    pub ids: Vec<&'static str>,
}

/// Every shortcut of the app, and the person's rebindings. App-wide (§11.2, *Windows*).
#[derive(Default)]
pub struct ShortcutRegistry {
    shortcuts: Vec<Shortcut>,
    overrides: BTreeMap<&'static str, String>,
}

impl Global for ShortcutRegistry {}

/// Keys a shortcut may use besides single characters and F1–F24.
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

/// The highest function key a binding may name.
const MAX_FUNCTION_KEY: u8 = 24;

fn is_known_key(key: &str) -> bool {
    key.chars().count() == 1
        || NAMED_KEYS.contains(&key)
        || key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=MAX_FUNCTION_KEY).contains(&n))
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

/// Whether two canonical bindings clash: the same keystrokes, or one sequence the start of
/// the other.
fn overlaps(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    let shorter = a.len().min(b.len());
    a[..shorter] == b[..shorter]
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
    /// Adds a shortcut. An id registered twice keeps the first (ids are constants, so a
    /// second registration is a programming error).
    ///
    /// # Panics
    /// In debug builds, on an id registered twice.
    pub fn register(&mut self, shortcut: Shortcut) {
        if self.get(shortcut.id).is_some() {
            if cfg!(debug_assertions) {
                panic!("shortcut {} registered twice", shortcut.id);
            }
            log::error!(
                "shortcut {} registered twice; the first is kept",
                shortcut.id
            );
            return;
        }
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

    /// The keys bound to `id` now (rebound or default), if any.
    #[must_use]
    pub fn keys(&self, id: &str) -> Option<&str> {
        let shortcut = self.get(id)?;
        let keys = self
            .overrides
            .get(shortcut.id)
            .map_or(shortcut.default_keys, String::as_str);
        (!keys.is_empty()).then_some(keys)
    }

    /// Whether `id` may take `keys`, without changing anything: their canonical form, or why
    /// not. Keys clash with another shortcut in the same context when they are the same, or
    /// when one is the start of the other's sequence (`⌘K` against `⌘K ⌘S`: GPUI would wait
    /// after `⌘K` for the rest).
    ///
    /// # Errors
    /// See [`RebindError`].
    pub fn check(&self, id: &str, keys: &str, os: OperatingSystem) -> Result<String, RebindError> {
        let shortcut = self
            .get(id)
            .ok_or_else(|| RebindError::UnknownShortcut(id.to_owned()))?;
        let (own_id, context) = (shortcut.id, shortcut.context);
        let wanted = validate(keys, os)?;
        let taken = self.shortcuts.iter().find(|other| {
            other.id != own_id
                && other.context == context
                && self
                    .keys(other.id)
                    .and_then(|k| normalize(k, os))
                    .is_some_and(|k| overlaps(&k, &wanted))
        });
        match taken {
            Some(other) => Err(RebindError::Conflict {
                keys: keys.to_owned(),
                with: other.label,
            }),
            None => Ok(wanted),
        }
    }

    /// The shortcut in `id`'s context whose keys are exactly `keys` (one keystroke or a
    /// sequence), if another has them: a recorder refuses those at once, since no sequence
    /// starting with them could be bound either.
    #[must_use]
    pub fn taken_by(&self, id: &str, keys: &str, os: OperatingSystem) -> Option<&'static str> {
        let context = self.get(id)?.context;
        let wanted = normalize(keys, os)?;
        self.shortcuts
            .iter()
            .find(|other| {
                other.id != id
                    && other.context == context
                    && self.keys(other.id).and_then(|k| normalize(k, os)) == Some(wanted.clone())
            })
            .map(|other| other.label)
    }

    /// Rebinds `id` to `keys` (`""` unbinds it), refusing invalid keys and conflicts
    /// ([`Self::check`]).
    ///
    /// # Errors
    /// See [`RebindError`].
    pub fn rebind(&mut self, id: &str, keys: &str, os: OperatingSystem) -> Result<(), RebindError> {
        let own_id = self
            .get(id)
            .ok_or_else(|| RebindError::UnknownShortcut(id.to_owned()))?
            .id;
        if !keys.is_empty() {
            self.check(id, keys, os)?;
        }
        self.overrides.insert(own_id, keys.to_owned());
        Ok(())
    }

    /// Back to the default keys.
    pub fn reset(&mut self, id: &str) {
        self.overrides.retain(|k, _| *k != id);
    }

    /// Makes `overrides` the whole set of rebindings (another device's, S17): every shortcut
    /// not named goes back to its default, and the named ones are unbound first, then bound,
    /// so two shortcuts can swap keys. A pair this registry refuses (an id it doesn't know,
    /// keys it can't bind here) leaves that shortcut at its default; the refusals come back.
    pub fn replace<'a>(
        &mut self,
        overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
        os: OperatingSystem,
    ) -> Vec<(String, RebindError)> {
        let wanted: Vec<(&str, &str)> = overrides.into_iter().collect();
        self.overrides.clear();
        for (id, _) in &wanted {
            if let Some(shortcut) = self.get(id) {
                self.overrides.insert(shortcut.id, String::new());
            }
        }
        let mut refused = Vec::new();
        for (id, keys) in wanted {
            if let Err(error) = self.rebind(id, keys, os) {
                self.reset(id);
                refused.push((id.to_owned(), error));
            }
        }
        refused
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

    /// `"⌘/"` on macOS, `"Ctrl+/"` elsewhere: for key caps, tooltips and menus. A sequence is
    /// space-separated (`"⌘K ⌘S"`).
    #[must_use]
    pub fn display(&self, id: &str, os: OperatingSystem) -> Option<String> {
        self.format(id, os, |s| key_label(s, os))
    }

    /// The keys in `aria-keyshortcuts` form (`"Meta+/"`, `"Shift+F6"`), for screen readers.
    #[must_use]
    pub fn aria_keys(&self, id: &str, os: OperatingSystem) -> Option<String> {
        self.format(id, os, aria_label)
    }

    /// Each keystroke of `id` as written on its key cap and as spoken (`("⌘K", "Command K")`):
    /// a sequence is one cap per keystroke.
    #[must_use]
    pub fn caps(&self, id: &str, os: OperatingSystem) -> Option<Vec<(String, String)>> {
        self.keys(id)?
            .split_whitespace()
            .map(|k| {
                Keystroke::parse_with_os(k, os)
                    .ok()
                    .map(|s| (key_label(&s, os), spoken_label(&s, os)))
            })
            .collect()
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

    /// Shortcuts grouped by category, in registration order (the ⌘/ sheet's sections).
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

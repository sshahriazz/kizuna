//! The traits every kit component shares (design rule 4): one builder shape everywhere.
//!
//! A component is built in one way: a constructor taking its id and the content it can't do
//! without, then `.variant()`, `.size()`, `.disabled()` and `.on_…()`. The traits below are
//! those calls, so a screen writes the same words for every control. Each interactive
//! component keeps its state in a [`Press`](crate::press::Press), which implements them too,
//! so a component's own impl is one line that hands the value on.
//!
//! Kit components don't implement GPUI's `Styled` or `InteractiveElement`: `.size()` and
//! `.on_click()` would then be ambiguous, and a screen could style a control by hand (kit
//! rule 1).

use gpui::{App, ClickEvent, Pixels, Toggled, Window};

use crate::Theme;

/// Can be made unavailable: shown in its disabled colours, out of the Tab order, deaf to the
/// pointer and the keyboard, and still listed (as unavailable) to screen readers (docs/04 §10).
pub trait Disableable: Sized {
    #[must_use]
    fn disabled(self, disabled: bool) -> Self;
}

/// Runs something when pressed: a click, or Enter or Space while it has focus. Never runs
/// while disabled or busy.
pub trait Clickable: Sized {
    #[must_use]
    fn on_click(self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self;
}

/// Can be the current item of a set: the open channel, the chosen row (docs/04 §10.2,
/// *Selected*). Screen readers hear it as selected.
pub trait Selectable: Sized {
    #[must_use]
    fn selected(self, selected: bool) -> Self;
}

/// Holds a value that is on, off or mixed: a toggle button, a checkbox, a switch (docs/04
/// §10.2, *On, chosen, checked*). Screen readers hear it as pressed or checked.
pub trait Toggleable: Sized {
    #[must_use]
    fn toggle_state(self, state: impl Into<ToggleState>) -> Self;
}

/// Comes in sizes: one [`Size`] for every component (docs/04 §9.0).
pub trait Sizable: Sized {
    #[must_use]
    fn size(self, size: Size) -> Self;
}

/// A toggle's value. A parent of several (a "select all" box) is indeterminate while some,
/// but not all, of its children are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ToggleState {
    #[default]
    Off,
    On,
    /// Some of what it stands for is on and some is off.
    Indeterminate,
}

impl ToggleState {
    /// A parent's state from its children: on if all are, off if none is (or there are
    /// none), indeterminate otherwise.
    #[must_use]
    pub const fn from_any_and_all(any: bool, all: bool) -> Self {
        match (any, all) {
            (true, true) => Self::On,
            (true, false) => Self::Indeterminate,
            (false, _) => Self::Off,
        }
    }

    /// Fully on (indeterminate is not).
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// What a press makes it. An indeterminate toggle turns on, as a mixed checkbox does
    /// (WAI-ARIA), so one press always reaches "all".
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off | Self::Indeterminate => Self::On,
            Self::On => Self::Off,
        }
    }

    /// The value screen readers hear.
    #[must_use]
    pub const fn accessible(self) -> Toggled {
        match self {
            Self::Off => Toggled::False,
            Self::On => Toggled::True,
            Self::Indeterminate => Toggled::Mixed,
        }
    }
}

impl From<bool> for ToggleState {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

/// A component's size (docs/04 §9.0: Default or Small). Density is not a size: it changes the
/// tokens behind both sizes through the theme, so no component has a compact flag of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Size {
    #[default]
    Default,
    Small,
}

impl Size {
    /// A control's height at this size: `size-control` or `size-control-sm`.
    #[must_use]
    pub const fn control_height(self, theme: &Theme) -> Pixels {
        match self {
            Self::Default => theme.size.control,
            Self::Small => theme.size.control_sm,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn a_parent_toggle_follows_its_children() {
        assert_eq!(
            ToggleState::from_any_and_all(false, false),
            ToggleState::Off
        );
        assert_eq!(
            ToggleState::from_any_and_all(true, false),
            ToggleState::Indeterminate
        );
        assert_eq!(ToggleState::from_any_and_all(true, true), ToggleState::On);
        // No children: "all" holds vacuously but nothing is on, so the parent is off.
        assert_eq!(ToggleState::from_any_and_all(false, true), ToggleState::Off);
    }

    #[test]
    fn a_press_moves_a_toggle_on_and_mixed_turns_on() {
        assert_eq!(ToggleState::Off.next(), ToggleState::On);
        assert_eq!(ToggleState::On.next(), ToggleState::Off);
        assert_eq!(ToggleState::Indeterminate.next(), ToggleState::On);
        assert!(!ToggleState::Indeterminate.is_on());
        assert_eq!(ToggleState::from(true), ToggleState::On);
        assert_eq!(ToggleState::from(false), ToggleState::Off);
        assert_eq!(ToggleState::Indeterminate.accessible(), Toggled::Mixed);
        assert_eq!(ToggleState::On.accessible(), Toggled::True);
        assert_eq!(ToggleState::Off.accessible(), Toggled::False);
    }

    #[test]
    fn sizes_come_from_the_theme_and_density_changes_them_not_the_size() {
        for identity in Identity::ALL {
            let comfortable = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
            let compact = Theme::new(identity, Variant::Light, Density::Compact, 1.0);
            for theme in [&comfortable, &compact] {
                assert_eq!(Size::Default.control_height(theme), theme.size.control);
                assert_eq!(Size::Small.control_height(theme), theme.size.control_sm);
                assert!(
                    Size::Small.control_height(theme) < Size::Default.control_height(theme),
                    "{identity:?}: small is smaller"
                );
            }
        }
    }
}

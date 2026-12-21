//! What a menu holds (docs/04 §9.9 "Menu"): items, separators and group headings; and what a
//! list box offers ([`ListOption`]). Plain values and callbacks: the kit knows nothing of the
//! app (kit rule 3).

use std::rc::Rc;

use gpui::{App, SharedString, Window};

use crate::avatar::Presence;
use crate::icon::Icon;
use crate::traits::Disableable;

/// What choosing a menu item does. It runs after every menu has closed and focus is back on
/// the trigger, so it may move focus on (open a dialog).
pub type OnChoose = Rc<dyn Fn(&mut Window, &mut App)>;

/// One line of a menu.
#[derive(Clone)]
pub enum MenuEntry {
    /// A row that does something, or opens a submenu.
    Item(MenuItem),
    /// A `line-divider` rule between groups.
    Separator,
    /// A group's heading (`caption`, `text-muted`): read, never focused.
    Heading(SharedString),
}

/// How an item shows a value of its own, with `check` in its icon column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    /// A setting that is on or off (a menu item checkbox).
    Box(bool),
    /// One choice of a group (a menu item radio: "All messages", "Mentions only").
    Radio(bool),
}

impl Check {
    pub(crate) const fn is_on(self) -> bool {
        matches!(self, Self::Box(true) | Self::Radio(true))
    }
}

/// What an item does.
#[derive(Clone)]
pub(crate) enum Does {
    Run(Option<OnChoose>),
    Open(Rc<[MenuEntry]>),
}

/// A menu row. Build it with [`item`].
#[derive(Clone)]
pub struct MenuItem {
    pub(crate) id: SharedString,
    pub(crate) label: SharedString,
    pub(crate) icon: Option<Icon>,
    /// A presence mark in the icon column ([`MenuItem::presence`]).
    pub(crate) presence: Option<Presence>,
    /// An emoji's still in the icon column ([`MenuItem::emoji`]).
    pub(crate) emoji: Option<SharedString>,
    pub(crate) detail: Option<SharedString>,
    pub(crate) shortcut: Option<&'static str>,
    pub(crate) destructive: bool,
    pub(crate) disabled: bool,
    /// Why it is disabled, heard as its description while it is ([`MenuItem::reason`]).
    pub(crate) reason: Option<SharedString>,
    pub(crate) check: Option<Check>,
    pub(crate) does: Does,
}

/// A menu item labelled `label` (sentence case, naming the action: "Copy link"), with element
/// `id`. Give it what it does with [`MenuItem::on_choose`], or make it a submenu with
/// [`MenuItem::submenu`].
#[must_use]
pub fn item(id: impl Into<SharedString>, label: impl Into<SharedString>) -> MenuItem {
    MenuItem {
        id: id.into(),
        label: label.into(),
        icon: None,
        presence: None,
        emoji: None,
        detail: None,
        shortcut: None,
        destructive: false,
        disabled: false,
        reason: None,
        check: None,
        does: Does::Run(None),
    }
}

/// A rule between groups of items.
#[must_use]
pub const fn separator() -> MenuEntry {
    MenuEntry::Separator
}

/// A group's heading.
#[must_use]
pub fn heading(text: impl Into<SharedString>) -> MenuEntry {
    MenuEntry::Heading(text.into())
}

impl MenuItem {
    /// `icon` in the row's icon column, in the label's colour.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// `presence`'s mark at 12 px in the icon column (the presence picker's rows, docs/04
    /// §9.9); chosen or checked, the `check` goes to the row's end.
    #[must_use]
    pub const fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// The emoji written `text`, its still in the icon column at `size-emoji-menu` (a
    /// message's quick reactions, docs/04 §8.8.5).
    #[must_use]
    pub fn emoji(mut self, text: impl Into<SharedString>) -> Self {
        self.emoji = Some(text.into());
        self
    }

    /// A second line saying what it does (`small`, `text-muted`): the row becomes tall.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The shortcut that does the same, by its id in the shortcut registry: shown at the row's
    /// end as plain text, and heard by screen readers.
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
        self
    }

    /// An action that can't be undone ("Leave channel"): its label and icon `danger-text`.
    #[must_use]
    pub const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Why it is disabled ("Select some text first."): while it is, screen readers hear it as
    /// the item's description when the arrows reach it (docs/04 §10.3: a disabled control says
    /// why).
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// A setting that is on or off, with `check` while on (heard as a checked menu item).
    #[must_use]
    pub const fn checked(mut self, on: bool) -> Self {
        self.check = Some(Check::Box(on));
        self
    }

    /// One choice of a group, with `check` on the chosen one (heard as a menu item radio).
    #[must_use]
    pub const fn chosen(mut self, chosen: bool) -> Self {
        self.check = Some(Check::Radio(chosen));
        self
    }

    /// What choosing it does.
    #[must_use]
    pub fn on_choose(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.does = Does::Run(Some(Rc::new(handler)));
        self
    }

    /// Makes it open a submenu of `entries` beside it (`chevron-right` at its end).
    #[must_use]
    pub fn submenu(mut self, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.does = Does::Open(entries.into_iter().collect());
        self
    }

    /// The row as one line of a menu.
    #[must_use]
    pub fn entry(self) -> MenuEntry {
        MenuEntry::Item(self)
    }

    pub(crate) const fn opens_submenu(&self) -> bool {
        matches!(self.does, Does::Open(_))
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        Self::Item(item)
    }
}

impl Disableable for MenuItem {
    /// Shown in `text-disabled`, still reachable by the arrows so it can be read; choosing it
    /// does nothing (§10.3).
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// One option of a list box or a select. Build it with [`option`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListOption {
    pub(crate) label: SharedString,
    pub(crate) detail: Option<SharedString>,
    pub(crate) icon: Option<Icon>,
    pub(crate) disabled: bool,
}

/// An option labelled `label`: what a select shows as its value once it is chosen.
#[must_use]
pub fn option(label: impl Into<SharedString>) -> ListOption {
    ListOption {
        label: label.into(),
        detail: None,
        icon: None,
        disabled: false,
    }
}

impl ListOption {
    /// A second line saying what it means.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// `icon` in the row's icon column (the chosen option shows `check` there instead).
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Its label.
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }
}

impl Disableable for ListOption {
    /// Reachable by the arrows so it can be read; it can't be chosen.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_build_up_and_only_submenus_open() {
        let plain = item("copy", "Copy link").icon(Icon::Copy).shortcut("kit.x");
        assert!(!plain.opens_submenu());
        assert_eq!(plain.shortcut, Some("kit.x"));
        let sub =
            item("notify", "Notifications").submenu([item("all", "All").chosen(true).entry()]);
        assert!(sub.opens_submenu());
        assert!(item("a", "A").checked(true).check.is_some_and(Check::is_on));
        assert!(!item("a", "A").chosen(false).check.is_some_and(Check::is_on));
        assert!(item("a", "A").disabled(true).disabled);
        assert!(option("Newest").disabled(true).disabled);
    }
}

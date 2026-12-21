//! Rows and their marks (docs/04 §9.4 "List item" and "Section header", §9.5 the sidebar's rows
//! and the rail's pills, §9.6 "Jump pill", §9.7 "Count badge and unread marks").
//!
//! - **List item** ([`list_item`], [`nav_item`]): one component for every row of a list, list
//!   box, tree or navigation, in four kinds ([`RowKind`]): **nav** (the sidebar, settings
//!   navigation, the sidebar's shortcuts), **menu** (menus, list boxes, pickers), **line**
//!   (members, people, the quick switcher) and **tall** (the inbox, sessions, approvals). Each
//!   has a leading icon, moment or avatar, a label (and a detail), and an end slot right-aligned,
//!   so a weight change in the label never moves it. States come from the press core (§10.3
//!   "Rows"): hover `bg-hover` (a nav row's text turns `text-primary`), pressed `bg-pressed`,
//!   selected `bg-selected` (a nav row at its selected weight, with the `line-row-ring` ring
//!   where the identity has one), **current** `bg-hover` (the keyboard's row while focus stays
//!   in a field; never like selected), the ring inside for keyboard focus, disabled last.
//! - **Marks** ([`Marks`]): a nav row that is unread is `text-primary` at the unread weight (the
//!   weight is the mark, §2.3); other kinds show the unread dot. Mentions show a count badge,
//!   muted rows `text-muted` with `bell-off`, private forums a lock after the name. Screen
//!   readers hear all of it in the row's name ([`accessible_name`]): "launch-plan, private,
//!   2 mentions".
//! - **Section header** ([`section_header`]): a collapsible category of the sidebar, a button
//!   (or tree item) with an expanded state. A group label without a chevron is K11's
//!   `heading::section(..).kind(SectionKind::Label)`.
//! - **Reordering** ([`reorder`]): a row dragged to another place in its list (§9.4
//!   *Reordering*): an empty slot where it was, a lifted preview, a gap where it would land.
//! - **Marks on their own** ([`unread_dot`], [`count_badge`], [`rail_pill`]) and the **jump
//!   pill** ([`JumpPill`]), which follows the virtual list's `jump()`.
//!
//! **Cheap rows.** Sidebar rows are many and on the hot path. A row is a `RenderOnce` value that
//! reads the theme when it draws and keeps nothing of its own; a plain row names itself with its
//! label (no allocation) and a badge's number is a static string. Its label's tooltip (the full
//! text of a label cut short, §3.5) is the one thing kept beside it, under its element id
//! (`overlay::truncated_in`), measured as it is laid out. Draw a region's rows inside a cached
//! view: the row's hover, press and focus need no notify of their own (§7.3 rows 39–41). A
//! moment in a row (the Inbox shortcut's dip, a section's chevron) is its own `IconMoment`
//! view: keep the views above it thin and uncached, and the region's other rows in cached views
//! beside it, never above it (docs/04 §8.7, K10): a cached view that re-renders re-renders every
//! cached view inside it.
//!
//! **On a list's plate.** Inside the virtual list, the list draws the hover and the keyboard's
//! place on the row's plate and is the Tab stop; a row there is drawn [`ListItem::on_plate`]:
//! only its value fills (selected) and colours, laid over the plate's, with no role, press or
//! focus of its own (the plate is the list item screen readers hear).

mod count;
mod excerpt;
mod jump;
mod marks;
mod name;
mod preview;
mod preview_marks;
mod render;
mod reorder;
mod section;
mod style;

use gpui::{
    AnyElement, AnyView, App, ClickEvent, ElementId, Entity, FocusHandle, IntoElement, Pixels,
    Role, SharedString, Window,
};

pub use count::{CountFrame, CountMotion, CountRule};
pub use jump::{JumpPill, JumpPillEvent, Offer};
pub use marks::{
    CountBadge, RailPill, RailPillKind, UnreadDot, count_badge, count_text, plain_count, rail_pill,
    unread_dot,
};
pub use name::{Marks, accessible_name};
pub use preview::NavItem;
pub use reorder::{Dragged, Reorder, reorder};
pub use section::{SectionHeader, section_header};
/// A row's layers, for rows drawn elsewhere: a data table's body rows (K21).
pub(crate) use style::{RowState, layers as row_layers};

use crate::Theme;
use crate::button::{IconButton, IconButtonSize};
use crate::icon::{Icon, IconMoment};
use crate::press::{Held, Press};
use crate::traits::{Clickable, Disableable, Selectable};

/// The four kinds of row (docs/04 §9.4 "List item").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RowKind {
    /// `size-row-nav`, `label`, resting `text-secondary`: the sidebar, settings navigation.
    Nav,
    /// `size-row-menu`, `label`: menus, list boxes, pickers.
    Menu,
    /// `size-row-line`, `label` then a detail in `small` `text-muted` on the same line: members,
    /// people, the DM list, the quick switcher, the server picker.
    #[default]
    Line,
    /// Its content with `space-2` above and below, `space-3` at the sides, `radius-md`: `label`
    /// over a `small` `text-muted` line. The inbox, threads, sessions, approvals.
    Tall,
}

impl RowKind {
    pub const ALL: [Self; 4] = [Self::Nav, Self::Menu, Self::Line, Self::Tall];

    /// Its name, as the Gallery shows it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nav => "Nav",
            Self::Menu => "Menu",
            Self::Line => "Line",
            Self::Tall => "Tall",
        }
    }

    /// Its least height (a larger text size grows the row); `None` for a tall row, which is as
    /// tall as its content.
    #[must_use]
    pub const fn height(self, theme: &Theme) -> Option<Pixels> {
        match self {
            Self::Nav => Some(theme.size.row_nav),
            Self::Menu => Some(theme.size.row_menu),
            Self::Line => Some(theme.size.row_line),
            Self::Tall => None,
        }
    }

    /// The space between two rows of this kind: nav rows `space-row-gap` apart; the others touch.
    #[must_use]
    pub const fn gap(self, theme: &Theme) -> Pixels {
        match self {
            Self::Nav => theme.space.row_gap,
            Self::Menu | Self::Line | Self::Tall => Pixels::ZERO,
        }
    }

    const fn pad_x(self, theme: &Theme) -> Pixels {
        match self {
            Self::Tall => theme.space.s3,
            Self::Nav | Self::Menu | Self::Line => theme.space.row_x,
        }
    }

    const fn radius(self, theme: &Theme) -> Pixels {
        match self {
            Self::Tall => theme.radius.md,
            Self::Nav | Self::Menu | Self::Line => theme.radius.row,
        }
    }
}

/// What a screen reader hears a row as; the container decides (§11.3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RowRole {
    /// A row that does one thing when pressed (a member, a settings page): its own Tab stop.
    #[default]
    Button,
    /// An item of a tree (the sidebar's channels, §11.3), with a level.
    TreeItem,
    /// An option of a list box (pickers, the quick switcher).
    Option,
    /// An item of a menu.
    MenuItem,
    /// An item of a list that isn't pressed (a list of facts).
    Item,
}

impl RowRole {
    const fn role(self) -> Role {
        match self {
            Self::Button => Role::Button,
            Self::TreeItem => Role::TreeItem,
            Self::Option => Role::ListBoxOption,
            Self::MenuItem => Role::MenuItem,
            Self::Item => Role::ListItem,
        }
    }

    /// An item of a composite widget: reachable by its arrows while disabled, so it can be read
    /// (§10.3).
    const fn in_composite(self) -> bool {
        matches!(self, Self::TreeItem | Self::Option | Self::MenuItem)
    }
}

/// A channel's kind glyph (docs/04 §9.5 "Channel rows").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// `hash`; `lock` when private.
    Text,
    /// `forum`; private, it keeps `forum` and adds `lock` at `size-icon-xs` after the name.
    Forum,
}

/// What leads a row.
enum Leading {
    Icon(Icon),
    /// An icon in its own leaf view, so its §8.6 moment plays without re-rendering the row's
    /// region (the Inbox shortcut's dip).
    Moment(Entity<IconMoment>),
    /// Any view (an avatar view, K18).
    View(AnyView),
    /// Any element (an avatar, an icon tile).
    Element(AnyElement),
}

/// What sits at the row's end besides its marks.
enum End {
    None,
    /// A plain count (`caption` at its count weight, `text-muted`, tabular): the Inbox
    /// shortcut's.
    Count(u32),
    /// A time (`caption`, `text-muted`).
    Time(SharedString),
    /// Anything else.
    Element(AnyElement),
}

/// A row. Build it with [`list_item`] or [`nav_item`].
#[derive(IntoElement)]
pub struct ListItem {
    id: ElementId,
    label: SharedString,
    name: Option<SharedString>,
    kind: RowKind,
    role: RowRole,
    level: Option<usize>,
    /// A disclosure's state, heard as expanded or collapsed (an expandable row).
    expanded: Option<bool>,
    leading: Option<Leading>,
    lock_after: bool,
    detail: Option<SharedString>,
    /// A tall row's excerpt under its label, its matched words marked (byte ranges).
    excerpt: Option<excerpt::Excerpt>,
    marks: Marks,
    dimmed: bool,
    end: End,
    badge: Option<CountMotion>,
    actions: Vec<IconButton>,
    current: bool,
    plated: bool,
    /// Its focus, to show its actions while it has it.
    focus: Option<FocusHandle>,
    press: Press,
    held: Option<Held>,
}

/// A line row labelled `label`, with element `id`. Pick its kind with [`ListItem::kind`]; give
/// it a Tab stop (or its roving handle) with [`ListItem::focusable`].
#[must_use]
pub fn list_item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ListItem {
    ListItem {
        id: id.into(),
        label: label.into(),
        name: None,
        kind: RowKind::Line,
        role: RowRole::Button,
        level: None,
        expanded: None,
        leading: None,
        lock_after: false,
        detail: None,
        excerpt: None,
        marks: Marks::default(),
        dimmed: false,
        end: End::None,
        badge: None,
        actions: Vec::new(),
        current: false,
        plated: false,
        focus: None,
        press: Press::default(),
        held: None,
    }
}

/// A nav row (the sidebar, settings navigation) labelled `label`, with element `id`.
#[must_use]
pub fn nav_item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ListItem {
    list_item(id, label).kind(RowKind::Nav)
}

impl ListItem {
    #[must_use]
    pub const fn kind(mut self, kind: RowKind) -> Self {
        self.kind = kind;
        self
    }

    /// What screen readers hear it as (a button by default; a tree item in the sidebar).
    #[must_use]
    pub const fn role(mut self, role: RowRole) -> Self {
        self.role = role;
        self
    }

    /// Its level in a tree (1 for a section, 2 for a channel under it).
    #[must_use]
    pub const fn level(mut self, level: usize) -> Self {
        self.level = Some(level);
        self
    }

    /// Heard as expanded or collapsed: a row that shows or hides something (an expandable row).
    #[must_use]
    pub const fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// `icon` before the label (`size-icon-md`, in the text's colour).
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.leading = Some(Leading::Icon(icon));
        self
    }

    /// `moment`'s view before the label, so its §8.6 moment plays here (made at `size-icon-md`);
    /// the row keeps its colours in step with the text.
    #[must_use]
    pub fn moment(mut self, moment: Entity<IconMoment>) -> Self {
        self.leading = Some(Leading::Moment(moment));
        self
    }

    /// `view` before the label (an avatar with presence).
    #[must_use]
    pub fn leading_view(mut self, view: impl Into<AnyView>) -> Self {
        self.leading = Some(Leading::View(view.into()));
        self
    }

    /// `element` before the label (an avatar, an icon tile).
    #[must_use]
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(Leading::Element(element.into_any_element()));
        self
    }

    /// A channel row's glyph and privacy (§9.5): `hash` or `lock`, `forum` (with a `lock` after
    /// the name when private); heard as private.
    #[must_use]
    pub fn channel(mut self, kind: ChannelKind, private: bool) -> Self {
        let glyph = match (kind, private) {
            (ChannelKind::Text, false) => Icon::Hash,
            (ChannelKind::Text, true) => Icon::Lock,
            (ChannelKind::Forum, _) => Icon::Forum,
        };
        self.leading = Some(Leading::Icon(glyph));
        self.lock_after = kind == ChannelKind::Forum && private;
        self.marks.private = private;
        self
    }

    /// A line row's second text (on the same line), or a tall row's line under the label.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// All its marks at once.
    #[must_use]
    pub const fn marks(mut self, marks: Marks) -> Self {
        self.marks = marks;
        self
    }

    /// Unread: a nav row's label at its unread weight; the unread dot at other rows' end.
    #[must_use]
    pub const fn unread(mut self, unread: bool) -> Self {
        self.marks.unread = unread;
        self
    }

    /// Mentions of you: a count badge at the end ("99+" above 99; heard exactly).
    #[must_use]
    pub const fn mentions(mut self, mentions: u32) -> Self {
        self.marks.mentions = mentions;
        self
    }

    /// The badge appears and counts with `motion` (§7.3 rows 48–49), kept with the row's data.
    #[must_use]
    pub fn badge_motion(mut self, motion: &CountMotion) -> Self {
        self.badge = Some(motion.clone());
        self
    }

    /// Muted: `text-muted`, `bell-off` at the end; heard as muted.
    #[must_use]
    pub const fn muted(mut self, muted: bool) -> Self {
        self.marks.muted = muted;
        self
    }

    /// Private (heard so); its glyph shows it ([`Self::channel`] sets both).
    #[must_use]
    pub const fn private(mut self, private: bool) -> Self {
        self.marks.private = private;
        self
    }

    /// A nav row dimmed without being muted (someone offline): `text-muted`.
    #[must_use]
    pub const fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// A plain count at the end (the Inbox shortcut's), heard after the name.
    #[must_use]
    pub fn count(mut self, count: u32) -> Self {
        self.end = End::Count(count);
        self
    }

    /// A time at the end (`caption`, `text-muted`), heard after the name.
    #[must_use]
    pub fn time(mut self, time: impl Into<SharedString>) -> Self {
        self.end = End::Time(time.into());
        self
    }

    /// `element` at the end (anything the other end slots don't cover).
    #[must_use]
    pub fn end(mut self, element: impl IntoElement) -> Self {
        self.end = End::Element(element.into_any_element());
        self
    }

    /// A row action at the end (an icon button at the row size), shown while the row is hovered
    /// or has focus. Pointer only: the keyboard reaches the same through the row's menu and
    /// shortcuts. Pressing it never presses the row.
    #[must_use]
    pub fn action(mut self, action: IconButton) -> Self {
        self.actions.push(action.box_size(IconButtonSize::Row));
        self
    }

    /// The keyboard's row while focus stays in a field (a list box, the quick switcher):
    /// `bg-hover`, never like selected, and the active descendant screen readers follow.
    #[must_use]
    pub const fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Drawn on the virtual list's plate, which owns hover, the keyboard's place, focus and the
    /// list item screen readers hear: only the row's value fills and colours.
    #[must_use]
    pub const fn on_plate(mut self) -> Self {
        self.plated = true;
        self
    }

    /// What screen readers hear, composed already (a view model's [`accessible_name`]), so the
    /// row composes nothing when it draws.
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Takes keyboard focus through `focus` (a Tab stop, or a roving list's handle).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// Its label.
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }
}

impl Disableable for ListItem {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for ListItem {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Selectable for ListItem {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

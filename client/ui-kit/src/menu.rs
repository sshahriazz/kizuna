//! Menus (slice 1.5): one item type for every menu in the app, two ways to
//! show it.
//!
//! - [`ListBox`]: a filtered list that follows a text field, with focus
//!   staying in the field (the `/` command menu, the `@` mention picker).
//!   The field moves the highlight (↑ ↓), picks (Enter, Tab) and closes it
//!   (Esc); the list is drawn by [`listbox_popup`] and read to screen
//!   readers through the field ([`listbox_a11y`]), whose active descendant
//!   is the highlighted option.
//! - [`ContextMenu`]: a menu that takes focus (right-click, touch and hold,
//!   Shift-F10 or the Menu key, the block handle). Arrows, Home, End and
//!   type-ahead move; Enter or Space picks; → opens a submenu and ← or Esc
//!   closes it; Esc, Tab or a click outside closes the menu. Its owner
//!   returns focus to where it was.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    A11ySubtreeBuilder, Anchor, Animation, AnimationExt, App, Bounds, Context, DismissEvent,
    EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit, actions, anchored, canvas, div, point, prelude::*, px,
};

use crate::focus::{self, Axis, Roving, RovingList, Step};
use crate::motion;
use crate::overlay::{self, lock_scroll};
use crate::shortcuts::Shortcut;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Dismiss, FocusNext, FocusPrev};

actions!(
    menu,
    [
        /// Open the submenu of the focused menu item.
        OpenSubmenu,
        /// Close the submenu, back to its parent item.
        CloseSubmenu
    ]
);

/// Key context of a [`ContextMenu`].
pub const CONTEXT: &str = "Menu";

/// The menu's own keys (arrows come from the roving list).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const LISTS: &str = "Lists, menus and options";
    vec![
        Shortcut::new::<OpenSubmenu>(
            "menu.submenu-open",
            "Open submenu",
            LISTS,
            "right",
            Some(CONTEXT),
        ),
        Shortcut::new::<CloseSubmenu>(
            "menu.submenu-close",
            "Close submenu",
            LISTS,
            "left",
            Some(CONTEXT),
        ),
    ]
}

/// One entry of a menu or list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    /// What picking it reports (a command id, a person's id).
    pub id: SharedString,
    pub label: SharedString,
    /// Secondary text: a description, a handle.
    pub detail: Option<SharedString>,
    /// A short leading symbol (`H`, `•`, `1.`, `❝`).
    pub glyph: Option<SharedString>,
    /// Key caps of its shortcut, as shown.
    pub keys: Option<SharedString>,
    /// More words that find it when filtering.
    pub keywords: Vec<SharedString>,
    /// Items with the same group sit together, set apart by a divider. A
    /// group named for people ("Developer", "Presence": starting with a
    /// capital) also gets that name as a heading; a lowercase id
    /// ("danger") is only a divider.
    pub group: Option<SharedString>,
    /// On or off (a format that is active), if it toggles.
    pub checked: Option<bool>,
    pub disabled: bool,
    /// Destructive (drawn in the danger colour).
    pub danger: bool,
    pub submenu: Vec<MenuItem>,
}

impl MenuItem {
    #[must_use]
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.glyph = Some(glyph.into());
        self
    }

    #[must_use]
    pub fn keys(mut self, keys: Option<impl Into<SharedString>>) -> Self {
        self.keys = keys.map(Into::into);
        self
    }

    #[must_use]
    pub fn keywords(mut self, words: &[&'static str]) -> Self {
        self.keywords = words.iter().map(|&w| w.into()).collect();
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    #[must_use]
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    #[must_use]
    pub fn submenu(mut self, items: Vec<MenuItem>) -> Self {
        self.submenu = items;
        self
    }

    /// How well `query` (lower case) matches: lower is better.
    fn score(&self, query: &str) -> Option<u8> {
        let label = self.label.to_lowercase();
        let starts = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|w| w.starts_with(query))
        };
        if label.starts_with(query) {
            Some(0)
        } else if starts(&label) {
            Some(1)
        } else if self
            .keywords
            .iter()
            .any(|k| k.to_lowercase().starts_with(query))
        {
            Some(2)
        } else if self
            .detail
            .as_ref()
            .is_some_and(|d| starts(&d.to_lowercase()))
        {
            Some(3)
        } else if label.contains(query) {
            Some(4)
        } else if query.chars().count() >= 3 && subsequence(query, &label) {
            Some(5)
        } else {
            None
        }
    }
}

/// True if the characters of `needle` appear in `hay` in order (only for
/// queries of three letters or more: shorter ones match nearly anything).
fn subsequence(needle: &str, hay: &str) -> bool {
    let mut hay = hay.chars();
    needle.chars().all(|c| hay.any(|h| h == c))
}

/// The items matching `query`, best first (ties keep their order); every
/// enabled item when the query is empty.
#[must_use]
pub fn filter(items: &[MenuItem], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut scored: Vec<(u8, usize)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| !item.disabled)
        .filter_map(|(i, item)| {
            if query.is_empty() {
                Some((0, i))
            } else {
                item.score(&query).map(|s| (s, i))
            }
        })
        .collect();
    scored.sort_unstable();
    scored.into_iter().map(|(_, i)| i).collect()
}

// ── the list that follows a text field ──────────────────────────────────────

/// A filtered list with a highlighted option, driven by the text field that
/// owns it (focus never leaves the field).
#[derive(Clone, Debug, Default)]
pub struct ListBox {
    items: Vec<MenuItem>,
    shown: Vec<usize>,
    roving: Option<Roving>,
    query: String,
    scroll: ScrollHandle,
}

impl ListBox {
    #[must_use]
    pub fn new(items: Vec<MenuItem>, query: &str) -> Self {
        let mut list = Self {
            items,
            ..Self::default()
        };
        list.refilter(query);
        list
    }

    /// New items (a mention search answered); keeps the highlight on the
    /// same item when it is still there.
    pub fn set_items(&mut self, items: Vec<MenuItem>, query: &str) {
        let keep = self.active().map(|i| i.id.clone());
        self.items = items;
        self.refilter(query);
        if let Some(pos) = keep.and_then(|id| self.shown().position(|i| i.id == id)) {
            self.select(pos);
        }
    }

    /// Filters again for `query`; the best match is highlighted.
    pub fn set_query(&mut self, query: &str) {
        if query != self.query {
            self.refilter(query);
        }
    }

    fn refilter(&mut self, query: &str) {
        self.query = query.to_owned();
        self.shown = filter(&self.items, query);
        self.roving = Some(Roving::new(self.shown.len(), true));
        self.scroll.scroll_to_item(0);
    }

    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Number of options shown.
    #[must_use]
    pub fn len(&self) -> usize {
        self.shown.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    /// The shown options, in order.
    pub fn shown(&self) -> impl Iterator<Item = &MenuItem> {
        self.shown.iter().map(|&i| &self.items[i])
    }

    /// Position of the highlighted option among the shown ones.
    #[must_use]
    pub fn active_pos(&self) -> usize {
        self.roving.map_or(0, |r| r.active())
    }

    #[must_use]
    pub fn active(&self) -> Option<&MenuItem> {
        self.shown.get(self.active_pos()).map(|&i| &self.items[i])
    }

    pub fn step(&mut self, step: Step) {
        if let Some(r) = self.roving.as_mut() {
            let pos = r.step(step);
            self.reveal(pos);
        }
    }

    pub fn select(&mut self, pos: usize) {
        if let Some(r) = self.roving.as_mut() {
            r.select(pos);
            self.reveal(pos);
        }
    }

    /// Scrolls option `pos` into view. The popup's children include a
    /// heading before each group, so the option is child `pos` plus the
    /// headings up to it (see [`listbox_popup`]).
    fn reveal(&self, pos: usize) {
        let mut child = 0;
        let mut group: Option<&SharedString> = None;
        for (i, item) in self.shown().enumerate() {
            if item.group.is_some() && item.group.as_ref() != group {
                group = item.group.as_ref();
                child += 1;
            }
            if i == pos {
                break;
            }
            child += 1;
        }
        self.scroll.scroll_to_item(child);
    }

    #[must_use]
    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }
}

/// A picked or hovered option, by its position among the shown ones.
pub type OnOption = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Menus fade in and travel 4 px from their anchor (design language §8).
fn enter() -> Animation {
    Animation::new(motion::FAST).with_easing(motion::EASE_ENTER.easing())
}

/// Draws `list` (with `empty` when nothing matches). Purely visual: the
/// owning field exposes it to screen readers with [`listbox_a11y`]. Clicks
/// never take focus from the field.
pub fn listbox_popup(
    list: &ListBox,
    empty: SharedString,
    theme: &Theme,
    on_pick: OnOption,
    on_hover: OnOption,
) -> impl IntoElement + use<> {
    let c = theme.colors;
    let active = list.active_pos();
    let mut rows: Vec<gpui::AnyElement> = Vec::new();
    let mut group: Option<&SharedString> = None;
    for (pos, item) in list.shown().enumerate() {
        if item.group.is_some() && item.group.as_ref() != group {
            group = item.group.as_ref();
            rows.push(heading(item.group.clone().unwrap_or_default(), theme).into_any_element());
        }
        let (pick, hover) = (on_pick.clone(), on_hover.clone());
        rows.push(
            row(item, pos == active, theme)
                .id(("option", pos))
                .when(pos == active, |d| {
                    d.debug_selector(|| "listbox-active".into())
                })
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    pick(pos, window, cx);
                })
                .on_hover(move |&on, window, cx| {
                    if on {
                        hover(pos, window, cx);
                    }
                })
                .into_any_element(),
        );
    }
    if rows.is_empty() {
        rows.push(
            div()
                .px(px(space::S2))
                .py(px(space::S1_5))
                .text_color(c.text_muted)
                .child(empty)
                .into_any_element(),
        );
    }
    panel(theme)
        .id("listbox-popup")
        .debug_selector(|| "listbox-popup".into())
        // Nothing behind the list is hovered or clicked through it.
        .occlude()
        .track_scroll(list.scroll_handle())
        .overflow_y_scroll()
        .max_h(px(320.0))
        .w(px(280.0))
        .on_any_mouse_down(|_, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
        })
        .children(rows)
}

/// Exposes `list` under the text field whose synthetic children `builder`
/// adds: one option node per shown item, the highlighted one as the field's
/// active descendant (what a screen reader reads as you press ↑ ↓).
pub fn listbox_a11y(builder: &mut A11ySubtreeBuilder, list: &ListBox) {
    let size = list.len();
    let active = list.active_pos();
    let mut active_id = None;
    for (pos, item) in list.shown().enumerate() {
        let id = builder.synthetic_node_id(("option", pos));
        let mut node = accesskit::Node::new(Role::ListBoxOption);
        node.set_label(item.label.to_string());
        if let Some(detail) = &item.detail {
            node.set_description(detail.to_string());
        }
        node.set_selected(pos == active);
        node.set_position_in_set(pos + 1);
        node.set_size_of_set(size);
        if builder.push_child(id, node) && pos == active {
            active_id = Some(id);
        }
    }
    let field = builder.parent_node();
    field.set_has_popup(accesskit::HasPopup::Listbox);
    field.set_expanded(true);
    if let Some(id) = active_id {
        field.set_active_descendant(id);
    } else {
        field.set_description("No results".to_owned());
    }
}

// ── drawing shared by both ──────────────────────────────────────────────────

fn panel(theme: &Theme) -> gpui::Div {
    let c = theme.colors;
    div()
        .flex()
        .flex_col()
        .p(px(space::S1))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(c.border_strong)
        .bg(c.bg_overlay)
        .text_color(c.text_primary)
        .type_style(&typography::BODY)
        .shadow(theme.shadow(Elevation::Overlay))
}

fn heading(text: SharedString, theme: &Theme) -> impl IntoElement {
    div()
        .px(px(space::S2))
        .pt(px(space::S2))
        .pb(px(space::S1))
        .type_style(&typography::CAPTION)
        .text_color(theme.colors.text_muted)
        .child(text)
}

fn row(item: &MenuItem, active: bool, theme: &Theme) -> gpui::Div {
    let c = theme.colors;
    let text = if item.disabled {
        c.text_disabled
    } else if item.danger {
        c.danger_text
    } else {
        c.text_primary
    };
    let lead = match (item.checked, &item.glyph) {
        (Some(true), _) => Some(SharedString::from("✓")),
        (Some(false), _) => Some(SharedString::default()),
        (None, glyph) => glyph.clone(),
    };
    div()
        .flex()
        .items_center()
        .gap(px(space::S2))
        .px(px(space::S2))
        .py(px(space::S1_5))
        .rounded(px(radius::MD))
        .text_color(text)
        .when(active, |d| d.bg(c.bg_hover))
        .when(!item.disabled, |d| d.cursor_pointer())
        .when_some(lead, |d, glyph| {
            d.child(
                div()
                    .w(px(20.0))
                    .flex()
                    .justify_center()
                    .text_color(c.text_muted)
                    .child(glyph),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(item.label.clone())
                .when_some(item.detail.clone(), |d, detail| {
                    d.child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child(detail),
                    )
                }),
        )
        .when_some(item.keys.clone(), |d, keys| {
            d.child(
                div()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_muted)
                    .child(keys),
            )
        })
        .when(!item.submenu.is_empty(), |d| {
            d.child(div().text_color(c.text_muted).child("›"))
        })
}

// ── the menu that takes focus ───────────────────────────────────────────────

/// Where row `ix` is among a menu panel's children: a divider comes
/// before each new group (see `ContextMenu::rows`).
fn child_index(items: &[MenuItem], ix: usize) -> usize {
    ix + (1..=ix.min(items.len().saturating_sub(1)))
        .filter(|&k| items[k].group != items[k - 1].group)
        .count()
}

/// What a [`ContextMenu`] tells its owner (it also emits [`DismissEvent`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEvent {
    /// An item was picked (a submenu item reports its own id).
    Pick(SharedString),
}

/// An open submenu: the parent item and its list.
struct Sub {
    parent: usize,
    list: RovingList,
}

/// A menu at a point that takes focus while open.
/// Where a [`ContextMenu`] opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Its top-left corner at a point (a right-click, the caret).
    At(Point<Pixels>),
    /// Below a control (a menu button), flipping above when there is no room.
    Below(Bounds<Pixels>),
}

pub struct ContextMenu {
    label: SharedString,
    items: Vec<MenuItem>,
    place: Place,
    main: RovingList,
    sub: Option<Sub>,
    /// Where each top-level row was drawn last frame (submenus attach there).
    rows: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// The menu's and its submenu's scroll (the menu scrolls them itself:
    /// see the layer in `render`).
    scrolls: [ScrollHandle; 2],
    focus: FocusHandle,
    exit: crate::overlay::Exit,
}

impl EventEmitter<MenuEvent> for ContextMenu {}

impl crate::overlay::Exits for ContextMenu {
    fn exit(&self) -> &crate::overlay::Exit {
        &self.exit
    }
}
impl EventEmitter<DismissEvent> for ContextMenu {}

impl Focusable for ContextMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ContextMenu {
    /// A menu named `label` with its top-left corner at `at` (window
    /// coordinates; it moves to stay inside the window). Focuses the first
    /// item.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::placed(label, items, Place::At(at), window, cx)
    }

    /// A menu below `trigger` (window coordinates), as a menu button opens it.
    pub fn below(
        label: impl Into<SharedString>,
        items: Vec<MenuItem>,
        trigger: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::placed(label, items, Place::Below(trigger), window, cx)
    }

    fn placed(
        label: impl Into<SharedString>,
        items: Vec<MenuItem>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let labels = items.iter().map(|i| i.label.clone()).collect();
        let mut main = RovingList::new(labels, true, cx);
        if !main.is_empty() {
            main.focus(0, window, cx);
        }
        Self {
            label: label.into(),
            rows: Rc::new(RefCell::new(vec![Bounds::default(); items.len()])),
            scrolls: [ScrollHandle::new(), ScrollHandle::new()],
            items,
            place,
            main,
            sub: None,
            focus: cx.focus_handle(),
            exit: crate::overlay::Exit::default(),
        }
    }

    /// The top-level items.
    #[must_use]
    pub fn items(&self) -> &[MenuItem] {
        &self.items
    }

    /// The open submenu's parent item, if one is open.
    #[must_use]
    pub fn open_submenu(&self) -> Option<usize> {
        self.sub.as_ref().map(|s| s.parent)
    }

    fn item(&self, sub: Option<usize>, ix: usize) -> Option<&MenuItem> {
        match sub {
            Some(parent) => self.items.get(parent)?.submenu.get(ix),
            None => self.items.get(ix),
        }
    }

    /// Activates item `ix` (of the submenu of `sub`, or of the menu).
    pub fn activate(
        &mut self,
        sub: Option<usize>,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.item(sub, ix) else {
            return;
        };
        if item.disabled {
            return;
        }
        if sub.is_none() && !item.submenu.is_empty() {
            self.show_submenu(ix, true, window, cx);
            return;
        }
        cx.emit(MenuEvent::Pick(item.id.clone()));
    }

    fn show_submenu(
        &mut self,
        ix: usize,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = &self.items[ix].submenu;
        if items.is_empty() {
            self.sub = None;
        } else if self.sub.as_ref().is_none_or(|s| s.parent != ix) {
            let labels = items.iter().map(|i| i.label.clone()).collect();
            self.sub = Some(Sub {
                parent: ix,
                list: RovingList::new(labels, true, cx),
            });
        }
        if focus && let Some(sub) = self.sub.as_mut() {
            sub.list.focus(0, window, cx);
        }
        cx.notify();
    }

    fn close_submenu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(sub) = self.sub.take() else {
            return false;
        };
        self.main.focus(sub.parent, window, cx);
        cx.notify();
        true
    }

    fn in_submenu(&self, window: &Window) -> bool {
        self.sub
            .as_ref()
            .is_some_and(|s| s.list.focused(window).is_some())
    }

    fn on_open_submenu(&mut self, _: &OpenSubmenu, window: &mut Window, cx: &mut Context<Self>) {
        if !self.in_submenu(window)
            && let Some(ix) = self.main.focused(window)
        {
            self.show_submenu(ix, true, window, cx);
        }
    }

    fn on_close_submenu(&mut self, _: &CloseSubmenu, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_submenu(window) {
            self.close_submenu(window, cx);
        }
    }

    fn on_dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.in_submenu(window) && self.close_submenu(window, cx)) {
            cx.emit(DismissEvent);
        }
    }

    fn rows(
        &self,
        sub: Option<usize>,
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let (items, list) = match sub {
            Some(parent) => (
                &self.items[parent].submenu,
                &self.sub.as_ref().expect("open submenu").list,
            ),
            None => (&self.items, &self.main),
        };
        let focused = list.focused(window);
        let mut out = Vec::new();
        let mut group: Option<&SharedString> = None;
        for (ix, item) in items.iter().enumerate() {
            if item.group.as_ref() != group {
                if ix > 0 {
                    out.push(
                        div()
                            .my(px(space::S1))
                            .h(px(1.0))
                            .bg(theme.colors.border_subtle)
                            .into_any_element(),
                    );
                }
                if let Some(name) = item
                    .group
                    .clone()
                    .filter(|g| g.chars().next().is_some_and(char::is_uppercase))
                {
                    out.push(heading(name, theme).into_any_element());
                }
            }
            group = item.group.as_ref();
            let open = sub.is_none() && self.open_submenu() == Some(ix);
            let active = focused == Some(ix) || open;
            let role = if item.checked.is_some() {
                Role::MenuItemCheckBox
            } else {
                Role::MenuItem
            };
            let mut el = row(item, active, theme)
                .id(("menu-item", ix))
                .when(sub.is_none() && ix == 0, |d| {
                    d.debug_selector(|| "menu-row-0".into())
                })
                .track_focus(&self.exit.handle(&list.handle(ix)))
                .role(role)
                .aria_label(item.label.clone())
                .when_some(item.checked, |d, on| {
                    d.aria_toggled(if on {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    })
                })
                .when(!item.submenu.is_empty(), |d| d.aria_expanded(open))
                .on_click(cx.listener(move |m, _, window, cx| m.activate(sub, ix, window, cx)))
                .on_hover(cx.listener(move |m, &on: &bool, window, cx| {
                    if !on {
                        return;
                    }
                    match sub {
                        Some(_) => {
                            if let Some(s) = m.sub.as_mut() {
                                s.list.focus(ix, window, cx);
                            }
                        }
                        None => {
                            m.main.focus(ix, window, cx);
                            if m.items[ix].submenu.is_empty() {
                                m.sub = None;
                            } else {
                                m.show_submenu(ix, false, window, cx);
                            }
                        }
                    }
                    cx.notify();
                }));
            if let Some(keys) = &item.keys {
                el = el.aria_keyshortcuts(keys.clone());
            }
            if sub.is_none() {
                let rows = self.rows.clone();
                el = el.child(
                    canvas(
                        move |bounds, _, _| {
                            if let Some(slot) = rows.borrow_mut().get_mut(ix) {
                                *slot = bounds;
                            }
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
                el = el.relative();
            }
            out.push(el.into_any_element());
        }
        out
    }
}

impl Render for ContextMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Exits fade only (§7.3); a closing menu takes no clicks.
        let leaving = self.exit.progress(crate::motion::INSTANT, window, cx);
        if self.exit.is_gone() {
            return div().into_any_element();
        }
        let cover = || leaving.map(|_| crate::overlay::Exit::cover());
        self.main.sync(window);
        if let Some(sub) = self.sub.as_mut() {
            sub.list.sync(window);
        }
        let theme = cx.theme().clone();
        let viewport = window.viewport_size();
        let panels = self.scrolls[..if self.sub.is_some() { 2 } else { 1 }].to_vec();
        let main_rows = self.rows(None, window, &theme, cx);
        let main = focus::roving(
            panel(&theme)
                .id("context-menu")
                .debug_selector(|| "context-menu".into())
                .role(Role::Menu)
                .aria_label(self.label.clone())
                .min_w(px(220.0))
                .max_w(px(320.0))
                .max_h(viewport.height - px(2.0 * space::S2))
                .overflow_y_scroll()
                .track_scroll(&self.scrolls[0])
                .children(main_rows)
                .relative()
                .children(cover()),
            Axis::Vertical,
            |m: &mut Self| &mut m.main,
            |m, ix, _, _| m.scrolls[0].scroll_to_item(child_index(&m.items, ix)),
            cx,
        );
        let submenu = self.sub.as_ref().map(|s| s.parent).map(|parent| {
            let rows = self.rows(Some(parent), window, &theme, cx);
            let target = self.rows.borrow().get(parent).copied().unwrap_or_default();
            anchored()
                .attach(target, Anchor::TopRight)
                .offset(point(px(space::S1), px(-space::S1)))
                .snap_to_window_with_margin(px(space::S2))
                .child(
                    focus::roving(
                        panel(&theme)
                            .id("context-submenu")
                            .role(Role::Menu)
                            .aria_label(self.items[parent].label.clone())
                            .min_w(px(200.0))
                            .max_w(px(320.0))
                            .max_h(viewport.height - px(2.0 * space::S2))
                            .overflow_y_scroll()
                            .track_scroll(&self.scrolls[1])
                            .children(rows)
                            .relative()
                            .children(cover()),
                        Axis::Vertical,
                        |m: &mut Self| &mut m.sub.as_mut().expect("open submenu").list,
                        |m, ix, _, _| {
                            if let Some(parent) = m.open_submenu() {
                                let at = child_index(&m.items[parent].submenu, ix);
                                m.scrolls[1].scroll_to_item(at);
                            }
                        },
                        cx,
                    )
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation()),
                )
        });
        // A transparent layer over the window: a click outside the menu
        // closes it (and does nothing else).
        let layer = div()
            .id("menu-layer")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .w(viewport.width)
            .h(viewport.height);
        // Leaving, the window behind gets the pointer and the wheel again.
        let layer = match leaving {
            Some(t) => layer.opacity(1.0 - t),
            None => layer
                .occlude()
                // Nothing behind an open menu scrolls; the menu scrolls itself.
                .child(lock_scroll(panels))
                .on_any_mouse_down(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
        };
        anchored()
            .position(point(px(0.0), px(0.0)))
            .child(
                layer
                    .on_action(cx.listener(Self::on_open_submenu))
                    .on_action(cx.listener(Self::on_close_submenu))
                    .on_action(cx.listener(Self::on_dismiss))
                    // Menus are not tab stops: Tab closes the menu.
                    .on_action(cx.listener(|_, _: &FocusNext, _, cx| cx.emit(DismissEvent)))
                    .on_action(cx.listener(|_, _: &FocusPrev, _, cx| cx.emit(DismissEvent)))
                    .child(
                        match self.place {
                            Place::At(at) => anchored()
                                .position(at)
                                .snap_to_window_with_margin(px(space::S2)),
                            Place::Below(trigger) => overlay::attach(trigger, overlay::Side::Below),
                        }
                        .child(
                            main.on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                                .with_animation("menu-enter", enter(), |d, t| {
                                    d.opacity(t).mt(px(4.0 * (1.0 - t)))
                                }),
                        ),
                    )
                    .children(submenu),
            )
            .into_any_element()
    }
}

/// Opens a menu named `label` of `items` below `at`, in `slot` of view `V`;
/// `on_pick` gets the picked item's id once the menu has closed (focus has
/// gone back). The menu of a [`crate::choice::Select`].
#[allow(clippy::too_many_arguments)]
pub fn open_below<V: 'static>(
    view: &mut V,
    slot: fn(&mut V) -> &mut crate::overlay::Slot<ContextMenu>,
    label: impl Into<SharedString>,
    items: Vec<MenuItem>,
    at: gpui::Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut gpui::Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Window, &mut gpui::Context<V>) + 'static,
) {
    let label: SharedString = label.into();
    let menu = slot(view).open(
        crate::overlay::Kind::Menu,
        slot,
        move |window, cx| ContextMenu::below(label, items, at, window, cx),
        window,
        cx,
    );
    let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
        let MenuEvent::Pick(id) = e;
        let id = id.clone();
        slot(v).close(window, cx);
        on_pick(v, &id, window, cx);
        cx.notify();
    });
    slot(view).keep(picked);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuItem> {
        vec![
            MenuItem::new("text", "Text").keywords(&["paragraph", "plain"]),
            MenuItem::new("bullet", "Bulleted list").keywords(&["ul", "unordered"]),
            MenuItem::new("numbered", "Numbered list").keywords(&["ol", "ordered"]),
            MenuItem::new("quote", "Quote").keywords(&["blockquote"]),
            MenuItem::new("code", "Code block").keywords(&["pre", "snippet"]),
            MenuItem::new("off", "Disabled").disabled(true),
        ]
    }

    fn ids(items: &[MenuItem], query: &str) -> Vec<&'static str> {
        filter(items, query)
            .into_iter()
            .map(|i| match &*items[i].id {
                "text" => "text",
                "bullet" => "bullet",
                "numbered" => "numbered",
                "quote" => "quote",
                "code" => "code",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn filtering_ranks_prefixes_then_words_then_keywords() {
        let items = items();
        assert_eq!(
            ids(&items, ""),
            ["text", "bullet", "numbered", "quote", "code"],
            "disabled items never show"
        );
        assert_eq!(ids(&items, "q"), ["quote"]);
        assert_eq!(ids(&items, "list"), ["bullet", "numbered"], "a later word");
        assert_eq!(ids(&items, "ol"), ["numbered"], "a keyword");
        assert_eq!(ids(&items, "COD"), ["code"], "any case");
        assert_eq!(ids(&items, "cblk"), ["code"], "letters in order");
        assert!(ids(&items, "zzz").is_empty());
    }

    #[test]
    fn a_list_box_highlights_the_best_match_and_wraps() {
        let mut list = ListBox::new(items(), "");
        assert_eq!(list.len(), 5);
        assert_eq!(list.active().map(|i| &*i.id), Some("text"));
        list.step(Step::Prev);
        assert_eq!(list.active().map(|i| &*i.id), Some("code"), "wraps");
        list.set_query("li");
        assert_eq!(list.active().map(|i| &*i.id), Some("bullet"));
        list.step(Step::Next);
        assert_eq!(list.active().map(|i| &*i.id), Some("numbered"));
        // New results keep the highlighted item.
        list.set_items(items(), "li");
        assert_eq!(list.active().map(|i| &*i.id), Some("numbered"));
        list.set_query("nothing");
        assert!(list.is_empty() && list.active().is_none());
    }
}

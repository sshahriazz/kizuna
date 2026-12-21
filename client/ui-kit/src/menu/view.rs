//! The menu overlay (docs/04 §9.9 "Menu"): one view for a menu of actions (a context menu, a
//! dropdown, a submenu) and for a select's list of options, opened into a
//! [`Slot`](crate::overlay::Slot). It enters on §7.3 row 10 (fades in, moving `move-overlay`
//! away from its trigger; a submenu fades only), closes at once when an item is chosen and fades
//! out on Esc or a press outside. Its own small view samples the motion, so only it redraws.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Empty, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, ScrollHandle,
    SharedString, Styled as _, Window,
};

use super::entry::{MenuEntry, OnChoose};
use super::items::Items;
use super::list_box::{ListBoxState, OnPick, list_box};
use super::panel::{self, Width};
use crate::ActiveTheme as _;
use crate::focus::RovingList;
use crate::motion::Toward;
use crate::motion::choreography;
use crate::overlay::{Aim, Kind, Layer, Overlay, Place, Shown, Slot, TriggerBounds, dismisser};
use crate::shortcuts::actions::{FocusNext, FocusPrev};

/// A submenu's item was chosen: its parent closes too, and the topmost menu runs the action.
pub(crate) struct Chosen(pub Option<OnChoose>);

/// Tab (`true`) or Shift-Tab left a submenu: its parent closes too, and focus moves on from
/// the trigger.
pub(crate) struct Tabbed(pub bool);

/// The most Tab stops Tab or Shift-Tab steps over as it leaves a menu: one for each open menu
/// (its submenus' too), then the control past them.
const LEAVE_STEPS: usize = 8;

/// What the menu shows.
pub(crate) enum Body {
    Items(Items),
    /// A select's options: a list box holding focus, at least `min_width` wide.
    Options {
        state: Entity<ListBoxState>,
        on_pick: OnPick,
        min_width: Pixels,
    },
}

/// A menu. Open it into a [`Slot`] with [`Kind::Menu`]: build it with [`Menu::new`] (actions) or
/// [`Menu::list`] (a select's options).
pub struct Menu {
    pub(super) label: SharedString,
    pub(super) body: Body,
    pub(super) place: Place,
    /// A submenu: it fades only, and sits within its parent's layer.
    pub(super) nested: bool,
    /// A context menu (opened at the pointer, or on a row from the keyboard): it may stand as
    /// tall as the window allows before its rows scroll, not `layout-menu-max-height`.
    pub(super) context: bool,
    pub(super) shown: Shown,
    pub(super) container: FocusHandle,
    /// The open submenu, if any.
    pub(super) submenu: Slot<Menu>,
    /// Where its panel was drawn last frame: a parent menu's pointer aims at it.
    pub(super) drawn: TriggerBounds,
}

impl EventEmitter<DismissEvent> for Menu {}
impl EventEmitter<Chosen> for Menu {}
impl EventEmitter<Tabbed> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for Menu {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The first item (the last after [`Menu::from_end`]), or the list of options.
    fn first_focus(&self, cx: &App) -> FocusHandle {
        match &self.body {
            Body::Items(items) if !items.list.is_empty() => items.list.handle(items.list.active()),
            Body::Items(_) => self.container.clone(),
            Body::Options { state, .. } => state.read(cx).focus_handle().clone(),
        }
    }
}

impl Menu {
    /// A menu of `entries`, named `label` for screen readers ("Channel actions"), at `place`
    /// ([`super::below`], [`super::at_pointer`]). Opened from the keyboard, its first item is
    /// highlighted at once; opened by the pointer, nothing is until the pointer or a key moves.
    /// Placed [`super::at_pointer`], it is a context menu ([`Menu::context`]).
    pub fn new(
        label: impl Into<SharedString>,
        entries: impl IntoIterator<Item = MenuEntry>,
        place: Place,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let entries: Rc<[MenuEntry]> = entries.into_iter().collect();
        let highlight = window.last_input_was_keyboard();
        Self::with_items(label.into(), entries, place, false, highlight, cx)
    }

    /// A submenu beside its row.
    pub(super) fn submenu(
        label: SharedString,
        entries: Rc<[MenuEntry]>,
        place: Place,
        highlight: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_items(label, entries, place, true, highlight, cx)
    }

    fn with_items(
        label: SharedString,
        entries: Rc<[MenuEntry]>,
        place: Place,
        nested: bool,
        highlight: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let labels: Vec<SharedString> = entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item(item) => Some(item.label.clone()),
                _ => None,
            })
            .collect();
        let rows = entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| matches!(e, MenuEntry::Item(_)).then_some(i))
            .collect();
        let bounds = labels.iter().map(|_| TriggerBounds::new()).collect();
        let container = cx.focus_handle();
        Self {
            label,
            body: Body::Items(Items {
                list: RovingList::new(labels, true, cx),
                entries,
                rows,
                bounds,
                highlight,
                scroll: ScrollHandle::new(),
                open_sub: None,
                under: None,
                aim: Aim::new(),
            }),
            place,
            nested,
            context: !nested && super::is_at_point(place),
            shown: Shown::new(),
            submenu: Slot::new(&container),
            container,
            drawn: TriggerBounds::new(),
        }
    }

    /// A select's options (`state`), named `label`, at least `min_width` wide (its trigger's).
    /// Choosing one closes the menu at once, gives focus back to the select, then runs
    /// `on_pick`.
    pub fn list(
        label: impl Into<SharedString>,
        state: Entity<ListBoxState>,
        place: Place,
        min_width: Pixels,
        on_pick: OnPick,
        cx: &mut Context<Self>,
    ) -> Self {
        let container = cx.focus_handle();
        Self {
            label: label.into(),
            body: Body::Options {
                state,
                on_pick,
                min_width,
            },
            place,
            nested: false,
            context: false,
            shown: Shown::new(),
            submenu: Slot::new(&container),
            container,
            drawn: TriggerBounds::new(),
        }
    }

    /// Starts on the last item (a menu opened with ↑).
    #[must_use]
    pub fn from_end(mut self) -> Self {
        if let Body::Items(items) = &mut self.body {
            let last = items.list.len().saturating_sub(1);
            items.list.select(last);
        }
        self
    }

    /// A context menu opened on a row from the keyboard (Shift+F10, the Menu key) and placed
    /// [`super::below`] it: like one opened at the pointer, it may stand as tall as the window
    /// allows before its rows scroll. Dropdowns and selects stay within
    /// `layout-menu-max-height`.
    #[must_use]
    pub fn context(mut self) -> Self {
        self.context = !self.nested;
        self
    }

    /// The list of options a select opened, if this is one.
    #[must_use]
    pub fn options(&self) -> Option<&Entity<ListBoxState>> {
        match &self.body {
            Body::Options { state, .. } => Some(state),
            Body::Items(_) => None,
        }
    }

    /// Closes at once, every menu above this one too, and runs `action` once focus is back.
    pub(super) fn finish(
        &mut self,
        action: Option<OnChoose>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shown.close_now();
        if self.nested {
            // Its parent hears first: closing drops the parent's subscription to it.
            cx.emit(Chosen(action));
            cx.emit(DismissEvent);
            return;
        }
        // The action runs after the close, once focus is back on the trigger.
        cx.emit(DismissEvent);
        if let Some(action) = action {
            window.defer(cx, move |window, cx| action(window, cx));
        }
    }

    /// Tab (`forward`) or Shift-Tab (WAI-ARIA menu): every menu closes (fading, as on Esc),
    /// focus goes back to the trigger and moves on from it, to the next control or the one
    /// before.
    pub(super) fn leave(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.nested {
            // Its parent hears first: closing drops the parent's subscription to it.
            cx.emit(Tabbed(forward));
            cx.emit(DismissEvent);
            return;
        }
        cx.emit(DismissEvent);
        let container = self.container.clone();
        window.defer(cx, move |window, cx| {
            // The Tab order is the frame drawn last, where this menu (drawn deferred, so last)
            // still has its Tab stops: step past them, or Shift-Tab from the first control
            // (Tab from the last) would land on a row that is gone.
            let from = window.focused(cx);
            for _ in 0..LEAVE_STEPS {
                if forward {
                    window.focus_next(cx);
                } else {
                    window.focus_prev(cx);
                }
                if !container.contains_focused(window, cx) {
                    return;
                }
            }
            if let Some(from) = from {
                window.focus(&from, cx);
            }
        });
    }

    /// The options body: a list box that holds focus.
    fn options_content(&self, cx: &mut Context<Self>) -> Option<(AnyElement, Width)> {
        let Body::Options {
            state,
            on_pick,
            min_width,
        } = &self.body
        else {
            return None;
        };
        let this = cx.weak_entity();
        let on_pick = Rc::clone(on_pick);
        let list = list_box("menu-options", self.label.clone(), state).on_pick(
            move |index, window, cx| {
                let closed = this.update(cx, |menu, cx| {
                    menu.shown.close_now();
                    cx.emit(DismissEvent);
                });
                if closed.is_ok() {
                    let on_pick = Rc::clone(&on_pick);
                    window.defer(cx, move |window, cx| on_pick(index, window, cx));
                }
            },
        );
        Some((list.into_any_element(), Width::List { min: *min_width }))
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toward = match self.place {
            Place::Attached { side, .. } => side.toward(),
            Place::Centred | Place::Upper | Place::Edge | Place::Corner => Toward::Down,
        };
        let entrance = choreography::menu(&cx.theme().motion, toward, self.nested);
        let stage = self.shown.stage(Kind::Menu, &entrance, window, cx);
        if !stage.open && self.submenu.is_open() {
            self.submenu.close(window, cx);
        }
        if stage.is_gone() {
            return Empty.into_any_element();
        }
        let theme = Arc::clone(cx.theme());
        let items = matches!(self.body, Body::Items(_));
        let (content, width) = match self.options_content(cx) {
            Some(options) => options,
            None => (self.items_content(window, cx), Width::Actions),
        };
        // Its test selector: a submenu is told apart from the menu it opened from.
        let id = if self.nested {
            "submenu-panel"
        } else {
            "menu-panel"
        };
        let mut layer = Layer::new(id, Kind::Menu, &self.shown, &self.container, dismisser(cx))
            .place(self.place);
        if items {
            layer = layer.role(Role::Menu, self.label.clone());
        }
        if self.nested {
            layer = layer.within_overlay();
        }
        // Tab leaves every menu; this sits inside the layer's own Tab handling, so it wins.
        let surface = panel::surface(content, width, &theme)
            .relative()
            .child(self.drawn.track())
            .on_action(cx.listener(|m, _: &FocusNext, w, cx| m.leave(true, w, cx)))
            .on_action(cx.listener(|m, _: &FocusPrev, w, cx| m.leave(false, w, cx)));
        layer.child(surface).render(&stage, window, cx)
    }
}

//! A menu's items (docs/04 §9.9 "Menu", §11.2 *Roving focus*; WAI-ARIA menu): one Tab stop
//! with roving focus. ↑ ↓ move and wrap, Home and End jump, a typed letter finds the next item
//! starting with it; the pointer moves the highlight too. → (or Enter, Space, a click, the
//! pointer) opens a submenu beside its row, ← closes it. Moving the highlight keeps it in view
//! while the menu scrolls itself. On its way into an open submenu the pointer may cross other
//! rows: they leave the submenu open while it heads into it ([`Aim`]).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Point, Role, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::entry::{Check, Does, MenuEntry, MenuItem};
use super::panel;
use super::row::Row;
use super::view::{Body, Chosen, Menu, Tabbed};
use super::{CloseSubmenu, OpenSubmenu, after};
use crate::ActiveTheme as _;
use crate::focus::{RovingList, Step, typed_letter};
use crate::overlay::{Aim, Kind, TriggerBounds};
use crate::press::Press;
use crate::shortcuts::{
    self,
    actions::{SelectFirst, SelectLast, SelectNext, SelectPrev},
};
use crate::traits::{Clickable as _, Toggleable as _};

/// Key context of a menu's rows: the roving list's ↑ ↓ Home End, and the menu's ← →.
const KEYS: &str = "Roving Menu";

/// A menu's items and where its keyboard is.
pub(crate) struct Items {
    /// The items' focus, one Tab stop (wrapping), with type-ahead on their labels.
    pub list: RovingList,
    pub entries: Rc<[MenuEntry]>,
    /// The entry each item is (separators and headings are not items).
    pub rows: Vec<usize>,
    /// Where each item was drawn: a submenu opens beside its row.
    pub bounds: Vec<TriggerBounds>,
    /// A row is highlighted (`bg-hover`): from the start when opened by keyboard, else once the
    /// pointer or a key moves.
    pub highlight: bool,
    pub scroll: ScrollHandle,
    /// The item whose submenu is open.
    pub open_sub: Option<usize>,
    /// The row under the pointer.
    pub under: Option<usize>,
    /// Where the pointer was, to tell whether it heads into the open submenu.
    pub aim: Aim,
}

impl Items {
    fn item(&self, k: usize) -> Option<&MenuItem> {
        match self.entries.get(*self.rows.get(k)?)? {
            MenuEntry::Item(item) => Some(item),
            _ => None,
        }
    }
}

impl Menu {
    fn items_mut(&mut self) -> Option<&mut Items> {
        match &mut self.body {
            Body::Items(items) => Some(items),
            Body::Options { .. } => None,
        }
    }

    fn items(&self) -> Option<&Items> {
        match &self.body {
            Body::Items(items) => Some(items),
            Body::Options { .. } => None,
        }
    }

    /// The item whose submenu is open.
    fn open_sub(&self) -> Option<usize> {
        self.items()
            .and_then(|items| items.open_sub)
            .filter(|_| self.submenu.is_open())
    }

    /// Whether item `k`'s submenu is open.
    fn sub_open(&self, k: usize) -> bool {
        self.open_sub() == Some(k)
    }

    /// The item holding focus in this menu (not in its submenu).
    fn focused_item(&self, window: &Window) -> Option<usize> {
        self.items()?.list.focused(window)
    }

    /// ↑ ↓ Home End. With nothing highlighted yet, ↓ and Home light the first item, ↑ and End
    /// the last.
    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if self.focused_item(window).is_none() {
            cx.propagate();
            return;
        }
        let Some(items) = self.items_mut() else {
            return;
        };
        let index = if items.highlight {
            items.list.go(step, window, cx)
        } else {
            items.highlight = true;
            let index = match step {
                Step::Next | Step::First => 0,
                Step::Prev | Step::Last => items.list.len().saturating_sub(1),
            };
            items.list.focus(index, window, cx);
            index
        };
        if let Some(&entry) = items.rows.get(index) {
            items.scroll.scroll_to_item(entry);
        }
        if self.submenu.is_open() {
            self.submenu.close(window, cx);
        }
        cx.notify();
    }

    /// A typed letter: the next item starting with what was typed.
    fn typed(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(letter) = typed_letter(event) else {
            return;
        };
        if self.focused_item(window).is_none() {
            return;
        }
        let Some(items) = self.items_mut() else {
            return;
        };
        if let Some(index) = items.list.type_ahead(letter, window, cx) {
            items.highlight = true;
            if let Some(&entry) = items.rows.get(index) {
                items.scroll.scroll_to_item(entry);
            }
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Whether the pointer, now at `at`, heads into the open submenu (it crosses other rows on
    /// the way, which leave the submenu open).
    fn aiming(&self, at: Point<Pixels>, cx: &App) -> bool {
        let (Some(items), Some(sub)) = (self.items(), self.submenu.view()) else {
            return false;
        };
        self.submenu.is_open() && items.aim.heading_into(at, sub.read(cx).drawn.get())
    }

    /// Every pointer move over the rows: a row the pointer stopped heading across (into the
    /// submenu) takes over, then the move is noted.
    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waiting = self
            .items()
            .and_then(|items| items.under)
            .filter(|&k| self.open_sub().is_some_and(|open| open != k));
        if let Some(k) = waiting
            && !self.aiming(event.position, cx)
        {
            self.hovered(k, window, cx);
        }
        if let Some(items) = self.items() {
            items.aim.moved(event.position);
        }
    }

    /// The pointer left item `k`.
    fn unhovered(&mut self, k: usize) {
        if let Some(items) = self.items_mut()
            && items.under == Some(k)
        {
            items.under = None;
        }
    }

    /// The pointer came onto item `k`: it is highlighted and takes focus; a submenu row opens
    /// its submenu, any other row closes one, unless the pointer is on its way into it.
    fn hovered(&mut self, k: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(items) = self.items_mut() {
            items.under = Some(k);
        }
        let crossing = self.open_sub().is_some_and(|open| open != k);
        if crossing && self.aiming(window.mouse_position(), cx) {
            return;
        }
        let sub_open = self.sub_open(k);
        let Some(items) = self.items_mut() else {
            return;
        };
        items.highlight = true;
        let opens = items.item(k).is_some_and(MenuItem::opens_submenu);
        if !sub_open && items.list.focused(window) != Some(k) {
            items.list.focus(k, window, cx);
        }
        if opens && !sub_open {
            self.open_submenu(k, false, window, cx);
        } else if !opens && self.submenu.is_open() {
            self.submenu.close(window, cx);
        }
        cx.notify();
    }

    /// Item `k` was chosen (a click, Enter, Space): a submenu opens; anything else closes every
    /// menu and runs.
    fn choose(
        &mut self,
        k: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(items) = self.items_mut() else {
            return;
        };
        let Some(item) = items.item(k).cloned() else {
            return;
        };
        if item.disabled {
            return;
        }
        match item.does {
            Does::Open(_) => {
                let keyboard = matches!(event, ClickEvent::Keyboard(_));
                self.open_submenu(k, keyboard, window, cx);
            }
            Does::Run(action) => self.finish(action, window, cx),
        }
    }

    /// → on a submenu row.
    fn open_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(k) = self.focused_item(window) else {
            cx.propagate();
            return;
        };
        let opens = self
            .items()
            .and_then(|items| items.item(k))
            .is_some_and(|item| item.opens_submenu() && !item.disabled);
        if opens {
            self.open_submenu(k, true, window, cx);
        }
    }

    /// ← in a submenu: it closes, and focus goes back to its row.
    fn close_as_submenu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.nested || self.focused_item(window).is_none() {
            cx.propagate();
            return;
        }
        cx.emit(gpui::DismissEvent);
    }

    /// Opens item `k`'s submenu beside it; from the keyboard its first item is highlighted.
    fn open_submenu(
        &mut self,
        k: usize,
        keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sub_open(k) {
            return;
        }
        let Some(items) = self.items_mut() else {
            return;
        };
        let Some(item) = items.item(k) else {
            return;
        };
        let Does::Open(entries) = &item.does else {
            return;
        };
        let (label, entries) = (item.label.clone(), Rc::clone(entries));
        let place = after(items.bounds[k].get());
        items.open_sub = Some(k);
        let view = self.submenu.open(
            Kind::Menu,
            |menu: &mut Self| &mut menu.submenu,
            move |_, cx| Menu::submenu(label, entries, place, keyboard, cx),
            window,
            cx,
        );
        let chosen = cx.subscribe_in(&view, window, |menu, _, event: &Chosen, window, cx| {
            menu.finish(event.0.clone(), window, cx);
        });
        let tabbed = cx.subscribe_in(&view, window, |menu, _, event: &Tabbed, window, cx| {
            menu.leave(event.0, window, cx);
        });
        self.submenu.keep(chosen);
        self.submenu.keep(tabbed);
        cx.notify();
    }

    /// The items' rows, with their keys, and the open submenu.
    pub(super) fn items_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let focused = self.focused_item(window);
        let open_sub = self.open_sub();
        let Body::Items(items) = &self.body else {
            return gpui::Empty.into_any_element();
        };
        let mut rows = Vec::with_capacity(items.entries.len());
        let mut k = 0;
        for entry in items.entries.iter() {
            let item = match entry {
                MenuEntry::Separator => {
                    rows.push(panel::separator(&theme));
                    continue;
                }
                MenuEntry::Heading(text) => {
                    rows.push(panel::heading(text.clone(), &theme));
                    continue;
                }
                MenuEntry::Item(item) => item,
            };
            let here = k;
            k += 1;
            let sub = open_sub == Some(here);
            let row = Row {
                icon: item.icon,
                lead: item
                    .presence
                    .map(super::row::Lead::Presence)
                    .or_else(|| item.emoji.clone().map(super::row::Lead::Emoji)),
                detail: item.detail.clone(),
                shortcut: item
                    .shortcut
                    .and_then(|id| shortcuts::display(cx, id))
                    .map(Into::into),
                check: item.check.is_some_and(Check::is_on),
                submenu: item.opens_submenu(),
                destructive: item.destructive,
                disabled: item.disabled,
                current: items.highlight && (focused == Some(here) || sub),
                ..Row::new(item.id.clone(), item.label.clone())
            };
            let role = match item.check {
                Some(Check::Box(_)) => Role::MenuItemCheckBox,
                Some(Check::Radio(_)) => Role::MenuItemRadio,
                None => Role::MenuItem,
            };
            let mut press = Press::default()
                .focusable(&self.shown.handle(&items.list.handle(here)))
                .focusable_when_disabled(true)
                .on_hover(cx.listener(move |menu, on: &bool, window, cx| {
                    if *on {
                        menu.hovered(here, window, cx);
                    } else {
                        menu.unhovered(here);
                    }
                }))
                .on_click(cx.listener(move |menu, event: &ClickEvent, window, cx| {
                    menu.choose(here, event, window, cx);
                }));
            if let Some(check) = item.check {
                press = press.toggle_state(check.is_on());
            }
            let mut el = row.live(role, press, window, cx);
            if item.disabled
                && let Some(reason) = item.reason.clone()
            {
                el = el.aria_description(reason);
            }
            if let Some(keys) = item.shortcut.and_then(|id| shortcuts::aria_keys(cx, id)) {
                el = el.aria_keyshortcuts(keys);
            }
            if item.opens_submenu() {
                el = el.aria_expanded(sub).child(items.bounds[here].track());
            }
            rows.push(el.into_any_element());
        }
        let scroll = items.scroll.clone();
        let max_height = if self.context {
            panel::context_rows_height(window.viewport_size().height, &theme)
        } else {
            panel::rows_height(&theme)
        };
        div()
            .key_context(KEYS)
            .flex()
            .flex_col()
            .on_action(cx.listener(|m, _: &SelectNext, w, cx| m.step(Step::Next, w, cx)))
            .on_action(cx.listener(|m, _: &SelectPrev, w, cx| m.step(Step::Prev, w, cx)))
            .on_action(cx.listener(|m, _: &SelectFirst, w, cx| m.step(Step::First, w, cx)))
            .on_action(cx.listener(|m, _: &SelectLast, w, cx| m.step(Step::Last, w, cx)))
            .on_action(cx.listener(|m, _: &OpenSubmenu, w, cx| m.open_focused(w, cx)))
            .on_action(cx.listener(|m, _: &CloseSubmenu, w, cx| m.close_as_submenu(w, cx)))
            .on_key_down(cx.listener(Self::typed))
            .on_mouse_move(cx.listener(Self::pointer_moved))
            .child(panel::rows("rows", rows, max_height, &scroll))
            .children(self.submenu.render())
            .into_any_element()
    }
}

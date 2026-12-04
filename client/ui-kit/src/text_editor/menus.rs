//! The editor's menus (slice 1.5): the `/` command menu and `@` mention
//! picker that follow the caret (focus stays in the editor), the context
//! menu and block menu, the selection toolbar, the ⌘⇧U link dialog and the
//! block handle.

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, DismissEvent, Entity, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, accesskit, anchored, deferred, div,
    point, prelude::*, px, size,
};
use kizuna_rich_text::{Mention, Trigger, TriggerKind};

use super::commands::{self, Effect, id};
use super::link::{LinkDialog, LinkEvent};
use super::{MAC, TextEditor};
use crate::Dismiss;
use crate::focus::{self, Axis, Step};
use crate::menu::{ContextMenu, ListBox, MenuEvent, MenuItem, listbox_a11y, listbox_popup};
use crate::overlay::{self, Kind, lock_scroll};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};

/// Who can be mentioned: the app answers a query with people (or channels).
pub trait MentionSource {
    fn search(&self, query: &str, cx: &App) -> Vec<MentionOption>;
}

/// One answer: the chip it inserts and a line under the name (a handle,
/// a title).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionOption {
    pub mention: Mention,
    pub detail: Option<SharedString>,
}

/// The open `/` or `@` list.
pub(super) struct Popup {
    pub trigger: Trigger,
    pub list: ListBox,
    /// The mentions behind the `@` list's options, by option id.
    pub people: Vec<Mention>,
}

/// A menu or dialog that has focus while open.
pub(super) enum Overlay {
    Menu {
        menu: Entity<ContextMenu>,
        _events: [Subscription; 2],
    },
    Link {
        dialog: Entity<LinkDialog>,
        _events: [Subscription; 2],
    },
}

/// A block handle being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct BlockDrag {
    pub line: usize,
    pub start_y: Pixels,
    pub moved: bool,
    /// The line the blocks would land before.
    pub target: usize,
}

/// Width of the gutter the block handle sits in (rich editors).
pub(super) const GUTTER: f32 = space::S6;

impl TextEditor {
    /// People (and channels) for the `@` picker; without a source `@` is
    /// just a character.
    #[must_use]
    pub fn mentions(mut self, source: impl MentionSource + 'static) -> Self {
        self.mentions = Some(Rc::new(source));
        self
    }

    /// True while the `/` or `@` list is open.
    #[must_use]
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// The open list's options (labels), the highlighted one first marked
    /// with `>` (tests and the Gallery).
    #[must_use]
    pub fn popup_options(&self) -> Vec<String> {
        self.popup.as_ref().map_or_else(Vec::new, |p| {
            let active = p.list.active_pos();
            p.list
                .shown()
                .enumerate()
                .map(|(i, item)| {
                    let mark = if i == active { ">" } else { " " };
                    format!("{mark}{}", item.label)
                })
                .collect()
        })
    }

    /// The text box's top and visible height, and how far it is scrolled
    /// (window coordinates, as last drawn).
    #[cfg(any(test, feature = "test-support"))]
    pub fn text_box(&self) -> Option<(Pixels, Pixels, Pixels)> {
        let laid = self.layout.as_ref()?;
        Some((laid.origin.y, laid.visible_height, self.scroll_y))
    }

    /// True while a context menu, block menu or link dialog is open.
    #[must_use]
    pub fn overlay_open(&self) -> bool {
        self.overlay.is_some()
    }

    /// The open menu (tests drive it).
    #[must_use]
    pub fn open_menu(&self) -> Option<&Entity<ContextMenu>> {
        match &self.overlay {
            Some(Overlay::Menu { menu, .. }) => Some(menu),
            _ => None,
        }
    }

    /// The open link dialog (tests drive it).
    #[must_use]
    pub fn link_dialog(&self) -> Option<&Entity<LinkDialog>> {
        match &self.overlay {
            Some(Overlay::Link { dialog, .. }) => Some(dialog),
            _ => None,
        }
    }

    // ── the list that follows the caret ─────────────────────────────────

    /// Opens, refilters or closes the `/` and `@` list after a change.
    pub(super) fn sync_popup(&mut self, cx: &App) {
        let trigger = self.editor.trigger();
        if trigger.as_ref().map(|t| t.range.start) != self.dismissed {
            self.dismissed = None;
        }
        let Some(trigger) = trigger.filter(|_| self.dismissed.is_none()) else {
            self.popup = None;
            return;
        };
        let same = self.popup.as_ref().is_some_and(|p| {
            p.trigger.kind == trigger.kind && p.trigger.range.start == trigger.range.start
        });
        match trigger.kind {
            TriggerKind::Slash => {
                if same && let Some(p) = self.popup.as_mut() {
                    p.list.set_query(&trigger.query);
                    p.trigger = trigger;
                } else {
                    let items = commands::slash_items(&self.editor, cx);
                    self.popup = Some(Popup {
                        list: ListBox::new(items, &trigger.query),
                        trigger,
                        people: Vec::new(),
                    });
                }
            }
            TriggerKind::Mention => {
                let Some(source) = self.mentions.clone() else {
                    self.popup = None;
                    return;
                };
                let found = source.search(&trigger.query, cx);
                let items: Vec<MenuItem> = found
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let mut item = MenuItem::new(i.to_string(), o.mention.label.clone()).glyph(
                            SharedString::from(
                                o.mention.display().chars().take(1).collect::<String>(),
                            ),
                        );
                        item.detail.clone_from(&o.detail);
                        item
                    })
                    .collect();
                let people = found.into_iter().map(|o| o.mention).collect();
                // The source has filtered already.
                match self.popup.as_mut().filter(|_| same) {
                    Some(p) => {
                        p.list.set_items(items, "");
                        p.people = people;
                        p.trigger = trigger;
                    }
                    None => {
                        self.popup = Some(Popup {
                            list: ListBox::new(items, ""),
                            trigger,
                            people,
                        });
                    }
                }
            }
        }
    }

    /// Moves the highlight; `false` when no list is open.
    pub(super) fn popup_step(&mut self, step: Step, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.popup.as_mut() else {
            return false;
        };
        p.list.step(step);
        cx.notify();
        true
    }

    /// Closes the list until the caret leaves this trigger (Esc).
    pub(super) fn popup_dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.popup.take() else {
            return false;
        };
        self.dismissed = Some(p.trigger.range.start);
        cx.notify();
        true
    }

    /// Picks option `pos` (or the highlighted one). `false` when no list is
    /// open or nothing matches.
    pub(super) fn popup_pick(
        &mut self,
        pos: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.popup.as_mut() else {
            return false;
        };
        if let Some(pos) = pos {
            p.list.select(pos);
        }
        let Some(item) = p.list.active().cloned() else {
            return false;
        };
        let trigger = p.trigger.clone();
        match trigger.kind {
            TriggerKind::Slash => {
                self.apply(window, cx, false, |t| t.editor.remove_trigger(&trigger));
                self.popup = None;
                self.run_command(&item.id, window, cx);
            }
            TriggerKind::Mention => {
                let mention = item
                    .id
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| p.people.get(i).cloned());
                if let Some(mention) = mention {
                    self.apply(window, cx, false, |t| {
                        t.editor.complete_mention(&trigger, &mention);
                    });
                }
            }
        }
        true
    }

    // ── commands ────────────────────────────────────────────────────────

    /// Runs a command from the registry on this editor.
    pub fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = commands::get(id, cx) else {
            return;
        };
        if command.rich && !self.editor.config().rich {
            return;
        }
        match command.effect {
            Effect::Block(block) => self.format(window, cx, |e| e.turn_into(&block)),
            Effect::Mark(mark) => self.format(window, cx, |e| e.toggle_mark(mark)),
            Effect::Edit(edit) => self.format(window, cx, |e| edit(e)),
            Effect::Action(action) => {
                let focus = self.focus.clone();
                window.focus(&focus, cx);
                window.defer(cx, move |window, cx| {
                    focus.dispatch_action(action.as_ref(), window, cx);
                });
            }
        }
    }

    pub(super) fn mention_someone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.editor.selection().range().start;
        let before = self.editor.text()[..at].chars().next_back();
        self.apply(window, cx, false, |t| {
            if before.is_some_and(|c| !c.is_whitespace()) {
                t.editor.insert_text(" ");
            }
            t.editor.insert_text("@");
        });
    }

    // ── geometry (window coordinates, from the last frame) ──────────────

    /// The caret (or `doc`) as a one-line-high box.
    pub(crate) fn caret_bounds(&self, doc: usize) -> Option<Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let p = laid.point_for(doc)?;
        Some(Bounds::new(
            laid.origin + p - point(laid.scroll_x, laid.scroll_y),
            size(px(1.0), laid.line_height),
        ))
    }

    /// Where the text starts inside the editor box (border plus padding).
    fn text_inset(&self) -> Point<Pixels> {
        let left = if self.editor.config().rich {
            GUTTER
        } else {
            space::S3
        };
        point(px(1.0 + left), px(1.0 + space::S2))
    }

    /// The caret (or `doc`) relative to the editor box, so popups follow
    /// the text when the page scrolls (no frame of lag).
    fn local_caret(&self, doc: usize) -> Option<Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let p = laid.point_for(doc)?;
        Some(Bounds::new(
            self.text_inset() + p - point(laid.scroll_x, laid.scroll_y),
            size(px(1.0), laid.line_height),
        ))
    }

    /// The selection's first row, relative to the editor box.
    fn local_selection(&self) -> Option<Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let b = self.selection_bounds()?;
        Some(Bounds::new(
            b.origin - laid.origin + self.text_inset(),
            b.size,
        ))
    }

    /// The first row of the selection.
    fn selection_bounds(&self) -> Option<Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let rects = laid.selection_rects(self.editor.selection().range());
        let first = rects.first()?;
        let row: Vec<_> = rects.iter().filter(|r| r.top() == first.top()).collect();
        let right = row
            .iter()
            .map(|r| r.right())
            .fold(first.right(), Pixels::max);
        Some(Bounds::new(
            laid.origin + first.origin - point(laid.scroll_x, laid.scroll_y),
            size(right - first.left(), first.size.height),
        ))
    }

    /// The line under window y `y`, and the drop position (the line the
    /// dragged blocks would land before).
    pub(super) fn line_at_y(&self, y: Pixels) -> Option<(usize, usize)> {
        let laid = self.layout.as_ref()?;
        let local = y - laid.origin.y + laid.scroll_y;
        let lh = laid.line_height;
        let line = laid.lines.iter().rposition(|l| l.top <= local).unwrap_or(0);
        let drop = laid
            .lines
            .iter()
            .position(|l| local < l.top + l.height(lh) / 2.0)
            .unwrap_or(laid.lines.len());
        Some((line, drop))
    }

    // ── menus that take focus ───────────────────────────────────────────

    fn open_menu_at(
        &mut self,
        label: &'static str,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup = None;
        let menu = cx.new(|cx| ContextMenu::new(label, items, at, window, cx));
        let pick = cx.subscribe_in(&menu, window, |this, _, event: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = event;
            let id = id.clone();
            this.close_overlay(window, cx);
            this.run_command(&id, window, cx);
        });
        let dismiss = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_overlay(window, cx);
        });
        self.overlay = Some(Overlay::Menu {
            menu,
            _events: [pick, dismiss],
        });
        cx.notify();
    }

    /// Closes the open menu or dialog; focus returns to the editor.
    pub(super) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The context menu's items for the current selection.
    fn context_items(&self, cx: &App) -> Vec<MenuItem> {
        let e = &self.editor;
        let empty = e.selection().is_empty();
        let mut items = commands::items(&id::EDITING, e, cx);
        for item in &mut items {
            if empty && (item.id == id::CUT || item.id == id::COPY) {
                item.disabled = true;
            }
            item.glyph = None;
        }
        if e.config().rich {
            let sub = |key: &'static str, label: &'static str, ids: &[&str]| {
                MenuItem::new(key, label)
                    .group("blocks")
                    .submenu(commands::items(ids, e, cx))
            };
            items.push(sub("menu.format", "Format", &id::FORMATS));
            items.push(sub("menu.turn-into", "Turn into", &id::TURN_INTO));
            items.push(sub("menu.block", "Block", &id::BLOCKS));
        }
        items
    }

    /// Opens the context menu at `at` (right-click, Ctrl-click, touch and
    /// hold). A press outside the selection moves the caret there first.
    pub(super) fn context_menu_at(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if let Some(pos) = self.index_at(at) {
            let range = self.editor.selection().range();
            if !(range.start <= pos && pos <= range.end) {
                self.apply(window, cx, false, |t| t.editor.move_to(pos, false));
            }
        }
        let items = self.context_items(cx);
        self.open_menu_at("Text actions", items, at, window, cx);
    }

    /// Shift-F10 or the Menu key: the context menu under the caret.
    pub(super) fn context_menu_at_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.editor.selection().head;
        let at = self
            .caret_bounds(head)
            .map_or_else(|| point(px(0.0), px(0.0)), |b| b.bottom_left());
        let items = self.context_items(cx);
        self.open_menu_at("Text actions", items, at, window, cx);
    }

    /// The block handle's menu for line `line`.
    fn block_menu(
        &mut self,
        line: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.select_line_for_block(line, window, cx);
        let e = &self.editor;
        let mut items = vec![
            MenuItem::new("menu.turn-into", "Turn into")
                .group("turn")
                .submenu(commands::items(&id::TURN_INTO, e, cx)),
        ];
        items.extend(commands::items(&id::BLOCKS, e, cx));
        for item in &mut items {
            if item.id == id::DELETE {
                item.danger = true;
            }
        }
        self.open_menu_at("Block", items, at, window, cx);
    }

    /// Puts the caret on line `line` unless the selection already covers it.
    fn select_line_for_block(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let doc = self.editor.document();
        let Some(info) = doc.lines().get(line) else {
            return;
        };
        let start = info.range.start;
        let range = self.editor.selection().range();
        let (first, last) = (doc.line_at(range.start), doc.line_at(range.end));
        if !(first <= line && line <= last) {
            self.apply(window, cx, false, |t| t.editor.move_to(start, false));
        }
    }

    // ── link dialog ─────────────────────────────────────────────────────

    pub(super) fn open_link_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.config().rich {
            return;
        }
        self.popup = None;
        let existing = self.editor.link_at_selection();
        if let Some((range, _)) = &existing
            && self.editor.selection().is_empty()
        {
            let range = range.clone();
            self.apply(window, cx, false, |t| {
                t.editor.select(range.start, range.end)
            });
        }
        let url = existing
            .as_ref()
            .map_or("", |(_, url)| url.as_str())
            .to_owned();
        let has = existing.is_some();
        let dialog = cx.new(|cx| LinkDialog::new(&url, has, window, cx));
        let done = cx.subscribe_in(&dialog, window, |this, _, event: &LinkEvent, window, cx| {
            let url = match event {
                LinkEvent::Apply(url) => Some(url.clone()),
                LinkEvent::Remove => None,
            };
            this.close_overlay(window, cx);
            this.format(window, cx, |e| e.set_link(url.as_deref()));
        });
        let dismiss = cx.subscribe_in(&dialog, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_overlay(window, cx);
        });
        self.overlay = Some(Overlay::Link {
            dialog,
            _events: [done, dismiss],
        });
        cx.notify();
    }

    // ── selection toolbar ───────────────────────────────────────────────

    pub(super) fn toolbar_visible(&self, window: &Window) -> bool {
        self.editor.config().rich
            && !self.editor.selection().is_empty()
            && self.editor.preedit().is_none()
            && self.drag.is_none()
            && self.overlay.is_none()
            && self.popup.is_none()
            && (self.focus.is_focused(window) || self.toolbar.focused(window).is_some())
    }

    pub(super) fn focus_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toolbar_visible(window) {
            self.toolbar.focus(0, window, cx);
            cx.notify();
        }
    }

    // ── drawing ─────────────────────────────────────────────────────────

    /// The `/` or `@` list under the caret.
    pub(super) fn render_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.popup.as_ref()?;
        let caret = self.local_caret(p.trigger.range.start)?;
        let theme = cx.theme().clone();
        let view = cx.entity().downgrade();
        let hover_view = view.clone();
        let empty: SharedString = match p.trigger.kind {
            TriggerKind::Slash => "No matching commands".into(),
            TriggerKind::Mention => "No one matches".into(),
        };
        let list = listbox_popup(
            &p.list,
            empty,
            &theme,
            Rc::new(move |pos, window, cx| {
                if let Some(view) = view.upgrade() {
                    view.update(cx, |t, cx| t.popup_pick(Some(pos), window, cx));
                }
            }),
            Rc::new(move |pos, _, cx| {
                if let Some(view) = hover_view.upgrade() {
                    view.update(cx, |t, cx| {
                        if let Some(p) = t.popup.as_mut()
                            && p.list.active_pos() != pos
                        {
                            p.list.select(pos);
                            cx.notify();
                        }
                    });
                }
            }),
        );
        // While it is open the page and the field stay put; the list
        // scrolls itself.
        let lock = lock_scroll(vec![p.list.scroll_handle().clone()]);
        Some(
            div()
                .child(lock)
                .child(pin(deferred(
                    local()
                        .attach(caret, Anchor::BottomLeft)
                        .offset(point(px(-space::S2), px(space::S1)))
                        .snap_to_window_with_margin(px(space::S2))
                        .child(list),
                )
                .with_priority(overlay::priority(Kind::Menu, self.popup_z))))
                .into_any_element(),
        )
    }

    /// The open menu or dialog.
    pub(super) fn render_overlay(&self) -> Option<AnyElement> {
        match self.overlay.as_ref()? {
            Overlay::Menu { menu, .. } => Some(
                deferred(menu.clone())
                    .with_priority(overlay::priority(Kind::Menu, self.overlay_z))
                    .into_any_element(),
            ),
            Overlay::Link { dialog, .. } => {
                let at = self
                    .local_selection()
                    .or_else(|| self.local_caret(self.editor.selection().head))?;
                Some(pin(deferred(
                    local()
                        .attach(at, Anchor::BottomLeft)
                        .offset(point(px(0.0), px(space::S1)))
                        .snap_to_window_with_margin(px(space::S2))
                        .child(dialog.clone()),
                )
                .with_priority(overlay::priority(Kind::Popover, self.overlay_z))))
            }
        }
    }

    /// B · I · S · code · link over the selection.
    pub(super) fn render_toolbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.toolbar_visible(window) {
            self.toolbar_z = 0;
            return None;
        }
        if self.toolbar_z == 0 {
            self.toolbar_z = overlay::next_z(cx);
        }
        let at = self.local_selection()?;
        self.toolbar.sync(window);
        let theme = cx.theme().clone();
        let items = commands::items(&id::TOOLBAR, &self.editor, cx);
        let buttons: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(i, item)| toolbar_button(&item, &self.toolbar.handle(i), i, &theme, window, cx))
            .collect();
        let bar = focus::roving(
            div()
                .id("selection-toolbar")
                .role(Role::Toolbar)
                .aria_label("Formatting")
                .on_action(cx.listener(|t, _: &Dismiss, window, cx| {
                    window.focus(&t.focus, cx);
                    cx.notify();
                }))
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .flex()
                .gap(px(space::S0_5))
                .p(px(space::S1))
                .rounded(px(radius::LG))
                .border_1()
                .border_color(theme.colors.border_strong)
                .bg(theme.colors.bg_overlay)
                .shadow(theme.shadow(Elevation::Overlay))
                .children(buttons),
            Axis::Horizontal,
            |t: &mut Self| &mut t.toolbar,
            |_, _, _, _| {},
            cx,
        );
        Some(pin(deferred(
            local()
                .attach(at, Anchor::TopLeft)
                .anchor(Anchor::BottomLeft)
                .offset(point(px(0.0), px(-space::S1)))
                .snap_to_window_with_margin(px(space::S2))
                .child(bar),
        )
        .with_priority(overlay::priority(Kind::Popover, self.toolbar_z))))
    }

    /// The handle beside the hovered block, and the drop line while one is
    /// dragged. Mouse only: the keyboard has ⌥⇧↑ ↓ and the context menu.
    pub(super) fn render_handle(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !self.editor.config().rich {
            return out;
        }
        let Some(laid) = self.layout.as_ref() else {
            return out;
        };
        let c = cx.theme().colors;
        let lh = laid.line_height;
        // The handle and drop line are children of the editor box, whose
        // text starts below its border and top padding.
        let top = px(1.0 + space::S2);
        // A tall field scrolls: shift by the scroll, and show nothing for a
        // line scrolled out of view.
        let (scroll, visible) = (laid.scroll_y, laid.visible_height);
        let shown = |y: Pixels, h: Pixels| y + h > scroll && y < scroll + visible;
        if let Some(drag) = self.block_drag.filter(|d| d.moved) {
            let y = laid.lines.get(drag.target).map_or(laid.height, |l| l.top);
            let y = y.min(scroll + visible).max(scroll);
            out.push(
                div()
                    .absolute()
                    .top(top + y - scroll - px(1.0))
                    .left(px(GUTTER))
                    .right(px(space::S3))
                    .h(px(2.0))
                    .rounded(px(1.0))
                    .bg(c.accent_solid)
                    .into_any_element(),
            );
        }
        let line = self.block_drag.map(|d| d.line).or(self.hover_line);
        if let Some(l) = line
            .and_then(|i| laid.lines.get(i).map(|l| (i, l)))
            .filter(|(_, l)| shown(l.top, lh))
        {
            let (i, l) = l;
            out.push(
                div()
                    .id("block-handle")
                    .absolute()
                    .top(top + l.top - scroll)
                    .left(px(space::S1))
                    .w(px(space::S4))
                    .h(lh)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .text_color(c.text_muted)
                    .hover(move |s| s.bg(c.bg_hover))
                    .cursor(gpui::CursorStyle::OpenHand)
                    .type_style(&typography::SMALL)
                    .child("⠿")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |t, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&t.focus, cx);
                            t.block_drag = Some(BlockDrag {
                                line: i,
                                start_y: e.position.y,
                                moved: false,
                                target: i,
                            });
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    /// Mouse released after pressing the handle: a drag moves the blocks, a
    /// click opens the block menu.
    pub(super) fn finish_block_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.block_drag.take() else {
            return false;
        };
        if drag.moved {
            self.select_line_for_block(drag.line, window, cx);
            self.apply(window, cx, false, |t| {
                t.editor.move_blocks_to(drag.target);
            });
        } else {
            self.block_menu(drag.line, position, window, cx);
        }
        cx.notify();
        true
    }

    /// Mouse moved while pressing the handle.
    pub(super) fn drag_block(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(mut drag) = self.block_drag else {
            return false;
        };
        if (position.y - drag.start_y).abs() > px(4.0) {
            drag.moved = true;
        }
        if let Some((_, target)) = self.line_at_y(position.y) {
            drag.target = target;
        }
        self.block_drag = Some(drag);
        cx.notify();
        true
    }

    /// Whether a click with these modifiers opens the context menu (Ctrl-
    /// click on macOS).
    pub(super) fn is_context_click(event: &MouseDownEvent) -> bool {
        MAC && event.modifiers.control
    }

    /// The `/` or `@` list as screen readers get it: options under the
    /// editor, the highlighted one as its active descendant.
    pub(super) fn popup_a11y(&self) -> Option<ListBox> {
        self.popup.as_ref().map(|p| p.list.clone())
    }
}

/// An overlay placed relative to the editor box (see [`pin`]).
fn local() -> gpui::Anchored {
    anchored().position_mode(gpui::AnchoredPositionMode::Local)
}

/// Pins `overlay` to the top-left of the editor box, so local positions are
/// measured from there in the same frame the page scrolls.
fn pin(overlay: impl IntoElement) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .child(overlay)
        .into_any_element()
}

/// Adds the list (if open) to the editor's accessibility node.
pub(super) fn a11y_popup(
    builder: &mut gpui::A11ySubtreeBuilder,
    list: Option<&ListBox>,
    rich: bool,
) {
    match list {
        Some(list) => listbox_a11y(builder, list),
        None if rich => {
            let field = builder.parent_node();
            field.set_has_popup(accesskit::HasPopup::Listbox);
            field.set_expanded(false);
        }
        None => {}
    }
}

fn toolbar_button(
    item: &MenuItem,
    handle: &gpui::FocusHandle,
    i: usize,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<TextEditor>,
) -> AnyElement {
    let c = theme.colors;
    let on = item.checked == Some(true);
    let id = item.id.clone();
    let glyph = item.glyph.clone().unwrap_or_default();
    let fill = if on { c.bg_selected } else { c.bg_overlay };
    let mut text = div().child(glyph);
    text = match &*item.id {
        id::BOLD => text.font_weight(gpui::FontWeight::BOLD),
        id::ITALIC => text.italic(),
        id::STRIKE => text.line_through(),
        id::CODE => text.font_family(typography::MONO),
        _ => text,
    };
    let base = div()
        .id(("toolbar-button", i))
        .role(Role::Button)
        .aria_label(item.label.clone())
        .when_some(item.keys.clone(), |d, k| d.aria_keyshortcuts(k))
        .when(item.checked.is_some(), |d| {
            d.aria_toggled(if on {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            })
        })
        .w(px(28.0))
        .h(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius::MD))
        .bg(fill)
        .text_color(if on { c.accent_text } else { c.text_primary })
        .child(text);
    let feel = if on {
        crate::press::Feel::on(fill, theme)
    } else {
        crate::press::Feel::layer(theme)
    };
    crate::press::Press {
        on_hover: None,
        focus: Some(handle.clone()),
        disabled: false,
        on_click: Some(std::rc::Rc::new(cx.listener(
            move |t, e: &ClickEvent, window, cx| {
                let mouse = matches!(e, ClickEvent::Mouse(_));
                if mouse {
                    window.focus(&t.focus, cx);
                }
                t.run_command(&id, window, cx);
            },
        ))),
    }
    .wire(base, feel, theme, window, cx)
    .into_any_element()
}

//! The thread root's actions (docs/04 §9.6, §9.9, §11.2; v1's thread panel): drawn over the
//! replies as its channel's row, it acts as any message in a list. It is a Tab stop; hovered,
//! held by its toolbar or focused, its plate shows and its hover toolbar with it (no Reply in
//! thread: threads don't nest). Right-click, Enter, Shift+F10 or the Menu key open its actions,
//! and R, E, +, →, P and Delete do what they do in the list, for its own channel (where you
//! may post there, pin there, manage messages there). Reply goes to the thread's composer (a
//! reply in the thread answers the root); Edit goes there too, as in v1's thread pane (the app
//! has it edit the root in the root's channel); Esc goes back to the thread's composer where you
//! may post.
//!
//! Leading the replies in their list (G15), it is the first message the arrows reach, as v1's
//! root row was: ↓ (Page Down, End) from it goes into the list, at the divider under it (or the
//! newest); ↑ from the list's first row comes back to it (`keys`); ↑, Page Up and Home on it
//! stay.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, point,
};
use kizuna_client_view::channel::{AddReaction, ChannelArgs, ChannelRow, MessageRow, RowKey};
use kizuna_session::MessageId;
use kizuna_ui_kit::focus::rings_shown;
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::virtual_list::{RowShown, lone_plate};
use kizuna_ui_kit::{
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
};

use crate::keys::Focused;
use crate::screen::ChannelScreen;

/// The selector tests find the root's plate by.
pub const THREAD_ROOT: &str = "thread-root";

/// The root's own place over the replies.
pub(crate) struct RootPlace {
    /// A Tab stop: the keyboard's message while it has focus.
    pub focus: FocusHandle,
    /// The pointer is on its plate.
    hovered: bool,
    /// The pointer is on its toolbar (over the plate's edge, blocking the plate).
    held: bool,
    /// Where it drew last (its menu opens by it).
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl RootPlace {
    pub fn new(cx: &mut Context<ChannelScreen>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            hovered: false,
            held: false,
            bounds: Rc::default(),
        }
    }

    /// How the root stands this frame, and whether its ring shows. Its plate is lit and its
    /// toolbar shows at the keyboard's place only while the keyboard moves, as in the list; the
    /// ring follows the one rule (`focus::rings_shown`: keyboard focus, or always when asked).
    pub fn shown(&self, window: &Window, cx: &App) -> (RowShown, bool) {
        let focused = self.focus.is_focused(window);
        let shown = RowShown {
            hovered: self.hovered || self.held,
            current: focused,
            keyboard: focused && window.last_input_was_keyboard(),
        };
        (shown, focused && rings_shown(window, cx))
    }

    /// The root's plate around its drawn row `element`, named `label`.
    pub fn plate(
        &self,
        label: SharedString,
        shown: RowShown,
        ringed: bool,
        element: AnyElement,
        cx: &mut Context<ChannelScreen>,
    ) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let bounds = Rc::clone(&self.bounds);
        lone_plate(THREAD_ROOT, label, shown, ringed, &theme)
            .debug_selector(|| THREAD_ROOT.into())
            .track_focus(&self.focus)
            .py(theme.space.s3)
            .on_hover(cx.listener(|s, over: &bool, _, cx| s.root_hovered(*over, cx)))
            // The first message the arrows reach: down goes into the replies; up stays.
            .on_action(cx.listener(|s, _: &SelectNext, w, cx| s.root_down(false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectPageDown, w, cx| s.root_down(false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectLast, w, cx| s.root_down(true, w, cx)))
            .on_action(|_: &SelectPrev, _, _| {})
            .on_action(|_: &SelectPageUp, _, _| {})
            .on_action(|_: &SelectFirst, _, _| {})
            .child(
                canvas(move |b, _, _| bounds.set(Some(b)), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(element)
            .into_any_element()
    }
}

impl ChannelScreen {
    /// The root's row, if this is a thread's replies and it shows.
    pub(crate) fn root_row(&self) -> Option<Arc<MessageRow>> {
        match self.replies.as_ref()?.root.model().root.as_ref()? {
            ChannelRow::Message(m) => Some(Arc::clone(m)),
            _ => None,
        }
    }

    /// The root's row if it is `message`'s.
    pub(crate) fn root_of(&self, message: MessageId) -> Option<Arc<MessageRow>> {
        self.root_row().filter(|m| m.id == Some(message))
    }

    /// The model's args for the root's own channel (what you may do there).
    pub(crate) fn root_args(&self) -> Option<ChannelArgs> {
        let open = self.replies.as_ref()?.open;
        Some(ChannelArgs {
            channel: open.channel,
            ..self.args.clone()
        })
    }

    /// The root has focus itself (not a control inside it).
    pub fn root_focused(&self, window: &Window) -> bool {
        self.replies
            .as_ref()
            .is_some_and(|r| r.place.focus.is_focused(window))
    }

    /// Focus is inside the root (its reactions bar), not on it.
    pub(crate) fn in_root(&self, window: &Window, cx: &gpui::App) -> bool {
        self.replies.as_ref().is_some_and(|r| {
            r.place.focus.contains_focused(window, cx) && !r.place.focus.is_focused(window)
        })
    }

    /// Focus on the thread's root (Esc from a control inside it; tests).
    pub fn focus_root(&self, window: &mut Window, cx: &mut gpui::App) {
        if let Some(r) = &self.replies {
            window.focus(&r.place.focus, cx);
        }
    }

    /// The root as the keyboard's message: its menu opens where a list row's does.
    pub(crate) fn root_target(&self, cx: &gpui::App) -> Option<Focused> {
        let row = self.root_row()?;
        let bounds = self.replies.as_ref()?.place.bounds.get();
        let theme = cx.theme();
        let at = bounds.map_or_else(gpui::Point::default, |b| {
            point(
                b.right() - theme.layout.menu_min_width,
                b.top() + theme.space.s2,
            )
        });
        let reactions = row
            .reactions
            .as_ref()
            .filter(|bar| !bar.chips.is_empty() || bar.add != AddReaction::NotAllowed)
            .map(|_| row.key);
        Some(Focused {
            message: row.id.filter(|_| row.actions),
            local: None,
            failed: None,
            reactions,
            at,
            bounds,
        })
    }

    /// ↓ (or End: `newest`) on the root: into the replies' list, at the divider under the root
    /// (or the newest), as v1's next row was.
    fn root_down(&mut self, newest: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.head_position();
        self.list.update(cx, |list, cx| {
            let last = (list.first_loaded() + list.loaded()).checked_sub(1);
            if let Some(position) = if newest { last } else { head.or(last) } {
                list.select(position, cx);
            }
        });
        let focus = self.list.focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// ↑ on the replies' first row (the divider under the root): back to the root; false if the
    /// list isn't there (it moves as before).
    pub(crate) fn up_to_root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.root_row().is_none() || !self.list_focused(window, cx) {
            return false;
        }
        let Some(head) = self.head_position() else {
            return false;
        };
        if self.list.read(cx).active() != Some(head) {
            return false;
        }
        // The root shows above the divider it leads.
        self.list.update(cx, |list, cx| list.select(head, cx));
        self.focus_root(window, cx);
        true
    }

    /// Where the replies' head (their start, the root leading it) is in the list, once their
    /// start is loaded.
    pub fn head_position(&self) -> Option<usize> {
        self.replies.as_ref()?.open.root?;
        let view = self.view.borrow();
        match view.model().rows.get(0)? {
            ChannelRow::Top(top) if top.edge == kizuna_client_view::channel::Edge::Start => {
                Some(self.frame.before.get())
            }
            _ => None,
        }
    }

    /// The pointer came onto the root's plate or left it.
    fn root_hovered(&mut self, over: bool, cx: &mut Context<Self>) {
        if let Some(r) = self.replies.as_mut()
            && r.place.hovered != over
        {
            r.place.hovered = over;
            cx.notify();
        }
    }

    /// The pointer came onto the root's toolbar (row `key`) or left it: true if `key` is the
    /// root's.
    pub(crate) fn hold_root(&mut self, key: RowKey, over: bool, cx: &mut Context<Self>) -> bool {
        if self.root_row().is_none_or(|m| m.key != key) {
            return false;
        }
        if let Some(r) = self.replies.as_mut()
            && r.place.held != over
        {
            r.place.held = over;
            cx.notify();
        }
        true
    }

    /// After a refresh: the root gone or left without actions (deleted, now a tombstone) lets
    /// go of its toolbar's hold (the toolbar went from under the pointer, and nothing would say
    /// so), as a list row does.
    pub(crate) fn check_root_hold(&mut self, cx: &mut Context<Self>) {
        let keeps = self.root_row().is_some_and(|m| m.actions && m.id.is_some());
        if !keeps
            && let Some(r) = self.replies.as_mut()
            && r.place.held
        {
            r.place.held = false;
            cx.notify();
        }
    }
}

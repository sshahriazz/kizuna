//! The editor's menus, its selection toolbar and its block handle (docs/04 §9.3 *Rich-text
//! editor*; K8b, ported from v1's `text_editor/menus.rs`). The link dialog is
//! [`super::link`].
//!
//! - `popup`: the `/` command list and the `@` mention picker. They follow the caret while
//!   focus stays in the editor; `suggest` filters them as you type and `list` draws them.
//! - `context`: the context menu (the right button, Ctrl-click on macOS, Shift-F10 or the Menu
//!   key) and the block menu, as K15 [`Menu`]s built from the command registry. A command that
//!   can't run is a disabled item that says why.
//! - `toolbar`: the selection toolbar over a selection (Alt-F10 reaches it).
//! - `handle`: the block handle in the rich, editable editor's gutter, and dragging blocks by
//!   it; `reorder`: what the drag draws (§7.3 rows 64, 66, 67).
//!
//! **Drawn beside the field, not in it.** Each of them is drawn deferred, as a child of a
//! frame around the field ([`TextEditor::with_overlays`]) rather than of the field itself:
//! GPUI keeps a deferred element's parent on its key dispatch path, so a menu drawn inside the
//! field would pass the keys it doesn't use (Backspace, ⌘B) on to the editor behind it. The
//! frame adds no node for screen readers and changes no layout: it takes the field's own sizing
//! (the full width; a single-line field's height; stretched by a flex row like the field would
//! be, the field fills it), so the field lands where it would without it.
//!
//! **Pinned to the frame.** The selection toolbar and the block handle are placed relative to
//! the frame (GPUI's local anchoring), so they move with the text in the same frame as the page
//! scrolls. The menus, the lists and the link dialog are placed in window coordinates, as every
//! overlay is (`overlay::attach`): while one is open the page behind it holds still.

mod context;
mod emoji;
mod handle;
mod list;
mod mentions;
mod popup;
mod preview;
mod reorder;
mod suggest;
mod toolbar;

use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Stateful, Styled as _, Window,
    deferred, div, point, prelude::FluentBuilder as _, size,
};

pub(crate) use list::Suggestions;
pub use mentions::{MentionOption, MentionSource};
pub(super) use popup::listed_children;
pub(super) use preview::SamplePeople;
pub(crate) use toolbar::SelectionToolbar;

use super::link::LinkForm;
use super::{EditLink, FocusToolbar, TextEditor};
use crate::ActiveTheme as _;
use crate::menu::Menu;
use crate::overlay::{Kind, Popover, Slot, TriggerBounds, priority};
use crate::shortcuts::actions::{Dismiss, OpenContextMenu};

/// What the editor's menus, lists, toolbar and handle hold between frames.
pub(super) struct Menus {
    /// The open `/`, `@` or `:` list.
    pub popup: Option<popup::Popup>,
    /// The list's view: drawn while it is open, and while it fades out after.
    pub list: Option<Entity<Suggestions>>,
    pub list_z: usize,
    /// Esc closed the list of the trigger starting here: it stays closed until the caret leaves
    /// that trigger.
    pub dismissed: Option<usize>,
    /// Who the `@` picker offers. Without a source `@` is just a character.
    pub people: Option<Rc<dyn MentionSource>>,
    /// `:` opens the emoji list, and a closed shortcode becomes its emoji.
    pub emoji: bool,
    /// The context menu or the block menu.
    pub menu: Slot<Menu>,
    /// The link dialog.
    pub link: Slot<Popover>,
    pub link_form: Option<LinkForm>,
    /// The selection toolbar: drawn while it is wanted, and while it fades out after.
    pub toolbar: Option<Entity<SelectionToolbar>>,
    pub toolbar_z: usize,
    /// A block handle being pressed or dragged, and what the drag draws (its placeholder).
    pub drag: Option<reorder::BlockDrag>,
    pub reorder: Option<reorder::Reorder>,
    /// The blocks just dropped, their tint settling (row 66).
    pub dropped: Option<reorder::Dropped>,
    /// The line whose handle shows (under the pointer).
    pub hover_line: Option<usize>,
    /// Where the frame around the field was drawn last frame (window coordinates).
    pub frame: TriggerBounds,
}

impl Menus {
    /// Nothing open; a menu or the link dialog whose trigger is gone gives focus back to
    /// `focus` (the editor's).
    pub fn new(focus: &FocusHandle) -> Self {
        Self {
            popup: None,
            list: None,
            list_z: 0,
            dismissed: None,
            people: None,
            emoji: false,
            menu: Slot::new(focus),
            link: Slot::new(focus),
            link_form: None,
            toolbar: None,
            toolbar_z: 0,
            drag: None,
            reorder: None,
            dropped: None,
            hover_line: None,
            frame: TriggerBounds::new(),
        }
    }
}

impl TextEditor {
    /// The field inside its frame, with whatever of the menus, lists, toolbar, handle and link
    /// dialog is showing.
    pub(super) fn with_overlays(
        &mut self,
        field: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let toolbar = self.toolbar_element(window, cx);
        let list = self.list_element(window, cx);
        let handle = self.handle_elements(cx);
        let single = !self.editor.config().multiline;
        let control = cx.theme().size.control;
        div()
            .debug_selector(|| "text-editor-frame".to_owned())
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .when(single, |d| d.h(control))
            .child(field)
            .child(self.menus.frame.track())
            .children(handle)
            .children(toolbar.map(pin))
            .children(list)
            .children(self.menus.menu.render())
            .children(self.menus.link.render())
    }

    /// The keys and buttons that open the menus, the link dialog and the toolbar, and Esc for
    /// an open list (every enabled field: a read-only one has its context menu too).
    pub(super) fn menu_keys(el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|t, _: &OpenContextMenu, w, cx| {
            t.context_menu_at_caret(w, cx);
        }))
        .on_action(cx.listener(|t, _: &EditLink, w, cx| t.open_link_dialog(w, cx)))
        .on_action(cx.listener(|t, _: &FocusToolbar, w, cx| t.focus_toolbar(w, cx)))
        .on_action(cx.listener(|t, _: &Dismiss, _, cx| {
            // Esc puts dragged blocks back, or closes an open list; otherwise it is the views
            // around the field's.
            if !t.cancel_block_drag(cx) && !t.popup_dismiss(cx) {
                cx.propagate();
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|t, event: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                t.context_menu_at(event.position, w, cx);
            }),
        )
    }

    /// Whether a menu (context or block) is open.
    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menus.menu.is_open()
    }

    /// The line whose block handle shows, if any (tests).
    #[must_use]
    pub fn handle_line(&self) -> Option<usize> {
        self.menus.hover_line
    }

    /// `bounds` (window coordinates, as last drawn) relative to the frame around the field.
    fn in_frame(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds::new(bounds.origin - self.menus.frame.get().origin, bounds.size)
    }

    /// The selection's first row in window coordinates, as last drawn.
    pub(super) fn selection_bounds(&self) -> Option<Bounds<Pixels>> {
        let laid = self.layout.as_ref()?;
        let rects = laid.selection_rects(self.editor.selection().range());
        let first = rects.first()?;
        let right = rects
            .iter()
            .filter(|r| r.top() == first.top())
            .map(|r| r.right())
            .fold(first.right(), Pixels::max);
        Some(Bounds::new(
            laid.origin + first.origin - point(laid.scroll_x, laid.scroll_y),
            size(right - first.left(), first.size.height),
        ))
    }
}

/// `overlay` drawn from the frame's top-left corner, so local anchoring measures from there.
fn pin(overlay: AnyElement) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .child(overlay)
        .into_any_element()
}

/// `view` drawn over the window at its place in the overlay stack.
fn stacked(view: impl IntoElement, kind: Kind, z: usize) -> AnyElement {
    deferred(view)
        .with_priority(priority(kind, z))
        .into_any_element()
}

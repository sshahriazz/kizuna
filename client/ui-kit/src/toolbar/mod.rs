//! Toolbars (docs/04 §9.1 "Hover toolbar (on a message) and floating toolbar") and the action
//! bar at the foot of a pane, page or sheet ([`action_bar`]).
//!
//! A toolbar is a small raised surface of icon buttons: `bg-raised`, a `border-strong` edge at
//! `line-strong`, `radius-lg`, `shadow-2` (level 2), padded `space-0-5`; its tools are icon
//! buttons at `size-tool`, `space-0-5` apart, their icons `size-icon-md` in `text-muted`.
//! Screen readers hear a toolbar named after what it acts on.
//!
//! - **Floating toolbar** (the default): one Tab stop; ← → move between its tools, Home and
//!   End jump to the ends (roving focus, §11.2), and Enter or Space presses. A disabled tool
//!   stays reachable by the arrows, so it can be read, and does nothing.
//! - **Hover toolbar** ([`Toolbar::hover`]), over a message: its tools are not Tab stops. The
//!   keyboard uses the message's own shortcuts (+ react, R reply, T thread, E edit, Enter for
//!   the actions menu), which each tool names ([`IconButton::shortcut`]). It appears at once
//!   when its row is hovered or is the keyboard's place, and goes at once (§7.3 row 39): the
//!   row decides when it is drawn, and places it over the plate's top edge.

mod action_bar;
mod preview;

use std::sync::Arc;

use gpui::{
    App, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

pub use action_bar::{ActionBar, action_bar};

use crate::ActiveTheme as _;
use crate::button::{IconButton, IconButtonSize};
use crate::focus::{ROVING_ROW, RovingList, Step};
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};
use crate::theme::Elevation;

/// A toolbar of icon buttons. Build it with [`toolbar`]; add tools with [`Toolbar::tool`].
#[derive(IntoElement)]
pub struct Toolbar {
    id: ElementId,
    label: SharedString,
    hover: bool,
    tools: Vec<IconButton>,
}

/// A floating toolbar named `label` for screen readers ("Format", "Message actions"), with
/// element `id`.
#[must_use]
pub fn toolbar(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Toolbar {
    Toolbar {
        id: id.into(),
        label: label.into(),
        hover: false,
        tools: Vec::new(),
    }
}

impl Toolbar {
    /// A message's hover toolbar: its tools are not Tab stops (the message's shortcuts reach
    /// them).
    #[must_use]
    pub const fn hover(mut self, hover: bool) -> Self {
        self.hover = hover;
        self
    }

    /// Adds `tool`, drawn at `size-tool` with its icon `text-muted`. Its own Tab stop is
    /// replaced by the toolbar's.
    #[must_use]
    pub fn tool(mut self, tool: IconButton) -> Self {
        self.tools
            .push(tool.box_size(IconButtonSize::Tool).muted(true));
        self
    }
}

/// A floating toolbar's roving focus, kept beside it by its id.
struct Tools {
    list: RovingList,
}

/// The roving list for tools named `labels`: kept while they stay the same, made afresh (and
/// its place lost) when they change.
fn roving(
    id: &ElementId,
    labels: Vec<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Tools> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("roving"));
    let fresh = labels.clone();
    let state = window.use_keyed_state(key, cx, move |_, cx| Tools {
        list: RovingList::new(fresh, false, cx),
    });
    if state.read(cx).list.labels() != labels.as_slice() {
        state.update(cx, |tools, cx| {
            tools.list = RovingList::new(labels, false, cx)
        });
    }
    state.update(cx, |tools, _| tools.list.sync(window));
    state
}

impl RenderOnce for Toolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let el = div()
            .id(self.id.clone())
            .role(Role::Toolbar)
            .aria_label(self.label)
            .flex()
            .flex_none()
            .items_center()
            .gap(s.s0_5)
            .p(s.s0_5)
            .bg(c.bg_raised)
            .border(theme.line.strong)
            .border_color(c.border_strong)
            .rounded(theme.radius.lg)
            .shadow(theme.elevation(Elevation::Lifted).to_vec());
        if self.hover {
            return el.children(self.tools);
        }
        let labels = self.tools.iter().map(|t| t.label().clone()).collect();
        let state = roving(&self.id, labels, window, cx);
        let handles: Vec<_> = {
            let list = &state.read(cx).list;
            (0..list.len()).map(|i| list.handle(i)).collect()
        };
        let tools = self
            .tools
            .into_iter()
            .zip(handles)
            .map(|(tool, handle)| tool.focusable(&handle).reachable_when_disabled());
        let step = |step: Step, state: &Entity<Tools>| {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                state.update(cx, |tools, cx| {
                    tools.list.go(step, window, cx);
                });
            }
        };
        let (next, prev) = (step(Step::Next, &state), step(Step::Prev, &state));
        let (first, last) = (step(Step::First, &state), step(Step::Last, &state));
        el.key_context(ROVING_ROW)
            .on_action(move |_: &SelectNext, window, cx| next(window, cx))
            .on_action(move |_: &SelectPrev, window, cx| prev(window, cx))
            .on_action(move |_: &SelectFirst, window, cx| first(window, cx))
            .on_action(move |_: &SelectLast, window, cx| last(window, cx))
            .children(tools)
    }
}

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
//!   row decides when it is drawn, and places it with [`over_row`].
//!
//! Every toolbar is drawn over what is under it, so it blocks the pointer from that (nothing
//! under it takes the hover or a click) and lets the wheel through, so the list under a hover
//! toolbar still scrolls.

mod action_bar;
mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

pub use action_bar::{ActionBar, action_bar};

use crate::ActiveTheme as _;
use crate::button::{IconButton, IconButtonSize};
use crate::focus::{Axis, keyed, keyed_keys};
use crate::theme::Elevation;

/// What a toolbar's hover tells ([`Toolbar::on_hover`]).
type OnHover = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A toolbar of icon buttons. Build it with [`toolbar`]; add tools with [`Toolbar::tool`].
#[derive(IntoElement)]
pub struct Toolbar {
    id: ElementId,
    label: SharedString,
    hover: bool,
    tools: Vec<IconButton>,
    hovered: Option<OnHover>,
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
        hovered: None,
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

    /// Told when the pointer comes onto the toolbar (`true`) or leaves it. The toolbar blocks
    /// the pointer from what is under it, its own place included, so this is where its hover
    /// is known (a message's hover toolbar keeps its row hovered meanwhile).
    #[must_use]
    pub fn on_hover(mut self, hovered: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.hovered = Some(Rc::new(hovered));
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

/// A hover toolbar's place over its row (docs/04 §9.1, v1): its top `space-3` above the
/// plate's top edge, its right edge `space-4` in from the plate's. The toolbar blocks the
/// pointer from the row above it (the wheel still scrolls the list); know its hover with
/// [`Toolbar::on_hover`] (this place is under the toolbar, so it never is). Give the row
/// `relative()`.
#[must_use]
pub fn over_row(id: impl Into<ElementId>, bar: Toolbar, cx: &App) -> Stateful<Div> {
    let s = &cx.theme().space;
    div().id(id).absolute().top(-s.s3).right(s.s4).child(bar)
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
            .shadow(theme.elevation(Elevation::Lifted).to_vec())
            .block_mouse_except_scroll()
            .when_some(self.hovered, |el, hovered| {
                el.on_hover(move |over, window, cx| hovered(over, window, cx))
            });
        if self.hover {
            return el.children(self.tools);
        }
        let labels = self.tools.iter().map(|t| t.label().clone()).collect();
        let list = keyed(&self.id, labels, false, window, cx);
        let handles: Vec<_> = {
            let list = list.read(cx);
            (0..list.len()).map(|i| list.handle(i)).collect()
        };
        let tools = self
            .tools
            .into_iter()
            .zip(handles)
            .map(|(tool, handle)| tool.focusable(&handle).reachable_when_disabled());
        keyed_keys(el, Axis::Horizontal, &list).children(tools)
    }
}

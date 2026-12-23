//! The composer's tool row (docs/04 §9.3 "Composer", *Tool row*): padding `space-1` above,
//! `space-1-5` at the sides and below. Icon buttons at `size-control-sm`, `space-0-5` apart:
//! `plus`; a `line-divider` divider in `border-subtle`, `size-icon-md` tall, `space-1` either
//! side; `at`, `smile`, `paperclip`. Then the status text, then send at the end: the send
//! icon button, or edit mode's Small primary "Save" with `check` ([`save_button`]).
//!
//! The buttons are the caller's, each a Tab stop of its own (a row, not a roving toolbar).

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div,
};

use super::ComposerStatus;
use crate::ActiveTheme as _;
use crate::button::{Button, ButtonStyle, IconButton, IconButtonSize, button};
use crate::icon::Icon;
use crate::layout::divider;
use crate::overlay::TriggerBounds;
use crate::traits::{Sizable as _, Size};

/// The tool row. Build it with [`composer_tools`].
#[derive(IntoElement)]
pub struct ComposerTools {
    id: ElementId,
    leading: Vec<AnyElement>,
    tools: Vec<AnyElement>,
    status: Option<ComposerStatus>,
    send: Option<AnyElement>,
}

/// An empty tool row with element `id`.
#[must_use]
pub fn composer_tools(id: impl Into<ElementId>) -> ComposerTools {
    ComposerTools {
        id: id.into(),
        leading: Vec::new(),
        tools: Vec::new(),
        status: None,
        send: None,
    }
}

impl ComposerTools {
    /// A tool before the divider (`plus`), at the composer's tool size.
    #[must_use]
    pub fn leading(mut self, button: IconButton) -> Self {
        self.leading
            .push(button.box_size(IconButtonSize::Small).into_any_element());
        self
    }

    /// [`Self::leading`], its place kept in `bounds`: a menu or a popover opens from it.
    #[must_use]
    pub fn leading_at(mut self, button: IconButton, bounds: &TriggerBounds) -> Self {
        self.leading.push(placed(button, bounds));
        self
    }

    /// A tool after the divider (`at`, `smile`, `paperclip`), at the composer's tool size.
    #[must_use]
    pub fn tool(mut self, button: IconButton) -> Self {
        self.tools
            .push(button.box_size(IconButtonSize::Small).into_any_element());
        self
    }

    /// [`Self::tool`], its place kept in `bounds`: a menu or a popover opens from it.
    #[must_use]
    pub fn tool_at(mut self, button: IconButton, bounds: &TriggerBounds) -> Self {
        self.tools.push(placed(button, bounds));
        self
    }

    /// The status text after the tools.
    #[must_use]
    pub fn status(mut self, status: ComposerStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Send at the end: the send icon button, or [`save_button`].
    #[must_use]
    pub fn send(mut self, send: impl IntoElement) -> Self {
        self.send = Some(send.into_any_element());
        self
    }
}

/// `button` at the composer's tool size, `bounds` following where it is drawn.
fn placed(button: IconButton, bounds: &TriggerBounds) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .child(button.box_size(IconButtonSize::Small))
        .child(bounds.track())
        .into_any_element()
}

/// Edit mode's send: a Small primary button reading `label` ("Save") with `check`, with
/// element `id`. Give it its action and state with the kit's traits.
#[must_use]
pub fn save_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    button(id, label)
        .variant(ButtonStyle::Primary)
        .icon(Icon::Check)
        .size(Size::Small)
}

impl RenderOnce for ComposerTools {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let group = || div().flex().flex_none().items_center().gap(s.s0_5);
        let rule = (!self.leading.is_empty() && !self.tools.is_empty()).then(|| {
            div()
                .flex_none()
                .h(theme.size.icon_md)
                .mx(s.s1)
                .child(divider().vertical())
        });
        div()
            .id(self.id)
            .flex()
            .items_center()
            .min_w_0()
            .pt(s.s1)
            .px(s.s1_5)
            .pb(s.s1_5)
            .child(group().children(self.leading))
            .children(rule)
            .child(group().children(self.tools))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .px(s.s2)
                    .children(self.status),
            )
            .children(self.send)
    }
}

//! The sidebar's head (docs/04 §9.5 "Sidebar header"): a bar as tall as the pane header, with
//! a `line-divider` rule in `border-subtle` under it, padded like it. The workspace's name in
//! `title` at its workspace size (`title-workspace`), truncated (its full text in a tooltip),
//! then `chevron` at `size-icon-md` in `text-muted`. **The whole head is a menu button** for
//! the workspace menu: a heading (for screen readers' heading navigation) holding a button
//! named by the caller ("Kizuna Core: workspace menu"), heard collapsed or expanded. Hover
//! lays `bg-hover` on it, pressed `bg-pressed`; the focus ring is drawn inside.
//!
//! Not drawn yet: where the identity's `workspace-hint` is `shortcut` (Sumi), the quick
//! switcher's key cap after the name; the quick switcher is S15's (F-S12).

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::overlay::{tip, tooltip, truncated};
use crate::press::{Layers, Paint, Popup, Press};
use crate::registry::{self, Component, Scope};
use crate::responsive::WindowClass;
use crate::traits::{Clickable, Disableable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The sidebar's head. Build it with [`workspace_head`].
#[derive(IntoElement)]
pub struct WorkspaceHead {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    level: usize,
    reason: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
}

/// The head showing workspace `name`, with element `id`: a heading at `level` holding the menu
/// button, named `label` ("Kizuna Core: workspace menu").
#[must_use]
pub fn workspace_head(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    level: usize,
) -> WorkspaceHead {
    WorkspaceHead {
        id: id.into(),
        name: name.into(),
        label: label.into(),
        level,
        reason: None,
        focus: None,
        press: Press::default().popup(Popup::Menu),
    }
}

impl WorkspaceHead {
    /// A Tab stop through `focus`.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// The workspace menu is open: heard expanded.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.press = self.press.expanded(expanded);
        self
    }

    /// Why it is disabled (no workspace open yet): a tooltip says its name and why, and screen
    /// readers hear it as its description (§10.3).
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

impl Disableable for WorkspaceHead {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for WorkspaceHead {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

/// Clear at rest, `bg-hover` under the pointer, `bg-pressed` pressed.
fn layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        hover: Paint::CLEAR.fill(c.bg_hover),
        pressed: Paint::CLEAR.fill(c.bg_pressed),
        ..Layers::default()
    }
}

impl RenderOnce for WorkspaceHead {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let class = WindowClass::of(window, cx);
        let button_id = ElementId::NamedChild(Arc::new(self.id.clone()), "button".into());
        let title_id = ElementId::NamedChild(Arc::new(self.id.clone()), "title".into());
        let title = div()
            .id(title_id.clone())
            .min_w_0()
            .truncate()
            .type_style(&theme.text.title_workspace)
            .text_color(c.text_primary)
            .child(self.name.clone());
        let title = truncated(title, &title_id, self.name.clone(), window, cx);
        let chevron = icon(Icon::Chevron)
            .icon_size(IconSize::Md)
            .color(IconColor::Muted);
        // The whole head, less the rule under it: one button, `space-2` between its parts.
        let el = div()
            .id(button_id.clone())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(s.s2)
            .h_full()
            .px(s.s2)
            .rounded(theme.radius.md)
            .child(title)
            .child(div().flex_none().child(chevron));
        let reason = self.reason.filter(|_| self.press.is_disabled());
        let button = match reason {
            None => self
                .press
                .wire(el, &layers(&theme), window, cx)
                .into_any_element(),
            Some(reason) => {
                let el = el.aria_description(reason.clone());
                let el = self.press.wire(el, &layers(&theme), window, cx);
                let says = tip(self.label).reason(reason);
                tooltip(el, &button_id, self.focus.as_ref(), says, window, cx).into_any_element()
            }
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(theme.pane_header(class))
            .pl(s.s2_5)
            .pr(s.s2)
            .py(s.s1)
            .border_b(theme.line.divider)
            .border_color(c.border_subtle)
            .child(
                div()
                    .id(self.id)
                    .role(Role::Heading)
                    .aria_level(self.level)
                    .aria_label(self.name)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(button),
            )
    }
}

impl Component for WorkspaceHead {
    const NAME: &'static str = "Workspace head";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "The sidebar's head: the workspace's name, truncated, \
        whose whole row is the workspace menu's button, under a heading.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .bg(theme.colors.bg_app)
            .child(
                div().w(theme.layout.sidebar).child(
                    workspace_head(
                        "preview-workspace-head",
                        "Kizuna Core",
                        "Kizuna Core: workspace menu",
                        2,
                    )
                    .on_click(|_, _, _| {}),
                ),
            )
            .child(
                div().w(theme.layout.sidebar).child(
                    workspace_head(
                        "preview-workspace-head-long",
                        "The design language working group",
                        "The design language working group: workspace menu",
                        2,
                    )
                    .on_click(|_, _, _| {}),
                ),
            )
            .into_any_element()
    }
}

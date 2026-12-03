//! Pieces every settings page uses: groups with a heading, a line of help,
//! select buttons with their menus, and rows of a list with one action.

use gpui::{
    App, Bounds, Context, Div, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, prelude::*, px,
};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{Theme, TypographyExt, a11y, typography};

/// Widest a settings page's content gets (it reads better narrow).
pub const CONTENT_MAX: f32 = 640.0;

/// A tab stop for a control the view draws itself.
pub fn stop(cx: &mut App) -> FocusHandle {
    cx.focus_handle().tab_stop(true)
}

/// A group of settings under a heading (level 3), with an optional line
/// saying what they are for.
pub fn group(
    id: &'static str,
    title: impl Into<SharedString>,
    about: Option<&'static str>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let title = title.into();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap(px(space::S3))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .child(
                    div()
                        .id(ElementId::Name(format!("{id}-heading").into()))
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(title.clone())
                        .type_style(&typography::BODY_STRONG)
                        .text_color(c.text_primary)
                        .child(title),
                )
                .when_some(about, |d, about| {
                    d.child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_secondary)
                            .child(a11y::text(
                                ElementId::Name(format!("{id}-about").into()),
                                about,
                            )),
                    )
                }),
        )
}

/// The page's groups, one under another.
pub fn body() -> Div {
    div()
        .w_full()
        .max_w(px(CONTENT_MAX))
        .flex()
        .flex_col()
        .gap(px(space::S8))
        .pb(px(space::S8))
}

/// A setting's control with a line of help under it, indented to sit under
/// its label.
pub fn with_hint(
    control: impl IntoElement,
    id: impl Into<ElementId>,
    hint: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .child(control)
        .child(
            div()
                .pl(px(space::S1_5 + 32.0 + space::S2))
                .type_style(&typography::SMALL)
                .text_color(theme.colors.text_muted)
                .child(a11y::text(id, hint)),
        )
}

/// A select: its button and where it was drawn (its menu opens there).
pub struct Picker {
    pub focus: FocusHandle,
    pub at: TriggerBounds,
}

impl Picker {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: stop(cx),
            at: TriggerBounds::default(),
        }
    }

    /// The select button `label: value ▾`; `on_open` opens its menu.
    #[allow(clippy::too_many_arguments)]
    pub fn render<V: 'static>(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        open: bool,
        theme: &Theme,
        cx: &mut Context<V>,
        on_open: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Div {
        div()
            .relative()
            .flex_none()
            .child(
                select_button(id, label, value, &self.focus, theme)
                    .aria_expanded(open)
                    .on_click(cx.listener(move |v, _, w, cx| on_open(v, w, cx))),
            )
            .child(self.at.track())
    }
}

/// Opens a menu of `items` below `at` in the view's `slot`; `on_pick` gets
/// the picked item's id once the menu has closed.
#[allow(clippy::too_many_arguments)]
pub fn open_menu<V: 'static>(
    view: &mut V,
    slot: fn(&mut V) -> &mut Slot<ContextMenu>,
    label: impl Into<SharedString>,
    items: Vec<MenuItem>,
    at: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Window, &mut Context<V>) + 'static,
) {
    let label = label.into();
    let menu = slot(view).open(
        Kind::Menu,
        slot,
        move |window, cx| ContextMenu::below(label, items, at, window, cx),
        window,
        cx,
    );
    let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
        let MenuEvent::Pick(id) = e;
        slot(v).close(window, cx);
        on_pick(v, id, window, cx);
        cx.notify();
    });
    slot(view).keep(picked);
}

/// A row of a roving list (one tab stop for the list): a title, a line of
/// detail, and whatever is added on the right.
pub fn list_row(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    label: impl Into<SharedString>,
    active: bool,
    theme: &Theme,
) -> Stateful<Div> {
    use kizuna_ui_kit::FocusGlow as _;
    let c = theme.colors;
    div()
        .id(id)
        .track_focus(focus)
        .role(Role::ListItem)
        .aria_label(label)
        .flex()
        .items_center()
        .gap(px(space::S3))
        .px(px(space::S3))
        .py(px(space::S2))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .when(active, |d| d.bg(c.bg_hover))
        .hover(move |s| s.bg(c.bg_hover))
        .focus_glow(theme)
}

/// A row's title over its detail lines.
pub fn two_lines(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    let c = theme.colors;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .type_style(&typography::BODY_STRONG)
                .text_color(c.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .type_style(&typography::SMALL)
                .text_color(c.text_secondary)
                .child(detail.into()),
        )
}

/// A list's frame: a bordered box around its rows.
pub fn list_box(id: &'static str, label: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .p(px(space::S1))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(c.border_subtle)
}

/// A short status line ("Saved") that screen readers hear when it appears.
pub fn status_line(
    id: &'static str,
    text: impl Into<SharedString>,
    color: gpui::Hsla,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Status)
        .aria_label(text.clone())
        .type_style(&typography::SMALL)
        .text_color(color)
        .child(text)
}

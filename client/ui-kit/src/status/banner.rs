//! Banners (docs/04 §9.8 *Banner*): a bar the full width of its pane or window, at least
//! `size-control` tall, padded `space-1` × `space-4`, filled with a status's `-bg` (neutral:
//! `bg-sunken`; accent: `accent-subtle`), with a `line-divider` rule in its `-border` (neutral:
//! `border-subtle`; accent: `accent-border`) under it, and above it when it isn't under the
//! title bar. No `line-tone` bar: the fill and rule carry its tone (§9.8's table; lead,
//! 2026-12-10). Its icon at `size-icon-md` in the tone's `-text`; its message in `small`
//! `text-primary`, `space-2` after the icon, wrapping with the icon on its first line; an
//! optional Small soft action at the end.
//!
//! In a short window (§5.1) the message keeps one line: cut short, its full text is the
//! banner's accessible name (always) and its tooltip (K16's [`truncated`]). A banner is a live
//! region, read out when it appears: politely, assertively for danger.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};

use super::{action, child_id, politeness, surface, tone_colour, tone_icon};
use crate::button::Button;
use crate::icon::{Icon, IconSize, icon};
use crate::overlay::truncated;
use crate::press::{Politeness, live};
use crate::responsive::WindowClass;
use crate::theme::Tone;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A banner. Build it with [`banner`].
#[derive(IntoElement)]
pub struct Banner {
    id: ElementId,
    tone: Tone,
    message: SharedString,
    icon: Option<Icon>,
    action: Option<Button>,
    under_title_bar: bool,
}

/// A banner in `tone` saying `message` (what happened, and what to do if anything: §12), with
/// element `id`.
#[must_use]
pub fn banner(id: impl Into<ElementId>, tone: Tone, message: impl Into<SharedString>) -> Banner {
    Banner {
        id: id.into(),
        tone,
        message: message.into(),
        icon: None,
        action: None,
        under_title_bar: false,
    }
}

impl Banner {
    /// Its icon, where the status's own (`info-circle`, `circle-check`, `alert-triangle`,
    /// `alert-circle`) isn't the one: `wifi-off` for the connection.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Its one action, drawn as a Small soft button at the end (the banner sets its style).
    #[must_use]
    pub fn action(mut self, action: Button) -> Self {
        self.action = Some(action);
        self
    }

    /// It sits right under the title bar, so it draws no rule above itself.
    #[must_use]
    pub const fn under_title_bar(mut self, under: bool) -> Self {
        self.under_title_bar = under;
        self
    }
}

impl RenderOnce for Banner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let one_line = WindowClass::of(window, cx).short;
        let glyph = icon(self.icon.unwrap_or(tone_icon(self.tone)))
            .icon_size(IconSize::Md)
            .color(tone_colour(self.tone));
        bar(
            Bar {
                id: self.id,
                tone: self.tone,
                glyph: glyph.into_any_element(),
                message: self.message,
                action: self.action,
                rule_above: !self.under_title_bar,
                one_line,
                content: 1.0,
                polite: false,
            },
            window,
            cx,
        )
    }
}

/// What a banner bar holds: a [`Banner`]'s, or the connection banner's.
pub(super) struct Bar {
    pub id: ElementId,
    pub tone: Tone,
    pub glyph: AnyElement,
    pub message: SharedString,
    pub action: Option<Button>,
    pub rule_above: bool,
    /// Keep the message on one line, cut short with its full text in a tooltip.
    pub one_line: bool,
    /// The icon's, message's and action's opacity (the connection banner's text fade).
    pub content: f32,
    /// Read out politely (a status) even in danger colours: the connection banner, whose
    /// "Can't connect" is news, not an interruption (§11.3).
    pub polite: bool,
}

/// Draws a banner bar: a live region named by its message.
pub(super) fn bar(parts: Bar, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let theme = Arc::clone(cx.theme());
    let s = &theme.space;
    let small = &theme.text.small;
    let colours = surface(parts.tone, &theme);
    let (background, rule) = (colours.bg, colours.border);
    // The icon sits on the message's first line, however many lines it takes.
    let glyph = div()
        .flex_none()
        .flex()
        .items_center()
        .h(small.line_height)
        .child(parts.glyph);
    let line_id = child_id(&parts.id, "message");
    let message = div().id(line_id.clone()).flex_1().min_w_0();
    let message = if parts.one_line {
        let message = message.truncate().child(parts.message.clone());
        truncated(message, &line_id, parts.message.clone(), window, cx)
    } else {
        message.child(parts.message.clone())
    };
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_start()
        .gap(s.s2)
        .opacity(parts.content)
        .child(glyph)
        .child(message);
    let action = parts.action.map(|a| {
        div()
            .flex_none()
            .opacity(parts.content)
            .child(action::toned(a))
    });
    let (role, politeness) = if parts.polite {
        (Role::Status, Politeness::Polite)
    } else {
        let role = match parts.tone {
            Tone::Danger => Role::Alert,
            _ => Role::Status,
        };
        (role, politeness(parts.tone))
    };
    let el = div()
        .id(parts.id)
        .role(role)
        .aria_label(parts.message)
        .w_full()
        .min_h(theme.size.control)
        .flex()
        .items_center()
        .gap(s.s3)
        .px(s.s4)
        .py(s.s1)
        .bg(background)
        .border_color(rule)
        .border_b(theme.line.divider)
        .when(parts.rule_above, |el| el.border_t(theme.line.divider))
        .type_style(small)
        .text_color(theme.colors.text_primary)
        .child(text)
        .children(action);
    live(el, politeness)
}

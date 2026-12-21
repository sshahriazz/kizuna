//! Drawing a [`ListItem`] (docs/04 §9.4 "List item"): the leading glyph, the label (and its
//! detail), the end slot and the row's actions, laid out once for every kind, with the row's
//! look wired through the press core. A label or detail cut short shows its full text in a
//! tooltip (§3.5, §9.0): over it under the pointer, and the label's while the row has keyboard
//! focus (`overlay::truncated_in`).

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::marks::{count_badge, plain_count, unread_dot};
use super::name::accessible_name;
use super::style::{self, RowState};
use super::{End, Leading, ListItem, RowKind};
use crate::icon::{Icon, IconColor, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{Side, tip, tooltip, truncated, truncated_in};
use crate::press::{GROUP, Held, Look, Looks, Status, follow, picture};
use crate::traits::{Clickable, Disableable, Selectable};
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

impl ListItem {
    /// Where the row stands, beside the pointer.
    fn state(&self) -> RowState {
        RowState {
            selected: self.press.is_selected(),
            current: self.current,
            strong: self.marks.strong(),
            dimmed: self.dimmed || self.marks.muted,
            disabled: self.press.is_disabled(),
        }
    }

    /// What screen readers hear: the caller's composed name, or one composed now (only when the
    /// row has something to add to its label).
    fn spoken(&self) -> SharedString {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let end = match &self.end {
            End::Count(n) => Some(plain_count(*n)),
            End::Time(time) => Some(time.clone()),
            End::None | End::Element(_) => None,
        };
        accessible_name(
            &self.label,
            self.detail.as_deref(),
            self.marks,
            end.as_deref(),
        )
    }
}

/// `look` as a still base style (an on-plate row: no states of its own).
fn still(el: Stateful<Div>, look: &Look) -> Stateful<Div> {
    el.when_some(look.fill, |d, fill| d.bg(fill))
        .when_some(look.edge, |d, edge| d.border_color(edge))
        .when_some(look.content, |d, content| d.text_color(content))
}

/// Only a look at rest, nothing for the pointer: a picture's, or an on-plate row's.
const fn resting(rest: Look) -> Looks {
    Looks {
        rest,
        hover: None,
        pressed: None,
        focus: None,
    }
}

impl RenderOnce for ListItem {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let kind = self.kind;
        let state = self.state();
        let layers = style::layers(kind, state, &theme);
        let pad = kind.pad_x(&theme);
        let ring = theme.line.row_ring;
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .gap(theme.space.row_icon)
            .rounded(kind.radius(&theme))
            .type_style(&theme.text.label)
            .when_some(kind.height(&theme), |d, h| d.min_h(h))
            .when(kind == RowKind::Tall, |d| d.py(theme.space.s2))
            // Every nav row carries the ring's width, clear unless selected, so selecting a
            // row never moves its content (§10.1).
            .map(|d| {
                if style::ringed(kind, &theme) {
                    d.border(ring).px(pad - ring)
                } else {
                    d.px(pad)
                }
            });

        let (el, looks) = if let Some(held) = self.held {
            let (el, look) = picture(el, &self.label, &layers, held, state.disabled, &theme);
            (el, resting(look))
        } else if self.plated {
            let status = if state.disabled {
                Status::Disabled
            } else {
                Status::Ready
            };
            let rest = layers.resolve(status, &theme).rest;
            (still(el, &rest), resting(rest))
        } else {
            // The active descendant is for a row whose container keeps focus; GPUI refuses it
            // on the focused node itself (a current row that has its own roving focus).
            let focused = self.focus.as_ref().is_some_and(|f| f.is_focused(window));
            let el = el
                .role(self.role.role())
                .aria_label(self.spoken())
                .when_some(self.level, |d, level| d.aria_level(level))
                .when_some(self.expanded, |d, open| d.aria_expanded(open))
                .when(self.current && !focused, |d| d.aria_active_descendant());
            let looks = layers.resolve(self.press.status(window, cx), &theme);
            (el, looks)
        };

        let inherited = style::ink(kind, state).0.of(&theme);
        let icon_only = self.icon_only && self.leading.is_some();
        let leading = self.leading_element(&looks, inherited, &theme, cx);
        let el = if icon_only {
            let id = self.id.clone();
            let icon = div()
                .flex_none()
                .debug_selector(move || format!("{id}-icon"))
                .children(leading);
            el.justify_center().relative().child(icon)
        } else {
            let label = self.text(state, &looks, inherited, &theme, window, cx);
            let end = self.end_slot(&looks, inherited, &theme);
            let actions = self.actions_slot(window, cx);
            el.children(leading)
                .child(label)
                .children(end)
                .children(actions)
        };
        if self.held.is_some() || self.plated {
            return el.into_any_element();
        }
        let el = self
            .press
            .focusable_when_disabled(self.role.in_composite())
            .wire(el, &layers, window, cx);
        if !icon_only {
            return el.into_any_element();
        }
        let says = tip(self.label.clone()).side(Side::AfterCentred);
        tooltip(el, &self.id, self.focus.as_ref(), says, window, cx).into_any_element()
    }
}

impl ListItem {
    /// The leading glyph, moment, view or element.
    fn leading_element(
        &mut self,
        looks: &Looks,
        inherited: Hsla,
        theme: &Theme,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let size = IconSize::Md.of(theme);
        Some(match self.leading.take()? {
            Leading::Icon(icon) => {
                let svg = glyph(icon, false, size, inherited, Pose::REST, theme);
                follow(svg, looks, inherited).into_any_element()
            }
            Leading::Moment(moment) => {
                let (rest, hover) = moment_colours(self.kind, self.state(), self.held);
                moment.update(cx, |m, cx| {
                    m.set_color(rest, cx);
                    m.set_hover(hover, cx);
                });
                moment.into_any_element()
            }
            Leading::View(view) => view.into_any_element(),
            Leading::Element(element) => element,
        })
    }

    /// The label (at its state's weight, truncated), the lock after a private forum's name and
    /// the detail: on the same line for most kinds, under the label for a tall row. Each shows
    /// its full text in a tooltip while it is cut short (not in a picture).
    fn text(
        &mut self,
        state: RowState,
        looks: &Looks,
        inherited: Hsla,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let kind = self.kind;
        let live = self.held.is_none();
        let label_id = self.part_id("label");
        let label = div()
            .id(label_id.clone())
            .min_w_0()
            .truncate()
            .type_style(style::label_style(kind, state, theme))
            .child(self.label.clone());
        let label = match (&self.focus, live) {
            (Some(focus), true) => {
                truncated_in(label, &label_id, self.label.clone(), focus, window, cx)
            }
            (None, true) => truncated(label, &label_id, self.label.clone(), window, cx),
            (_, false) => label,
        };
        let lock = self.lock_after.then(|| {
            let svg = glyph(
                Icon::Lock,
                false,
                IconSize::Xs.of(theme),
                inherited,
                Pose::REST,
                theme,
            );
            follow(svg, looks, inherited)
        });
        let detail_colour = if state.disabled {
            theme.colors.text_disabled
        } else {
            theme.colors.text_muted
        };
        let detail = self.detail.take().map(|detail| {
            let id = self.part_id("detail");
            let line = div()
                .id(id.clone())
                .min_w_0()
                .truncate()
                .type_style(&theme.text.small)
                .text_color(detail_colour)
                .child(detail.clone());
            if live {
                truncated(line, &id, detail, window, cx)
            } else {
                line
            }
        });
        let first = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(theme.space.s1)
            .child(label)
            .children(lock);
        // A tall row's excerpt: two lines at most, its matched words marked.
        let excerpt = self.excerpt.take().map(|(text, marks)| {
            div()
                .min_w_0()
                .type_style(&theme.text.small)
                .line_clamp(2)
                .text_ellipsis()
                .child(crate::text::marked(text, &marks, theme))
        });
        if kind == RowKind::Tall {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(first)
                .children(detail)
                .children(excerpt)
        } else {
            first
                .flex_1()
                .when_some(detail, |d, detail| d.gap(theme.space.s2).child(detail))
        }
    }

    /// The element id of one of its texts (`"label"`, `"detail"`), under the row's: its
    /// tooltip's state is kept by it.
    fn part_id(&self, part: &'static str) -> ElementId {
        ElementId::NamedChild(Arc::new(self.id.clone()), SharedString::new_static(part))
    }

    /// The end slot, right-aligned: `bell-off` when muted, the end's count, time or element,
    /// the unread dot (rows other than nav, with no mentions) and the mention badge.
    fn end_slot(&mut self, looks: &Looks, inherited: Hsla, theme: &Theme) -> Option<Div> {
        let marks = self.marks;
        let muted = marks.muted.then(|| {
            let svg = glyph(
                Icon::BellOff,
                false,
                IconSize::Sm.of(theme),
                inherited,
                Pose::REST,
                theme,
            );
            follow(svg, looks, inherited)
        });
        let caption = |style: &TypeStyle| {
            div()
                .flex_none()
                .type_style(style)
                .text_color(theme.colors.text_muted)
        };
        let end: Option<AnyElement> = match std::mem::replace(&mut self.end, End::None) {
            End::None => None,
            End::Count(n) => Some(
                caption(&theme.text.caption_count)
                    .child(plain_count(n))
                    .into_any_element(),
            ),
            End::Time(time) => Some(caption(&theme.text.caption).child(time).into_any_element()),
            End::Element(element) => Some(element),
        };
        let dot =
            (self.kind != RowKind::Nav && marks.unread && marks.mentions == 0).then(unread_dot);
        let badge = (marks.mentions > 0 || self.badge.is_some()).then(|| {
            let badge = count_badge(marks.mentions);
            match &self.badge {
                Some(motion) => badge.motion(motion),
                None => badge,
            }
        });
        if muted.is_none() && end.is_none() && dot.is_none() && badge.is_none() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(theme.space.s1_5)
                .children(muted)
                .children(end)
                .children(dot)
                .children(badge),
        )
    }

    /// The row's actions: shown while the row is hovered or has focus, never in a picture or
    /// on a disabled row. A press on them never reaches the row.
    fn actions_slot(&mut self, window: &Window, cx: &App) -> Option<Div> {
        if self.actions.is_empty() || self.held.is_some() || self.press.is_disabled() {
            return None;
        }
        let focused = self
            .focus
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx));
        let theme = cx.theme();
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(theme.space.s0_5)
                .when(!focused, |d| {
                    d.invisible().group_hover(GROUP, |s| s.visible())
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(std::mem::take(&mut self.actions)),
        )
    }
}

/// The colours a leading moment takes: the row's ink, or a held picture's state colour.
fn moment_colours(
    kind: RowKind,
    state: RowState,
    held: Option<Held>,
) -> (IconColor, Option<IconColor>) {
    let (rest, hover) = style::ink(kind, state);
    match held {
        Some(Held::Hover | Held::Pressed) => (hover.unwrap_or(rest), None),
        Some(Held::Focus) => (rest, None),
        None => (rest, hover),
    }
}

impl Disableable for ListItem {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for ListItem {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Selectable for ListItem {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

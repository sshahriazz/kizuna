//! Status components (§9, §10): spinner, progress bar, skeleton, banner,
//! empty state, inline error and divider.
//!
//! Loops (the spinner's turn, the indeterminate bar, the skeleton shimmer)
//! run on one app-wide clock ([`motion::loop_phase`]), so everything that is
//! loading moves in step; under reduce motion they stand still and say what
//! they are instead (the spinner keeps its arc, the bar fills faintly, the
//! skeleton has no shimmer).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use gpui::{
    App, Bounds, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    Pixels, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, StyleRefinement,
    Styled, Window, canvas, div, linear_color_stop, linear_gradient, point, px, relative,
};

use crate::icon::{self, Icon};
use crate::motion;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// One turn of the spinner, one sweep of the bar and the shimmer.
const PERIOD: std::time::Duration = motion::LOOP;

// ── spinner ─────────────────────────────────────────────────────────────────

/// A turning arc on a faint ring, for something loading in place (a
/// button, a row). Never full-screen (§10).
#[derive(IntoElement)]
pub struct Spinner {
    size: f32,
    color: Option<Hsla>,
    label: Option<(ElementId, SharedString)>,
}

/// A spinner `size` px across, in `text.secondary` unless coloured.
#[must_use]
pub fn spinner(size: f32) -> Spinner {
    Spinner {
        size,
        color: None,
        label: None,
    }
}

impl Spinner {
    #[must_use]
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Standing on its own: a progress indicator named `label` ("Loading
    /// messages"). Inside a control that already says it is busy, leave it off.
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.theme().colors.text_secondary);
        let phase = motion::loop_phase(PERIOD, window, cx);
        let stroke = (self.size / 8.0).max(1.5);
        let ring = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_ring(bounds, phase, stroke, color, window),
        )
        .size(px(self.size))
        .flex_none();
        let el = div().flex_none();
        match self.label {
            Some((id, label)) => el
                .id(id)
                .role(Role::ProgressIndicator)
                .aria_label(label)
                .child(ring)
                .into_any_element(),
            None => el.child(ring).into_any_element(),
        }
    }
}

fn paint_ring(bounds: Bounds<Pixels>, phase: f32, stroke: f32, color: Hsla, window: &mut Window) {
    let centre = bounds.center();
    let (x, y) = (f32::from(centre.x), f32::from(centre.y));
    let r = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0 - stroke / 2.0;
    if r <= 0.0 {
        return;
    }
    let at = |a: f32| point(px(x + r * a.cos()), px(y + r * a.sin()));
    let radii = point(px(r), px(r));
    let mut track = PathBuilder::stroke(px(stroke));
    track.move_to(at(0.0));
    track.arc_to(radii, px(0.0), false, true, at(PI));
    track.arc_to(radii, px(0.0), false, true, at(0.0));
    if let Ok(path) = track.build() {
        window.paint_path(path, color.opacity(0.25));
    }
    // A quarter turn of arc, starting at twelve o'clock.
    let start = -FRAC_PI_2 + phase * TAU;
    let mut arc = PathBuilder::stroke(px(stroke));
    arc.move_to(at(start));
    arc.arc_to(radii, px(0.0), false, true, at(start + FRAC_PI_2));
    if let Ok(path) = arc.build() {
        window.paint_path(path, color);
    }
}

// ── progress bar ────────────────────────────────────────────────────────────

/// A 4-px bar: `accent.solid` on a `bg.hover` track.
#[derive(IntoElement)]
pub struct Progress {
    id: ElementId,
    label: SharedString,
    value: Option<f32>,
}

/// A progress bar named `label`. `value` from 0.0 to 1.0, or `None` when
/// how long is unknown (a segment sweeps across).
#[must_use]
pub fn progress(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: Option<f32>,
) -> Progress {
    Progress {
        id: id.into(),
        label: label.into(),
        value: value.map(|v| v.clamp(0.0, 1.0)),
    }
}

impl RenderOnce for Progress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors;
        let track = div()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .relative()
            .w_full()
            .h(px(4.0))
            .rounded_full()
            .overflow_hidden()
            .bg(c.bg_pressed);
        match self.value {
            Some(value) => track
                .aria_numeric_value(f64::from(value) * 100.0)
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .aria_value(format!("{:.0} %", value * 100.0))
                .child(
                    div()
                        .debug_selector(|| "progress-fill".into())
                        .h_full()
                        .w(relative(value))
                        .rounded_full()
                        .bg(c.accent_solid),
                ),
            None if cx.reduce_motion() => {
                track.child(div().size_full().bg(c.accent_solid).opacity(0.4))
            }
            None => {
                let phase = motion::loop_phase(PERIOD, window, cx);
                track.child(
                    div()
                        .debug_selector(|| "progress-sweep".into())
                        .absolute()
                        .top_0()
                        .h_full()
                        .w(relative(0.3))
                        .left(relative(-0.3 + 1.3 * phase))
                        .rounded_full()
                        .bg(c.accent_solid),
                )
            }
        }
    }
}

// ── skeleton ────────────────────────────────────────────────────────────────

/// A placeholder block in `bg.hover` with the app-wide shimmer. Size it like
/// what it stands for (`.w(px(160.0)).h(px(12.0))`); put the blocks in a
/// container that says what is loading (see [`loading`]).
#[derive(IntoElement)]
pub struct Skeleton {
    base: Div,
}

#[must_use]
pub fn skeleton() -> Skeleton {
    Skeleton {
        base: div().h(px(12.0)).rounded(px(radius::SM)),
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors;
        let shimmer = (!cx.reduce_motion()).then(|| {
            let phase = motion::loop_phase(PERIOD, window, cx);
            let clear = Hsla {
                a: 0.0,
                ..c.shimmer
            };
            // A soft band, bright in the middle, sweeping left to right.
            div()
                .debug_selector(|| "skeleton-shimmer".into())
                .absolute()
                .top_0()
                .h_full()
                .w(relative(0.5))
                .left(relative(-0.5 + 1.5 * phase))
                .flex()
                .child(div().h_full().flex_1().bg(linear_gradient(
                    90.0,
                    linear_color_stop(clear, 0.0),
                    linear_color_stop(c.shimmer, 1.0),
                )))
                .child(div().h_full().flex_1().bg(linear_gradient(
                    90.0,
                    linear_color_stop(c.shimmer, 0.0),
                    linear_color_stop(clear, 1.0),
                )))
        });
        self.base
            .flex_none()
            .relative()
            .overflow_hidden()
            .bg(c.bg_control)
            .children(shimmer)
    }
}

/// A container of skeletons that tells screen readers what is loading
/// (`"Loading messages"`) and that it is busy.
#[must_use]
pub fn loading(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .a11y_synthetic_children(|b| b.parent_node().set_busy())
}

// ── banner ──────────────────────────────────────────────────────────────────

/// How serious a banner or message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Success,
    /// Offline, reconnecting, degraded.
    Warning,
    /// Announced assertively.
    Danger,
}

impl Severity {
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::Info => Icon::Info,
            Self::Success => Icon::CircleCheck,
            Self::Warning => Icon::TriangleAlert,
            Self::Danger => Icon::CircleAlert,
        }
    }

    #[must_use]
    pub fn color(self, theme: &Theme) -> Hsla {
        let c = theme.colors;
        match self {
            Self::Info => c.accent_text,
            Self::Success => c.success,
            Self::Warning => c.warning,
            Self::Danger => c.danger,
        }
    }

    /// The banner's fill: a wash of its colour over the surface (none in
    /// high contrast, where the coloured edge and icon carry it).
    #[must_use]
    pub fn tint(self, theme: &Theme) -> Hsla {
        if theme.variant == crate::tokens::Variant::HighContrast {
            theme.colors.bg_sunken
        } else {
            self.color(theme).opacity(0.12)
        }
    }

    fn role(self) -> Role {
        match self {
            Self::Danger => Role::Alert,
            _ => Role::Status,
        }
    }
}

/// A thin full-width bar under the title bar (offline, reconnecting,
/// degraded): its icon in the severity's colour, then the message. Add an
/// action with `.child(button(..).compact())`. Screen readers hear it when it
/// appears (errors assertively); content below stays readable.
#[must_use]
pub fn banner(
    id: impl Into<ElementId>,
    severity: Severity,
    message: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let message = message.into();
    div()
        .id(id)
        .role(severity.role())
        .aria_label(message.clone())
        .flex()
        .items_center()
        .gap(px(space::S2))
        .w_full()
        .min_h(px(36.0))
        .px(px(space::S3))
        .py(px(space::S1))
        .bg(severity.tint(theme))
        .border_y_1()
        .border_color(severity.color(theme).opacity(0.4))
        .child(icon::icon(severity.icon(), severity.color(theme)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_style(&typography::SMALL)
                .text_color(c.text_primary)
                .child(message),
        )
}

// ── empty and error states ──────────────────────────────────────────────────

/// Nothing here yet: a 24-px icon, a short title, one sentence, then one
/// primary action (add it with `.child(button(..))`).
#[must_use]
pub fn empty_state(
    id: impl Into<ElementId>,
    icon: Icon,
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let (title, text) = (title.into(), text.into());
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(title.clone())
        .aria_description(text.clone())
        .flex()
        .flex_col()
        .items_center()
        .gap(px(space::S2))
        .py(px(space::S8))
        .px(px(space::S4))
        .child(icon::icon(icon, c.text_muted).size(px(icon::LARGE)))
        .child(
            div()
                .type_style(&typography::TITLE_3)
                .text_color(c.text_primary)
                .child(title),
        )
        .child(
            div()
                .max_w(px(360.0))
                .text_center()
                .type_style(&typography::BODY)
                .text_color(c.text_secondary)
                .pb(px(space::S2))
                .child(text),
        )
}

/// An error next to what failed: what happened and what to do, in
/// `danger.text`, announced at once. Add a retry with `.child(button(..))`.
#[must_use]
pub fn error_state(
    id: impl Into<ElementId>,
    message: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let message = message.into();
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(message.clone())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::S2))
        .child(icon::icon(Icon::CircleAlert, c.danger))
        .child(
            div()
                .flex_1()
                .min_w(px(160.0))
                .type_style(&typography::SMALL)
                .text_color(c.danger_text)
                .child(message),
        )
}

// ── divider ─────────────────────────────────────────────────────────────────

/// A 1-px `border.subtle` rule across its container.
#[must_use]
pub fn divider(theme: &Theme) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(px(1.0))
        .bg(theme.colors.border_subtle)
}

/// A day divider's words, from how many days ago the day was and its
/// names: "Today", "Yesterday", the weekday within the week ("Monday"),
/// then the date ("Wednesday, November 18"), with the year when it isn't
/// this year's ("Friday, March 7, 2025"). A day ahead (a clock running
/// fast) is today.
#[must_use]
pub fn day_label(days_ago: i64, weekday: &str, month: &str, day: u32, year: Option<i32>) -> String {
    match days_ago {
        ..=0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => weekday.to_owned(),
        _ => match year {
            Some(year) => format!("{weekday}, {month} {day}, {year}"),
            None => format!("{weekday}, {month} {day}"),
        },
    }
}

/// A rule with a Caption label in the middle ("Today", "New messages").
#[must_use]
pub fn labelled_divider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    toned_divider(id, label, crate::badge::Tone::Neutral, theme)
}

/// A [`labelled_divider`] in `tone`: the rule and label take the tone's
/// colour ("New messages" in danger). Neutral is the plain divider.
pub fn toned_divider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: crate::badge::Tone,
    theme: &Theme,
) -> Div {
    let c = theme.colors;
    let (line, ink) = match tone {
        crate::badge::Tone::Neutral => (c.border_subtle, c.text_muted),
        t => (t.solid(theme), t.text(theme)),
    };
    let rule = move || div().flex_1().h(px(1.0)).bg(line);
    div()
        .flex()
        .items_center()
        .gap(px(space::S3))
        .w_full()
        .child(rule())
        .child(
            div()
                .type_style(&typography::CAPTION)
                .font_weight(if tone == crate::badge::Tone::Neutral {
                    gpui::FontWeight::NORMAL
                } else {
                    gpui::FontWeight::SEMIBOLD
                })
                .text_color(ink)
                .child(crate::a11y::text(id, label)),
        )
        .child(rule())
}

// ── inline notices ──────────────────────────────────────────────────────────

/// A [`banner`] that sits in the content (a page, a card) rather than
/// across a pane: rounded and outlined.
#[must_use]
pub fn callout(
    id: impl Into<ElementId>,
    severity: Severity,
    message: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    banner(id, severity, message, theme)
        .rounded(px(crate::tokens::radius::MD))
        .border_1()
        .border_color(severity.color(theme).opacity(0.4))
}

/// "Nothing here" inside a list or card that is otherwise empty: one line
/// of muted text with room around it.
#[must_use]
pub fn inline_empty(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .px(px(space::S4))
        .py(px(space::S4))
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// A line that says what just happened ("Changes saved."), read out by
/// screen readers when it changes; coloured by its tone.
#[must_use]
pub fn live_line(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    tone: crate::badge::Tone,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(gpui::Role::Status)
        .aria_label(text.clone())
        .type_style(&typography::SMALL)
        .text_color(match tone {
            crate::badge::Tone::Neutral => theme.colors.text_secondary,
            _ => tone.text(theme),
        })
        .child(text)
}

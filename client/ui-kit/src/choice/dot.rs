//! A radio's dot (docs/04 §9.2): `size-dot`, round, in `text-on-accent` (`text-disabled`
//! disabled), drawn by the kit. Chosen, it grows from `icon-grow-from` and fades in like the
//! check mark; unchosen, it fades out where it is (§7.3 row 43). Its own small leaf view, so a
//! change re-renders only it and the thin views above it (Leaf cost, §7.4), with its moment on a
//! caller-owned [`MomentPlayer`]: nothing moves on first appearance, and under reduce motion
//! it is at its end at once.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::icon::IconColor;
use crate::motion::MomentPlayer;
use crate::motion::icon::Moment;
use crate::registry::{Component, Scope, Status};
use crate::{ActiveTheme as _, Theme};

/// A radio's dot in its own leaf view. Keep it beside the radio; tell it the radio's value
/// with [`RadioDot::set`].
pub(crate) struct RadioDot {
    chosen: bool,
    color: IconColor,
    player: MomentPlayer,
}

/// The moment that leaves a dot shown (`chosen`) or gone.
const fn moment(chosen: bool) -> Moment {
    if chosen {
        Moment::Check
    } else {
        Moment::Uncheck
    }
}

impl RadioDot {
    /// At rest, shown if `chosen`.
    pub(super) fn new(chosen: bool, color: IconColor) -> Self {
        Self {
            chosen,
            color,
            player: MomentPlayer::resting(moment(chosen)),
        }
    }

    /// The radio is now `chosen` (it grows in or fades out if that changed), painted `color`.
    pub(super) fn set(&mut self, chosen: bool, color: IconColor, cx: &mut Context<Self>) {
        if self.chosen != chosen {
            self.chosen = chosen;
            self.player.play(moment(chosen));
            cx.notify();
        }
        if self.color != color {
            self.color = color;
            cx.notify();
        }
    }
}

impl Render for RadioDot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.player.sample(window, cx);
        let theme = cx.theme();
        let pose = frame.pose;
        let shown = pose.alpha > 0.0 && pose.scale > 0.0;
        let dot = shown.then(|| {
            div()
                .flex_none()
                .size(theme.size.dot * pose.scale)
                .rounded_full()
                .bg(self.color.of(theme).opacity(pose.alpha))
        });
        div().flex().items_center().justify_center().children(dot)
    }
}

/// A chosen radio's circle (`accent-solid`, or `bg-control` disabled), to hold a dot.
fn circle(disabled: bool, theme: &Theme) -> Div {
    let fill = if disabled {
        theme.colors.bg_control
    } else {
        theme.colors.accent_solid
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(theme.size.check)
        .rounded_full()
        .bg(fill)
}

/// The preview's dots: chosen, and chosen while disabled.
struct Dots {
    shown: Entity<RadioDot>,
    disabled: Entity<RadioDot>,
}

impl Component for RadioDot {
    const NAME: &'static str = "Radio dot";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The dot in a chosen radio (docs/04 §9.2), in a leaf \
        view of its own so its moment re-renders only it: it grows in like the check mark when \
        the radio is chosen and fades out when it isn't (§7.3 row 43). Shown on its circle, \
        and disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let dots = window.use_keyed_state("radio-dot-preview", cx, |_, cx| Dots {
            shown: cx.new(|_| Self::new(true, IconColor::OnAccent)),
            disabled: cx.new(|_| Self::new(true, IconColor::Disabled)),
        });
        let (shown, disabled) = {
            let dots = dots.read(cx);
            (dots.shown.clone(), dots.disabled.clone())
        };
        let theme = Arc::clone(cx.theme());
        let item = |dot: Entity<Self>, off: bool, name: &'static str| {
            div()
                .id(name)
                .role(Role::Image)
                .aria_label(name)
                .child(circle(off, &theme).child(dot))
        };
        crate::button::preview::row(
            "Chosen, and chosen while disabled",
            [
                item(shown, false, "Radio dot"),
                item(disabled, true, "Radio dot, Disabled"),
            ],
            &theme,
        )
        .into_any_element()
    }
}

//! The Gallery pages of banners, toned panels, live lines and progress bars (docs/04 §9.8).
//! [`framed`] is shared with the other status previews: a sample that paints no fill of its
//! own (SVG and text) sits in a `border-subtle` frame.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FocusHandle, IntoElement, ParentElement as _, Styled as _, Window, div,
};

use super::{Banner, Callout, LiveLine, ProgressBar, banner, callout, live_line, progress_bar};
use crate::button::button;
use crate::button::preview::{row, stops};
use crate::icon::Icon;
use crate::press::{Politeness, spoken};
use crate::registry::{Component, Scope, Status};
use crate::theme::Tone;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, Theme};

/// `sample` in a `border-subtle` frame, padded `space-3`.
pub(super) fn framed(sample: impl IntoElement, theme: &Theme) -> Div {
    div()
        .p(theme.space.s3)
        .rounded(theme.radius.md)
        .border(theme.line.edge)
        .border_color(theme.colors.border_subtle)
        .child(sample)
}

/// The next of a preview's Tab stops (it counts them, so there is always one).
pub(super) fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

impl Component for Banner {
    const NAME: &'static str = "Banner";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A bar across its pane or window saying what changed and \
        what to do (docs/04 §9.8): neutral, accent, info, success, warning or danger, with an \
        optional Small soft action. Read out when it appears, assertively for danger.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-banner-preview", 3, window, cx);
        let (tour, upgrade, retry) = (
            next(&mut focus, cx),
            next(&mut focus, cx),
            next(&mut focus, cx),
        );
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let neutral = banner(
            "banner-neutral",
            Tone::Neutral,
            "This channel is archived. You can read it, but no one can post.",
        );
        let accent = banner(
            "banner-accent",
            Tone::Accent,
            "New: threads now open beside the conversation.",
        )
        .action(
            button("banner-tour", "Show me")
                .focusable(&tour)
                .on_click(|_, _, _| {}),
        );
        let info = banner(
            "banner-info",
            Tone::Info,
            "Messages here are kept for 30 days.",
        );
        let success = banner("banner-success", Tone::Success, "You're back online.");
        let warning = banner(
            "banner-warning",
            Tone::Warning,
            "Your trial ends in 3 days. Upgrade to keep your history.",
        )
        .action(
            button("banner-upgrade", "Upgrade")
                .focusable(&upgrade)
                .on_click(|_, _, _| {}),
        );
        let danger = banner(
            "banner-danger",
            Tone::Danger,
            "Couldn't sync this workspace. Check your connection and try again.",
        )
        .action(
            button("banner-retry", "Try again")
                .icon(Icon::Refresh)
                .focusable(&retry)
                .on_click(|_, _, _| {}),
        );
        let top = banner(
            "banner-top",
            Tone::Info,
            "A new version is ready. It installs when you restart.",
        )
        .under_title_bar(true);
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_lg)
            .child(row("Neutral", [neutral], t))
            .child(row("Accent, with an action", [accent], t))
            .child(row("Info", [info], t))
            .child(row("Success", [success], t))
            .child(row("Warning, with an action", [warning], t))
            .child(row("Danger, read out at once", [danger], t))
            .child(row("Under the title bar: no rule above", [top], t))
            .into_any_element()
    }
}

impl Component for Callout {
    const NAME: &'static str = "Toned panel";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The one block that warns or informs inside content \
        (docs/04 §9.8): a tone's fill and edge with a bar down its left, its icon, its text \
        and optional Small soft buttons. The kill switch, a legal hold, a retention note.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut focus = stops("status-callout-preview", 3, window, cx);
        let (learn, resume, details) = (
            next(&mut focus, cx),
            next(&mut focus, cx),
            next(&mut focus, cx),
        );
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let neutral = callout(
            "callout-neutral",
            Tone::Neutral,
            "Only workspace admins can change these settings.",
        );
        let accent = callout(
            "callout-accent",
            Tone::Accent,
            "New: you can schedule a message to send later.",
        );
        let info = callout(
            "callout-info",
            Tone::Info,
            "Messages here are kept for 30 days.",
        );
        let success = callout(
            "callout-success",
            Tone::Success,
            "Your export is ready. It stays available for 7 days.",
        );
        let warning = callout(
            "callout-warning",
            Tone::Warning,
            "This workspace is on legal hold: messages can't be edited or deleted.",
        )
        .action(
            button("callout-learn", "Learn more")
                .focusable(&learn)
                .on_click(|_, _, _| {}),
        );
        let danger = callout(
            "callout-danger",
            Tone::Danger,
            "Sending is paused for everyone in this workspace.",
        )
        .action(
            button("callout-resume", "Resume sending")
                .focusable(&resume)
                .on_click(|_, _, _| {}),
        )
        .action(
            button("callout-details", "Details")
                .focusable(&details)
                .on_click(|_, _, _| {}),
        );
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_md)
            .child(row("Neutral", [neutral], t))
            .child(row("Accent", [accent], t))
            .child(row("Info", [info], t))
            .child(row("Success", [success], t))
            .child(row("Warning, with an action", [warning], t))
            .child(row("Danger, the kill switch", [danger], t))
            .into_any_element()
    }
}

impl Component for LiveLine {
    const NAME: &'static str = "Live line";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One line saying what just happened (docs/04 §9.8), in \
        a status's text colour with its icon: a status region read out politely when it \
        appears. Its unseen sibling, `press::spoken`, is words heard and not seen (the app's \
        one announcer): a status, or an alert when urgent, of no size.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let lines = div()
            .flex()
            .flex_col()
            .gap(t.space.s2)
            .child(live_line("live-saved", Tone::Success, "Changes saved."))
            .child(live_line(
                "live-failed",
                Tone::Danger,
                "Couldn't save. Check your connection and try again.",
            ))
            .child(live_line("live-copied", Tone::Info, "Link copied."))
            // Heard, not seen (no size, so no colours): the app's announcer draws these.
            .child(spoken(
                "live-spoken",
                "Settings is now ⌘⇧Y.",
                Politeness::Polite,
            ))
            .child(spoken(
                "live-spoken-urgent",
                "Couldn't join Rust Tokyo.",
                Politeness::Assertive,
            ));
        div()
            .w(t.size.dialog_sm)
            .child(framed(lines, t))
            .into_any_element()
    }
}

impl Component for ProgressBar {
    const NAME: &'static str = "Progress bar";
    const SCOPE: Scope = Scope::Surfaces;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "How far a task of known length has come (docs/04 \
        §9.8): a track and its fill, danger when it failed, with an optional value. Named, \
        and heard with its value as a percentage.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let bar = |id: &'static str, value: f32| {
            progress_bar(id, "Uploading design.fig", value).show_value(true)
        };
        div()
            .flex()
            .flex_col()
            .gap(t.space.s4)
            .w(t.size.dialog_sm)
            .child(row("Starting", [bar("progress-start", 0.0)], t))
            .child(row("On its way", [bar("progress-mid", 0.45)], t))
            .child(row("Done", [bar("progress-done", 1.0)], t))
            .child(row("Failed", [bar("progress-failed", 0.6).failed(true)], t))
            .child(row(
                "Without its value",
                [progress_bar("progress-plain", "Syncing", 0.3)],
                t,
            ))
            .into_any_element()
    }
}

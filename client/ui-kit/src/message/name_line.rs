//! The first line of a run (docs/04 §9.6 "Message row"): the author's name in `body-strong`,
//! `text-primary`; the time in `caption`, `text-muted`, tabular, whose tooltip gives the full
//! date, placed by the `message-time` variant (§9.0: `space-2` after the name on the same
//! baseline, or first in a `size-time-lead` column); then the marks after the time, `space-1-5`
//! apart: your message once the server has it (`check`), pinned (`pin`, active), saved by you
//! (`bookmark`, active), "(edited)" in `caption`, `text-muted`, whose tooltip gives when.
//! `space-0-5` under it comes the body. A continuation has no name line: its marks (pinned,
//! saved, edited) follow its body on a line of their own ([`message_marks`]).
//!
//! Its words are in the row's label, so only the tooltips' triggers are named here, and the
//! name: a link to the author's profile ([`NameLine::on_profile`], given where it opens;
//! underlined at rest while the person asked for **Underline links**), or, until profiles
//! open ([`NameLine::profile_soon`]), a disabled link saying why (its look stays the name's).
//!
//! In a list, the tooltips' state is built only while the row is hovered or the keyboard's
//! place ([`crate::virtual_list::drawing`]): a row at rest draws its time as plain text.
//!
//! The sent check grows in as the server acknowledges the message (§8.6 `check`, §7.3 row 27):
//! given the caller's [`MomentPlayer`] ([`NameLine::sent_check`]), it rides on the row's own
//! redraw, with no view of its own; under reduce motion it appears at once.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::icon::{Icon, IconColor, IconSize, glyph, icon};
use crate::motion::MomentPlayer;
use crate::motion::icon::Pose;
use crate::overlay::{TriggerBounds, tip, tooltip};
use crate::press::{Layers, Paint, Press};
use crate::tokens::MessageTime;
use crate::traits::{Clickable as _, Disableable as _};
use crate::virtual_list::{RowShown, drawing};
use crate::{ActiveTheme as _, TypographyExt as _};

/// A run's first line. Build it with [`name_line`].
#[derive(IntoElement)]
pub struct NameLine {
    id: ElementId,
    name: SharedString,
    time: SharedString,
    full_time: SharedString,
    sent: bool,
    /// The sent check's moment (the caller's), or drawn still.
    check: Option<MomentPlayer>,
    pinned: bool,
    saved: bool,
    edited: Option<(SharedString, SharedString)>,
    soon: Option<SharedString>,
    /// Its tooltips can show: hovered, the keyboard's place, or not in a list.
    hot: bool,
    profile: Option<super::reactions::OnPick>,
}

/// `name` wrote it at `time` ("09:14"), `full_time` its tooltip ("Tuesday, 8 December 2026,
/// 17:42"), with element `id`.
#[must_use]
pub fn name_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    time: impl Into<SharedString>,
    full_time: impl Into<SharedString>,
) -> NameLine {
    NameLine {
        id: id.into(),
        name: name.into(),
        time: time.into(),
        full_time: full_time.into(),
        sent: false,
        check: None,
        pinned: false,
        saved: false,
        edited: None,
        soon: None,
        hot: drawing().is_none_or(RowShown::hot),
        profile: None,
    }
}

impl NameLine {
    /// Yours, and the server has it: the sent check.
    #[must_use]
    pub const fn sent(mut self, sent: bool) -> Self {
        self.sent = sent;
        self
    }

    /// The sent check plays its moment on `player` (the caller's, kept with the message), so
    /// it grows in when the player is told the message was sent, and a row scrolled back shows
    /// it at rest.
    #[must_use]
    pub fn sent_check(mut self, player: MomentPlayer) -> Self {
        self.check = Some(player);
        self
    }

    /// Pinned in its channel.
    #[must_use]
    pub const fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// Saved by you.
    #[must_use]
    pub const fn saved(mut self, saved: bool) -> Self {
        self.saved = saved;
        self
    }

    /// The author's profile can't open yet: the name is a disabled link saying `why`.
    #[must_use]
    pub fn profile_soon(mut self, why: impl Into<SharedString>) -> Self {
        self.soon = Some(why.into());
        self
    }

    /// The name opens the author's profile: `open` is handed the name's bounds (where the
    /// profile popover anchors). It wins over [`NameLine::profile_soon`].
    #[must_use]
    pub fn on_profile(mut self, open: super::reactions::OnPick) -> Self {
        self.profile = Some(open);
        self
    }

    /// Edited: `label` ("(edited)") and its tooltip, when.
    #[must_use]
    pub fn edited(mut self, label: impl Into<SharedString>, full: impl Into<SharedString>) -> Self {
        self.edited = Some((label.into(), full.into()));
        self
    }
}

/// A caption carrying `full` as its tooltip, with element `id`; not `hot`, the caption alone.
fn with_tip(
    id: ElementId,
    text: SharedString,
    full: SharedString,
    hot: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let caption = div()
        .flex_none()
        .whitespace_nowrap()
        .type_style(&theme.text.caption.tabular())
        .text_color(theme.colors.text_muted)
        .child(text);
    if !hot {
        return caption.into_any_element();
    }
    let el = caption.id(id.clone()).relative();
    tooltip(el, &id, None, tip(full), window, cx).into_any_element()
}

/// The marks after the time (and after a continuation's body, [`marks`]).
fn marks(
    sent: Option<Pose>,
    pinned: bool,
    saved: bool,
    edited: Option<(SharedString, SharedString)>,
    hot: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if sent.is_none() && !pinned && !saved && edited.is_none() {
        return None;
    }
    let theme = std::sync::Arc::clone(cx.theme());
    let gap = theme.space.s1_5;
    let check = sent.map(|pose| {
        let size = IconSize::Sm.of(&theme);
        glyph(
            Icon::Check,
            false,
            size,
            IconColor::Muted.of(&theme),
            pose,
            &theme,
        )
    });
    let small = |glyph: Icon, active: bool| {
        icon(glyph)
            .icon_size(IconSize::Sm)
            .color(IconColor::Muted)
            .active(active)
    };
    let edited =
        edited.map(|(label, full)| with_tip("edited".into(), label, full, hot, window, cx));
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(gap)
            .children(check)
            .when(pinned, |d| d.child(small(Icon::Pin, true)))
            .when(saved, |d| d.child(small(Icon::Bookmark, true)))
            .children(edited)
            .into_any_element(),
    )
}

impl RenderOnce for NameLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Its parts' ids and tooltips are kept under its own id.
        let hot = self.hot;
        let sent = self.sent.then(|| {
            self.check
                .as_ref()
                .map_or(Pose::REST, |player| player.sample(window, cx).pose)
        });
        let (time, marks) = window.with_id(self.id.clone(), |window| {
            let time = with_tip("time".into(), self.time, self.full_time, hot, window, cx);
            let marks = marks(sent, self.pinned, self.saved, self.edited, hot, window, cx);
            (time, marks)
        });
        let theme = std::sync::Arc::clone(cx.theme());
        let s = &theme.space;
        let name = div()
            .min_w_0()
            .truncate()
            .type_style(&theme.text.body_strong)
            .text_color(theme.colors.text_primary)
            .child(self.name.clone());
        let at = self.profile.as_ref().map(|_| {
            window.with_id(self.id.clone(), |window| {
                window
                    .use_keyed_state("name-at", cx, |_, _| TriggerBounds::new())
                    .read(cx)
                    .clone()
            })
        });
        let name = match (self.profile, at, self.soon) {
            (Some(open), Some(at), _) => {
                let tracked = at.clone();
                let name = name
                    .id("name")
                    .relative()
                    .cursor_pointer()
                    .role(Role::Link)
                    .aria_label(self.name)
                    .child(tracked.track());
                // A plain link standing alone (docs/04 §9.1): underlined under the pointer, and
                // at rest too while the person asked for Underline links.
                let layers = crate::link::layers(
                    None,
                    crate::link::underlined_at_rest(true, cx),
                    false,
                    &theme,
                );
                Press::default()
                    .on_click(move |_, window, cx| open(at.get(), window, cx))
                    .wire(name, &layers, window, cx)
                    .into_any_element()
            }
            (_, _, Some(why)) => {
                let name = name
                    .id("name")
                    .role(Role::Link)
                    .aria_label(self.name)
                    .aria_description(why);
                let layers = Layers {
                    style: Paint::CLEAR,
                    value: Paint::CLEAR,
                    hover: Paint::CLEAR,
                    pressed: Paint::CLEAR,
                    disabled: Paint::CLEAR,
                };
                Press::default()
                    .disabled(true)
                    .wire(name, &layers, window, cx)
                    .into_any_element()
            }
            (_, _, None) => name.into_any_element(),
        };
        let line = div()
            .id(self.id)
            .flex()
            .items_baseline()
            .min_w_0()
            .mb(s.s0_5);
        match theme.variants.message_time {
            MessageTime::Trail => line.gap(s.s2).child(name).child(time).children(marks),
            MessageTime::Lead => line
                .child(div().flex_none().w(theme.size.time_lead).child(time))
                .child(name)
                .when_some(marks, |d, marks| d.child(div().ml(s.s2).child(marks))),
        }
    }
}

/// A continuation's marks (docs/04 §9.6 "Continuation"): pinned, saved by you and "(edited)"
/// (its tooltip gives when), as the name line shows them after the time, on a line of their own
/// under the body, `space-0-5` under it. Build it with [`message_marks`]; it draws nothing when
/// there is no mark.
#[derive(IntoElement)]
pub struct MessageMarks {
    id: ElementId,
    pinned: bool,
    saved: bool,
    edited: Option<(SharedString, SharedString)>,
    hot: bool,
}

/// A continuation's marks, with element `id`.
#[must_use]
pub fn message_marks(
    id: impl Into<ElementId>,
    pinned: bool,
    saved: bool,
    edited: Option<(SharedString, SharedString)>,
) -> MessageMarks {
    MessageMarks {
        id: id.into(),
        pinned,
        saved,
        edited,
        hot: drawing().is_none_or(RowShown::hot),
    }
}

impl MessageMarks {
    /// Whether it has any mark to draw.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.pinned && !self.saved && self.edited.is_none()
    }
}

impl RenderOnce for MessageMarks {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (pinned, saved, edited, hot) = (self.pinned, self.saved, self.edited, self.hot);
        let marks = window.with_id(self.id.clone(), |window| {
            marks(None, pinned, saved, edited, hot, window, cx)
        });
        let gap = cx.theme().space.s0_5;
        div().id(self.id).flex().mt(gap).children(marks)
    }
}

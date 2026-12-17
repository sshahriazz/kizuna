//! The first line of a run (docs/04 §9.6 "Message row"): the author's name in `body-strong`,
//! `text-primary`; the time in `caption`, `text-muted`, tabular, whose tooltip gives the full
//! date, placed by the `message-time` variant (§9.0: `space-2` after the name on the same
//! baseline, or first in a `size-time-lead` column); then the marks after the time, `space-1-5`
//! apart: your message once the server has it (`check`), pinned (`pin`, active), "(edited)" in
//! `caption`, `text-muted`, whose tooltip gives when. `space-0-5` under it comes the body.
//!
//! Its words are in the row's label, so only the tooltips' triggers are named here, and the
//! name: a link to the author's profile, or, until profiles open ([`NameLine::profile_soon`]),
//! a disabled link saying why (its look stays the name's).
//!
//! In a list, the tooltips' state is built only while the row is hovered or the keyboard's
//! place ([`crate::virtual_list::drawing`]): a row at rest draws its time as plain text.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::overlay::{tip, tooltip};
use crate::press::{Layers, Paint, Press};
use crate::tokens::MessageTime;
use crate::traits::Disableable as _;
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
    pinned: bool,
    edited: Option<(SharedString, SharedString)>,
    soon: Option<SharedString>,
    /// Its tooltips can show: hovered, the keyboard's place, or not in a list.
    hot: bool,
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
        pinned: false,
        edited: None,
        soon: None,
        hot: drawing().is_none_or(RowShown::hot),
    }
}

impl NameLine {
    /// Yours, and the server has it: the sent check.
    #[must_use]
    pub const fn sent(mut self, sent: bool) -> Self {
        self.sent = sent;
        self
    }

    /// Pinned in its channel.
    #[must_use]
    pub const fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// The author's profile can't open yet: the name is a disabled link saying `why`.
    #[must_use]
    pub fn profile_soon(mut self, why: impl Into<SharedString>) -> Self {
        self.soon = Some(why.into());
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
pub(super) fn marks(
    sent: bool,
    pinned: bool,
    edited: Option<(SharedString, SharedString)>,
    hot: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if !sent && !pinned && edited.is_none() {
        return None;
    }
    let gap = cx.theme().space.s1_5;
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
            .when(sent, |d| d.child(small(Icon::Check, false)))
            .when(pinned, |d| d.child(small(Icon::Pin, true)))
            .children(edited)
            .into_any_element(),
    )
}

impl RenderOnce for NameLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Its parts' ids and tooltips are kept under its own id.
        let hot = self.hot;
        let (time, marks) = window.with_id(self.id.clone(), |window| {
            let time = with_tip("time".into(), self.time, self.full_time, hot, window, cx);
            (
                time,
                marks(self.sent, self.pinned, self.edited, hot, window, cx),
            )
        });
        let theme = std::sync::Arc::clone(cx.theme());
        let s = &theme.space;
        let name = div()
            .min_w_0()
            .truncate()
            .type_style(&theme.text.body_strong)
            .text_color(theme.colors.text_primary)
            .child(self.name.clone());
        let name = match self.soon {
            Some(why) => {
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
            None => name.into_any_element(),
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

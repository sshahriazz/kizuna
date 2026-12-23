//! The parts round a message's body (docs/04 §9.6): the reply quote above it; the tombstone in
//! its place; the send note, link cards, reactions bar and thread summary under it, each
//! `space-1-5` under what is above it.
//!
//! - **Reply quote:** `reply` at `size-icon-sm` in `text-muted`, the original author's face at
//!   `size-avatar-16` and name in `small`, `text-secondary`, the excerpt in `small`, `text-muted`, on one line; `space-1-5`
//!   between them and `space-1` under the line; the whole line a plain link to the original.
//!   Deleted: "Original message deleted" in `small`, `text-muted`.
//! - **Tombstone:** `trash` at `size-icon-sm` and "Message deleted" in `small`, `text-muted`.
//! - **Send note:** pending `clock`, queued `cloud-off`, in `caption`, `text-muted`; failed
//!   `alert-circle` and the words in `small`, `danger-text`, then the links "Try again" and
//!   "Delete".
//! - **Thread summary:** a link-button at least `size-min-target` tall: up to three repliers'
//!   faces at `size-avatar-20`, `threads` and "3 replies" in `small` at its thread weight in
//!   `accent-text`, "Last reply 2 h ago" in `small`, `text-muted`; `space-1-5` apart.
//! - **Link card:** a level-1 card at most `size-attachment-max` wide: `link` and the domain in
//!   `caption`, `text-muted`; the title an accent link that opens the browser; the
//!   description in `small`, `text-secondary`, clamped to two lines.
//! - **Reactions bar:** [`super::reactions_bar`] (`reactions.rs`).
//!
//! The reply quote, the send note's links and the link card's title are Tab stops.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{OnPress, keyed_focus};
use crate::avatar::{AvatarSize, Person, avatar, avatar_stack};
use crate::card::card;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::link::link;
use crate::press::{Layers, Press};
use crate::text::{caption, muted, secondary};
use crate::theme::Tone;
use crate::traits::{Clickable as _, Disableable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A plain link's layers, standing alone: underlined under the pointer (at rest too while the
/// person asked for **Underline links**), `bg-pressed` pressed.
fn plain_link(theme: &Theme, cx: &App) -> Layers {
    crate::link::layers(
        None,
        crate::link::underlined_at_rest(true, cx),
        false,
        theme,
    )
}

/// A line of parts `space-1-5` apart.
fn parts_line(theme: &Theme) -> gpui::Div {
    div().flex().items_center().min_w_0().gap(theme.space.s1_5)
}

// ---------------------------------------------------------------------------------------------

/// The reply quote. Build it with [`reply_quote`].
#[derive(IntoElement)]
pub struct ReplyQuote {
    id: ElementId,
    author: Option<Person>,
    excerpt: SharedString,
    gone: bool,
    label: SharedString,
    on_press: Option<OnPress>,
}

/// A quote of `author`'s `excerpt` (`None`: not known), heard as `label` ("Reply to Mei: …"),
/// with element `id`.
#[must_use]
pub fn reply_quote(
    id: impl Into<ElementId>,
    author: impl Into<Option<Person>>,
    excerpt: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ReplyQuote {
    ReplyQuote {
        id: id.into(),
        author: author.into(),
        excerpt: excerpt.into(),
        gone: false,
        label: label.into(),
        on_press: None,
    }
}

impl ReplyQuote {
    /// The original was deleted: `excerpt` says so ("Original message deleted").
    #[must_use]
    pub const fn gone(mut self, gone: bool) -> Self {
        self.gone = gone;
        self
    }

    /// Pressing the line jumps to the original.
    #[must_use]
    pub fn on_press(mut self, f: OnPress) -> Self {
        self.on_press = Some(f);
        self
    }
}

impl RenderOnce for ReplyQuote {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let focus = (!self.gone && self.on_press.is_some())
            .then(|| keyed_focus(std::slice::from_ref(&self.id), "focus".into(), window, cx));
        let line = parts_line(&theme)
            .id(self.id)
            .mb(theme.space.s1)
            .child(
                icon(Icon::Reply)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Muted),
            )
            .when_some(self.author.filter(|_| !self.gone), |l, author| {
                l.child(
                    avatar("author", &author)
                        .avatar_size(AvatarSize::S16)
                        .decorative(),
                )
                .child(div().flex_none().child(secondary(author.name().clone())))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(muted(self.excerpt).truncate()),
            )
            .role(Role::Link)
            .aria_label(self.label);
        match (self.on_press, focus) {
            (Some(f), Some(focus)) => Press::default()
                .focusable(&focus)
                .on_click(move |_, window, cx| f(window, cx))
                .wire(line, &plain_link(&theme, cx), window, cx)
                .into_any_element(),
            _ => line.role(Role::Group).into_any_element(),
        }
    }
}

// ---------------------------------------------------------------------------------------------

/// What stands in the body's place. Build it with [`tombstone`].
#[derive(IntoElement)]
pub struct Tombstone {
    glyph: Icon,
    words: SharedString,
}

/// `words` ("Message deleted") after `glyph` (`trash`; `info-circle` for a message that can't
/// be read).
#[must_use]
pub fn tombstone(glyph: Icon, words: impl Into<SharedString>) -> Tombstone {
    Tombstone {
        glyph,
        words: words.into(),
    }
}

impl RenderOnce for Tombstone {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        parts_line(theme)
            .child(
                icon(self.glyph)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Muted),
            )
            .child(muted(self.words))
    }
}

// ---------------------------------------------------------------------------------------------

/// How a message of yours stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SendNote {
    /// On its way ("Sending…").
    Pending,
    /// Waiting for the connection ("Will send when you're back online").
    Queued,
    /// Not sent ("Couldn't send.").
    Failed,
}

/// The note under one of your messages. Build it with [`send_note`].
#[derive(IntoElement)]
pub struct SendNoteLine {
    id: ElementId,
    kind: SendNote,
    words: SharedString,
    retry: Option<OnPress>,
    delete: Option<OnPress>,
}

/// `words` for a message that is `kind`, with element `id`.
#[must_use]
pub fn send_note(
    id: impl Into<ElementId>,
    kind: SendNote,
    words: impl Into<SharedString>,
) -> SendNoteLine {
    SendNoteLine {
        id: id.into(),
        kind,
        words: words.into(),
        retry: None,
        delete: None,
    }
}

impl SendNoteLine {
    /// A failed message's "Try again" link.
    #[must_use]
    pub fn on_retry(mut self, f: OnPress) -> Self {
        self.retry = Some(f);
        self
    }

    /// A failed message's "Delete" link.
    #[must_use]
    pub fn on_delete(mut self, f: OnPress) -> Self {
        self.delete = Some(f);
        self
    }
}

impl RenderOnce for SendNoteLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (glyph, colour) = match self.kind {
            SendNote::Pending => (Icon::Clock, IconColor::Muted),
            SendNote::Queued => (Icon::CloudOff, IconColor::Muted),
            SendNote::Failed => (Icon::AlertCircle, IconColor::Danger),
        };
        let words = match self.kind {
            SendNote::Failed => div()
                .type_style(&theme.text.small)
                .text_color(theme.tone(Tone::Danger).text)
                .child(self.words)
                .into_any_element(),
            _ => caption(self.words).into_any_element(),
        };
        let path = std::slice::from_ref(&self.id);
        let mut action = |name: &'static str, words: &'static str, f: OnPress| {
            let focus = keyed_focus(path, name.into(), window, cx);
            link(name, words)
                .standalone(true)
                .focusable(&focus)
                .on_click(move |_, window, cx| f(window, cx))
        };
        let retry = self.retry.map(|f| action("retry", "Try again", f));
        let delete = self.delete.map(|f| action("delete", "Delete", f));
        parts_line(&theme)
            .id(self.id.clone())
            .mt(theme.space.s1_5)
            .flex_wrap()
            .child(icon(glyph).icon_size(IconSize::Sm).color(colour))
            .child(words)
            .children(retry)
            .children(delete)
    }
}

// ---------------------------------------------------------------------------------------------

/// The thread summary. Build it with [`thread_line`].
#[derive(IntoElement)]
pub struct ThreadLine {
    id: ElementId,
    faces: Vec<Person>,
    total: usize,
    count: SharedString,
    last: SharedString,
    label: SharedString,
    on_press: Option<OnPress>,
    reason: Option<SharedString>,
}

/// A thread of `count` ("3 replies") last answered `last` ("Last reply 2 h ago"), its repliers
/// `faces` (of `total`), heard as `label`, with element `id`.
#[must_use]
pub fn thread_line(
    id: impl Into<ElementId>,
    faces: Vec<Person>,
    total: usize,
    count: impl Into<SharedString>,
    last: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> ThreadLine {
    ThreadLine {
        id: id.into(),
        faces,
        total,
        count: count.into(),
        last: last.into(),
        label: label.into(),
        on_press: None,
        reason: None,
    }
}

impl ThreadLine {
    /// Pressing it opens the thread.
    #[must_use]
    pub fn on_press(mut self, f: OnPress) -> Self {
        self.on_press = Some(f);
        self
    }

    /// It can't open the thread yet: why, heard as its description.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

impl RenderOnce for ThreadLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let c = &theme.colors;
        let stack = avatar_stack("faces", &self.faces, self.total);
        let line = parts_line(&theme)
            .id(self.id)
            .mt(theme.space.s1_5)
            .min_h(theme.size.min_target)
            .child(stack)
            .child(
                icon(Icon::Threads)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Accent),
            )
            .child(
                div()
                    .flex_none()
                    .type_style(&theme.text.small_thread)
                    .text_color(c.accent_text)
                    .child(self.count),
            )
            .child(div().min_w_0().child(muted(self.last).truncate()))
            .role(Role::Link)
            .aria_label(self.label)
            .when_some(self.reason, |l, why| l.aria_description(why));
        let press = Press::default();
        let press = match self.on_press {
            Some(f) => press.on_click(move |_, window, cx| f(window, cx)),
            None => press.disabled(true),
        };
        press
            .wire(line, &plain_link(&theme, cx), window, cx)
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------

/// A link's card. Build it with [`link_card`].
#[derive(IntoElement)]
pub struct LinkCard {
    id: ElementId,
    url: SharedString,
    site: SharedString,
    title: Option<SharedString>,
    description: Option<SharedString>,
}

/// The card of `url`, on `site` ("figma.com"), with element `id`.
#[must_use]
pub fn link_card(
    id: impl Into<ElementId>,
    url: impl Into<SharedString>,
    site: impl Into<SharedString>,
) -> LinkCard {
    LinkCard {
        id: id.into(),
        url: url.into(),
        site: site.into(),
        title: None,
        description: None,
    }
}

impl LinkCard {
    /// The page's title.
    #[must_use]
    pub fn title(mut self, title: Option<SharedString>) -> Self {
        self.title = title;
        self
    }

    /// The page's description.
    #[must_use]
    pub fn description(mut self, description: Option<SharedString>) -> Self {
        self.description = description;
        self
    }
}

impl RenderOnce for LinkCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let title = self.title.clone().unwrap_or_else(|| self.url.clone());
        let url = self.url.clone();
        let focus = keyed_focus(std::slice::from_ref(&self.id), "title".into(), window, cx);
        let open = link("title", title.clone())
            .standalone(true)
            .external(true)
            .focusable(&focus)
            .on_click(move |_, _, cx| cx.open_url(&url));
        let site = parts_line(&theme)
            .child(
                icon(Icon::Link)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Muted),
            )
            .child(caption(self.site).truncate());
        let description = self.description.map(|d| secondary(d).clamp(2));
        div()
            .mt(theme.space.s1_5)
            .max_w(theme.size.attachment_max)
            .child(
                card(self.id, title).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space.s1)
                        .child(site)
                        .child(div().type_style(&theme.text.body_strong).child(open))
                        .children(description),
                ),
            )
    }
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_plain_link_underlines_under_the_pointer_or_always_when_asked(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::tokens::{Density, Identity, Variant};
        let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
        cx.update(|cx| {
            crate::init(crate::theme::Preferences::default(), cx);
            let looks = plain_link(&theme, cx).resolve(crate::press::Status::Ready, &theme);
            assert!(!looks.rest.underline);
            assert!(looks.hover.is_some_and(|l| l.underline));
            assert_eq!(
                looks.pressed.and_then(|l| l.fill),
                Some(theme.colors.bg_pressed)
            );
            crate::a11y::set_underline_links(true, cx);
            let looks = plain_link(&theme, cx).resolve(crate::press::Status::Ready, &theme);
            assert!(looks.rest.underline, "Underline links: at rest too");
            let off = plain_link(&theme, cx).resolve(crate::press::Status::Disabled, &theme);
            assert!(!off.rest.underline, "disabled: never");
        });
    }
}

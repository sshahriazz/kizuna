//! The jump pill (docs/04 §9.6 "Jump pill"): "12 new messages", "Jump to present", or, at the
//! top, "Jump to first unread".
//!
//! A Small button, `corner-pill`, `shadow-2` instead of `shadow-button`, centred `space-4`
//! above the list's bottom edge (under its top edge for the first unread): `arrow-down` (or
//! `arrow-up`) at `size-icon-md`, then the label in `body` at the button weight with tabular
//! figures. New messages are primary (they need you); "Jump to present" is secondary.
//!
//! It is its own view over the list (§7.3 rows 32–34, Leaf cost): it fades in moving
//! `move-pill` toward its place, cross-fades its count, and fades out where it is; a pill
//! leaving takes no clicks or focus. The bottom pill follows the virtual list: it shows the
//! list's [`VirtualList::jump`] whenever the list sends `JumpChanged`, and a press calls
//! [`VirtualList::jump_to_latest`]. Its owner may say more than the list knows
//! ([`JumpPill::set_owner_offer`]: messages that came while the newest rows aren't loaded, which
//! the list never sees). The top pill is the owner's: it says whether the first
//! unread is above the screen ([`JumpPill::set_unread_above`]) and goes there on
//! [`JumpPillEvent::FirstUnread`]. Either pill pressed from the keyboard hands focus to its
//! list first (the pill goes once it has done its work), so the list's keyboard place, where
//! the owner lands, is what is heard next.
//!
//! Place it as a child of a `relative` container laid over the list.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
};

use super::count::{CountMotion, CountRule};
use super::marks::plain_count;
use crate::button::{ButtonStyle, style_layers};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::motion::{Presence, Toward, choreography};
use crate::press::{Press, Shadow, follow};
use crate::theme::Elevation;
use crate::traits::Clickable as _;
use crate::virtual_list::{Jump, VirtualList, VirtualListEvent};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What the pill offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// This many rows arrived while the reader was scrolled up: "12 new messages" (primary).
    New(usize),
    /// The reader is far from the newest rows with nothing new: "Jump to present" (secondary).
    Present,
    /// The first unread is above the screen: "Jump to first unread" (primary, at the top).
    FirstUnread,
}

impl From<Jump> for Offer {
    fn from(jump: Jump) -> Self {
        match jump {
            Jump::New(n) => Self::New(n),
            Jump::Present => Self::Present,
        }
    }
}

impl Offer {
    /// What screen readers hear, and what the pill says.
    #[must_use]
    pub fn name(self) -> SharedString {
        match self {
            Self::New(1) => SharedString::new_static("1 new message"),
            Self::New(n) => format!("{n} new messages").into(),
            Self::Present => SharedString::new_static("Jump to present"),
            Self::FirstUnread => SharedString::new_static("Jump to first unread"),
        }
    }

    const fn style(self) -> ButtonStyle {
        match self {
            Self::New(_) | Self::FirstUnread => ButtonStyle::Primary,
            Self::Present => ButtonStyle::Secondary,
        }
    }
}

/// What the top pill asks of its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpPillEvent {
    /// Go to the first unread message.
    FirstUnread,
}

/// The jump pill, a view. Make the bottom one with [`JumpPill::new`], the top one with
/// [`JumpPill::first_unread`].
pub struct JumpPill {
    list: Option<WeakEntity<VirtualList>>,
    top: bool,
    offer: Option<Offer>,
    /// What the list offers (the bottom pill).
    listed: Option<Offer>,
    /// What the owner offers instead, when it knows more than the list.
    owned: Option<Offer>,
    /// What it showed last, kept while it fades out.
    last: Offer,
    presence: Presence,
    count: CountMotion,
    focus: FocusHandle,
    _list: Option<Subscription>,
}

impl EventEmitter<JumpPillEvent> for JumpPill {}

impl Focusable for JumpPill {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl JumpPill {
    /// The bottom pill of `list`: shows what the list offers and takes the reader back down.
    pub fn new(list: &Entity<VirtualList>, cx: &mut Context<Self>) -> Self {
        let offer = list.read(cx).jump().map(Offer::from);
        let subscription = cx.subscribe(list, |this, list, event, cx| {
            if matches!(event, VirtualListEvent::JumpChanged) {
                this.listed = list.read(cx).jump().map(Offer::from);
                this.set_offer(this.owned.or(this.listed), cx);
            }
        });
        Self {
            list: Some(list.downgrade()),
            top: false,
            offer,
            listed: offer,
            owned: None,
            last: offer.unwrap_or(Offer::Present),
            // Already offering when drawn first (a restored screen): simply there.
            presence: Presence::settled(),
            count: CountMotion::new(),
            focus: cx.focus_handle().tab_stop(true),
            _list: Some(subscription),
        }
    }

    /// The top pill ("Jump to first unread") over `list`, hidden until the owner says the first
    /// unread is above the screen.
    pub fn first_unread(list: &Entity<VirtualList>, cx: &mut Context<Self>) -> Self {
        Self {
            list: Some(list.downgrade()),
            top: true,
            offer: None,
            listed: None,
            owned: None,
            last: Offer::FirstUnread,
            presence: Presence::settled(),
            count: CountMotion::new(),
            focus: cx.focus_handle().tab_stop(true),
            _list: None,
        }
    }

    /// A pill showing `offer` with no list behind it (the Gallery's pictures); pressed, it does
    /// nothing but ask for the first unread when that is what it offers.
    pub fn showing(offer: Offer, cx: &mut Context<Self>) -> Self {
        Self {
            list: None,
            top: offer == Offer::FirstUnread,
            offer: Some(offer),
            listed: Some(offer),
            owned: None,
            last: offer,
            presence: Presence::settled(),
            count: CountMotion::new(),
            focus: cx.focus_handle().tab_stop(true),
            _list: None,
        }
    }

    /// Whether the first unread is above the screen (the top pill).
    pub fn set_unread_above(&mut self, above: bool, cx: &mut Context<Self>) {
        self.set_offer(above.then_some(Offer::FirstUnread), cx);
    }

    /// The bottom pill: what its owner offers in place of the list's (`None`: the list's). A
    /// press still takes the list to its newest rows.
    pub fn set_owner_offer(&mut self, offer: Option<Offer>, cx: &mut Context<Self>) {
        self.owned = offer;
        self.set_offer(self.owned.or(self.listed), cx);
    }

    /// What it offers now (`None` while it is gone or going).
    #[must_use]
    pub const fn offer(&self) -> Option<Offer> {
        self.offer
    }

    fn set_offer(&mut self, offer: Option<Offer>, cx: &mut Context<Self>) {
        if self.offer != offer {
            self.offer = offer;
            if let Some(offer) = offer {
                self.last = offer;
            }
            cx.notify();
        }
    }

    /// Pressed: go where it says. Focus on the pill goes to the list, since the pill goes.
    fn jump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.offer else {
            return;
        };
        let list = self.list.as_ref().and_then(WeakEntity::upgrade);
        if let Some(list) = &list
            && self.focus.is_focused(window)
        {
            let handle = list.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        match (offer, list) {
            (Offer::FirstUnread, _) => cx.emit(JumpPillEvent::FirstUnread),
            (_, Some(list)) => list.update(cx, |list, cx| list.jump_to_latest(cx)),
            (_, None) => {}
        }
    }
}

/// The number, cross-fading in its place (row 33).
fn number(count: usize, motion: &CountMotion, window: &mut Window, cx: &mut App) -> AnyElement {
    let shown = u32::try_from(count).unwrap_or(u32::MAX);
    let frame = motion.sample(shown, CountRule::Pill, window, cx);
    let digits = |n: u32, opacity: f32| {
        div()
            .when(opacity < 1.0, |d| d.opacity(opacity))
            .child(plain_count(n))
    };
    div()
        .relative()
        .child(digits(frame.count, frame.opacity))
        .when_some(frame.leaving, |d, (before, opacity)| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .child(digits(before, opacity)),
            )
        })
        .into_any_element()
}

/// The label after the icon: the number then " new messages", or the offer's words.
fn label(offer: Offer, motion: &CountMotion, window: &mut Window, cx: &mut App) -> AnyElement {
    match offer {
        Offer::New(n) => {
            let rest = if n == 1 {
                " new message"
            } else {
                " new messages"
            };
            div()
                .flex()
                .child(number(n, motion, window, cx))
                .child(SharedString::new_static(rest))
                .into_any_element()
        }
        Offer::Present | Offer::FirstUnread => offer.name().into_any_element(),
    }
}

/// Where the pill sits: `space-4` from its edge, `offset` still to travel.
fn place(top: bool, offset: Pixels, theme: &Theme) -> gpui::Div {
    let edge = theme.space.s4;
    let el = div().absolute().left_0().right_0().flex().justify_center();
    if top {
        el.top(edge + offset)
    } else {
        el.bottom(edge - offset)
    }
}

impl Render for JumpPill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let toward = if self.top { Toward::Down } else { Toward::Up };
        let entrance = choreography::pill(&theme.motion, toward);
        let sample = self
            .presence
            .sample(self.offer.is_some(), &entrance.presence, window, cx);
        if !sample.should_render() {
            return div().into_any_element();
        }
        let offset = entrance
            .travel
            .map_or(Pixels::ZERO, |travel| travel.offset(&sample).y);
        let offer = self.offer.unwrap_or(self.last);
        let mut layers = style_layers(offer.style(), false, &theme);
        layers.style = layers.style.shadow(Shadow::Elevation(Elevation::Lifted));
        let press = if sample.interactive() {
            Press::default()
                .focusable(&self.focus)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.jump(window, cx)))
        } else {
            Press::default()
        };
        let looks = layers.resolve(press.status(window, cx), &theme);
        let inherited = looks.rest.content.unwrap_or(theme.colors.text_primary);
        let arrow = if self.top {
            Icon::ArrowUp
        } else {
            Icon::ArrowDown
        };
        let size = IconSize::Md.of(&theme);
        let icon = follow(
            glyph(arrow, false, size, inherited, Pose::REST, &theme),
            &looks,
            inherited,
        );
        let height = theme.size.control_sm;
        // Two pills can share a list (the bottom one and the first unread's at the top).
        let selector = if self.top {
            "jump-pill-top"
        } else {
            "jump-pill"
        };
        let button = div()
            .id(selector)
            .debug_selector(|| selector.to_owned())
            .role(Role::Button)
            .aria_label(offer.name())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s2)
            .h(height)
            .px(theme.space.s3)
            .border(theme.line.edge)
            .rounded(theme.corner.pill.radius(height))
            .type_style(&theme.text.body_button.tabular())
            .whitespace_nowrap()
            .child(icon)
            .child(label(offer, &self.count, window, cx));
        // Floating over the list: the rows under it don't take the hover (or a press), but the
        // wheel still scrolls the list.
        let button = press
            .wire(button, &layers, window, cx)
            .block_mouse_except_scroll();
        place(self.top, offset, &theme)
            .when(sample.opacity() < 1.0, |d| d.opacity(sample.opacity()))
            .child(button)
            .into_any_element()
    }
}

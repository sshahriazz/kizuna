//! One toast's card (docs/04 §9.9 *Toast*): the overlay surface (or a status's `-bg` with its
//! `-border` edge, a `line-tone` bar in its `-solid` inside the left edge and its icon at
//! `size-icon-md` in its `-text`), `radius-toast`, `shadow-3`, padded `space-3` × `space-4`;
//! the message in `body` `text-primary`, wrapping; an optional Small soft action; an `x` icon
//! button at `size-tool`. With a title, the title in `strong` over two lines of the message in
//! `text-secondary`, what stands before them, and the buttons under both. A live card is a live region: a status read politely, or an alert
//! (an error) read at once.

use gpui::{
    AnyElement, Div, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use super::content::{Run, ToastTone};
use crate::Theme;
use crate::TypographyExt as _;
use crate::icon::{IconSize, icon};
use crate::overlay::Kind;
use crate::overlay::surface::edge;
use crate::press::{Politeness, live};
use crate::text::{secondary, strong};

/// The words, and what stands before them.
pub(super) struct Say {
    pub title: Option<SharedString>,
    pub message: SharedString,
    pub leading: Option<AnyElement>,
    /// A click on them.
    pub open: Option<Run>,
}

impl Say {
    /// Only a message, as most toasts are.
    pub(super) const fn message(message: SharedString) -> Self {
        Self {
            title: None,
            message,
            leading: None,
            open: None,
        }
    }

    /// What a screen reader hears.
    fn heard(&self) -> SharedString {
        match &self.title {
            Some(title) => format!("{title}: {}", self.message).into(),
            None => self.message.clone(),
        }
    }

    /// The words and what stands before them, one press target when they open something.
    fn draw(self, theme: &Theme) -> AnyElement {
        let words = div().flex_1().min_w_0();
        let words = match self.title {
            Some(title) => words
                .flex()
                .flex_col()
                .gap(theme.space.s0_5)
                .child(strong(title).truncate())
                .child(secondary(self.message).clamp(WORDS_LINES)),
            None => words
                .type_style(&theme.text.body)
                .text_color(theme.colors.text_primary)
                .child(self.message),
        };
        let row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_start()
            .gap(theme.space.s3)
            .children(self.leading.map(|l| div().flex_none().child(l)))
            .child(words);
        match self.open {
            Some(open) => row
                .id("toast-open")
                .debug_selector(|| "toast-open".into())
                .cursor_pointer()
                .on_click(move |_, window, cx| open(window, cx))
                .into_any_element(),
            None => row.into_any_element(),
        }
    }
}

/// The most lines of a titled toast's words.
const WORDS_LINES: usize = 2;

/// What a card shows.
pub(super) struct Card {
    pub id: ElementId,
    pub say: Say,
    pub tone: ToastTone,
    /// Its second, quieter action (a Small ghost button), beside the first.
    pub other: Option<AnyElement>,
    /// Its action (a Small soft button, `on_tone` on a status fill).
    pub action: Option<AnyElement>,
    /// Its × (an icon button at `size-tool`).
    pub close: AnyElement,
    /// A live region (a held still in the Gallery isn't).
    pub live: bool,
}

/// The card.
pub(super) fn card(c: Card, theme: &Theme) -> Stateful<Div> {
    let colors = &theme.colors;
    let toned = c.tone.tone().map(|t| *theme.tone(t));
    let (fill, line) = match &toned {
        Some(t) => (t.bg, t.border),
        None => (colors.bg_overlay, edge(Kind::Toast, theme)),
    };
    let radius = theme.radius.toast;
    let bar = toned.map(|t| {
        div()
            .absolute()
            .left_0()
            .top(radius)
            .bottom(radius)
            .w(theme.line.tone)
            .bg(t.solid)
    });
    let glyph = c.tone.icon().map(|(glyph, colour)| {
        div()
            .flex_none()
            .child(icon(glyph).icon_size(IconSize::Md).color(colour))
    });
    let heard = c.say.heard();
    // Under a title the buttons have a row of their own; else the action sits by the message.
    let (beside, under) = if c.say.title.is_some() {
        let under = (c.action.is_some() || c.other.is_some()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(theme.space.s2)
                .children(c.other)
                .children(c.action)
        });
        (None, under)
    } else {
        (c.action, None)
    };
    let top = div()
        .w_full()
        .flex()
        .items_start()
        .gap(theme.space.s3)
        .children(glyph)
        .child(c.say.draw(theme))
        .children(beside.map(|a| div().flex_none().child(a)))
        .child(div().flex_none().child(c.close));
    let role = c.tone.role();
    let el = div()
        .id(c.id)
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(theme.space.s2)
        .py(theme.space.s3)
        .px(theme.space.s4)
        .rounded(radius)
        .bg(fill)
        .border(theme.line.edge)
        .border_color(line)
        .shadow(theme.elevation(Kind::Toast.elevation()).to_vec())
        .children(bar)
        .child(top)
        .children(under)
        .role(role)
        .aria_label(heard);
    if c.live {
        live(el, c.tone.politeness())
    } else {
        el
    }
}

impl ToastTone {
    /// What screen readers hear it as: an error is an alert, the rest a status.
    pub(super) const fn role(self) -> Role {
        match self {
            Self::Danger => Role::Alert,
            _ => Role::Status,
        }
    }

    /// How a live card is read out: an error at once, the rest politely.
    pub(super) const fn politeness(self) -> Politeness {
        match self {
            Self::Danger => Politeness::Assertive,
            _ => Politeness::Polite,
        }
    }
}

//! People (docs/04 §9.7): the avatar, its presence mark, the avatar stack, the avatar button,
//! and the workspace tile on the rail (§9.5).
//!
//! An **avatar** ([`avatar`]) is a face `size-avatar-16` to `size-avatar-96` (or the density
//! sizes `size-avatar-row` and `size-avatar-message`), shaped by `corner-avatar`, with a
//! `line-avatar` outline in `border-strong` inside the size where the identity has one (from 24
//! px up; never in a stack). It shows the person's picture, or their initials (one below 28 px,
//! otherwise the first and last words') in the identity's initials face, `text-on-avatar`, on
//! their person hue ([`Hue`]: the colour they chose, else `avatar-1` … `avatar-16` by a stable
//! hash of the account ID, or `avatar-self` for you). While a picture loads, the pulsing `bg-control` block in the
//! avatar's shape, from the first frame; if it fails, the initials.
//!
//! **Cheap in long lists.** A [`Person`] is worked out once, when the caller learns of them
//! (initials, hue); an avatar clones its shared parts and allocates no text, except the
//! accessible name of a named avatar with a presence. **Everywhere the same face** (G39): what
//! the app's people book knows of the person (the colour they chose, their uploaded picture)
//! is added as the avatar draws ([`set_people_book`], [`dressed`]), so a screen needs only the
//! id and name it has. Pictures go through the app's picture
//! cache ([`crate::media`]): each avatar size decodes its own, off the main thread, at its side
//! in device pixels; the kit never fetches a URL.
//!
//! **Screen readers** hear "name, presence" (an image), unless the name is already beside the
//! avatar: then [`Avatar::decorative`] hides it.
//!
//! The rest of the family: the presence mark ([`presence_mark`]), the avatar stack
//! ([`avatar_stack`]), the avatar button ([`avatar_button`]) and the rail's tiles
//! ([`rail_tile`]) and separator ([`rail_separator`]), each in its own file.

mod book;
mod button;
mod ground;
mod hue;
mod person;
mod presence;
pub(crate) mod preview;
mod preview_tile;
mod separator;
mod size;
mod stack;
mod tile;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};

pub use book::{Known, PeopleBook, dressed, set_people_book};
pub use button::{AvatarButton, avatar_button};
pub use ground::Ground;
pub use hue::Hue;
pub use person::{Person, initials};
pub use presence::{Presence, PresenceMark, presence_mark};
pub use separator::rail_separator;
pub use size::{AvatarSize, presence_for, presence_hang};
pub use stack::{AvatarStack, FACES, avatar_stack};
pub use tile::{RailTile, TileKind, rail_tile};

use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// An avatar. Build it with [`avatar`].
#[derive(IntoElement)]
pub struct Avatar {
    id: ElementId,
    person: Person,
    size: AvatarSize,
    presence: Option<Presence>,
    ground: Ground,
    in_row: bool,
    stacked: bool,
    decorative: bool,
}

/// `person`'s avatar at `size-avatar-32`, with element `id`, heard as their name.
#[must_use]
pub fn avatar(id: impl Into<ElementId>, person: &Person) -> Avatar {
    Avatar {
        id: id.into(),
        person: person.clone(),
        size: AvatarSize::default(),
        presence: None,
        ground: Ground::default(),
        in_row: false,
        stacked: false,
        decorative: false,
    }
}

impl Avatar {
    /// Drawn at `size`.
    #[must_use]
    pub const fn avatar_size(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// With `presence`'s mark at the bottom-right, and its word in the accessible name.
    #[must_use]
    pub const fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// The surface it sits on: the presence mark's ring is cut in its colour.
    #[must_use]
    pub const fn on(mut self, ground: Ground) -> Self {
        self.ground = ground;
        self
    }

    /// Inside a row (or a button) that takes the pointer: the ring follows its hover and pressed
    /// layers, so a hovered or pressed row keeps a clean cut.
    #[must_use]
    pub const fn in_row(mut self) -> Self {
        self.in_row = true;
        self
    }

    /// Only decorates: the name is already beside it (a DM row, a message), so screen readers
    /// skip it.
    #[must_use]
    pub const fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }

    /// A face in a stack: no outline (the stack's ring stands for it), no presence.
    #[must_use]
    pub(crate) const fn stacked(mut self) -> Self {
        self.stacked = true;
        self.presence = None;
        self
    }
}

/// The face alone: the picture, or the initials on the person's hue; `side` across, with the
/// `line-avatar` outline (`outline`, where the size and identity have one) over either.
fn face(
    person: &Person,
    size: AvatarSize,
    side: Pixels,
    outline: bool,
    theme: &Theme,
) -> AnyElement {
    let radius = theme.corner.avatar.radius(side);
    let edge = outline.then(|| size.outline(theme)).flatten();
    let strong = theme.colors.border_strong;
    let text = person.initials(size.two_initials(theme)).clone();
    let style = theme.initials_style(side);
    let (fill, ink) = (person.hue().fill(theme), person.hue().ink(theme));
    let initials = move || -> Div {
        shape(side, radius)
            .bg(fill)
            .flex()
            .items_center()
            .justify_center()
            .type_style(&style)
            .text_color(ink)
            .whitespace_nowrap()
            .child(text.clone())
    };
    // A picture that can't be read yet (its link isn't known) is the initials until it can.
    let Some(source) = person.picture_source().filter(|s| s.ready()) else {
        // One box: GPUI paints a box's border over its children, so the outline is its own.
        return initials()
            .when_some(edge, |d, w| d.border(w).border_color(strong))
            .into_any_element();
    };
    // Decoded at this avatar's side; the initials if it fails. While it loads: its block at once
    // (§9.7), or the initials still, if they stood there until it could be read.
    let failed = initials.clone();
    let picture = crate::media::picture("picture", source, gpui::size(side, side))
        .rounded(radius)
        .fallback(move |_, _| failed().into_any_element());
    let picture = if source.gated() {
        picture.while_loading(move || initials().into_any_element())
    } else {
        picture.block_at_once()
    };
    // The outline lies over the picture (or what stands for it), inside its size.
    div()
        .relative()
        .flex_none()
        .size(side)
        .child(picture)
        .when_some(edge, |d, w| d.child(outline_ring(side, radius, w, strong)))
        .into_any_element()
}

/// The `line-avatar` outline, `width` wide in `color`, laid over a face `side` across.
fn outline_ring(side: Pixels, radius: Pixels, width: Pixels, color: gpui::Hsla) -> Div {
    shape(side, radius)
        .absolute()
        .top_0()
        .left_0()
        .border(width)
        .border_color(color)
}

/// A box `side` across with the avatar's corner.
fn shape(side: Pixels, radius: Pixels) -> Div {
    div().flex_none().size(side).rounded(radius)
}

impl RenderOnce for Avatar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // What the app's people book knows of them (their colour, their picture) is added here,
        // so every screen's avatar shows it (G39).
        let dressed = book::dressed(&self.person, cx);
        let person = dressed.as_ref().unwrap_or(&self.person);
        let theme = cx.theme();
        let side = self.size.of(theme);
        let el = div()
            .id(self.id)
            .relative()
            .flex_none()
            .size(side)
            .child(face(person, self.size, side, !self.stacked, theme));
        let el = match self.presence {
            Some(presence) => {
                let mark = self.size.presence(theme);
                // Out on the corner (`presence_hang`), its ring around it, clear of the face.
                let out = -(mark.ring + presence_hang(mark));
                el.child(
                    presence::ringed("presence", presence, mark, self.ground, self.in_row, theme)
                        .absolute()
                        .right(out)
                        .bottom(out),
                )
            }
            None => el,
        };
        if self.decorative {
            return el;
        }
        let name: SharedString = match self.presence {
            Some(presence) => format!("{}, {}", self.person.name(), presence.spoken()).into(),
            None => self.person.name().clone(),
        };
        el.role(Role::Image).aria_label(name)
    }
}

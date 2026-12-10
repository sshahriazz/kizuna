//! The workspace rail's tiles (docs/04 §9.5 "Workspace rail"). The rail places them, its pills
//! beside them (K17's [`rail_pill`](crate::list_item::rail_pill)) and the separator below the DM
//! tile ([`rail_separator`](super::rail_separator), `separator.rs`); a tile is one button.
//!
//! - **Workspace** ([`TileKind::Workspace`]): `size-rail-tile`, `corner-tile`, with a
//!   `line-avatar` outline in `border-strong` where the identity has one: the workspace's
//!   picture, or its two initials in the tile-monogram face (in the title fallback where that
//!   face lacks a character) at the tile size factor, `text-on-avatar` on its hue (a [`Person`]
//!   holds a workspace's name, initials, hue and picture as it does a person's). Selected, a tile
//!   of initials turns `accent-solid` with `text-on-accent`; a picture stays as it is. Its hue
//!   lies under a picture (drawn through [`crate::media`] at the size inside the outline), so a
//!   picture still loading shows the workspace's colour, then past `delay-pending` the pulsing
//!   block (§9.5 says nothing of loading, so a picture's own rule holds).
//! - **Direct messages** and **Discover**: `dm` or `compass` at `size-icon-lg`, `text-secondary`
//!   on no fill (the rail's own colour, so the sticker shadow doesn't show through), with a
//!   `line-strong` edge in `border-strong`.
//! - **Add**: no fill, a dashed `line-strong` edge in `border-strong`, `plus` in
//!   `text-secondary`, and no sticker.
//! - **Badge** ([`RailTile::mentions`]): K17's count badge over the tile's bottom-right corner,
//!   in a `line-badge-ring` ring of `bg-rail`.
//!
//! **States** (§10.3; contrast decides, owner, 2026-12-10). The DM, Discover and Add tiles lay
//! `bg-hover` on the tile under the pointer and `bg-pressed` pressed, their glyph `text-primary`.
//! A workspace tile takes no layer: over its hue or the accent, a layer drops the initials under
//! their minimum (high-contrast dark; Sumi light when selected), so pressing only flattens its
//! sticker (`shadow-sticker` to `shadow-pressed`). The keyboard's ring is drawn inside every
//! tile, over a picture too. Screen readers hear a button named after the workspace and what
//! waits in it ("Acme, 3 mentions"), selected when it is the open one. The tooltip with the
//! name and unread state is K16's; the rail's roving focus (↑ ↓) gives each tile its handle.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, size,
};

use super::Person;
use crate::icon::{Icon, IconSize, glyph};
use crate::list_item::count_badge;
use crate::media::{self, MediaSource};
use crate::motion::icon::Pose;
use crate::press::{self, Held, Layers, Looks, Paint, Press, Shadow, follow, picture};
use crate::traits::{Clickable, Selectable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a rail tile stands for.
#[derive(Debug, Clone)]
pub enum TileKind {
    /// A workspace: its picture, or its initials on its hue.
    Workspace(Person),
    /// Direct messages, at the top of the rail.
    DirectMessages,
    /// Discover, to find workspaces to join.
    Discover,
    /// Add a workspace, at the foot of the rail.
    Add,
}

impl TileKind {
    /// The glyph a tile without a face shows.
    const fn glyph(&self) -> Option<Icon> {
        match self {
            Self::Workspace(_) => None,
            Self::DirectMessages => Some(Icon::Dm),
            Self::Discover => Some(Icon::Compass),
            Self::Add => Some(Icon::Plus),
        }
    }

    /// What it is called when nothing else names it.
    fn name(&self) -> SharedString {
        match self {
            Self::Workspace(workspace) => workspace.name().clone(),
            Self::DirectMessages => SharedString::new_static("Direct messages"),
            Self::Discover => SharedString::new_static("Discover"),
            Self::Add => SharedString::new_static("Add a workspace"),
        }
    }
}

/// A tile on the workspace rail. Build it with [`rail_tile`].
#[derive(IntoElement)]
pub struct RailTile {
    id: ElementId,
    kind: TileKind,
    mentions: u32,
    unread: bool,
    label: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
    held: Option<Held>,
}

/// A `kind` tile with element `id`. Give it its count with [`RailTile::mentions`], its Tab stop
/// (the rail's roving handle) with [`RailTile::focusable`], and what a press does with
/// [`Clickable::on_click`].
#[must_use]
pub fn rail_tile(id: impl Into<ElementId>, kind: TileKind) -> RailTile {
    RailTile {
        id: id.into(),
        kind,
        mentions: 0,
        unread: false,
        label: None,
        focus: None,
        press: Press::default(),
        held: None,
    }
}

impl RailTile {
    /// What waits on you there, as a count badge over its corner: mentions on a workspace's
    /// tile, conversations with something new on the DM tile. None at 0.
    #[must_use]
    pub const fn mentions(mut self, count: u32) -> Self {
        self.mentions = count;
        self
    }

    /// Something unread there (the rail draws the unread pill; the tile's name says it).
    #[must_use]
    pub const fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    /// Named `label` instead of the workspace's name or the tile's own ("Add a workspace").
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A Tab stop through `focus` (the rail's roving handle), ringed inside while focus came
    /// from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self.press = self.press.focusable(focus);
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// Its accessible name: the workspace (or the tile), then what waits there, with the exact
    /// count, grouped ("Acme, 3 mentions", "Direct messages, 2 unread", "Acme, unread").
    fn spoken(&self) -> SharedString {
        let base = self.label.clone().unwrap_or_else(|| self.kind.name());
        let n = crate::text::grouped(self.mentions as usize);
        let waiting = match (&self.kind, self.mentions) {
            (_, 0) => self.unread.then(|| "unread".to_owned()),
            (TileKind::DirectMessages, _) => Some(format!("{n} unread")),
            (_, 1) => Some("1 mention".to_owned()),
            _ => Some(format!("{n} mentions")),
        };
        match waiting {
            Some(waiting) => format!("{base}, {waiting}").into(),
            None => base,
        }
    }
}

impl Selectable for RailTile {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

impl Clickable for RailTile {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

/// A tile's layers. A workspace's: its hue (`accent-solid` selected, unless it shows a
/// picture), its sticker, no state layer, and a flat shadow pressed. The DM and Discover tiles':
/// the rail's colour with an edge and the sticker, `bg-hover` and `bg-pressed` with their glyph
/// `text-primary`. The add tile's: the same layers with no fill or sticker of its own.
pub(super) fn layers(kind: &TileKind, selected: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let glyph_tile = |rest: Paint| Layers {
        style: rest.content(c.text_secondary),
        value: Paint::CLEAR,
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
        pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
        disabled: Paint::CLEAR,
    };
    match kind {
        TileKind::Workspace(workspace) => Layers {
            style: Paint::CLEAR
                .fill(workspace.hue().fill(theme))
                .edge(c.border_strong)
                .content(c.text_on_avatar)
                .shadow(Shadow::Sticker),
            value: if selected && workspace.picture_source().is_none() {
                Paint::CLEAR.fill(c.accent_solid).content(c.text_on_accent)
            } else {
                Paint::CLEAR
            },
            hover: Paint::CLEAR,
            pressed: Paint::CLEAR.shadow(Shadow::Pressed),
            disabled: Paint::CLEAR,
        },
        TileKind::DirectMessages | TileKind::Discover => glyph_tile(
            Paint::CLEAR
                .fill(c.bg_rail)
                .edge(c.border_strong)
                .shadow(Shadow::Sticker),
        ),
        TileKind::Add => glyph_tile(Paint::CLEAR.edge(c.border_strong)),
    }
}

/// The width of a tile's edge: the `line-avatar` outline (none where the identity has none),
/// or the glyph tiles' `line-strong`.
const fn edge_width(kind: &TileKind, theme: &Theme) -> Pixels {
    match kind {
        TileKind::Workspace(_) => theme.line.avatar,
        _ => theme.line.strong,
    }
}

/// A workspace's two initials, in the tile-monogram face at the tile's size factor (the title
/// fallback where the face lacks a character), in the tile's content colour.
fn monogram(workspace: &Person, side: Pixels, theme: &Theme) -> Div {
    let text = workspace.initials(true).clone();
    let style = theme.tile_monogram_style(side);
    let style = style.for_title(&text, &theme.title_fallback);
    div().type_style(&style).whitespace_nowrap().child(text)
}

/// A workspace's picture filling the tile inside its outline, over its hue; its initials if it
/// fails. While it loads the hue shows, then past `delay-pending` the pulsing block.
fn picture_face(
    workspace: &Person,
    source: &MediaSource,
    side: Pixels,
    radius: Pixels,
    theme: &Theme,
) -> AnyElement {
    let text = workspace.initials(true).clone();
    let style = theme
        .tile_monogram_style(side)
        .for_title(&text, &theme.title_fallback)
        .into_owned();
    let fallback = move |_: &mut Window, _: &mut App| {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .type_style(&style)
            .whitespace_nowrap()
            .child(text)
            .into_any_element()
    };
    // Inside the outline, whose width the box's border takes: decoded at that size.
    let line = theme.line.avatar;
    let inner = (side - line * 2.).max(Pixels::ZERO);
    media::picture("picture", source, size(inner, inner))
        .rounded((radius - line).max(Pixels::ZERO))
        .fallback(fallback)
        .into_any_element()
}

/// The count badge over the tile's bottom-right corner, in its `bg-rail` ring.
fn badge(count: u32, theme: &Theme) -> Div {
    let ring = theme.line.badge_ring;
    let outer = theme.size.badge + ring * 2.;
    div()
        .absolute()
        .right(-ring)
        .bottom(-ring)
        .flex()
        .p(ring)
        .rounded(theme.corner.badge.radius(outer))
        .bg(theme.colors.bg_rail)
        .child(count_badge(count))
}

/// The keyboard's ring laid over a picture (the tile's own ring is drawn under its children).
fn ring_over(radius: Pixels, theme: &Theme) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .shadow(theme.shadow.ring_focus.clone())
}

impl RenderOnce for RailTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let selected = self.press.is_selected();
        let layers = layers(&self.kind, selected, &theme);
        let side = theme.size.rail_tile;
        let radius = theme.corner.tile.radius(side);
        let name = self.spoken();
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(radius)
            .border(edge_width(&self.kind, &theme))
            .when(matches!(self.kind, TileKind::Add), |el| el.border_dashed());
        let inherited = window.text_style().color;
        let (el, looks) = match self.held {
            Some(held) => {
                let (el, look) = picture(el, &name, &layers, held, false, &theme);
                let still = Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, still)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                (el.role(Role::Button).aria_label(name), looks)
            }
        };
        let (face, over_picture): (AnyElement, bool) = match &self.kind {
            TileKind::Workspace(workspace) => match workspace.picture_source() {
                Some(source) => (picture_face(workspace, source, side, radius, &theme), true),
                None => (monogram(workspace, side, &theme).into_any_element(), false),
            },
            kind => {
                let icon = kind.glyph().unwrap_or(Icon::Plus);
                let size = IconSize::Lg.of(&theme);
                let svg = glyph(icon, false, size, inherited, Pose::REST, &theme);
                (follow(svg, &looks, inherited).into_any_element(), false)
            }
        };
        let ringed = over_picture
            && match self.held {
                Some(held) => held == Held::Focus,
                None => press::ring_shown(self.focus.as_ref(), window),
            };
        let el = el
            .child(face)
            .when(ringed, |el| el.child(ring_over(radius, &theme)))
            .when(self.mentions > 0, |el| {
                el.child(badge(self.mentions, &theme))
            });
        if self.held.is_some() {
            return el.into_any_element();
        }
        self.press.wire(el, &layers, window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    fn themes() -> impl Iterator<Item = Theme> {
        Identity::ALL.into_iter().flat_map(|identity| {
            Variant::ALL
                .into_iter()
                .map(move |v| Theme::new(identity, v, Density::Comfortable, 1.0))
        })
    }

    fn acme() -> TileKind {
        TileKind::Workspace(Person::new("ws-acme", "Acme Studio"))
    }

    #[test]
    fn a_workspace_tile_takes_no_layer_and_only_flattens_when_pressed() {
        for theme in themes() {
            let c = &theme.colors;
            let kind = acme();
            let looks = layers(&kind, false, &theme).resolve(Status::Ready, &theme);
            let TileKind::Workspace(acme) = &kind else {
                unreachable!("a workspace")
            };
            assert_eq!(looks.rest.fill, Some(acme.hue().fill(&theme)));
            assert_eq!(looks.rest.content, Some(c.text_on_avatar));
            assert_eq!(looks.rest.shadow, Shadow::Sticker);
            let hover = looks.hover.unwrap_or_default();
            assert_eq!(
                hover.fill, looks.rest.fill,
                "no hover layer (contrast decides)"
            );
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(pressed.fill, looks.rest.fill, "no pressed layer");
            assert_eq!(pressed.shadow, Shadow::Pressed, "the sticker flattens");
            let chosen = layers(&kind, true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(chosen.rest.fill, Some(c.accent_solid));
            assert_eq!(chosen.rest.content, Some(c.text_on_accent));
        }
    }

    #[test]
    fn a_selected_picture_stays_as_it_is() {
        let theme = Theme::new(Identity::Washi, Variant::Dark, Density::Compact, 1.0);
        let pictured = TileKind::Workspace(
            Person::new("ws", "Kizuna Core").picture(MediaSource::bytes("a.png", [0_u8; 0])),
        );
        let looks = layers(&pictured, true, &theme).resolve(Status::Ready, &theme);
        let TileKind::Workspace(ws) = &pictured else {
            unreachable!("a workspace")
        };
        assert_eq!(
            looks.rest.fill,
            Some(ws.hue().fill(&theme)),
            "its hue, under it"
        );
    }

    #[test]
    fn glyph_tiles_lay_the_state_layer_and_turn_their_glyph_primary() {
        for theme in themes() {
            let c = &theme.colors;
            for kind in [TileKind::DirectMessages, TileKind::Discover, TileKind::Add] {
                let looks = layers(&kind, false, &theme).resolve(Status::Ready, &theme);
                assert_eq!(looks.rest.content, Some(c.text_secondary), "{kind:?}");
                assert_eq!(looks.rest.edge, Some(c.border_strong), "{kind:?}");
                let hover = looks.hover.unwrap_or_default();
                assert_eq!(hover.content, Some(c.text_primary), "{kind:?}");
                let pressed = looks.pressed.unwrap_or_default();
                assert_eq!(pressed.content, Some(c.text_primary), "{kind:?}: as hover");
                assert_ne!(pressed.fill, looks.rest.fill, "{kind:?}: the pressed layer");
            }
            let add = layers(&TileKind::Add, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(add.rest.fill, None, "the add tile has no fill");
            assert_eq!(add.rest.shadow, Shadow::None, "nor a sticker");
            let dm = layers(&TileKind::DirectMessages, false, &theme);
            assert_eq!(dm.style.fill, Some(c.bg_rail), "the rail's own colour");
            assert_eq!(dm.style.shadow, Some(Shadow::Sticker));
        }
    }

    #[test]
    fn a_tile_is_named_with_what_waits_there() {
        let spoken = |tile: RailTile| tile.spoken().to_string();
        assert_eq!(spoken(rail_tile("a", acme())), "Acme Studio");
        assert_eq!(
            spoken(rail_tile("a", acme()).unread(true)),
            "Acme Studio, unread"
        );
        assert_eq!(
            spoken(rail_tile("a", acme()).mentions(1).unread(true)),
            "Acme Studio, 1 mention"
        );
        assert_eq!(
            spoken(rail_tile("a", acme()).mentions(120)),
            "Acme Studio, 120 mentions",
            "the exact count, though the badge says 99+"
        );
        assert_eq!(
            spoken(rail_tile("a", acme()).mentions(1_204)),
            "Acme Studio, 1,204 mentions"
        );
        assert_eq!(
            spoken(rail_tile("dm", TileKind::DirectMessages).mentions(2)),
            "Direct messages, 2 unread"
        );
        assert_eq!(spoken(rail_tile("add", TileKind::Add)), "Add a workspace");
        assert_eq!(
            spoken(rail_tile("x", TileKind::Discover).label("Find workspaces")),
            "Find workspaces"
        );
    }
}

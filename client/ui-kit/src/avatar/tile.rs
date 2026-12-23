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
//! - **Decorative** ([`RailTile::decorative`]): a workspace's tile at rest beside its name, off
//!   the rail (an invite's card, §9.11): no button, no tooltip, nothing heard.
//! - **Badge** ([`RailTile::mentions`]): K17's count badge over the tile's bottom-right corner,
//!   in a `line-badge-ring` ring of `bg-rail`, drawn over the tile's outline (beside the tile's
//!   box, which paints its edge over its own children). With the caller's motion
//!   ([`RailTile::mentions_motion`]) it fades in and out with its ring (row 48) and its number
//!   cross-fades (row 49).
//!
//! **States** (§10.3; contrast decides, owner, 2026-12-10). The DM, Discover and Add tiles lay
//! `bg-hover` on the tile under the pointer and `bg-pressed` pressed, their glyph `text-primary`.
//! A workspace tile takes no layer: over its hue or the accent, a layer drops the initials under
//! their minimum (high-contrast dark; Sumi light when selected), so pressing only flattens its
//! sticker (`shadow-sticker` to `shadow-pressed`). The keyboard's ring is drawn inside every
//! tile, over a picture too. Screen readers hear a button named after the workspace and what
//! waits in it ("Acme, 3 mentions"), selected when it is the open one; a workspace's tile on
//! the rail is an option of their list instead ([`RailTile::option`]), heard with its place in
//! it. Its tooltip, to its right (on its left at the window's edge), says the same (§9.5: under
//! the pointer after `delay-tooltip`, at once with keyboard focus, §9.9). The rail's roving
//! focus (↑ ↓) gives each tile its handle.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, size,
};

use super::Person;
use crate::icon::{Icon, IconSize, glyph};
use crate::list_item::{CountFrame, CountMotion, CountRule, count_badge};
use crate::media::{self, MediaSource};
use crate::motion::icon::Pose;
use crate::overlay::{Side, tip, tooltip};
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
    mentions_motion: Option<CountMotion>,
    unread: bool,
    label: Option<SharedString>,
    expanded: Option<bool>,
    description: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
    held: Option<Held>,
    decorative: bool,
    /// An option of the rail's list of workspaces: its place and how many there are.
    option: Option<(usize, usize)>,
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
        mentions_motion: None,
        unread: false,
        label: None,
        expanded: None,
        description: None,
        focus: None,
        press: Press::default(),
        held: None,
        decorative: false,
        option: None,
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

    /// The badge's motion (rows 48–49), the caller's, kept with the rail's workspace: badge
    /// and ring fade in and out, the number cross-fades.
    #[must_use]
    pub fn mentions_motion(mut self, motion: &CountMotion) -> Self {
        self.mentions_motion = Some(motion.clone());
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

    /// It also shows or hides something (a button tile and the sidebar over a compact
    /// window's main pane): screen readers hear it expanded while that shows. An option of the
    /// rail's list can't be expanded in ARIA: say what pressing it does with
    /// [`RailTile::description`] instead.
    #[must_use]
    pub const fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// What screen readers hear after its name and state ("Shows the sidebar").
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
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

    /// One of the rail's workspaces, the `place`-th (from 0) of `count`: heard as an option of
    /// their list ("Acme, 3 mentions, selected, 2 of 4"), not a button.
    #[must_use]
    pub const fn option(mut self, place: usize, count: usize) -> Self {
        self.option = Some((place, count));
        self
    }

    /// A still tile beside the workspace's name (an invite's card, docs/04 §9.11): at rest,
    /// no button, no tooltip, nothing heard (the name beside it says it).
    #[must_use]
    pub const fn decorative(mut self) -> Self {
        self.decorative = true;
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
                .content(workspace.hue().ink(theme))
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

/// The count badge over the tile's bottom-right corner, in its `bg-rail` ring, drawing
/// `frame`: the ring fades with the badge, and the number cross-fades inside it.
fn badge(frame: CountFrame, theme: &Theme) -> Div {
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
        .when(frame.shown < 1.0, |el| el.opacity(frame.shown))
        .child(count_badge(frame.count).frame(CountFrame {
            shown: 1.0,
            ..frame
        }))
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
        // Its name and what waits there, to its right (§9.5).
        let says = tip(name.clone()).side(Side::AfterCentred);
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
            None if self.decorative => {
                let looks = layers.resolve(press::Status::Ready, &theme);
                (press::still(el, &looks.rest, &theme), looks)
            }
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
                let el = match self.option {
                    Some((place, count)) => el
                        .role(Role::ListBoxOption)
                        .aria_position_in_set(place + 1)
                        .aria_size_of_set(count),
                    None => el.role(Role::Button),
                };
                let el = el.aria_label(name);
                // `aria-expanded` is a button's, not an option's (ARIA 1.2).
                let el = match (self.expanded, self.option) {
                    (Some(expanded), None) => el.aria_expanded(expanded),
                    _ => el,
                };
                let el = match self.description.clone() {
                    Some(description) => el.aria_description(description),
                    None => el,
                };
                (el, looks)
            }
        };
        let (face, over_picture): (AnyElement, bool) = match &self.kind {
            // A picture that can't be read yet is the monogram until it can.
            TileKind::Workspace(workspace) => {
                match workspace.picture_source().filter(|s| s.ready()) {
                    Some(source) => (picture_face(workspace, source, side, radius, &theme), true),
                    None => (monogram(workspace, side, &theme).into_any_element(), false),
                }
            }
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
                None => press::ring_shown(self.focus.as_ref(), window, cx),
            };
        let frame = match (&self.mentions_motion, self.held) {
            (Some(motion), None) => motion.sample(self.mentions, CountRule::Badge, window, cx),
            _ => CountFrame::still(self.mentions),
        };
        let el = el
            .child(face)
            .when(ringed, |el| el.child(ring_over(radius, &theme)));
        let el = if self.held.is_some() || self.decorative {
            el.into_any_element()
        } else {
            let el = self.press.wire(el, &layers, window, cx);
            tooltip(el, &self.id, self.focus.as_ref(), says, window, cx).into_any_element()
        };
        // The badge beside the tile, not inside it: a box paints its edge over its children,
        // so inside, the tile's outline crossed the badge. It takes no pointer, so a press on
        // it presses the tile under it.
        div()
            .relative()
            .flex_none()
            .size(side)
            .child(el)
            .when(frame.shown > 0.0, |el| el.child(badge(frame, &theme)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;

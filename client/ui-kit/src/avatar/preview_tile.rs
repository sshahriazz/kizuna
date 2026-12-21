//! The Gallery page of the rail's tiles (docs/04 §9.5): on a strip of the rail's colour, the
//! DM tile with its badge, the separator, workspaces at rest, selected, unread and with a
//! picture (and one whose picture fails), Discover and Add; then hover, pressed and focus held
//! still, and a badge past 99.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FocusHandle, IntoElement, ParentElement as _, Styled as _, Window, div,
};

use super::preview::{broken, logo};
use super::{Hue, Person, RailTile, TileKind, rail_separator, rail_tile};
use crate::button::preview::{row, stops};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Selectable as _};
use crate::{ActiveTheme as _, Theme};

/// Live Tab stops on the page: one per tile on the live strip.
const TILE_STOPS: usize = 7;

/// A column of tiles (and the separator) on the rail's colour, `rail-gap` apart, as the rail
/// lays them.
fn strip(tiles: impl IntoIterator<Item = AnyElement>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.space.rail_gap)
        .p(theme.space.s3)
        .rounded(theme.radius.md)
        .bg(theme.colors.bg_rail)
        .children(tiles)
}

/// A row of tiles on the rail's colour (the held states side by side).
fn band(tiles: impl IntoIterator<Item = RailTile>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme.space.s4)
        .p(theme.space.s3)
        .rounded(theme.radius.md)
        .bg(theme.colors.bg_rail)
        .children(tiles)
}

/// Made-up workspaces.
fn workspace(id: &str, name: &str, hue: u8) -> TileKind {
    TileKind::Workspace(Person::new(id, name).in_hue(Hue::Slot(hue)))
}

/// The next Tab stop (the page counts them, so there is always one).
fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

impl Component for RailTile {
    const NAME: &'static str = "Rail tile";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A tile on the workspace rail (docs/04 §9.5): a \
        workspace's picture or initials on its hue, or the Direct messages, Discover and Add \
        tiles, with the count of what waits there over its corner. A workspace tile takes no \
        hover or pressed layer: pressing flattens its sticker. A tooltip to its right (on its \
        left at the window's edge) gives its name and unread state.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("rail-tile-focus", TILE_STOPS, window, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let pictured = TileKind::Workspace(Person::new("ws-north", "North Star").picture(logo()));
        let failed = TileKind::Workspace(Person::new("ws-lost", "Lost Signal").picture(broken()));
        let kinds = [
            (TileKind::DirectMessages, 2, false, false),
            (workspace("ws-acme", "Acme Studio", 0), 3, false, false),
            (workspace("ws-kizuna", "Kizuna Core", 3), 0, true, true),
            (pictured, 0, false, false),
            (failed, 0, false, false),
            (TileKind::Discover, 0, false, false),
            (TileKind::Add, 0, false, false),
        ];
        let mut live = kinds
            .into_iter()
            .enumerate()
            .map(|(i, (kind, mentions, unread, selected))| {
                rail_tile(("rail-tile", i), kind)
                    .mentions(mentions)
                    .unread(unread)
                    .selected(selected)
                    .focusable(&next(&mut stops, cx))
                    .on_click(|_, _, _| {})
                    .into_any_element()
            })
            .collect::<Vec<AnyElement>>();
        // The separator below the DM tile.
        live.insert(1, rail_separator(t).into_any_element());
        let held = |key: &'static str, kind: &TileKind| {
            Held::ALL.map(|held| {
                rail_tile(format!("rail-tile-{key}-{}", held.name()), kind.clone()).held(held)
            })
        };
        let acme = workspace("ws-acme", "Acme Studio", 0);
        let held_rows = [
            ("A workspace: hover, pressed, focus", held("acme", &acme)),
            (
                "Direct messages: hover, pressed, focus",
                held("dm", &TileKind::DirectMessages),
            ),
            ("Add: hover, pressed, focus", held("add", &TileKind::Add)),
        ]
        .map(|(title, tiles)| row(title, [band(tiles, t)], t));
        let selected = [
            rail_tile("rail-tile-selected-focus", acme.clone())
                .selected(true)
                .held(Held::Focus),
            rail_tile(
                "rail-tile-picture-focus",
                TileKind::Workspace(Person::new("ws-north", "North Star").picture(logo())),
            )
            .held(Held::Focus),
            rail_tile("rail-tile-many", acme).mentions(120),
            // Its chosen icon colour, grey (colour 0), not its ID's hue.
            rail_tile(
                "rail-tile-grey",
                TileKind::Workspace(Person::workspace("ws-quiet", "Quiet Room", Some(0))),
            ),
        ];
        let mut rows = vec![row(
            "Direct messages with 2 unread, the separator, a workspace with 3 mentions, the open \
             one with something unread, a picture, a picture that failed, Discover, Add; under \
             the pointer or with focus, a tooltip to its right says its name and unread state",
            [strip(live, t)],
            t,
        )];
        rows.extend(held_rows);
        rows.push(row(
            "Selected with focus, a picture with focus, 120 mentions, in its chosen grey",
            [band(selected, t)],
            t,
        ));
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .children(rows)
            .into_any_element()
    }
}

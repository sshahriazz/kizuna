//! The rail tile's looks and names, without a window.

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

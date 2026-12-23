//! The person hues: stable, all sixteen reached, chosen ones kept, named, ordered by hue, and
//! readable (initials on every fill in every identity and theme).

use super::*;
use crate::avatar::Person;
use crate::contrast::{Kind, composite, layered, ratio};
use crate::theme::hsla;
use crate::tokens::{Density, Identity, Variant};

#[test]
fn every_identity_lists_all_sixteen_slots_once_in_hue_order() {
    for identity in Identity::ALL {
        let theme = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
        let mut slots: Vec<Hue> = Hue::people_in_order(&theme).collect();
        assert_eq!(slots.len(), 16, "{}", identity.name());
        slots.sort_by_key(|h| h.person_colour_value());
        assert_eq!(slots, Hue::ALL[..16], "{}: each slot once", identity.name());
        let mut names: Vec<&str> = Hue::ALL.iter().map(|h| h.colour_name(&theme)).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            17,
            "{}: seventeen names, none twice",
            identity.name()
        );
    }
    // Matsuri's order goes round from its fuchsia: Tangerine first, Grape last.
    let matsuri = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
    let names: Vec<&str> = Hue::people_in_order(&matsuri)
        .map(|h| h.colour_name(&matsuri))
        .collect();
    assert_eq!(names.first(), Some(&"Tangerine"));
    assert_eq!(names.last(), Some(&"Grape"));
}

#[test]
fn the_hue_is_stable_and_uses_every_slot() {
    // FNV-1a: pinned, so a person keeps their colour across builds.
    let empty = u8::try_from(0x811c_9dc5_u32 % 16).unwrap_or(u8::MAX);
    assert_eq!(Hue::of(""), Hue::Slot(empty));
    // FNV-1a's published 32-bit vectors for "a" and "foobar".
    assert_eq!(0xe40c_292c_u32 % 16, 12);
    assert_eq!(Hue::of("a"), Hue::Slot(12));
    assert_eq!(0xbf9c_f968_u32 % 16, 8);
    assert_eq!(Hue::of("foobar"), Hue::Slot(8));
    let mut seen = [false; 16];
    for n in 0..400 {
        if let Hue::Slot(s) = Hue::of(&format!("account-{n}")) {
            seen[usize::from(s)] = true;
        }
    }
    assert!(seen.iter().all(|s| *s), "every slot is reached: {seen:?}");
}

#[test]
fn icon_colours_follow_the_samples_order_and_name_their_colour() {
    let theme = Theme::new(Identity::Washi, Variant::Light, Density::Comfortable, 1.0);
    let names: Vec<&str> = (0..Hue::ICON_COLOURS)
        .filter_map(Hue::icon_colour)
        .map(|h| h.colour_name(&theme))
        .collect();
    assert_eq!(
        names,
        [
            "Grey",
            "Tea-green",
            "Terracotta",
            "Ochre",
            "Moss",
            "Blue",
            "Plum",
            "Rose"
        ]
    );
    assert_eq!(Hue::icon_colour(Hue::ICON_COLOURS), None);
    // None chosen (or one past the palette): the ID's own, of the six a workspace may choose.
    let own = Hue::of_workspace("foobar", None);
    assert_eq!(own, Hue::Slot(u8::try_from(0xbf9c_f968_u32 % 6).unwrap()));
    assert_eq!(Hue::of_workspace("foobar", Some(99)), own);
    let palette: Vec<Hue> = (0..Hue::ICON_COLOURS)
        .filter_map(Hue::icon_colour)
        .collect();
    assert!((0..200).all(|n| palette.contains(&Hue::of_workspace(&format!("ws-{n}"), None))));
    assert_eq!(Hue::of_workspace("ws-1", Some(4)), Hue::Slot(2));
    let acme = Person::workspace("ws-1", "Acme", Some(0));
    assert_eq!(acme.hue(), Hue::Neutral);
    assert_eq!(acme.hue().ink(&theme), theme.colors.text_secondary);
    assert_eq!(Hue::You.ink(&theme), theme.colors.text_on_avatar);
    // A person's chosen colour: the people slots by number, all sixteen; past them, their own hue.
    assert_eq!(Hue::person_colour(0), Some(Hue::Slot(0)));
    assert_eq!(Hue::person_colour(15), Some(Hue::Slot(15)));
    assert_eq!(Hue::Slot(9).person_colour_value(), Some(9));
    assert_eq!(Hue::You.person_colour_value(), None);
    assert_eq!(Hue::of_person("p", Some(12)), Hue::Slot(12));
    assert_eq!(Hue::of_person("p", None), Hue::of("p"));
    assert_eq!(Hue::of_person("p", Some(16)), Hue::of("p"));
    assert_eq!(Hue::person_colour(Hue::PERSON_COLOURS), None);
    assert_eq!(
        Person::new("p", "Ada").you().coloured(Some(2)).hue(),
        Hue::Slot(2)
    );
    assert_eq!(
        Person::new("p", "Ada").you().coloured(Some(16)).hue(),
        Hue::You
    );
    assert_eq!(Person::new("p", "Ada").you().coloured(None).hue(), Hue::You);
}

#[test]
fn grey_initials_meet_text_contrast_on_their_tile() {
    for identity in Identity::ALL {
        let colors = &identity.tokens().colors;
        for variant in Variant::ALL {
            let minimum = Kind::Text.minimum(variant);
            // The tile sits on a panel or the page.
            for ground in ["bg-raised", "bg-app"] {
                let tile = format!("bg-control@{ground}");
                let ink = format!("text-secondary@{tile}");
                let (Some(bg), Some(on)) = (
                    layered(&tile, colors, variant),
                    layered(&ink, colors, variant),
                ) else {
                    panic!("colour tokens");
                };
                let measured = ratio(on, bg);
                assert!(
                    measured >= minimum,
                    "{} {} on {ground}: grey initials measure {measured:.2}:1",
                    identity.name(),
                    variant.id()
                );
            }
        }
    }
}

#[test]
fn initials_meet_text_contrast_on_every_person_hue() {
    for identity in Identity::ALL {
        let colors = &identity.tokens().colors;
        for variant in Variant::ALL {
            let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
            let minimum = Kind::Text.minimum(variant);
            let on = layered("text-on-avatar", colors, variant);
            for hue in Hue::ALL {
                // The token the hue names is the colour it paints.
                let fill = colors.get(hue.token()).map(|c| hsla(c[variant.index()]));
                assert_eq!(fill, Some(hue.fill(&theme)), "{}", hue.token());
                let (Some(on), Some(bg)) = (on, layered(hue.token(), colors, variant)) else {
                    panic!("{} is a colour token", hue.token());
                };
                let measured = ratio(composite(on, bg), bg);
                assert!(
                    measured >= minimum,
                    "{} {}: initials on {} measure {measured:.2}:1, under {minimum}:1",
                    identity.name(),
                    variant.id(),
                    hue.token()
                );
            }
        }
    }
}

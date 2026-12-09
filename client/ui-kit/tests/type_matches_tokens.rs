//! The theme snapshot, part 2 (type): the ramp of every identity at four font sizes, its
//! italics, the initials, a tile's monogram and the title fallback, and the message text each
//! density uses, checked against `docs/design/design-tokens.json` read directly.

mod support;

use gpui::{FontWeight, px};
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::tokens::{Density, Identity, TEXT_SCALE, TypeSet, Variant};
use serde_json::Value;

use support::{arr, design, each_theme, named_by, num, str_of};

/// `(token name, size, line height, weight, face, tabular)` for each role and variant.
fn ramp(block: &Value) -> Vec<(String, f32, f32, f32, String, bool)> {
    let mut out = Vec::new();
    for role in arr(&block["type"]["tokens"]) {
        let name = str_of(&role["name"]);
        let face = str_of(&role["face"]).to_owned();
        let tnum = role
            .get("features")
            .is_some_and(|f| arr(f).iter().any(|f| f[0] == "tnum"));
        let base = (
            num(&role["size"]),
            num(&role["line_height"]),
            num(&role["weight"]),
        );
        out.push((name.to_owned(), base.0, base.1, base.2, face.clone(), tnum));
        let mut variants: Vec<&String> = ["sizes", "line_heights", "weights", "variant_faces"]
            .iter()
            .filter_map(|kind| role.get(*kind)?.as_object())
            .flat_map(|map| map.keys())
            .collect();
        variants.sort();
        variants.dedup();
        for variant in variants {
            let pick =
                |kind: &str, or: f32| role.get(kind).and_then(|m| m.get(variant)).map_or(or, num);
            let vface = role.get("variant_faces").and_then(|m| m.get(variant));
            let vface = vface.map_or(face.clone(), |f| str_of(&f["face"]).to_owned());
            let tabular = tnum && vface == face;
            out.push((
                format!("{name}/{variant}"),
                pick("sizes", base.0),
                pick("line_heights", base.1),
                pick("weights", base.2),
                vface,
                tabular,
            ));
        }
    }
    out
}

fn family(block: &Value, face: &str) -> String {
    str_of(&named_by(&block["type"]["faces"], "id", face)["family"]).to_owned()
}

#[test]
fn the_type_ramp_matches_at_every_font_size() {
    let json = design();
    for identity in Identity::ALL {
        let block = &json["identities"][identity.id()];
        let roles = ramp(block);
        assert_eq!(
            roles.len(),
            TypeSet::<()>::NAMES.len(),
            "{identity:?}: every role and variant"
        );
        for scale in [0.9, 1.0, 1.15, 1.3] {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, scale);
            for (name, size, line_height, weight, face, tabular) in &roles {
                let style = theme.text.get(name).unwrap_or_else(|| panic!("{name}"));
                let at = format!("{identity:?} {name} at {scale}");
                assert_eq!(style.size, px(size * scale), "{at}");
                assert_eq!(style.line_height, px((line_height * scale).round()), "{at}");
                assert_eq!(style.weight, FontWeight(*weight), "{at}");
                assert_eq!(style.family.as_ref(), family(block, face), "{at}");
                assert_eq!(
                    !style.features.tag_value_list().is_empty(),
                    *tabular,
                    "{at}: tnum"
                );
            }
        }
        // The setting's range holds, and a value that isn't a number is 100 %.
        let [min, max] = TEXT_SCALE;
        let at = |scale| Theme::new(identity, Variant::Light, Density::Compact, scale).text_scale();
        assert_eq!(at(2.0), max);
        assert_eq!(at(0.5), min);
        assert_eq!(at(f32::NAN), 1.0);
        assert_eq!(at(f32::INFINITY), 1.0);
    }
}

#[test]
fn italics_resolve_as_each_identity_says() {
    each_theme(|block, _, _, built| {
        let italic = &block["type"]["italic"];
        for role in ["body", "body-strong"] {
            let want = &italic[role];
            let style = built.text.get(role).expect("a role").italic();
            assert!(style.italic, "{role}");
            assert_eq!(
                style.weight,
                FontWeight(num(&want["weight"])),
                "{role} italic"
            );
            assert_eq!(style.family.as_ref(), family(block, str_of(&want["face"])));
        }
        for role in arr(&italic["never_italic_or_bold"]) {
            let role = str_of(role);
            let style = built.text.get(role).expect("a role");
            assert!(!style.italic().italic, "{role} is never italic");
        }
    });
}

#[test]
fn initials_monograms_and_the_title_fallback_match() {
    each_theme(|block, _, _, built| {
        let type_ = &block["type"];
        let initials = &type_["avatar_initials"];
        let tile = &initials["tile"];
        let fallback = &type_["title_fallback"];
        for (font, want) in [
            (&built.initials, initials),
            (&built.tile_monogram, tile),
            (&built.title_fallback, fallback),
        ] {
            assert_eq!(font.family.as_ref(), family(block, str_of(&want["face"])));
            assert_eq!(font.weight, FontWeight(num(&want["weight"])));
        }
        assert_eq!(built.initials_size_factor, num(&initials["size_factor"]));
        assert_eq!(built.tile_monogram_size_factor, num(&tile["size_factor"]));
        // One line as tall as the size rounded up, not scaled by the font-size setting.
        let style = built.initials_style(px(40.0));
        assert_eq!(style.size, px(40.0 * num(&initials["size_factor"])));
        assert_eq!(style.line_height, px(f32::from(style.size).ceil()));
        let style = built.tile_monogram_style(px(48.0));
        assert_eq!(style.size, px(48.0 * num(&tile["size_factor"])));
        let title = built.text.title.in_font(&built.title_fallback);
        assert_eq!(
            (title.size, title.line_height),
            (built.text.title.size, built.text.title.line_height)
        );
    });
}

#[test]
fn density_picks_the_message_text() {
    let json = design();
    let message = named_by(&json["shared"]["density"]["type"], "what", "message-text");
    let compact = &json["shared"]["type"]["density"]["compact_roles"];
    each_theme(|_, _, density, built| {
        let role = str_of(&message[density.id()]);
        assert_eq!(
            Some(built.message_text()),
            built.text.get(role),
            "{}",
            density.id()
        );
        let mention = format!("{role}/mention");
        assert_eq!(
            Some(built.message_mention()),
            built.text.get(&mention),
            "{}",
            density.id()
        );
    });
    assert_eq!(compact["body"], "body-compact");
}

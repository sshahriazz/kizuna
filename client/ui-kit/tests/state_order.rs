//! The press core's state order (docs/04 §10.1), pinned: the style (1), the value state (2),
//! the state layer (3), the content (4), the focus ring (5), and disabled last (6). Each test
//! fails if two steps trade places. Run against every identity and theme, with real tokens.

use gpui::{Hsla, Rgba};
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::contrast;
use kizuna_ui_kit::press::{Layers, Look, Paint, Shadow, Status};
use kizuna_ui_kit::theme::{Elevation, over};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

fn themes() -> impl Iterator<Item = (String, Theme)> {
    Identity::ALL.into_iter().flat_map(|identity| {
        Variant::ALL.into_iter().map(move |variant| {
            (
                format!("{identity:?} {}", variant.id()),
                Theme::new(identity, variant, Density::Comfortable, 1.0),
            )
        })
    })
}

/// A secondary button that can be toggled on (§9.1): raised, edged, with a shadow.
fn toggle_button(theme: &Theme, on: bool) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(c.border_strong)
            .content(c.text_primary)
            .shadow(Shadow::Button),
        value: if on {
            Paint::CLEAR.fill(c.bg_selected).content(c.accent_text)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR.fill(c.bg_hover),
        pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
        disabled: Paint::CLEAR
            .edge(c.border_subtle)
            .content(c.text_disabled)
            .shadow(Shadow::None),
    }
}

/// A card (§10.3): hover lifts it and edges it, pressed lays the layer and drops a level.
fn card(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(c.border_edge)
            .shadow(Shadow::Elevation(Elevation::Sheet)),
        value: Paint::CLEAR,
        hover: Paint::CLEAR
            .edge(c.border_strong)
            .shadow(Shadow::Elevation(Elevation::Lifted)),
        pressed: Paint::CLEAR
            .fill(c.bg_pressed)
            .shadow(Shadow::Elevation(Elevation::Sheet)),
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

fn some<T: std::fmt::Debug>(value: Option<T>, what: &str) -> T {
    value.unwrap_or_else(|| panic!("{what} is missing"))
}

#[test]
fn value_states_paint_over_the_style() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let looks = toggle_button(&theme, true).resolve(Status::Ready, &theme);
        assert_eq!(looks.rest.fill, Some(c.bg_selected), "{name}: 2 over 1");
        assert_eq!(looks.rest.content, Some(c.accent_text), "{name}");
        // What the value state doesn't set, the style still paints.
        assert_eq!(looks.rest.edge, Some(c.border_strong), "{name}");
        assert_eq!(looks.rest.shadow, Shadow::Button, "{name}");
    }
}

#[test]
fn the_state_layer_lies_over_the_value_state() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let looks = toggle_button(&theme, true).resolve(Status::Ready, &theme);
        let hover = some(looks.hover, "hover");
        assert_eq!(
            hover.fill,
            Some(over(Some(c.bg_selected), c.bg_hover)),
            "{name}: 3 over 2, not under it"
        );
        assert_eq!(
            hover.content,
            Some(c.accent_text),
            "{name}: the value's content stays"
        );
        assert!(!hover.ring, "{name}: hover draws no ring");
    }
}

#[test]
fn pressed_replaces_hover_and_keeps_what_the_pointer_still_shows() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let looks = toggle_button(&theme, false).resolve(Status::Ready, &theme);
        let pressed = some(looks.pressed, "pressed");
        assert_eq!(
            pressed.fill,
            Some(over(Some(c.bg_raised), c.bg_pressed)),
            "{name}: the pressed layer replaces hover's, it isn't stacked on it"
        );
        assert_eq!(pressed.shadow, Shadow::Pressed, "{name}: flattened");

        // A card: pressed sets its own fill and shadow and keeps hover's edge.
        let looks = card(&theme).resolve(Status::Ready, &theme);
        let hover = some(looks.hover, "hover");
        let pressed = some(looks.pressed, "pressed");
        assert_eq!(hover.shadow, Shadow::Elevation(Elevation::Lifted), "{name}");
        assert_eq!(
            pressed.shadow,
            Shadow::Elevation(Elevation::Sheet),
            "{name}"
        );
        assert_eq!(pressed.edge, hover.edge, "{name}: still under the pointer");
        assert_eq!(
            hover.fill,
            Some(c.bg_raised),
            "{name}: a hover with no layer"
        );
    }
}

#[test]
fn a_ghost_control_shows_its_layers_with_no_fill_of_its_own() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let ghost = Layers {
            style: Paint::CLEAR.content(c.text_secondary),
            hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
            pressed: Paint::CLEAR.fill(c.bg_pressed),
            ..Layers::default()
        };
        let looks = ghost.resolve(Status::Ready, &theme);
        assert_eq!(looks.rest.fill, None, "{name}");
        assert_eq!(some(looks.hover, "hover").fill, Some(c.bg_hover), "{name}");
        let pressed = some(looks.pressed, "pressed");
        assert_eq!(pressed.fill, Some(c.bg_pressed), "{name}");
        assert_eq!(
            pressed.content,
            Some(c.text_primary),
            "{name}: hover's content holds"
        );
    }
}

#[test]
fn the_focus_ring_comes_over_the_rest_look() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let looks = toggle_button(&theme, true).resolve(Status::Ready, &theme);
        let focus = some(looks.focus, "focus");
        assert!(focus.ring, "{name}");
        assert_eq!(
            focus.fill, looks.rest.fill,
            "{name}: focus never hides the value"
        );
        assert_eq!(focus.content, looks.rest.content, "{name}");
        assert_eq!(
            focus.shadow, looks.rest.shadow,
            "{name}: the ring is added, not swapped"
        );
        assert_eq!(
            focus.edge,
            Some(c.focus_ring),
            "{name}: a bordered edge turns focus-ring"
        );
        let shadows = focus.shadows(&theme);
        assert!(
            shadows.ends_with(&theme.shadow.ring_focus),
            "{name}: 5 is painted after the style's shadow"
        );
        // An edgeless control gets no edge from focus.
        let ghost = Layers::default().resolve(Status::Ready, &theme);
        assert_eq!(some(ghost.focus, "focus").edge, None, "{name}");
    }
}

#[test]
fn disabled_comes_last_and_removes_the_layer_and_the_ring() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let looks = toggle_button(&theme, true).resolve(Status::Disabled, &theme);
        assert_eq!(
            looks.rest.content,
            Some(c.text_disabled),
            "{name}: 6 over the value state's content"
        );
        assert_eq!(looks.rest.edge, Some(c.border_subtle), "{name}");
        assert_eq!(looks.rest.shadow, Shadow::None, "{name}: no shadow");
        // Disabled doesn't set a fill here, so the value's fill shows (a selected row stays
        // selected while disabled); a component that wants another fill sets one.
        assert_eq!(looks.rest.fill, Some(c.bg_selected), "{name}");
        assert_eq!(looks.hover, None, "{name}: no hover");
        assert_eq!(looks.pressed, None, "{name}: no pressed");
        assert_eq!(looks.focus, None, "{name}: no ring");
        assert!(!looks.rest.ring, "{name}");
    }
}

/// The smallest contrast step between rest, hover and pressed that still reads as a change.
/// The themes' smallest is about 1.10:1 (Washi light, hover on a selected row, 2026-12-09).
const MIN_STEP: f64 = 1.05;

fn hex(color: Hsla) -> u32 {
    u32::from(Rgba::from(color))
}

#[test]
fn every_theme_shows_rest_hover_and_pressed_apart() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        for (surface, fill) in [
            ("app", c.bg_app),
            ("raised", c.bg_raised),
            ("sidebar", c.bg_sidebar),
            ("selected", c.bg_selected),
        ] {
            let row = Layers {
                style: Paint::CLEAR.fill(fill),
                hover: Paint::CLEAR.fill(c.bg_hover),
                pressed: Paint::CLEAR.fill(c.bg_pressed),
                ..Layers::default()
            };
            let looks = row.resolve(Status::Ready, &theme);
            let fills: [Hsla; 3] = [
                some(looks.rest.fill, "rest"),
                some(some(looks.hover, "hover").fill, "hover fill"),
                some(some(looks.pressed, "pressed").fill, "pressed fill"),
            ];
            for (a, b, what) in [(0, 1, "hover"), (1, 2, "pressed"), (0, 2, "pressed")] {
                let step = contrast::ratio(hex(fills[a]), hex(fills[b]));
                assert!(
                    step >= MIN_STEP,
                    "{name} on {surface}: {what} is {step:.3}:1 from the state before it"
                );
            }
        }
    }
}

#[test]
fn a_look_with_no_layers_is_clear() {
    let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
    let looks = Layers::default().resolve(Status::Ready, &theme);
    assert_eq!(looks.rest, Look::default());
    assert_eq!(looks.hover, Some(Look::default()));
    assert_eq!(looks.pressed, Some(Look::default()));
}

#[test]
fn a_filled_button_keeps_its_hover_fill_while_pressed() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let primary = Layers {
            style: Paint::CLEAR
                .fill(c.accent_solid)
                .edge(c.accent_solid)
                .content(c.text_on_accent)
                .shadow(Shadow::Button),
            hover: Paint::CLEAR
                .fill(c.accent_solid_hover)
                .edge(c.accent_solid_hover),
            pressed: Paint::CLEAR
                .fill(c.accent_solid_hover)
                .shadow(Shadow::Pressed),
            ..Layers::default()
        };
        let looks = primary.resolve(Status::Ready, &theme);
        let hover = some(looks.hover, "hover");
        let pressed = some(looks.pressed, "pressed");
        assert_eq!(
            hover.fill,
            Some(c.accent_solid_hover),
            "{name}: an opaque fill swaps"
        );
        assert_eq!(
            pressed.fill,
            Some(c.accent_solid_hover),
            "{name}: kept while pressed"
        );
        assert_eq!(
            pressed.edge,
            Some(c.accent_solid_hover),
            "{name}: hover's edge holds"
        );
        assert_eq!(pressed.shadow, Shadow::Pressed, "{name}: flattened");
    }
}

#[test]
fn held_by_the_keyboard_rests_pressed_without_hover() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let ghost = Layers {
            style: Paint::CLEAR.content(c.text_secondary),
            hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
            pressed: Paint::CLEAR.fill(c.bg_pressed),
            ..Layers::default()
        };
        let looks = ghost.resolve(Status::Held, &theme);
        assert_eq!(
            looks.rest.fill,
            Some(c.bg_pressed),
            "{name}: pressed at rest"
        );
        assert_eq!(
            looks.rest.content,
            Some(c.text_secondary),
            "{name}: none of hover's fields (the pointer may be anywhere)"
        );
        let focus = some(looks.focus, "focus");
        assert!(focus.ring, "{name}: the ring stays over it");
        assert_eq!(focus.fill, looks.rest.fill, "{name}");
    }
}

#[test]
fn busy_keeps_hover_and_focus_and_shows_nothing_pressed() {
    for (name, theme) in themes() {
        let looks = toggle_button(&theme, false).resolve(Status::Busy, &theme);
        let ready = toggle_button(&theme, false).resolve(Status::Ready, &theme);
        assert_eq!(looks.rest, ready.rest, "{name}");
        assert_eq!(looks.hover, ready.hover, "{name}: hover still shows");
        assert_eq!(looks.focus, ready.focus, "{name}: focus is kept");
        assert_eq!(
            looks.pressed, None,
            "{name}: presses are ignored, and look it"
        );
    }
}

#[test]
fn a_link_underlines_on_hover_and_not_while_disabled() {
    for (name, theme) in themes() {
        let c = &theme.colors;
        let link = Layers {
            style: Paint::CLEAR.content(c.accent_text),
            hover: Paint::CLEAR.underline(true),
            pressed: Paint::CLEAR.fill(c.bg_pressed),
            disabled: Paint::CLEAR.content(c.text_disabled).underline(false),
            ..Layers::default()
        };
        let looks = link.resolve(Status::Ready, &theme);
        assert!(!looks.rest.underline, "{name}");
        assert!(some(looks.hover, "hover").underline, "{name}");
        assert!(
            some(looks.pressed, "pressed").underline,
            "{name}: still under the pointer"
        );
        let disabled = link.resolve(Status::Disabled, &theme);
        assert!(!disabled.rest.underline, "{name}");
    }
}

//! The prelude gives screens what they need and nothing that names an identity, a raw value or
//! a state (kit rule 1, design rule 6, docs/04 §10).

use kizuna_ui_kit::prelude::*;

/// Every identifier the prelude's code names.
fn names() -> Vec<String> {
    include_str!("../src/prelude.rs")
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| {
            line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn the_prelude_names_no_identity_no_raw_value_helper_and_no_state() {
    let names = names();
    for banned in [
        // Identities and raw tokens: screens read the resolved theme.
        "Identity",
        "tokens",
        "Variant",
        "Density",
        // GPUI's raw-value helpers.
        "px",
        "rems",
        "rgb",
        "rgba",
        "hsla",
        "Duration",
        // The press core: a screen never spells a state.
        "Press",
        "Layers",
        "Paint",
        "Look",
        "Looks",
        "Shadow",
        "FocusRing",
        "Status",
    ] {
        assert!(
            !names.iter().any(|n| n == banned),
            "the prelude exports {banned}"
        );
    }
    assert_eq!(
        names.iter().filter(|n| *n == "Size").count(),
        1,
        "one Size: the kit's, not gpui::Size"
    );
}

#[test]
fn the_prelude_has_the_shared_traits_and_their_types() {
    fn shared<T: Disableable + Clickable + Selectable + Toggleable>() {}
    shared::<kizuna_ui_kit::press::Press>();
    assert_eq!(Size::default(), Size::Default);
    assert_eq!(ToggleState::default(), ToggleState::Off);
    let _: fn(&App) -> &std::sync::Arc<Theme> = <App as ActiveTheme>::theme;
}

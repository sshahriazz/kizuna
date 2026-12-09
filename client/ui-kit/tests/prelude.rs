//! The prelude gives screens what they need and nothing that names an identity or a raw value
//! (kit rule 1, design rule 6).

use kizuna_ui_kit::prelude::*;

#[test]
fn the_prelude_names_no_identity_and_no_raw_value_helpers() {
    let source = include_str!("../src/prelude.rs");
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for banned in [
        "Identity",
        "tokens",
        "px",
        "rems",
        "rgb",
        "hsla,",
        "Duration",
        "gpui::Size",
    ] {
        assert!(
            !code.contains(banned),
            "the prelude exports {banned}: screens must read the theme"
        );
    }
}

#[test]
fn the_prelude_has_the_shared_traits_and_their_types() {
    fn shared<T: Disableable + Clickable + Selectable + Toggleable>() {}
    shared::<Press>();
    assert_eq!(Size::default(), Size::Default);
    assert_eq!(ToggleState::default(), ToggleState::Off);
    assert_eq!(Paint::CLEAR, Paint::default());
    let _: fn(&App) -> &std::sync::Arc<Theme> = <App as ActiveTheme>::theme;
}

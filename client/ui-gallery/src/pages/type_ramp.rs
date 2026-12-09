//! The Theme page's type: every role of the ramp, and the script test line (docs/04 §3.4).

use gpui::{Div, ParentElement as _, Styled as _, div};
use kizuna_ui_kit::tokens::TypeSet;
use kizuna_ui_kit::typography::TypeStyle;
use kizuna_ui_kit::{Theme, TypographyExt as _};

use crate::chrome::{caption, length, muted, section};

const SAMPLE: &str = "Kizuna keeps every conversation close";

/// docs/04 §3.4's test line: the fallback fonts drawn, weight carried into them, right-to-left
/// runs ordered.
pub const SCRIPTS: &str =
    "Kizuna Ωμέγα Привет Tiếng Việt 日本語 中文 한국어 עברית العربية ⌘⌥⇧ 👍 🇯🇵";

/// One role: its name and metrics beside a sample drawn in it.
fn role(name: &str, style: &TypeStyle, text: &'static str, theme: &Theme) -> Div {
    let metrics = format!(
        "{} {} · {} / {}",
        style.family,
        style.weight.0,
        length(style.size),
        length(style.line_height)
    );
    div()
        .flex()
        .items_baseline()
        .gap(theme.space.s4)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(theme.size.label_column)
                .child(
                    div()
                        .type_style(&theme.text.label)
                        .text_color(theme.colors.text_primary)
                        .child(name.to_owned()),
                )
                .child(caption(metrics, theme)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_style(style)
                .text_color(theme.colors.text_primary)
                .child(text),
        )
}

/// Every role and named variant of the ramp (docs/04 §3.2), at the text size above.
pub fn ramp(theme: &Theme) -> Div {
    let roles = TypeSet::<()>::NAMES
        .iter()
        .zip(theme.text.fields())
        .map(|(name, style)| role(name, style, SAMPLE, theme));
    section("Type ramp", theme).child(div().flex().flex_col().gap(theme.space.s3).children(roles))
}

/// The script test line in `body`, `body-strong` and `title` (docs/04 §3.4).
pub fn scripts(theme: &Theme) -> Div {
    let styles = [
        ("body", &theme.text.body),
        ("body-strong", &theme.text.body_strong),
        ("title", &theme.text.title),
    ];
    section("Scripts and fallback fonts", theme)
        .child(muted(
            "The fallback fonts drawn for each script, the weight carried into them, and \
             right-to-left runs in order.",
            theme,
        ))
        .children(
            styles
                .into_iter()
                .map(|(name, style)| role(name, style, SCRIPTS, theme)),
        )
}

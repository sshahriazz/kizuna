//! Type ramp (§3): the system font (SF Pro) for UI on macOS and Inter
//! (bundled) on Windows and Linux; JetBrains Mono (bundled) for code.
//! SF Pro is what macOS draws its own text with, tuned for its screens;
//! Inter keeps the other platforms consistent.

use std::sync::Arc;

use gpui::{FontFeatures, FontWeight, Styled, rems};

/// UI text: SF Pro on macOS (GPUI's name for the system font), Inter
/// elsewhere.
pub const SANS: &str = if cfg!(target_os = "macos") {
    ".SystemUIFont"
} else {
    "Inter"
};
pub const MONO: &str = "JetBrains Mono";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Sans,
    Mono,
}

impl Family {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sans => SANS,
            Self::Mono => MONO,
        }
    }
}

/// One role of the type ramp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeStyle {
    pub name: &'static str,
    pub family: Family,
    pub size: f32,
    pub line_height: f32,
    pub weight: f32,
    /// Tabular figures (`tnum`) so times and counts don't jitter.
    pub tabular: bool,
    pub usage: &'static str,
    pub sample: &'static str,
}

const fn style(
    name: &'static str,
    family: Family,
    size: f32,
    line_height: f32,
    weight: f32,
    usage: &'static str,
    sample: &'static str,
) -> TypeStyle {
    TypeStyle {
        name,
        family,
        size,
        line_height,
        weight,
        tabular: false,
        usage,
        sample,
    }
}

pub const DISPLAY: TypeStyle = style(
    "display",
    Family::Sans,
    30.0,
    36.0,
    700.0,
    "Onboarding and empty states.",
    "Welcome to Kizuna",
);
pub const TITLE_1: TypeStyle = style(
    "title-1",
    Family::Sans,
    24.0,
    30.0,
    650.0,
    "Modal and settings titles.",
    "Workspace settings",
);
pub const TITLE_2: TypeStyle = style(
    "title-2",
    Family::Sans,
    20.0,
    26.0,
    600.0,
    "Section headers.",
    "Notifications",
);
pub const TITLE_3: TypeStyle = style(
    "title-3",
    Family::Sans,
    16.0,
    22.0,
    600.0,
    "Channel header name, panel titles.",
    "# design-review",
);
pub const BODY: TypeStyle = style(
    "body",
    Family::Sans,
    14.0,
    20.0,
    400.0,
    "Messages (comfortable density) and most UI text.",
    "Shipped the new onboarding flow. Feedback welcome.",
);
pub const BODY_STRONG: TypeStyle = style(
    "body-strong",
    Family::Sans,
    14.0,
    20.0,
    600.0,
    "Author names, unread channels.",
    "Aiko Tanaka",
);
pub const SMALL: TypeStyle = style(
    "small",
    Family::Sans,
    13.0,
    18.0,
    400.0,
    "Sidebar items, secondary text, compact message body.",
    "general · 12 members",
);
pub const CAPTION: TypeStyle = TypeStyle {
    tabular: true,
    ..style(
        "caption",
        Family::Sans,
        12.0,
        16.0,
        500.0,
        "Timestamps, badges, hints. Tabular numbers.",
        "10:42 AM",
    )
};
pub const MICRO: TypeStyle = TypeStyle {
    tabular: true,
    ..style(
        "micro",
        Family::Sans,
        11.0,
        14.0,
        600.0,
        "Unread pills and key caps only.",
        "12",
    )
};
pub const CODE: TypeStyle = style(
    "code",
    Family::Mono,
    13.0,
    20.0,
    400.0,
    "Inline code and code blocks.",
    "just doctor",
);

/// The whole ramp, largest first.
pub const TYPE_STYLES: [TypeStyle; 10] = [
    DISPLAY,
    TITLE_1,
    TITLE_2,
    TITLE_3,
    BODY,
    BODY_STRONG,
    SMALL,
    CAPTION,
    MICRO,
    CODE,
];

/// Applies a [`TypeStyle`] to any styled element: `div().type_style(&BODY)`.
pub trait TypographyExt: Styled + Sized {
    #[must_use]
    fn type_style(self, style: &TypeStyle) -> Self {
        let this = self
            .font_family(style.family.name())
            // In rems, so the window's rem size is the text size (90–130 %,
            // see `a11y`); spacing stays in px and does not grow.
            .text_size(rems(style.size / crate::a11y::BASE_REM))
            .line_height(rems(style.line_height / crate::a11y::BASE_REM))
            .font_weight(FontWeight(style.weight));
        if style.tabular {
            this.font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
        } else {
            this
        }
    }
}

impl<T: Styled> TypographyExt for T {}

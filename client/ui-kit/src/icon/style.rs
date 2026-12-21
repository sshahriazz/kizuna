//! An icon's size and colour, as tokens (docs/04 §8.2, §8.3): a component names which token it
//! draws at, and the theme says what that is now (density changes `size-icon-control` and
//! `size-icon-send`; the theme changes every colour).

use gpui::{Hsla, Pixels};

use crate::Theme;
use crate::traits::Size;

/// An icon size token (docs/04 §8.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum IconSize {
    /// `size-icon-xs`: section chevrons, the × in a chip.
    Xs,
    /// `size-icon-sm`: inline with `small` text (a reply quote, the sent check, toned text).
    Sm,
    /// `size-icon-md`: rows, menus, buttons with a label, inputs.
    #[default]
    Md,
    /// `size-icon-control` (density): icon buttons, header actions, composer tools.
    Control,
    /// `size-icon-send` (density): the send glyph in the send button.
    Send,
    /// `size-icon-lg`: rail tiles, file tiles, toolbar emphasis.
    Lg,
    /// `size-icon-xl`: a spinner on its own.
    Xl,
    /// `size-icon-empty`: empty and error states.
    Empty,
}

impl IconSize {
    pub const ALL: [Self; 8] = [
        Self::Xs,
        Self::Sm,
        Self::Md,
        Self::Control,
        Self::Send,
        Self::Lg,
        Self::Xl,
        Self::Empty,
    ];

    /// Its length in `theme`.
    #[must_use]
    pub const fn of(self, theme: &Theme) -> Pixels {
        let s = &theme.size;
        match self {
            Self::Xs => s.icon_xs,
            Self::Sm => s.icon_sm,
            Self::Md => s.icon_md,
            Self::Control => s.icon_control,
            Self::Send => s.icon_send,
            Self::Lg => s.icon_lg,
            Self::Xl => s.icon_xl,
            Self::Empty => s.icon_empty,
        }
    }

    /// The token's name (`size-icon-md`).
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Xs => "size-icon-xs",
            Self::Sm => "size-icon-sm",
            Self::Md => "size-icon-md",
            Self::Control => "size-icon-control",
            Self::Send => "size-icon-send",
            Self::Lg => "size-icon-lg",
            Self::Xl => "size-icon-xl",
            Self::Empty => "size-icon-empty",
        }
    }
}

impl From<Size> for IconSize {
    /// A component's size as its icon's: Default beside `body` text (`size-icon-md`), Small
    /// beside `small` text (`size-icon-sm`).
    fn from(size: Size) -> Self {
        match size {
            Size::Default => Self::Md,
            Size::Small => Self::Sm,
        }
    }
}

/// The colour token an icon is painted in (docs/04 §8.3). A view never gives an icon a raw
/// colour; a duotone's tone is the same colour, lighter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum IconColor {
    /// `text-primary`: a selected or unread row, an icon button on hover.
    Primary,
    /// `text-secondary`: beside secondary text, icon buttons at rest.
    #[default]
    Secondary,
    /// `text-muted`: beside muted text, empty and error states.
    Muted,
    /// `accent-text`: a toggle that is on (pinned, saved, the open pane's button).
    Accent,
    /// `text-on-accent`: on `accent-solid` (the send button, a selected rail tile).
    OnAccent,
    /// `text-on-danger`: on `danger-solid`.
    OnDanger,
    /// `success-text`: success, and the copied check.
    Success,
    /// `warning-text`.
    Warning,
    /// `danger-text`.
    Danger,
    /// `info-text`.
    Info,
    /// `text-disabled`, with a tooltip saying why.
    Disabled,
    /// `code-muted`: on a code block (its copy button at rest).
    CodeMuted,
    /// `code-text`: on a code block (its copy button under the pointer).
    CodeText,
    /// `text-header-glyph`: the channel's kind glyph before its name in the channel header
    /// (3:1; the identity may point it at `accent-text`).
    HeaderGlyph,
}

impl IconColor {
    pub const ALL: [Self; 14] = [
        Self::Primary,
        Self::Secondary,
        Self::Muted,
        Self::Accent,
        Self::OnAccent,
        Self::OnDanger,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
        Self::Disabled,
        Self::CodeMuted,
        Self::CodeText,
        Self::HeaderGlyph,
    ];

    /// Its colour in `theme`.
    #[must_use]
    pub const fn of(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::Primary => c.text_primary,
            Self::Secondary => c.text_secondary,
            Self::Muted => c.text_muted,
            Self::Accent => c.accent_text,
            Self::OnAccent => c.text_on_accent,
            Self::OnDanger => c.text_on_danger,
            Self::Success => c.success_text,
            Self::Warning => c.warning_text,
            Self::Danger => c.danger_text,
            Self::Info => c.info_text,
            Self::Disabled => c.text_disabled,
            Self::CodeMuted => c.code_muted,
            Self::CodeText => c.code_text,
            Self::HeaderGlyph => c.text_header_glyph,
        }
    }

    /// The token's name (`text-secondary`).
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Primary => "text-primary",
            Self::Secondary => "text-secondary",
            Self::Muted => "text-muted",
            Self::Accent => "accent-text",
            Self::OnAccent => "text-on-accent",
            Self::OnDanger => "text-on-danger",
            Self::Success => "success-text",
            Self::Warning => "warning-text",
            Self::Danger => "danger-text",
            Self::Info => "info-text",
            Self::Disabled => "text-disabled",
            Self::CodeMuted => "code-muted",
            Self::CodeText => "code-text",
            Self::HeaderGlyph => "text-header-glyph",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn sizes_and_colours_are_the_tokens_they_name() {
        for identity in Identity::ALL {
            for density in Density::ALL {
                let theme = Theme::new(identity, Variant::Dark, density, 1.0);
                for size in IconSize::ALL {
                    assert_eq!(
                        theme.size.length(size.token()),
                        Some(size.of(&theme)),
                        "{size:?}"
                    );
                }
                for color in IconColor::ALL {
                    assert_eq!(
                        theme.colors.get(color.token()).copied(),
                        Some(color.of(&theme)),
                        "{color:?}"
                    );
                }
            }
        }
        assert_eq!(IconSize::from(Size::Default), IconSize::Md);
        assert_eq!(IconSize::from(Size::Small), IconSize::Sm);
    }

    #[test]
    fn icon_sizes_are_even_so_icons_centre_on_whole_pixels() {
        for identity in Identity::ALL {
            for density in Density::ALL {
                let theme = Theme::new(identity, Variant::Light, density, 1.0);
                for size in IconSize::ALL {
                    let px = f32::from(size.of(&theme));
                    assert!(px > 0.0 && px % 2.0 == 0.0, "{size:?}: {px}");
                }
            }
        }
    }
}

//! Tones: what a badge, banner, toast or divider says about a state, as a colour set
//! (docs/04 §2.2, status triplets). Built once per theme.

use gpui::Hsla;

use crate::tokens::ColorSet;

/// What something says about its state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Nothing to note.
    #[default]
    Neutral,
    /// Ours, chosen, new.
    Accent,
    /// Working, done, allowed.
    Success,
    /// Needs attention soon.
    Warning,
    /// Broken, stopped, denied.
    Danger,
    /// Worth knowing.
    Info,
}

impl Tone {
    pub const ALL: [Self; 6] = [
        Self::Neutral,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
    ];
}

/// A tone's colours, used together: a fill, its edge, text and icons on it, and a solid for
/// dots, filled badges and buttons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneColors {
    pub bg: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub solid: Hsla,
}

/// Every tone's colours, in [`Tone::ALL`]'s order.
pub(crate) fn tones(c: &ColorSet<Hsla>) -> [ToneColors; 6] {
    let set = |bg, border, text, solid| ToneColors {
        bg,
        border,
        text,
        solid,
    };
    [
        // Neutral: the control fill with the edge every bg-control element draws (docs/04
        // §9.7; the key cap is the one exception), the quiet text, and the muted text as solid.
        set(c.bg_control, c.border_edge, c.text_secondary, c.text_muted),
        set(
            c.accent_subtle,
            c.accent_border,
            c.accent_text,
            c.accent_solid,
        ),
        set(
            c.success_bg,
            c.success_border,
            c.success_text,
            c.success_solid,
        ),
        set(
            c.warning_bg,
            c.warning_border,
            c.warning_text,
            c.warning_solid,
        ),
        set(c.danger_bg, c.danger_border, c.danger_text, c.danger_solid),
        set(c.info_bg, c.info_border, c.info_text, c.info_solid),
    ]
}

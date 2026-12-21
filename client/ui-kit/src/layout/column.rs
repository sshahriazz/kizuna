//! The reading column (docs/04 §5 "Messages in the list", §9.6 "Message list"; owner decision
//! D1): where a conversation's parts sit across its pane. Every part of a message pane takes
//! the same insets, so their edges line up as in the sample: the message rows' plates, a
//! thread's root over its replies, the typing line and the composer. It spans the pane (no
//! cap): `space-message-plate` from the pane's left edge, and on the right the larger of
//! `space-message-plate` and the scrollbar's track, so nothing sits under the list's bar.

use gpui::{Pixels, Styled};

use crate::Theme;

/// The column's insets from the pane's left and right edges.
#[must_use]
pub fn reading_insets(theme: &Theme) -> (Pixels, Pixels) {
    let left = theme.space.message_plate;
    (left, left.max(theme.size.scrollbar.track))
}

/// Sets an element in the reading column: its margins are the column's insets, so it spans
/// the pane between them. Use it for a part that runs across a message pane (a row's plate,
/// a thread's root, the typing line, the composer); content inside it starts where it does.
pub trait ReadingColumn: Styled + Sized {
    /// In the reading column (see the module's note).
    #[must_use]
    fn reading_column(self, theme: &Theme) -> Self {
        let (left, right) = reading_insets(theme);
        self.ml(left).mr(right)
    }
}

impl<E: Styled> ReadingColumn for E {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn the_column_clears_the_scrollbar_on_the_right_in_every_identity() {
        for identity in Identity::ALL {
            for density in [Density::Comfortable, Density::Compact] {
                let theme = Theme::new(identity, Variant::Light, density, 1.0);
                let (left, right) = reading_insets(&theme);
                assert_eq!(left, theme.space.message_plate);
                assert!(
                    right >= theme.size.scrollbar.track,
                    "{identity:?} {density:?}"
                );
                assert!(right >= left);
            }
        }
    }
}

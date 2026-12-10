//! Joined buttons (docs/04 §9.1): a row of buttons that share their inner edges and round only
//! their outer corners (§4), heard as one named group. Each stays its own Tab stop.

use gpui::{
    Div, ElementId, InteractiveElement as _, ParentElement as _, Pixels, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, div,
};

use super::Button;
use crate::Theme;

/// A button's place in a joined row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Joint {
    /// On its own: every corner rounded.
    #[default]
    Alone,
    /// The first: its leading corners rounded.
    First,
    /// Between two others: no corner rounded, its leading edge on its neighbour's.
    Middle,
    /// The last: its trailing corners rounded, its leading edge on its neighbour's.
    Last,
}

impl Joint {
    /// The place of button `index` of `count`.
    #[must_use]
    pub const fn of(index: usize, count: usize) -> Self {
        match (index, count) {
            (_, 0 | 1) => Self::Alone,
            (0, _) => Self::First,
            (i, n) if i + 1 == n => Self::Last,
            _ => Self::Middle,
        }
    }

    /// `el` with this place's corners at `radius`; one after the first is drawn back by its
    /// edge's width, so neighbours share one edge.
    pub(super) fn corners<E: Styled>(self, el: E, radius: Pixels, theme: &Theme) -> E {
        let shared = -theme.line.edge;
        match self {
            Self::Alone => el.rounded(radius),
            Self::First => el.rounded_l(radius),
            Self::Middle => el.ml(shared),
            Self::Last => el.rounded_r(radius).ml(shared),
        }
    }
}

/// `buttons` joined in a row, a group screen readers hear as `label`, with element `id`.
#[must_use]
pub fn joined(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    buttons: impl IntoIterator<Item = Button>,
) -> Stateful<Div> {
    let buttons: Vec<Button> = buttons.into_iter().collect();
    let count = buttons.len();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .children(
            buttons
                .into_iter()
                .enumerate()
                .map(|(i, button)| button.joint(Joint::of(i, count))),
        )
}

#[cfg(test)]
mod tests {
    use super::Joint;

    #[test]
    fn only_the_outer_corners_round() {
        assert_eq!(Joint::of(0, 1), Joint::Alone);
        assert_eq!(Joint::of(0, 3), Joint::First);
        assert_eq!(Joint::of(1, 3), Joint::Middle);
        assert_eq!(Joint::of(2, 3), Joint::Last);
        assert_eq!(Joint::of(1, 2), Joint::Last);
    }
}

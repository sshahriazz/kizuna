//! Live regions (docs/04 §9.9 *Toast*, §11.3): text a screen reader reads out when it appears,
//! without focus moving to it: politely, after what it is saying, or assertively, at once (an
//! error). AccessKit's `live` property is set only through an element's synthetic
//! accessibility children, which the press core owns (T1's rule 6), so the mark goes through
//! the same slot as every pressable, field and modal (`wire::a11y_slot`). Toasts use it; so
//! can banners and other announcements (K19).

use gpui::{
    A11ySubtreeBuilder, Div, ElementId, InteractiveElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, accesskit, div,
};

use super::wire::a11y_slot;

/// How urgently a live region is read out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Politeness {
    /// After what the screen reader is saying (a saved note, an undo offer).
    Polite,
    /// At once, interrupting (an error).
    Assertive,
}

impl Politeness {
    const fn live(self) -> accesskit::Live {
        match self {
            Self::Polite => accesskit::Live::Polite,
            Self::Assertive => accesskit::Live::Assertive,
        }
    }
}

/// Makes `element` a live region read out with `politeness`. It needs an id, a role (a status,
/// an alert) and a name, or it is not in the accessibility tree at all. GPUI keeps one
/// synthetic-children closure per element: don't combine this with a [`super::Press`], a field
/// or [`super::modal`] on the same element.
#[must_use]
pub fn live(element: Stateful<Div>, politeness: Politeness) -> Stateful<Div> {
    a11y_slot(
        element,
        false,
        false,
        Some(Box::new(move |b: &mut A11ySubtreeBuilder| {
            mark_live(b.parent_node(), politeness);
        })),
    )
}

/// Words heard and not seen (an announcement: "Joined Rust Tokyo.", "Settings is now ⌘⇧Y."):
/// a live region of no size, a status read out politely or an alert read out at once. Give
/// each announcement its own `id` (a count), so the same words said twice are a new node and
/// heard again; take it away once said.
#[must_use]
pub fn spoken(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    politeness: Politeness,
) -> Stateful<Div> {
    let role = match politeness {
        Politeness::Polite => Role::Status,
        Politeness::Assertive => Role::Alert,
    };
    live(
        div()
            .id(id)
            .role(role)
            .aria_label(words.into())
            .absolute()
            .size_0(),
        politeness,
    )
}

fn mark_live(node: &mut accesskit::Node, politeness: Politeness) {
    node.set_live(politeness.live());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_readers_hear_a_live_region_politely_or_at_once() {
        let mut node = accesskit::Node::new(accesskit::Role::Status);
        assert_eq!(node.live(), None);
        mark_live(&mut node, Politeness::Polite);
        assert_eq!(node.live(), Some(accesskit::Live::Polite));
        mark_live(&mut node, Politeness::Assertive);
        assert_eq!(node.live(), Some(accesskit::Live::Assertive));
    }
}

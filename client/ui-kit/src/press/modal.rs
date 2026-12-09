//! The modal mark (docs/04 §11.3): a dialog or sheet is announced as a modal dialog, so a screen
//! reader keeps its reading inside it, as Tab is kept inside (`focus::modal_keys`). AccessKit's
//! `modal` property is set only through an element's synthetic accessibility children, which
//! the press core owns (T1's rule 6): the mark goes through the same accessibility slot as
//! every pressable and field (`wire::a11y_slot`), and the overlay layer asks for it here.

use gpui::{A11ySubtreeBuilder, Div, Stateful, accesskit};

use super::wire::a11y_slot;

/// Announces `element` as modal. It needs an id and a role (a dialog's), or it is not in the
/// accessibility tree at all. GPUI keeps one synthetic-children closure per element: don't
/// combine this with a [`super::Press`] or a field on the same element.
#[must_use]
pub fn modal(element: Stateful<Div>) -> Stateful<Div> {
    a11y_slot(
        element,
        false,
        false,
        Some(Box::new(|b: &mut A11ySubtreeBuilder| {
            mark_modal(b.parent_node());
        })),
    )
}

fn mark_modal(node: &mut accesskit::Node) {
    node.set_modal();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_readers_hear_a_modal_dialog() {
        let mut node = accesskit::Node::new(accesskit::Role::Dialog);
        assert!(!node.is_modal());
        mark_modal(&mut node);
        assert!(node.is_modal());
    }
}

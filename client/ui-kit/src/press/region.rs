//! A region that isn't pressed but still needs a state mark only the accessibility slot can
//! set (T1's rule 6): a skeleton's group, marked busy while what it stands for loads (docs/04
//! §9.8 *Skeleton*, §11.3). AccessKit's busy flag has no GPUI builder, so it goes through the
//! same slot as every pressable's disabled and busy marks (`wire::a11y_slot`). Live regions
//! have their own helper beside this one ([`super::live`]).

use gpui::{A11ySubtreeBuilder, Div, Stateful, accesskit};

use super::wire::a11y_slot;

/// Marks `element` busy: screen readers hear that what it holds is still loading. It needs an
/// id, a role (a group) and a name. GPUI keeps one synthetic-children closure per element:
/// don't combine this with a [`super::Press`], a field, a live region or a modal on the same
/// element.
#[must_use]
pub fn busy_region(element: Stateful<Div>) -> Stateful<Div> {
    a11y_slot(
        element,
        false,
        false,
        Some(Box::new(|b: &mut A11ySubtreeBuilder| {
            mark_busy(b.parent_node());
        })),
    )
}

fn mark_busy(node: &mut accesskit::Node) {
    node.set_busy();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_readers_hear_a_loading_region_as_busy() {
        let mut node = accesskit::Node::new(accesskit::Role::Group);
        assert!(!node.is_busy());
        mark_busy(&mut node);
        assert!(node.is_busy());
    }
}

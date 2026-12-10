//! The Gallery's pages: four fixed ones, then one per registered component, in the
//! registry's order.

use gpui::SharedString;
use kizuna_ui_kit::registry::{COMPONENTS, Entry};

/// A page of the Gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// The press core's states (K2).
    Foundation,
    /// Every token of the active theme.
    Theme,
    /// Every bundled icon in the identity's weight, and the icon moments (K10).
    Icons,
    /// Every registered component, with its scope, status and preview.
    Registry,
    /// One registered component, by its index in the registry.
    Component(usize),
}

impl Page {
    /// Every page, in the sidebar's order.
    #[must_use]
    pub fn all() -> Vec<Self> {
        [Self::Foundation, Self::Theme, Self::Icons, Self::Registry]
            .into_iter()
            .chain((0..COMPONENTS.len()).map(Self::Component))
            .collect()
    }

    /// The registry entry a component page shows.
    #[must_use]
    pub fn entry(self) -> Option<&'static Entry> {
        match self {
            Self::Component(index) => COMPONENTS.get(index),
            Self::Foundation | Self::Theme | Self::Icons | Self::Registry => None,
        }
    }

    /// Its name in the sidebar and as its heading.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Foundation => "Foundation",
            Self::Theme => "Theme",
            Self::Icons => "Icons",
            Self::Registry => "Registry",
            Self::Component(_) => self.entry().map_or("", |entry| entry.name),
        }
    }

    /// Its sidebar item's id (`page-Theme`), also the tests' selector.
    #[must_use]
    pub fn id(self) -> SharedString {
        format!("page-{}", self.name()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registered_component_has_a_page_and_ids_are_unique() {
        let pages = Page::all();
        assert_eq!(pages.len(), 4 + COMPONENTS.len());
        for (index, entry) in COMPONENTS.iter().enumerate() {
            assert_eq!(
                Page::Component(index).entry().map(|e| e.name),
                Some(entry.name)
            );
        }
        for (i, page) in pages.iter().enumerate() {
            assert!(!page.name().is_empty());
            assert!(
                pages[..i].iter().all(|p| p.id() != page.id()),
                "{page:?}'s id is unique"
            );
        }
    }
}

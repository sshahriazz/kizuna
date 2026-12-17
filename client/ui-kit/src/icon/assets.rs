//! The embedded icon files, served to GPUI (docs/04 §8.5), and the Kizuna mark's
//! ([`crate::mark::PATH`], §8.1). An app hands [`Assets`] to `Application::with_assets` (an app
//! with assets of its own serves `icons/` and `mark/` from it), and GPUI loads an icon once per
//! path and size into its sprite atlas.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use super::{Icon, IconWeight};

/// The weights the kit embeds, in the tokens' order (`shared.icons.ships`): every built-in
/// identity's weight and mark weight (regular always), and fill for the active set.
pub const SHIPPED: [IconWeight; 4] = [
    IconWeight::Light,
    IconWeight::Regular,
    IconWeight::Fill,
    IconWeight::Duotone,
];

/// Phosphor's MIT licence, shipped in the app's notices (About → Open-source licences).
pub const LICENCE: &str = include_str!("../../assets/icons/LICENSE");

/// What GPUI asks for an icon by: `icons/<weight>/<name>.svg`.
const PREFIX: &str = "icons/";

/// The kit's embedded icons and the mark as a GPUI asset source.
#[derive(Debug, Clone, Copy, Default)]
pub struct Assets;

impl Assets {
    /// The embedded file at `path` (`icons/regular/bell.svg`), if there is one.
    #[must_use]
    pub fn find(path: &str) -> Option<&'static [u8]> {
        if path == crate::mark::PATH {
            return Some(crate::mark::BYTES);
        }
        let (weight, file) = path.strip_prefix(PREFIX)?.split_once('/')?;
        let weight = SHIPPED.into_iter().find(|w| w.id() == weight)?;
        Icon::from_name(file.strip_suffix(".svg")?)?.bytes(weight)
    }

    /// Every embedded file's path: the icons in [`SHIPPED`] and then [`Icon::ALL`] order, then
    /// the mark.
    pub fn paths() -> impl Iterator<Item = &'static str> {
        SHIPPED
            .into_iter()
            .flat_map(|weight| Icon::ALL.iter().filter_map(move |icon| icon.file(weight)))
            .chain(std::iter::once(crate::mark::PATH))
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::find(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Self::paths()
            .filter(|p| p.starts_with(path))
            .map(SharedString::new_static)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_an_icon_names_is_served_and_nothing_else() {
        for path in Assets::paths() {
            let bytes = Assets.load(path).ok().flatten();
            assert!(bytes.is_some_and(|b| !b.is_empty()), "{path}");
        }
        assert_eq!(
            Assets::paths().count(),
            Icon::ALL.len() * 3 + Icon::ALL.iter().filter(|i| i.has_active()).count() + 1,
            "every icon file, and the mark"
        );
        for missing in [
            "icons/fill/bell.svg",
            "icons/thin/bell.svg",
            "icons/regular/star.svg",
            "icons/regular/bell",
            "fonts/regular/bell.svg",
            "icons/regular",
            "mark/kizuna-mark",
            "mark/kizuna.svg",
        ] {
            assert!(Assets::find(missing).is_none(), "{missing}");
        }
        let fill: Vec<String> = Assets
            .list("icons/fill/")
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(fill, ["icons/fill/bookmark.svg", "icons/fill/pin.svg"]);
    }

    #[test]
    fn the_licence_is_phosphors_mit() {
        assert!(LICENCE.starts_with("MIT License"));
        assert!(LICENCE.contains("Copyright (c) 2023 Phosphor Icons"));
        assert!(LICENCE.contains("The above copyright notice and this permission notice"));
    }
}

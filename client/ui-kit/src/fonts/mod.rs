//! The bundled fonts (docs/04 §3.6, `assets/fonts/README.md`): every identity's static TrueType
//! files, stored deflated (build.rs) and registered with GPUI's text system the first time their
//! identity is shown, so a person who never leaves Matsuri never unpacks Sumi. [`covers`] says
//! whether a face draws a title whole (the title fallback, docs/04 §3.1).

mod coverage;
mod fallback;

use std::borrow::Cow;
use std::io::Read as _;

use gpui::{App, Global};

use crate::tokens::{Face, Identity};

pub use coverage::covers;
pub use fallback::{cjk_fallback, platform_fallbacks};

mod packed {
    include!(concat!(env!("OUT_DIR"), "/fonts.rs"));
}

/// `(file name, text)` of every bundled font licence (also in the app's notices).
pub const LICENCES: &[(&str, &str)] = packed::LICENCES;

/// The faces an identity draws with, each once (a title face may be the text face).
#[must_use]
pub(crate) fn faces(identity: Identity) -> Vec<&'static Face> {
    let faces = &identity.tokens().type_.faces;
    let mut out: Vec<&'static Face> = Vec::with_capacity(3);
    for face in [&faces.text, &faces.title, &faces.code] {
        if !out.iter().any(|seen| seen.family == face.family) {
            out.push(face);
        }
    }
    out
}

/// `(file name, bytes)` of an identity's font files, unpacked (a few ms).
///
/// # Panics
/// If the tokens name a file that is not bundled, or build.rs packed one badly (the tests
/// catch both).
#[must_use]
pub(crate) fn unpacked(identity: Identity) -> Vec<(&'static str, Vec<u8>)> {
    faces(identity)
        .into_iter()
        .flat_map(|face| face.files.iter().copied())
        .map(|name| (name, unpack(name)))
        .collect()
}

fn unpack(name: &str) -> Vec<u8> {
    let (_, packed) = packed::PACKED
        .iter()
        .find(|(file, _)| *file == name)
        .unwrap_or_else(|| panic!("{name} is not in assets/fonts"));
    let mut bytes = Vec::with_capacity(packed.len() * 2);
    flate2::read::DeflateDecoder::new(*packed)
        .read_to_end(&mut bytes)
        .unwrap_or_else(|error| panic!("{name} was packed badly: {error}"));
    bytes
}

/// Which identities' fonts were offered to the text system (once each, even if it refused).
#[derive(Default)]
struct Registered([bool; Identity::ALL.len()]);

impl Global for Registered {}

/// Registers an identity's fonts with GPUI's text system, once per identity: a failed attempt
/// is not repeated (the OS fallback draws the text, and adding the same files again would not
/// help).
///
/// # Errors
/// If the platform text system rejects a font file (the first time only).
pub fn register(identity: Identity, cx: &mut App) -> gpui::Result<()> {
    let index = Identity::ALL
        .iter()
        .position(|i| *i == identity)
        .unwrap_or_default();
    if std::mem::replace(&mut cx.default_global::<Registered>().0[index], true) {
        return Ok(());
    }
    let fonts = unpacked(identity)
        .into_iter()
        .map(|(_, bytes)| Cow::Owned(bytes))
        .collect();
    cx.text_system().add_fonts(fonts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_file_is_bundled_truetype() {
        for identity in Identity::ALL {
            for (name, bytes) in unpacked(identity) {
                assert_eq!(
                    &bytes[..4],
                    &[0, 1, 0, 0],
                    "{name} is not TrueType (docs/04 §3.6)"
                );
            }
        }
    }

    #[test]
    fn every_bundled_file_belongs_to_a_face_and_has_its_licence() {
        let faces: Vec<&Face> = Identity::ALL.into_iter().flat_map(faces).collect();
        for (file, _) in packed::PACKED {
            assert!(
                faces.iter().any(|face| face.files.contains(file)),
                "{file} is bundled but no face uses it"
            );
        }
        for face in faces {
            let licence = LICENCES.iter().find(|(name, _)| *name == face.licence);
            let (_, text) =
                licence.unwrap_or_else(|| panic!("{}: no {}", face.family, face.licence));
            assert!(text.contains("SIL Open Font License"), "{}", face.licence);
            if let Some(reserved) = face.reserved_name {
                assert!(
                    text.contains(reserved),
                    "{}: the licence reserves {reserved}",
                    face.family
                );
            }
        }
    }

    /// Every (face, weight, italic) a role, a variant, the italics, the initials, a tile's
    /// monogram or the title fallback asks for is a bundled style of that face, so the text
    /// system never synthesises one (Washi never asks for 500).
    #[test]
    fn every_style_asked_for_is_bundled() {
        use crate::tokens::{FaceRole, FaceStyle};
        for identity in Identity::ALL {
            let type_ = &identity.tokens().type_;
            let mut asks: Vec<(FaceRole, f32, bool, String)> = Vec::new();
            for (name, role) in crate::tokens::TypeSet::<()>::NAMES
                .iter()
                .zip(type_.roles.fields())
            {
                asks.push((role.face, role.weight, false, (*name).to_owned()));
                if role.face == FaceRole::Text {
                    let italic = type_.faces.text.nearest_italic(role.weight);
                    let italic = italic.unwrap_or_else(|| panic!("{identity:?}: no italic"));
                    asks.push((role.face, italic, true, format!("{name} italic")));
                }
            }
            for (fw, what) in [
                (type_.initials, "initials"),
                (type_.tile_monogram, "tile monogram"),
                (type_.title_fallback, "title fallback"),
            ] {
                asks.push((fw.face, fw.weight, false, what.to_owned()));
            }
            for (face, weight, italic, what) in asks {
                let styles = type_.faces.get(face).styles;
                assert!(
                    styles.contains(&FaceStyle { weight, italic }),
                    "{identity:?} {what}: {face:?} {weight} italic={italic} is not bundled"
                );
            }
        }
    }

    #[test]
    fn fonts_register_once_per_identity() {
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            register(Identity::Sumi, cx).expect("the fonts register");
            assert!(cx.global::<Registered>().0[2]);
            assert!(!cx.global::<Registered>().0[0]);
            register(Identity::Sumi, cx).expect("a second call does nothing");
        });
    }
}

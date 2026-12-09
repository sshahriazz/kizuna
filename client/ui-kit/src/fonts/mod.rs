//! The bundled fonts (docs/04 §3.6, `assets/fonts/README.md`): every identity's static TrueType
//! files, stored deflated (build.rs) and registered with GPUI's text system the first time their
//! identity is shown, so a person who never leaves Matsuri never unpacks Sumi.

mod fallback;

use std::borrow::Cow;
use std::io::Read as _;

use gpui::{App, Global};

use crate::tokens::{Face, Identity};

pub use fallback::{cjk_fallback, platform_fallbacks};

mod packed {
    include!(concat!(env!("OUT_DIR"), "/fonts.rs"));
}

/// `(file name, text)` of every bundled font licence (also in the app's notices).
pub const LICENCES: &[(&str, &str)] = packed::LICENCES;

/// The faces an identity draws with, each once (a title face may be the text face).
#[must_use]
pub fn faces(identity: Identity) -> Vec<&'static Face> {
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
pub fn unpacked(identity: Identity) -> Vec<(&'static str, Vec<u8>)> {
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

/// Which identities' fonts the text system already has.
#[derive(Default)]
struct Registered([bool; Identity::ALL.len()]);

impl Global for Registered {}

/// Registers an identity's fonts with GPUI's text system, once per identity.
///
/// # Errors
/// If the platform text system rejects a font file.
pub fn register(identity: Identity, cx: &mut App) -> gpui::Result<()> {
    let index = Identity::ALL
        .iter()
        .position(|i| *i == identity)
        .unwrap_or_default();
    if cx.default_global::<Registered>().0[index] {
        return Ok(());
    }
    let fonts = unpacked(identity)
        .into_iter()
        .map(|(_, bytes)| Cow::Owned(bytes))
        .collect();
    cx.text_system().add_fonts(fonts)?;
    cx.global_mut::<Registered>().0[index] = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_file_is_bundled_truetype() {
        for identity in Identity::ALL {
            let started = std::time::Instant::now();
            let fonts = unpacked(identity);
            // An identity switch pays for this once: keep it small.
            assert!(
                started.elapsed().as_millis() < 250,
                "{identity:?}: unpacking took {:?}",
                started.elapsed()
            );
            for (name, bytes) in fonts {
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

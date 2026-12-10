//! Noto's art, rasterised on the CPU (docs/04 §8.8.1 "How the kit draws a still", §8.8.7
//! item 2; R1's verdict): Lottie with `velato` (no default features) into `vello_cpu`, and the
//! stills from `Noto-COLRv1.ttf` with `vello_cpu`'s `text` feature (`glifo`, which draws COLR
//! version 1 paint graphs through `skrifa`). Only with the `noto` feature, and only when
//! `docs/design/kit_emoji.py --art` fetched the art: `build.rs` bundles what is in
//! `assets/emoji` (the Lottie files gzipped as fetched, the font deflated).

mod glyph;
mod lottie;

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::{Arc, Mutex, OnceLock};

use vello_cpu::peniko::{Blob, FontData};

use super::catalog::{Emoji, catalog};
use super::source::{Drawn, EmojiArt, Look, file_key};

/// `FONT` (the deflated font, empty when it wasn't fetched) and `LOTTIE` (`(file key, gzipped
/// Lottie)`), written by `build.rs`.
mod bundled {
    include!(concat!(env!("OUT_DIR"), "/emoji_art.rs"));
}

/// Each animation's rest frame (the frame closest to its still), by file key; a file without
/// one rests on its first frame. Written by the rest-frame tool (`rest_tool.rs`).
const REST: &str = include_str!("../../../assets/emoji/rest.tsv");

/// Parsed animations kept for the next raster of the same emoji (its rest still, then its
/// sheet): parsing is 1.6–2.0 ms (R1).
const PARSED_KEPT: usize = 16;

/// Noto's art.
pub(crate) struct NotoArt {
    font: OnceLock<Option<FontData>>,
    lottie: HashMap<&'static str, &'static [u8]>,
    rest: HashMap<String, f64>,
    parsed: Mutex<Vec<(String, Arc<velato::Composition>)>>,
}

/// The build's Noto art, if any was bundled.
pub(crate) fn noto() -> Option<Arc<dyn EmojiArt>> {
    load().map(|art| Arc::new(art) as Arc<dyn EmojiArt>)
}

fn load() -> Option<NotoArt> {
    if bundled::FONT.is_empty() && bundled::LOTTIE.is_empty() {
        return None;
    }
    let rest = REST
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (key, frame) = l.split_once('\t')?;
            Some((key.to_owned(), frame.trim().parse().ok()?))
        })
        .collect();
    Some(NotoArt {
        font: OnceLock::new(),
        lottie: bundled::LOTTIE.iter().copied().collect(),
        rest,
        parsed: Mutex::new(Vec::new()),
    })
}

impl NotoArt {
    /// The font, inflated on first use.
    fn font(&self) -> Option<&FontData> {
        self.font
            .get_or_init(|| {
                if bundled::FONT.is_empty() {
                    return None;
                }
                let mut bytes = Vec::new();
                flate2::read::DeflateDecoder::new(bundled::FONT)
                    .read_to_end(&mut bytes)
                    .map_err(|e| log::warn!("emoji: the bundled font doesn't inflate: {e}"))
                    .ok()?;
                Some(FontData::new(Blob::from(bytes), 0))
            })
            .as_ref()
    }

    /// `key`'s animation, parsed (or kept from a moment ago).
    fn animation(&self, key: &str) -> Option<Arc<velato::Composition>> {
        if let Ok(kept) = self.parsed.lock()
            && let Some((_, comp)) = kept.iter().find(|(k, _)| k == key)
        {
            return Some(Arc::clone(comp));
        }
        let packed = self.lottie.get(key)?;
        let mut json = Vec::new();
        flate2::read::GzDecoder::new(*packed)
            .read_to_end(&mut json)
            .map_err(|e| log::warn!("emoji: {key}'s animation doesn't unpack: {e}"))
            .ok()?;
        let comp = velato::Composition::from_slice(&json)
            .map_err(|e| log::warn!("emoji: {key}'s animation doesn't parse: {e}"))
            .ok()?;
        let comp = Arc::new(comp);
        if let Ok(mut kept) = self.parsed.lock() {
            if kept.len() >= PARSED_KEPT {
                kept.remove(0);
            }
            kept.push((key.to_owned(), Arc::clone(&comp)));
        }
        Some(comp)
    }
}

impl EmojiArt for NotoArt {
    fn has_stills(&self) -> bool {
        !bundled::FONT.is_empty() && catalog().font().is_some()
    }

    fn has_animation(&self, emoji: &Emoji) -> bool {
        emoji.animated && self.lottie.contains_key(file_key(&emoji.text).as_str())
    }

    fn draw(&self, emoji: &Emoji, look: Look, side: u16, fps: f32) -> Option<Drawn> {
        match look {
            Look::Glyph => {
                let font = self.font()?;
                let metrics = catalog().font()?;
                glyph::still(font, emoji.glyph, metrics, u32::from(side))
            }
            Look::Rest | Look::Sheet => {
                let key = file_key(&emoji.text);
                let comp = self.animation(&key)?;
                let rest = self.rest.get(&key).copied().unwrap_or(comp.frames.start);
                lottie::draw(&comp, rest, look == Look::Sheet, u32::from(side), fps)
            }
        }
    }
}

// Last: the boundary scan stops at the first test item.
#[cfg(test)]
mod rest_tool;
#[cfg(test)]
mod stills_check;

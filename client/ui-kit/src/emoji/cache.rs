//! Emoji art in the app's one picture cache (K22's [`crate::media`]; docs/04 §8.8.6 "Memory"):
//! a keyed view onto it, so emoji are decoded, kept, evicted and freed from the atlas by the same
//! owner as every other picture, within its byte budget.
//!
//! Each picture (an emoji, its look, its device size, the art drawing it and its `emoji-fps`) is
//! a [`MediaSource`] whose loader rasterises it on the background executor
//! ([`EmojiArt::draw`]) and hands back its pixels at the size drawn, so the cache files them
//! unscaled. The cache keeps pixels, not where a sheet's cells are, so the loader also files the
//! picture's [`SheetLayout`] here; a picture is painted only once its layout is known and its
//! size matches it.
//!
//! What this view adds is [`super::assets`]' per-frame upload cap (R1), not a second cache.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use gpui::SharedString;

use super::assets::Key;
use super::catalog::catalog;
use super::sheet::SheetLayout;
use super::source::{EmojiArt, Look, file_key};
use crate::media::{Fetched, MediaSource};

/// The emoji pictures asked for so far: each one's source in the picture cache, and the
/// layouts their loaders filed.
#[derive(Default)]
pub(crate) struct EmojiSources {
    /// Bumped when the art changes, so a new art's pictures never meet the old one's.
    generation: u64,
    sources: HashMap<(Key, u32), MediaSource>,
    /// By the picture's key in the cache.
    layouts: Arc<Mutex<HashMap<SharedString, SheetLayout>>>,
}

impl EmojiSources {
    /// Forgets every source (the art changed). The old pictures leave the cache as any
    /// picture no longer drawn does.
    pub(crate) fn reset(&mut self) {
        self.generation += 1;
        self.sources.clear();
        self.layouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The source of `key` drawn by `art` at `fps` (made once, then shared).
    pub(crate) fn source(&mut self, key: Key, art: &Arc<dyn EmojiArt>, fps: f32) -> MediaSource {
        let generation = self.generation;
        let layouts = Arc::clone(&self.layouts);
        self.sources
            .entry((key, fps.to_bits()))
            .or_insert_with(|| {
                let text = catalog()
                    .get(key.emoji)
                    .map_or_else(String::new, |e| file_key(&e.text));
                let look = match key.look {
                    Look::Glyph => "glyph",
                    Look::Rest => "rest",
                    Look::Sheet => "sheet",
                };
                let name = SharedString::from(format!(
                    "emoji:{generation}:{text}:{look}:{}:{fps}",
                    key.side
                ));
                let art = Arc::clone(art);
                let filed = name.clone();
                MediaSource::fetch(name, move || draw(key, &art, fps, &filed, &layouts)).emoji()
            })
            .clone()
    }

    /// Where the cells of `source`'s picture are, once its loader has drawn it.
    pub(crate) fn layout(&self, source: &MediaSource) -> Option<SheetLayout> {
        self.layouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(source.key())
            .copied()
    }
}

/// The loader: `key` drawn by `art`, its layout filed in `layouts` under `name`, its key in the
/// cache. On the background executor.
fn draw(
    key: Key,
    art: &Arc<dyn EmojiArt>,
    fps: f32,
    name: &SharedString,
    layouts: &Mutex<HashMap<SharedString, SheetLayout>>,
) -> Result<Fetched, String> {
    let emoji = catalog()
        .get(key.emoji)
        .ok_or_else(|| "an emoji the build doesn't know".to_owned())?;
    // A file the rasteriser can't take (velato or vello panicking on it) is a failed raster,
    // never a crash: the emoji then shows its still, or its text.
    let drawn = catch_unwind(AssertUnwindSafe(|| {
        art.draw(emoji, key.look, key.side, fps)
    }))
    .map_err(|_| format!("drawing {:?} art for {} panicked", key.look, emoji.name))?
    .ok_or_else(|| format!("no {:?} art for {}", key.look, emoji.name))?;
    let (width, height) = (drawn.layout.width(), drawn.layout.height());
    layouts
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.clone(), drawn.layout);
    Ok(Fetched::Pixels {
        width,
        height,
        pixels: drawn.rgba,
    })
}

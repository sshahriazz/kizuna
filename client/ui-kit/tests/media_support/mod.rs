//! A headless window drawing pictures through the kit's picture cache: a bench that shows
//! `shown` pictures of a long list from `first` (a chat scrolled through), optionally one more
//! through GPUI's own `img()` and [`media::image_source`], and sources that count their reads
//! (one read per decode).

#![allow(dead_code)]

use std::collections::HashSet;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    Context, Entity, ImageId, IntoElement, ParentElement as _, Pixels, Render, Size, Styled as _,
    TestAppContext, VisualTestContext, Window, div, img, px, size,
};
use image::{ImageFormat, Rgba, RgbaImage};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::media::{self, Fetched, Fit, MediaSource, picture};
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// How many times sources were read: once per decode.
#[derive(Debug, Clone, Default)]
pub struct Reads(Arc<AtomicUsize>);

impl Reads {
    pub fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// A PNG `width` × `height` pixels in one colour.
pub fn png(width: u32, height: u32) -> Arc<[u8]> {
    let image = RgbaImage::from_pixel(width, height, Rgba([40, 120, 200, 255]));
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("a PNG encodes");
    bytes.into_inner().into()
}

/// A source keyed `key` whose bytes are `bytes`, counting its reads in `reads`.
pub fn counted(key: String, bytes: &Arc<[u8]>, reads: &Reads) -> MediaSource {
    let (bytes, reads) = (Arc::clone(bytes), reads.clone());
    MediaSource::fetch(key, move || {
        reads.0.fetch_add(1, Ordering::SeqCst);
        Ok(Fetched::Encoded(bytes.to_vec()))
    })
}

/// One picture the bench draws.
#[derive(Clone)]
pub struct Item {
    pub source: MediaSource,
    pub size: Size<Pixels>,
    pub fit: Fit,
}

/// `count` distinct pictures of the same PNG, `side` logical pixels square, covering.
pub fn items(count: usize, bytes: &Arc<[u8]>, side: f32, reads: &Reads) -> Vec<Item> {
    (0..count)
        .map(|i| Item {
            source: counted(format!("bench:{i}"), bytes, reads),
            size: size(px(side), px(side)),
            fit: Fit::Cover,
        })
        .collect()
}

/// The bench: `shown` of `pictures` from `first`, and `raw` through `img()`.
pub struct Bench {
    pub pictures: Vec<Item>,
    pub first: usize,
    pub shown: usize,
    pub raw: Option<Item>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let end = (self.first + self.shown).min(self.pictures.len());
        let first = self.first.min(end);
        let pictures = self.pictures[first..end]
            .iter()
            .enumerate()
            .map(|(i, item)| {
                picture(("picture", first + i), &item.source, item.size).fit(item.fit)
            });
        let raw = self.raw.as_ref().map(|item| {
            img(media::image_source(&item.source, item.size, item.fit))
                .w(item.size.width)
                .h(item.size.height)
        });
        div().flex().flex_col().children(pictures).children(raw)
    }
}

/// The kit, light, with motion zeroed.
pub fn init(cx: &mut TestAppContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
}

/// The bench in a headless window (scale 2), light, with motion zeroed, showing `shown` of
/// `pictures` from the first; every load it starts has finished.
pub fn open(
    cx: &mut TestAppContext,
    pictures: Vec<Item>,
    shown: usize,
) -> (Entity<Bench>, &mut VisualTestContext) {
    init(cx);
    let (view, cx) = cx.add_window_view(|_, _| Bench {
        pictures,
        first: 0,
        shown,
        raw: None,
    });
    cx.update(|window, _| window.set_window_title("Pictures"));
    cx.simulate_resize(size(px(640.), px(960.)));
    cx.run_until_parked();
    (view, cx)
}

/// Changes the bench, draws it again and lets every load it starts finish.
pub fn change(view: &Entity<Bench>, cx: &mut VisualTestContext, f: impl FnOnce(&mut Bench)) {
    view.update(cx, |bench, cx| {
        f(bench);
        cx.notify();
    });
    cx.run_until_parked();
}

/// Draws the window again with nothing changed.
pub fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// What the picture cache holds.
pub fn snapshot(cx: &mut VisualTestContext) -> media::Snapshot {
    cx.update(|_, cx| media::snapshot(cx))
}

/// How many of `images` have a tile on the window's atlas.
pub fn on_atlas(cx: &mut VisualTestContext, images: &HashSet<ImageId>) -> usize {
    cx.update(|window, _| {
        images
            .iter()
            .filter(|&&id| window.has_image_frame_atlas_entry(id, 0))
            .count()
    })
}

/// The ids of the pictures the cache holds now.
pub fn ids(snapshot: &media::Snapshot) -> HashSet<ImageId> {
    snapshot.images.iter().map(|(id, _)| *id).collect()
}

/// The sizes, in device pixels, of the pictures the cache holds now.
pub fn sizes(snapshot: &media::Snapshot) -> Vec<(u32, u32)> {
    let mut sizes: Vec<_> = snapshot.images.iter().map(|(_, size)| *size).collect();
    sizes.sort_unstable();
    sizes
}

/// The window's accessibility tree, as a screen reader hears it now.
pub fn tree(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    redraw(cx);
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The node with `role` and `label`, which must be there.
pub fn node<'a>(tree: &'a Snapshot, role: &str, label: &str) -> &'a Node {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
}

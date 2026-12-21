//! The Gallery page of pictures: an attachment with its hairline, a grid of four with only its
//! outer corners rounded, avatar pictures at four sizes, a tall picture contained in a square,
//! and a picture held loading and one that fails (with room for "Try again", and without).
//!
//! The pictures are drawn by code, at about twice the size they show on a 2× display, so the
//! page also shows the decode scaled down to the drawn size. They load like any other: the
//! first time the page opens, each shows its box (then its skeleton block) for the moment its
//! decode takes.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Corners, IntoElement as _, ParentElement as _, Pixels, Styled as _, Window,
    div, size,
};

use super::{Fetched, Fit, MediaSource, Picture, picture};
use crate::button::preview::row;
use crate::registry::{Component, Scope, Status};
use crate::{ActiveTheme as _, Theme};

/// An RGB colour of a drawn scene.
type Rgb = [u8; 3];

/// A scene's colours: the sky from top to horizon, the sun, the far and near hills.
pub(super) struct Palette {
    top: Rgb,
    horizon: Rgb,
    sun: Rgb,
    far: Rgb,
    near: Rgb,
}

/// Morning over green hills.
pub(super) const MEADOW: Palette = Palette {
    top: [86, 140, 214],
    horizon: [206, 226, 240],
    sun: [255, 236, 170],
    far: [104, 156, 110],
    near: [58, 110, 70],
};

/// Dusk over dark ridges.
pub(super) const DUSK: Palette = Palette {
    top: [52, 46, 110],
    horizon: [238, 140, 110],
    sun: [255, 210, 140],
    far: [96, 64, 104],
    near: [40, 30, 56],
};

/// Noon over the sea.
pub(super) const COAST: Palette = Palette {
    top: [60, 150, 220],
    horizon: [190, 230, 246],
    sun: [255, 250, 220],
    far: [70, 130, 170],
    near: [30, 90, 130],
};

/// Pale snow, a picture as light as the page (the hairline keeps its edge).
pub(super) const SNOW: Palette = Palette {
    top: [226, 234, 242],
    horizon: [248, 250, 252],
    sun: [255, 255, 255],
    far: [236, 240, 244],
    near: [250, 251, 252],
};

/// A landscape `width` × `height` pixels in `palette`: a sky fading to its horizon, a sun, two
/// rolling hills.
fn scene(width: u32, height: u32, palette: &Palette) -> Fetched {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    // Where each column's hills begin, from the top (0 to 1).
    let hills: Vec<(f32, f32)> = (0..width)
        .map(|x| {
            let fx = x as f32 / w;
            (
                0.58 + 0.08 * (fx * 3.0 + 1.0).sin(),
                0.74 + 0.06 * (fx * 7.0).sin(),
            )
        })
        .collect();
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let fy = y as f32 / h;
        let sky = mix(palette.top, palette.horizon, fy / 0.66);
        for (x, &(far, near)) in hills.iter().enumerate() {
            let (dx, dy) = ((x as f32 / w - 0.72) * w / h, fy - 0.28);
            let colour = if fy > near {
                palette.near
            } else if fy > far {
                palette.far
            } else if dx * dx + dy * dy < 0.008 {
                palette.sun
            } else {
                sky
            };
            pixels.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
        }
    }
    Fetched::Pixels {
        width,
        height,
        pixels,
    }
}

/// `a` toward `b` by `t` (0 to 1).
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let channel = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8;
    [channel(0), channel(1), channel(2)]
}

/// A drawn scene, filed under `key`.
pub(super) fn drawn(
    key: &'static str,
    width: u32,
    height: u32,
    palette: &'static Palette,
) -> MediaSource {
    MediaSource::fetch(key, move || Ok(scene(width, height, palette)))
}

/// `element` above `caption`.
pub(super) fn captioned(
    element: impl gpui::IntoElement,
    caption: &'static str,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s2)
        .child(element)
        .child(crate::text::muted(caption))
        .into_any_element()
}

/// A tile of a two-by-two grid at `(column, row)`: only its corner on the grid's outside is
/// rounded.
fn tile_corners(column: usize, row: usize, radius: Pixels) -> Corners<Pixels> {
    let at = |c: usize, r: usize| {
        if (c, r) == (column, row) {
            radius
        } else {
            Pixels::ZERO
        }
    };
    Corners {
        top_left: at(0, 0),
        top_right: at(1, 0),
        bottom_right: at(1, 1),
        bottom_left: at(0, 1),
    }
}

impl Component for Picture {
    const NAME: &'static str = "Picture";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An image drawn at the size it shows (docs/04 §9.10): \
        decoded and scaled down off the main thread, kept in a bounded cache and freed from \
        the atlas when it leaves view. Attachments, grid tiles, avatar pictures and link-card \
        images; a skeleton block while it loads, and \"Try again\" if it fails.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let (z, s) = (&theme.size, &theme.space);
        let max = z.attachment_max;
        let meadow = drawn("gallery:meadow", 1440, 960, &MEADOW);
        let snow = drawn("gallery:snow", 720, 480, &SNOW);
        let tall = drawn("gallery:tall", 320, 640, &DUSK);
        let broken = MediaSource::bytes("gallery:broken", b"not a picture".as_slice());

        let attachment = picture("attachment", &meadow, size(max, max * (2.0 / 3.0)))
            .hairline()
            .label("Morning over green hills");
        let light = picture("light", &snow, size(max * 0.5, max * (1.0 / 3.0)))
            .hairline()
            .label("Snow");
        let side = (max - s.s1) / 2.0;
        let grid_sources = [
            drawn("gallery:grid-1", 720, 720, &MEADOW),
            drawn("gallery:grid-2", 960, 720, &DUSK),
            drawn("gallery:grid-3", 720, 960, &COAST),
            drawn("gallery:grid-4", 720, 720, &SNOW),
        ];
        let tiles = grid_sources.iter().enumerate().map(|(i, source)| {
            let (column, row) = (i % 2, i / 2);
            picture(("tile", i), source, size(side, side))
                .corners(tile_corners(column, row, theme.radius.md))
                .label("Photo")
        });
        let grid = div().flex().flex_wrap().w(max).gap(s.s1).children(tiles);
        let face = drawn("gallery:face", 400, 400, &COAST);
        let avatars = [z.avatar_20, z.avatar_32, z.avatar_64, z.avatar_96]
            .into_iter()
            .enumerate()
            .map(|(i, side)| {
                picture(("avatar", i), &face, size(side, side))
                    .rounded(theme.corner.avatar.radius(side))
                    .block_at_once()
                    .into_any_element()
            });
        let contained = picture("contain", &tall, size(z.avatar_96, z.avatar_96))
            .fit(Fit::Contain)
            .rounded(theme.radius.sm)
            .label("Dusk over dark ridges");
        let loading = picture("loading", &meadow, size(max * 0.5, max * (1.0 / 3.0)))
            .held_loading()
            .label("Morning over green hills");
        let avatar_loading = picture("avatar-loading", &face, size(z.avatar_64, z.avatar_64))
            .rounded(theme.corner.avatar.radius(z.avatar_64))
            .block_at_once()
            .held_loading();
        // Square, so the words and "Try again" fit at every identity's control size.
        let failed = picture("failed", &broken, size(max * 0.5, max * 0.5));
        let failed_small =
            picture("failed-small", &broken, size(z.control, z.control)).rounded(theme.radius.sm);

        div()
            .flex()
            .flex_col()
            .gap(s.s6)
            .child(row(
                "Attachments, scaled down to the size drawn",
                [
                    captioned(
                        attachment,
                        "Its own shape, within size-attachment-max",
                        &theme,
                    ),
                    captioned(light, "As light as the page: the hairline keeps it", &theme),
                ],
                &theme,
            ))
            .child(row(
                "A grid of four: outer corners only",
                [captioned(grid, "Two columns, space-1 apart", &theme)],
                &theme,
            ))
            .child(row(
                "Avatar pictures and a picture contained",
                avatars.chain([captioned(contained, "Contain: the whole picture", &theme)]),
                &theme,
            ))
            .child(row(
                "Loading and failed",
                [
                    captioned(loading, "Loading: the skeleton block", &theme),
                    captioned(avatar_loading, "An avatar loading", &theme),
                    captioned(failed, "Failed, with room to try again", &theme),
                    captioned(failed_small, "Failed, small: named", &theme),
                ],
                &theme,
            ))
            .into_any_element()
    }
}

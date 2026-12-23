//! A message's images (docs/04 §9.6 "Attachments"): one alone at its own shape within
//! `size-attachment-max` square; several in a grid of two columns `space-1` apart, square
//! cells covering them, the last of an odd count spanning both, only the grid's outer corners
//! rounded (`radius-md`, §4). Every box is sized before its picture loads (from the shape the
//! message says), so the list never jumps.
//!
//! Each image is a picture (skeleton or BlurHash while it loads, the failed well with "Try
//! again"), with a `line-edge` hairline in `border-subtle`; hovered, level 2 and
//! `border-strong` (§4.1). Its file name sits at its bottom-left in a neutral tag (`micro`,
//! `text-secondary` on `bg-control`, cut in the middle when long), as v1 had. Its download
//! button sits at its top-right corner, see-through until the image is hovered or the button
//! has focus, and shown while a download is under way, done or failed; while one is under way
//! a bar runs along the image's bottom. Once saved or given up on, a line under the image says
//! where it went ("Saved to Downloads", "Show in Finder") or why not, with "Try again" — the
//! file card's line ([`super::attachment`]), wrapping under a narrow cell rather than cutting
//! its words (v1 had no such line; its cells were all one height, as the boxes here are: a
//! row's pictures line up, and a caption only adds below its own).
//!
//! **Narrow panes.** The boxes are the largest they may be: in a pane narrower than
//! `size-attachment-max` the grid takes the pane's width and every box shrinks with it, its
//! shape kept; nothing overflows.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Corners, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, SharedString, Size, Styled, Window, div, px, size,
};

use super::attachment::{
    FileCard, OnSave, SaveLook, SaveWords, detail_line, end_button, part_id, tab_stop,
};
use super::picture::picture;
use super::preview_file::{
    FilePreview, PREVIEW, PreviewLook, offered, preview_bar, preview_button, previewable,
    shown_look,
};
use super::source::{Fit, MediaSource, fit_within};
use crate::button::IconButtonSize;
use crate::status::progress_bar;
use crate::theme::Elevation;
use crate::{ActiveTheme as _, TypographyExt as _};

/// The hover group of one image.
const GROUP: &str = "attachment-image";

/// One image of a grid.
pub struct GridImage {
    /// Where its bytes are.
    pub source: MediaSource,
    /// What stands in while it loads (its BlurHash).
    pub stand_in: Option<MediaSource>,
    /// Not to be read yet (its download link isn't known): drawn loading.
    pub waiting: bool,
    /// Its shape in pixels, upright.
    pub width: u32,
    pub height: u32,
    /// Its file name, on its badge (screen readers hear it in `label`).
    pub name: SharedString,
    /// What screen readers hear for it ("Image beach.jpg, 1200 by 800").
    pub label: SharedString,
    /// How its download stands, its controls' words, and what they do.
    pub look: SaveLook,
    pub words: SaveWords,
    pub on_save: OnSave,
    /// Also done when its picture is tried again.
    pub on_retry: Option<crate::message::OnPress>,
    /// Its Preview (the system's previewer); none where the system has none.
    pub preview: Option<FilePreview>,
}

/// A message's images. Build it with [`image_grid`].
#[derive(IntoElement)]
pub struct ImageGrid {
    id: ElementId,
    images: Vec<GridImage>,
}

/// The grid of `images`, element `id`.
#[must_use]
pub const fn image_grid(id: ElementId, images: Vec<GridImage>) -> ImageGrid {
    ImageGrid { id, images }
}

/// Where cell `i` of `count` sits: its column (0, 1) and whether it spans both, and its row.
const fn place(i: usize, count: usize) -> (usize, bool, usize) {
    let spans = count % 2 == 1 && i == count - 1 && count > 1;
    (i % 2, spans, i / 2)
}

/// The corners cell `i` of `count` rounds by `r` (only the grid's outer ones).
#[must_use]
pub fn cell_corners(i: usize, count: usize, r: Pixels) -> Corners<Pixels> {
    if count <= 1 {
        return Corners::all(r);
    }
    let (col, spans, row) = place(i, count);
    let last_row = (count - 1) / 2;
    let left = col == 0 || spans;
    let right = col == 1 || spans;
    let pick = |on: bool| if on { r } else { px(0.) };
    Corners {
        top_left: pick(row == 0 && left),
        top_right: pick(row == 0 && right),
        bottom_left: pick(row == last_row && left),
        bottom_right: pick(row == last_row && right),
    }
}

/// The box of cell `i` of `count` images in a grid `max` wide with `gap` between cells; one
/// alone takes its own `shape` within `max` square.
#[must_use]
pub fn cell_size(
    i: usize,
    count: usize,
    shape: (u32, u32),
    max: Pixels,
    gap: Pixels,
) -> Size<Pixels> {
    if count <= 1 {
        return fit_within(shape, size(max, max));
    }
    let side = (max - gap) / 2.;
    let (_, spans, _) = place(i, count);
    if spans {
        size(max, side)
    } else {
        size(side, side)
    }
}

/// Whether an image's two buttons (`tool` square, `gap` in from its edges) stand one above the
/// other: side by side they would stick out of a picture this narrow.
fn stacked(picture: Size<Pixels>, tool: Pixels, gap: Pixels) -> bool {
    picture.width < tool * 2. + gap * 2.
}

/// `el` with `corners`.
fn rounded<E: Styled>(el: E, corners: Corners<Pixels>) -> E {
    el.rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_br(corners.bottom_right)
        .rounded_bl(corners.bottom_left)
}

/// The badge with `name` at an image's bottom-left (decorative: its label says the name).
fn name_badge(name: SharedString, theme: &crate::Theme) -> impl IntoElement {
    let (c, s) = (&theme.colors, &theme.space);
    div()
        .absolute()
        .left(s.s2)
        .right(s.s2)
        .bottom(s.s2)
        .flex()
        .child(
            div()
                .flex()
                .items_center()
                .h(theme.size.badge)
                .px(s.s1_5)
                .rounded(theme.radius.xs)
                .bg(c.bg_control)
                .type_style(&theme.text.micro)
                .text_color(c.text_secondary)
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(name),
        )
}

impl RenderOnce for ImageGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let count = self.images.len();
        let (max, gap) = (theme.size.attachment_max, s.s1);
        let lifted = theme.elevation(Elevation::Lifted).to_vec();
        let strong = c.border_strong;
        let edge_width = theme.line.edge;
        let mut cells: Vec<AnyElement> = Vec::with_capacity(count);
        for (i, image) in self.images.into_iter().enumerate() {
            // Under the grid's own id: the cells' Tab stops are kept by id, and two grids side
            // by side (a channel's messages, a preview) must not share one.
            let id = ElementId::NamedChild(
                Arc::new(self.id.clone()),
                SharedString::from(format!("image-{i}")),
            );
            let corners = cell_corners(i, count, theme.radius.md);
            let box_size = cell_size(i, count, (image.width, image.height), max, gap);
            let fit = if count <= 1 { Fit::Contain } else { Fit::Cover };
            let on_retry = image.on_retry.clone();
            let pic = picture("picture", &image.source, box_size)
                .fluid()
                .fit(fit)
                .corners(corners)
                .hairline()
                .label(image.label)
                .stand_in(image.stand_in)
                .waiting(image.waiting)
                .when_some(on_retry, |p, f| p.on_retry(move |w, cx| f(w, cx)));
            let preview = offered(image.preview, window);
            let focused = [PREVIEW, "save"]
                .into_iter()
                .any(|part| tab_stop(&part_id(&id, part), window, cx).is_focused(window));
            let busy = preview
                .as_ref()
                .is_some_and(|p| !matches!(p.look, PreviewLook::Idle));
            let shown = focused || busy || !matches!(image.look, SaveLook::Idle);
            let look_button = preview
                .as_ref()
                .map(|p| preview_button(&id, p, IconButtonSize::Tool, window, cx));
            let button = end_button(
                &id,
                &image.look,
                &image.words,
                &image.on_save,
                IconButtonSize::Tool,
                window,
                cx,
            );
            let corner = div()
                .absolute()
                .top(s.s1)
                .right(s.s1)
                .rounded(theme.radius.md)
                .bg(c.bg_raised)
                .shadow(theme.elevation(Elevation::Sheet).to_vec())
                // See-through, not hidden, at rest: still a Tab stop, shown as it takes focus.
                .when(!shown, |d| d.opacity(0.))
                .group_hover(GROUP, |st| st.opacity(1.))
                .flex()
                .when(stacked(box_size, theme.size.tool, s.s1), |d| d.flex_col())
                .children(look_button)
                .child(button);
            let bar = match (&image.look, preview_bar(&image.look, preview.as_ref())) {
                (SaveLook::Saving { fraction, .. }, _) => {
                    Some((image.words.progress.clone(), *fraction))
                }
                (_, coming) => coming,
            }
            .map(|(name, fraction)| {
                div()
                    .absolute()
                    .left(s.s2)
                    .right(s.s2)
                    .bottom(s.s2)
                    .child(progress_bar(part_id(&id, "bar"), name, fraction))
            });
            let edge = rounded(
                // Drawn only under the pointer: over the picture's own hairline, it moves no
                // layout (it is absolute).
                div()
                    .absolute()
                    .inset_0()
                    .group_hover(GROUP, move |st| st.border(edge_width).border_color(strong)),
                corners,
            );
            let (look, on_look) = shown_look(
                &id,
                &image.look,
                Some(&image.on_save),
                preview.as_ref(),
                window,
                cx,
            );
            let caption =
                matches!(look, SaveLook::Saved { .. } | SaveLook::Failed { .. }).then(|| {
                    detail_line(
                        &id,
                        &look,
                        &SharedString::default(),
                        (&image.words, on_look.as_ref()),
                        true,
                        window,
                        cx,
                    )
                });
            let badge = (!image.name.is_empty() && bar.is_none())
                .then(|| name_badge(image.name.clone(), &theme));
            let hover_shadow = lifted.clone();
            let frame = div().id(id.clone());
            let frame = rounded(
                previewable(frame, &id, preview.as_ref(), window, cx)
                    .group(GROUP)
                    .relative()
                    .w_full()
                    .max_w(box_size.width)
                    .aspect_ratio(box_size.width / box_size.height)
                    .hover(move |st| st.shadow(hover_shadow.clone())),
                corners,
            )
            .child(div().absolute().inset_0().child(pic))
            .child(edge)
            .children(badge)
            .children(bar)
            .child(corner);
            let (_, spans, _) = place(i, count);
            let cell = div()
                .flex()
                .flex_col()
                .gap(s.s1)
                .min_w_0()
                .when(count > 1 && !spans, |d| d.flex_1())
                .when(count <= 1 || spans, |d| d.w_full())
                .child(frame)
                .children(caption);
            cells.push(cell.into_any_element());
        }
        // Rows of two (the last of an odd count alone, spanning both): each cell takes half
        // the row, so the grid shrinks with a narrow pane.
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut cells = cells.into_iter();
        while let Some(first) = cells.next() {
            let pair = (count > 1).then(|| cells.next()).flatten();
            rows.push(
                div()
                    .flex()
                    .items_start()
                    .gap(gap)
                    .w_full()
                    .child(first)
                    .children(pair)
                    .into_any_element(),
            );
        }
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(gap)
            .w_full()
            .min_w_0()
            .max_w(max)
            .children(rows)
    }
}

/// A message's files: its images in a grid, then a card for each other file, `space-2`
/// apart, after the body. Threads, pins and search draw a message's files with it too.
#[derive(IntoElement)]
pub struct Attachments {
    id: ElementId,
    images: Vec<GridImage>,
    cards: Vec<FileCard>,
}

/// The files of a message, element `id`: `images` in a grid, then `cards`.
#[must_use]
pub const fn attachments(
    id: ElementId,
    images: Vec<GridImage>,
    cards: Vec<FileCard>,
) -> Attachments {
    Attachments { id, images, cards }
}

impl RenderOnce for Attachments {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = &cx.theme().space;
        let grid = (!self.images.is_empty()).then(|| {
            image_grid(
                ElementId::NamedChild(Arc::new(self.id.clone()), "images".into()),
                self.images,
            )
        });
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(s.s2)
            .mt(s.s1_5)
            .min_w_0()
            .children(grid)
            .children(self.cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_picture_stacks_its_buttons() {
        let shape = |w, h| cell_size(0, 1, (w, h), px(360.), px(4.));
        let at = |w, h| stacked(shape(w, h), px(28.), px(4.));
        assert!(!at(1440, 960));
        assert!(at(100, 800), "45 wide: 64 is needed side by side");
        assert!(!at(800, 100), "wide and low: side by side");
        assert!(!stacked(
            cell_size(0, 2, (100, 800), px(360.), px(4.)),
            px(28.),
            px(4.)
        ));
    }

    #[test]
    fn only_the_grid_s_outer_corners_are_rounded() {
        let r = px(8.);
        let z = px(0.);
        // Two: one row.
        let a = cell_corners(0, 2, r);
        let b = cell_corners(1, 2, r);
        assert_eq!(
            (a.top_left, a.top_right, a.bottom_left, a.bottom_right),
            (r, z, r, z)
        );
        assert_eq!(
            (b.top_left, b.top_right, b.bottom_left, b.bottom_right),
            (z, r, z, r)
        );
        // Three: the last spans the bottom row.
        let last = cell_corners(2, 3, r);
        assert_eq!((last.top_left, last.top_right), (z, z));
        assert_eq!((last.bottom_left, last.bottom_right), (r, r));
        let first = cell_corners(0, 3, r);
        assert_eq!(first.bottom_left, z);
        // Four: the middle has none.
        assert_eq!(cell_corners(1, 4, r).bottom_right, z);
        assert_eq!(cell_corners(3, 4, r).bottom_right, r);
        assert_eq!(cell_corners(0, 1, r), Corners::all(r));
    }

    #[test]
    fn boxes_are_sized_before_anything_loads() {
        let (max, gap) = (px(360.), px(4.));
        assert_eq!(
            cell_size(0, 1, (1200, 600), max, gap),
            size(px(360.), px(180.))
        );
        assert_eq!(
            cell_size(0, 1, (100, 50), max, gap),
            size(px(100.), px(50.))
        );
        assert_eq!(
            cell_size(0, 2, (1200, 600), max, gap),
            size(px(178.), px(178.))
        );
        assert_eq!(
            cell_size(2, 3, (10, 10), max, gap),
            size(px(360.), px(178.))
        );
    }
}

//! The upload tile (docs/04 §9.3 "Upload tile"): a file in the composer's attachment tray.
//!
//! - **Tile:** `bg-sunken`, `border-subtle` at `line-edge`, `radius-md`, padding `space-2`,
//!   `space-2` between its parts; no wider than an attachment (`size-attachment-max`).
//! - **Preview:** an icon tile at `size-control-sm`, `file` or `photo` in `info-text` on
//!   `info-bg`; for a picture, the picture itself covering the same box (`radius-sm`), its
//!   skeleton while it decodes, the `photo` tile if it can't be read.
//! - **Name and size:** the name in `small` `text-primary`, cut in the middle (§3.5); under it
//!   the caller's detail ("1.2 of 4.8 MB", "PDF · 2.4 MB") in `caption` `text-muted`, tabular.
//! - **Progress:** a progress bar along the tile's bottom while uploading, set for the sunken
//!   ground: its fill is `accent-text` (`accent-solid` on the track there misses 3:1 in one
//!   identity's light theme; docs/04 §10.3); a failed bar's fill is `danger-text`.
//! - **Remove:** an `x` icon button (`size-tool`), named by the caller ("Remove design.fig").
//! - **Failed:** `alert-circle` and the detail ("Couldn't upload.") in `caption` `danger-text`,
//!   then the caller's "Try again" link, set for the sunken ground: pressed, it keeps the
//!   `bg-hover` layer (`accent-text` on `bg-pressed` there misses 4.5:1 in one light theme).
//!
//! The tile is a group named by the caller ("design.fig, 1.2 of 4.8 MB"); its `x` and its
//! link are Tab stops of their own.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{part_id, tab_stop};
use crate::badge::{TileSize, icon_tile};
use crate::button::{IconButtonSize, icon_button};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::link::link;
use crate::media::{MediaSource, picture};
use crate::scroll::IntoView;
use crate::status::progress_bar;
use crate::theme::Tone;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Given up on: the link's words and what it does.
struct Failed {
    try_again: SharedString,
    on_retry: OnClick,
}

/// An upload tile. Build it with [`upload_tile`].
#[derive(IntoElement)]
pub struct UploadTile {
    id: ElementId,
    name: SharedString,
    detail: SharedString,
    image: bool,
    picture: Option<MediaSource>,
    /// On its way (or where it stopped): how far (0–1), and the bar's name.
    bar: Option<(f32, SharedString)>,
    failed: Option<Failed>,
    remove: Option<(SharedString, OnClick)>,
    a11y_label: Option<SharedString>,
    /// The tray's scroll, which keeps the tile the keyboard is on in sight.
    tray: Option<IntoView>,
}

/// A tile for the file `name`, `detail` under it ("PDF · 2.4 MB"), with element `id`.
#[must_use]
pub fn upload_tile(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> UploadTile {
    UploadTile {
        id: id.into(),
        name: name.into(),
        detail: detail.into(),
        image: false,
        picture: None,
        bar: None,
        failed: None,
        remove: None,
        a11y_label: None,
        tray: None,
    }
}

impl UploadTile {
    /// A picture: its tile shows `photo` (else `file`).
    #[must_use]
    pub const fn image(mut self, image: bool) -> Self {
        self.image = image;
        self
    }

    /// A picture's own pixels in place of its `photo` tile.
    #[must_use]
    pub fn picture(mut self, picture: Option<MediaSource>) -> Self {
        self.picture = picture;
        self
    }

    /// On its way, `fraction` (0–1) of it sent; the bar is named `progress_label`
    /// ("Uploading design.fig").
    #[must_use]
    pub fn uploading(mut self, fraction: f32, progress_label: impl Into<SharedString>) -> Self {
        self.bar = Some((fraction, progress_label.into()));
        self
    }

    /// Given up on: the detail turns `danger-text` after `alert-circle`, then the `try_again`
    /// link ("Try again") doing `on_retry`. With [`UploadTile::uploading`] too, the bar stays
    /// where it stopped, its fill `danger-text`.
    #[must_use]
    pub fn failed(
        mut self,
        try_again: impl Into<SharedString>,
        on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.failed = Some(Failed {
            try_again: try_again.into(),
            on_retry: Box::new(on_retry),
        });
        self
    }

    /// Its `x`, named `label` ("Remove design.fig"): cancels the upload or removes the file.
    #[must_use]
    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.remove = Some((label.into(), Box::new(f)));
        self
    }

    /// In a tray that scrolls as `tray` says.
    pub(super) fn in_tray(mut self, tray: &IntoView) -> Self {
        self.tray = Some(tray.clone());
        self
    }

    /// What screen readers hear for the tile ("design.fig, 1.2 of 4.8 MB"); its name and
    /// detail when not given.
    #[must_use]
    pub fn a11y_label(mut self, label: impl Into<SharedString>) -> Self {
        self.a11y_label = Some(label.into());
        self
    }
}

impl RenderOnce for UploadTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s, t) = (&theme.colors, &theme.space, &theme.text);
        let id = self.id;
        let label = self
            .a11y_label
            .unwrap_or_else(|| SharedString::from(format!("{}, {}", self.name, self.detail)));
        let failed = self.failed.is_some();
        let mut on_it = false;
        let tile = icon_tile(if self.image { Icon::Photo } else { Icon::File })
            .tone(Tone::Info)
            .tile_size(TileSize::Small);
        let preview = match &self.picture {
            Some(source) => {
                let side = TileSize::Small.of(&theme);
                picture(part_id(&id, "picture"), source, gpui::size(side, side))
                    .rounded(theme.radius.sm)
                    .fallback(move |_, _| tile.into_any_element())
                    .into_any_element()
            }
            None => tile.into_any_element(),
        };
        let name = div()
            .min_w_0()
            .type_style(&t.small)
            .text_color(c.text_primary)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_middle()
            .child(self.name);
        let detail_style = t.caption.tabular();
        let detail = div()
            .flex()
            .items_center()
            .gap(s.s1)
            .min_w_0()
            .type_style(&detail_style)
            .text_color(if failed {
                theme.tone(Tone::Danger).text
            } else {
                c.text_muted
            })
            .when(failed, |el| {
                el.child(
                    icon(Icon::AlertCircle)
                        .icon_size(IconSize::Sm)
                        .color(IconColor::Danger),
                )
            })
            .child(div().min_w_0().truncate().child(self.detail));
        let bar = self.bar.map(|(fraction, label)| {
            progress_bar(part_id(&id, "progress"), label, fraction)
                .sunken(true)
                .failed(failed)
        });
        let retry = self.failed.map(
            |Failed {
                 try_again,
                 on_retry,
             }| {
                let focus = tab_stop(&part_id(&id, "retry"), window, cx);
                on_it |= focus.is_focused(window);
                link(part_id(&id, "retry"), try_again)
                    .standalone(true)
                    .sunken(true)
                    .focusable(&focus)
                    .on_click(on_retry)
            },
        );
        let detail = detail.children(retry);
        let remove = self.remove.map(|(label, f)| {
            let focus = tab_stop(&part_id(&id, "remove"), window, cx);
            on_it |= focus.is_focused(window);
            icon_button(part_id(&id, "remove"), Icon::X, label)
                .box_size(IconButtonSize::Tool)
                .focusable(&focus)
                .on_click(f)
        });
        let in_sight = self.tray.map(|tray| {
            let was_on_it = window
                .use_keyed_state(part_id(&id, "on-it"), cx, |_, _| Rc::new(Cell::new(false)))
                .read(cx)
                .clone();
            // Only as the keyboard gets here: the wheel is never fought, a press never moves it.
            if on_it && !was_on_it.get() && window.last_input_was_keyboard() {
                tray.reached();
            }
            was_on_it.set(on_it);
            on_it.then(|| tray.watch())
        });
        let body = div()
            .flex()
            .items_center()
            .gap(s.s2)
            .min_w_0()
            .child(preview)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(name)
                    .child(detail),
            )
            .children(remove);
        div()
            .id(id)
            .role(Role::Group)
            .aria_label(label)
            .relative()
            .flex()
            .flex_col()
            .gap(s.s2)
            .min_w_0()
            .max_w(theme.size.attachment_max)
            .p(s.s2)
            .bg(c.bg_sunken)
            .border(theme.line.edge)
            .border_color(c.border_subtle)
            .rounded(theme.radius.md)
            .child(body)
            .children(bar)
            .children(in_sight.flatten())
    }
}

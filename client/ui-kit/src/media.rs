//! Pictures that are not photos (§9): icon tiles, monograms and stacks of
//! avatars, in one set of sizes and shapes.
//!
//! - [`icon_tile`]: an icon on a rounded square in a [`Tone`]'s tint (a
//!   session's device, an integration, a confirmation's subject);
//! - [`monogram`]: letters on a colour (a workspace, an agent);
//! - [`avatar_stack`]: up to `max` people, overlapping;
//! - [`qr_code`]: a QR code's modules, dark on white in every theme.

use std::rc::Rc;

use gpui::{
    Bounds, Div, ElementId, Hsla, ParentElement, Role, SharedString, Stateful, Styled, canvas, div,
    fill, point, prelude::*, px, size,
};

use crate::avatar::avatar;
use crate::badge::Tone;
use crate::icon::{self, Icon};
use crate::theme::Theme;
use crate::tokens::radius;
use crate::typography::{self, TypographyExt};

/// `icon` centred on a `size` rounded square in `tone`'s tint (`round`: a
/// circle).
pub fn icon_tile(icon: Icon, size: f32, tone: Tone, round: bool, theme: &Theme) -> Div {
    let fg = match tone {
        Tone::Neutral => theme.colors.text_secondary,
        _ => tone.text(theme),
    };
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if round {
                d.rounded_full()
            } else {
                d.rounded(px(if size >= 40.0 { radius::LG } else { radius::MD }))
            }
        })
        .bg(tone.tint(theme))
        .child(icon::icon(icon, fg).size(px((size * 0.5).round().max(12.0))))
}

/// `text` (one or two letters) on `color`, `size` across.
pub fn monogram(text: impl Into<SharedString>, color: Hsla, size: f32, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if size >= 48.0 { radius::XL } else { radius::LG }))
        .bg(color)
        .type_style(if size >= 48.0 {
            &typography::TITLE_2
        } else {
            &typography::BODY_STRONG
        })
        .text_color(theme.colors.text_on_avatar)
        .child(text.into())
}

/// The first `max` of `people` (user id, name), `size` across, each over
/// the last by a quarter; decorative (name the stack's row instead).
pub fn avatar_stack(
    id: impl Into<ElementId>,
    people: &[(&str, &str)],
    size: f32,
    max: usize,
) -> Div {
    let id: ElementId = id.into();
    div()
        .flex_none()
        .flex()
        .children(
            people
                .iter()
                .take(max)
                .enumerate()
                .map(|(i, &(user, name))| {
                    div()
                        .flex_none()
                        .when(i > 0, |d| d.ml(px(-(size / 4.0).round())))
                        .child(
                            avatar(
                                ElementId::NamedInteger(format!("{id}-avatar").into(), i as u64),
                                user.to_owned(),
                                name.to_owned(),
                                size,
                            )
                            .decorative(),
                        )
                }),
        )
}

/// The light border every QR code needs around it, in modules.
const QR_QUIET_ZONE: usize = 4;

/// A QR code at most `size_px` across (whole pixels per module, so a
/// little less): `dark` holds its `width × width` modules row by row
/// (`true`: dark), drawn as quads. Dark on white with a quiet zone in
/// every theme, because scanners need dark on light. An image named
/// `label` for screen readers (say what it opens, and how else to get it).
pub fn qr_code(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    width: usize,
    dark: Rc<[bool]>,
    size_px: f32,
) -> Stateful<Div> {
    let modules = width + 2 * QR_QUIET_ZONE;
    // Whole pixels per module, so neighbouring modules meet exactly.
    let cell = (size_px / modules as f32).floor().max(1.0);
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let inset = cell * QR_QUIET_ZONE as f32;
            let origin = bounds.origin + point(px(inset), px(inset));
            for row in 0..width {
                let line = &dark[row * width..(row + 1) * width];
                let mut col = 0;
                while col < width {
                    if !line[col] {
                        col += 1;
                        continue;
                    }
                    // One quad per run of dark modules.
                    let start = col;
                    while col < width && line[col] {
                        col += 1;
                    }
                    let quad = Bounds::new(
                        origin + point(px(start as f32 * cell), px(row as f32 * cell)),
                        size(px((col - start) as f32 * cell), px(cell)),
                    );
                    window.paint_quad(fill(quad, gpui::black()));
                }
            }
        },
    )
    .size_full();
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(label.into())
        .flex_none()
        .size(px(cell * modules as f32))
        .rounded(px(radius::MD))
        .bg(gpui::white())
        .child(paint)
}

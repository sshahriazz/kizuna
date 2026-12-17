//! The Kizuna mark (docs/04 §8.1, §9.5): Tied K, a cord wrapped once around a post. The kit
//! draws it from its own file, never as an icon: `assets/mark/kizuna-mark.svg`, written by
//! `docs/design/identity/mark.py` (never by hand), embedded here ([`BYTES`]) and served to GPUI
//! by the kit's asset source ([`crate::icon::Assets`]) at [`PATH`].
//!
//! - **One colour:** `accent-solid`, at `size-mark`. The file draws in `currentColor`, so GPUI's
//!   alpha mask takes the token like an icon does.
//! - **The gap where the cord crosses over** is cut by a mask in the file, so the surface under
//!   the mark shows through on any background (resvg, GPUI's SVG renderer, draws `<mask>`; the
//!   tests below rasterise the file to check it).
//! - **Decoration:** hidden from assistive tech, as the window is already named Kizuna.
//! - **Motion** (§7.3 row 69): where a screen shows it, it fades in once, in place, then stays
//!   still ([`Mark::fades_in`]). The caller keeps the [`Presence`] in the small leaf view that
//!   holds the mark, so only that view draws again while it fades.

mod preview;

use std::sync::Arc;

use gpui::{App, InteractiveElement as _, IntoElement, RenderOnce, Styled as _, Window, svg};

use crate::ActiveTheme as _;
use crate::motion::{Presence, choreography};

/// What GPUI asks for the mark by.
pub const PATH: &str = "mark/kizuna-mark.svg";

/// The mark's file, embedded.
pub const BYTES: &[u8] = include_bytes!("../../assets/mark/kizuna-mark.svg");

/// The Kizuna mark at `size-mark` in `accent-solid`, still.
#[must_use]
pub fn mark() -> Mark {
    Mark { fade: None }
}

/// The Kizuna mark; build it with [`mark`].
#[derive(IntoElement)]
pub struct Mark {
    fade: Option<Presence>,
}

impl Mark {
    /// Fades in once, in place, with `fade`: no movement, no scale (§7.3 row 69,
    /// `duration-medium`, `ease-enter`; the reduced fade under reduce motion). Then it stays
    /// still. `fade` is the leaf view's, made with [`Presence::new`] when the screen opens, so
    /// drawing again never replays it.
    #[must_use]
    pub fn fades_in(mut self, fade: &Presence) -> Self {
        self.fade = Some(fade.clone());
        self
    }
}

impl RenderOnce for Mark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let opacity = self.fade.map_or(1.0, |fade| {
            let policy = choreography::launch_mark(&theme.motion).presence;
            fade.sample(true, &policy, window, cx).opacity()
        });
        svg()
            .path(PATH)
            .size(theme.size.mark)
            .flex_none()
            .text_color(theme.colors.accent_solid)
            .opacity(opacity)
            .debug_selector(|| "kizuna-mark".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AssetSource as _, SvgRenderer};

    use super::*;
    use crate::icon::Assets;

    /// The mark rasterised as GPUI does (at twice the scale: 128 px for its 64 grid), and its
    /// alpha at a point of the grid.
    fn alpha_at(x: f32, y: f32) -> u8 {
        let image = SvgRenderer::new(Arc::new(Assets))
            .render_single_frame(BYTES, 1.0)
            .expect("the mark parses and draws");
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (128, 128));
        let bytes = image.as_bytes(0).expect("one frame");
        // Points inside the grid: whole pixels, so the casts are exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (col, row) = ((x * 2.0) as usize, (y * 2.0) as usize);
        bytes[(row * 128 + col) * 4 + 3]
    }

    #[test]
    fn the_file_is_served_at_its_path_in_one_colour() {
        assert_eq!(Assets::find(PATH), Some(BYTES));
        let loaded = Assets.load(PATH).ok().flatten();
        assert_eq!(loaded.as_deref(), Some(BYTES));
        let text = std::str::from_utf8(BYTES).expect("text");
        assert!(text.starts_with("<svg") && text.contains(r#"viewBox="0 0 64 64""#));
        assert!(
            text.contains("docs/design/identity/mark.py"),
            "says who writes it"
        );
        // Every paint is currentColor except the mask's white (kept) and black (cut).
        let paints = text
            .split('"')
            .filter(|s| s.starts_with('#'))
            .collect::<Vec<_>>();
        assert_eq!(paints, ["#fff", "#000"]);
        assert!(!text.contains("rgb") && text.contains("currentColor"));
    }

    #[test]
    fn the_gap_where_the_cord_crosses_shows_the_ground() {
        // On the post, beside the cord's front strand: cut by the mask.
        assert!(alpha_at(22.0, 43.0) < 32, "the gap is open");
        // The front strand itself, where it crosses the post, and out past it.
        assert!(alpha_at(22.0, 39.5) > 223, "the strand crosses over");
        assert!(alpha_at(35.0, 46.5) > 223);
        // The post above and below the crossing, and the back strand.
        assert!(alpha_at(21.5, 20.0) > 223);
        assert!(alpha_at(21.5, 50.0) > 223);
        assert!(alpha_at(39.0, 16.5) > 223, "the back strand");
        // Nothing outside the drawing.
        assert_eq!(alpha_at(5.0, 5.0), 0);
    }
}

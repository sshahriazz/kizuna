//! Showing a row in the middle of the list (docs/04 §7.3 row 22): a jump to a message puts it
//! where the eye lands, with what was said before and after it around it. The keys keep the least
//! scroll (`keys.rs`).
//!
//! A row drawn already is moved by what is missing. One not drawn has no measured place yet: it
//! is brought to the top first, where the list measures the rows above it (its overdraw, more
//! than half a view), and goes to the middle in the next frame ([`TRIES`] at most, since the
//! first and last rows can't reach it).

use gpui::{Bounds, Context, ListOffset, Pixels};

use super::VirtualList;

/// Frames a row jumped to may take to reach the middle.
const TRIES: u8 = 3;

/// Fewer pixels from the middle than this is the middle.
const NEAR: f32 = 1.0;

/// How far the list must scroll for `row` to sit in the middle of `view`. A row taller than the
/// view shows from its top.
fn off_centre(row: Bounds<Pixels>, view: Bounds<Pixels>) -> Pixels {
    if row.size.height > view.size.height {
        return row.top() - view.top();
    }
    row.center().y - view.center().y
}

impl VirtualList {
    /// Makes the row at `position` (in the whole set) active and shows it in the middle of the
    /// list, as near as the list's ends let it. Ignored if it isn't loaded.
    pub fn show_centred(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.loaded_ix(position) else {
            return;
        };
        let len = self.state.item_count();
        if ix + 1 == len && self.after == 0 {
            // The newest row: the bottom, which follows new rows.
            self.go(ix, cx);
            return;
        }
        self.active = Some(ix);
        self.stop_glide();
        self.hints.moved();
        let drawn = self.drawn.borrow().get(ix).map(|d| d.bounds);
        let view = self.state.viewport_bounds();
        if let Some(row) = drawn {
            self.state.scroll_by(off_centre(row, view));
        } else {
            self.state.scroll_to(ListOffset {
                item_ix: ix,
                offset_in_item: Pixels::ZERO,
            });
        }
        self.centring.set(TRIES);
        cx.notify();
    }

    /// After a frame's layout: whether the row jumped to had to move again to reach the middle
    /// (draw once more).
    pub(super) fn centre_on(
        state: &gpui::ListState,
        row: Option<Bounds<Pixels>>,
        tries: &std::cell::Cell<u8>,
    ) -> bool {
        let left = tries.get();
        if left == 0 {
            return false;
        }
        let off = row.map(|row| off_centre(row, state.viewport_bounds()));
        match off {
            Some(off) if f32::from(off).abs() >= NEAR => {
                tries.set(left - 1);
                state.scroll_by(off);
                true
            }
            _ => {
                tries.set(0);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    #[test]
    fn a_row_is_centred_and_one_taller_than_the_view_shows_from_its_top() {
        let view = Bounds::new(point(px(0.0), px(100.0)), size(px(300.0), px(400.0)));
        let row = |top: f32, height: f32| {
            Bounds::new(point(px(0.0), px(top)), size(px(300.0), px(height)))
        };
        assert_eq!(off_centre(row(280.0, 40.0), view), px(0.0));
        assert_eq!(off_centre(row(100.0, 40.0), view), px(-180.0));
        assert_eq!(off_centre(row(150.0, 900.0), view), px(50.0));
    }
}

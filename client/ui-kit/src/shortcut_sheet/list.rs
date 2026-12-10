//! The shortcut sheet's list (docs/04 §9.9): a list box of groups, each under its category's
//! group label, each row an option with its keys as key caps at the end; the line that says
//! nothing matched; and keeping the row with focus in view as the keyboard moves.

use gpui::{
    AnyElement, Bounds, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Role, StatefulInteractiveElement as _, Styled as _, Window, div, point,
};

use super::{NONE_YET, Row, ShortcutSheet, TITLE, no_match};
use crate::focus::{Axis, RovingList, roving};
use crate::heading::{SectionKind, section};
use crate::list_item::{RowKind, RowRole, list_item};
use crate::overlay::TriggerBounds;
use crate::press::{Politeness, live};
use crate::shortcuts::actions::{SelectPageDown, SelectPageUp, SelectPrev};
use crate::shortcuts::key_cap;
use crate::status::inline_empty;
use crate::{Theme, TypographyExt as _};

impl ShortcutSheet {
    /// The list, or the line that says there is nothing to list (heard as it appears).
    pub(super) fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if self.shown.is_empty() {
            let text = if self.query.trim().is_empty() {
                NONE_YET.into()
            } else {
                no_match(&self.query)
            };
            let line = inline_empty("shortcut-sheet-none", text, theme).role(Role::Status);
            return live(line, Politeness::Polite).into_any_element();
        }
        let mut index = 0;
        let mut groups: Vec<AnyElement> = Vec::with_capacity(self.shown.len());
        for group in &self.shown {
            let mut rows: Vec<AnyElement> = Vec::with_capacity(group.rows.len());
            for row in &group.rows {
                rows.push(self.row(row, index, theme));
                index += 1;
            }
            groups.push(
                section(group.category, group.category)
                    .kind(SectionKind::Label)
                    .over_rows()
                    .children(rows)
                    .into_any_element(),
            );
        }
        let list = div()
            .id("shortcut-sheet-rows")
            .role(Role::ListBox)
            .aria_label(TITLE)
            .flex()
            .flex_col()
            .gap(theme.space.section)
            // ↑ on the first row: back to the filter.
            .capture_action(cx.listener(|this, _: &SelectPrev, window, cx| {
                if this.list.focused(window) == Some(0) {
                    let filter = this.filter_focus(cx);
                    window.focus(&filter, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, window, cx| {
                this.page(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, window, cx| {
                this.page(false, window, cx);
            }))
            .children(groups);
        roving(list, Axis::Vertical, roving_list, moved, cx).into_any_element()
    }

    /// Row `index`: the action, its keys at the end; heard as the action and its keys in words.
    fn row(&self, row: &Row, index: usize, theme: &Theme) -> AnyElement {
        let item = list_item(row.id, row.label.clone())
            .kind(RowKind::Menu)
            .role(RowRole::Option)
            .accessible_name(row.spoken.clone())
            .focusable(&self.list.handle(index))
            .end(keys(row, theme));
        div()
            .relative()
            .child(item)
            .children(self.rows.get(index).map(TriggerBounds::track))
            .into_any_element()
    }

    /// The keyboard moved to another row: scroll it into view, using where the rows were drawn
    /// last frame. The first row brings its group label with it (the list's top).
    pub(super) fn follow_focus(&mut self, window: &Window) {
        let focused = self.list.focused(window);
        if focused == self.revealed {
            return;
        }
        self.revealed = focused;
        let Some((index, row)) = focused.and_then(|i| Some((i, self.rows.get(i)?.get()))) else {
            return;
        };
        let view = self.scroll.bounds();
        if row.size.height <= Pixels::ZERO || view.size.height <= Pixels::ZERO {
            return;
        }
        let offset = self.scroll.offset();
        let y = if index == 0 {
            Pixels::ZERO
        } else {
            revealed(offset.y, view, row, self.scroll.max_offset().y)
        };
        if y != offset.y {
            self.scroll.set_offset(point(offset.x, y));
        }
    }

    /// Page Up or Page Down: as many rows as the list shows at once, up or down.
    fn page(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_empty() {
            return;
        }
        self.list.sync(window);
        let view = self.scroll.bounds().size.height;
        let row = self
            .rows
            .first()
            .map_or(Pixels::ZERO, |r| r.get().size.height);
        let step = if row > Pixels::ZERO {
            // Whole rows only; at least one.
            ((view / row).floor() as usize).max(1)
        } else {
            1
        };
        let at = self.list.active();
        let to = if down {
            (at + step).min(self.list.len() - 1)
        } else {
            at.saturating_sub(step)
        };
        self.list.focus(to, window, cx);
        cx.notify();
    }
}

/// The list's roving focus, for [`roving`].
fn roving_list(sheet: &mut ShortcutSheet) -> &mut RovingList {
    &mut sheet.list
}

/// Moving between rows does nothing more: they only say what the keys do.
fn moved(_: &mut ShortcutSheet, _: usize, _: &mut Window, _: &mut Context<ShortcutSheet>) {}

/// A row's keys: one key cap per key press, `space-1` apart, a sequence's caps joined by
/// "then" in `caption`. Drawn only: the row's name says them.
fn keys(row: &Row, theme: &Theme) -> Div {
    let mut keys = div().flex().flex_none().items_center().gap(theme.space.s1);
    for (n, stroke) in row.keys.iter().enumerate() {
        if n > 0 {
            keys = keys.child(
                div()
                    .type_style(&theme.text.caption)
                    .text_color(theme.colors.text_muted)
                    .child("then"),
            );
        }
        keys = keys.child(key_cap(stroke.shown.clone()));
    }
    keys
}

/// The scroll offset (negative as it goes down, as GPUI keeps it) that shows `row` whole inside
/// `view`, moving as little as it can from `offset`, and never past the ends (`max` is how far
/// the content can scroll).
fn revealed(offset: Pixels, view: Bounds<Pixels>, row: Bounds<Pixels>, max: Pixels) -> Pixels {
    let y = if row.top() < view.top() {
        offset + (view.top() - row.top())
    } else if row.bottom() > view.bottom() {
        offset - (row.bottom() - view.bottom())
    } else {
        offset
    };
    y.max(Pixels::ZERO - max).min(Pixels::ZERO)
}

#[cfg(test)]
mod tests {
    use gpui::{px, size};

    use super::*;

    /// A row 32 tall at `top`, in window coordinates.
    fn row_at(top: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(top)), size(px(300.0), px(32.0)))
    }

    #[test]
    fn a_row_out_of_view_scrolls_in_by_as_little_as_it_can() {
        // The view is 100 to 400 in the window; the content can scroll 1000.
        let view = Bounds::new(point(px(0.0), px(100.0)), size(px(300.0), px(300.0)));
        let max = px(1000.0);
        // Already whole in view: nothing moves.
        assert_eq!(revealed(px(-40.0), view, row_at(200.0), max), px(-40.0));
        // Below the view: it comes up until its bottom meets the view's.
        assert_eq!(revealed(px(0.0), view, row_at(390.0), max), px(-22.0));
        // Above the view: it comes down until its top meets the view's.
        assert_eq!(revealed(px(-200.0), view, row_at(60.0), max), px(-160.0));
        // Never past either end.
        assert_eq!(revealed(px(-10.0), view, row_at(-500.0), max), px(0.0));
        assert_eq!(revealed(px(-990.0), view, row_at(900.0), max), px(-1000.0));
    }
}

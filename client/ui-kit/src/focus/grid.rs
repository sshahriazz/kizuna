//! Roving focus over cards laid out in rows (docs/04 §11.2, a forum's posts): one Tab stop; ↑ ↓
//! move a row, staying in their column, ← → a card, Home and End to the ends, and typing jumps
//! to a matching card.

use gpui::{Context, InteractiveElement, Window};

use super::roving::{OnMove, RovingList, keys};
use super::{ROVING_GRID, ROVING_ROW};
use crate::shortcuts::actions::{SelectAbove, SelectBelow};

/// Makes `element` the container of a roving list kept in view `V`, drawn `columns` to a row:
/// as [`super::roving`], with ↑ ↓ moving by a row. In one column ↑ ↓ and ← → do the same.
pub fn grid<E, V>(
    element: E,
    columns: usize,
    list: fn(&mut V) -> &mut RovingList,
    on_move: OnMove<V>,
    cx: &mut Context<V>,
) -> E
where
    E: InteractiveElement,
    V: 'static,
{
    let row = move |down: bool| {
        move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
            let index = list(view).go_row(down, columns, window, cx);
            on_move(view, index, window, cx);
            cx.notify();
        }
    };
    let (below, above) = (row(true), row(false));
    keys(element, list, on_move, cx)
        .key_context(format!("{ROVING_ROW} {ROVING_GRID}").as_str())
        .on_action(cx.listener(move |v, _: &SelectBelow, w, cx| below(v, w, cx)))
        .on_action(cx.listener(move |v, _: &SelectAbove, w, cx| above(v, w, cx)))
}

#[cfg(test)]
mod tests {
    use super::super::Roving;

    #[test]
    fn a_row_down_keeps_the_column_and_stops_at_the_ends() {
        // Two to a row, five cards: 0 1 / 2 3 / 4.
        let mut cards = Roving::new(5, false);
        assert_eq!(cards.step_row(false, 2), 0, "the first row");
        cards.select(1);
        assert_eq!(cards.step_row(true, 2), 3);
        assert_eq!(
            cards.step_row(true, 2),
            4,
            "a shorter last row: its last card"
        );
        assert_eq!(cards.step_row(true, 2), 4, "the last row");
        assert_eq!(cards.step_row(false, 2), 2);
        assert_eq!(cards.step_row(false, 2), 0);
        // One to a row: a list.
        assert_eq!(cards.step_row(true, 1), 1);
        assert_eq!(cards.step_row(true, 0), 2, "never no columns");
        let mut none = Roving::new(0, false);
        assert_eq!(none.step_row(true, 2), 0);
    }
}

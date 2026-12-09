//! The window (rule 2): never more than [`Window::MAX_ROWS`], and a row
//! is built only if it is in view.

use std::cell::Cell;

use crate::{Rows, Window};

#[test]
fn a_window_is_cut_to_the_most_rows_a_model_carries() {
    assert_eq!(Window::new(5, 1_000_000).len(), Window::MAX_ROWS);
    assert_eq!(Window::new(5, 30).len(), 30);
    assert_eq!(Window::of(10..40), Window::new(10, 30));
    let backwards = std::ops::Range { start: 40, end: 10 };
    assert_eq!(Window::of(backwards), Window::new(40, 0), "empty");
    assert!(Window::of(3..3).is_empty());
    assert_eq!(Window::top(12), Window::new(0, 12));
    assert_eq!(Window::new(usize::MAX, 9).end(), usize::MAX, "no overflow");
}

#[test]
fn only_the_rows_in_the_window_are_built() {
    let built = Cell::new(0);
    let rows = Rows::collect(Window::new(100, 5), 10_000, 0..10_000, |index, n: i32| {
        built.set(built.get() + 1);
        (index, n * 2)
    });
    assert_eq!(
        built.get(),
        5,
        "the other 9,995 rows are walked past, never built"
    );
    assert_eq!(rows.start, 100);
    assert_eq!(rows.total, 10_000);
    assert_eq!(
        rows.as_slice(),
        [(100, 200), (101, 202), (102, 204), (103, 206), (104, 208)]
    );
    assert_eq!(
        rows.get(102),
        Some(&(102, 204)),
        "by index in the whole list"
    );
    assert_eq!(rows.get(99), None);
    assert_eq!(rows.get(105), None);
    assert_eq!(
        rows.iter().map(|(i, _)| i).collect::<Vec<_>>(),
        [100, 101, 102, 103, 104]
    );
}

#[test]
fn a_window_past_the_end_holds_what_is_left() {
    let rows = Rows::collect(Window::new(8, 5), 10, 0..10, |_, n| n);
    assert_eq!((rows.start, rows.as_slice()), (8, &[8, 9][..]));
    let rows = Rows::collect(Window::new(50, 5), 10, 0..10, |_, n| n);
    assert_eq!((rows.start, rows.total), (10, 10));
    assert!(rows.as_slice().is_empty());
}

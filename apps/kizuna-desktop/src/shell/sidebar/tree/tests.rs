//! The tree's places and windows.

use super::*;

#[test]
fn places_rows_and_items_agree() {
    let shape = Shape {
        channel_note: true,
        channels: 3,
        dms: 2,
    };
    assert_eq!(shape.len(), 4 + 1 + 3 + 1 + 2);
    assert_eq!(shape.rows(), 4 + 3 + 1 + 2);
    assert_eq!(shape.item(4), Item::ChannelNote);
    assert_eq!(shape.item(5), Item::Channel(0));
    assert_eq!(shape.item(8), Item::DmHeader);
    assert_eq!(shape.item(10), Item::Dm(1));
    for place in 0..shape.len() {
        if let Some(row) = shape.row_of(place) {
            assert_eq!(shape.place_of(row), place);
        }
    }
    assert_eq!(shape.row_of(4), None);
}

#[test]
fn windows_cover_the_screen_and_a_margin_in_steps() {
    // On screen: rows 300..330 of a section starting at 10 with 1,000 rows.
    let w = window_for(&(310..340), 10, 1_000);
    assert!(
        w.start() <= 300 - RowWindow::MARGIN && w.end() >= 330 + RowWindow::MARGIN,
        "{w:?}"
    );
    assert_eq!(w.start() % RowWindow::STEP, 0);
    assert!(w.len() <= RowWindow::MAX_ROWS);
    // Scrolled a few rows: the same window.
    assert_eq!(window_for(&(313..343), 10, 1_000), w);
    // A section above the screen keeps its last rows built; one below, its first.
    let above = window_for(&(500..530), 10, 100);
    assert_eq!(above.end().min(100), 100);
    let below = window_for(&(0..30), 400, 1_000);
    assert_eq!(below.start(), 0);
    assert!(below.len() >= RowWindow::MARGIN);
}

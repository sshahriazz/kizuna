//! The picture comparison `just shots` uses (`tests/shots/main.rs`): runs everywhere, in CI.

#[path = "shots/pixel_diff.rs"]
mod pixel_diff;

use image::{Rgba, RgbaImage};
use pixel_diff::{TOLERANCE, diff};

fn plain(w: u32, h: u32, c: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba(c))
}

#[test]
fn the_same_picture_has_no_changes() {
    let a = plain(8, 6, [20, 30, 40, 255]);
    let d = diff(&a, &a);
    assert_eq!(d.changed, 0);
    assert_eq!(d.bounds, None);
}

#[test]
fn rounding_is_forgiven_but_a_change_is_found_and_boxed() {
    let base = plain(10, 10, [100, 100, 100, 255]);
    let mut new = plain(10, 10, [100 + TOLERANCE, 100, 100, 255]);
    assert_eq!(diff(&base, &new).changed, 0, "within tolerance");
    new.put_pixel(2, 3, Rgba([0, 0, 0, 255]));
    new.put_pixel(6, 7, Rgba([0, 0, 0, 255]));
    let d = diff(&base, &new);
    assert_eq!(d.changed, 2);
    assert_eq!(d.total, 100);
    assert_eq!(d.bounds, Some((2, 3, 5, 5)));
    assert_eq!(d.picture.get_pixel(2, 3), &Rgba([255, 0, 200, 255]));
}

#[test]
fn a_new_size_changes_everything() {
    let d = diff(&plain(4, 4, [0; 4]), &plain(5, 4, [0; 4]));
    assert_eq!(d.changed, 20);
    assert_eq!(d.bounds, Some((0, 0, 5, 4)));
}

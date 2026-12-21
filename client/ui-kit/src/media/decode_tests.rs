//! Pictures crafted to make a decoder allocate far more than their bytes: each is refused from
//! its header, before anything is made.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use super::*;

/// A GIF whose screen is `width` × `height`, with `frames` 1 × 1 frames on it.
fn gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend(width.to_le_bytes());
    b.extend(height.to_le_bytes());
    // A global colour table of two entries (black, white).
    b.extend([0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
    for _ in 0..frames {
        // A graphic control extension (a delay, so it is a frame of an animation).
        b.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]);
        // An image descriptor: at 0, 0, 1 × 1, no local colour table.
        b.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        // Its LZW data: minimum code size 2, one block, then the end.
        b.extend([2, 2, 0x44, 0x01, 0]);
    }
    b.push(0x3B);
    b
}

fn want(animate: bool) -> Want {
    Want {
        animate,
        ..Want::new(64, 64, Fit::Cover)
    }
}

#[test]
fn a_gif_claiming_a_huge_screen_is_refused_not_allocated() {
    let bomb = gif(u16::MAX, u16::MAX, 3);
    assert!(bomb.len() < 100, "a few bytes");
    let began = Instant::now();
    assert!(animation(&bomb, want(true)).is_none());
    assert!(decode(&bomb).is_err());
    let origin = Origin::Bytes(Arc::from(bomb.into_boxed_slice()));
    assert!(run(&origin, want(true), &AtomicBool::new(false)).is_err());
    assert!(run(&origin, want(false), &AtomicBool::new(false)).is_err());
    assert!(began.elapsed().as_secs() < 2, "nothing big was made");
}

#[test]
fn a_small_animation_still_plays_and_canvases_are_bounded() {
    let small = gif(16, 16, 3);
    assert!(animation(&small, want(true)).is_some(), "three frames play");
    assert!(fits(SIDE_MAX, 4096));
    assert!(!fits(SIDE_MAX + 1, 1));
    assert!(
        !fits(SIDE_MAX, SIDE_MAX),
        "256 MB of pixels is over the budget"
    );
}

#[test]
fn files_over_the_read_cap_are_not_read() {
    let dir = std::env::temp_dir().join(format!("kizuna-decode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_default();
    let path = dir.join("huge.png");
    let file = std::fs::File::create(&path).expect("a file");
    file.set_len(READ_MAX + 1).expect("sparse");
    assert!(read_capped(&path).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

//! BlurHash (<https://blurha.sh>, the algorithm's own spec): a picture as a few cosine
//! components in a short base-83 string, sent with a file's preview (slice 11.2) so a reader
//! sees its colours before the picture loads. [`encode`] runs on the sender's device as the
//! preview is made; [`decode`] makes the small stand-in drawn under a picture while it loads
//! ([`super::Picture::stand_in`], [`stand_in`]).

use std::f32::consts::PI;

use super::source::{Fetched, MediaSource};

const DIGITS: &[u8; 83] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";

/// The side a stand-in is decoded at: blurred anyway, and scaled up as it is drawn.
const STAND_IN_SIDE: u32 = 32;

fn srgb_to_linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    // In 0..=255 after the clamp.
    (s * 255.0 + 0.5) as u8
}

fn sign_pow(v: f32, exp: f32) -> f32 {
    v.abs().powf(exp).copysign(v)
}

fn push83(out: &mut String, value: u32, length: u32) {
    for i in 1..=length {
        let digit = (value / 83u32.pow(length - i)) % 83;
        out.push(char::from(DIGITS[digit as usize]));
    }
}

fn read83(text: &str) -> Option<u32> {
    text.bytes().try_fold(0u32, |acc, b| {
        let digit = DIGITS.iter().position(|d| *d == b)?;
        acc.checked_mul(83)?.checked_add(u32::try_from(digit).ok()?)
    })
}

/// The BlurHash of `rgba` (`width` × `height`, 8-bit RGBA rows) with `x` × `y` components
/// (each 1 to 9); `None` for no pixels or components out of range.
#[must_use]
pub fn encode(rgba: &[u8], width: u32, height: u32, x: u32, y: u32) -> Option<String> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || !(1..=9).contains(&x) || !(1..=9).contains(&y) {
        return None;
    }
    if rgba.len() < w * h * 4 {
        return None;
    }
    let linear: Vec<[f32; 3]> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .take(w * h)
        .map(|p| {
            [
                srgb_to_linear(p[0]),
                srgb_to_linear(p[1]),
                srgb_to_linear(p[2]),
            ]
        })
        .collect();
    let mut factors = Vec::with_capacity((x * y) as usize);
    for j in 0..y {
        for i in 0..x {
            let norm = if i == 0 && j == 0 { 1.0 } else { 2.0 };
            let mut sum = [0.0f32; 3];
            for py in 0..h {
                let cy = (PI * j as f32 * py as f32 / h as f32).cos();
                for px in 0..w {
                    let basis = norm * (PI * i as f32 * px as f32 / w as f32).cos() * cy;
                    let p = linear[py * w + px];
                    for c in 0..3 {
                        sum[c] += basis * p[c];
                    }
                }
            }
            let scale = 1.0 / (w * h) as f32;
            factors.push(sum.map(|v| v * scale));
        }
    }
    let mut out = String::with_capacity(4 + 2 * factors.len());
    push83(&mut out, (x - 1) + (y - 1) * 9, 1);
    let ac = &factors[1..];
    let max = ac
        .iter()
        .flat_map(|f| f.iter().copied())
        .fold(0.0f32, |m, v| m.max(v.abs()));
    let quantised = if ac.is_empty() {
        0
    } else {
        ((max * 166.0 - 0.5).floor().clamp(0.0, 82.0)) as u32
    };
    let max = (quantised as f32 + 1.0) / 166.0;
    push83(&mut out, quantised, 1);
    let dc = factors[0];
    let dc = (u32::from(linear_to_srgb(dc[0])) << 16)
        + (u32::from(linear_to_srgb(dc[1])) << 8)
        + u32::from(linear_to_srgb(dc[2]));
    push83(&mut out, dc, 4);
    for f in ac {
        let q = |v: f32| {
            (sign_pow(v / max, 0.5) * 9.0 + 9.5)
                .floor()
                .clamp(0.0, 18.0) as u32
        };
        push83(&mut out, q(f[0]) * 19 * 19 + q(f[1]) * 19 + q(f[2]), 2);
    }
    Some(out)
}

/// `hash` decoded to `width` × `height` 8-bit RGBA, opaque; `None` if it isn't a BlurHash.
#[must_use]
pub fn decode(hash: &str, width: u32, height: u32) -> Option<Vec<u8>> {
    if !hash.is_ascii() || hash.len() < 6 || width == 0 || height == 0 {
        return None;
    }
    let size = read83(&hash[..1])?;
    let (x, y) = (size % 9 + 1, size / 9 + 1);
    if hash.len() != 4 + 2 * (x * y) as usize {
        return None;
    }
    let max = (read83(&hash[1..2])? as f32 + 1.0) / 166.0;
    let dc = read83(&hash[2..6])?;
    let mut colours = vec![[
        srgb_to_linear((dc >> 16) as u8),
        srgb_to_linear((dc >> 8) as u8),
        srgb_to_linear(dc as u8),
    ]];
    for k in 1..(x * y) as usize {
        let at = 4 + k * 2;
        let v = read83(&hash[at..at + 2])?;
        let q = |n: u32| sign_pow((n as f32 - 9.0) / 9.0, 2.0) * max;
        colours.push([q(v / (19 * 19)), q((v / 19) % 19), q(v % 19)]);
    }
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(w * h * 4);
    for py in 0..h {
        for px in 0..w {
            let mut c = [0.0f32; 3];
            for j in 0..y as usize {
                let cy = (PI * j as f32 * py as f32 / h as f32).cos();
                for i in 0..x as usize {
                    let basis = (PI * i as f32 * px as f32 / w as f32).cos() * cy;
                    let colour = colours[j * x as usize + i];
                    for n in 0..3 {
                        c[n] += colour[n] * basis;
                    }
                }
            }
            out.extend([
                linear_to_srgb(c[0]),
                linear_to_srgb(c[1]),
                linear_to_srgb(c[2]),
                255,
            ]);
        }
    }
    Some(out)
}

/// A picture of `hash` to stand in while a picture loads (`None` if it isn't a BlurHash):
/// decoded small on the background executor, filed under the hash.
#[must_use]
pub fn stand_in(hash: &str) -> Option<MediaSource> {
    // Checked here so a bad one never files a load.
    decode(hash, 1, 1)?;
    let owned = hash.to_owned();
    let source = MediaSource::fetch(format!("blurhash:{hash}"), move || {
        let side = STAND_IN_SIDE;
        decode(&owned, side, side)
            .map(|pixels| Fetched::Pixels {
                width: side,
                height: side,
                pixels,
            })
            .ok_or_else(|| "not a BlurHash".to_owned())
    });
    Some(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture half red, half blue, left to right.
    fn halves(w: u32, h: u32) -> Vec<u8> {
        (0..h)
            .flat_map(|_| {
                (0..w).map(move |x| {
                    if x < w / 2 {
                        [255, 0, 0, 255]
                    } else {
                        [0, 0, 255, 255]
                    }
                })
            })
            .flatten()
            .collect()
    }

    #[test]
    fn a_hash_round_trips_to_the_picture_s_colours() {
        let pixels = halves(32, 16);
        let hash = encode(&pixels, 32, 16, 4, 3).expect("a hash");
        assert_eq!(hash.len(), 4 + 2 * 12);
        assert!(hash.bytes().all(|b| DIGITS.contains(&b)), "base 83 only");
        let back = decode(&hash, 8, 4).expect("decodes");
        let left = &back[0..4];
        let right = &back[(8 - 1) * 4..8 * 4];
        assert!(left[0] > left[2], "red on the left: {left:?}");
        assert!(right[2] > right[0], "blue on the right: {right:?}");
        assert_eq!(back.len(), 8 * 4 * 4);
    }

    #[test]
    fn a_known_hash_decodes_and_bad_ones_dont() {
        assert!(decode("LEHV6nWB2yk8pyo0adR*.7kCMdnj", 4, 3).is_some());
        assert!(
            decode("LEHV6nWB2yk8pyo0adR*.7kCMdn", 4, 3).is_none(),
            "short"
        );
        assert!(decode("", 4, 3).is_none());
        assert!(decode("LEHV6nWB2yk8pyo0adR*.7kCMdñ", 4, 3).is_none());
        assert!(stand_in("nope").is_none());
        assert!(encode(&[], 0, 0, 4, 3).is_none());
        assert!(encode(&halves(2, 2), 2, 2, 10, 3).is_none());
    }
}

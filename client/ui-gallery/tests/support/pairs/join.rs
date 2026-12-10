//! Joining pair lists, for the family files whose lists share their parts.

use super::{Pair, text};

/// `a` then `b`, as one array of `N` pairs (`N` is their lengths added).
pub(super) const fn concat<const N: usize>(a: &[Pair], b: &[Pair]) -> [Pair; N] {
    assert!(a.len() + b.len() == N, "N is the two lengths added");
    let mut out = [text("", ""); N];
    let mut i = 0;
    while i < N {
        out[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    out
}

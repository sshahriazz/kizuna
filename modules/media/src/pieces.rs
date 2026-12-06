//! How a file is cut and framed when stored (docs/03 §5.7): its plaintext
//! in [`CHUNK`]-byte chunks (the last shorter; an empty file is one empty
//! chunk), each sealed on its own and stored as `nonce ‖ ciphertext+tag`.
//! Every chunk's associated data binds it to its file, its key, its place
//! and whether it ends the file ([`aad`]), so chunks can't be swapped,
//! reordered, moved to another file or cut off unnoticed.
//!
//! [`Pieces`] cuts a stream of bytes into pieces of known lengths: the
//! plaintext chunks on the way in, the stored frames on the way out.

use bytes::{Bytes, BytesMut};
use uuid::Uuid;

/// Plaintext bytes per chunk.
pub const CHUNK: usize = 64 * 1024;
/// The nonce before each chunk's ciphertext.
pub const NONCE: usize = 12;
/// The authentication tag after it.
pub const TAG: usize = 16;
/// A frame's bytes beyond its plaintext.
pub const OVERHEAD: usize = NONCE + TAG;

const DOMAIN: &[u8] = b"kizuna/media/v1/chunk";

/// How many chunks a file of `size` bytes has (at least one).
#[must_use]
pub fn chunks(size: u64) -> u64 {
    size.div_ceil(CHUNK as u64).max(1)
}

/// The stored size of a file of `size` bytes.
#[must_use]
pub fn stored_size(size: u64) -> u64 {
    size + chunks(size) * OVERHEAD as u64
}

/// The associated data sealing chunk `index` of `attachment` under `key`.
#[must_use]
pub fn aad(attachment: Uuid, key: Uuid, index: u64, last: bool) -> Vec<u8> {
    let mut aad = Vec::with_capacity(DOMAIN.len() + 16 + 16 + 8 + 1);
    aad.extend_from_slice(DOMAIN);
    aad.extend_from_slice(attachment.as_bytes());
    aad.extend_from_slice(key.as_bytes());
    aad.extend_from_slice(&index.to_be_bytes());
    aad.push(u8::from(last));
    aad
}

/// A stream that wasn't the length it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// More bytes than declared.
    TooLong,
    /// It ended early.
    TooShort,
}

/// The next piece cut from a stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub index: u64,
    pub last: bool,
    pub bytes: Bytes,
}

/// Cuts a stream of a known plaintext size into its chunks
/// ([`Pieces::plaintext`]) or its stored frames ([`Pieces::frames`]).
#[derive(Debug)]
pub struct Pieces {
    size: u64,
    overhead: usize,
    next: u64,
    count: u64,
    /// Bytes the whole stream has, and those taken in so far.
    total: u64,
    pushed: u64,
    buf: BytesMut,
}

impl Pieces {
    /// The plaintext chunks of a file of `size` bytes.
    #[must_use]
    pub fn plaintext(size: u64) -> Self {
        Self::new(size, 0)
    }

    /// The stored frames of a file of `size` plaintext bytes.
    #[must_use]
    pub fn frames(size: u64) -> Self {
        Self::new(size, OVERHEAD)
    }

    fn new(size: u64, overhead: usize) -> Self {
        let count = chunks(size);
        Self {
            size,
            overhead,
            next: 0,
            count,
            total: size + count * overhead as u64,
            pushed: 0,
            buf: BytesMut::new(),
        }
    }

    /// The length of piece `index`.
    fn len_of(&self, index: u64) -> usize {
        let start = index * CHUNK as u64;
        let plain = (self.size - start).min(CHUNK as u64);
        usize::try_from(plain).unwrap_or(CHUNK) + self.overhead
    }

    /// Takes in the stream's next bytes.
    ///
    /// # Errors
    /// `TooLong` once they go past the end.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Cut> {
        let pushed = self.pushed + bytes.len() as u64;
        if pushed > self.total {
            return Err(Cut::TooLong);
        }
        self.pushed = pushed;
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    /// The next whole piece, if its bytes are all in.
    pub fn next_piece(&mut self) -> Option<Piece> {
        if self.next >= self.count {
            return None;
        }
        let len = self.len_of(self.next);
        if self.buf.len() < len {
            return None;
        }
        let piece = Piece {
            index: self.next,
            last: self.next + 1 == self.count,
            bytes: self.buf.split_to(len).freeze(),
        };
        self.next += 1;
        Some(piece)
    }

    /// Whether every piece was taken.
    #[must_use]
    pub fn done(&self) -> bool {
        self.next >= self.count
    }

    /// At the stream's end: every piece must have been taken.
    ///
    /// # Errors
    /// `TooShort` if some are still missing.
    pub fn finish(&self) -> Result<(), Cut> {
        if self.done() {
            Ok(())
        } else {
            Err(Cut::TooShort)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(p: &mut Pieces, input: &[u8], step: usize) -> Vec<Piece> {
        let mut out = Vec::new();
        for part in input.chunks(step.max(1)) {
            p.push(part).unwrap();
            while let Some(piece) = p.next_piece() {
                out.push(piece);
            }
        }
        out
    }

    #[test]
    fn chunks_are_whole_and_the_last_is_marked() {
        let size = CHUNK * 2 + 10;
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let mut p = Pieces::plaintext(size as u64);
        let out = cut(&mut p, &data, 7_000);
        assert_eq!(out.len(), 3);
        assert_eq!(
            out.iter()
                .map(|p| (p.index, p.last, p.bytes.len()))
                .collect::<Vec<_>>(),
            [(0, false, CHUNK), (1, false, CHUNK), (2, true, 10)]
        );
        assert_eq!(out.concat_bytes(), data);
        assert_eq!(p.finish(), Ok(()));
        assert_eq!(p.push(b"x"), Err(Cut::TooLong));
    }

    #[test]
    fn an_exact_multiple_has_no_empty_tail_and_empty_is_one_chunk() {
        let mut p = Pieces::plaintext(CHUNK as u64);
        let out = cut(&mut p, &vec![1; CHUNK], 1000);
        assert_eq!(out.len(), 1);
        assert!(out[0].last);
        let mut empty = Pieces::plaintext(0);
        let piece = empty.next_piece().unwrap();
        assert!(piece.last && piece.bytes.is_empty());
        assert_eq!(empty.finish(), Ok(()));
        assert_eq!(chunks(0), 1);
        assert_eq!(stored_size(0), OVERHEAD as u64);
    }

    #[test]
    fn frames_carry_the_overhead_and_short_streams_are_caught() {
        let size = CHUNK as u64 + 1;
        let stored = stored_size(size);
        assert_eq!(stored, size + 2 * OVERHEAD as u64);
        let mut p = Pieces::frames(size);
        let out = cut(&mut p, &vec![0; usize::try_from(stored).unwrap()], 4096);
        assert_eq!(out[0].bytes.len(), CHUNK + OVERHEAD);
        assert_eq!(out[1].bytes.len(), 1 + OVERHEAD);
        let mut short = Pieces::plaintext(10);
        short.push(b"12345").unwrap();
        assert!(short.next_piece().is_none());
        assert_eq!(short.finish(), Err(Cut::TooShort));
    }

    #[test]
    fn aad_binds_file_key_place_and_end() {
        let (a, k) = (Uuid::now_v7(), Uuid::now_v7());
        let base = aad(a, k, 3, false);
        assert_ne!(base, aad(a, k, 4, false));
        assert_ne!(base, aad(a, k, 3, true));
        assert_ne!(base, aad(Uuid::now_v7(), k, 3, false));
        assert_ne!(base, aad(a, Uuid::now_v7(), 3, false));
    }

    trait Concat {
        fn concat_bytes(&self) -> Vec<u8>;
    }
    impl Concat for Vec<Piece> {
        fn concat_bytes(&self) -> Vec<u8> {
            self.iter().flat_map(|p| p.bytes.iter().copied()).collect()
        }
    }
}

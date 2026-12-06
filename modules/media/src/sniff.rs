//! What a file really is, from its first bytes; never what the app or the
//! filename says. Programs are refused (Windows PE, ELF, Mach-O and
//! universal binaries, scripts with a `#!` line, WebAssembly); everything
//! else is stored, typed by its magic bytes or as `text/plain` (UTF-8, no
//! NULs) or `application/octet-stream`. Only the contract's `INLINE` types
//! are ever shown in place; the rest download as attachments.

/// The sniffing verdict for a file's first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sniffed {
    /// Stored, served as this type.
    Type(&'static str),
    /// A program: refused.
    Program,
}

/// How many first bytes [`sniff`] looks at (more are ignored).
pub const HEAD: usize = 512;

/// Magic bytes at the start, and the type they mean.
const MAGIC: [(&[u8], &str); 14] = [
    (b"\x89PNG\r\n\x1a\n", "image/png"),
    (b"\xff\xd8\xff", "image/jpeg"),
    (b"GIF87a", "image/gif"),
    (b"GIF89a", "image/gif"),
    (b"%PDF-", "application/pdf"),
    (b"\x1a\x45\xdf\xa3", "video/webm"),
    (b"ID3", "audio/mpeg"),
    (b"OggS", "audio/ogg"),
    (b"fLaC", "audio/flac"),
    (b"PK\x03\x04", "application/zip"),
    (b"PK\x05\x06", "application/zip"),
    (b"\x1f\x8b", "application/gzip"),
    (b"7z\xbc\xaf\x27\x1c", "application/x-7z-compressed"),
    (b"Rar!\x1a\x07", "application/vnd.rar"),
];

/// Programs, by their first bytes.
const PROGRAMS: [&[u8]; 9] = [
    b"MZ",               // Windows PE (and DOS)
    b"\x7fELF",          // Linux and most Unix
    b"\xfe\xed\xfa\xce", // Mach-O 32-bit
    b"\xfe\xed\xfa\xcf", // Mach-O 64-bit
    b"\xce\xfa\xed\xfe", // Mach-O 32-bit, little-endian
    b"\xcf\xfa\xed\xfe", // Mach-O 64-bit, little-endian
    b"\xca\xfe\xba\xbe", // Mach-O universal (and Java classes)
    b"#!",               // a script
    b"\0asm",            // WebAssembly
];

/// ISO base media (`....ftyp<brand>`): the brand says which.
fn iso_media(head: &[u8]) -> Option<&'static str> {
    if head.get(4..8)? != b"ftyp" {
        return None;
    }
    Some(match head.get(8..12)? {
        b"avif" | b"avis" => "image/avif",
        b"heic" | b"heix" | b"heim" | b"heis" | b"mif1" | b"msf1" => "image/heic",
        b"qt  " => "video/quicktime",
        b"M4A " | b"M4B " => "audio/mp4",
        _ => "video/mp4",
    })
}

/// RIFF containers: WebP and WAV.
fn riff(head: &[u8]) -> Option<&'static str> {
    if head.get(..4)? != b"RIFF" {
        return None;
    }
    match head.get(8..12)? {
        b"WEBP" => Some("image/webp"),
        b"WAVE" => Some("audio/wav"),
        _ => None,
    }
}

/// MPEG audio without an ID3 tag: a frame sync.
fn mpeg_audio(head: &[u8]) -> bool {
    matches!(head, [0xff, b, ..] if b & 0xe0 == 0xe0 && b & 0x06 != 0)
}

/// Text: valid UTF-8 (a character cut at the end of the head is fine) and
/// no NULs. An empty file is text.
fn text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && head.len() == HEAD,
    }
}

/// What `head` (a file's first bytes, up to [`HEAD`]) is.
#[must_use]
pub fn sniff(head: &[u8]) -> Sniffed {
    let head = &head[..head.len().min(HEAD)];
    if PROGRAMS.iter().any(|m| head.starts_with(m)) {
        return Sniffed::Program;
    }
    // A UTF-8 byte-order mark before `#!` is still a script.
    if head.starts_with(b"\xef\xbb\xbf#!") {
        return Sniffed::Program;
    }
    if let Some((_, t)) = MAGIC.iter().find(|(m, _)| head.starts_with(m)) {
        return Sniffed::Type(t);
    }
    if let Some(t) = iso_media(head).or_else(|| riff(head)) {
        return Sniffed::Type(t);
    }
    if mpeg_audio(head) {
        return Sniffed::Type("audio/mpeg");
    }
    if text(head) {
        return Sniffed::Type("text/plain; charset=utf-8");
    }
    Sniffed::Type("application/octet-stream")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_come_from_the_bytes() {
        let cases: [(&[u8], &str); 12] = [
            (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "image/png"),
            (b"\xff\xd8\xff\xe0\0\x10JFIF", "image/jpeg"),
            (b"GIF89a\x01\0\x01\0", "image/gif"),
            (b"RIFF\0\0\0\0WEBPVP8 ", "image/webp"),
            (b"\0\0\0\x1cftypavif\0\0\0\0", "image/avif"),
            (b"\0\0\0\x18ftypisom\0\0\x02\0", "video/mp4"),
            (b"\0\0\0\x14ftypqt  \0\0\0\0", "video/quicktime"),
            (b"ID3\x04\0\0", "audio/mpeg"),
            (b"\xff\xfb\x90\x64", "audio/mpeg"),
            (b"%PDF-1.7\n", "application/pdf"),
            (b"PK\x03\x04\x14\0", "application/zip"),
            (b"\x00\x01\x02\x03", "application/octet-stream"),
        ];
        for (head, want) in cases {
            assert_eq!(sniff(head), Sniffed::Type(want), "{head:?}");
        }
    }

    #[test]
    fn text_is_utf8_without_nuls_whatever_it_claims() {
        let plain = Sniffed::Type("text/plain; charset=utf-8");
        assert_eq!(sniff(b"hello, \xe4\xb8\x96\xe7\x95\x8c"), plain);
        assert_eq!(sniff(b""), plain);
        // HTML and SVG are text here: never served as markup.
        assert_eq!(sniff(b"<svg onload=alert(1)>"), plain);
        assert_eq!(sniff(b"<!doctype html><script>"), plain);
        assert_eq!(
            sniff(b"bad \xff utf-8"),
            Sniffed::Type("application/octet-stream")
        );
        // A character cut by the head's end is still text.
        let mut long = vec![b'a'; HEAD - 1];
        long.extend_from_slice("世".as_bytes());
        assert_eq!(sniff(&long), plain);
    }

    #[test]
    fn programs_are_refused_by_their_bytes() {
        for head in [
            &b"MZ\x90\0\x03\0"[..],
            b"\x7fELF\x02\x01\x01",
            b"\xcf\xfa\xed\xfe\x07\0\0\x01",
            b"\xca\xfe\xba\xbe\0\0\0\x02",
            b"#!/bin/sh\nrm -rf ~",
            b"\xef\xbb\xbf#!/usr/bin/env python",
            b"\0asm\x01\0\0\0",
        ] {
            assert_eq!(sniff(head), Sniffed::Program, "{head:?}");
        }
    }
}

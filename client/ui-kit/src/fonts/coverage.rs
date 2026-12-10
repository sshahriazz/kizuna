//! Which characters a bundled face draws, read from its character map (`cmap`), so a title the
//! title face can't draw whole is drawn whole in the title fallback (docs/04 §3.1) rather than
//! mixing faces with fallback glyphs inside one name.
//!
//! A face's map is read once, from its first file (every file of a family is cut from the same
//! source and maps the same characters), the first time a title asks; each title's answer is
//! kept with its string, so a title redrawn every frame is checked once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::SharedString;

use crate::tokens::{Face, Identity};

/// The most title answers kept; past it the cache starts again (titles are few: the open
/// workspace's channels and the page titles).
const ANSWERS_MAX: usize = 1024;

/// Characters a face maps to a glyph, as sorted, merged, inclusive ranges.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Ranges(Vec<(u32, u32)>);

impl Ranges {
    fn from_unsorted(mut ranges: Vec<(u32, u32)>) -> Self {
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
        for (start, end) in ranges {
            match merged.last_mut() {
                Some(last) if start <= last.1.saturating_add(1) => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        Self(merged)
    }

    fn contains(&self, c: u32) -> bool {
        self.0
            .binary_search_by(|&(start, end)| {
                if end < c {
                    std::cmp::Ordering::Less
                } else if start > c {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }

    /// Whether every character of `text` that draws a glyph is mapped. Characters that draw
    /// nothing (controls, joiners, variation selectors) don't count.
    pub(crate) fn covers(&self, text: &str) -> bool {
        text.chars()
            .filter(|c| !draws_nothing(*c))
            .all(|c| self.contains(u32::from(c)))
    }
}

/// Characters a face needn't map: they draw no glyph of their own.
fn draws_nothing(c: char) -> bool {
    c.is_control()
        || matches!(u32::from(c), 0x200B..=0x200F | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF)
}

/// What the title faces map, by family, and the answers given so far.
#[derive(Default)]
struct Cache {
    maps: HashMap<&'static str, Arc<Ranges>>,
    answers: HashMap<(SharedString, SharedString), bool>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Whether the bundled face `family` draws every character of `text` itself. A family the kit
/// doesn't bundle, or a map it can't read, answers yes: the text system's own fallback then
/// draws what is missing, as it would anyway.
#[must_use]
pub fn covers(family: &SharedString, text: &SharedString) -> bool {
    let mut guard = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = guard.get_or_insert_with(Cache::default);
    let key = (family.clone(), text.clone());
    if let Some(answer) = cache.answers.get(&key) {
        return *answer;
    }
    let map = match bundled(family) {
        Some(face) => Some(Arc::clone(
            cache
                .maps
                .entry(face.family)
                .or_insert_with(|| Arc::new(read(face))),
        )),
        None => None,
    };
    let answer = map.is_none_or(|map| map.0.is_empty() || map.covers(text));
    if cache.answers.len() >= ANSWERS_MAX {
        cache.answers.clear();
    }
    cache.answers.insert(key, answer);
    answer
}

/// The bundled face called `family`, in any identity.
fn bundled(family: &str) -> Option<&'static Face> {
    Identity::ALL
        .into_iter()
        .flat_map(super::faces)
        .find(|face| face.family == family)
}

/// A face's map, read from its first file; empty (covers everything) if it can't be read.
fn read(face: &Face) -> Ranges {
    let Some(file) = face.files.first() else {
        return Ranges::default();
    };
    let ranges = cmap(&super::unpack(file));
    if ranges.is_none() {
        log::warn!("{file}: its character map can't be read; titles keep the title face");
    }
    ranges.unwrap_or_default()
}

/// Big-endian reads that stop at the end of the data.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b = self.0.get(at..at.checked_add(2)?)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b = self.0.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn at(&self, offset: u32) -> Option<usize> {
        usize::try_from(offset).ok()
    }
}

/// The characters a TrueType file maps, from its best Unicode subtable: format 12 (every
/// plane) if it has one, else format 4 (the basic plane).
pub(crate) fn cmap(file: &[u8]) -> Option<Ranges> {
    let b = Bytes(file);
    let tables = usize::from(b.u16(4)?);
    let cmap = (0..tables).find_map(|i| {
        let record = 12 + i * 16;
        if b.0.get(record..record + 4)? != b"cmap" {
            return None;
        }
        b.at(b.u32(record + 8)?)
    })?;
    let subtables = usize::from(b.u16(cmap + 2)?);
    let mut best: Option<(u16, usize)> = None;
    for i in 0..subtables {
        let record = cmap + 4 + i * 8;
        let (platform, encoding) = (b.u16(record)?, b.u16(record + 2)?);
        let unicode = platform == 0 || (platform == 3 && matches!(encoding, 1 | 10));
        if !unicode {
            continue;
        }
        let at = cmap + b.at(b.u32(record + 4)?)?;
        let format = b.u16(at)?;
        let better = match (format, best) {
            (12, Some((12, _))) | (4, Some(_)) => false,
            (12 | 4, _) => true,
            _ => false,
        };
        if better {
            best = Some((format, at));
        }
    }
    match best? {
        (12, at) => format_12(&b, at),
        (_, at) => format_4(&b, at),
    }
}

/// Segment mapping to delta values (format 4).
fn format_4(b: &Bytes, at: usize) -> Option<Ranges> {
    let seg_x2 = usize::from(b.u16(at + 6)?);
    let (ends, starts) = (at + 14, at + 16 + seg_x2);
    let (deltas, range_offsets) = (starts + seg_x2, starts + 2 * seg_x2);
    let mut ranges = Vec::new();
    for seg in (0..seg_x2).step_by(2) {
        let (start, end) = (b.u16(starts + seg)?, b.u16(ends + seg)?);
        let delta = b.u16(deltas + seg)?;
        let offset_at = range_offsets + seg;
        let offset = usize::from(b.u16(offset_at)?);
        if start == 0xFFFF {
            continue;
        }
        let mut run: Option<(u32, u32)> = None;
        for c in start..=end {
            let glyph = if offset == 0 {
                c.wrapping_add(delta)
            } else {
                let index = offset_at + offset + 2 * usize::from(c - start);
                match b.u16(index)? {
                    0 => 0,
                    g => g.wrapping_add(delta),
                }
            };
            let c = u32::from(c);
            run = match (glyph, run) {
                (0, Some(r)) => {
                    ranges.push(r);
                    None
                }
                (0, None) => None,
                (_, Some((s, _))) => Some((s, c)),
                (_, None) => Some((c, c)),
            };
        }
        ranges.extend(run);
    }
    Some(Ranges::from_unsorted(ranges))
}

/// Segmented coverage (format 12).
fn format_12(b: &Bytes, at: usize) -> Option<Ranges> {
    let groups = b.at(b.u32(at + 12)?)?;
    let mut ranges = Vec::with_capacity(groups);
    for i in 0..groups {
        let group = at + 16 + i * 12;
        let (start, end, glyph) = (b.u32(group)?, b.u32(group + 4)?, b.u32(group + 8)?);
        // Glyph 0 is "missing": a group starting there maps its first character to nothing.
        let start = if glyph == 0 {
            start.saturating_add(1)
        } else {
            start
        };
        if start <= end {
            ranges.push((start, end));
        }
    }
    Some(Ranges::from_unsorted(ranges))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font file holding only a `cmap` with one Unicode subtable.
    fn font(platform: u16, encoding: u16, subtable: &[u8]) -> Vec<u8> {
        let mut f = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        let cmap_at: u32 = 12 + 16;
        f.extend_from_slice(b"cmap");
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&cmap_at.to_be_bytes());
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&[0, 0, 0, 1]);
        f.extend_from_slice(&platform.to_be_bytes());
        f.extend_from_slice(&encoding.to_be_bytes());
        f.extend_from_slice(&12u32.to_be_bytes());
        f.extend_from_slice(subtable);
        f
    }

    fn words(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    #[test]
    fn format_4_maps_segments_by_delta_and_by_glyph_array() {
        // Segments: 'A'..='C' by delta; 'a'..='c' through the glyph array, with 'b' missing;
        // and the closing 0xFFFF segment.
        let mut t = words(&[4, 0, 0, 6, 0, 0, 0]);
        t.extend(words(&[0x43, 0x63, 0xFFFF, 0])); // ends, pad
        t.extend(words(&[0x41, 0x61, 0xFFFF])); // starts
        t.extend(words(&[3, 0, 1])); // deltas
        t.extend(words(&[0, 4, 0])); // range offsets: 'a' reads 4 bytes on, the array
        t.extend(words(&[7, 0, 9])); // glyphs for 'a', 'b', 'c'
        let map = cmap(&font(3, 1, &t)).expect("a map");
        assert_eq!(map, Ranges(vec![(0x41, 0x43), (0x61, 0x61), (0x63, 0x63)]));
        assert!(map.covers("CAB"));
        assert!(
            map.covers("a\u{200D}c"),
            "a joiner draws nothing, so it needn't be mapped"
        );
        assert!(!map.covers("b"));
        assert!(!map.covers("Ab"));
    }

    #[test]
    fn format_12_reaches_past_the_basic_plane() {
        let mut t = vec![0, 12, 0, 0];
        t.extend_from_slice(&40u32.to_be_bytes());
        t.extend_from_slice(&[0; 4]);
        t.extend_from_slice(&2u32.to_be_bytes());
        for (start, end, glyph) in [(0x20u32, 0x7E, 1u32), (0x1F600, 0x1F602, 0)] {
            for v in [start, end, glyph] {
                t.extend_from_slice(&v.to_be_bytes());
            }
        }
        let map = cmap(&font(0, 4, &t)).expect("a map");
        assert!(map.covers("Kizuna design"));
        assert!(!map.covers("\u{1F600}"), "glyph 0 is missing");
        assert!(map.covers("\u{1F601}"));
        assert!(!map.covers("日本"));
    }

    #[test]
    fn a_broken_map_reads_as_nothing() {
        assert_eq!(cmap(&[0, 1, 0, 0]), None);
        assert_eq!(cmap(&font(1, 0, &[0, 4])), None, "no Unicode subtable");
    }

    #[test]
    fn every_title_face_draws_latin_but_not_han() {
        for identity in Identity::ALL {
            let family: SharedString = identity.tokens().type_.faces.title.family.into();
            assert!(
                covers(&family, &"Kizuna Core · launch-plan".into()),
                "{identity:?}: the title face draws Latin"
            );
            assert!(
                !covers(&family, &"設計".into()),
                "{identity:?}: the title face has no Han (the title fallback draws it)"
            );
        }
        assert!(
            covers(&"Some OS family".into(), &"設計".into()),
            "a face the kit doesn't bundle is left to the text system"
        );
    }
}
